//! Native `iart-ai/motion-skills` Physics, Easing, Safe-Area & Seamless Loop Engine.
//!
//! Pure deterministic Rust math (zero regex, zero external binaries):
//! 1. **RK4 Damped Spring Solver (`solve_spring`)**: Computes exact damping ratio, regime,
//!    settling duration, peak overshoot %, and drop-in CSS `linear(...)` easing curves.
//! 2. **Curated Motion Curves (`MOTION_CURVES`)**: Disney 12-principles-grounded timing &
//!    easing presets with exact CSS cubic-bezier and GSAP mappings.
//! 3. **Platform Safe-Area Geometry (`compute_safe_area`)**: Exact pixel bounds and UI chrome
//!    exclusion zones for `16:9`, `9:16` (Shorts/Reels/TikTok), `1:1`, and `4:5`.
//! 4. **Seamless Loop Period Math (`compute_loop_math`)**: Frame-accurate zero-hiccup loop
//!    closure (`0..N-1`) and phase-offset distribution.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Damping regime of a second-order harmonic spring system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpringRegime {
    Underdamped,
    CriticallyDamped,
    Overdamped,
}

impl SpringRegime {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Underdamped => "underdamped (bouncy overshoot)",
            Self::CriticallyDamped => "critically_damped (fastest settle, zero bounce)",
            Self::Overdamped => "overdamped (heavy, sluggish settle)",
        }
    }
}

/// Solved spring physics output including ready-to-use CSS `linear(...)` easing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpringSolution {
    pub stiffness: f64,
    pub damping: f64,
    pub mass: f64,
    pub damping_ratio: f64,
    pub regime: SpringRegime,
    pub settle_ms: u32,
    pub overshoot_pct: f64,
    pub css_linear_easing: String,
    pub framer_config: String,
    pub gsap_hint: String,
}

/// Solves $m \ddot{x} + c \dot{x} + k (x - 1) = 0$ from $x(0)=0, \dot{x}(0)=0$ via RK4 integration.
#[must_use]
pub fn solve_spring(stiffness: f64, damping: f64, mass: f64) -> SpringSolution {
    let k = stiffness.clamp(10.0, 2_000.0);
    let c = damping.clamp(1.0, 200.0);
    let m = mass.clamp(0.1, 20.0);

    let critical = 2.0 * (k * m).sqrt();
    let zeta = c / critical.max(1e-6);
    let regime = if zeta < 0.96 {
        SpringRegime::Underdamped
    } else if zeta <= 1.04 {
        SpringRegime::CriticallyDamped
    } else {
        SpringRegime::Overdamped
    };

    // Integrate at 1ms steps up to 5.0 seconds using 4th-order Runge-Kutta
    let dt = 0.001_f64;
    let max_steps = 5_000usize;
    let mut x = 0.0_f64;
    let mut v = 0.0_f64;
    let mut max_x = 0.0_f64;
    let mut settle_step = max_steps;
    let mut settled_streak = 0usize;
    let mut samples: Vec<f64> = Vec::with_capacity(max_steps + 1);
    samples.push(0.0);

    let accel = |pos: f64, vel: f64| -> f64 { (-k * (pos - 1.0) - c * vel) / m };

    for step in 1..=max_steps {
        let k1x = v;
        let k1v = accel(x, v);

        let k2x = v + 0.5 * dt * k1v;
        let k2v = accel(x + 0.5 * dt * k1x, k2x);

        let k3x = v + 0.5 * dt * k2v;
        let k3v = accel(x + 0.5 * dt * k2x, k3x);

        let k4x = v + dt * k3v;
        let k4v = accel(x + dt * k3x, k4x);

        x += (dt / 6.0) * (k1x + 2.0 * k2x + 2.0 * k3x + k4x);
        v += (dt / 6.0) * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);

        if x > max_x {
            max_x = x;
        }
        samples.push(x);

        if (x - 1.0).abs() < 0.002 && v.abs() < 0.015 {
            settled_streak += 1;
            if settled_streak >= 25 && settle_step == max_steps {
                settle_step = step.saturating_sub(24).max(1);
                break;
            }
        } else {
            settled_streak = 0;
        }
    }

    let settle_ms = (settle_step as u32).clamp(60, 5_000);
    let overshoot_pct = ((max_x - 1.0).max(0.0) * 1000.0).round() / 10.0;

    // Sample 24 evenly spaced points across [0, settle_step] for CSS `linear(...)`
    let point_count = 24usize;
    let mut points = Vec::with_capacity(point_count + 1);
    for i in 0..=point_count {
        let idx = ((i * settle_step) / point_count).min(samples.len().saturating_sub(1));
        let val = if i == 0 {
            0.0
        } else if i == point_count {
            1.0
        } else {
            samples[idx]
        };
        points.push(format!("{val:.4}"));
    }
    let css_linear_easing = format!("linear({})", points.join(", "));
    let framer_config =
        format!("{{ type: \"spring\", stiffness: {k:.0}, damping: {c:.0}, mass: {m:.2} }}");
    let gsap_hint = match regime {
        SpringRegime::Underdamped => format!(
            "duration: {:.2}, ease: \"back.out({:.2})\" (or use exact CSS `{settle_ms}ms linear(...)`)",
            f64::from(settle_ms) / 1000.0,
            (1.1 + overshoot_pct / 12.0).clamp(1.1, 2.4)
        ),
        SpringRegime::CriticallyDamped => format!(
            "duration: {:.2}, ease: \"power3.out\"",
            f64::from(settle_ms) / 1000.0
        ),
        SpringRegime::Overdamped => format!(
            "duration: {:.2}, ease: \"power4.out\"",
            f64::from(settle_ms) / 1000.0
        ),
    };

    SpringSolution {
        stiffness: k,
        damping: c,
        mass: m,
        damping_ratio: (zeta * 1000.0).round() / 1000.0,
        regime,
        settle_ms,
        overshoot_pct,
        css_linear_easing,
        framer_config,
        gsap_hint,
    }
}

