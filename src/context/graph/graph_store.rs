use crate::context::graph::{CodeGraph, EdgeConfidence, EdgeKind, FileAstShard, SymbolNode};
use crate::error::{ContextError, Result};
use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Disk snapshot representation of the symbol-level CodeGraph
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphSnapshot {
    pub version: u32,
    pub created_at: String,
    pub workspace_root: String,
    pub file_hashes: HashMap<PathBuf, (u64, u64)>,
    pub nodes: Vec<SymbolNode>,
    /// Serialized edges: (source_index, target_index, EdgeKind)
    pub edges: Vec<(usize, usize, EdgeKind)>,
    /// Optional 1:1 edge confidence tiers aligned with `edges` (backward-compatible default).
    #[serde(default)]
    pub edge_confidences: Vec<EdgeConfidence>,
}

pub struct GraphStore;

type SnapshotCacheMap = HashMap<PathBuf, (u64, u128, GraphSnapshot)>;
type ShardCacheMap = HashMap<PathBuf, (u64, u128, HashMap<PathBuf, FileAstShard>)>;

fn snapshot_memory_cache() -> &'static std::sync::Mutex<SnapshotCacheMap> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<SnapshotCacheMap>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

fn shard_memory_cache() -> &'static std::sync::Mutex<ShardCacheMap> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<ShardCacheMap>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

impl GraphStore {
    pub const SCHEMA_VERSION: u32 = 1;
    pub const SHARDS_MAGIC: [u8; 8] = *b"MCGSHRD3";
    pub const GRAPH_FILE_NAME: &'static str = "graph.json";
    pub const SHARDS_FILE_NAME: &'static str = "graph_shards.bin";
    pub const GRAPH_DIR_NAME: &'static str = ".minicode";
    pub const MAX_GRAPH_FILE_SIZE_BYTES: u64 = 10 * 1024 * 1024; // 10 MB limit to prevent bloat
    pub const MAX_SHARDS_FILE_SIZE_BYTES: u64 = 24 * 1024 * 1024;

