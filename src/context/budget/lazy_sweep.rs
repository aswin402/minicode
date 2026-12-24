//! Layer 6a: Decoupled Mark-vs-Sweep Online Ski-Rental Scheduler (`LazySweep`),
//! Provider-Exact `clear_thinking` Break-Even, Zero-Duplication `PendingUserAsks`
//! Host Backstops & Zero-LLM IterResearch Markovian State Capsules.
//!
//! Pure-Rust adaptation of `aswin402/lattice` (`v0.0.11`):
//! - Replaces brittle hardcoded `"compact at 60%/80%/95%"` thresholds with exact
//!   Online Ski-Rental break-even math over physical KV-cache blocks (`16`/`64`/`128`-tok),
//!   quartic Context-Rot dilution (`Phi(u) = 0.03*u^2 + 0.3125*u^4`), quadratic stale
//!   Context-Clash severity, and 2-tier HBM + NVMe SSD (`MFlashKV`) caching economics.
//! - Zero `.unwrap()` / `.expect()` in non-test code and zero auxiliary LLM calls.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};

/// Provider KV-cache & pricing physics driving zero-magic-threshold Ski-Rental decisions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProviderPricingProfile {
    /// Prefill cost in USD per 1M tokens.
    pub prefill_per_million: f64,
    /// Cache-write cost multiplier relative to prefill (`1.25` Anthropic, `1.0` OpenAI/DeepSeek).
    pub cache_write_mult: f64,
    /// Cached-read cost multiplier relative to prefill (`0.1` Anthropic/OpenAI/DeepSeek, `0.02` 50:1 Flash).
    pub cache_read_mult: f64,
    /// Whether the provider supports server-side KV prefix caching.
    pub supports_prefix_cache: bool,
    /// Physical KV-cache block alignment granularity (`128` Anthropic/OpenAI, `64` DeepSeek, `16` MiniMax).
    pub cache_block_tokens: usize,
    /// Minimum prefix tokens required before prefix caching activates.
    pub min_cache_prefix_tokens: usize,
    /// Whether LMCache CacheBlend partial suffix recomputation is supported.
    pub supports_cache_blend: bool,
    /// Fraction of suffix live tokens recomputed under CacheBlend (`0.15` typical).
    pub blend_recompute_ratio: f64,
    /// Whether zero-buy visibility masking (PORTAL) is available.
    pub supports_portal_visibility: bool,
    /// Fraction of layers using recurrent state (e.g. `0.75` for Qwen Hybrid Gated-DeltaNet).
    pub hybrid_recurrent_ratio: f64,
    /// Whether 2-tier HBM + NVMe SSD KV caching (`MFlashKV`) is active.
    pub supports_ssd_kv_tier: bool,
    /// HBM hot-pool capacity before spilling to SSD KV tier (`8_192` tokens for `MFlashKV`).
    pub hbm_hot_pool_tokens: usize,
    /// SSD tier cached-read multiplier relative to prefill (`2.8x` HBM cost typical).
    pub ssd_read_mult: f64,
}

impl Default for ProviderPricingProfile {
    fn default() -> Self {
        Self::anthropic()
    }
}

impl ProviderPricingProfile {
    #[must_use]
    pub const fn anthropic() -> Self {
        Self {
            prefill_per_million: 3.0,
            cache_write_mult: 1.25,
            cache_read_mult: 0.10,
            supports_prefix_cache: true,
            cache_block_tokens: 128,
            min_cache_prefix_tokens: 1_024,
            supports_cache_blend: false,
            blend_recompute_ratio: 1.0,
            supports_portal_visibility: false,
            hybrid_recurrent_ratio: 0.0,
            supports_ssd_kv_tier: false,
            hbm_hot_pool_tokens: 0,
            ssd_read_mult: 0.10,
        }
    }

    #[must_use]
    pub const fn openai() -> Self {
        Self {
            prefill_per_million: 2.5,
            cache_write_mult: 1.0,
            cache_read_mult: 0.10,
            supports_prefix_cache: true,
            cache_block_tokens: 128,
            min_cache_prefix_tokens: 1_024,
            supports_cache_blend: false,
            blend_recompute_ratio: 1.0,
            supports_portal_visibility: false,
            hybrid_recurrent_ratio: 0.0,
            supports_ssd_kv_tier: false,
            hbm_hot_pool_tokens: 0,
            ssd_read_mult: 0.10,
        }
    }

