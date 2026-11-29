//! Self-contained interactive Knowledge Graph exporter (`HTML`, `Mermaid`, `JSON`).
//!
//! Inspired by `Understand-Anything`, `colbymchenry/codegraph`, and `code-review-graph`:
//! - **Zero external CDN links**: emits an offline HTML5 Canvas force/community graph explorer
//!   with search, community filter chips, edge-confidence toggles, drag/pan/zoom, and an
//!   inspector drawer showing symbols, PageRank, callers/callees, HTTP routes, and bi-temporal facts.
//! - **Mermaid (`flowchart LR`)**: community-clustered subgraphs styled by edge confidence.
//! - **JSON**: structured machine-readable graph + analytics payload for downstream tooling.

use crate::context::graph::{
    CodeCommunity, CodeGraph, EdgeConfidence, EdgeKind, GraphAnalytics, RouteMapReport, SymbolKind,
};
use crate::error::{Result, ToolError};
use petgraph::visit::EdgeRef;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// Supported export formats for `graph_query(action="export")`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphExportFormat {
    Html,
    Mermaid,
    Json,
}

impl GraphExportFormat {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "mermaid" | "mmd" => Self::Mermaid,
            "json" => Self::Json,
            _ => Self::Html,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Mermaid => "mermaid",
            Self::Json => "json",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportNode {
    pub id: String,
    pub label: String,
    pub community_id: usize,
    pub community_label: String,
    pub pagerank: f64,
    pub symbol_count: usize,
    pub top_symbols: Vec<String>,
    pub in_degree: usize,
    pub out_degree: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportEdge {
    pub source: String,
    pub target: String,
    pub kind: String,
    pub confidence: String,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportTemporalFact {
    pub subject: String,
    pub predicate: String,
    pub object: String,
    pub provenance: String,
    pub valid_at: String,
    pub source_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportGraphPayload {
    pub workspace: String,
    pub generated_at: String,
    pub nodes: Vec<ExportNode>,
    pub edges: Vec<ExportEdge>,
    pub communities: Vec<CodeCommunity>,
    pub routes: RouteMapReport,
    pub temporal_facts: Vec<ExportTemporalFact>,
}

#[derive(Debug, Clone)]
pub struct GraphExportResult {
    pub format: GraphExportFormat,
    pub output_path: Option<String>,
    pub content: String,
    pub node_count: usize,
    pub edge_count: usize,
}

pub struct GraphExporter;

impl GraphExporter {
    fn rel_path_str(path: &Path, workspace_root: &Path) -> String {
        path.strip_prefix(workspace_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn resolve_safe_output_path(workspace_root: &Path, rel_path: &str) -> Result<PathBuf> {
        let candidate = Path::new(rel_path);
        if candidate.is_absolute()
            || candidate
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(ToolError::InvalidArguments {
                name: "graph_query".to_string(),
                reason: format!(
                    "output_path '{}' must be a safe workspace-relative path without '..'",
                    rel_path
                ),
            }
            .into());
        }
        Ok(workspace_root.join(candidate))
    }

    fn edge_kind_str(kind: EdgeKind) -> &'static str {
        match kind {
            EdgeKind::Calls => "calls",
            EdgeKind::Imports => "imports",
            EdgeKind::Implements => "implements",
            EdgeKind::Contains => "contains",
            EdgeKind::References => "references",
            EdgeKind::DependsOn => "depends_on",
            EdgeKind::HttpRoute => "http_route",
        }
    }

    /// Builds a bounded, PageRank-prioritized file-level graph payload enriched with communities,
    /// top symbols, cross-language routes, and active bi-temporal invariants.
    #[must_use]
    pub fn build_payload(
        graph: &CodeGraph,
        workspace_root: &Path,
        max_nodes: usize,
    ) -> ExportGraphPayload {
        let cap = max_nodes.clamp(5, 300);
        let pg = graph.graph();

        let communities = GraphAnalytics::detect_communities(graph, workspace_root);
        let mut file_comm: HashMap<String, (usize, String)> = HashMap::new();
        for c in &communities {
            for f in &c.files {
                file_comm.insert(f.clone(), (c.id, c.label.clone()));
            }
        }

        let symbol_ranks = graph.compute_symbol_pagerank(&[]);
        let mut file_pr: HashMap<String, f64> = HashMap::new();
        let mut file_syms: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        for (node, score) in symbol_ranks {
            let rel = Self::rel_path_str(&node.file_path, workspace_root);
            *file_pr.entry(rel.clone()).or_default() += score;
            if node.kind != SymbolKind::File {
                file_syms.entry(rel).or_default().push((node.name, score));
            }
        }

        let mut all_files: Vec<String> = pg
            .node_indices()
            .filter_map(|idx| pg.node_weight(idx))
            .filter(|n| n.kind == SymbolKind::File)
            .map(|n| Self::rel_path_str(&n.file_path, workspace_root))
            .collect();
        all_files.sort();
        all_files.dedup();
        all_files.sort_by(|a, b| {
            let pa = file_pr.get(a).copied().unwrap_or(0.0);
            let pb = file_pr.get(b).copied().unwrap_or(0.0);
            pb.partial_cmp(&pa)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(b))
        });
        all_files.truncate(cap);
        let kept_set: HashSet<String> = all_files.iter().cloned().collect();

        // Aggregate strongest directed cross-file edges between kept files
        let mut best_edge: HashMap<(String, String), (EdgeKind, EdgeConfidence)> = HashMap::new();
        for edge in pg.edge_references() {
            if *edge.weight() == EdgeKind::Contains {
                continue;
            }
            let (Some(src), Some(dst)) =
                (pg.node_weight(edge.source()), pg.node_weight(edge.target()))
            else {
                continue;
            };
            let s_rel = Self::rel_path_str(&src.file_path, workspace_root);
            let d_rel = Self::rel_path_str(&dst.file_path, workspace_root);
            if s_rel == d_rel || !kept_set.contains(&s_rel) || !kept_set.contains(&d_rel) {
                continue;
            }
            let kind = *edge.weight();
            let conf = graph.edge_confidence(edge.source(), edge.target());
            let key = (s_rel, d_rel);
            let replace = match best_edge.get(&key) {
                None => true,
                Some(&(prev_kind, prev_conf)) => {
                    (kind == EdgeKind::HttpRoute && prev_kind != EdgeKind::HttpRoute)
                        || conf > prev_conf
                }
            };
            if replace {
                best_edge.insert(key, (kind, conf));
            }
        }

        let mut in_deg: HashMap<String, usize> = HashMap::new();
        let mut out_deg: HashMap<String, usize> = HashMap::new();
        let mut edges: Vec<ExportEdge> = best_edge
            .into_iter()
            .map(|((s, t), (k, c))| {
                *out_deg.entry(s.clone()).or_default() += 1;
                *in_deg.entry(t.clone()).or_default() += 1;
                ExportEdge {
                    source: s,
                    target: t,
                    kind: Self::edge_kind_str(k).to_string(),
                    confidence: c.as_str().to_string(),
                    weight: c.weight(),
                }
            })
            .collect();
        edges.sort_by(|a, b| {
            a.source
                .cmp(&b.source)
                .then_with(|| a.target.cmp(&b.target))
        });

        let nodes: Vec<ExportNode> = all_files
            .into_iter()
            .map(|f| {
                let (cid, clabel) = file_comm
                    .get(&f)
                    .cloned()
                    .unwrap_or((0, "unclustered".to_string()));
                let mut syms = file_syms.remove(&f).unwrap_or_default();
                let symbol_count = syms.len();
                syms.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                let mut top_symbols = Vec::new();
                for (name, _) in syms {
                    if !top_symbols.contains(&name) {
                        top_symbols.push(name);
                        if top_symbols.len() >= 6 {
                            break;
                        }
                    }
                }
                let label = f.rsplit('/').next().unwrap_or(&f).to_string();
                ExportNode {
                    in_degree: in_deg.get(&f).copied().unwrap_or(0),
                    out_degree: out_deg.get(&f).copied().unwrap_or(0),
                    id: f.clone(),
                    label,
                    community_id: cid,
                    community_label: clabel,
                    pagerank: file_pr.get(&f).copied().unwrap_or(0.0),
                    symbol_count,
                    top_symbols,
                }
            })
            .collect();

        let routes = GraphAnalytics::analyze_routes(graph, workspace_root, None);
        let temp_store =
            crate::context::temporal_memory::TemporalMemoryStore::load_or_default(workspace_root);
        let temporal_facts: Vec<ExportTemporalFact> = temp_store
            .query_matching(None, false, 40)
            .into_iter()
            .map(|f| ExportTemporalFact {
                subject: f.subject.clone(),
                predicate: f.predicate.clone(),
                object: f.object.clone(),
                provenance: f.provenance.as_str().to_string(),
                valid_at: f.valid_at.clone(),
                source_file: f.source_file.clone(),
            })
            .collect();

        let workspace = workspace_root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "workspace".to_string());

        ExportGraphPayload {
            workspace,
            generated_at: chrono::Utc::now().to_rfc3339(),
            nodes,
            edges,
            communities,
            routes,
            temporal_facts,
        }
    }

    /// Exports `CodeGraph` as interactive standalone HTML, Mermaid diagram, or structured JSON.
    pub fn export(
        graph: &CodeGraph,
        workspace_root: &Path,
        format: GraphExportFormat,
        output_path: Option<&str>,
        max_nodes: usize,
    ) -> Result<GraphExportResult> {
        let payload = Self::build_payload(graph, workspace_root, max_nodes);
        let node_count = payload.nodes.len();
        let edge_count = payload.edges.len();

        match format {
            GraphExportFormat::Mermaid => {
                let mmd = Self::render_mermaid(&payload);
                let written = if let Some(rel) = output_path {
                    let target = Self::resolve_safe_output_path(workspace_root, rel)?;
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(&target, &mmd)?;
                    Some(rel.to_string())
                } else {
                    None
                };
                Ok(GraphExportResult {
                    format,
                    output_path: written,
                    content: mmd,
                    node_count,
                    edge_count,
                })
            }
            GraphExportFormat::Json => {
                let json = serde_json::to_string_pretty(&payload)?;
                let written = if let Some(rel) = output_path {
                    let target = Self::resolve_safe_output_path(workspace_root, rel)?;
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(&target, &json)?;
                    Some(rel.to_string())
                } else {
                    None
                };
                Ok(GraphExportResult {
                    format,
                    output_path: written,
                    content: json,
                    node_count,
                    edge_count,
                })
            }
            GraphExportFormat::Html => {
                let rel = output_path.unwrap_or(".minicode/exports/codegraph.html");
                let target = Self::resolve_safe_output_path(workspace_root, rel)?;
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let html = Self::render_interactive_html(&payload)?;
                std::fs::write(&target, &html)?;
                Ok(GraphExportResult {
                    format,
                    output_path: Some(rel.to_string()),
                    content: format!(
                        "### 🗺️ Interactive CodeGraph Explorer Exported\n\n\
                         - **File**: `{}` ({} bytes, 100% offline — zero external CDNs)\n\
                         - **Graph Scope**: {} files, {} directed edges, {} Louvain communities, {} linked HTTP route(s), {} active bi-temporal invariant(s)\n\
                         - **Features**: Search & focus, community filter chips, edge-confidence filters (`exact_import`, `http_route`, `same_file`, `lexical`), drag/pan/zoom, and click-to-inspect sidebar.",
                        rel,
                        html.len(),
                        node_count,
                        edge_count,
                        payload.communities.len(),
                        payload.routes.linked_routes.len(),
                        payload.temporal_facts.len()
                    ),
                    node_count,
                    edge_count,
                })
            }
        }
    }

    fn sanitize_mermaid_id(id: &str) -> String {
        let mut out = String::with_capacity(id.len() + 2);
        out.push('n');
        for ch in id.chars() {
            if ch.is_ascii_alphanumeric() {
                out.push(ch);
            } else {
                out.push('_');
            }
        }
        out
    }

    fn render_mermaid(payload: &ExportGraphPayload) -> String {
        let mut out = String::from("```mermaid\nflowchart LR\n");
        let mut by_comm: HashMap<usize, Vec<&ExportNode>> = HashMap::new();
        for n in &payload.nodes {
            by_comm.entry(n.community_id).or_default().push(n);
        }
        let mut comm_ids: Vec<usize> = by_comm.keys().copied().collect();
        comm_ids.sort_unstable();
        for cid in comm_ids {
            if let Some(nodes) = by_comm.get(&cid) {
                let title = nodes
                    .first()
                    .map(|n| n.community_label.replace('"', "'"))
                    .unwrap_or_else(|| format!("Community {}", cid));
                out.push_str(&format!("  subgraph c{}[\"{}\"]\n", cid, title));
                for n in nodes {
                    let mid = Self::sanitize_mermaid_id(&n.id);
                    let lbl = n.id.replace('"', "'");
                    out.push_str(&format!("    {}[\"{}\"]\n", mid, lbl));
                }
                out.push_str("  end\n");
            }
        }
        for e in &payload.edges {
            let s = Self::sanitize_mermaid_id(&e.source);
            let t = Self::sanitize_mermaid_id(&e.target);
            let arrow = if e.kind == "http_route" {
                "==>|HTTP|"
            } else if e.confidence == "lexical" {
                "-.->"
            } else {
                "-->"
            };
            out.push_str(&format!("  {} {} {}\n", s, arrow, t));
        }
        out.push_str("```");
        out
    }

    fn render_interactive_html(payload: &ExportGraphPayload) -> Result<String> {
        let raw_json = serde_json::to_string(payload)?;
        // Prevent any embedded `</script>` or `<!--` sequence inside code/paths from closing the script tag
        let safe_json = raw_json.replace("</", "<\\/").replace("<!--", "<\\!--");
        let title_escaped = payload
            .workspace
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");

        Ok(format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>MiniCode CodeGraph — {title}</title>
<style>
  :root {{ --bg:#0b0f17; --panel:#111827; --border:#1f2937; --text:#e5e7eb; --muted:#9ca3af; --accent:#38bdf8; --route:#f59e0b; }}
  * {{ box-sizing:border-box; }}
  html,body {{ margin:0; height:100%; background:var(--bg); color:var(--text); font:13px/1.45 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif; overflow:hidden; }}
  .layout {{ display:grid; grid-template-columns:280px 1fr 320px; grid-template-rows:48px 1fr; height:100vh; }}
  header {{ grid-column:1 / -1; display:flex; align-items:center; gap:12px; padding:0 16px; background:var(--panel); border-bottom:1px solid var(--border); }}
  header h1 {{ margin:0; font-size:14px; font-weight:600; color:var(--accent); }}
  header .stats {{ color:var(--muted); font-size:12px; margin-left:auto; }}
  aside {{ background:var(--panel); border-right:1px solid var(--border); padding:12px; overflow:auto; }}
  .inspector {{ border-right:none; border-left:1px solid var(--border); }}
  input[type=search] {{ width:100%; padding:7px 10px; border-radius:6px; border:1px solid var(--border); background:#0f172a; color:var(--text); margin-bottom:10px; }}
  .section-title {{ font-size:11px; text-transform:uppercase; letter-spacing:.06em; color:var(--muted); margin:12px 0 6px; }}
  .chip {{ display:inline-flex; align-items:center; gap:6px; padding:4px 8px; margin:2px; border-radius:999px; border:1px solid var(--border); background:#0f172a; color:var(--text); font-size:11px; cursor:pointer; }}
  .chip.active {{ border-color:var(--accent); background:#0c2a3e; }}
  .dot {{ width:8px; height:8px; border-radius:50%; display:inline-block; }}
  canvas {{ width:100%; height:100%; display:block; cursor:grab; }}
  canvas:active {{ cursor:grabbing; }}
  .kv {{ margin:4px 0; font-size:12px; }}
  .kv b {{ color:var(--muted); font-weight:500; }}
  .list {{ margin:4px 0 10px; padding-left:16px; font-size:12px; }}
  .list li {{ margin:2px 0; word-break:break-word; }}
  code {{ background:#0f172a; padding:1px 4px; border-radius:4px; font-family:ui-monospace,SFMono-Regular,Menlo,monospace; font-size:11px; }}
  label.toggle {{ display:flex; align-items:center; gap:6px; margin:4px 0; font-size:12px; cursor:pointer; }}
</style>
</head>
<body>
<div class="layout">
  <header>
    <h1>MiniCode Knowledge Graph — {title}</h1>
    <span class="stats" id="stats"></span>
  </header>
  <aside>
    <input id="search" type="search" placeholder="Search file or symbol..." />
    <div class="section-title">Edge Filters</div>
    <label class="toggle"><input type="checkbox" id="f-exact" checked /> ExactImport / Imports</label>
    <label class="toggle"><input type="checkbox" id="f-route" checked /> Cross-Language HTTP Routes</label>
    <label class="toggle"><input type="checkbox" id="f-same" checked /> SameFile / Implements</label>
    <label class="toggle"><input type="checkbox" id="f-lexical" /> Lexical Fallback</label>
    <div class="section-title">Louvain Communities</div>
    <div id="communities"></div>
  </aside>
  <main style="position:relative;overflow:hidden;"><canvas id="canvas"></canvas></main>
  <aside class="inspector" id="inspector">
    <div class="section-title">Node Inspector</div>
    <p style="color:var(--muted)">Click any node to inspect symbols, callers, callees, HTTP routes, and bi-temporal invariants. Scroll to zoom, drag background to pan.</p>
  </aside>
</div>
<script id="minicode-graph-data" type="application/json">{json}</script>
<script>
(() => {{
  const data = JSON.parse(document.getElementById('minicode-graph-data').textContent);
  const palette = ['#38bdf8','#34d399','#a78bfa','#fb7185','#fbbf24','#2dd4bf','#60a5fa','#f472b6','#c084fc','#4ade80'];
  const colorFor = cid => palette[cid % palette.length];
  document.getElementById('stats').textContent = `${{data.nodes.length}} files · ${{data.edges.length}} edges · ${{data.communities.length}} communities · ${{data.routes.linked_routes.length}} HTTP routes · ${{data.temporal_facts.length}} active facts`;

  const canvas = document.getElementById('canvas');
  const ctx = canvas.getContext('2d');
  let W = 800, H = 600, camX = 0, camY = 0, zoom = 1;
  const resize = () => {{ const r = canvas.parentElement.getBoundingClientRect(); W = canvas.width = r.width; H = canvas.height = r.height; }};
  window.addEventListener('resize', resize); resize();

  const commIds = [...new Set(data.nodes.map(n => n.community_id))].sort((a,b)=>a-b);
  const commPos = new Map();
  commIds.forEach((cid, i) => {{
    const ang = (i / Math.max(1, commIds.length)) * Math.PI * 2;
    const rad = Math.min(W, H) * 0.28 + 60;
    commPos.set(cid, {{ x: Math.cos(ang) * rad, y: Math.sin(ang) * rad }});
  }});

  const nodes = data.nodes.map((n, i) => {{
    const base = commPos.get(n.community_id) || {{ x: 0, y: 0 }};
    const ang = (i * 2.39996);
    const jitter = 20 + (i % 7) * 14;
    return {{ ...n, x: base.x + Math.cos(ang) * jitter, y: base.y + Math.sin(ang) * jitter, vx: 0, vy: 0, r: 6 + Math.min(14, Math.sqrt(n.in_degree + n.out_degree + 1) * 3) }};
  }});
  const byId = new Map(nodes.map(n => [n.id, n]));
  const edges = data.edges.filter(e => byId.has(e.source) && byId.has(e.target));

  let activeComm = null, searchTerm = '', selected = null, dragging = null, panning = false, lastX = 0, lastY = 0;
  const commBox = document.getElementById('communities');
  const renderChips = () => {{
    commBox.innerHTML = '';
    const allChip = document.createElement('button');
    allChip.className = 'chip' + (activeComm === null ? ' active' : '');
    allChip.textContent = `All (${{nodes.length}})`;
    allChip.onclick = () => {{ activeComm = null; renderChips(); }};
    commBox.appendChild(allChip);
    data.communities.forEach(c => {{
      const b = document.createElement('button');
      b.className = 'chip' + (activeComm === c.id ? ' active' : '');
      b.innerHTML = `<span class="dot" style="background:${{colorFor(c.id)}}"></span>${{c.label}} (${{c.files.length}})`;
      b.onclick = () => {{ activeComm = activeComm === c.id ? null : c.id; renderChips(); }};
      commBox.appendChild(b);
    }});
  }};
  renderChips();

  document.getElementById('search').addEventListener('input', e => {{ searchTerm = e.target.value.trim().toLowerCase(); }});
  const edgeVisible = e => {{
    if (e.kind === 'http_route') return document.getElementById('f-route').checked;
    if (e.confidence === 'exact_import' || e.confidence === 'structural') return document.getElementById('f-exact').checked;
    if (e.confidence === 'same_file') return document.getElementById('f-same').checked;
    return document.getElementById('f-lexical').checked;
  }};
  const nodeMatches = n => {{
    if (activeComm !== null && n.community_id !== activeComm) return false;
    if (!searchTerm) return true;
    return n.id.toLowerCase().includes(searchTerm) || n.top_symbols.some(s => s.toLowerCase().includes(searchTerm));
  }};

  const esc = s => String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
  const showInspector = n => {{
    const el = document.getElementById('inspector');
    if (!n) return;
    const callers = edges.filter(e => e.target === n.id).map(e => `<li><code>${{esc(e.source)}}</code> (${{esc(e.kind)}} / ${{esc(e.confidence)}})</li>`).join('') || '<li>None</li>';
    const callees = edges.filter(e => e.source === n.id).map(e => `<li><code>${{esc(e.target)}}</code> (${{esc(e.kind)}} / ${{esc(e.confidence)}})</li>`).join('') || '<li>None</li>';
    const syms = n.top_symbols.map(s => `<code>${{esc(s)}}</code>`).join(', ') || 'None';
    const rts = data.routes.linked_routes.filter(r => r.caller_file === n.id || r.handler_file === n.id)
      .map(r => `<li><code>${{esc(r.method)}} ${{esc(r.normalized_path)}}</code> (${{esc(r.caller_file)}} → ${{esc(r.handler_file)}})</li>`).join('') || '<li>None</li>';
    const facts = data.temporal_facts.filter(f => f.source_file === n.id || f.subject === n.id || f.object === n.id)
      .slice(0, 8).map(f => `<li>[${{esc(f.provenance)}}] <code>${{esc(f.subject)}}</code> <b>${{esc(f.predicate)}}</b> <code>${{esc(f.object)}}</code></li>`).join('') || '<li>None</li>';
    el.innerHTML = `<div class="section-title">Selected Node</div>
      <div class="kv"><b>Path:</b> <code>${{esc(n.id)}}</code></div>
      <div class="kv"><b>Community:</b> <span class="dot" style="background:${{colorFor(n.community_id)}}"></span> ${{esc(n.community_label)}}</div>
      <div class="kv"><b>PageRank:</b> ${{n.pagerank.toFixed(4)}} · <b>Symbols:</b> ${{n.symbol_count}} · <b>In/Out:</b> ${{n.in_degree}}/${{n.out_degree}}</div>
      <div class="section-title">Top Symbols</div><div class="kv">${{syms}}</div>
      <div class="section-title">Incoming Dependents</div><ul class="list">${{callers}}</ul>
      <div class="section-title">Outgoing Dependencies</div><ul class="list">${{callees}}</ul>
      <div class="section-title">Linked HTTP Routes</div><ul class="list">${{rts}}</ul>
      <div class="section-title">Bi-Temporal Invariants</div><ul class="list">${{facts}}</ul>`;
  }};

  const toWorld = (sx, sy) => ({{ x: (sx - W/2) / zoom + camX, y: (sy - H/2) / zoom + camY }});
  const hitNode = (wx, wy) => nodes.find(n => nodeMatches(n) && Math.hypot(n.x - wx, n.y - wy) <= n.r + 4);

  canvas.addEventListener('mousedown', e => {{
    const rect = canvas.getBoundingClientRect();
    const w = toWorld(e.clientX - rect.left, e.clientY - rect.top);
    const hit = hitNode(w.x, w.y);
    lastX = e.clientX; lastY = e.clientY;
    if (hit) {{ dragging = hit; selected = hit; showInspector(hit); }}
    else {{ panning = true; }}
  }});
  window.addEventListener('mousemove', e => {{
    const dx = e.clientX - lastX, dy = e.clientY - lastY;
    lastX = e.clientX; lastY = e.clientY;
    if (dragging) {{ dragging.x += dx / zoom; dragging.y += dy / zoom; }}
    else if (panning) {{ camX -= dx / zoom; camY -= dy / zoom; }}
  }});
  window.addEventListener('mouseup', () => {{ dragging = null; panning = false; }});
  canvas.addEventListener('wheel', e => {{
    e.preventDefault();
    zoom = Math.max(0.2, Math.min(4, zoom * (e.deltaY > 0 ? 0.9 : 1.1)));
  }}, {{ passive: false }});

  let ticks = 0;
  const stepPhysics = () => {{
    if (ticks++ > 180) return;
    for (let i = 0; i < nodes.length; i++) {{
      const a = nodes[i];
      const home = commPos.get(a.community_id) || {{ x: 0, y: 0 }};
      a.vx += (home.x - a.x) * 0.008;
      a.vy += (home.y - a.y) * 0.008;
      for (let j = i + 1; j < nodes.length; j++) {{
        const b = nodes[j];
        const dx = a.x - b.x, dy = a.y - b.y;
        const d2 = dx*dx + dy*dy + 40;
        const f = 900 / d2;
        const fx = dx * f * 0.02, fy = dy * f * 0.02;
        a.vx += fx; a.vy += fy; b.vx -= fx; b.vy -= fy;
      }}
    }}
    edges.forEach(e => {{
      const a = byId.get(e.source), b = byId.get(e.target);
      const dx = b.x - a.x, dy = b.y - a.y;
      const pull = e.kind === 'http_route' ? 0.015 : 0.006;
      a.vx += dx * pull; a.vy += dy * pull; b.vx -= dx * pull; b.vy -= dy * pull;
    }});
    nodes.forEach(n => {{
      if (n === dragging) return;
      n.vx *= 0.82; n.vy *= 0.82;
      n.x += n.vx; n.y += n.vy;
    }});
  }};

  const draw = () => {{
    stepPhysics();
    ctx.clearRect(0, 0, W, H);
    ctx.save();
    ctx.translate(W/2, H/2);
    ctx.scale(zoom, zoom);
    ctx.translate(-camX, -camY);

    edges.forEach(e => {{
      if (!edgeVisible(e)) return;
      const a = byId.get(e.source), b = byId.get(e.target);
      if (!nodeMatches(a) && !nodeMatches(b)) return;
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.strokeStyle = e.kind === 'http_route' ? '#f59e0b' : (e.confidence === 'lexical' ? 'rgba(148,163,184,0.22)' : 'rgba(56,189,248,0.38)');
      ctx.lineWidth = e.kind === 'http_route' ? 2.2 : 1;
      ctx.stroke();
    }});

    nodes.forEach(n => {{
      const vis = nodeMatches(n);
      ctx.globalAlpha = vis ? 1 : 0.14;
      ctx.beginPath();
      ctx.arc(n.x, n.y, n.r, 0, Math.PI * 2);
      ctx.fillStyle = colorFor(n.community_id);
      ctx.fill();
      if (selected && selected.id === n.id) {{
        ctx.strokeStyle = '#ffffff';
        ctx.lineWidth = 2.5;
        ctx.stroke();
      }}
      if (vis && (zoom > 0.65 || n.r > 10 || (selected && selected.id === n.id))) {{
        ctx.fillStyle = '#e5e7eb';
        ctx.font = '11px ui-monospace,SFMono-Regular,monospace';
        ctx.fillText(n.label, n.x + n.r + 4, n.y + 4);
      }}
    }});
    ctx.globalAlpha = 1;
    ctx.restore();
    requestAnimationFrame(draw);
  }};
  requestAnimationFrame(draw);
}})();
</script>
</body>
</html>"#,
            title = title_escaped,
            json = safe_json
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_polyglot_ws() -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("minicode_polyglot_routes_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("frontend")).unwrap();
        std::fs::create_dir_all(dir.join("backend")).unwrap();

        std::fs::write(
            dir.join("frontend/orders.ts"),
            r#"
export async function loadOrder(orderId: string) {
    return fetch(`/api/orders/${orderId}`);
}
export async function cancelOrder(orderId: string) {
    return axios.delete(`/api/orders/${orderId}`);
}
export async function callMissing() {
    return fetch('/api/ghost/endpoint');
}
"#,
        )
        .unwrap();

        std::fs::write(
            dir.join("backend/orders.py"),
            r#"
@app.get("/api/orders/{order_id}")
def get_order(order_id: str):
    return {"id": order_id}

@app.delete("/api/orders/{order_id}")
def delete_order(order_id: str):
    return {"deleted": True}

@app.post("/api/internal/rebuild")
def rebuild_cache():
    return {"ok": True}
"#,
        )
        .unwrap();

        dir
    }

    #[test]
    fn test_cross_language_http_route_linking_and_audit() {
        let ws = make_polyglot_ws();
        let graph = CodeGraph::load_or_build(&ws).unwrap();

        // 1. Verify cross-language EdgeKind::HttpRoute links exist in CodeGraph
        let has_http_edge = graph
            .graph()
            .edge_references()
            .any(|e| *e.weight() == EdgeKind::HttpRoute);
        assert!(
            has_http_edge,
            "Expected EdgeKind::HttpRoute between TS and Python"
        );

        // 2. Call path traces across TypeScript -> Python boundary!
        let paths = GraphAnalytics::find_call_paths(&graph, &ws, "loadOrder", "get_order", 4, 3);
        assert!(
            !paths.is_empty(),
            "Expected cross-language call path loadOrder -> get_order"
        );
        assert_eq!(paths[0].hops, 1);

        // 3. Route audit separates linked, orphaned, and dangling endpoints accurately
        let report = GraphAnalytics::analyze_routes(&graph, &ws, None);
        assert_eq!(
            report.linked_routes.len(),
            2,
            "Expected GET and DELETE linked"
        );
        assert!(report
            .linked_routes
            .iter()
            .any(|r| r.method == "GET" && r.normalized_path == "/api/orders/{}"));
        assert!(report
            .linked_routes
            .iter()
            .any(|r| r.method == "DELETE" && r.normalized_path == "/api/orders/{}"));
        assert_eq!(report.dangling_calls.len(), 1);
        assert_eq!(
            report.dangling_calls[0].normalized_path,
            "/api/ghost/endpoint"
        );
        assert_eq!(report.orphaned_handlers.len(), 1);
        assert_eq!(
            report.orphaned_handlers[0].normalized_path,
            "/api/internal/rebuild"
        );

        // 4. Blast radius of backend/orders.py includes frontend/orders.ts!
        let blast = graph.get_blast_radius("backend/orders.py", &ws).unwrap();
        assert!(
            blast
                .direct_dependents
                .iter()
                .any(|d| d.contains("frontend/orders.ts")),
            "Backend route blast radius must include TS caller, got {:?}",
            blast.direct_dependents
        );

        std::fs::remove_dir_all(&ws).ok();
    }

    #[test]
    fn test_graph_exporter_html_mermaid_json_and_path_guard() {
        let ws = make_polyglot_ws();
        let graph = CodeGraph::load_or_build(&ws).unwrap();

        // 1. HTML export writes self-contained file without external CDN script tags
        let html_res =
            GraphExporter::export(&graph, &ws, GraphExportFormat::Html, None, 50).unwrap();
        assert_eq!(
            html_res.output_path.as_deref(),
            Some(".minicode/exports/codegraph.html")
        );
        let html_body =
            std::fs::read_to_string(ws.join(".minicode/exports/codegraph.html")).unwrap();
        assert!(html_body.contains("minicode-graph-data"));
        assert!(html_body.contains("/api/orders/{}"));
        assert!(!html_body.contains("https://cdn"));

        // 2. Mermaid export includes HTTP arrow
        let mmd_res =
            GraphExporter::export(&graph, &ws, GraphExportFormat::Mermaid, None, 50).unwrap();
        assert!(mmd_res.content.contains("flowchart LR"));
        assert!(mmd_res.content.contains("==>|HTTP|"));

        // 3. JSON export deserializes cleanly
        let json_res =
            GraphExporter::export(&graph, &ws, GraphExportFormat::Json, None, 50).unwrap();
        let parsed: ExportGraphPayload = serde_json::from_str(&json_res.content).unwrap();
        assert_eq!(parsed.nodes.len(), 2);
        assert_eq!(parsed.routes.linked_routes.len(), 2);

        // 4. Path traversal rejected
        let bad = GraphExporter::export(
            &graph,
            &ws,
            GraphExportFormat::Html,
            Some("../escape.html"),
            50,
        );
        assert!(bad.is_err());

        std::fs::remove_dir_all(&ws).ok();
    }

    #[test]
    fn test_syntactic_route_classification_with_custom_receiver_names() {
        let ws = std::env::temp_dir().join(format!(
            "minicode_custom_receivers_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(ws.join("server")).unwrap();
        std::fs::create_dir_all(ws.join("web")).unwrap();

        // Arbitrary variable names (`billing`, `orderFetcher`, `cache`) — zero receiver-name lists!
        std::fs::write(
            ws.join("server/billing.ts"),
            r#"
export function listInvoices(req: any, res: any) { return res.json([]); }
export function registerBilling(billing: any, authMw: any) {
    billing.get("/api/invoices/:id", listInvoices);
    billing.post("/api/invoices", authMw, async (req: any, res: any) => res.json({ ok: true }));
    const v = cache.get("invoice_key");
    return v;
}
"#,
        )
        .unwrap();

        std::fs::write(
            ws.join("web/checkout.ts"),
            r#"
export async function fetchInvoice(orderFetcher: any, id: string) {
    await fetch("/assets/logo.avif");
    await orderFetcher.get(`/api/invoices/${id}`);
    return orderFetcher.post("/api/invoices", { amount: 99 });
}
"#,
        )
        .unwrap();

        let graph = CodeGraph::load_or_build(&ws).unwrap();
        let report = GraphAnalytics::analyze_routes(&graph, &ws, None);

        assert_eq!(
            report.linked_routes.len(),
            2,
            "Expected GET /api/invoices/{{}} and POST /api/invoices linked via syntactic classification, got {:?}",
            report
        );
        assert!(report
            .linked_routes
            .iter()
            .any(|r| r.method == "GET" && r.normalized_path == "/api/invoices/{}"));
        assert!(report
            .linked_routes
            .iter()
            .any(|r| r.method == "POST" && r.normalized_path == "/api/invoices"));
        assert!(
            report.dangling_calls.is_empty(),
            "Static asset .avif and map.get('invoice_key') must not create false routes: {:?}",
            report.dangling_calls
        );

        std::fs::remove_dir_all(&ws).ok();
    }
}