    /// Resolves canonical path to `.minicode/graph.json` in workspace root
    pub fn graph_file_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(Self::GRAPH_DIR_NAME)
            .join(Self::GRAPH_FILE_NAME)
    }

    /// Resolves canonical path to `.minicode/graph_shards.bin` in workspace root
    pub fn shards_file_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(Self::GRAPH_DIR_NAME)
            .join(Self::SHARDS_FILE_NAME)
    }

    /// Serializes a CodeGraph to a GraphSnapshot
    pub fn create_snapshot(graph: &CodeGraph, workspace_root: &Path) -> GraphSnapshot {
        let mut nodes = Vec::new();
        let mut node_to_idx: HashMap<NodeIndex, usize> = HashMap::new();

        for (idx, node_idx) in graph.graph().node_indices().enumerate() {
            if let Some(node) = graph.graph().node_weight(node_idx) {
                nodes.push(node.clone());
                node_to_idx.insert(node_idx, idx);
            }
        }

        let mut edges = Vec::new();
        let mut edge_confidences = Vec::new();
        for edge in graph.graph().edge_references() {
            if let (Some(&source), Some(&target)) = (
                node_to_idx.get(&edge.source()),
                node_to_idx.get(&edge.target()),
            ) {
                edges.push((source, target, *edge.weight()));
                edge_confidences.push(graph.edge_confidence(edge.source(), edge.target()));
            }
        }

        GraphSnapshot {
            version: Self::SCHEMA_VERSION,
            created_at: chrono::Utc::now().to_rfc3339(),
            workspace_root: workspace_root.display().to_string(),
            file_hashes: graph.file_tracker().hashes.clone(),
            nodes,
            edges,
            edge_confidences,
        }
    }

    /// Loads a GraphSnapshot from in-memory cache (if mtime + file size match) or disk
    pub fn load_snapshot(workspace_root: &Path) -> Result<Option<GraphSnapshot>> {
        let path = Self::graph_file_path(workspace_root);
        let meta = match std::fs::metadata(&path) {
            Ok(m) => m,
            Err(_) => return Ok(None),
        };

        let file_len = meta.len();
        if file_len > Self::MAX_GRAPH_FILE_SIZE_BYTES {
            tracing::warn!(
                path = %path.display(),
                size = file_len,
                "Cached graph file exceeds maximum size threshold; skipping cache"
            );
            return Ok(None);
        }

        let mtime_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);

        if mtime_nanos > 0 {
            if let Ok(guard) = snapshot_memory_cache().lock() {
                if let Some((cached_len, cached_mtime, cached_snap)) = guard.get(&path) {
                    if *cached_len == file_len && *cached_mtime == mtime_nanos {
                        return Ok(Some(cached_snap.clone()));
                    }
                }
            }
        }

        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed to read cached graph file");
                return Ok(None);
            }
        };

        let snapshot: GraphSnapshot = match serde_json::from_str(&content) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "Failed to deserialize graph snapshot; invalidating cache");
                return Ok(None);
            }
        };

        if snapshot.version != Self::SCHEMA_VERSION {
            tracing::debug!(
                cached_version = snapshot.version,
                current_version = Self::SCHEMA_VERSION,
                "Graph cache schema version mismatch; invalidating"
            );
            return Ok(None);
        }

        if mtime_nanos > 0 {
            if let Ok(mut guard) = snapshot_memory_cache().lock() {
                // Cap cache entries to prevent unbounded growth across many workspaces
                if guard.len() >= 16 && !guard.contains_key(&path) {
                    guard.clear();
                }
                guard.insert(path, (file_len, mtime_nanos, snapshot.clone()));
            }
        }

        Ok(Some(snapshot))
    }

    /// Saves a GraphSnapshot to disk using an atomic temp-file-and-rename pattern
    pub fn save_snapshot(snapshot: &GraphSnapshot, workspace_root: &Path) -> Result<()> {
        let dir = workspace_root.join(Self::GRAPH_DIR_NAME);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            tracing::warn!(path = %dir.display(), error = %e, "Failed to create .minicode directory for graph storage");
            return Err(ContextError::Graph(format!(
                "Failed to create .minicode directory: {}",
                e
            ))
            .into());
        }

        let path = Self::graph_file_path(workspace_root);
        let tmp_path = workspace_root.join(Self::GRAPH_DIR_NAME).join(format!(
            "{}.tmp.{}",
            Self::GRAPH_FILE_NAME,
            uuid::Uuid::new_v4()
        ));

        let json = match serde_json::to_string_pretty(snapshot) {
            Ok(j) => j,
            Err(e) => {
                return Err(ContextError::Graph(format!(
                    "Failed to serialize graph snapshot: {}",
                    e
                ))
                .into());
            }
        };

        if let Err(e) = std::fs::write(&tmp_path, json) {
            return Err(ContextError::Graph(format!(
                "Failed to write temporary graph file: {}",
                e
            ))
            .into());
        }

        if let Err(e) = std::fs::rename(&tmp_path, &path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(ContextError::Graph(format!(
                "Failed to atomically replace graph file: {}",
                e
            ))
            .into());
        }

        if let Ok(meta) = std::fs::metadata(&path) {
            let mtime_nanos = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            if mtime_nanos > 0 {
                if let Ok(mut guard) = snapshot_memory_cache().lock() {
                    if guard.len() >= 16 && !guard.contains_key(&path) {
                        guard.clear();
                    }
                    guard.insert(path.clone(), (meta.len(), mtime_nanos, snapshot.clone()));
                }
            }
        }

        tracing::debug!(
            path = %path.display(),
            nodes = snapshot.nodes.len(),
            edges = snapshot.edges.len(),
            "Persisted code graph snapshot to disk"
        );
        Ok(())
    }

    /// Saves per-file AST shards to `.minicode/graph_shards.bin` atomically using `bincode`.
    pub fn save_shards(
        shards: &HashMap<PathBuf, FileAstShard>,
        workspace_root: &Path,
    ) -> Result<()> {
        let dir = workspace_root.join(Self::GRAPH_DIR_NAME);
        std::fs::create_dir_all(&dir).map_err(|e| {
            ContextError::Graph(format!(
                "Failed to create .minicode directory for AST shards: {}",
                e
            ))
        })?;

        let path = Self::shards_file_path(workspace_root);
        let tmp_path = dir.join(format!(
            "{}.tmp.{}",
            Self::SHARDS_FILE_NAME,
            uuid::Uuid::new_v4()
        ));

        let payload = bincode::serialize(shards).map_err(|e| {
            ContextError::Graph(format!("Failed to serialize AST shard cache: {}", e))
        })?;

        let mut buf = Vec::with_capacity(Self::SHARDS_MAGIC.len() + payload.len());
        buf.extend_from_slice(&Self::SHARDS_MAGIC);
        buf.extend_from_slice(&payload);

        std::fs::write(&tmp_path, &buf).map_err(|e| {
            ContextError::Graph(format!("Failed to write temporary AST shard file: {}", e))
        })?;

        if let Err(e) = std::fs::rename(&tmp_path, &path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(ContextError::Graph(format!(
                "Failed to atomically replace AST shard file: {}",
                e
            ))
            .into());
        }

        if let Ok(meta) = std::fs::metadata(&path) {
            let mtime_nanos = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            if mtime_nanos > 0 {
                if let Ok(mut guard) = shard_memory_cache().lock() {
                    if guard.len() >= 16 && !guard.contains_key(&path) {
                        guard.clear();
                    }
                    guard.insert(path, (meta.len(), mtime_nanos, shards.clone()));
                }
            }
        }

        Ok(())
    }

    /// Loads per-file AST shards from in-memory cache or `.minicode/graph_shards.bin`.
    pub fn load_shards(workspace_root: &Path) -> Option<HashMap<PathBuf, FileAstShard>> {
        let path = Self::shards_file_path(workspace_root);
        let meta = std::fs::metadata(&path).ok()?;
        let file_len = meta.len();
        if file_len < Self::SHARDS_MAGIC.len() as u64 || file_len > Self::MAX_SHARDS_FILE_SIZE_BYTES
        {
            return None;
        }

        let mtime_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);

        if mtime_nanos > 0 {
            if let Ok(guard) = shard_memory_cache().lock() {
                if let Some((cached_len, cached_mtime, cached_shards)) = guard.get(&path) {
                    if *cached_len == file_len && *cached_mtime == mtime_nanos {
                        return Some(cached_shards.clone());
                    }
                }
            }
        }

        let raw = std::fs::read(&path).ok()?;
        if raw.len() < Self::SHARDS_MAGIC.len()
            || raw[..Self::SHARDS_MAGIC.len()] != Self::SHARDS_MAGIC
        {
            return None;
        }

        let shards: HashMap<PathBuf, FileAstShard> =
            bincode::deserialize(&raw[Self::SHARDS_MAGIC.len()..]).ok()?;

        if mtime_nanos > 0 {
            if let Ok(mut guard) = shard_memory_cache().lock() {
                if guard.len() >= 16 && !guard.contains_key(&path) {
                    guard.clear();
                }
                guard.insert(path, (file_len, mtime_nanos, shards.clone()));
            }
        }

        Some(shards)
    }

    /// Converts a snapshot back into a full in-memory CodeGraph
    #[allow(dead_code)]
    pub fn snapshot_to_graph(snapshot: GraphSnapshot) -> Result<CodeGraph> {
        let mut graph = CodeGraph::new();
        graph.restore_from_snapshot(snapshot)?;
        Ok(graph)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_graph_store_save_and_load_roundtrip() {
        let temp_dir =
            std::env::temp_dir().join(format!("minicode_store_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let file_a = temp_dir.join("lib.rs");
        std::fs::write(
            &file_a,
            "pub fn greet(name: &str) -> String { format!(\"Hello {}\", name) }",
        )
        .unwrap();

        let mut graph = CodeGraph::new();
        graph.build_graph(&temp_dir).unwrap();

        let snapshot = GraphStore::create_snapshot(&graph, &temp_dir);
        assert!(!snapshot.nodes.is_empty());

        GraphStore::save_snapshot(&snapshot, &temp_dir).unwrap();

        let loaded_opt = GraphStore::load_snapshot(&temp_dir).unwrap();
        assert!(loaded_opt.is_some());
        let loaded = loaded_opt.unwrap();
        assert_eq!(loaded.version, GraphStore::SCHEMA_VERSION);
        assert_eq!(loaded.nodes.len(), snapshot.nodes.len());
        assert_eq!(loaded.edges.len(), snapshot.edges.len());

        let restored_graph = GraphStore::snapshot_to_graph(loaded).unwrap();
        assert_eq!(
            restored_graph.graph().node_count(),
            graph.graph().node_count()
        );

        std::fs::remove_dir_all(&temp_dir).ok();
    }
}
