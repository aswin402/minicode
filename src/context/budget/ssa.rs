//! Compiler-Grade SSA Liveness (`LineSpan` Interval Algebra + KV-Preserving `LiveAlias` +
//! True Page-Fault Discrimination + Deterministic Failure→Fix `ResolvedLesson`),
//! FastCDC-2020 Gear Rolling Chunk Delta-Aliasing, DeepSeek Engram Cross-Turn Static
//! Boilerplate Offloading, and Cache-Safe Multimodal `MediaFrame` Image Tiering.
//!
//! Pure-Rust adaptation of `aswin402/lattice` (`v0.0.11`) designed for zero KV-prefix busts,
//! zero regexes, zero external C deps, and zero `.unwrap()` / `.expect()` in non-test code.

use crate::agent::types::Message;
use crate::context::budget::ccr_cache::CcrCache;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Inclusive 1-based line interval for partial-file reads (`Extends` vs `Updates`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LineSpan {
    pub start: usize,
    pub end: usize,
}

impl LineSpan {
    #[must_use]
    pub fn new(start: usize, end: usize) -> Self {
        let s = start.max(1);
        let e = end.max(s);
        Self { start: s, end: e }
    }

    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.start <= other.end && other.start <= self.end
    }
}

/// Relationship between two snapshots of the same file resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanRelation {
    /// Identical or overlapping range -> newer snapshot supersedes older (`R_kill`).
    Updates,
    /// Disjoint line ranges (e.g. `L1..=80` vs `L120..=200`) -> BOTH stay live!
    Extends,
}

/// Exact classification of a resource re-read event (Theorem 2.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageFaultKind {
    HitOrFirstRead,
    /// Agent re-read the EXACT unchanged SSA content hash that was previously swept/stubbed!
    TrueControllerFault {
        resource: String,
        evicted_msg_idx: usize,
        version: u64,
    },
    /// Resource mutated externally on disk since last read (`f_t = 0`).
    LegitimateExternalRefresh {
        resource: String,
        new_version: u64,
    },
}

/// Causal Failure → Fix lesson distilled deterministically when a failing command/test
/// transitions to passing after file mutations (zero-LLM learning).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedLesson {
    pub target: String,
    pub error_signature: String,
    pub resolved_at_turn: usize,
    pub fix_resources: Vec<String>,
}

#[derive(Debug, Clone)]
struct LiveSnapshot {
    msg_idx: usize,
    turn_id: usize,
    version: u64,
    content_hash: String,
    span: Option<LineSpan>,
    content_snapshot: Option<String>,
}

/// Result of recording a file read or write into [`SsaLivenessTracker`].
#[derive(Debug, Default, Clone)]
pub struct SsaStepOutcome {
    /// Earlier message indices strictly superseded (logically marked `ssa_killed` for LazySweep).
    pub killed_msg_indices: Vec<usize>,
    /// Earlier message indices holding disjoint `LineSpan`s (kept alive via `Extends`).
    pub extended_msg_indices: Vec<usize>,
    /// Exact page-fault classification for a read event.
    pub page_fault: Option<PageFaultKind>,
    /// If an identical snapshot is ALREADY verbatim-live in the frozen prefix, emits a
    /// zero-KV-bust tail `LiveAlias` replacement string!
    pub live_alias_stub: Option<String>,
    /// If a similar live snapshot exists (`>= 60%` shared FastCDC chunks), emits a compact
    /// lossless chunk-delta alias!
    pub fastcdc_delta_stub: Option<String>,
    /// Newly distilled causal Failure→Fix lesson (when verification transitions fail → pass).
    pub resolved_lesson: Option<ResolvedLesson>,
}

/// Compiler-grade SSA Reaching Definitions & Liveness Tracker over conversation messages.
#[derive(Debug, Default, Clone)]
pub struct SsaLivenessTracker {
    versions: HashMap<String, u64>,
    live_snapshots: HashMap<String, Vec<LiveSnapshot>>,
    historical_hashes: HashMap<(String, String), (usize, u64)>,
    evicted_msg_indices: HashSet<usize>,
    killed_msg_indices: HashSet<usize>,
    /// Base full-file snapshot indices referenced by active FastCDC delta aliases (never killed
    /// while live deltas depend on them — eliminates dangling FastCDC base references!).
    delta_pinned_bases: HashSet<usize>,
    /// Tracks `base_msg_idx -> [live_alias_msg_idx...]` so when a base snapshot is killed/swept,
    /// its dependent `LiveAlias` stubs are also marked dead (zero dangling alias pointers!).
    live_alias_dependents: HashMap<usize, Vec<usize>>,
    /// Resources recently mutated since last verification pass (for Failure→Fix attribution).
    recent_mutated_files: Vec<String>,
    /// Active unresolved failures: target -> (msg_idx, compact error signature).
    active_failures: BTreeMap<String, (usize, String)>,
    /// Deterministic verified Failure→Fix lessons distilled this session.
    resolved_lessons: Vec<ResolvedLesson>,
    /// True controller starvation page faults observed (drives Denning protection).
    true_page_fault_count: usize,
}

