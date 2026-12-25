//! Unified Continuous Capacity Model & PACMS Submodular Knapsack Prompt Allocator.
//!
//! Replaces brittle LLM-vs-SLM forks, hardcoded model-name allowlists, and raw byte truncation
//! with a single mathematically continuous allocation pipeline grounded in:
//! - **PACMS** (*Submodular Context Selection as a Pluggable Engine for LLM Agents*, 2026):
//!   greedy marginal-utility-per-token selection over indivisible semantic atoms with submodular
//!   diminishing returns across redundancy groups.
//! - **VOI Budget Control** (*Inference-Time Budget Control for LLM Agents*, 2026):
//!   allocating scarce context units by Value-of-Information density $\Delta F(u \mid S) / \text{tokens}(u)$.
//! - **Chroma Context Rot** (2025/2026): sublinear effective working-memory scaling
//!   $C_{\text{eff}}(C, P)$ over context window $C$ and model parameter scale $P$.
//!
//! Every model — from a `350M` or `1.7B` local GGUF model on CPU up to a `1M`-context frontier
//! cloud model — flows through the exact same algorithm with deterministic `order_rank` sorting
//! for 100% Zone-0 KV-cache prefix stability.

use crate::context::budget::compressor::ContextCompressor;
use std::collections::HashMap;

/// Continuous capacity envelope derived purely from objective runtime telemetry
/// (effective context window $C$ and optional parameter scale $P_B$ in billions).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContextCapacityModel {
    /// Active context window length in tokens (from live server `/props`, `/v1/models`, or catalog).
    pub context_window: usize,
    /// Optional parameter count in billions (from `/v1/models` `meta.n_params` or model tag).
    pub param_billions: Option<f64>,
    /// Continuous normalized working-memory capacity score $\kappa \in [0.08, 1.25]$.
    pub capacity_factor: f64,
    /// Zone-0 (session-frozen system prompt) token budget.
    pub zone0_budget_tokens: usize,
    /// Active tool schema token budget.
    pub tool_schema_budget_tokens: usize,
    /// Maximum active tool count before `tool-lattice` / budget pruning.
    pub max_active_tools: usize,
    /// Per-tool quantized schema projection budget in tokens (bucketed to 32-token steps for caching).
    pub per_tool_budget_tokens: usize,
    /// Zone-3 (per-turn recency / enrichment) token budget.
    pub zone3_budget_tokens: usize,
    /// Recommended upper bound for per-completion `max_tokens` to prevent runaway decode loops.
    pub recommended_max_output_tokens: usize,
}

impl ContextCapacityModel {
    /// Computes the unified continuous capacity envelope from `(context_window, param_billions)`.
    ///
    /// - Context scaling: $\text{ctx\_scale} = \text{clamp}(\ln(1 + C / 4096) / \ln(33), 0.25, 1.35)$
    /// - Parameter scaling: $\beta(P_B) = \text{clamp}(\ln(1 + P_B) / \ln(71), 0.16, 1.0)$ when known,
    ///   else `1.0` (e.g., frontier cloud endpoints without disclosed parameter counts).
    #[must_use]
    pub fn from_telemetry(context_window: usize, param_billions: Option<f64>) -> Self {
        let clamped_ctx = context_window.max(4096);
        let c_units = (clamped_ctx as f64) / 4096.0;
        let ctx_scale = ((1.0 + c_units).ln() / 33.0_f64.ln()).clamp(0.25, 1.35);

        let param_scale = match param_billions {
            Some(p) if p.is_finite() && p > 0.0 => {
                ((1.0 + p).ln() / 71.0_f64.ln()).clamp(0.16, 1.0)
            }
            _ => 1.0,
        };

        let cap = (ctx_scale * param_scale).clamp(0.08, 1.25);

        // Smooth power-law budgets (no binary LLM/SLM step functions)
        let zone0_budget_tokens = (200.0 + 5200.0 * cap.powf(1.3)).round() as usize;
        let tool_schema_budget_tokens = (380.0 + 4800.0 * cap.powf(1.2)).round() as usize;
        let max_active_tools = (6.0 + 19.0 * cap).round().clamp(6.0, 26.0) as usize;
        let raw_per_tool = (tool_schema_budget_tokens / max_active_tools.max(1)).clamp(96, 384);
        // Quantize per-tool budget to nearest 32-token bucket (floor 96) so projections cache deterministically
        let per_tool_budget_tokens = (((raw_per_tool + 16) / 32) * 32).max(96);
        let zone3_budget_tokens = (80.0 + 2400.0 * cap.powf(1.3)).round() as usize;
        let recommended_max_output_tokens =
            ((1536.0 + 32_768.0 * cap.powf(1.8)).round() as usize).clamp(1024, clamped_ctx / 2);

        Self {
            context_window: clamped_ctx,
            param_billions,
            capacity_factor: cap,
            zone0_budget_tokens,
            tool_schema_budget_tokens,
            max_active_tools,
            per_tool_budget_tokens,
            zone3_budget_tokens,
            recommended_max_output_tokens,
        }
    }

