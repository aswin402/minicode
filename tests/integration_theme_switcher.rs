use minicode::config::Config;
use minicode::ui::modal::ModalState;
use minicode::ui::Theme;
use ratatui::backend::TestBackend;
use ratatui::style::Color;
use ratatui::Terminal;
use std::fs;

#[test]
fn test_all_theme_palettes_and_detection() {
    // Theme::detect branches on terminal capabilities; pin a truecolor
    // terminal so named-theme palettes resolve deterministically in CI.
    std::env::set_var("COLORTERM", "truecolor");
    std::env::set_var("TERM", "xterm-256color");

    let themes = Theme::list_themes();
    assert!(themes.len() >= 25);

    // Verify all theme ids are unique
    let mut ids: Vec<String> = themes.iter().map(|t| t.id.clone()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), themes.len());

    // Verify Theme::detect maps correctly
    let tokyo = Theme::detect("tokyo-night");
    assert_eq!(tokyo.brand_accent, Color::Rgb(122, 162, 247));

    let catppuccin = Theme::detect("catppuccin");
    assert_eq!(catppuccin.brand_accent, Color::Rgb(203, 166, 247));

    let nord = Theme::detect("nord");
    assert_eq!(nord.brand_accent, Color::Rgb(136, 192, 208));

    let gruvbox = Theme::detect("gruvbox");
    assert_eq!(gruvbox.brand_accent, Color::Rgb(250, 189, 47));

    let dracula = Theme::detect("dracula");
    assert_eq!(dracula.brand_accent, Color::Rgb(189, 147, 249));

    let cyberpunk = Theme::detect("cyberpunk");
    assert_eq!(cyberpunk.brand_accent, Color::Rgb(0, 255, 102));

    let aura = Theme::detect("aura");
    assert_eq!(aura.brand_accent, Color::Rgb(162, 119, 255));

    let aura_plus = Theme::detect("aura-dark-plus");
    assert_eq!(aura_plus.bg_primary, Color::Rgb(14, 13, 19));
    assert_eq!(aura_plus.brand_accent, Color::Rgb(176, 132, 255));
    assert_eq!(Theme::default(), aura_plus);
    assert_eq!(Theme::detect("default"), aura_plus);
    assert_eq!(Theme::detect("auto"), aura_plus);
}

#[test]
fn test_theme_modal_rendering() {
    let theme = Theme::aura_dark();
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).unwrap();

    let modal = ModalState::new_theme_select(
        "catppuccin",
        "dual_pillars",
        "minimal",
        "cards",
        "pill",
        "unicode",
        "timeline",
    );

    terminal
        .draw(|f| {
            let area = f.area();
            modal.render(f, area, &theme);
        })
        .unwrap();

    let buffer = terminal.backend().buffer();
    let content: String = buffer.content().iter().map(|c| c.symbol()).collect();

    assert!(content.contains("MiniCode Appearance & Themes"));
    assert!(content.contains("APPEARANCE"));
    assert!(content.contains("Aura Dark"));
    assert!(content.contains("Tokyo Night"));
}

#[test]
fn test_config_save_theme_persistence() {
    let ws_guard = tempfile::tempdir().unwrap();
    let ws = ws_guard.path();
    let minicode_dir = ws.join(".minicode");
    fs::create_dir_all(&minicode_dir).unwrap();

    let mut config = Config::default();
    config.ui.theme = "tokyo-night".to_string();

    // Save configuration to workspace .minicode/config.toml
    config.save(Some(ws)).unwrap();

    // Verify file written
    let config_file = minicode_dir.join("config.toml");
    assert!(config_file.exists());

    // Load configuration back and verify persistence
    let loaded = Config::load(Some(ws), None).unwrap();
    assert_eq!(loaded.ui.theme, "tokyo-night");
}