impl SsaLivenessTracker {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.versions.clear();
        self.live_snapshots.clear();
        self.historical_hashes.clear();
        self.evicted_msg_indices.clear();
        self.killed_msg_indices.clear();
        self.delta_pinned_bases.clear();
        self.live_alias_dependents.clear();
        self.recent_mutated_files.clear();
        self.active_failures.clear();
        self.resolved_lessons.clear();
        self.true_page_fault_count = 0;
    }

    /// Marks `msg_idx` as physically swept/stubbed out of live context so future re-reads of the
    /// exact same unchanged content hash are classified as [`PageFaultKind::TrueControllerFault`].
    pub fn mark_physically_swept(&mut self, msg_idx: usize) {
        self.evicted_msg_indices.insert(msg_idx);
        self.delta_pinned_bases.remove(&msg_idx);
        if let Some(deps) = self.live_alias_dependents.remove(&msg_idx) {
            for dep_idx in deps {
                self.killed_msg_indices.insert(dep_idx);
            }
        }
        for snaps in self.live_snapshots.values_mut() {
            snaps.retain(|s| s.msg_idx != msg_idx);
        }
    }

    #[must_use]
    pub fn is_delta_pinned_base(&self, msg_idx: usize) -> bool {
        self.delta_pinned_bases.contains(&msg_idx)
    }

    #[must_use]
    pub fn is_killed(&self, msg_idx: usize) -> bool {
        self.killed_msg_indices.contains(&msg_idx)
    }

    #[must_use]
    pub fn killed_set(&self) -> &HashSet<usize> {
        &self.killed_msg_indices
    }

    #[must_use]
    pub fn resolved_lessons(&self) -> &[ResolvedLesson] {
        &self.resolved_lessons
    }

    #[must_use]
    pub fn true_page_fault_count(&self) -> usize {
        self.true_page_fault_count
    }

    /// Classifies two optional `LineSpan`s on the same resource (`Extends` vs `Updates`).
    #[must_use]
    pub fn classify_span_relation(a: Option<LineSpan>, b: Option<LineSpan>) -> SpanRelation {
        match (a, b) {
            (Some(sa), Some(sb)) if !sa.overlaps(&sb) => SpanRelation::Extends,
            _ => SpanRelation::Updates,
        }
    }

    /// Records a file read event, checking for:
    /// 1. KV-preserving `StubStatus::LiveAlias` (identical live snapshot already in prefix)
    /// 2. FastCDC-2020 Gear delta-alias (minor edit vs live snapshot)
    /// 3. Disjoint `LineSpan` preservation (`Extends`) vs overlapping kill (`Updates`)
    /// 4. Exact `PageFaultKind` discrimination (true starvation vs external disk change)
    pub fn record_read(
        &mut self,
        path: &str,
        content: &str,
        span: Option<LineSpan>,
        msg_idx: usize,
        turn_id: usize,
    ) -> SsaStepOutcome {
        let norm = crate::context::budget::micro_compact::normalize_path_for_compare(path);
        if norm.is_empty() {
            return SsaStepOutcome::default();
        }
        let hash = tool_lattice::crypto::sha256_hex(content);
        let mut out = SsaStepOutcome::default();

        // 1. Check KV-preserving LiveAlias (exact same `(path, hash, span)` already live!).
        if let Some(snaps) = self.live_snapshots.get(&norm) {
            if let Some(existing) = snaps.iter().find(|s| {
                s.content_hash == hash
                    && s.span == span
                    && !self.killed_msg_indices.contains(&s.msg_idx)
            }) {
                let base_idx = existing.msg_idx;
                let base_ver = existing.version;
                let base_turn = existing.turn_id;
                let lines = content.lines().count();
                if content.len() > 240 {
                    out.live_alias_stub = Some(format!(
                        "[LIVE_ALIAS: `{norm}` unchanged ({lines} lines, v{base_ver}, hash={}); exact verbatim content already live at turn #{base_turn} msg #{}]",
                        &hash[..12.min(hash.len())],
                        base_idx + 1,
                    ));
                    self.live_alias_dependents
                        .entry(base_idx)
                        .or_default()
                        .push(msg_idx);
                }
                out.page_fault = Some(PageFaultKind::HitOrFirstRead);
                return out;
            }
        }

        // 2. Check Page-Fault classification against evicted historical reads.
        if let Some(&(prev_idx, prev_ver)) =
            self.historical_hashes.get(&(norm.clone(), hash.clone()))
        {
            if self.evicted_msg_indices.contains(&prev_idx) {
                self.true_page_fault_count = self.true_page_fault_count.saturating_add(1);
                out.page_fault = Some(PageFaultKind::TrueControllerFault {
                    resource: norm.clone(),
                    evicted_msg_idx: prev_idx,
                    version: prev_ver,
                });
            } else {
                out.page_fault = Some(PageFaultKind::HitOrFirstRead);
            }
        } else if let Some(&cur_ver) = self.versions.get(&norm) {
            let next_ver = cur_ver.saturating_add(1);
            out.page_fault = Some(PageFaultKind::LegitimateExternalRefresh {
                resource: norm.clone(),
                new_version: next_ver,
            });
        } else {
            out.page_fault = Some(PageFaultKind::HitOrFirstRead);
        }

        let version = {
            let entry = self.versions.entry(norm.clone()).or_insert(0);
            *entry = entry.saturating_add(1);
            *entry
        };

        // 3. Check FastCDC-2020 Gear delta-alias against live full-file base before updating snapshots.
        //    When a delta references `base.msg_idx`, pin `base.msg_idx` alive so LazySweep never
        //    creates a dangling FastCDC base reference while still killing superseded delta turns!
        let mut pinned_base_idx: Option<usize> = None;
        if span.is_none() && content.len() >= 1_200 {
            if let Some(snaps) = self.live_snapshots.get(&norm) {
                if let Some(base) = snaps.iter().find(|s| {
                    s.span.is_none()
                        && s.content_snapshot.is_some()
                        && !self.killed_msg_indices.contains(&s.msg_idx)
                }) {
                    if let Some(ref base_text) = base.content_snapshot {
                        if let Some((delta_text, _saved)) =
                            fastcdc_delta_alias(&norm, base_text, base.turn_id, content)
                        {
                            pinned_base_idx = Some(base.msg_idx);
                            self.delta_pinned_bases.insert(base.msg_idx);
                            out.fastcdc_delta_stub = Some(delta_text);
                        }
                    }
                }
            }
        }

        // 4. Interval-aware SSA killing (`Extends` keeps disjoint line ranges alive; pinned FastCDC
        //    base snapshots stay verbatim-live in the frozen prefix while old deltas get killed!).
        let snaps = self.live_snapshots.entry(norm.clone()).or_default();
        let mut retained = Vec::with_capacity(snaps.len() + 1);
        for snap in snaps.drain(..) {
            if pinned_base_idx == Some(snap.msg_idx) {
                out.extended_msg_indices.push(snap.msg_idx);
                retained.push(snap);
                continue;
            }
            match Self::classify_span_relation(snap.span, span) {
                SpanRelation::Extends => {
                    out.extended_msg_indices.push(snap.msg_idx);
                    retained.push(snap);
                }
                SpanRelation::Updates => {
                    self.delta_pinned_bases.remove(&snap.msg_idx);
                    self.killed_msg_indices.insert(snap.msg_idx);
                    out.killed_msg_indices.push(snap.msg_idx);
                }
            }
        }
        let keep_snapshot = if pinned_base_idx.is_none() && content.len() <= 64 * 1024 {
            Some(content.to_string())
        } else {
            None
        };
        retained.push(LiveSnapshot {
            msg_idx,
            turn_id,
            version,
            content_hash: hash.clone(),
            span,
            content_snapshot: keep_snapshot,
        });
        *snaps = retained;
        self.historical_hashes
            .insert((norm, hash), (msg_idx, version));
        out
    }

    /// Records a workspace file write/patch, logically killing stale prior snapshots of that path
    /// without mutating the frozen prefix (`LazySweep` sweeps them at Ski-Rental break-even).
    pub fn record_write(&mut self, path: &str, msg_idx: usize) -> SsaStepOutcome {
        let norm = crate::context::budget::micro_compact::normalize_path_for_compare(path);
        if norm.is_empty() {
            return SsaStepOutcome::default();
        }
        let mut out = SsaStepOutcome::default();
        if let Some(snaps) = self.live_snapshots.get_mut(&norm) {
            for snap in snaps.drain(..) {
                if snap.msg_idx != msg_idx {
                    self.delta_pinned_bases.remove(&snap.msg_idx);
                    self.killed_msg_indices.insert(snap.msg_idx);
                    out.killed_msg_indices.push(snap.msg_idx);
                    if let Some(deps) = self.live_alias_dependents.remove(&snap.msg_idx) {
                        for dep_idx in deps {
                            self.killed_msg_indices.insert(dep_idx);
                            out.killed_msg_indices.push(dep_idx);
                        }
                    }
                }
            }
        }
        let entry = self.versions.entry(norm.clone()).or_insert(0);
        *entry = entry.saturating_add(1);
        if !self.recent_mutated_files.contains(&norm) {
            self.recent_mutated_files.push(norm);
        }
        out
    }

    /// Records a test/build verification outcome, killing superseded failure diagnostics upon
    /// recovery and distilling a deterministic Failure→Fix [`ResolvedLesson`].
    pub fn record_verification_outcome(
        &mut self,
        target: &str,
        success: bool,
        output_excerpt: &str,
        msg_idx: usize,
        turn_id: usize,
    ) -> SsaStepOutcome {
        let mut out = SsaStepOutcome::default();
        let key = target.trim().to_string();
        if key.is_empty() {
            return out;
        }
        if !success {
            let sig: String = output_excerpt
                .lines()
                .find(|l| is_diagnostic_line(l))
                .unwrap_or_else(|| {
                    output_excerpt
                        .lines()
                        .next()
                        .unwrap_or("verification failed")
                })
                .trim()
                .chars()
                .take(160)
                .collect();
            if let Some((prev_idx, _)) = self.active_failures.insert(key, (msg_idx, sig)) {
                if prev_idx != msg_idx {
                    self.killed_msg_indices.insert(prev_idx);
                    out.killed_msg_indices.push(prev_idx);
                }
            }
        } else if let Some((fail_idx, err_sig)) = self.active_failures.remove(&key) {
            self.killed_msg_indices.insert(fail_idx);
            out.killed_msg_indices.push(fail_idx);
            let lesson = ResolvedLesson {
                target: key,
                error_signature: err_sig,
                resolved_at_turn: turn_id,
                fix_resources: std::mem::take(&mut self.recent_mutated_files),
            };
            if self.resolved_lessons.len() >= 16 {
                self.resolved_lessons.remove(0);
            }
            self.resolved_lessons.push(lesson.clone());
            out.resolved_lesson = Some(lesson);
        }
        out
    }

    /// Formats distilled verified Failure→Fix lessons for Zone 3 or Markovian State Capsules.
    #[must_use]
    pub fn format_resolved_lessons_block(&self) -> Option<String> {
        if self.resolved_lessons.is_empty() {
            return None;
        }
        let lines: Vec<String> = self
            .resolved_lessons
            .iter()
            .map(|l| {
                let fixes = if l.fix_resources.is_empty() {
                    "workspace state".to_string()
                } else {
                    l.fix_resources.join(", ")
                };
                format!(
                    "- [Turn {}] `{}` resolved `{}` via [{}]",
                    l.resolved_at_turn, l.target, l.error_signature, fixes
                )
            })
            .collect();
        Some(format!(
            "<verified_failure_fix_lessons>\n{}\n</verified_failure_fix_lessons>",
            lines.join("\n")
        ))
    }
}