    /// Continuous VOI attention-dilution shadow price $\lambda(\kappa) = 0.35 \cdot (1 - \kappa)^2$
    /// (VOI Budget Control, 2026): prevents low-value boilerplate from stuffing spare prompt budget
    /// on smaller working-memory capacities while smoothly approaching `0.0` at frontier capacity.
    #[must_use]
    pub fn zone0_min_voi_density(&self) -> f64 {
        let deficit = (1.0 - self.capacity_factor).max(0.0);
        0.35 * deficit * deficit
    }

    /// Continuous tool utility-density shadow price $\lambda_{\text{tool}}(\kappa) = 0.12 \cdot (1 - \kappa)^2$:
    /// admits mandatory workspace primitives + `tool-lattice` semantic hits + explicit activations at
    /// every scale, while smoothly admitting secondary core tools as working-memory capacity rises.
    #[must_use]
    pub fn tool_min_utility_density(&self) -> f64 {
        let deficit = (1.0 - self.capacity_factor).max(0.0);
        0.12 * deficit * deficit
    }

    /// Clamps a configured `max_tokens` ceiling against the model's continuous capacity curve
    /// without overriding explicit small user overrides (e.g., if user set `max_tokens = 1024`).
    #[must_use]
    pub fn effective_max_tokens(&self, configured_max_tokens: usize) -> usize {
        if configured_max_tokens == 0 {
            return self.recommended_max_output_tokens;
        }
        configured_max_tokens
            .min(self.recommended_max_output_tokens)
            .max(512)
    }

    /// Scales Zone-3 recency budget gently by query signal energy $E(q)$:
    /// low-energy queries (greetings, single-file lookups) naturally use a tighter recency envelope
    /// for EVERY model (both cloud LLMs and local SLMs), eliminating attention dilution.
    #[must_use]
    pub fn zone3_budget_for_energy(&self, task_energy: usize) -> usize {
        let energy_scale = ((1.0 + task_energy as f64).ln() / 7.0_f64.ln()).clamp(0.25, 1.0);
        ((self.zone3_budget_tokens as f64) * energy_scale)
            .round()
            .max(64.0) as usize
    }
}

/// Indivisible, grammatically complete semantic prompt unit competing in the PACMS knapsack.
///
/// Atoms are NEVER sliced mid-sentence or mid-tag: an atom is either included whole or deferred
/// cleanly, preserving semantic coherence and markdown/XML structural validity.
#[derive(Debug, Clone)]
pub struct PromptAtom {
    /// Stable identifier for telemetry and deduplication.
    pub id: String,
    /// Deterministic emission rank (selected atoms are sorted ascending by `order_rank` for
    /// 100% byte-identical KV-cache prefix stability).
    pub order_rank: usize,
    /// Redundancy group key for submodular diminishing returns ($v / (1 + \gamma \cdot n_{\text{group}})$).
    pub redundancy_group: &'static str,
    /// Base Value-of-Information score in $(0.0, \infty)$.
    pub base_voi: f64,
    /// Mandatory kernel atoms are always admitted first regardless of budget.
    pub mandatory: bool,
    /// Exact token cost computed once at construction.
    pub tokens: usize,
    /// Self-contained prompt text (complete paragraph / section / XML block).
    pub content: String,
}

impl PromptAtom {
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        order_rank: usize,
        redundancy_group: &'static str,
        base_voi: f64,
        mandatory: bool,
        content: impl Into<String>,
    ) -> Self {
        let content = content.into();
        let tokens = ContextCompressor::count_tokens_fast(&content).max(1);
        Self {
            id: id.into(),
            order_rank,
            redundancy_group,
            base_voi,
            mandatory,
            tokens,
            content,
        }
    }
}

/// Result of a PACMS submodular knapsack allocation pass.
#[derive(Debug, Clone)]
pub struct KnapsackAllocation {
    /// Assembled prompt text in deterministic `order_rank` order.
    pub text: String,
    /// Total estimated tokens of all selected atoms.
    pub used_tokens: usize,
    /// Identifiers of selected atoms (in emission order).
    pub selected_ids: Vec<String>,
    /// Identifiers of candidate atoms deferred due to budget or low marginal VOI density.
    pub deferred_ids: Vec<String>,
}

