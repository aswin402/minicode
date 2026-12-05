//! Statistical Rigor & Dataset Sufficiency Diagnostics for Tier-3 Skill Lift
//! (`NVIDIA/SkillEvaluator` Tier-3 statistical engine, implemented natively in pure Rust).
//!
//! Zero external crates, zero approximations that overflow:
//! - **95% Wilson Score Confidence Interval** on baseline & treatment pass rates.
//! - **Dataset Sufficiency Policy (`dataset-sufficiency-v1`)**: checks sample size & Wilson
//!   half-width (`<= 0.20`) so low-sample runs never overclaim significance.
//! - **Exact Two-Sided McNemar's Test** over paired discordant outcomes (log-factorial exact
//!   binomial sum — exact to f64 precision without overflow).
//! - **Deterministic Paired Bootstrap 95% CI** on composite Skill Lift (SplitMix64 seeded PRNG).

use serde::{Deserialize, Serialize};

/// 95% standard normal quantile ($z_{0.975}$).
const Z_95: f64 = 1.959_963_984_540_054;
/// NVIDIA SkillEvaluator `dataset-sufficiency-v1` maximum Wilson half-width threshold.
pub const SUFFICIENCY_MAX_WILSON_HALF_WIDTH: f64 = 0.20;
/// Minimum total paired trial observations required for dataset sufficiency.
pub const SUFFICIENCY_MIN_PAIRED_TRIALS: usize = 6;
/// Default significance alpha for McNemar's test.
pub const MCNEMAR_ALPHA: f64 = 0.05;

/// Two-sided 95% confidence interval with explicit half-width.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConfidenceInterval {
    pub point: f64,
    pub lower: f64,
    pub upper: f64,
    pub half_width: f64,
}

/// Exact two-sided McNemar diagnostic over paired Baseline-vs-Treatment trial outcomes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct McNemarDiagnostic {
    /// Trials where BOTH Baseline and Treatment passed.
    pub both_passed: usize,
    /// Trials where ONLY Baseline passed (regression discordant pair).
    pub baseline_only_passed: usize,
    /// Trials where ONLY Treatment passed (improvement discordant pair).
    pub treatment_only_passed: usize,
    /// Trials where NEITHER passed.
    pub both_failed: usize,
    /// Exact two-sided binomial p-value on discordant pairs.
    pub p_value: f64,
    /// True when `p_value < 0.05`.
    pub statistically_significant: bool,
}

/// Dataset sufficiency verdict following `NVIDIA/SkillEvaluator` `dataset-sufficiency-v1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatasetSufficiency {
    pub sufficient: bool,
    pub paired_trials: usize,
    pub max_wilson_half_width: f64,
    pub reason: String,
}

/// Complete statistical summary attached to [`crate::vault::evaluator::lift::Tier3LiftReport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiftStatistics {
    pub total_paired_trials: usize,
    pub baseline_pass_rate_ci95: ConfidenceInterval,
    pub treatment_pass_rate_ci95: ConfidenceInterval,
    pub composite_lift_bootstrap_ci95: ConfidenceInterval,
    pub mcnemar: McNemarDiagnostic,
    pub sufficiency: DatasetSufficiency,
}

/// Exact 95% Wilson score interval for `successes` out of `trials`.
#[must_use]
pub fn wilson_interval_95(successes: usize, trials: usize) -> ConfidenceInterval {
    if trials == 0 {
        return ConfidenceInterval {
            point: 0.0,
            lower: 0.0,
            upper: 1.0,
            half_width: 0.5,
        };
    }
    let n = trials as f64;
    let p = (successes.min(trials) as f64) / n;
    let z2 = Z_95 * Z_95;
    let denom = 1.0 + z2 / n;
    let center = (p + z2 / (2.0 * n)) / denom;
    let margin = (Z_95 / denom) * ((p * (1.0 - p) / n) + (z2 / (4.0 * n * n))).sqrt();
    let lower = (center - margin).clamp(0.0, 1.0);
    let upper = (center + margin).clamp(0.0, 1.0);
    let half_width = (upper - lower) * 0.5;
    ConfidenceInterval {
        point: round4(p),
        lower: round4(lower),
        upper: round4(upper),
        half_width: round4(half_width),
    }
}