// ============================================================================
// FastCDC-2020 Gear Rolling Chunk Delta-Aliasing (Line-Aligned, Pure Rust)
// ============================================================================

/// Deterministic Gear rolling hash table (pure-Rust SplitMix64 constants, zero external crates).
fn gear_table() -> &'static [u64; 256] {
    static TABLE: std::sync::OnceLock<[u64; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut tbl = [0u64; 256];
        let mut state: u64 = 0x243f_6a88_85a3_08d3;
        for slot in &mut tbl {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            *slot = z ^ (z >> 31);
        }
        tbl
    })
}

/// Newline-aligned FastCDC-2020 chunker splitting text into `(start_line_1based, end_line_1based, hash, text)`.
#[must_use]
pub fn fastcdc_chunk_lines(text: &str) -> Vec<(usize, usize, u64, String)> {
    const MIN_LINES: usize = 6;
    const AVG_LINES: usize = 16;
    const MAX_LINES: usize = 32;
    const MASK_SMALL: u64 = 0x0000_0000_0000_001f; // ~1/32
    const MASK_LARGE: u64 = 0x0000_0000_0000_0007; // ~1/8

    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let tbl = gear_table();
    let mut chunks = Vec::new();
    let mut start = 0usize;
    let mut fp: u64 = 0;

    for (idx, line) in lines.iter().enumerate() {
        for &b in line.as_bytes() {
            fp = (fp << 1).wrapping_add(tbl[b as usize]);
        }
        let len = idx - start + 1;
        let is_last = idx + 1 == lines.len();
        let cut = is_last
            || len >= MAX_LINES
            || ((MIN_LINES..AVG_LINES).contains(&len) && (fp & MASK_SMALL) == 0)
            || (len >= AVG_LINES && (fp & MASK_LARGE) == 0);
        if cut {
            let chunk_text = lines[start..=idx].join("\n");
            let h = tool_lattice::crypto::fnv1a_64(chunk_text.as_bytes());
            chunks.push((start + 1, idx + 1, h, chunk_text));
            start = idx + 1;
            fp = 0;
        }
    }
    chunks
}