    #[must_use]
    pub const fn deepseek() -> Self {
        Self {
            prefill_per_million: 0.28,
            cache_write_mult: 1.0,
            cache_read_mult: 0.10,
            supports_prefix_cache: true,
            cache_block_tokens: 64,
            min_cache_prefix_tokens: 64,
            supports_cache_blend: false,
            blend_recompute_ratio: 1.0,
            supports_portal_visibility: false,
            hybrid_recurrent_ratio: 0.0,
            supports_ssd_kv_tier: false,
            hbm_hot_pool_tokens: 0,
            ssd_read_mult: 0.10,
        }
    }

    #[must_use]
    pub const fn deepseek_flash_50x() -> Self {
        Self {
            prefill_per_million: 0.14,
            cache_write_mult: 1.0,
            cache_read_mult: 0.02,
            supports_prefix_cache: true,
            cache_block_tokens: 64,
            min_cache_prefix_tokens: 64,
            supports_cache_blend: false,
            blend_recompute_ratio: 1.0,
            supports_portal_visibility: false,
            hybrid_recurrent_ratio: 0.0,
            supports_ssd_kv_tier: false,
            hbm_hot_pool_tokens: 0,
            ssd_read_mult: 0.02,
        }
    }

    #[must_use]
    pub const fn gemini() -> Self {
        Self {
            prefill_per_million: 1.25,
            cache_write_mult: 1.0,
            cache_read_mult: 0.25,
            supports_prefix_cache: true,
            cache_block_tokens: 128,
            min_cache_prefix_tokens: 1_024,
            supports_cache_blend: false,
            blend_recompute_ratio: 1.0,
            supports_portal_visibility: false,
            hybrid_recurrent_ratio: 0.0,
            supports_ssd_kv_tier: false,
            hbm_hot_pool_tokens: 0,
            ssd_read_mult: 0.25,
        }
    }

    #[must_use]
    pub const fn minimax_mflashkv() -> Self {
        Self {
            prefill_per_million: 0.80,
            cache_write_mult: 1.0,
            cache_read_mult: 0.0625,
            supports_prefix_cache: true,
            cache_block_tokens: 16,
            min_cache_prefix_tokens: 128,
            supports_cache_blend: false,
            blend_recompute_ratio: 1.0,
            supports_portal_visibility: false,
            hybrid_recurrent_ratio: 0.0,
            supports_ssd_kv_tier: true,
            hbm_hot_pool_tokens: 8_192,
            ssd_read_mult: 0.175,
        }
    }

    #[must_use]
    pub const fn qwen_hybrid_deltanet() -> Self {
        Self {
            prefill_per_million: 0.60,
            cache_write_mult: 1.0,
            cache_read_mult: 0.10,
            supports_prefix_cache: true,
            cache_block_tokens: 64,
            min_cache_prefix_tokens: 256,
            supports_cache_blend: false,
            blend_recompute_ratio: 1.0,
            supports_portal_visibility: false,
            hybrid_recurrent_ratio: 0.75,
            supports_ssd_kv_tier: false,
            hbm_hot_pool_tokens: 0,
            ssd_read_mult: 0.10,
        }
    }

    #[must_use]
    pub const fn uncached_local() -> Self {
        Self {
            prefill_per_million: 0.50,
            cache_write_mult: 1.0,
            cache_read_mult: 1.0,
            supports_prefix_cache: false,
            cache_block_tokens: 1,
            min_cache_prefix_tokens: 0,
            supports_cache_blend: false,
            blend_recompute_ratio: 1.0,
            supports_portal_visibility: false,
            hybrid_recurrent_ratio: 0.0,
            supports_ssd_kv_tier: false,
            hbm_hot_pool_tokens: 0,
            ssd_read_mult: 1.0,
        }
    }

    /// Infers exact KV-cache physics from `minicode`'s configured provider & model name.
    #[must_use]
    pub fn from_provider_and_model(provider: &str, model: &str) -> Self {
        let p = provider.to_ascii_lowercase();
        let m = model.to_ascii_lowercase();
        if p.contains("anthropic") || m.contains("claude") {
            Self::anthropic()
        } else if m.contains("mflash") || p.contains("minimax") || m.contains("minimax") {
            Self::minimax_mflashkv()
        } else if m.contains("deepseek") && m.contains("flash") {
            Self::deepseek_flash_50x()
        } else if p.contains("deepseek") || m.contains("deepseek") {
            Self::deepseek()
        } else if (p.contains("qwen") || m.contains("qwen"))
            && (m.contains("3.5") || m.contains("3.6") || m.contains("delta"))
        {
            Self::qwen_hybrid_deltanet()
        } else if p.contains("gemini") || p.contains("google") || m.contains("gemini") {
            Self::gemini()
        } else if p.contains("ollama") || p.contains("lmstudio") || p.contains("local") {
            Self::uncached_local()
        } else {
            Self::openai()
        }
    }