/// Curated motion curve preset from `iart-ai/motion-skills`.
#[derive(Debug, Clone, Copy)]
pub struct MotionCurvePreset {
    pub id: &'static str,
    pub use_case: &'static str,
    pub duration_ms: &'static str,
    pub css_easing: &'static str,
    pub gsap_ease: &'static str,
    pub principle: &'static str,
    pub stagger_rule: &'static str,
}

/// Declarative motion curve and duration timing matrix.
pub const MOTION_CURVES: &[MotionCurvePreset] = &[
    MotionCurvePreset {
        id: "snappy-ui",
        use_case: "Button press, toggle, hover feedback, tab indicator",
        duration_ms: "140-200ms",
        css_easing: "cubic-bezier(0.2, 0.8, 0.2, 1)",
        gsap_ease: "power2.out",
        principle: "Fast response, instant visual confirmation, zero sluggish lag",
        stagger_rule: "None (0ms) — direct manipulation must feel immediate",
    },
    MotionCurvePreset {
        id: "editorial-entrance",
        use_case: "Hero headline, section reveal, card grid appearance",
        duration_ms: "500-750ms",
        css_easing: "cubic-bezier(0.16, 1, 0.3, 1)",
        gsap_ease: "expo.out",
        principle: "Slow-out deceleration (heavy initial velocity settling softly into rest)",
        stagger_rule: "35-55ms per item, capped at <= 380ms total stagger window",
    },
    MotionCurvePreset {
        id: "drawer-sheet",
        use_case: "Modal, slide-over drawer, command palette, popover",
        duration_ms: "240-340ms",
        css_easing: "cubic-bezier(0.22, 1, 0.36, 1)",
        gsap_ease: "power3.out",
        principle: "Smooth spatial continuity from trigger anchor to rested surface",
        stagger_rule: "20-30ms for inner menu rows (max 6 staggered rows)",
    },
    MotionCurvePreset {
        id: "exit-fast",
        use_case: "Dismissing modals, tooltips, toasts, outgoing views",
        duration_ms: "120-180ms",
        css_easing: "cubic-bezier(0.4, 0, 1, 1)",
        gsap_ease: "power2.in",
        principle: "Exits are ~35% faster than entrances so departing chrome gets out of the way",
        stagger_rule: "0-15ms simultaneous fade/translate exit",
    },
    MotionCurvePreset {
        id: "spring-pop",
        use_case: "Tactile badges, likes, notification dots, celebratory micro-delight",
        duration_ms: "380-520ms",
        css_easing: "cubic-bezier(0.34, 1.56, 0.64, 1)",
        gsap_ease: "back.out(1.7)",
        principle: "Follow-through & subtle overshoot (never exceed 8-12% scale bounce)",
        stagger_rule: "40ms per element for small icon clusters",
    },
    MotionCurvePreset {
        id: "data-count",
        use_case: "KPI counters, bar charts, SVG stroke-dashoffset line reveals",
        duration_ms: "650-1100ms",
        css_easing: "cubic-bezier(0.19, 1, 0.22, 1)",
        gsap_ease: "expo.out",
        principle:
            "Smooth readability with tabular-nums so numeric digits never jitter horizontally",
        stagger_rule: "45-60ms across bars/series; always animate from real zero baseline",
    },
    MotionCurvePreset {
        id: "cinematic-scrub",
        use_case: "ScrollTrigger scrub timelines, horizontal scroll tracks, seamless loops",
        duration_ms: "scroll-linked or period T",
        css_easing: "linear",
        gsap_ease: "none",
        principle: "Direct 1:1 linear mapping between scroll/loop phase and motion progress",
        stagger_rule: "Phase-distributed across 0..1 progress",
    },
];