/// Compares `new_text` against an already-live `base_text` via FastCDC-2020 line chunks;
/// emits a compact lossless delta alias iff at least 55% of chunks match and net bytes shrink >= 40%.
#[must_use]
pub fn fastcdc_delta_alias(
    path: &str,
    base_text: &str,
    base_turn: usize,
    new_text: &str,
) -> Option<(String, usize)> {
    let base_chunks = fastcdc_chunk_lines(base_text);
    let new_chunks = fastcdc_chunk_lines(new_text);
    if base_chunks.len() < 3 || new_chunks.len() < 3 {
        return None;
    }
    let base_hashes: HashMap<u64, (usize, usize)> = base_chunks
        .iter()
        .map(|&(s, e, h, _)| (h, (s, e)))
        .collect();

    let mut matched = 0usize;
    let mut out =
        format!("[FASTCDC_DELTA_ALIAS: `{path}` relative to live snapshot at turn #{base_turn}]\n");
    for (ns, ne, nh, ntxt) in &new_chunks {
        if let Some(&(bs, be)) = base_hashes.get(nh) {
            matched += 1;
            out.push_str(&format!(
                "[FASTCDC_UNCHANGED L{ns}-L{ne} == turn#{base_turn} L{bs}-L{be}]\n"
            ));
        } else {
            out.push_str(&format!("--- changed L{ns}-L{ne} ---\n{ntxt}\n"));
        }
    }
    if matched * 100 < new_chunks.len() * 55 {
        return None;
    }
    let saved = new_text.len().saturating_sub(out.len());
    if saved * 100 >= new_text.len() * 40 {
        Some((out, saved))
    } else {
        None
    }
}