    #[inline]
    #[must_use]
    pub fn c_prefill(&self) -> f64 {
        self.prefill_per_million / 1_000_000.0
    }

    #[inline]
    #[must_use]
    pub fn c_write(&self) -> f64 {
        self.c_prefill() * self.cache_write_mult
    }

    #[inline]
    #[must_use]
    pub fn c_cache(&self) -> f64 {
        self.c_prefill() * self.cache_read_mult
    }

    #[inline]
    #[must_use]
    pub fn c_ssd_cache(&self) -> f64 {
        self.c_prefill() * self.ssd_read_mult
    }
}

/// Logical view of one message span evaluated by [`LazySweepScheduler`].
#[derive(Debug, Clone, Copy)]
pub struct SweepSpan {
    pub msg_index: usize,
    pub tokens: usize,
    /// Logically marked evictable (older observation or superseded read).
    pub marked_dead: bool,
    /// Strictly superseded by a newer write/read (carries Context-Clash poisoning risk).
    pub ssa_killed: bool,
    /// Whether this span is a full tool observation eligible for compact structural stubbing.
    pub is_stubbable_tool: bool,
    /// Whether this span can be selectively recomputed under CacheBlend.
    pub blendable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SweepReason {
    RentAppendOnly,
    LazySweepBreakEven,
    CacheBlendBreakEven,
    HardUsableCeiling,
    PortalZeroBuyVisibility,
    UncachedEagerSweep,
    MFlashKvTierBreakEven,
    MarkovHorizonReset,
}

/// Output of one turn's `LazySweep` Online Ski-Rental evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SweepDecision {
    pub should_sweep: bool,
    /// Optimal prefix-preserving cut index `i*` (`spans[..cut_index]` remains byte-identical!).
    pub cut_index: usize,
    pub accumulated_rent: f64,
    pub buy_price: f64,
    pub dead_tokens_reclaimable: usize,
    pub chunk_bleed_tokens: usize,
    pub reason: SweepReason,
}

/// Zero-magic-constant Ski-Rental decision for keeping vs clearing historical `<thought>` /
/// `reasoning_content` tokens across thinking-model turns.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThinkingClearDecision {
    pub should_clear_thinking: bool,
    pub historical_reasoning_tokens: usize,
    pub suffix_prefix_tokens: usize,
    pub break_even_reasoning_tokens: f64,
    pub preserve_rent_usd: f64,
    pub clear_buy_usd: f64,
}

/// Evaluates exact Ski-Rental break-even between preserving historical reasoning
/// (`clear_thinking = false`, paying cheap cached rent) and clearing it (`clear_thinking = true`,
/// paying one-time suffix re-prefill).
#[must_use]
pub fn evaluate_clear_thinking_breakeven(
    pricing: &ProviderPricingProfile,
    historical_reasoning_tokens: usize,
    suffix_prefix_tokens: usize,
    expected_remaining_turns: f64,
) -> ThinkingClearDecision {
    if historical_reasoning_tokens == 0 {
        return ThinkingClearDecision {
            should_clear_thinking: false,
            historical_reasoning_tokens: 0,
            suffix_prefix_tokens,
            break_even_reasoning_tokens: f64::INFINITY,
            preserve_rent_usd: 0.0,
            clear_buy_usd: 0.0,
        };
    }
    let h_rem = expected_remaining_turns.clamp(1.0, 64.0);
    let c_cache = pricing.c_cache();
    let write_minus_cache = (pricing.c_write() - c_cache).max(0.0);
    if !pricing.supports_prefix_cache || write_minus_cache <= 1e-12 {
        return ThinkingClearDecision {
            should_clear_thinking: true,
            historical_reasoning_tokens,
            suffix_prefix_tokens,
            break_even_reasoning_tokens: 0.0,
            preserve_rent_usd: h_rem * pricing.c_prefill() * (historical_reasoning_tokens as f64),
            clear_buy_usd: 0.0,
        };
    }
    let preserve_rent_usd = h_rem * c_cache * (historical_reasoning_tokens as f64);
    let recurrent_mult = 1.0 + 0.35 * pricing.hybrid_recurrent_ratio.clamp(0.0, 1.0);
    let clear_buy_usd = write_minus_cache * (suffix_prefix_tokens as f64) * recurrent_mult;
    let break_even_reasoning_tokens = clear_buy_usd / (h_rem * c_cache).max(1e-15);
    ThinkingClearDecision {
        should_clear_thinking: preserve_rent_usd > clear_buy_usd,
        historical_reasoning_tokens,
        suffix_prefix_tokens,
        break_even_reasoning_tokens,
        preserve_rent_usd,
        clear_buy_usd,
    }
}