/// Greedy Submodular Knapsack Prompt Assembler (PACMS + VOI).
///
/// Maximizes $F(S) = \sum_{u \in S} \frac{\text{VOI}(u)}{1 + \gamma \cdot c_{\text{group}}(u, S)}$
/// subject to $\sum_{u \in S} \text{tokens}(u) \le B$, using density $\Delta F(u \mid S) / \text{tokens}(u)$
/// with $\gamma = 0.65$ diminishing-returns penalty across overlapping redundancy groups.
pub struct PromptKnapsackAssembler;

impl PromptKnapsackAssembler {
    /// Submodular diminishing-returns factor for items sharing a `redundancy_group`.
    const GROUP_DIMINISHING_GAMMA: f64 = 0.65;

    /// Solves the budget-constrained submodular selection over `atoms` under `budget_tokens`,
    /// preserving all `mandatory` atoms and emitting selected atoms in ascending `order_rank`.
    #[must_use]
    pub fn assemble(
        atoms: Vec<PromptAtom>,
        budget_tokens: usize,
        separator: &str,
    ) -> KnapsackAllocation {
        Self::assemble_with_min_density(atoms, budget_tokens, 0.0, separator)
    }

    /// Solves the VOI-thresholded submodular knapsack over `atoms` under `budget_tokens`:
    /// optional atoms are only admitted when their marginal VOI density
    /// $\Delta F(u \mid S) / \text{tokens}(u) \ge \text{min\_voi\_density}$, preventing low-signal
    /// boilerplate from diluting attention simply because budget headroom exists.
    #[must_use]
    pub fn assemble_with_min_density(
        atoms: Vec<PromptAtom>,
        budget_tokens: usize,
        min_voi_density: f64,
        separator: &str,
    ) -> KnapsackAllocation {
        let mut selected: Vec<PromptAtom> = Vec::with_capacity(atoms.len());
        let mut remaining: Vec<PromptAtom> = Vec::with_capacity(atoms.len());
        let mut group_counts: HashMap<&'static str, usize> = HashMap::new();
        let mut used_tokens: usize = 0;

        for atom in atoms {
            if atom.content.trim().is_empty() {
                continue;
            }
            if atom.mandatory {
                used_tokens = used_tokens.saturating_add(atom.tokens);
                *group_counts.entry(atom.redundancy_group).or_insert(0) += 1;
                selected.push(atom);
            } else {
                remaining.push(atom);
            }
        }

        // Greedy marginal-VOI-per-token selection (Nemhauser-Wolsey / PACMS knapsack + VOI shadow price)
        while !remaining.is_empty() {
            let headroom = budget_tokens.saturating_sub(used_tokens);
            let mut best_idx: Option<usize> = None;
            let mut best_density: f64 = min_voi_density;

            for (idx, atom) in remaining.iter().enumerate() {
                if atom.tokens > headroom {
                    continue;
                }
                let group_n = *group_counts.get(atom.redundancy_group).unwrap_or(&0) as f64;
                let marginal_voi = atom.base_voi / (1.0 + Self::GROUP_DIMINISHING_GAMMA * group_n);
                let density = marginal_voi / (atom.tokens as f64).max(1.0);
                if density > best_density {
                    best_density = density;
                    best_idx = Some(idx);
                }
            }

            let Some(chosen_idx) = best_idx else {
                break;
            };
            let chosen = remaining.swap_remove(chosen_idx);
            used_tokens = used_tokens.saturating_add(chosen.tokens);
            *group_counts.entry(chosen.redundancy_group).or_insert(0) += 1;
            selected.push(chosen);
        }

        // Sort deterministically by `order_rank` (then `id`) for 100% KV-cache prefix invariance
        selected.sort_by(|a, b| {
            a.order_rank
                .cmp(&b.order_rank)
                .then_with(|| a.id.cmp(&b.id))
        });

        let selected_ids: Vec<String> = selected.iter().map(|a| a.id.clone()).collect();
        let mut deferred_ids: Vec<String> = remaining.into_iter().map(|a| a.id).collect();
        deferred_ids.sort();

        let text = selected
            .into_iter()
            .map(|a| a.content.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(separator);

        KnapsackAllocation {
            text,
            used_tokens,
            selected_ids,
            deferred_ids,
        }
    }

    /// Splits a Markdown document (e.g. `.minicode/minicode.md` project rules) into indivisible
    /// section-level `PromptAtom` units at heading boundaries (`#` / `##` / `###`) so rules are
    /// selected cleanly by section under tight budgets instead of arbitrary mid-sentence byte slicing.
    #[must_use]
    pub fn split_markdown_sections_into_atoms(
        markdown: &str,
        id_prefix: &str,
        base_order_rank: usize,
        redundancy_group: &'static str,
        base_voi: f64,
    ) -> Vec<PromptAtom> {
        let mut sections: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut in_fence = false;

        for line in markdown.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                in_fence = !in_fence;
            }
            let is_heading = !in_fence
                && (trimmed.starts_with("# ")
                    || trimmed.starts_with("## ")
                    || trimmed.starts_with("### "));
            if is_heading && !current.trim().is_empty() {
                sections.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push('\n');
            }
            current.push_str(line);
        }
        if !current.trim().is_empty() {
            sections.push(current);
        }