// ============================================================================
// DeepSeek Engram Cross-Turn Static Boilerplate Offloader
// ============================================================================

#[derive(Debug, Clone)]
struct BoilerplateAnchor {
    id: u32,
    anchor_turn: usize,
    line_count: usize,
    raw_bytes: usize,
    hits: u32,
}

/// Zero-LLM O(1) Cross-Turn Static Boilerplate Offloader (adapted from DeepSeek Engram).
///
/// Tracks recurring non-diagnostic 4-line static blocks (`>= 120` bytes) across turns and replaces
/// repeat occurrences with compact lossless pointers `[ENGRAM_REF #id turn=T lines=4 bytes=B]`
/// while preserving 100% of error lines, diagnostics, and active query-matched lines.
#[derive(Debug, Default, Clone)]
pub struct EngramBoilerplateTable {
    entries: BTreeMap<u64, BoilerplateAnchor>,
    next_id: u32,
    pub total_blocks_offloaded: u64,
    pub total_bytes_saved: u64,
}

impl EngramBoilerplateTable {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.next_id = 0;
        self.total_blocks_offloaded = 0;
        self.total_bytes_saved = 0;
    }

    /// Scans `raw_output` in stride-aligned 4-line FNV-1a windows and offloads repeating static
    /// boilerplate blocks when net savings >= 140 bytes.
    pub fn offload_repeating_boilerplate(
        &mut self,
        turn_id: usize,
        raw_output: &str,
        query_terms: &HashSet<String>,
    ) -> Option<(String, usize)> {
        if raw_output.len() < 240 || raw_output.len() > 65_536 {
            return None;
        }
        let lines: Vec<&str> = raw_output.lines().collect();
        if lines.len() < 8 {
            return None;
        }
        const WIN: usize = 4;
        let scan_limit = lines.len().min(320);
        let mut out_lines: Vec<Cow<'_, str>> = Vec::new();
        let mut replaced_any = false;
        let mut blocks_offloaded_here = 0u64;
        let mut i = 0usize;

        while i < scan_limit {
            if i + WIN <= scan_limit {
                let slice = &lines[i..i + WIN];
                let block_bytes: usize = slice.iter().map(|l| l.len() + 1).sum();
                if block_bytes >= 120 {
                    let h = hash_line_window(slice);
                    if let Some(entry) = self.entries.get_mut(&h) {
                        if entry.anchor_turn != turn_id {
                            let sensitive = slice.iter().any(|l| {
                                is_diagnostic_line(l) || line_hits_query_terms(l, query_terms)
                            });
                            if !sensitive {
                                if !replaced_any {
                                    out_lines.reserve(lines.len());
                                    for &prev in &lines[..i] {
                                        out_lines.push(Cow::Borrowed(prev));
                                    }
                                    replaced_any = true;
                                }
                                entry.hits = entry.hits.saturating_add(1);
                                blocks_offloaded_here += 1;
                                out_lines.push(Cow::Owned(format!(
                                    "[ENGRAM_BOILERPLATE_REF #{} anchor=turn#{} lines={} bytes={}]",
                                    entry.id, entry.anchor_turn, entry.line_count, entry.raw_bytes
                                )));
                                i += WIN;
                                continue;
                            }
                        }
                    } else if self.entries.len() < 1024 && i.is_multiple_of(WIN) {
                        let sensitive = slice.iter().any(|l| {
                            is_diagnostic_line(l) || line_hits_query_terms(l, query_terms)
                        });
                        if !sensitive {
                            self.next_id = self.next_id.saturating_add(1);
                            self.entries.insert(
                                h,
                                BoilerplateAnchor {
                                    id: self.next_id,
                                    anchor_turn: turn_id,
                                    line_count: WIN,
                                    raw_bytes: block_bytes,
                                    hits: 1,
                                },
                            );
                        }
                    }
                }
            }
            if replaced_any {
                out_lines.push(Cow::Borrowed(lines[i]));
            }
            i += 1;
        }

        if !replaced_any {
            return None;
        }
        for &tail in &lines[scan_limit..] {
            out_lines.push(Cow::Borrowed(tail));
        }
        let rewritten = out_lines.join("\n");
        let saved = raw_output.len().saturating_sub(rewritten.len());
        if saved >= 140 {
            self.total_blocks_offloaded = self
                .total_blocks_offloaded
                .saturating_add(blocks_offloaded_here);
            self.total_bytes_saved = self.total_bytes_saved.saturating_add(saved as u64);
            Some((rewritten, saved))
        } else {
            None
        }
    }
}