/// Standard video/motion canvas aspect formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoFormat {
    Landscape16x9,
    Vertical9x16,
    Square1x1,
    Portrait4x5,
    Custom,
}

impl VideoFormat {
    #[must_use]
    pub fn parse_label(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "16:9" | "landscape" | "youtube" | "hd" | "1080p" => Self::Landscape16x9,
            "9:16" | "vertical" | "shorts" | "reels" | "tiktok" => Self::Vertical9x16,
            "1:1" | "square" | "feed" => Self::Square1x1,
            "4:5" | "portrait" | "instagram" => Self::Portrait4x5,
            _ => Self::Custom,
        }
    }
}

/// Safe-area rectangle and platform chrome exclusions in exact pixels.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafeAreaSpec {
    pub format: VideoFormat,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub margin_top: u32,
    pub margin_right: u32,
    pub margin_bottom: u32,
    pub margin_left: u32,
    pub safe_x: u32,
    pub safe_y: u32,
    pub safe_width: u32,
    pub safe_height: u32,
    pub notes: String,
}

/// Computes exact broadcast / social-platform title-safe bounding box.
#[must_use]
pub fn compute_safe_area(
    format_label: &str,
    custom_width: Option<u32>,
    custom_height: Option<u32>,
) -> SafeAreaSpec {
    let format = VideoFormat::parse_label(format_label);
    let (w, h, mt, mr, mb, ml, notes) = match format {
        VideoFormat::Landscape16x9 => (
            1920,
            1080,
            86,
            154,
            86,
            154,
            "Standard 16:9 broadcast/YouTube 8% title-safe margin; keep lower-thirds above y=994.",
        ),
        VideoFormat::Vertical9x16 => (
            1080,
            1920,
            220,
            140,
            380,
            72,
            "9:16 Shorts/Reels/TikTok safe zone: reserves top 220px status chrome, right 140px like/share rail, bottom 380px captions/handle bar.",
        ),
        VideoFormat::Square1x1 => (
            1080,
            1080,
            86,
            86,
            86,
            86,
            "1:1 feed square with uniform 8% safe margin.",
        ),
        VideoFormat::Portrait4x5 => (
            1080,
            1350,
            108,
            86,
            135,
            86,
            "4:5 social portrait with 8% side margins and 10% bottom caption clearance.",
        ),
        VideoFormat::Custom => {
            let cw = custom_width.unwrap_or(1920).clamp(320, 7680);
            let ch = custom_height.unwrap_or(1080).clamp(240, 4320);
            let mx = (cw * 8) / 100;
            let my = (ch * 8) / 100;
            (
                cw,
                ch,
                my,
                mx,
                my,
                mx,
                "Custom canvas with uniform 8% title-safe margins.",
            )
        }
    };

    SafeAreaSpec {
        format,
        canvas_width: w,
        canvas_height: h,
        margin_top: mt,
        margin_right: mr,
        margin_bottom: mb,
        margin_left: ml,
        safe_x: ml,
        safe_y: mt,
        safe_width: w.saturating_sub(ml + mr),
        safe_height: h.saturating_sub(mt + mb),
        notes: notes.to_string(),
    }
}

