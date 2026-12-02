pub mod design_audit;
pub mod design_systems;
pub mod frontend_checklist;
pub mod models;
pub mod motion;
pub mod scaffold;
pub mod seed;
pub mod store;
pub mod taste;
pub mod unslop;

pub use design_audit::{
    format_finish_gate_report, format_steer_playbook, load_design_waivers, record_design_waiver,
    run_design_finish_gate, AuditPriority, DesignAuditFinding, DesignFinishGateReport,
    DesignSteerMode, DesignWaiver, MAX_DESIGN_WAIVERS,
};
pub use design_systems::{
    check_wcag_contrast, extract_workspace_design_tokens, find_brand_preset,
    parse_workspace_design_md, render_brand_css_tokens, render_brand_design_md,
    search_brand_presets, wcag_contrast_ratio, BrandDesignPreset, ExtractedWorkspaceTokens,
    ParsedDesignMdTokens, WcagContrastReport, WcagLevel, BRAND_DESIGN_PRESETS,
};
pub use frontend_checklist::{
    format_frontend_checklist_report, run_frontend_checklist, ChecklistCategory, ChecklistItem,
    ChecklistPriority, ChecklistStatus, FrontEndChecklistReport,
};
pub use models::*;
pub use motion::{
    compute_loop_math, compute_safe_area, solve_spring, LoopMathSpec, MotionCurvePreset,
    SafeAreaSpec, SpringRegime, SpringSolution, VideoFormat, MOTION_CURVES,
};
pub use scaffold::{
    generate_import_statement, resolve_import_path, scaffold_custom_component,
    wire_import_into_file, ProjectConventions,
};
pub use seed::{detect_project_framework, seed_default_blocks, ProjectStackInfo};
pub use store::*;
pub use taste::{
    deal_art_direction, deal_art_direction_with_dials, deal_art_direction_with_options,
    detect_trade_tailoring, detect_ui_surface_kind, format_post_write_taste_notice,
    is_ui_source_file, lint_ui_source, ArtDirectionBrief, TasteDials, TasteLintFinding,
    TasteLintSeverity, UiSurfaceKind,
};

#[derive(Debug, thiserror::Error)]
pub enum BlockError {
    #[error("Component not found: {0}")]
    ComponentNotFound(String),
    #[error("Palette not found: {0}")]
    PaletteNotFound(String),
    #[error("Gradient not found: {0}")]
    GradientNotFound(String),
    #[error("Template not found: {0}")]
    TemplateNotFound(String),
    #[error("Invalid hex color code: '{0}' (expected #RGB or #RRGGBB)")]
    InvalidHexColor(String),
    #[error("Storage error: {0}")]
    Storage(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}