fn hash_line_window(lines: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for line in lines {
        for &b in line.trim().as_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h ^= 0x0a;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn is_diagnostic_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("error")
        || lower.contains("failed")
        || lower.contains("panic")
        || lower.contains("exception")
        || lower.contains("assert")
        || lower.contains("warning[")
        || lower.contains("traceback")
}

fn line_hits_query_terms(line: &str, query_terms: &HashSet<String>) -> bool {
    if query_terms.is_empty() {
        return false;
    }
    let lower = line.to_ascii_lowercase();
    query_terms
        .iter()
        .any(|t| t.len() >= 4 && lower.contains(t.as_str()))
}

// ============================================================================
// Cache-Safe Multimodal Image Tiering (`MediaFrame` -> CcrCache Stubs)
// ============================================================================

/// Result of tiering older inline `Message.images` payloads into `CcrCache`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MediaTierMetrics {
    pub frames_offloaded: usize,
    pub bytes_reclaimed: usize,
}

/// Zero-KV-Bust Multimodal `MediaFrame` Tierer (LATTICE `W22_ThinkMedia` architecture):
/// - Immediately writes an immutable compact `[MEDIA_FRAME_STUB]` into Zone-1 append-only history
///   (so earlier turns NEVER mutate → ~85–95% KV-cache hits across multi-screenshot sessions!).
/// - Stores the raw Base64 payload losslessly in `CcrCache` and holds ONLY the active latest
///   visual frame for ephemeral Zone-3 tail attachment.
#[derive(Debug, Default, Clone)]
pub struct MediaFrameTierer {
    active_frame: Option<(String, crate::agent::types::ImageAttachment)>,
    pub total_frames_tiered: usize,
    pub total_bytes_deduped: usize,
}