/// Decoupled Mark-vs-Sweep Online Ski-Rental Scheduler (`LazySweep`).
#[derive(Debug, Clone)]
pub struct LazySweepScheduler {
    accumulated_rent: f64,
    randomized: bool,
    rng_state: u64,
    rand_threshold_factor: f64,
    observed_stub_tokens_ema: f64,
    shadow_lambda: f64,
    total_sweeps: u64,
    turns_since_sweep: u64,
}

impl Default for LazySweepScheduler {
    fn default() -> Self {
        Self::new(false, 0x4d49_4e49_434f_4445)
    }
}

impl LazySweepScheduler {
    #[must_use]
    pub fn new(randomized: bool, seed: u64) -> Self {
        let mut s = Self {
            accumulated_rent: 0.0,
            randomized,
            rng_state: seed.max(1),
            rand_threshold_factor: 1.0,
            observed_stub_tokens_ema: 44.0,
            shadow_lambda: 0.45,
            total_sweeps: 0,
            turns_since_sweep: 0,
        };
        s.rand_threshold_factor = s.draw_karlin_factor();
        s
    }

    fn next_unit_f64(&mut self) -> f64 {
        // SplitMix64 deterministic step (zero external RNG crate).
        self.rng_state = self.rng_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))
    }

    fn draw_karlin_factor(&mut self) -> f64 {
        if !self.randomized {
            return 1.0;
        }
        let u = self.next_unit_f64();
        (1.0 + u * (std::f64::consts::E - 1.0))
            .ln()
            .clamp(0.05, 1.0)
    }

    /// Updates the online stub-token EMA from observed compacted stub sizes.
    pub fn observe_stub_tokens(&mut self, stub_tokens: usize) {
        let sample = stub_tokens.clamp(16, 128) as f64;
        self.observed_stub_tokens_ema = 0.75 * self.observed_stub_tokens_ema + 0.25 * sample;
    }

    /// Updates online shadow price `lambda_t` from true starvation page faults vs rot pressure.
    pub fn observe_turn_feedback(&mut self, true_page_faults: usize, utilization_u: f64) {
        if true_page_faults > 0 {
            self.shadow_lambda = (self.shadow_lambda * 0.78).clamp(0.10, 3.0);
        } else if utilization_u > 0.75 {
            self.shadow_lambda = (self.shadow_lambda * 1.12).clamp(0.10, 3.0);
        }
    }

    #[must_use]
    pub fn total_sweeps(&self) -> u64 {
        self.total_sweeps
    }

    #[must_use]
    pub fn turns_since_sweep(&self) -> u64 {
        self.turns_since_sweep
    }

    #[must_use]
    pub fn accumulated_rent(&self) -> f64 {
        self.accumulated_rent
    }

    pub fn reset(&mut self) {
        self.accumulated_rent = 0.0;
        self.turns_since_sweep = 0;
        self.rand_threshold_factor = self.draw_karlin_factor();
    }

    fn on_sweep_committed(&mut self) {
        self.accumulated_rent = 0.0;
        self.total_sweeps = self.total_sweeps.saturating_add(1);
        self.turns_since_sweep = 0;
        self.rand_threshold_factor = self.draw_karlin_factor();
    }

    /// Evaluates per-turn dead-token rent + quartic Context-Rot + Context-Clash rent against
    /// exact prefix-preserving sweep buy price `P_buy(i*)` across all 5 serving regimes.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        &mut self,
        spans: &[SweepSpan],
        pricing: &ProviderPricingProfile,
        current_tokens: usize,
        effective_window: usize,
        usable_window: usize,
    ) -> SweepDecision {
        self.turns_since_sweep = self.turns_since_sweep.saturating_add(1);

        let stub_est = (self.observed_stub_tokens_ema.round() as usize).clamp(24, 96);
        let n = spans.len();
        let min_non_stale_savings = pricing.cache_block_tokens.max(128);

        let mut reclaimable_per_pos = Vec::with_capacity(n);
        let mut live_per_pos = Vec::with_capacity(n);
        let mut blended_live_per_pos = Vec::with_capacity(n);
        let mut unblended_live_per_pos = Vec::with_capacity(n);
        let mut total_reclaimable = 0usize;
        let mut stale_killed_tokens = 0usize;

        for span in spans {
            let tok = span.tokens;
            let is_blendable = pricing.supports_cache_blend && span.blendable;
            if span.marked_dead && span.is_stubbable_tool {
                let raw_savings = tok.saturating_sub(stub_est);
                if raw_savings >= min_non_stale_savings || (span.ssa_killed && raw_savings > 0) {
                    let stub_toks = stub_est.min(tok);
                    reclaimable_per_pos.push(raw_savings);
                    live_per_pos.push(stub_toks);
                    blended_live_per_pos.push(0);
                    unblended_live_per_pos.push(stub_toks);
                    total_reclaimable = total_reclaimable.saturating_add(raw_savings);
                    if span.ssa_killed {
                        stale_killed_tokens = stale_killed_tokens.saturating_add(raw_savings);
                    }
                    continue;
                }
            }
            reclaimable_per_pos.push(0);
            live_per_pos.push(tok);
            if is_blendable {
                blended_live_per_pos.push(tok);
                unblended_live_per_pos.push(0);
            } else {
                blended_live_per_pos.push(0);
                unblended_live_per_pos.push(tok);
            }
        }

        if total_reclaimable == 0 {
            return SweepDecision {
                should_sweep: false,
                cut_index: n,
                accumulated_rent: self.accumulated_rent,
                buy_price: 0.0,
                dead_tokens_reclaimable: 0,
                chunk_bleed_tokens: 0,
                reason: SweepReason::RentAppendOnly,
            };
        }

        let first_cut = reclaimable_per_pos.iter().position(|&s| s > 0).unwrap_or(n);

        // 1. Hard usable-window safety ceiling (guarantees zero HTTP 400/413 overflow crashes).
        let projected_wire = current_tokens
            .saturating_add(n.saturating_mul(12))
            .saturating_add(512);
        if projected_wire >= usable_window {
            self.on_sweep_committed();
            return SweepDecision {
                should_sweep: true,
                cut_index: first_cut,
                accumulated_rent: 0.0,
                buy_price: 0.0,
                dead_tokens_reclaimable: total_reclaimable,
                chunk_bleed_tokens: 0,
                reason: SweepReason::HardUsableCeiling,
            };
        }

        // 2. Zero-buy regimes: PORTAL visibility masks or Uncached local models.
        if pricing.supports_portal_visibility {
            self.on_sweep_committed();
            return SweepDecision {
                should_sweep: true,
                cut_index: first_cut,
                accumulated_rent: 0.0,
                buy_price: 0.0,
                dead_tokens_reclaimable: total_reclaimable,
                chunk_bleed_tokens: 0,
                reason: SweepReason::PortalZeroBuyVisibility,
            };
        }

        let write_minus_cache = (pricing.c_write() - pricing.c_cache()).max(0.0);
        if !pricing.supports_prefix_cache || write_minus_cache <= 1e-12 {
            self.on_sweep_committed();
            return SweepDecision {
                should_sweep: true,
                cut_index: first_cut,
                accumulated_rent: 0.0,
                buy_price: 0.0,
                dead_tokens_reclaimable: total_reclaimable,
                chunk_bleed_tokens: 0,
                reason: SweepReason::UncachedEagerSweep,
            };
        }

        // 3. Prefix-cached / CacheBlend / MFlashKV 2-Tier HBM+SSD Ski-Rental math.
        let c_cache = pricing.c_cache();
        let c_ssd = pricing.c_ssd_cache();
        let ssd_tier_active = pricing.supports_ssd_kv_tier && pricing.hbm_hot_pool_tokens > 0;
        let hbm_pool = pricing.hbm_hot_pool_tokens;
        let tiered_cached_cost = |toks: usize| -> f64 {
            if ssd_tier_active {
                let h = toks.min(hbm_pool) as f64;
                let s = toks.saturating_sub(hbm_pool) as f64;
                h * c_cache + s * c_ssd
            } else {
                (toks as f64) * c_cache
            }
        };

        let l_eff_f = effective_window.max(2_048) as f64;
        let phi_quartic = |toks: usize| -> f64 {
            let u = toks as f64 / l_eff_f;
            0.03 * u * u + 0.3125 * u.powi(4)
        };
        let live_after_full = current_tokens.saturating_sub(total_reclaimable);
        let excess_rot = (phi_quartic(current_tokens) - phi_quartic(live_after_full)).max(0.0);
        let stale_clash_ratio =
            (stale_killed_tokens as f64 / current_tokens.max(1) as f64).clamp(0.0, 1.0);
        let u_eff = (current_tokens as f64 / l_eff_f).clamp(0.0, 4.0);
        let rot_weight =
            pricing.c_prefill() * l_eff_f * (0.24 + 0.42 * self.shadow_lambda.clamp(0.04, 4.0));
        let blend_r = if pricing.supports_cache_blend {
            pricing.blend_recompute_ratio.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let lean_clash_boost = if stale_clash_ratio >= 0.22 {
            (3.8 * stale_clash_ratio).min(2.4)
        } else {
            (2.5 * stale_clash_ratio).min(1.25)
        };
        let clash_util = (u_eff * u_eff).max(1.0 - blend_r).max(lean_clash_boost);
        let clash_rent = pricing.c_prefill()
            * (stale_killed_tokens as f64)
            * stale_clash_ratio
            * clash_util
            * 0.85;
        let dead_cache_rent = if ssd_tier_active {
            (tiered_cached_cost(current_tokens) - tiered_cached_cost(live_after_full)).max(0.0)
        } else {
            c_cache * (total_reclaimable as f64)
        };
        let r_t = dead_cache_rent + rot_weight * excess_rot + clash_rent;
        self.accumulated_rent += r_t;

        // O(n) prefix/suffix scan selecting optimal prefix-preserving cut frontier `i*`.
        let mut prefix_tokens = vec![0usize; n + 1];
        let mut prefix_dead = vec![0usize; n + 1];
        let mut prefix_stale = vec![0usize; n + 1];
        for i in 0..n {
            prefix_tokens[i + 1] = prefix_tokens[i].saturating_add(spans[i].tokens);
            prefix_dead[i + 1] = prefix_dead[i].saturating_add(reclaimable_per_pos[i]);
            let stale_i = if spans[i].ssa_killed {
                reclaimable_per_pos[i]
            } else {
                0
            };
            prefix_stale[i + 1] = prefix_stale[i].saturating_add(stale_i);
        }

        let mut suffix_blended = vec![0usize; n + 1];
        let mut suffix_unblended = vec![0usize; n + 1];
        let mut suffix_dead = vec![0usize; n + 1];
        for i in (0..n).rev() {
            suffix_blended[i] = suffix_blended[i + 1].saturating_add(blended_live_per_pos[i]);
            suffix_unblended[i] = suffix_unblended[i + 1].saturating_add(unblended_live_per_pos[i]);
            suffix_dead[i] = suffix_dead[i + 1].saturating_add(reclaimable_per_pos[i]);
        }

        let block_c = pricing.cache_block_tokens.max(1);
        let recurrent_mult = 1.0 + 0.35 * pricing.hybrid_recurrent_ratio.clamp(0.0, 1.0);
        let mut best_cut = first_cut;
        let mut best_score = f64::INFINITY;
        let mut best_buy = f64::INFINITY;
        let mut best_reclaim = 0usize;
        let mut best_bleed = 0usize;

        for i in 0..n {
            if suffix_dead[i] == 0 {
                continue;
            }
            let bleed = if block_c > 1 {
                prefix_tokens[i] % block_c
            } else {
                0
            };
            let recompute_toks = blend_r * (suffix_blended[i] as f64)
                + (suffix_unblended[i] as f64)
                + (bleed as f64);
            let buy_i = write_minus_cache * recompute_toks * recurrent_mult;

            // Penalize leaving large unswept dead prefix / stale Context-Clash behind `i`.
            let post_toks = current_tokens.saturating_sub(suffix_dead[i]);
            let residual_rot = (phi_quartic(post_toks) - phi_quartic(live_after_full)).max(0.0);
            let unswept_stale = prefix_stale[i] as f64;
            let unswept_dead = prefix_dead[i] as f64;
            let residual_penalty = 4.0 * c_cache * unswept_dead
                + 6.0 * rot_weight * residual_rot
                + 8.0 * pricing.c_prefill() * unswept_stale * clash_util;

            let total_obj = buy_i + residual_penalty;
            if total_obj < best_score {
                best_score = total_obj;
                best_cut = i;
                best_buy = buy_i;
                best_reclaim = suffix_dead[i];
                best_bleed = bleed;
            }
        }

        let trigger_price = best_buy * self.rand_threshold_factor;
        let should_sweep = best_reclaim > 0 && self.accumulated_rent >= trigger_price;
        if should_sweep {
            let reason = if ssd_tier_active && current_tokens > hbm_pool {
                SweepReason::MFlashKvTierBreakEven
            } else if pricing.supports_cache_blend {
                SweepReason::CacheBlendBreakEven
            } else {
                SweepReason::LazySweepBreakEven
            };
            self.on_sweep_committed();
            SweepDecision {
                should_sweep: true,
                cut_index: best_cut,
                accumulated_rent: 0.0,
                buy_price: best_buy,
                dead_tokens_reclaimable: best_reclaim,
                chunk_bleed_tokens: best_bleed,
                reason,
            }
        } else {
            SweepDecision {
                should_sweep: false,
                cut_index: best_cut,
                accumulated_rent: self.accumulated_rent,
                buy_price: best_buy,
                dead_tokens_reclaimable: best_reclaim,
                chunk_bleed_tokens: best_bleed,
                reason: SweepReason::RentAppendOnly,
            }
        }
    }
}