        sections
            .into_iter()
            .enumerate()
            .map(|(i, sec)| {
                // Early top-level sections carry slightly higher positional VOI decay
                let positional_voi = base_voi / (1.0 + 0.15 * (i as f64));
                PromptAtom::new(
                    format!("{id_prefix}_{i}"),
                    base_order_rank + i,
                    redundancy_group,
                    positional_voi,
                    false,
                    sec,
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_capacity_model_scales_smoothly_and_monotonically_from_slm_to_frontier() {
        let m_350m = ContextCapacityModel::from_telemetry(32_768, Some(0.35));
        let m_1_7b = ContextCapacityModel::from_telemetry(32_768, Some(1.73));
        let m_8b = ContextCapacityModel::from_telemetry(32_768, Some(8.0));
        let m_24b = ContextCapacityModel::from_telemetry(32_768, Some(24.0));
        let m_cloud_128k = ContextCapacityModel::from_telemetry(128_000, None);
        let m_cloud_200k = ContextCapacityModel::from_telemetry(200_000, None);

        assert!(m_350m.capacity_factor < m_1_7b.capacity_factor);
        assert!(m_1_7b.capacity_factor < m_8b.capacity_factor);
        assert!(m_8b.capacity_factor < m_24b.capacity_factor);
        assert!(m_24b.capacity_factor < m_cloud_128k.capacity_factor);
        assert!(m_cloud_128k.capacity_factor < m_cloud_200k.capacity_factor);

        // 1.7B model gets lean budgets automatically without any hardcoded model name
        assert!(m_1_7b.zone0_budget_tokens < 800);
        assert!(m_1_7b.tool_schema_budget_tokens < 1_000);
        assert!(m_1_7b.max_active_tools <= 9);
        assert!(m_1_7b.per_tool_budget_tokens >= 96);
        // Cloud 200K model gets generous budgets automatically
        assert!(m_cloud_200k.zone0_budget_tokens > 5_000);
        assert!(m_cloud_200k.max_active_tools >= 25);
        assert!(m_cloud_200k.recommended_max_output_tokens >= 32_768);
    }

    #[test]
    fn test_pacms_submodular_knapsack_prefers_diverse_high_voi_atoms_and_preserves_order() {
        let kernel = PromptAtom::new("kernel", 0, "core", 100.0, true, "Core kernel rules.");
        let workflow_a = PromptAtom::new(
            "workflow_a",
            10,
            "workflow",
            30.0,
            false,
            "Workflow essay alpha. ".repeat(20),
        );
        let workflow_b = PromptAtom::new(
            "workflow_b",
            11,
            "workflow",
            29.0,
            false,
            "Workflow essay bravo. ".repeat(20),
        );
        let rules = PromptAtom::new(
            "rules",
            5,
            "project_rules",
            25.0,
            false,
            "Project build rules. ".repeat(20),
        );

        // Budget fits kernel + exactly 2 essays (not all 3): submodular diminishing returns
        // (gamma = 0.65) lowers `workflow_b`'s marginal VOI after `workflow_a` is picked,
        // so PACMS selects `workflow_a` + `rules` (diverse groups) over `workflow_a` + `workflow_b`.
        let budget = kernel.tokens + workflow_a.tokens + rules.tokens;
        let alloc = PromptKnapsackAssembler::assemble(
            vec![kernel, workflow_a, workflow_b, rules],
            budget,
            "\n\n",
        );
        assert!(alloc.selected_ids.contains(&"kernel".to_string()));
        assert!(alloc.selected_ids.contains(&"workflow_a".to_string()));
        assert!(alloc.selected_ids.contains(&"rules".to_string()));
        assert!(alloc.deferred_ids.contains(&"workflow_b".to_string()));
        // Deterministic emission order by `order_rank`: kernel (0) -> rules (5) -> workflow_a (10)
        assert_eq!(alloc.selected_ids, vec!["kernel", "rules", "workflow_a"]);
    }

    #[test]
    fn test_markdown_section_splitter_keeps_code_fences_intact() {
        let md = "# Rules\nUse Result.\n```rust\n// # not a heading\nfn ok() {}\n```\n## Testing\nRun forge test.";
        let atoms = PromptKnapsackAssembler::split_markdown_sections_into_atoms(
            md,
            "rules",
            10,
            "project_rules",
            40.0,
        );
        assert_eq!(atoms.len(), 2);
        assert!(atoms[0].content.contains("// # not a heading"));
        assert!(atoms[1].content.starts_with("## Testing"));
    }
}