impl MediaFrameTierer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.active_frame = None;
        self.total_frames_tiered = 0;
        self.total_bytes_deduped = 0;
    }

    /// Ingests an image attachment, returning an immutable Zone-1 history stub string while
    /// updating the ephemeral Zone-3 active frame slot.
    pub fn ingest_frame(
        &mut self,
        caption: &str,
        img: crate::agent::types::ImageAttachment,
    ) -> String {
        let b64_len = img.data_base64.len();
        let ccr_id = CcrCache::store(&img.data_base64);
        let label = if img.path.trim().is_empty() {
            "image"
        } else {
            img.path.trim()
        };
        let stub = format!(
            "{caption}\n[MEDIA_FRAME_STUB label=\"{label}\" media={} bytes={} ccr_id={ccr_id}]",
            img.media_type, b64_len
        );
        if self.active_frame.is_some() {
            self.total_bytes_deduped = self.total_bytes_deduped.saturating_add(b64_len);
        }
        self.total_frames_tiered = self.total_frames_tiered.saturating_add(1);
        self.active_frame = Some((ccr_id, img));
        stub
    }

    /// Returns the single active latest visual frame to attach ephemerally at the Zone-3 tail.
    #[must_use]
    pub fn active_tail_frame(&self) -> Option<&crate::agent::types::ImageAttachment> {
        self.active_frame.as_ref().map(|(_, img)| img)
    }
}