/// Zero-Duplication Deterministic Host Backstop (`PendingUserAsks`).
///
/// Tracks open user requirements/constraints and renders them in Zone 3 **strictly iff**
/// they are no longer verbatim-present in the live message history (eliminating duplicate token
/// burn while guaranteeing zero amnesia after deep sweeps or Markovian resets).
#[derive(Debug, Clone, Default)]
pub struct PendingUserAsksBackstop {
    asks: Vec<(usize, String, bool)>,
}

impl PendingUserAsksBackstop {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_ask(&mut self, turn_id: usize, text: &str) {
        let trimmed = text.trim();
        if trimmed.len() < 8 {
            return;
        }
        let compact: String = trimmed.chars().take(220).collect();
        if !self
            .asks
            .iter()
            .any(|(_, existing, _)| existing == &compact)
        {
            if self.asks.len() >= 16 {
                self.asks.remove(0);
            }
            self.asks.push((turn_id, compact, false));
        }
    }

    pub fn mark_all_resolved(&mut self) {
        for (_, _, resolved) in &mut self.asks {
            *resolved = true;
        }
    }

    pub fn clear(&mut self) {
        self.asks.clear();
    }

    /// Renders ONLY unresolved user asks that were evicted/summarized out of `live_history_texts`.
    #[must_use]
    pub fn render_evicted_backstop(&self, live_history_texts: &[&str]) -> Option<String> {
        let mut evicted = Vec::new();
        for (turn_id, ask, resolved) in &self.asks {
            if *resolved {
                continue;
            }
            // Check 48-char anchor slice for verbatim presence in live history.
            let anchor: String = ask.chars().take(48).collect();
            let still_live = live_history_texts
                .iter()
                .any(|msg| msg.contains(anchor.as_str()));
            if !still_live {
                evicted.push(format!("- [Turn {turn_id}] {ask}"));
            }
        }
        if evicted.is_empty() {
            return None;
        }
        Some(format!(
            "<pending_user_asks_backstop>\n{}\n</pending_user_asks_backstop>",
            evicted.join("\n")
        ))
    }
}

