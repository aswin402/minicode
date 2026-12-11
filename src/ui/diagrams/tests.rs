use super::*;
use crate::ui::markdown::MarkdownRenderer;

fn lines_to_plain(lines: &[Line<'_>]) -> String {
    lines
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn test_bitmask_junction_merging_forms_crossings_and_tees() {
    let theme = Theme::default();
    let mut canvas = canvas::StyledCanvas::new(10, 5, false);
    canvas.draw_ortho_segment(1, 2, 7, 2, false, canvas::CellRole::EdgeLine);
    canvas.draw_ortho_segment(4, 0, 4, 4, false, canvas::CellRole::EdgeLine);
    let plain = lines_to_plain(&canvas.to_ratatui_lines(&theme, ""));
    assert!(
        plain.contains('┼'),
        "Horizontal + vertical segments must algebraically merge to '┼', got:\n{plain}"
    );
    assert!(plain.contains('─') && plain.contains('│'));
}

#[test]
fn test_flowchart_subgraphs_shapes_cycles_and_responsive_lr_to_td_reflow() {
    let theme = Theme::default();
    let mmd = r#"
flowchart LR
    subgraph Edge [API Gateway]
        Client([User]) --> Auth{JWT Valid?}
    end
    Auth -->|Yes| Svc[Order Service]
    Auth -.->|No| Err[401 Error]
    Svc ==> DB[(Postgres DB)]
    DB -.-> Svc
"#;
    // Wide terminal keeps LR layout
    let wide = render_visual_block("mermaid", mmd, &theme, 120, OutputStyle::Default)
        .expect("flowchart renders");
    let wide_txt = lines_to_plain(&wide);
    assert!(wide_txt.contains("flowchart diagram"));
    assert!(wide_txt.contains("API Gateway"));
    assert!(wide_txt.contains("Order Service"));
    assert!(wide_txt.contains("Postgres DB"));
    assert!(
        wide_txt.contains('═'),
        "Database shape uses cylinder double bars"
    );

    // Narrow terminal triggers Pele-style automatic LR -> TD reflow
    let narrow = render_visual_block("mermaid", mmd, &theme, 44, OutputStyle::Default)
        .expect("narrow reflow renders");
    let narrow_txt = lines_to_plain(&narrow);
    assert!(
        narrow_txt.contains("auto-fit"),
        "Narrow width should trigger automatic LR -> TD reflow, got:\n{narrow_txt}"
    );
}

#[test]
fn test_sequence_diagram_participants_arrows_self_calls_notes_and_blocks() {
    let theme = Theme::default();
    let mmd = r#"
sequenceDiagram
    participant U as User
    participant API as Gateway
    participant DB as Database
    U->>API: POST /orders
    API->>API: Validate JWT
    alt Cache Hit
        Note over API: Return cached response
        API-->>U: 200 OK
    else Cache Miss
        API->>DB: INSERT order
        DB-->>API: Row ID
        API-->>U: 201 Created
    end
"#;
    let lines = render_visual_block("mermaid", mmd, &theme, 96, OutputStyle::Default)
        .expect("sequence renders");
    let txt = lines_to_plain(&lines);
    assert!(txt.contains("sequence diagram"));
    assert!(txt.contains("User") && txt.contains("Gateway") && txt.contains("Database"));
    assert!(txt.contains("POST /orders"));
    assert!(txt.contains("[alt] Cache Hit"));
    assert!(txt.contains("[else] Cache Miss"));
    assert!(txt.contains('▶') && txt.contains('◀'));
}

#[test]
fn test_state_class_and_er_diagrams_render_cleanly() {
    let theme = Theme::default();

    let state_mmd = r#"
stateDiagram-v2
    [*] --> Idle
    Idle --> Running : start
    Running --> Done : finish
    Done --> [*]
"#;
    let state_lines = render_visual_block("mermaid", state_mmd, &theme, 80, OutputStyle::Default)
        .expect("state diagram renders");
    let state_txt = lines_to_plain(&state_lines);
    assert!(state_txt.contains("state diagram"));
    assert!(state_txt.contains('●') && state_txt.contains('◉'));
    assert!(state_txt.contains("Idle") && state_txt.contains("Running"));

    let class_mmd = r#"
classDiagram
    class Engine {
        +status: State
        +run() Result
    }
    class Planner {
        +steps: Vec
    }
    Engine --> Planner : delegates
"#;
    let class_lines = render_visual_block("mermaid", class_mmd, &theme, 80, OutputStyle::Default)
        .expect("class diagram renders");
    let class_txt = lines_to_plain(&class_lines);
    assert!(class_txt.contains("class diagram"));
    assert!(class_txt.contains("Engine") && class_txt.contains("+run() Result"));

    let er_mmd = r#"
erDiagram
    USER ||--o{ ORDER : places
    USER {
        uuid id PK
        string email UK
    }
    ORDER {
        uuid id PK
        int total
    }
"#;
    let er_lines = render_visual_block("mermaid", er_mmd, &theme, 88, OutputStyle::Default)
        .expect("er diagram renders");
    let er_txt = lines_to_plain(&er_lines);
    assert!(er_txt.contains("er diagram"));
    assert!(er_txt.contains("USER") && er_txt.contains("email: string [UK]"));
}

#[test]
fn test_xychart_braille_line_and_pie_chart_rendering_and_ascii_mode() {
    let theme = Theme::default();

    let xy_mmd = r#"
xychart-beta
    title "Latency vs Throughput"
    x-axis [v1, v2, v3, v4]
    y-axis "Score"
    bar [20, 45, 70, 95]
    line [25, 40, 75, 92]
"#;
    let xy_lines = render_visual_block("mermaid", xy_mmd, &theme, 80, OutputStyle::Default)
        .expect("xychart renders");
    let xy_txt = lines_to_plain(&xy_lines);
    assert!(xy_txt.contains("Latency vs Throughput"));
    assert!(xy_txt.contains("v1") && xy_txt.contains("v4"));
    assert!(
        xy_txt
            .chars()
            .any(|c| ('\u{2800}'..='\u{28FF}').contains(&c)),
        "Line series should plot using 2x4 Unicode Braille glyphs:\n{xy_txt}"
    );

    let pie_mmd = r#"
pie title Language Breakdown
    "Rust" : 68
    "TypeScript" : 22
    "Python" : 10
"#;
    let pie_lines = render_visual_block("mermaid", pie_mmd, &theme, 80, OutputStyle::Default)
        .expect("pie renders");
    let pie_txt = lines_to_plain(&pie_lines);
    assert!(pie_txt.contains("Language Breakdown"));
    assert!(pie_txt.contains("68.0%"));
    assert!(pie_txt.contains('█'));

    // Pure ASCII output style must contain zero Unicode box-drawing chars
    let ascii_lines = render_visual_block("mermaid", pie_mmd, &theme, 80, OutputStyle::Ascii)
        .expect("ascii pie renders");
    let ascii_txt = lines_to_plain(&ascii_lines);
    assert!(ascii_txt.contains('#') && !ascii_txt.contains('█') && !ascii_txt.contains('╭'));
}

#[test]
fn test_markdown_renderer_renders_mermaid_inline_handles_streaming_and_falls_back_gracefully() {
    let theme = Theme::default();

    // 1. Complete fenced mermaid renders visually inline inside MarkdownRenderer
    let md = "Architecture overview:\n\n```mermaid\nflowchart TD\n    A[CLI] --> B[Orchestrator]\n```\n\nDone.";
    let lines = MarkdownRenderer::render_with_width(md, &theme, 90);
    let txt = lines_to_plain(&lines);
    assert!(txt.contains("flowchart diagram"));
    assert!(txt.contains("CLI") && txt.contains("Orchestrator"));
    assert!(txt.contains("Done."));

    // 2. Unclosed mid-stream mermaid fence shows clean placeholder instead of raw syntax flicker
    let streaming = "Working:\n```mermaid\nflowchart TD";
    let stream_lines = MarkdownRenderer::render_with_width(streaming, &theme, 90);
    let stream_txt = lines_to_plain(&stream_lines);
    assert!(stream_txt.contains("rendering visual"));

    // 3. Invalid/unsupported mermaid falls back to normal fenced code block cleanly
    let invalid = "```mermaid\nunknownFutureDiagram\n    foo bar\n```";
    let fb_lines = MarkdownRenderer::render_with_width(invalid, &theme, 90);
    let fb_txt = lines_to_plain(&fb_lines);
    assert!(fb_txt.contains("unknownFutureDiagram") && fb_txt.contains("foo bar"));
}

#[test]
fn test_git_graph_and_timeline_diagrams_render_cleanly() {
    let theme = Theme::default();

    let git_mmd = r#"
gitGraph
    commit id: "init"
    branch feat/diagrams
    checkout feat/diagrams
    commit id: "sugiyama layout" type: HIGHLIGHT
    commit id: "braille charts"
    checkout main
    merge feat/diagrams tag: "v0.7.4"
"#;
    let git_lines = render_visual_block("mermaid", git_mmd, &theme, 92, OutputStyle::Default)
        .expect("gitGraph renders");
    let git_txt = lines_to_plain(&git_lines);
    assert!(git_txt.contains("gitGraph diagram"));
    assert!(git_txt.contains("feat/diagrams"));
    assert!(git_txt.contains("sugiyama layout"));
    assert!(git_txt.contains("[v0.7.4]"));
    assert!(git_txt.contains('◆') && git_txt.contains('◎'));

    let tl_mmd = r#"
timeline
    title MiniCode Visual Engine Roadmap
    section Phase 1
        Layout : Sugiyama layering : A* orthogonal routing
        Canvas : 4-bit bitmask junctions : 2x4 Braille plots
    section Phase 2
        Diagrams : gitGraph multi-lane rails
                 : timeline tracks & CodeGraph Mermaid mode
"#;
    let tl_lines = render_visual_block("mermaid", tl_mmd, &theme, 92, OutputStyle::Default)
        .expect("timeline renders");
    let tl_txt = lines_to_plain(&tl_lines);
    assert!(tl_txt.contains("timeline diagram"));
    assert!(tl_txt.contains("MiniCode Visual Engine Roadmap"));
    assert!(tl_txt.contains("[Phase 1]") && tl_txt.contains("[Phase 2]"));
    assert!(tl_txt.contains("Sugiyama layering"));
    assert!(tl_txt.contains("timeline tracks & CodeGraph Mermaid mode"));
}

#[test]
fn test_graph_visualizer_mermaid_mode_renders_inline_in_tui() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("src")).expect("mkdir src");
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub fn entry() { middle(); }\npub fn middle() { leaf(); }\npub fn leaf() {}\n",
    )
    .expect("write lib.rs");

    let mut graph = crate::context::graph::CodeGraph::new();
    graph.build_graph(dir.path()).expect("build graph");

    let mmd_block = crate::context::graph_visualizer::GraphVisualizer::render(
        dir.path(),
        &graph,
        "middle",
        crate::context::graph_visualizer::VisualizeMode::Mermaid,
        2,
    )
    .expect("render mermaid");
    assert!(mmd_block.starts_with("```mermaid\nflowchart TD"));
    assert!(mmd_block.contains("middle"));

    let theme = Theme::default();
    let rendered = MarkdownRenderer::render_with_width(&mmd_block, &theme, 88);
    let txt = lines_to_plain(&rendered);
    assert!(txt.contains("flowchart diagram"));
    assert!(txt.contains("entry") && txt.contains("middle") && txt.contains("leaf"));
}