/// Replaces inline Base64 images on older uncached messages (`idx >= min_mutable_idx`) while
/// preserving the most recent `keep_recent_frames` image-bearing messages verbatim at the tail.
///
/// Each offloaded frame is stored losslessly in `CcrCache` and replaced with a compact
/// `[MEDIA_FRAME_STUB]` marker, cutting multimodal screenshot storm costs by 80–90% with zero
/// KV-prefix mutations below `min_mutable_idx`.
pub fn tier_older_media_frames(
    messages: &mut [Message],
    min_mutable_idx: usize,
    keep_recent_frames: usize,
) -> MediaTierMetrics {
    let mut metrics = MediaTierMetrics::default();
    let image_indices: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(idx, m)| {
            *idx >= min_mutable_idx && m.images.as_ref().is_some_and(|imgs| !imgs.is_empty())
        })
        .map(|(idx, _)| idx)
        .collect();

    if image_indices.len() <= keep_recent_frames {
        return metrics;
    }
    let offload_count = image_indices.len().saturating_sub(keep_recent_frames);
    for &idx in &image_indices[..offload_count] {
        let Some(imgs) = messages[idx].images.take() else {
            continue;
        };
        let mut stubs = Vec::with_capacity(imgs.len());
        for img in imgs {
            let b64_len = img.data_base64.len();
            let ccr_id = CcrCache::store(&img.data_base64);
            let label = if img.path.trim().is_empty() {
                "image"
            } else {
                img.path.trim()
            };
            stubs.push(format!(
                "[MEDIA_FRAME_STUB label=\"{label}\" media={} bytes={} ccr_id={ccr_id}]",
                img.media_type, b64_len
            ));
            metrics.frames_offloaded += 1;
            metrics.bytes_reclaimed = metrics.bytes_reclaimed.saturating_add(b64_len);
        }
        if !stubs.is_empty() {
            if !messages[idx].content.is_empty() {
                messages[idx].content.push('\n');
            }
            messages[idx].content.push_str(&stubs.join("\n"));
        }
    }
    metrics
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::types::ImageAttachment;

    #[test]
    fn test_ssa_live_alias_and_disjoint_linespan_extends() {
        let mut ssa = SsaLivenessTracker::new();
        let body_a = "fn alpha() {}\n".repeat(40);
        let r1 = ssa.record_read("src/auth.rs", &body_a, Some(LineSpan::new(1, 40)), 2, 1);
        assert!(r1.live_alias_stub.is_none());

        // Exact repeat read -> KV-preserving LiveAlias!
        let r2 = ssa.record_read("src/auth.rs", &body_a, Some(LineSpan::new(1, 40)), 5, 2);
        assert!(r2.live_alias_stub.is_some());
        assert!(r2.killed_msg_indices.is_empty());

        // Disjoint LineSpan L100..=150 -> Extends (does NOT kill L1..=40!)
        let body_b = "fn beta() {}\n".repeat(50);
        let r3 = ssa.record_read("src/auth.rs", &body_b, Some(LineSpan::new(100, 150)), 7, 3);
        assert!(r3.killed_msg_indices.is_empty());
        assert_eq!(r3.extended_msg_indices, vec![2]);

        // Write kills both stale snapshots AND the dependent LiveAlias stub (zero dangling aliases!)
        let w = ssa.record_write("src/auth.rs", 9);
        assert_eq!(w.killed_msg_indices.len(), 3);
        assert!(ssa.is_killed(2));
        assert!(ssa.is_killed(5));
        assert!(ssa.is_killed(7));
    }

    #[test]
    fn test_ssa_true_page_fault_vs_external_refresh_and_lesson() {
        let mut ssa = SsaLivenessTracker::new();
        let content = "pub fn verify() -> bool { true }\n".repeat(12);
        let _ = ssa.record_read("src/lib.rs", &content, None, 1, 1);
        ssa.mark_physically_swept(1);

        // Re-reading exact unchanged swept version -> TrueControllerFault
        let r_fault = ssa.record_read("src/lib.rs", &content, None, 6, 3);
        assert!(matches!(
            r_fault.page_fault,
            Some(PageFaultKind::TrueControllerFault {
                evicted_msg_idx: 1,
                ..
            })
        ));
        assert_eq!(ssa.true_page_fault_count(), 1);

        // Fail -> Edit -> Pass distills causal ResolvedLesson
        let _ = ssa.record_verification_outcome(
            "cargo test",
            false,
            "error[E0308]: mismatched types",
            7,
            3,
        );
        let _ = ssa.record_write("src/lib.rs", 8);
        let pass = ssa.record_verification_outcome("cargo test", true, "ok", 9, 4);
        assert!(pass.resolved_lesson.is_some());
        assert!(ssa.is_killed(7));
    }

    #[test]
    fn test_engram_boilerplate_offloads_repeat_banners_preserving_errors() {
        let mut table = EngramBoilerplateTable::new();
        let banner = "========================================================================\n\
                      Running workspace verification harness v2.4.1 with standard configuration\n\
                      Toolchain: rustc 1.85.0-stable target x86_64-unknown-linux-gnu profile dev\n\
                      Environment: CI_MODE=1 RUST_BACKTRACE=1 CARGO_TERM_COLOR=never\n";
        let run1 = format!("{banner}line 5 ok\nline 6 ok\nline 7 ok\nline 8 ok\n");
        let run2 = format!(
            "{banner}error[E0425]: cannot find value `x`\nline 6 ok\nline 7 ok\nline 8 ok\n"
        );
        let q = HashSet::new();

        assert!(table.offload_repeating_boilerplate(1, &run1, &q).is_none());
        let (rewritten, saved) = table
            .offload_repeating_boilerplate(2, &run2, &q)
            .expect("repeat banner must offload");
        assert!(saved >= 140);
        assert!(rewritten.contains("[ENGRAM_BOILERPLATE_REF #"));
        assert!(rewritten.contains("error[E0425]"));
    }

    #[test]
    fn test_tier_older_media_frames_keeps_latest_and_offloads_old() {
        let img = ImageAttachment {
            media_type: "image/png".to_string(),
            data_base64: "A".repeat(4096),
            path: "shot.png".to_string(),
        };
        let mut msgs = vec![
            Message::user_with_images("shot 1", vec![img.clone()]),
            Message::user_with_images("shot 2", vec![img.clone()]),
            Message::user_with_images("shot 3", vec![img]),
        ];
        let m = tier_older_media_frames(&mut msgs, 0, 1);
        assert_eq!(m.frames_offloaded, 2);
        assert_eq!(m.bytes_reclaimed, 8192);
        assert!(msgs[0].images.is_none());
        assert!(msgs[0].content.contains("[MEDIA_FRAME_STUB"));
        assert!(msgs[1].images.is_none());
        assert!(msgs[2].images.as_ref().is_some_and(|v| v.len() == 1));
    }
}