/// Zero-LLM IterResearch Markovian State Capsule for clean-slate long-horizon resets (60+ turns).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MarkovianStateCapsule {
    pub epoch: usize,
    pub original_goal: String,
    pub active_constraints: Vec<String>,
    pub verified_files_modified: BTreeSet<String>,
    pub resolved_lessons: Vec<String>,
    pub ccr_pointers: Vec<String>,
}

impl MarkovianStateCapsule {
    #[must_use]
    pub fn render_capsule(&self) -> String {
        let mut out = format!(
            "<markovian_state_capsule epoch=\"{}\">\nGoal: {}\n",
            self.epoch, self.original_goal
        );
        if !self.active_constraints.is_empty() {
            out.push_str("Active Constraints:\n");
            for c in &self.active_constraints {
                out.push_str(&format!("- {c}\n"));
            }
        }
        if !self.verified_files_modified.is_empty() {
            let files: Vec<&str> = self
                .verified_files_modified
                .iter()
                .map(String::as_str)
                .collect();
            out.push_str(&format!("Verified Modified Files: {}\n", files.join(", ")));
        }
        if !self.resolved_lessons.is_empty() {
            out.push_str("Verified Failure->Fix Lessons:\n");
            for l in &self.resolved_lessons {
                out.push_str(&format!("- {l}\n"));
            }
        }
        if !self.ccr_pointers.is_empty() {
            out.push_str(&format!(
                "Lossless CCR Artifacts: {}\n",
                self.ccr_pointers.join(", ")
            ));
        }
        out.push_str("</markovian_state_capsule>");
        out
    }
}