/// Frame-accurate seamless loop mathematical parameters (`iart-ai/motion-skills`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoopMathSpec {
    pub fps: u32,
    pub duration_sec: f64,
    pub total_frames: u32,
    pub last_render_frame_index: u32,
    pub frame_step_sec: f64,
    pub angular_frequency_rad_per_sec: f64,
    pub item_count: u32,
    pub phase_step_rad: f64,
    pub stagger_delay_sec: f64,
    pub invariant: String,
}

/// Computes exact zero-hiccup loop closure parameters (`frame 0..total_frames-1`).
#[must_use]
pub fn compute_loop_math(fps: u32, duration_sec: f64, item_count: u32) -> LoopMathSpec {
    let safe_fps = fps.clamp(12, 120);
    let safe_dur = duration_sec.clamp(0.25, 300.0);
    let safe_items = item_count.clamp(1, 512);
    let total_frames = ((f64::from(safe_fps) * safe_dur).round() as u32).max(2);
    let exact_dur = f64::from(total_frames) / f64::from(safe_fps);
    let omega = (2.0 * PI) / exact_dur;
    let phase_step = (2.0 * PI) / f64::from(safe_items);
    let stagger = exact_dur / f64::from(safe_items);

    LoopMathSpec {
        fps: safe_fps,
        duration_sec: (exact_dur * 10_000.0).round() / 10_000.0,
        total_frames,
        last_render_frame_index: total_frames.saturating_sub(1),
        frame_step_sec: (1.0 / f64::from(safe_fps) * 1_000_000.0).round() / 1_000_000.0,
        angular_frequency_rad_per_sec: (omega * 10_000.0).round() / 10_000.0,
        item_count: safe_items,
        phase_step_rad: (phase_step * 10_000.0).round() / 10_000.0,
        stagger_delay_sec: (stagger * 10_000.0).round() / 10_000.0,
        invariant: format!(
            "Render frame indices `0..={}` (exclude index `{}` which duplicates frame 0). Evaluate periodic motion at `theta(f) = 2*PI * (f / {})` so wrap-around is C^inf continuous.",
            total_frames.saturating_sub(1),
            total_frames,
            total_frames
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_solve_spring_distinguishes_regimes_and_emits_css_linear() {
        let bouncy = solve_spring(300.0, 14.0, 1.0);
        assert_eq!(bouncy.regime, SpringRegime::Underdamped);
        assert!(bouncy.overshoot_pct > 5.0);
        assert!(bouncy.css_linear_easing.starts_with("linear(0.0000, "));
        assert!(bouncy.css_linear_easing.ends_with(", 1.0000)"));

        // Critical damping: c = 2 * sqrt(k * m) = 2 * sqrt(225) = 30
        let critical = solve_spring(225.0, 30.0, 1.0);
        assert_eq!(critical.regime, SpringRegime::CriticallyDamped);
        assert!(critical.overshoot_pct <= 0.2);

        let heavy = solve_spring(100.0, 40.0, 1.0);
        assert_eq!(heavy.regime, SpringRegime::Overdamped);
    }

    #[test]
    fn test_safe_area_and_seamless_loop_math() {
        let reels = compute_safe_area("9:16", None, None);
        assert_eq!(reels.canvas_width, 1080);
        assert_eq!(reels.canvas_height, 1920);
        assert_eq!(reels.margin_bottom, 380);
        assert_eq!(reels.safe_width, 1080 - 72 - 140);

        let loop_spec = compute_loop_math(60, 4.0, 8);
        assert_eq!(loop_spec.total_frames, 240);
        assert_eq!(loop_spec.last_render_frame_index, 239);
        assert!((loop_spec.stagger_delay_sec - 0.5).abs() < 1e-4);
    }
}