/// Exact two-sided McNemar test over paired trial contingency counts.
#[must_use]
pub fn exact_mcnemar_test(
    both_passed: usize,
    baseline_only_passed: usize,
    treatment_only_passed: usize,
    both_failed: usize,
) -> McNemarDiagnostic {
    let m = baseline_only_passed.saturating_add(treatment_only_passed);
    let p_value = if m == 0 {
        1.0
    } else {
        let k = baseline_only_passed.min(treatment_only_passed);
        let mut ln_fact = Vec::with_capacity(m + 1);
        ln_fact.push(0.0_f64);
        for i in 1..=m {
            let prev = ln_fact[i - 1];
            ln_fact.push(prev + (i as f64).ln());
        }
        let m_ln2 = (m as f64) * std::f64::consts::LN_2;
        let mut tail = 0.0_f64;
        for i in 0..=k {
            let ln_prob = ln_fact[m] - ln_fact[i] - ln_fact[m - i] - m_ln2;
            tail += ln_prob.exp();
        }
        (2.0 * tail).clamp(0.0, 1.0)
    };

    McNemarDiagnostic {
        both_passed,
        baseline_only_passed,
        treatment_only_passed,
        both_failed,
        p_value: round4(p_value),
        statistically_significant: p_value < MCNEMAR_ALPHA,
    }
}

/// Deterministic paired bootstrap 95% percentile CI for a slice of paired composite deltas.
#[must_use]
pub fn paired_bootstrap_ci_95(deltas: &[f64], resamples: usize) -> ConfidenceInterval {
    if deltas.is_empty() {
        return ConfidenceInterval {
            point: 0.0,
            lower: 0.0,
            upper: 0.0,
            half_width: 0.0,
        };
    }
    let n = deltas.len();
    let point = deltas.iter().sum::<f64>() / (n as f64);
    if n == 1 {
        return ConfidenceInterval {
            point: round4(point),
            lower: round4(point),
            upper: round4(point),
            half_width: 0.0,
        };
    }

    let b = resamples.clamp(100, 4000);
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15 ^ (n as u64);
    for &d in deltas {
        seed = splitmix64(seed ^ d.to_bits());
    }

    let mut means = Vec::with_capacity(b);
    for _ in 0..b {
        let mut sum = 0.0_f64;
        for _ in 0..n {
            seed = splitmix64(seed);
            let idx = (seed as usize) % n;
            sum += deltas[idx];
        }
        means.push(sum / (n as f64));
    }

    means.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let lo_idx = ((b as f64) * 0.025).floor() as usize;
    let hi_idx = (((b as f64) * 0.975).ceil() as usize).min(b - 1);
    let lower = means[lo_idx.min(b - 1)];
    let upper = means[hi_idx];

    ConfidenceInterval {
        point: round4(point),
        lower: round4(lower),
        upper: round4(upper),
        half_width: round4((upper - lower).abs() * 0.5),
    }
}