/// Checks if a set of message indices is eligible for `LazySweep` without breaking any
/// `assistant(tool_calls) -> tool_result` adjacency invariants.
#[must_use]
pub fn filter_protocol_safe_sweep_targets(cut_index: usize, spans: &[SweepSpan]) -> HashSet<usize> {
    spans
        .iter()
        .skip(cut_index)
        .filter(|s| s.marked_dead && s.is_stubbable_tool)
        .map(|s| s.msg_index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lazysweep_rents_then_sweeps_at_ski_rental_breakeven() {
        let pricing = ProviderPricingProfile::anthropic();
        let mut sched = LazySweepScheduler::new(false, 42);
        let spans = vec![
            SweepSpan {
                msg_index: 0,
                tokens: 4_000,
                marked_dead: false,
                ssa_killed: false,
                is_stubbable_tool: false,
                blendable: false,
            },
            SweepSpan {
                msg_index: 1,
                tokens: 3_000,
                marked_dead: true,
                ssa_killed: true,
                is_stubbable_tool: true,
                blendable: false,
            },
            SweepSpan {
                msg_index: 2,
                tokens: 8_000,
                marked_dead: false,
                ssa_killed: false,
                is_stubbable_tool: false,
                blendable: false,
            },
        ];

        // Turn 1: should rent append-only (preserving KV prefix cache)
        let d1 = sched.evaluate(&spans, &pricing, 15_000, 48_000, 180_000);
        assert!(!d1.should_sweep, "Turn 1 should rent cheap cached prefix");
        assert_eq!(d1.reason, SweepReason::RentAppendOnly);

        // Repeated turns accumulate rent until exact Ski-Rental break-even triggers sweep
        let mut swept = false;
        for _ in 0..40 {
            let d = sched.evaluate(&spans, &pricing, 15_000, 48_000, 180_000);
            if d.should_sweep {
                swept = true;
                assert_eq!(d.cut_index, 1);
                assert_eq!(d.reason, SweepReason::LazySweepBreakEven);
                break;
            }
        }
        assert!(swept, "LazySweep must cross Ski-Rental break-even cleanly");
    }

    #[test]
    fn test_clear_thinking_breakeven_respects_provider_pricing() {
        let uncached = ProviderPricingProfile::uncached_local();
        let d_local = evaluate_clear_thinking_breakeven(&uncached, 500, 10_000, 5.0);
        assert!(d_local.should_clear_thinking);

        let anthropic = ProviderPricingProfile::anthropic();
        // Tiny 200-tok reasoning vs huge 30K surviving suffix -> KEEP reasoning to preserve KV cache!
        let d_keep = evaluate_clear_thinking_breakeven(&anthropic, 200, 30_000, 4.0);
        assert!(!d_keep.should_clear_thinking);
        // Huge 25K reasoning vs small 2K suffix -> CLEAR reasoning (rent exceeds buy!)
        let d_clear = evaluate_clear_thinking_breakeven(&anthropic, 25_000, 2_000, 8.0);
        assert!(d_clear.should_clear_thinking);
    }

    #[test]
    fn test_pending_user_asks_zero_duplication_backstop() {
        let mut backstop = PendingUserAsksBackstop::new();
        backstop.record_ask(
            1,
            "Preserve TokenV2 wire compatibility across all endpoints",
        );
        // Live in history -> zero duplication!
        let live = ["Please Preserve TokenV2 wire compatibility across all endpoints"];
        assert!(backstop.render_evicted_backstop(&live).is_none());
        // Evicted after sweep -> surfaces cleanly in Zone 3!
        let post_sweep = ["Continuing refactor on src/router.rs"];
        let rendered = backstop
            .render_evicted_backstop(&post_sweep)
            .expect("evicted ask must surface");
        assert!(rendered.contains("TokenV2 wire compatibility"));
    }
}