/// Computes full [`LiftStatistics`] from paired trial records `(baseline_passed, treatment_passed, composite_delta)`.
#[must_use]
pub fn compute_lift_statistics(paired_observations: &[(bool, bool, f64)]) -> LiftStatistics {
    let total = paired_observations.len();
    let mut both_passed = 0usize;
    let mut base_only = 0usize;
    let mut treat_only = 0usize;
    let mut both_failed = 0usize;
    let mut deltas = Vec::with_capacity(total);

    for &(base_ok, treat_ok, delta) in paired_observations {
        match (base_ok, treat_ok) {
            (true, true) => both_passed += 1,
            (true, false) => base_only += 1,
            (false, true) => treat_only += 1,
            (false, false) => both_failed += 1,
        }
        deltas.push(delta);
    }

    let base_passes = both_passed + base_only;
    let treat_passes = both_passed + treat_only;
    let base_ci = wilson_interval_95(base_passes, total);
    let treat_ci = wilson_interval_95(treat_passes, total);
    let lift_ci = paired_bootstrap_ci_95(&deltas, 1000);
    let mcnemar = exact_mcnemar_test(both_passed, base_only, treat_only, both_failed);

    let max_hw = base_ci.half_width.max(treat_ci.half_width);
    let sufficient =
        total >= SUFFICIENCY_MIN_PAIRED_TRIALS && max_hw <= SUFFICIENCY_MAX_WILSON_HALF_WIDTH;
    let reason = if sufficient {
        format!(
            "Dataset sufficient ({total} paired trials; max Wilson half-width {max_hw:.3} <= {:.2}).",
            SUFFICIENCY_MAX_WILSON_HALF_WIDTH
        )
    } else if total < SUFFICIENCY_MIN_PAIRED_TRIALS {
        format!(
            "Insufficient paired trials ({total} < {}); add more tasks or increase k to tighten 95% Wilson CI (current half-width {max_hw:.3}).",
            SUFFICIENCY_MIN_PAIRED_TRIALS
        )
    } else {
        format!(
            "Wilson 95% CI half-width ({max_hw:.3}) exceeds {:.2} policy bound across {total} paired trials; increase tasks or trials per task.",
            SUFFICIENCY_MAX_WILSON_HALF_WIDTH
        )
    };

    LiftStatistics {
        total_paired_trials: total,
        baseline_pass_rate_ci95: base_ci,
        treatment_pass_rate_ci95: treat_ci,
        composite_lift_bootstrap_ci95: lift_ci,
        mcnemar,
        sufficiency: DatasetSufficiency {
            sufficient,
            paired_trials: total,
            max_wilson_half_width: round4(max_hw),
            reason,
        },
    }
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wilson_interval_bounds_and_width_shrinkage() {
        let small = wilson_interval_95(2, 4);
        assert!((small.point - 0.5).abs() < 1e-4);
        assert!(small.lower > 0.10 && small.upper < 0.90);
        assert!(small.half_width > SUFFICIENCY_MAX_WILSON_HALF_WIDTH);

        let large = wilson_interval_95(20, 25);
        assert!((large.point - 0.8).abs() < 1e-4);
        assert!(large.half_width < SUFFICIENCY_MAX_WILSON_HALF_WIDTH);

        let perfect = wilson_interval_95(10, 10);
        assert_eq!(perfect.upper, 1.0);
        assert!(perfect.lower > 0.7);
    }

    #[test]
    fn test_exact_mcnemar_significance_and_null_case() {
        // 0 discordant pairs -> p = 1.0
        let tied = exact_mcnemar_test(5, 0, 0, 5);
        assert_eq!(tied.p_value, 1.0);
        assert!(!tied.statistically_significant);

        // 0 baseline-only vs 6 treatment-only -> 2 * (0.5^6) = 2/64 = 0.03125 < 0.05
        let sig = exact_mcnemar_test(2, 0, 6, 2);
        assert!((sig.p_value - 0.0313).abs() < 1e-3, "got {}", sig.p_value);
        assert!(sig.statistically_significant);

        // 1 baseline-only vs 2 treatment-only -> p = 1.0
        let noisy = exact_mcnemar_test(1, 1, 2, 1);
        assert!(!noisy.statistically_significant);
    }

    #[test]
    fn test_paired_bootstrap_ci_and_dataset_sufficiency() {
        let few = vec![(false, true, 0.35), (false, true, 0.40)];
        let stats_few = compute_lift_statistics(&few);
        assert!(!stats_few.sufficiency.sufficient);
        assert!(stats_few.composite_lift_bootstrap_ci95.lower >= 0.35);

        let many: Vec<(bool, bool, f64)> = (0..24)
            .map(|i| {
                if i < 20 {
                    (false, true, 0.42)
                } else {
                    (true, true, 0.12)
                }
            })
            .collect();
        let stats_many = compute_lift_statistics(&many);
        assert!(stats_many.sufficiency.sufficient);
        assert!(stats_many.mcnemar.statistically_significant);
        assert!(stats_many.composite_lift_bootstrap_ci95.lower > 0.25);
    }
}
