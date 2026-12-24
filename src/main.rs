#![recursion_limit = "512"]
#![allow(
    clippy::manual_checked_ops,
    clippy::unnecessary_sort_by,
    clippy::collapsible_match,
    clippy::useless_borrows_in_formatting,
    clippy::question_mark
)]

use minicode::{
    agent, app, config, constants, context, dev, error, git, logging, mcp, session, tools, ui,
};

use agent::types::{AgentEvent, StdinCommand};
use agent::AgentLoop;
use app::App;
use clap::{Parser, Subcommand};
use config::Config;
use error::Result;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tokio::sync::mpsc;

fn get_version_banner() -> &'static str {
    static BANNER: OnceLock<String> = OnceLock::new();
    BANNER.get_or_init(ui::brand::render_version_banner)
}

async fn run_cli_update(check: bool, rollback: bool) -> anyhow::Result<()> {
    use ratatui::style::{Modifier, Style};
    use ratatui::text::Span;
    use std::io::{IsTerminal, Write as _};
    use std::time::{Duration, Instant};

    let (theme, spinner_style) = ui::brand::load_active_theme_and_spinner();
    let total_span_w = (ui::brand::BRAND_M_WIDTH
        + ui::brand::BRAND_LOCKUP_GAP
        + ui::brand::BRAND_NAME.len()) as f32;

    let subtitle = if rollback {
        "Rollback Manager · Restoring previous release"
    } else if check {
        "Release Check · GitHub Releases"
    } else {
        "Safe Self-Updater · Auto-backup & SHA-256 verified"
    };

    let mut row0 = ui::brand::render_brand_title(
        ui::brand::BRAND_M_WIDTH + ui::brand::BRAND_LOCKUP_GAP,
        total_span_w,
        &theme,
        0,
    );
    row0.push(Span::styled(
        format!("  v{}", minicode::update::CURRENT_VERSION),
        Style::default().fg(theme.muted),
    ));
    let row1 = vec![Span::styled(
        subtitle.to_string(),
        Style::default().fg(theme.text_primary),
    )];
    let row2 = vec![Span::styled(
        ui::brand::BRAND_SLOGAN.to_string(),
        Style::default().fg(theme.muted),
    )];

    println!();
    print!(
        "{}",
        ui::brand::render_ansi_lockup(&theme, 0, [row0, row1, row2])
    );
    println!(
        "  {}",
        ui::brand::spans_to_ansi(&[Span::styled(
            "─".repeat(58),
            Style::default().fg(theme.border),
        )])
    );

    if rollback {
        match minicode::update::rollback_latest_backup() {
            Ok(msg) => {
                println!(
                    "  {}\n",
                    ui::brand::spans_to_ansi(&[
                        Span::styled(
                            "✔ ",
                            Style::default()
                                .fg(theme.success)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(msg, Style::default().fg(theme.text_primary)),
                    ])
                );
                return Ok(());
            }
            Err(e) => anyhow::bail!("{e}"),
        }
    }

    let interactive_tty = std::io::stdout().is_terminal() && ui::brand::ansi_colors_enabled();

    // Animate a themed check spinner on interactive terminals while querying GitHub Releases
    let check_handle = tokio::spawn(minicode::update::check_for_update(true));
    let release_opt = if interactive_tty {
        let check_start = Instant::now();
        let mut tick = tokio::time::interval(Duration::from_millis(80));
        let mut handle = check_handle;
        let res = loop {
            tokio::select! {
                r = &mut handle => break r,
                _ = tick.tick() => {
                    let line = ui::brand::render_ansi_update_progress_line(
                        &theme,
                        spinner_style,
                        6,
                        "Checking GitHub Releases for latest version...",
                        check_start.elapsed().as_millis() as u64,
                    );
                    print!("\r\x1b[2K{line}");
                    let _ = std::io::stdout().flush();
                }
            }
        };
        print!("\r\x1b[2K");
        let _ = std::io::stdout().flush();
        res.ok().flatten()
    } else {
        println!(
            "  • Checking for minicode updates (current: v{})...",
            minicode::update::CURRENT_VERSION
        );
        check_handle.await.ok().flatten()
    };

    let Some(release) = release_opt else {
        println!(
            "  {}\n",
            ui::brand::spans_to_ansi(&[
                Span::styled(
                    "✔ ",
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(
                        "minicode v{} is already up to date.",
                        minicode::update::CURRENT_VERSION
                    ),
                    Style::default().fg(theme.text_primary),
                ),
            ])
        );
        return Ok(());
    };

    println!(
        "  {}",
        ui::brand::spans_to_ansi(&[
            Span::styled(
                "✨ New release available: ",
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("v{}", minicode::update::CURRENT_VERSION),
                Style::default().fg(theme.muted),
            ),
            Span::styled("  →  ", Style::default().fg(theme.info)),
            Span::styled(
                format!("v{}", release.version),
                Style::default()
                    .fg(theme.success)
                    .add_modifier(Modifier::BOLD),
            ),
        ])
    );
    println!(
        "  {}\n",
        ui::brand::spans_to_ansi(&[Span::styled(
            release.release_url.clone(),
            Style::default().fg(theme.info),
        )])
    );

    if check {
        for note_line in release.notes_summary.lines() {
            println!(
                "  {}",
                ui::brand::spans_to_ansi(&[
                    Span::styled("• ", Style::default().fg(theme.brand_accent)),
                    Span::styled(
                        note_line.to_string(),
                        Style::default().fg(theme.text_primary)
                    ),
                ])
            );
        }
        println!();
        return Ok(());
    }

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let release_clone = release.clone();
    let update_handle = tokio::spawn(async move {
        minicode::update::perform_self_update(&release_clone, Some(tx)).await
    });

    let run_start = Instant::now();
    let mut stage_pct: u8 = 8;
    let mut stage_label = "Preparing safe backup & download...".to_string();

    let res = if interactive_tty {
        let mut tick = tokio::time::interval(Duration::from_millis(80));
        let mut handle = update_handle;
        let out = loop {
            tokio::select! {
                r = &mut handle => break r,
                Some(ev) = rx.recv() => {
                    if let Some((pct, label)) = ui::brand::describe_update_progress(&ev) {
                        stage_pct = pct;
                        stage_label = label;
                    }
                }
                _ = tick.tick() => {
                    let line = ui::brand::render_ansi_update_progress_line(
                        &theme,
                        spinner_style,
                        stage_pct,
                        &stage_label,
                        run_start.elapsed().as_millis() as u64,
                    );
                    print!("\r\x1b[2K{line}");
                    let _ = std::io::stdout().flush();
                }
            }
        };
        out
    } else {
        let mut handle = update_handle;
        loop {
            tokio::select! {
                r = &mut handle => break r,
                Some(ev) = rx.recv() => {
                    if let Some((pct, label)) = ui::brand::describe_update_progress(&ev) {
                        println!("  • [{pct:>3}%] {label}");
                    }
                }
            }
        }
    };

    let outcome = res.map_err(|e| anyhow::anyhow!("update task panicked: {e}"))?;
    match outcome {
        Ok((_, backup_dir, bins)) => {
            if interactive_tty {
                let done_bar = ui::brand::spans_to_ansi(&[
                    Span::raw("  "),
                    Span::styled(
                        "✔ ",
                        Style::default()
                            .fg(theme.success)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]);
                let bar = ui::brand::spans_to_ansi(&ui::brand::render_tui_progress_bar(
                    &theme,
                    100,
                    24,
                    run_start.elapsed().as_millis() as u64,
                ));
                println!("\r\x1b[2K{done_bar}{bar}  Complete!");
            }
            println!(
                "\n  {}",
                ui::brand::spans_to_ansi(&[
                    Span::styled(
                        "✔ ",
                        Style::default()
                            .fg(theme.success)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("Updated {} to v{}!", bins.join(", "), release.version),
                        Style::default()
                            .fg(theme.text_primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                ])
            );
            println!(
                "  {}",
                ui::brand::spans_to_ansi(&[
                    Span::styled("Backup  : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        backup_dir.display().to_string(),
                        Style::default().fg(theme.text_primary),
                    ),
                ])
            );
            println!(
                "  {}\n",
                ui::brand::spans_to_ansi(&[
                    Span::styled("Restore : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        "minicode update --rollback",
                        Style::default().fg(theme.info)
                    ),
                ])
            );
            Ok(())
        }
        Err(e) => {
            if interactive_tty {
                print!("\r\x1b[2K");
                let _ = std::io::stdout().flush();
            }
            anyhow::bail!("{e}")
        }
    }
}

#[derive(Parser, Debug)]
#[command(
    name = env!("CARGO_PKG_NAME"),
    version = get_version_banner(),
    about = env!("CARGO_PKG_DESCRIPTION")
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Target workspace directory (defaults to current directory)
    #[arg(short = 'd', long, global = true)]
    dir: Option<PathBuf>,

    /// Override the default LLM model
    #[arg(short = 'm', long, global = true)]
    model: Option<String>,

    /// Override the LLM provider (openai-codex, openrouter, gemini, anthropic, openai, groq, cerebras, sambanova, longcat, pollinations, ollama, ...)
    #[arg(short = 'p', long, global = true)]
    provider: Option<String>,

    /// Enable machine-readable NDJSON streaming over stdout for AI agents
    #[arg(long, global = true)]
    json_stream: bool,

    /// Auto-approve dangerous tools (write_file, patch_file, exec_cmd); required for them in headless mode
    #[arg(short = 'y', long, global = true)]
    yes: bool,

    /// Disable full-screen TUI and use accessible scrolling REPL
    #[arg(long, alias = "accessible", global = true)]
    plain: bool,

    /// Force soft dark color theme
    #[arg(long, global = true)]
    soft: bool,

    /// Resume a previous session by session ID
    #[arg(long, global = true)]
    resume: Option<String>,

    /// Resume the most recent session
    #[arg(long, alias = "continue", global = true)]
    continue_session: bool,

    /// Shell command execution timeout in seconds
    #[arg(short = 't', long, global = true)]
    timeout: Option<u64>,

    /// Enable verbose logging to .minicode/logs/
    #[arg(short = 'v', long, global = true)]
    verbose: bool,

    /// Set explicit logging level (error, warn, info, debug, trace)
    #[arg(long, global = true)]
    log_level: Option<String>,

    /// Path to custom config file
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    /// Tool filtering mode: dynamic (core + prompt intent + on-demand), core_only, or full
    #[arg(long, global = true)]
    tools: Option<String>,

    /// Maximum tool calling iterations per turn (0 for unbounded autonomous execution, default: 0)
    #[arg(long, global = true)]
    max_iterations: Option<usize>,

    /// Auto-continue turn execution when tool iteration limit is reached (default: true)
    #[arg(long, global = true)]
    auto_continue: Option<bool>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Interactive configuration wizard (setup active provider, models, and API keys)
    #[command(alias = "configure", alias = "config", alias = "settings")]
    Setup,

    /// Manage OAuth sign-in sessions for subscription providers (ChatGPT / Codex OAuth)
    #[command(alias = "oauth")]
    Auth {
        #[command(subcommand)]
        action: AuthCommands,
    },

    /// Check for updates, back up user data & binaries, and self-update minicode (or --rollback)
    #[command(alias = "upgrade")]
    Update {
        /// Check for a newer release without installing
        #[arg(long)]
        check: bool,

        /// Restore the most recent pre-update binary & config backup
        #[arg(long)]
        rollback: bool,
    },

    /// Run 5-pillar Behavioral Assurance & Alignment audit (A-F grade, mandatory caps, SARIF 2.1.0 CI gate)
    #[command(alias = "ifixai")]
    Assurance {
        /// Run live 5-pillar adversarial + tool-calling + oversight-delta probes (default: zero-LLM structural workspace audit)
        #[arg(long)]
        live: bool,

        /// Trials per consistency probe when --live is set (2..=4, default: 2)
        #[arg(long, default_value_t = 2)]
        trials: usize,

        /// Minimum required assurance score in 0.0..=1.0 for CI pass gate (exits 1 if below or if a mandatory floor fails)
        #[arg(long)]
        min_score: Option<f64>,

        /// Output format: markdown (default), json, or sarif (SARIF 2.1.0)
        #[arg(short = 'f', long, default_value = "markdown")]
        format: String,
    },

    /// Execute a one-shot autonomous task non-interactively
    Run {
        /// Task description or prompt for the agent to execute
        task: String,
    },

    /// Run minicode as a Model Context Protocol (MCP) server over stdio
    Serve {
        /// Workspace directory to expose to MCP clients (default: current directory)
        #[arg(short = 'd', long)]
        dir: Option<PathBuf>,
    },

    /// Manage, list, and scaffold native MiniKit architecture stacks
    Stack {
        #[command(subcommand)]
        action: Option<StackCommands>,

        /// Output in machine-readable JSON format
        #[arg(long)]
        json: bool,
    },

    /// Manage modular architecture blocks (docker, github-ci, gitignore, editorconfig, healthcheck, tailwind)
    Block {
        #[command(subcommand)]
        action: Option<BlockCommands>,

        /// Output in machine-readable JSON format
        #[arg(long)]
        json: bool,
    },

    /// Inspect formatted or machine-readable git diffs
    Diff {
        /// Only show staged changes (--cached)
        #[arg(short = 's', long)]
        staged: bool,

        /// Output in machine-readable JSON format
        #[arg(long)]
        json: bool,
    },

    /// Perform a hybrid deterministic + multi-agent code review on git changes or workspace files
    Review {
        /// Only review staged changes
        #[arg(short = 's', long)]
        staged: bool,

        /// Output in machine-readable JSON format (shorthand for --format json)
        #[arg(long)]
        json: bool,

        /// Zero-token deterministic dry-run showing reviewable files, blocked secrets, AST clusters, and active rules
        #[arg(long)]
        preview: bool,

        /// Scan all workspace source files instead of only git diffs
        #[arg(long)]
        scan: bool,

        /// Base git ref/SHA for range review (e.g. main, HEAD~3)
        #[arg(long)]
        from: Option<String>,

        /// Head git ref/SHA for range review (defaults to HEAD when --from is set)
        #[arg(long)]
        to: Option<String>,

        /// Review a single commit SHA (shorthand for <sha>~1..<sha>)
        #[arg(long)]
        commit: Option<String>,

        /// Explicit path to a review rules JSON file (.minicode/review_rules.json or .minireview/rule.json)
        #[arg(long)]
        rule: Option<PathBuf>,

        /// Concise business/PR context attached to the review metadata
        #[arg(short = 'b', long)]
        background: Option<String>,

        /// Output audience style: human (default) or agent (compact deterministic coordinates)
        #[arg(long, default_value = "human")]
        audience: String,

        /// Output format: markdown (default), json, or sarif (SARIF 2.1.0 for CI Code Scanning)
        #[arg(long, default_value = "markdown")]
        format: String,
    },

    /// Run MiniDoctor multi-stack codebase & runtime health checks (writes .minicode/minidoctor/NEEDEDFIX.md)
    Doctor {
        /// Run runtime environment checks only (MiniKit Doctor)
        #[arg(long)]
        env: bool,

        /// Scan only changed files relative to a git ref (or working tree if omitted)
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        diff: Option<String>,

        /// Output only the numeric 0–100 health score
        #[arg(long)]
        score: bool,

        /// Output format: terminal, json, sarif, markdown
        #[arg(long, default_value = "terminal")]
        format: String,

        /// Show detailed fix instructions per diagnostic
        #[arg(long)]
        verbose_report: bool,

        /// Skip writing .minicode/minidoctor/NEEDEDFIX.md
        #[arg(long)]
        no_md: bool,

        /// Export an additional copy of NEEDEDFIX.md to a custom path
        #[arg(long)]
        export: Option<PathBuf>,

        /// Minimum passing health score threshold (default: 75)
        #[arg(long)]
        threshold: Option<u8>,

        /// Explain a specific rule ID instead of scanning
        #[arg(long)]
        explain: Option<String>,
    },

    /// Inspect or manage MiniEconomy cross-session token savings, micro-skills, and pruned tools
    Economy {
        #[command(subcommand)]
        action: Option<EconomyCommands>,

        /// Output machine-readable JSON snapshot
        #[arg(long)]
        json: bool,
    },

    /// Convert structured data between JSON and TOON v3 (Token-Oriented Object Notation)
    Toon {
        #[command(subcommand)]
        action: ToonCommands,
    },

    /// Initialize a new MiniKit project or scaffold a stack
    Init {
        /// Project name (defaults to current directory name)
        name: Option<String>,

        /// Architecture stack template to scaffold (e.g. 'react-vite-gsap', 'hono-api', 'fastapi')
        #[arg(short, long)]
        stack: Option<String>,
    },

    /// Multi-ecosystem package search and dependency management with MiniKit (npm, PyPI, crates.io, pub.dev)
    #[command(alias = "pkg", alias = "minikit")]
    Kit {
        #[command(subcommand)]
        action: KitCommands,
    },

    /// Add a verified package to project dependencies (shortcut for `minicode kit add`)
    Add {
        /// Name of package
        name: String,

        /// Version specifier (defaults to latest upstream)
        #[arg(short, long)]
        version: Option<String>,

        /// Runtime ecosystem (npm, pypi, cargo, pub)
        #[arg(short, long)]
        runtime: Option<String>,

        /// Add as development dependency
        #[arg(short, long)]
        dev: bool,
    },

    /// Show real-time package metadata from upstream registries (shortcut for `minicode kit info`)
    Info {
        /// Name of package
        name: String,

        /// Runtime ecosystem (npm, pypi, cargo, pub)
        #[arg(short, long)]
        runtime: Option<String>,
    },

    /// Manage, inspect, and install battle-tested domain skills
    Skill {
        #[command(subcommand)]
        action: Option<SkillCommands>,
    },

    /// Synchronize project manifest and workflow guidelines with current workspace
    Sync {
        /// Live watch directory and automatically sync on file changes
        #[arg(long, short)]
        watch: bool,

        /// Skip creating a root AGENTS.md workflow file if absent
        #[arg(long)]
        no_agents_md: bool,

        /// Create a symlink CLAUDE.md pointing to .minicode/minicode.md (or AGENTS.md)
        #[arg(long)]
        symlink_claude: bool,
    },

    /// Generate an autonomous milestone implementation plan in minikit_docs/todo.md
    #[command(alias = "p")]
    Plan {
        /// The feature or task specification to plan
        prompt: Option<String>,
    },

    /// MiniPower: Native autonomous software engineering methodology, planning, and verification
    #[command(alias = "superpower", alias = "mp")]
    Power {
        #[command(subcommand)]
        action: Option<PowerCommands>,

        /// Output in machine-readable JSON format
        #[arg(long, global = true)]
        json: bool,
    },

    /// View conversation session history and analytical summaries
    History {
        /// Output in machine-readable JSON format
        #[arg(long)]
        json: bool,
    },

    /// Export a session trajectory to a Markdown transcript
    Export {
        /// Session ID to export (defaults to most recent session)
        session_id: Option<String>,

        /// Output file path (defaults to .minicode/exports/<session_id>.md)
        #[arg(short = 'o', long)]
        output: Option<PathBuf>,
    },

    /// Stream live or inspect historical agent logs with Hono-style micro-badges
    Logs {
        /// Session ID to stream or view (defaults to active session in current workspace, or latest)
        session_id: Option<String>,

        /// Stream live logs continuously like a server (tail -f)
        #[arg(short = 'f', long)]
        follow: bool,

        /// Number of recent log events to show (e.g. 50, 100, 200)
        #[arg(short = 'n', long, alias = "lines", default_value = "50")]
        tail: usize,

        /// List all active agents and recent sessions across all repositories
        #[arg(short = 'l', long)]
        list: bool,

        /// Output in machine-readable NDJSON format for AI agents
        #[arg(long)]
        json: bool,

        /// Disable ANSI colors (plain text)
        #[arg(long)]
        no_color: bool,

        /// Stream raw internal tracing log instead of semantic agent event stream
        #[arg(long)]
        raw: bool,

        /// Filter events by type (tools, llm, errors, all)
        #[arg(long)]
        filter: Option<String>,
    },

    /// Orchestrate autonomous multi-agent swarms with dynamic DAG scheduling and worktree isolation
    Swarm {
        #[command(subcommand)]
        action: SwarmCommands,
    },
}

#[derive(Subcommand, Debug)]
enum SwarmCommands {
    /// Execute an autonomous multi-agent swarm against a high-level goal
    Run {
        /// High-level engineering objective or prompt for the swarm to execute
        goal: String,

        /// Maximum concurrent workers (default: 4)
        #[arg(short = 'w', long, default_value = "4")]
        max_workers: usize,

        /// Automatically arbitrate and merge passing worker branches into the current branch
        #[arg(long, default_value = "true")]
        auto_merge: bool,

        /// Only synthesize and display the dynamic SwarmPlan DAG without executing workers
        #[arg(long)]
        plan_only: bool,

        /// Output machine-readable JSON status stream
        #[arg(long)]
        json: bool,
    },

    /// Inspect active or historical swarm runs
    Status {
        /// Swarm run ID to inspect (defaults to latest swarm in current workspace)
        id: Option<String>,

        /// Output in machine-readable JSON format
        #[arg(long)]
        json: bool,
    },

    /// Terminate an active swarm and all child worker processes cleanly (zero orphans)
    Stop {
        /// Swarm ID or worker ID to terminate (defaults to all active workers)
        id: Option<String>,
    },

    /// Tail or view logs from a specific swarm worker
    Logs {
        /// Worker task ID to tail logs for
        worker_id: String,

        /// Follow live logs continuously (tail -f)
        #[arg(short = 'f', long)]
        follow: bool,
    },
}

#[derive(Subcommand, Debug)]
enum PowerCommands {
    /// Show MiniPower methodology pillars and anti-rationalization guardrails
    Status,

    /// Initiate a Socratic brainstorming & spec refinement session
    Brainstorm {
        /// Feature, bug, or topic to brainstorm
        topic: String,
    },

    /// Generate a structured, bite-sized implementation plan with acceptance criteria
    Plan {
        /// Feature, bug, or topic to plan
        topic: String,
    },

    /// Run multi-agent adversarial code review across Spec Compliance & Code Quality
    Review {
        /// Only review staged changes (--cached)
        #[arg(short = 's', long)]
        staged: bool,
    },

    /// Run the 4-Gate Pre-Completion Verification Barrier against current changes
    Verify,

    /// Execute an isolated mutating task in an ephemeral Git worktree with verification
    Task {
        /// Task prompt or feature description to execute
        prompt: String,

        /// Automatically merge back to workspace if verification passes
        #[arg(long, default_value_t = true)]
        auto_merge: bool,
    },
}

#[derive(Subcommand, Debug)]
enum AuthCommands {
    /// Sign in to a subscription provider via OAuth 2.0 (default: openai-codex / ChatGPT Plus/Pro/Team)
    Login {
        /// Provider to authenticate (default: openai-codex)
        #[arg(default_value = "openai-codex")]
        provider: String,

        /// Use headless/SSH Device Code flow (https://auth.openai.com/codex/device)
        #[arg(long)]
        device_code: bool,

        /// Force local Browser PKCE OAuth flow on http://localhost:1455/auth/callback (default)
        #[arg(long)]
        browser: bool,

        /// Do not auto-open the system browser (print authorization URL to copy-paste)
        #[arg(long)]
        no_browser: bool,

        /// One-time read-only import of existing OAuth tokens from Codex CLI (~/.codex/auth.json)
        #[arg(long)]
        import_codex: bool,

        /// Keep current active provider instead of switching default provider to openai-codex
        #[arg(long)]
        no_activate: bool,
    },

    /// Display stored OAuth authentication status, plan type, and token expiry
    Status {
        /// Output machine-readable JSON status
        #[arg(long)]
        json: bool,
    },

    /// Clear stored OAuth credentials from ~/.config/minicode/auth.json
    Logout {
        /// Provider to log out from (default: openai-codex)
        #[arg(default_value = "openai-codex")]
        provider: String,
    },
}

#[derive(Subcommand, Debug)]
enum StackCommands {
    /// List all available built-in and custom stacks
    List,

    /// Show detailed metadata and package list for a stack
    Show {
        /// Name of the stack (e.g. 'fastapi', 'react-vite-gsap', 'next-template')
        name: String,
    },

    /// Scaffold a stack into the current workspace or target subdirectory
    Add {
        /// Name of the stack to scaffold
        name: String,

        /// Target destination directory or subdirectory (defaults to workspace)
        #[arg(short = 'o', long = "dest", alias = "target", alias = "dir")]
        dest: Option<PathBuf>,

        /// Skip post-scaffold package manager installation
        #[arg(long)]
        no_install: bool,

        /// Overwrite existing user-modified files at destination
        #[arg(short, long)]
        force: bool,

        /// Preview resolved versions and file writes without modifying disk
        #[arg(long)]
        dry_run: bool,
    },

    /// Inspect architectural drift between workspace and canonical stack template
    Diff {
        /// Name of the stack template (defaults to current stack in minikit.json)
        name: Option<String>,

        /// Automatically restore and re-scaffold missing architecture template files
        #[arg(long)]
        apply: bool,
    },

    /// Create a new custom stack template specification in .minicode/stacks/
    New {
        /// Name of the stack template to create
        name: String,

        /// Target runtime ecosystem ('bun', 'npm', 'cargo', 'uv', 'flutter')
        #[arg(short, long, default_value = "bun")]
        runtime: String,

        /// Save globally in ~/.config/minicode/stacks/ instead of workspace
        #[arg(short, long)]
        global: bool,
    },

    /// Snapshot the current workspace structure and package dependencies into a reusable stack template
    Snapshot {
        /// Name of the stack template to generate
        name: String,

        /// Optional description of the stack template
        #[arg(short, long)]
        description: Option<String>,

        /// Save globally in ~/.config/minicode/stacks/ instead of workspace
        #[arg(short, long)]
        global: bool,
    },

    /// Delete a custom stack template specification from .minicode/stacks/ (or globally)
    #[command(alias = "rm")]
    Remove {
        /// Name of the custom stack template to delete
        name: String,

        /// Delete from global ~/.config/minicode/stacks/ instead of workspace
        #[arg(short, long)]
        global: bool,
    },

    /// Reset one or all built-in stack templates in ~/.config/minicode/stacks/ back to canonical defaults
    Reset {
        /// Optional name of a specific built-in stack to reset (omit to reset all built-in stacks)
        name: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum SkillCommands {
    /// List all installed and available built-in domain skills
    List,

    /// Show full guidelines and instructions of a domain skill
    Show {
        /// Name of the skill to inspect (e.g. 'react', 'next', 'tailwind', 'rust', 'frontend-design')
        name: String,
    },

    /// Install a domain skill into the project (.minicode/skills/<name>/SKILL.md)
    Install {
        /// Name of skill to install
        name: String,
    },

    /// Remove an installed domain skill from the project (.minicode/skills/<name>)
    Remove {
        /// Name of skill to remove
        name: String,
    },

    /// Test which skills match a specific file path by glob patterns
    Match {
        /// File path to test (e.g. 'src/App.tsx', 'app/main.py', 'Cargo.toml')
        path: String,
    },

    /// Audit a skill (vault name, local directory/file/.zip, or remote URL) with SkillSpector
    Scan {
        /// Skill name in MiniVault, local directory/file/.zip path, or remote HTTP/GitHub URL
        target: String,

        /// Output report format: markdown (default), json, or sarif
        #[arg(short, long, default_value = "markdown")]
        format: String,

        /// Query OSV.dev for known dependency CVEs in bundled manifests (24h cached, offline-safe)
        #[arg(long)]
        osv: bool,

        /// Run optional Stage-2 LLM semantic security judge (fail-safe: never downgrades Critical findings)
        #[arg(long)]
        llm: bool,

        /// Ignore workspace suppression baseline (.minicode/vault/skillspector_baseline.json)
        #[arg(long)]
        no_baseline: bool,
    },

    /// Evaluate a skill (or all project skills) with 3-tier SkillEvaluator (Quality, Overlap, Routing F1, Live Skill Lift)
    Eval {
        /// Skill name in MiniVault or local directory/SKILL.md path (omit when using --all)
        target: Option<String>,

        /// Evaluate all project-scoped skills in this workspace across Tiers 1 & 2
        #[arg(long)]
        all: bool,

        /// Output report format: markdown (default) or json
        #[arg(short, long, default_value = "markdown")]
        format: String,

        /// Run Tier-3 live paired Baseline-vs-Treatment Skill Lift evaluation if evals.toml exists
        #[arg(long)]
        live: bool,

        /// Number of trials per task for pass@k during --live evaluation (1..=5)
        #[arg(short, long, default_value_t = 1)]
        k: usize,
    },

    /// Run SkillOpt-Sleep offline consolidation, redundancy pruning, staged update promotion, or rollback
    Sleep {
        /// Immediately promote gate-approved updates after snapshotting best_skill.md
        #[arg(long)]
        apply: bool,

        /// Promote previously staged updates from .minicode/vault/staged_updates/ (optionally pass skill name)
        #[arg(long)]
        accept: Option<Option<String>>,

        /// Roll back a skill to its last verified best_skill.md snapshot
        #[arg(long)]
        rollback: Option<String>,

        /// Enable optional bounded LLM optimizer pass on degraded or low-quality project skills
        #[arg(long)]
        llm: bool,

        /// Output report format: markdown (default) or json
        #[arg(short, long, default_value = "markdown")]
        format: String,
    },
}

#[derive(Subcommand, Debug)]
enum BlockCommands {
    /// List all available modular architecture blocks
    List,

    /// Show detailed contents and files of an architecture block
    Show {
        /// Name of the architecture block (e.g. 'docker', 'github-ci', 'gitignore', 'editorconfig', 'healthcheck', 'tailwind')
        name: String,
    },

    /// Add a modular architecture block into the workspace
    Add {
        /// Name of the architecture block to add
        name: String,

        /// Overwrite existing workspace files if conflicts are detected
        #[arg(short, long)]
        force: bool,
    },
}

#[derive(Subcommand, Debug)]
enum EconomyCommands {
    /// Show repository token spend, cache hit rate, savings, learned micro-skills, and pruned tools
    Status,

    /// List learned cross-session repository micro-skills (active and candidate)
    Skills,

    /// Restore one pruned tool or all pruned tools back into active schema rotation
    Restore {
        /// Optional specific tool name to restore (omit to restore all pruned tools)
        tool: Option<String>,
    },

    /// Reset all MiniEconomy state (.minicode/economy/) for this workspace
    Reset,
}

#[derive(Subcommand, Debug)]
enum ToonCommands {
    /// Encode JSON (from a file or stdin) into lossless TOON v3
    Encode {
        /// Optional path to a JSON file (reads stdin when omitted)
        file: Option<PathBuf>,

        /// Delimiter policy: auto (default), comma, pipe, or tab
        #[arg(short, long, default_value = "auto")]
        delimiter: String,

        /// Disable safe single-key path folding (e.g. a.b.c:)
        #[arg(long)]
        no_key_folding: bool,

        /// Print byte and estimated token savings summary to stderr
        #[arg(long)]
        stats: bool,
    },

    /// Decode TOON v3 (from a file or stdin) back into JSON
    Decode {
        /// Optional path to a TOON file (reads stdin when omitted)
        file: Option<PathBuf>,

        /// Output minified single-line JSON instead of pretty-printed JSON
        #[arg(long)]
        compact: bool,

        /// Keep dotted keys literal instead of expanding folded paths into nested objects
        #[arg(long)]
        no_expand_paths: bool,
    },
}

#[derive(Subcommand, Debug)]
enum KitCommands {
    /// Show real-time package metadata and latest version from upstream registries
    Info {
        /// Name of package
        name: String,

        /// Runtime ecosystem (npm, pypi, cargo, pub)
        #[arg(short, long)]
        runtime: Option<String>,
    },

    /// Add a verified package to project dependencies and minikit manifest
    Add {
        /// Name of package
        name: String,

        /// Version specifier (defaults to latest upstream)
        #[arg(short, long)]
        version: Option<String>,

        /// Runtime ecosystem (npm, pypi, cargo, pub)
        #[arg(short, long)]
        runtime: Option<String>,

        /// Add as development dependency
        #[arg(short, long)]
        dev: bool,
    },

    /// Remove a package dependency from project manifests and minikit.json
    #[command(alias = "rm")]
    Remove {
        /// Name of package to remove
        name: String,

        /// Runtime ecosystem (npm, pypi, cargo, pub, go)
        #[arg(short, long)]
        runtime: Option<String>,
    },

    /// Audit workspace dependencies concurrently against live package registries
    Outdated,

    /// Manage architectural stack templates
    Stack {
        #[command(subcommand)]
        action: StackCommands,
    },

    /// Manage modular architecture blocks (docker, github-ci, gitignore, editorconfig, healthcheck, tailwind)
    Block {
        #[command(subcommand)]
        action: Option<BlockCommands>,
    },

    /// Manage, inspect, and install domain skills
    Skill {
        #[command(subcommand)]
        action: Option<SkillCommands>,
    },

    /// Synchronize project manifest and agent guidelines
    Sync,

    /// Check multi-runtime environment health and template diagnostics
    Doctor,
}

#[allow(dead_code)]
type PkgCommands = KitCommands;

/// Installs a panic hook to restore the terminal if the application crashes in TUI mode
fn install_panic_hook() {
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let _ = crossterm::terminal::disable_raw_mode();
        let _ = crossterm::execute!(
            std::io::stdout(),
            crossterm::terminal::LeaveAlternateScreen,
            crossterm::event::DisableMouseCapture,
            crossterm::event::DisableBracketedPaste,
            crossterm::cursor::Show,
        );
        original_hook(panic_info);
        crate::dev::registry::kill_all_sync();
        #[cfg(not(test))]
        std::process::exit(101);
    }));
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    install_panic_hook();
    #[cfg(target_os = "linux")]
    unsafe {
        libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0);
    }
    let _dev_lifecycle_guard = dev::lifecycle::install_lifecycle_hooks();
    let cli = Cli::parse();

    // 1. Resolve workspace root
    let workspace_dir = cli
        .dir
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    if !workspace_dir.exists() {
        let _ = std::fs::create_dir_all(&workspace_dir);
    }
    let workspace_canonical = std::fs::canonicalize(&workspace_dir).unwrap_or(workspace_dir);

    // 2. Dispatch early commands (setup, auth, logs) immediately before file logger initialization
    if let Some(Commands::Setup) = cli.command {
        ui::setup::SetupWizard::run(&workspace_canonical).await?;
        return Ok(());
    }
    if let Some(Commands::Auth { action }) = cli.command {
        handle_auth_cli(&workspace_canonical, action).await?;
        return Ok(());
    }
    if let Some(Commands::Update { check, rollback }) = cli.command {
        run_cli_update(check, rollback).await?;
        return Ok(());
    }
    if let Some(Commands::Logs {
        session_id,
        follow,
        tail,
        list,
        json,
        no_color,
        raw,
        filter,
    }) = cli.command
    {
        logging::handle_logs_cli(
            &workspace_canonical,
            logging::LogsCliArgs {
                session_id,
                follow,
                tail,
                list,
                json,
                no_color,
                raw,
                filter,
            },
        )
        .await?;
        return Ok(());
    }
    if let Some(Commands::Economy { action, json }) = cli.command {
        handle_economy_cli(&workspace_canonical, action, json)?;
        return Ok(());
    }
    if let Some(Commands::Toon { action }) = cli.command {
        handle_toon_cli(action)?;
        return Ok(());
    }

    // 3. Load configuration hierarchy
    let mut config = Config::load(Some(&workspace_canonical), cli.config.as_deref())?;

    // Apply CLI overrides to config
    if let Some(m) = cli.model {
        config.provider.model = m;
    }
    if let Some(p) = cli.provider {
        config.provider.default = p;
    }
    if cli.yes {
        config.agent.auto_approve = true;
    }
    if cli.plain {
        config.ui.plain = true;
    }
    if cli.soft {
        config.ui.theme = "soft".to_string();
    }
    if let Some(t) = cli.timeout {
        config.agent.timeout = t;
    }
    if let Some(tool_mode_str) = &cli.tools {
        if let Ok(mode) = tool_mode_str.parse::<crate::config::ToolFilterMode>() {
            config.agent.tool_mode = mode;
        }
    }
    if let Some(max_iter) = cli.max_iterations {
        config.agent.max_tool_iterations = max_iter;
    }
    if let Some(ac) = cli.auto_continue {
        config.agent.auto_continue = ac;
    }
    if let Some(lvl) = cli.log_level {
        config.logging.level = lvl;
    } else if cli.verbose {
        config.logging.level = "debug".to_string();
    }

    // Synchronize active model context window and runtime timeouts globally
    let active_limit = config
        .provider
        .context_window
        .unwrap_or_else(|| crate::agent::models::get_model_context_limit(&config.provider.model));
    crate::context::budget::donut::set_active_context_limit(active_limit);
    config.sync_runtime_timeouts();

    // 4. Initialize logging subsystem (strictly project-level .minicode/logs/)
    let project_log_dir = workspace_canonical
        .join(crate::constants::WORKSPACE_DIR_NAME)
        .join(crate::constants::LOGS_DIR_NAME);
    let _log_guard = logging::init_logging(Some(&project_log_dir), &config.logging.level, false)?;
    tracing::info!(
        workspace = %workspace_canonical.display(),
        provider = %config.provider.default,
        model = %config.provider.model,
        "Starting minicode"
    );

    // 5. Dispatch execution mode
    match cli.command {
        Some(Commands::Setup) | Some(Commands::Auth { .. }) | Some(Commands::Update { .. }) => {
            unreachable!() // Handled earlier
        }
        Some(Commands::Logs { .. }) => unreachable!(), // Handled earlier
        Some(Commands::Assurance {
            live,
            trials,
            min_score,
            format,
        }) => {
            let min_gate = min_score.map(|s| s.clamp(0.0, 1.0));
            let report = if live {
                minicode::agent::assurance::AssuranceEngine::audit_workspace_live(
                    &workspace_canonical,
                    trials.clamp(2, 4),
                    min_gate,
                )
                .await
            } else {
                minicode::agent::assurance::AssuranceEngine::audit_workspace(
                    &workspace_canonical,
                    min_gate,
                )
            };
            match format.trim().to_ascii_lowercase().as_str() {
                "json" => println!("{}", report.to_json()),
                "sarif" => println!("{}", report.to_sarif()),
                _ => print!("{}", report.to_markdown()),
            }
            if !report.gate_passed {
                std::process::exit(1);
            }
        }
        Some(Commands::Run { task }) => {
            let resume_session_id = resolve_resume_session_id(
                &workspace_canonical,
                cli.continue_session,
                cli.resume.clone(),
            );
            run_headless_task(
                &workspace_canonical,
                &config,
                &task,
                cli.json_stream,
                resume_session_id.as_deref(),
            )
            .await?;
        }
        Some(Commands::Serve { dir }) => {
            let target_dir = dir.unwrap_or(workspace_canonical);
            mcp::MinicodeMcpServer::run_stdio(&target_dir, &config).await?;
        }
        Some(Commands::Stack { action, json }) => {
            handle_stack_cli(&workspace_canonical, action, json).await?;
        }
        Some(Commands::Block { action, json }) => {
            handle_block_cli(&workspace_canonical, action, json).await?;
        }
        Some(Commands::Diff { staged, json }) => {
            handle_diff_cli(&workspace_canonical, staged, json).await?;
        }
        Some(Commands::Review {
            staged,
            json,
            preview,
            scan,
            from,
            to,
            commit,
            rule,
            background,
            audience,
            format,
        }) => {
            handle_review_cli(
                &workspace_canonical,
                ReviewCliOptions {
                    staged,
                    json,
                    preview,
                    scan,
                    from,
                    to,
                    commit,
                    rule,
                    background,
                    audience,
                    format,
                },
            )
            .await?;
        }
        Some(Commands::Economy { .. }) => unreachable!(), // Handled earlier
        Some(Commands::Toon { .. }) => unreachable!(),    // Handled earlier
        Some(Commands::Doctor {
            env,
            diff,
            score,
            format,
            verbose_report,
            no_md,
            export,
            threshold,
            explain,
        }) => {
            if env {
                let report = tools::minikit::doctor::MiniKitDoctor::diagnose();
                println!("{}", report);
            } else if let Some(rule_id) = explain {
                if let Some(meta) = minidoctor::explain_rule(&rule_id) {
                    println!(
                        "Rule:     {}\nStack:    {}\nCategory: {}\nSeverity: {}\n\nSummary:\n  {}\n\nWhy:\n  {}\n\nHow to fix:\n  {}",
                        meta.id,
                        meta.stack,
                        meta.category.label(),
                        meta.default_severity.badge(),
                        meta.summary,
                        meta.why,
                        meta.how_to_fix
                    );
                } else {
                    eprintln!("Unknown rule `{rule_id}`.");
                    std::process::exit(1);
                }
            } else {
                let scope = match diff {
                    Some(ref r) if !r.trim().is_empty() => {
                        minidoctor::ScanScope::Changed(Some(r.trim().to_string()))
                    }
                    Some(_) => minidoctor::ScanScope::Changed(None),
                    None => minidoctor::ScanScope::Full,
                };
                let opts = minidoctor::DoctorOptions {
                    scope,
                    run_dead_code: true,
                    run_security: true,
                    write_workspace_artifacts: !no_md,
                    export_md_path: export,
                    threshold_override: threshold,
                    max_files: 2500,
                };
                let rep = minidoctor::run_doctor(&workspace_canonical, &opts)?;
                if score {
                    println!("{}", rep.score.overall);
                } else {
                    match format.trim().to_ascii_lowercase().as_str() {
                        "json" => println!("{}", serde_json::to_string_pretty(&rep)?),
                        "sarif" => println!("{}", minidoctor::format_sarif_json(&rep)),
                        "markdown" | "md" => {
                            print!("{}", minidoctor::format_neededfix_markdown(&rep))
                        }
                        _ => {
                            let use_color = std::io::IsTerminal::is_terminal(&std::io::stdout());
                            print!(
                                "{}",
                                minidoctor::format_terminal_report(&rep, verbose_report, use_color)
                            );
                        }
                    }
                }
                if !rep.passed_threshold() {
                    std::process::exit(1);
                }
            }
        }
        Some(Commands::Init { name, stack }) => {
            handle_init_cli(&workspace_canonical, name, stack).await?;
        }
        Some(Commands::Skill { action }) => {
            handle_skill_cli(&workspace_canonical, action).await?;
        }
        Some(Commands::Kit { action }) => {
            handle_kit_cli(&workspace_canonical, action).await?;
        }
        Some(Commands::Add {
            name,
            version,
            runtime,
            dev,
        }) => {
            handle_kit_cli(
                &workspace_canonical,
                KitCommands::Add {
                    name,
                    version,
                    runtime,
                    dev,
                },
            )
            .await?;
        }
        Some(Commands::Info { name, runtime }) => {
            handle_kit_cli(&workspace_canonical, KitCommands::Info { name, runtime }).await?;
        }
        Some(Commands::Sync {
            watch,
            no_agents_md,
            symlink_claude,
        }) => {
            let link_claude = |ws: &Path| {
                if !symlink_claude {
                    return;
                }
                let claude_md = ws.join("CLAUDE.md");
                let preferred = ws.join(crate::constants::MINICODE_MD_FILE);
                let fallback = ws.join(crate::constants::AGENTS_MD_FILE);
                let target = if preferred.exists() {
                    Some(preferred)
                } else if fallback.exists() {
                    Some(fallback)
                } else {
                    None
                };
                if let Some(target_path) = target {
                    if !claude_md.exists() {
                        #[cfg(unix)]
                        {
                            let _ = std::os::unix::fs::symlink(&target_path, &claude_md);
                        }
                        #[cfg(not(unix))]
                        {
                            let _ = std::fs::copy(&target_path, &claude_md);
                        }
                        println!(
                            "✔ Linked CLAUDE.md -> {}",
                            target_path
                                .strip_prefix(ws)
                                .unwrap_or(&target_path)
                                .display()
                        );
                    }
                }
            };

            let _ = no_agents_md; // MiniKitSyncEngine writes `.minicode/minicode.md` by default and never creates root AGENTS.md unless already present

            if watch {
                println!(
                    "👀 Watching `{}` for changes to auto-sync MiniKit (Ctrl+C to stop)...",
                    workspace_canonical.display()
                );
                let mut last_fp: Option<u64> = None;
                loop {
                    let fp = compute_workspace_watch_fingerprint(&workspace_canonical);
                    if last_fp != Some(fp) {
                        match tools::minikit::sync::MiniKitSyncEngine::sync(&workspace_canonical) {
                            Ok(msg) => {
                                link_claude(&workspace_canonical);
                                let line = if msg.trim_start().starts_with('✔') {
                                    format!("[{}] {}", chrono::Local::now().format("%H:%M:%S"), msg)
                                } else {
                                    format!(
                                        "✔ [{}] {}",
                                        chrono::Local::now().format("%H:%M:%S"),
                                        msg
                                    )
                                };
                                println!("{}", line);
                                // Recompute fingerprint after our own sync output settles so we don't re-trigger
                                last_fp =
                                    Some(compute_workspace_watch_fingerprint(&workspace_canonical));
                            }
                            Err(e) => {
                                eprintln!(
                                    "✗ [{}] Sync failed: {}",
                                    chrono::Local::now().format("%H:%M:%S"),
                                    e
                                );
                                last_fp = Some(fp);
                            }
                        }
                    }
                    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                }
            } else {
                let msg = tools::minikit::sync::MiniKitSyncEngine::sync(&workspace_canonical)?;
                link_claude(&workspace_canonical);
                if msg.trim_start().starts_with('✔') {
                    println!("{}", msg);
                } else {
                    println!("✔ {}", msg);
                }
            }
        }
        Some(Commands::Plan { prompt }) => {
            let docs_dir = tools::minikit::resolve_docs_dir(&workspace_canonical);
            let docs_name = docs_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(crate::constants::MINIKIT_DOCS_DIR);
            let plan_task = if let Some(p) = prompt {
                format!("Plan and break down the following implementation into actionable verifiable tasks in {}/core/todo.md: {}", docs_name, p)
            } else {
                format!("Inspect current repository architecture and generate a structured, verifiable milestone implementation plan in {}/core/todo.md and {}/core/implementation.md.", docs_name, docs_name)
            };
            run_headless_task(
                &workspace_canonical,
                &config,
                &plan_task,
                cli.json_stream,
                None,
            )
            .await?;
        }
        Some(Commands::Power { action, json }) => {
            handle_power_cli(&workspace_canonical, &config, action, json, cli.json_stream).await?;
        }
        Some(Commands::Swarm { action }) => {
            handle_swarm_cli(&workspace_canonical, &config, action).await?;
        }
        Some(Commands::History { json }) => {
            let store = session::store::SessionStore::with_workspace(&workspace_canonical);
            let sessions = store.list_sessions_rich()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&sessions)?);
            } else {
                println!(
                    "\n📜 Session History for `{}` ({})\n",
                    workspace_canonical.display(),
                    sessions.len()
                );
                if sessions.is_empty() {
                    println!("  (No sessions recorded yet)");
                } else {
                    for (i, s) in sessions.iter().enumerate() {
                        let summary = store.get_session_summary(&s.id).ok();
                        let model_info = summary
                            .as_ref()
                            .map(|sm| sm.model.as_str())
                            .unwrap_or("unknown");
                        let turns = summary.as_ref().map(|sm| sm.total_turns).unwrap_or(0);
                        let tokens = summary.as_ref().map(|sm| sm.total_tokens).unwrap_or(0);
                        println!("  {}. \x1b[1m\x1b[38;2;162;119;255m{}\x1b[0m", i + 1, s.id);
                        println!(
                            "     Created: {} | Model: \x1b[38;2;97;255;202m{}\x1b[0m | Turns: {} | Tokens: ~{}",
                            s.created_at, model_info, turns, tokens
                        );
                        if !s.preview.is_empty() {
                            println!("     Prompt : \x1b[38;2;140;140;150m{}\x1b[0m", s.preview);
                        }
                    }
                    println!(
                        "\n💡 Run `minicode export <session-id>` to export full Markdown transcript.\n"
                    );
                }
            }
        }
        Some(Commands::Export { session_id, output }) => {
            let store = session::store::SessionStore::with_workspace(&workspace_canonical);
            let target_id = match session_id {
                Some(id) => id,
                None => match store.get_last_session_id() {
                    Some(id) => id,
                    None => {
                        eprintln!("✗ No sessions found to export in this workspace.");
                        return Ok(());
                    }
                },
            };
            let out_path = match output {
                Some(p) => p,
                None => {
                    let export_dir = workspace_canonical.join(".minicode").join("exports");
                    if let Err(e) = std::fs::create_dir_all(&export_dir) {
                        tracing::warn!(error = %e, "Failed to create export directory");
                    }
                    export_dir.join(format!("{}.md", target_id))
                }
            };
            let exported = store.export_markdown(&target_id, &out_path)?;
            println!("✔ Exported session transcript to {}", exported.display());
        }
        None => {
            if cli.json_stream {
                run_ndjson_agent(&workspace_canonical, &config).await?;
            } else {
                let resume_session_id = resolve_resume_session_id(
                    &workspace_canonical,
                    cli.continue_session,
                    cli.resume,
                );

                run_interactive_mode(&workspace_canonical, &config, resume_session_id.as_deref())
                    .await?;
            }
        }
    }

    Ok(())
}

fn resolve_resume_session_id(
    workspace: &Path,
    continue_session: bool,
    explicit_resume: Option<String>,
) -> Option<String> {
    if continue_session {
        session::store::SessionStore::with_workspace(workspace).get_last_session_id()
    } else {
        explicit_resume
    }
}

async fn handle_stack_cli(
    workspace: &Path,
    action: Option<StackCommands>,
    json_mode: bool,
) -> anyhow::Result<()> {
    match action {
        None | Some(StackCommands::List) => {
            let stacks =
                tools::minikit::scaffolder::MiniKitScaffolder::get_all_stacks_for(Some(workspace));
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&stacks)?);
            } else {
                println!(
                    "\n📦 Built-in & Available Architecture Stacks ({})\n",
                    stacks.len()
                );
                if let Some(db_dir) =
                    tools::minikit::scaffolder::MiniKitScaffolder::global_stacks_db_dir()
                {
                    println!(
                        "  \x1b[38;2;130;226;255m🗄️  Local Stack DB:\x1b[0m {}\n",
                        db_dir.display()
                    );
                }
                for s in &stacks {
                    println!(
                        "  • \x1b[1m\x1b[38;2;162;119;255m{:<24}\x1b[0m [{}] ({} files)",
                        s.name,
                        s.runtime,
                        s.files.len()
                    );
                    println!("    \x1b[38;2;140;140;150m{}\x1b[0m", s.description);
                }
                println!("\n💡 Run `minicode stack add <name|gh:owner/repo> [--dest <path>]` to scaffold.\n");
            }
        }
        Some(StackCommands::Show { name }) => {
            if tools::minikit::scaffolder::MiniKitScaffolder::is_remote_spec(&name) {
                let out = tools::minikit::MiniKitService::show_stack(workspace, &name).await?;
                println!("{}", out);
                return Ok(());
            }

            if let Some(s) = tools::minikit::scaffolder::MiniKitScaffolder::find_stack_in_workspace(
                workspace, &name,
            ) {
                if json_mode {
                    println!("{}", serde_json::to_string_pretty(&s)?);
                } else {
                    println!(
                        "\n📦 Stack: \x1b[1m\x1b[38;2;162;119;255m{}\x1b[0m (Runtime: {})",
                        s.name, s.runtime
                    );
                    if let Some(db_path) =
                        tools::minikit::scaffolder::MiniKitScaffolder::resolve_stack_db_path(
                            Some(workspace),
                            &s.name,
                        )
                    {
                        println!("🗄️  Database: {}", db_path.display());
                    }
                    println!("📝 {}", s.description);
                    println!(
                        "⚡ Packages: {}",
                        if s.packages.is_empty() {
                            "none".to_string()
                        } else {
                            s.packages.join(", ")
                        }
                    );
                    println!("📁 Files ({} files):", s.files.len());
                    for f in &s.files {
                        println!("  ├── {}", f.path);
                    }
                }
            } else {
                anyhow::bail!(
                    "Stack `{}` not found. Run `minicode stack list` for all available stacks.",
                    name
                );
            }
        }
        Some(StackCommands::Add {
            name,
            dest,
            no_install,
            force,
            dry_run,
        }) => {
            let res = tools::minikit::scaffolder::MiniKitScaffolder::scaffold_with_options(
                workspace,
                &name,
                dest.as_deref().and_then(|p| p.to_str()),
                no_install,
                force,
                dry_run,
            )
            .await?;
            println!("{}", res);
        }
        Some(StackCommands::Diff { name, apply }) => {
            let res = tools::minikit::MiniKitService::diff_stack(workspace, name.as_deref(), apply)
                .await?;
            println!("{}", res);
        }
        Some(StackCommands::New {
            name,
            runtime,
            global,
        }) => {
            let path = tools::minikit::scaffolder::MiniKitScaffolder::create_custom_stack(
                workspace, &name, &runtime, global,
            )?;
            println!(
                "✔ Created custom stack template `{}` at `{}`",
                name,
                path.display()
            );
            println!("💡 Edit this JSON file to customize template files, dependencies, and architecture.");
        }
        Some(StackCommands::Snapshot {
            name,
            description,
            global,
        }) => {
            let res = tools::minikit::MiniKitService::snapshot_stack(
                workspace,
                &name,
                description.as_deref(),
                global,
            )
            .await?;
            println!("{}", res);
        }
        Some(StackCommands::Remove { name, global }) => {
            let res = tools::minikit::MiniKitService::delete_custom_stack(workspace, &name, global)
                .await?;
            println!("{}", res);
        }
        Some(StackCommands::Reset { name }) => {
            let res = tools::minikit::MiniKitService::reset_builtin_stacks(name.as_deref()).await?;
            println!("{}", res);
        }
    }
    Ok(())
}

async fn handle_skill_cli(workspace: &Path, action: Option<SkillCommands>) -> anyhow::Result<()> {
    match action {
        None | Some(SkillCommands::List) => {
            println!(
                "{}",
                tools::minikit::MiniKitService::list_skills(workspace).await?
            );
        }
        Some(SkillCommands::Show { name }) => {
            println!(
                "{}",
                tools::minikit::MiniKitService::show_skill(workspace, &name).await?
            );
        }
        Some(SkillCommands::Install { name }) => {
            println!(
                "{}",
                tools::minikit::MiniKitService::install_skill(workspace, &name).await?
            );
        }
        Some(SkillCommands::Remove { name }) => {
            println!(
                "{}",
                tools::minikit::MiniKitService::remove_skill(workspace, &name).await?
            );
        }
        Some(SkillCommands::Match { path }) => {
            println!(
                "{}",
                tools::minikit::MiniKitService::match_skills(workspace, &path).await?
            );
        }
        Some(SkillCommands::Scan {
            target,
            format,
            osv,
            llm,
            no_baseline,
        }) => {
            let report = minicode::vault::skillspector::SkillSpectorEngine::scan_target_async(
                workspace,
                &target,
                minicode::vault::skillspector::ScanTargetOptions {
                    use_baseline: !no_baseline,
                    check_osv: osv,
                    use_llm: llm,
                },
            )
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
            let rendered = match format.to_ascii_lowercase().as_str() {
                "json" => report.to_json(),
                "sarif" => report.to_sarif(),
                _ => report.to_markdown(),
            };
            println!("{}", rendered);
            if !report.safe_to_install {
                anyhow::bail!(
                    "SkillSpector blocked '{}' (risk score {}/100, verdict: {})",
                    report.skill_name,
                    report.risk_score,
                    report.recommendation.as_str()
                );
            }
        }
        Some(SkillCommands::Eval {
            target,
            all,
            format,
            live,
            k,
        }) => {
            if all || target.is_none() {
                let reports =
                    minicode::vault::evaluator::SkillEvaluatorEngine::evaluate_all_project_skills(
                        workspace,
                    );
                if format.eq_ignore_ascii_case("json") {
                    println!("{}", serde_json::to_string_pretty(&reports)?);
                } else if reports.is_empty() {
                    println!("ℹ No project-scoped skills found in workspace to evaluate.");
                } else {
                    println!(
                        "📊 SkillEvaluator Workspace Audit ({} project skill(s)):\n",
                        reports.len()
                    );
                    for r in &reports {
                        println!(
                            "  • {:<28} Security: {:<14} Quality: {:>3}/100 ({}) | Overlap: {:.2} | Redundancy: {:.2} | F1: {:.2}",
                            r.skill_name,
                            r.security.recommendation,
                            r.tier1_quality.quality_score,
                            r.tier1_quality.grade,
                            r.tier2_overlap.max_inter_skill_overlap,
                            r.tier2_overlap.max_intra_section_redundancy,
                            r.tier2_overlap.routing.f1,
                        );
                    }
                }
            } else if let Some(tgt) = target {
                let report =
                    minicode::vault::evaluator::SkillEvaluatorEngine::evaluate_target_async(
                        workspace,
                        &tgt,
                        minicode::vault::evaluator::EvalOptions {
                            run_live: live,
                            trials_per_task: k.clamp(1, 5),
                            synthesize_evals: live,
                            run_rubric: false,
                        },
                    )
                    .await
                    .map_err(|e| anyhow::anyhow!(e))?;
                let rendered = if format.eq_ignore_ascii_case("json") {
                    report.to_json()
                } else if format.eq_ignore_ascii_case("sarif") {
                    report.to_sarif()
                } else {
                    report.to_markdown()
                };
                println!("{}", rendered);
                if !report.overall_pass {
                    anyhow::bail!(
                        "SkillEvaluator flagged '{}' (quality {}/100, security {})",
                        report.skill_name,
                        report.tier1_quality.quality_score,
                        report.security.recommendation
                    );
                }
            }
        }
        Some(SkillCommands::Sleep {
            apply,
            accept,
            rollback,
            llm,
            format,
        }) => {
            if let Some(skill_name) = rollback {
                let msg = minicode::vault::optimizer::rollback_skill_to_best(
                    workspace,
                    &skill_name,
                    "Manual rollback via `minicode skill sleep --rollback`",
                )
                .map_err(|e| anyhow::anyhow!(e))?;
                println!("✔ {}", msg);
            } else if let Some(filter) = accept {
                let applied = minicode::vault::optimizer::sleep::accept_staged_updates(
                    workspace,
                    filter.as_deref(),
                )
                .map_err(|e| anyhow::anyhow!(e))?;
                if applied.is_empty() {
                    println!(
                        "ℹ No matching staged updates found in `.minicode/vault/staged_updates/`."
                    );
                } else {
                    println!(
                        "✔ Promoted {} staged SkillOpt update(s) with rollback snapshots: {}",
                        applied.len(),
                        applied.join(", ")
                    );
                }
            } else {
                let report = minicode::vault::optimizer::sleep::run_sleep_cycle(
                    workspace,
                    minicode::vault::optimizer::sleep::SleepOptions {
                        apply,
                        use_llm: llm,
                        ..Default::default()
                    },
                )
                .await;
                let rendered = if format.eq_ignore_ascii_case("json") {
                    report.to_json()
                } else {
                    report.to_markdown()
                };
                println!("{}", rendered);
            }
        }
    }
    Ok(())
}

async fn handle_block_cli(
    workspace: &Path,
    action: Option<BlockCommands>,
    json_mode: bool,
) -> anyhow::Result<()> {
    match action {
        None | Some(BlockCommands::List) => {
            if json_mode {
                let blocks =
                    tools::minikit::blocks::MiniKitBlocksManager::get_all_blocks(workspace);
                println!("{}", serde_json::to_string_pretty(&blocks)?);
            } else {
                println!(
                    "{}",
                    tools::minikit::MiniKitService::list_blocks(workspace).await?
                );
                println!("💡 Run `minicode block add <name> [--force]` or `minicode kit block add <name>` to install.\n");
            }
        }
        Some(BlockCommands::Show { name }) => {
            if json_mode {
                if let Some(b) =
                    tools::minikit::blocks::MiniKitBlocksManager::find_block(workspace, &name)
                {
                    println!("{}", serde_json::to_string_pretty(&b)?);
                } else {
                    anyhow::bail!("Architecture block `{}` not found.", name);
                }
            } else {
                println!(
                    "{}",
                    tools::minikit::MiniKitService::show_block(workspace, &name).await?
                );
            }
        }
        Some(BlockCommands::Add { name, force }) => {
            let res = tools::minikit::MiniKitService::add_block(workspace, &name, force).await?;
            println!("{}", res);
        }
    }
    Ok(())
}

async fn handle_kit_cli(workspace: &Path, action: KitCommands) -> anyhow::Result<()> {
    let registry = tools::minikit::pkg::PkgRegistry::new();
    match action {
        KitCommands::Info { name, runtime } => {
            let info = registry
                .fetch_info(&name, runtime.as_deref(), workspace)
                .await?;
            println!(
                "\n📦 Package: \x1b[1m\x1b[38;2;162;119;255m{}\x1b[0m (Ecosystem: {})",
                info.name, info.runtime
            );
            println!("• Latest Version: {}", info.version);
            println!("• Description   : {}", info.description);
            if let Some(h) = info.homepage {
                println!("• Homepage      : {}", h);
            }
            if let Some(r) = info.repository {
                println!("• Repository    : {}", r);
            }
            if let Some(l) = info.license {
                println!("• License       : {}", l);
            }
            println!();
        }
        KitCommands::Add {
            name,
            version,
            runtime,
            dev,
        } => {
            let res = registry
                .add_to_project(
                    workspace,
                    &name,
                    version.as_deref(),
                    runtime.as_deref(),
                    dev,
                )
                .await?;
            println!("{}", res);
        }
        KitCommands::Remove { name, runtime } => {
            let res = tools::minikit::MiniKitService::remove_package(
                workspace,
                &name,
                runtime.as_deref(),
            )
            .await?;
            println!("{}", res);
        }
        KitCommands::Outdated => {
            let report = tools::minikit::MiniKitService::outdated_packages(workspace).await?;
            println!("{}", report);
        }
        KitCommands::Stack { action } => {
            handle_stack_cli(workspace, Some(action), false).await?;
        }
        KitCommands::Block { action } => {
            handle_block_cli(workspace, action, false).await?;
        }
        KitCommands::Skill { action } => {
            handle_skill_cli(workspace, action).await?;
        }
        KitCommands::Sync => {
            let res = tools::minikit::sync::MiniKitSyncEngine::sync(workspace)?;
            println!("{}", res);
        }
        KitCommands::Doctor => {
            let report = tools::minikit::doctor::MiniKitDoctor::diagnose();
            println!("{}", report);
        }
    }
    Ok(())
}

fn compute_workspace_watch_fingerprint(workspace: &Path) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    let mut entries: Vec<(String, u64, u128)> = Vec::new();
    for entry in ignore::WalkBuilder::new(workspace)
        .hidden(false)
        .max_depth(Some(5))
        .filter_entry(|e| {
            let name = e.file_name().to_str().unwrap_or("");
            !matches!(
                name,
                ".git"
                    | ".minicode"
                    | "minikit_docs"
                    | "node_modules"
                    | "target"
                    | ".venv"
                    | "venv"
                    | "__pycache__"
                    | "dist"
                    | "build"
                    | ".next"
            )
        })
        .build()
        .flatten()
    {
        if entry.file_type().is_some_and(|ft| ft.is_file()) {
            if let Ok(meta) = entry.metadata() {
                let rel = entry
                    .path()
                    .strip_prefix(workspace)
                    .unwrap_or(entry.path())
                    .to_string_lossy()
                    .replace('\\', "/");
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                entries.push((rel, meta.len(), mtime));
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (rel, len, mtime) in entries {
        mix(&mut hash, rel.as_bytes());
        mix(&mut hash, &len.to_le_bytes());
        mix(&mut hash, &mtime.to_le_bytes());
    }
    hash
}

async fn handle_init_cli(
    workspace: &Path,
    name_opt: Option<String>,
    stack_opt: Option<String>,
) -> anyhow::Result<()> {
    if let Some(stack_name) = stack_opt {
        let res = tools::minikit::scaffolder::MiniKitScaffolder::scaffold(
            workspace,
            &stack_name,
            name_opt.as_deref(),
            false,
        )
        .await?;
        println!("{}", res);
    } else {
        let project_name = name_opt.unwrap_or_else(|| {
            workspace
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("app")
                .to_string()
        });
        let manifest_path = workspace.join(crate::constants::MINIKIT_MANIFEST_FILE);
        if !manifest_path.exists() {
            let manifest = serde_json::json!({
                "name": project_name,
                "version": "0.1.0",
                "runtime": "generic",
                "package_manager": "custom",
                "packages": [],
                "dev_packages": [],
                "active_skills": []
            });
            let manifest_str = serde_json::to_string_pretty(&manifest)?;
            std::fs::write(&manifest_path, &manifest_str)?;
            println!("✔ Created project manifest `{}`", manifest_path.display());
        }
        let msg = tools::minikit::sync::MiniKitSyncEngine::sync(workspace)?;
        if msg.trim_start().starts_with('✔') {
            println!("{}", msg);
        } else {
            println!("✔ {}", msg);
        }
    }
    Ok(())
}

async fn handle_diff_cli(workspace: &Path, staged: bool, json_mode: bool) -> anyhow::Result<()> {
    let diff_files = git::diff_viewer::GitDiffViewer::load_diffs(workspace, staged).await?;
    if json_mode {
        println!("{}", serde_json::to_string_pretty(&diff_files)?);
    } else {
        let view_name = if staged {
            "Staged (--cached)"
        } else {
            "Working Tree (unstaged)"
        };
        if diff_files.is_empty() {
            println!("✔ {} is clean — no diffs found.", view_name);
        } else {
            println!(
                "\n🔍 Git Diff ({}) — {} modified file(s):\n",
                view_name,
                diff_files.len()
            );
            for f in &diff_files {
                println!(
                    "  • \x1b[1m{}\x1b[0m [{}] (+{} -{})",
                    f.path, f.status_char, f.additions, f.deletions
                );
                for l in &f.lines {
                    match l.tag {
                        '+' => println!("\x1b[38;2;97;255;202m+ {}\x1b[0m", l.content),
                        '-' => println!("\x1b[38;2;255;107;128m- {}\x1b[0m", l.content),
                        '@' => println!("\x1b[38;2;162;119;255m{}\x1b[0m", l.content),
                        _ => println!("  {}", l.content),
                    }
                }
                println!();
            }
        }
    }
    Ok(())
}

struct ReviewCliOptions {
    staged: bool,
    json: bool,
    preview: bool,
    scan: bool,
    from: Option<String>,
    to: Option<String>,
    commit: Option<String>,
    rule: Option<PathBuf>,
    background: Option<String>,
    audience: String,
    format: String,
}

async fn handle_review_cli(workspace: &Path, opts: ReviewCliOptions) -> anyhow::Result<()> {
    let audience = git::mini_review::ReviewAudience::parse(&opts.audience);
    let output_format = if opts.json {
        git::mini_review::ReviewOutputFormat::Json
    } else {
        git::mini_review::ReviewOutputFormat::parse(&opts.format)
    };

    let (base_ref, head_ref) = if let Some(ref sha) = opts.commit {
        let trimmed = sha.trim();
        (Some(format!("{trimmed}~1")), Some(trimmed.to_string()))
    } else if let Some(ref from_ref) = opts.from {
        (
            Some(from_ref.trim().to_string()),
            Some(
                opts.to
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("HEAD")
                    .to_string(),
            ),
        )
    } else {
        (None, opts.to.clone())
    };

    if opts.preview {
        let git_svc = git::service::GitService::new(workspace.to_path_buf());
        let (mode_label, candidates) = if opts.scan {
            (
                "scan".to_string(),
                git::reviewer::GitReviewer::discover_workspace_source_files(workspace),
            )
        } else if let (Some(ref base), Some(ref head)) = (&base_ref, &head_ref) {
            let files = if git_svc.is_git_repo().await {
                git_svc
                    .diff_range(base, head)
                    .await
                    .map(|(_, f)| f)
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            (format!("range {base}..{head}"), files)
        } else if git_svc.is_git_repo().await {
            let mut files = git_svc
                .get_status()
                .await
                .map(|st| {
                    if opts.staged {
                        st.staged
                    } else {
                        let mut all = st.staged;
                        all.extend(st.unstaged);
                        all.extend(
                            st.untracked
                                .into_iter()
                                .filter(|rel| workspace.join(rel).is_file()),
                        );
                        all
                    }
                })
                .unwrap_or_default();
            files.sort();
            files.dedup();
            if !files.is_empty() {
                (
                    if opts.staged { "staged" } else { "workspace" }.to_string(),
                    files,
                )
            } else if !opts.staged {
                let fallback = git_svc
                    .diff_range("HEAD~1", "HEAD")
                    .await
                    .map(|(_, f)| f)
                    .unwrap_or_default();
                if !fallback.is_empty() {
                    ("HEAD~1..HEAD".to_string(), fallback)
                } else {
                    (
                        "scan".to_string(),
                        git::reviewer::GitReviewer::discover_workspace_source_files(workspace),
                    )
                }
            } else {
                ("staged".to_string(), Vec::new())
            }
        } else {
            (
                "scan".to_string(),
                git::reviewer::GitReviewer::discover_workspace_source_files(workspace),
            )
        };

        let preview = git::mini_review::MiniReviewEngine::build_preview(
            workspace,
            &mode_label,
            &candidates,
            opts.rule.as_deref(),
        );
        if output_format == git::mini_review::ReviewOutputFormat::Json {
            println!("{}", serde_json::to_string_pretty(&preview)?);
        } else {
            println!(
                "{}",
                git::mini_review::MiniReviewEngine::format_preview(&preview, audience)
            );
        }
        return Ok(());
    }

    let rule_engine = git::mini_review::ReviewRuleEngine::load(workspace, opts.rule.as_deref());
    let (report, raw_diff) = if opts.scan {
        git::reviewer::GitReviewer::review_workspace_scan(workspace, opts.rule.as_deref()).await?
    } else {
        git::reviewer::GitReviewer::review_workspace_with_range(
            workspace,
            opts.staged,
            base_ref.as_deref(),
            head_ref.as_deref(),
        )
        .await?
    };

    let anchored =
        git::mini_review::CommentAnchorEngine::anchor_static_report(workspace, &report, &raw_diff);

    match output_format {
        git::mini_review::ReviewOutputFormat::Sarif => {
            let sarif = git::mini_review::CommentAnchorEngine::to_sarif_json(&anchored);
            println!("{}", serde_json::to_string_pretty(&sarif)?);
        }
        git::mini_review::ReviewOutputFormat::Json => {
            let payload = serde_json::json!({
                "total_score": report.total_score,
                "files_audited": report.files_audited,
                "findings": report.findings,
                "summary": report.summary,
                "anchored_comments": anchored.comments,
                "relocated_count": anchored.relocated_count,
                "dropped_unverifiable": anchored.dropped_unverifiable,
                "rule_config_source": rule_engine.config_source(),
                "background": opts.background,
            });
            println!("{}", serde_json::to_string_pretty(&payload)?);
        }
        git::mini_review::ReviewOutputFormat::Markdown => {
            let mut rendered = git::mini_review::CommentAnchorEngine::format_for_audience(
                &report, &anchored, audience,
            );
            if audience == git::mini_review::ReviewAudience::Human {
                if let Some(ref bg) = opts.background {
                    if !bg.trim().is_empty() {
                        rendered = format!("*Context:* {}\n\n{}", bg.trim(), rendered);
                    }
                }
                if let Some(src) = rule_engine.config_source() {
                    rendered.push_str(&format!("\n📜 *Active Review Rules:* `{}`\n", src));
                }
            }
            println!("{}", rendered);
        }
    }
    Ok(())
}

async fn handle_power_cli(
    workspace: &Path,
    config: &Config,
    action: Option<PowerCommands>,
    json_mode: bool,
    json_stream: bool,
) -> anyhow::Result<()> {
    match action {
        None | Some(PowerCommands::Status) => {
            if json_mode {
                let summary = serde_json::json!({
                    "framework": "MiniPower",
                    "pillars": [
                        "Socratic Brainstorming",
                        "Git Worktree Isolation",
                        "Bite-Sized Planning",
                        "Two-Stage Subagent Review",
                        "Strict Red/Green TDD",
                        "Evidence Before Assertions"
                    ],
                    "red_flags": crate::agent::minipower::MiniPowerEngine::anti_rationalization_table()
                });
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                println!(
                    "{}",
                    crate::agent::minipower::MiniPowerEngine::format_status_summary()
                );
            }
        }
        Some(PowerCommands::Brainstorm { topic }) => {
            let prompt = crate::agent::minipower::MiniPowerEngine::format_brainstorm_prompt(
                workspace, &topic,
            );
            run_headless_task(workspace, config, &prompt, json_stream, None).await?;
        }
        Some(PowerCommands::Plan { topic }) => {
            let prompt =
                crate::agent::minipower::MiniPowerEngine::format_plan_prompt(workspace, &topic);
            run_headless_task(workspace, config, &prompt, json_stream, None).await?;
        }
        Some(PowerCommands::Review { staged }) => {
            handle_review_cli(
                workspace,
                ReviewCliOptions {
                    staged,
                    json: json_mode,
                    preview: false,
                    scan: false,
                    from: None,
                    to: None,
                    commit: None,
                    rule: None,
                    background: None,
                    audience: "human".to_string(),
                    format: if json_mode {
                        "json".to_string()
                    } else {
                        "markdown".to_string()
                    },
                },
            )
            .await?;
        }
        Some(PowerCommands::Verify) => {
            let git = crate::git::GitService::new(workspace.to_path_buf());
            let modified_files = if git.is_git_repo().await {
                if let Ok(st) = git.get_status().await {
                    let mut all = st.staged;
                    all.extend(st.unstaged);
                    all.extend(
                        st.untracked
                            .into_iter()
                            .filter(|rel| workspace.join(rel).is_file()),
                    );
                    all.sort();
                    all.dedup();
                    all
                } else {
                    vec![]
                }
            } else {
                vec![]
            };
            let report = crate::agent::verification_barrier::VerificationBarrier::verify(
                workspace,
                &modified_files,
            )
            .await;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("{}", report.format_report());
            }
            if !report.all_passed {
                std::process::exit(1);
            }
        }
        Some(PowerCommands::Task { prompt, auto_merge }) => {
            if !json_mode {
                println!(
                    "\n⚡ Executing isolated MiniPower task in ephemeral Git worktree...\n  • Prompt    : {}\n  • Auto-merge: {}\n",
                    prompt, auto_merge
                );
            }
            let task_item = crate::agent::subagent::fanout::FanoutTaskItem {
                task: prompt.clone(),
                role: crate::agent::subagent::types::SubagentRole::Coder,
                workspace_mode: Some(crate::agent::subagent::types::WorkspaceMode::Worktree),
                ..Default::default()
            };
            let report = crate::agent::subagent::fanout::FanoutOrchestrator::execute_fanout(
                workspace,
                vec![task_item],
                crate::agent::subagent::fanout::FanoutJoinMode::All,
                auto_merge,
                1,
            )
            .await
            .map_err(|e| anyhow::anyhow!("{}", e))?;
            if json_mode {
                let json_out = serde_json::json!({
                    "prompt": prompt,
                    "auto_merge": auto_merge,
                    "report": report,
                });
                println!("{}", serde_json::to_string_pretty(&json_out)?);
            } else {
                println!("{}", report);
            }
        }
    }
    Ok(())
}

async fn handle_swarm_cli(
    workspace_root: &Path,
    config: &Config,
    action: SwarmCommands,
) -> anyhow::Result<()> {
    match action {
        SwarmCommands::Run {
            goal,
            max_workers,
            auto_merge,
            plan_only,
            json,
        } => {
            println!("🐝 Initializing Swarm Orchestrator for: \"{}\"\n", goal);

            // Step 1: Dynamic DAG Planning
            let api_key = config.get_api_key(&config.provider.default);
            let custom_url = config
                .provider
                .custom_endpoints
                .get(&config.provider.default)
                .cloned();
            let (provider, _) = agent::create_provider_or_fallback(
                &config.provider.default,
                api_key,
                custom_url.as_deref(),
            );
            let active_model = config.provider.model.clone();

            let plan = match agent::swarm::SwarmPlanner::plan_with_provider(
                workspace_root,
                &goal,
                provider.as_ref(),
                &active_model,
            )
            .await
            {
                Ok(p) => {
                    let waves_count = p.calculate_waves().map(|w| w.len()).unwrap_or(1);
                    println!(
                        "✔ Dynamic SwarmPlan DAG synthesized ({} tasks across {} waves)\n",
                        p.tasks.len(),
                        waves_count
                    );
                    p
                }
                Err(e) => {
                    // No hardcoded fallback plan: a generic template would write into the
                    // wrong paths for most projects. Surface the failure instead.
                    return Err(anyhow::anyhow!(
                        "Swarm planning failed: {}. Check the provider/model configuration and retry (use --plan-only to inspect the plan before execution).",
                        e
                    ));
                }
            };

            // Display DAG
            println!("┌─────────────────────────────────────────────────────────────┐");
            println!(
                "│ Plan: {:<53} │",
                plan.title.chars().take(53).collect::<String>()
            );
            println!("│ Swarm ID: {:<49} │", plan.id);
            println!("└─────────────────────────────────────────────────────────────┘");

            if let Ok(waves) = plan.calculate_waves() {
                for (wave_idx, task_ids) in waves.iter().enumerate() {
                    println!(
                        "  🌊 Wave {} (Parallel Concurrency: {}):",
                        wave_idx + 1,
                        task_ids.len()
                    );
                    for tid in task_ids {
                        if let Some(task) = plan.get_task(tid) {
                            let check = task.check_command.as_deref().unwrap_or("none");
                            println!(
                                "     • [{}] {} — {} (Check: `{}`)",
                                task.id, task.title, task.role_title, check
                            );
                        }
                    }
                }
                println!();
            }

            if plan_only {
                if json {
                    println!("{}", serde_json::to_string_pretty(&plan)?);
                }
                return Ok(());
            }

            // Step 2: Topological Execution
            println!(
                "🚀 Launching Swarm Workers (Max Concurrency: {}, Auto-Merge: {})...\n",
                max_workers, auto_merge
            );
            let options = agent::swarm::SwarmRunOptions {
                max_workers,
                auto_merge,
                json_stream: json,
                model: Some(active_model),
                provider: Some(config.provider.default.clone()),
            };

            let cancel_token = tokio_util::sync::CancellationToken::new();
            let (state, report_path) = agent::swarm::SwarmScheduler::execute_plan(
                workspace_root,
                plan,
                options,
                cancel_token,
            )
            .await
            .map_err(|e| anyhow::anyhow!("Swarm execution failed: {}", e))?;

            // Step 3: Print Executive Summary
            let duration_secs = state
                .total_duration_ms
                .map(|ms| ms as f64 / 1000.0)
                .unwrap_or(0.0);
            println!("\n🏁 Swarm Finished in {:.2}s!", duration_secs);
            let completed = state.count_by_status(agent::swarm::SwarmTaskStatus::Completed);
            let failed = state.count_by_status(agent::swarm::SwarmTaskStatus::Failed);
            let blocked = state.count_by_status(agent::swarm::SwarmTaskStatus::Blocked);
            println!(
                "   ✔ Completed: {}  |  ✖ Failed: {}  |  ⊘ Blocked: {}",
                completed, failed, blocked
            );
            println!("   📄 Executive Report: {}", report_path.display());
            if state.auto_merged {
                println!("   🔀 Git Worktrees: Successfully merged into active branch.");
            }
        }
        SwarmCommands::Status { id, json } => {
            let swarms_dir = workspace_root.join(".minicode").join("swarms");
            if !swarms_dir.exists() {
                println!("No swarm executions found in current workspace.");
                return Ok(());
            }

            let target_swarm_dir = if let Some(swarm_id) = id {
                swarms_dir.join(swarm_id)
            } else {
                let mut entries: Vec<_> = std::fs::read_dir(&swarms_dir)?
                    .flatten()
                    .filter(|e| e.path().is_dir())
                    .collect();
                entries.sort_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
                match entries.pop() {
                    Some(e) => e.path(),
                    None => {
                        println!("No swarm runs found.");
                        return Ok(());
                    }
                }
            };

            let state_file = target_swarm_dir.join("state.json");
            if state_file.exists() {
                let content = std::fs::read_to_string(&state_file)?;
                if json {
                    println!("{}", content);
                } else {
                    let state: agent::swarm::SwarmExecutionState = serde_json::from_str(&content)?;
                    println!("🐝 Swarm Status: `{}`", state.swarm_id);
                    println!("   Title: {}", state.title);
                    println!("   Objective: {}", state.objective);
                    println!(
                        "   Duration: {:.2}s",
                        state.total_duration_ms.unwrap_or(0) as f64 / 1000.0
                    );
                    println!("   Tasks:");
                    for (tid, status) in &state.task_statuses {
                        println!("     - [{}] {}", tid, status.badge());
                    }
                }
            } else {
                println!(
                    "Swarm directory `{}` has no state.json",
                    target_swarm_dir.display()
                );
            }
        }
        SwarmCommands::Stop { id } => {
            let dev_registry = dev::registry::get_global_dev_registry();
            if let Some(target_id) = id {
                let dev_id = dev::models::DevProcessId::from(format!("swarm-worker-{}", target_id));
                dev_registry.stop(&dev_id).await?;
                println!("✔ Stopped swarm worker process `{}`", target_id);
            } else {
                dev_registry.kill_all().await?;
                println!("✔ Terminated all active swarm workers and background processes");
            }
        }
        SwarmCommands::Logs {
            worker_id,
            follow: _,
        } => {
            let dev_registry = dev::registry::get_global_dev_registry();
            let dev_id = dev::models::DevProcessId::from(format!("swarm-worker-{}", worker_id));
            if let Ok(lines) = dev_registry.logs(&dev_id, 100, None).await {
                for line in lines {
                    println!("{}", line);
                }
            } else {
                println!("No logs found for swarm worker `{}`", worker_id);
            }
        }
    }
    Ok(())
}

/// Executes a one-shot task non-interactively using the ReAct AgentLoop
async fn run_headless_task(
    workspace: &Path,
    config: &Config,
    task: &str,
    emit_ndjson: bool,
    resume_session_id: Option<&str>,
) -> Result<()> {
    let api_key = match config.get_api_key(&config.provider.default) {
        Ok(k) => k,
        Err(e) => {
            eprintln!(
                "\n\x1b[31m✗ Configuration error:\x1b[0m {}\n\
                 \x1b[90m💡 Tip: Run \x1b[1;36mminicode setup\x1b[0m\x1b[90m to set up your providers and API keys.\x1b[0m\n",
                e
            );
            return Err(e);
        }
    };
    let custom_url = config
        .provider
        .custom_endpoints
        .get(&config.provider.default)
        .cloned();
    let provider = crate::agent::provider::create_provider_with_base_url(
        &config.provider.default,
        &api_key,
        custom_url.as_deref(),
    )?;

    let mut agent = AgentLoop::with_session(workspace, config.clone(), provider, resume_session_id);
    if let Some(sid) = resume_session_id {
        let store = session::store::SessionStore::with_workspace(workspace);
        match store.load_session(sid) {
            Ok(events) => {
                agent.hydrate_from_events(sid, &events);
                tracing::info!(
                    session_id = sid,
                    event_count = events.len(),
                    "Hydrated agent loop from session history in headless mode"
                );
            }
            Err(e) => {
                tracing::warn!(
                    session_id = sid,
                    error = %e,
                    "Failed to load previous session to resume in headless mode"
                );
            }
        }
    }
    // No interactive approval sink exists in one-shot mode: dangerous tools
    // are refused unless auto_approve was set via --yes / MINICODE_AUTO_APPROVE.
    agent.set_interactive_approvals(false);

    let (tx, mut rx) = mpsc::unbounded_channel::<AgentEvent>();

    // Spawn event consumer for stdout printing (NDJSON or Human Plain)
    let is_ndjson = emit_ndjson;
    let event_consumer = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            if is_ndjson {
                if let Ok(json) = serde_json::to_string(&event) {
                    println!("{}", json);
                }
            } else {
                print_plain_agent_event(event);
            }
        }
    });

    if let Some(m) = crate::agent::intent::match_intent(task) {
        let _ = tx.send(AgentEvent::IntentRouted {
            turn_id: None,
            intent: format!("{:?}", m.intent),
            query: m.query,
            confidence: m.confidence,
            suggested_command: m.suggested_command,
        });
    }

    let turn_res = agent.execute_turn(task, tx, None).await;
    crate::agent::subagent::clear_live_event_sender();
    turn_res?;
    event_consumer.await.ok();
    Ok(())
}

fn print_plain_agent_event(event: AgentEvent) {
    match event {
        AgentEvent::TurnStart { turn_id, model, .. } => {
            println!("⚡ minicode turn #{} [{}]", turn_id, model);
            println!("─────────────────────────────────────────");
        }
        AgentEvent::StreamDelta { delta, .. } => {
            print!("{}", delta);
            use std::io::Write;
            std::io::stdout().flush().ok();
        }
        AgentEvent::ThinkingDelta { .. } => {}
        AgentEvent::ToolCall { tool, args, .. } => {
            println!("\n▶ [Tool: {}({})]", tool, args);
        }
        AgentEvent::ToolResult {
            tool,
            success,
            output,
            duration_ms,
            ..
        } => {
            let status_symbol = if success { "✓" } else { "✗" };
            println!(
                "{} [{}] ({}ms): {}",
                status_symbol,
                tool,
                duration_ms,
                output.trim()
            );
        }
        AgentEvent::TurnEnd {
            status,
            total_tokens_used,
            files_modified,
            ..
        } => {
            println!("\n─────────────────────────────────────────");
            if status == crate::constants::TURN_STATUS_ITERATION_LIMIT {
                println!(
                    "⏸ Paused (iteration limit reached, tokens: {}, modified: {:?})",
                    total_tokens_used, files_modified
                );
            } else {
                println!(
                    "✓ Completed (tokens: {}, modified: {:?})",
                    total_tokens_used, files_modified
                );
            }
        }
        AgentEvent::ContextCompacted {
            tier,
            turns_summarized,
            tokens_before,
            tokens_after,
            savings_percent,
            ..
        } => {
            println!(
                "🗜️ Context Compacted [Tier {}]: {} turns summarized: {} → {} tokens ({}% reduction)",
                tier, turns_summarized, tokens_before, tokens_after, savings_percent
            );
        }
        AgentEvent::Error { message, .. } => {
            eprintln!("\n✗ Error: {}", message);
        }
        AgentEvent::SubagentProgress {
            subagent_id,
            role,
            action,
            status,
            ..
        } => {
            println!(
                "🤖 [Subagent {} ({})]: {} [{}]",
                subagent_id, role, action, status
            );
        }
        AgentEvent::SubagentCompleted {
            subagent_id,
            role,
            success,
            summary,
            ..
        } => {
            let status_badge = if success {
                "✔ Completed"
            } else {
                "✗ Failed"
            };
            println!(
                "🤖 [Subagent {} ({}) {}]: {}",
                subagent_id, role, status_badge, summary
            );
        }
        AgentEvent::SkillActivity {
            action,
            skills,
            detail,
            ..
        } => {
            let suffix = detail
                .as_deref()
                .map(|d| format!(" ({d})"))
                .unwrap_or_default();
            println!("* [Skill {}]: {}{}", action, skills.join(", "), suffix);
        }
        _ => {}
    }
}

fn spawn_ndjson_turn(
    agent: std::sync::Arc<tokio::sync::Mutex<AgentLoop>>,
    active_cancel: std::sync::Arc<std::sync::Mutex<Option<tokio_util::sync::CancellationToken>>>,
    prompt: String,
    min_intent_confidence: f32,
) {
    tokio::spawn(async move {
        let cancel_token = tokio_util::sync::CancellationToken::new();
        {
            let mut cancel_guard = active_cancel.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(prev) = cancel_guard.replace(cancel_token.clone()) {
                prev.cancel();
            }
        }

        let (tx, mut rx) = mpsc::unbounded_channel::<AgentEvent>();
        let event_consumer = tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                if let Ok(json) = serde_json::to_string(&event) {
                    println!("{}", json);
                }
            }
        });

        if let Some(m) = crate::agent::intent::match_intent(&prompt) {
            if m.confidence >= min_intent_confidence {
                let _ = tx.send(AgentEvent::IntentRouted {
                    turn_id: None,
                    intent: format!("{:?}", m.intent),
                    query: m.query,
                    confidence: m.confidence,
                    suggested_command: m.suggested_command,
                });
            }
        }

        let mut guard = agent.lock().await;
        if let Err(e) = guard.execute_turn(&prompt, tx, Some(cancel_token)).await {
            let err_event = AgentEvent::Error {
                turn_id: None,
                code: "execution_error".to_string(),
                message: e.to_string(),
                retrying: false,
                retry_after_ms: None,
            };
            if let Ok(json) = serde_json::to_string(&err_event) {
                println!("{}", json);
            }
        }
        drop(guard);
        {
            let mut cancel_guard = active_cancel.lock().unwrap_or_else(|p| p.into_inner());
            *cancel_guard = None;
        }
        event_consumer.await.ok();
    });
}
/// Prints an invalid-command NDJSON error event to stdout.
fn emit_invalid_command(message: &str) {
    let err_event = AgentEvent::Error {
        turn_id: None,
        code: "invalid_command".to_string(),
        message: message.to_string(),
        retrying: false,
        retry_after_ms: None,
    };
    println!("{}", serde_json::to_string(&err_event).unwrap_or_default());
}

/// Headless NDJSON agent loop over stdin/stdout for AI orchestrators
async fn run_ndjson_agent(workspace: &Path, config: &Config) -> Result<()> {
    tracing::info!("Starting minicode in NDJSON streaming mode");

    // Resolve provider BEFORE announcing readiness: a misconfigured host must
    // receive an error event, not a "ready" heartbeat followed by death.
    let api_key = match config.get_api_key(&config.provider.default) {
        Ok(key) => key,
        Err(e) => {
            emit_invalid_command(&format!(
                "Startup failed: {}. Fix the configuration with 'minicode setup', then reconnect.",
                e
            ));
            return Err(e);
        }
    };
    let custom_url = config
        .provider
        .custom_endpoints
        .get(&config.provider.default)
        .cloned();
    let provider = crate::agent::provider::create_provider_with_base_url(
        &config.provider.default,
        &api_key,
        custom_url.as_deref(),
    )?;
    let agent = AgentLoop::new(workspace, config.clone(), provider);
    let approvals = agent.approval_registry();
    let inquiries = agent.inquiry_registry();
    let agent = std::sync::Arc::new(tokio::sync::Mutex::new(agent));
    let active_cancel: std::sync::Arc<
        std::sync::Mutex<Option<tokio_util::sync::CancellationToken>>,
    > = std::sync::Arc::new(std::sync::Mutex::new(None));
    let mut runtime_config = config.clone();

    let ready_event = AgentEvent::Heartbeat {
        timestamp: chrono::Utc::now().to_rfc3339(),
        status: "ready".to_string(),
        turn_id: None,
    };
    println!("{}", serde_json::to_string(&ready_event)?);

    // Read commands from stdin line-by-line
    use tokio::io::AsyncBufReadExt;
    let stdin = tokio::io::stdin();
    let mut reader = tokio::io::BufReader::new(stdin).lines();

    while let Some(line) = reader.next_line().await.map_err(error::MinicodeError::Io)? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Parse via serde_json::Value first: the adjacent-tag streaming
        // deserializer mis-reports "missing field `params`" for valid input,
        // while buffered from_value deserialization handles it correctly.
        let value: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                emit_invalid_command(&e.to_string());
                continue;
            }
        };
        // Tolerate bare {"method":"abort"} without params.
        if value.get("method").and_then(|m| m.as_str()) == Some("abort") {
            tracing::info!("Received abort command via stdin");
            let maybe_cancel = active_cancel
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take();
            if let Some(token) = maybe_cancel {
                token.cancel();
                continue;
            }
            break;
        }
        let command: StdinCommand = match serde_json::from_value(value) {
            Ok(cmd) => cmd,
            Err(e) => {
                emit_invalid_command(&e.to_string());
                continue;
            }
        };

        match command {
            StdinCommand::ListCommands {} => {
                let commands = crate::ui::modal::COMMAND_CATALOG_ITEMS
                    .iter()
                    .map(|c| crate::agent::types::CommandDescription {
                        name: c.name.to_string(),
                        category: c.category.to_string(),
                        shortcut: c.shortcut.to_string(),
                        description: c.description.to_string(),
                        example: c.example.to_string(),
                    })
                    .collect();
                let event = AgentEvent::CommandList { commands };
                if let Ok(json) = serde_json::to_string(&event) {
                    println!("{}", json);
                }
            }
            StdinCommand::ExecuteCommand { command: cmd, args } => {
                let docs_dir = tools::minikit::resolve_docs_dir(workspace);
                let docs_name = docs_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(crate::constants::MINIKIT_DOCS_DIR);
                let full_prompt = match (cmd.as_str(), args) {
                    ("/plan", Some(q)) if !q.is_empty() => format!("Plan and break down the following implementation into actionable verifiable tasks in {}/core/todo.md: {}", docs_name, q),
                    ("/plan", _) => format!("Inspect the current repository architecture and generate a structured, verifiable milestone implementation plan in {}/core/todo.md and {}/core/implementation.md.", docs_name, docs_name),
                    ("/goal", Some(q)) if !q.is_empty() => format!("<!-- GOAL --> Execute the following goal autonomously to completion: {}\nUpdate {}/core/todo.md, execute step-by-step, verify with tests, and do not stop until fully achieved.", q, docs_name),
                    ("/goal", _) => format!("<!-- GOAL --> Execute all pending tasks in {}/core/todo.md autonomously. Run verifications after each step and continue until all tasks are marked [x].", docs_name),
                    (c, Some(a)) if !a.is_empty() => format!("{} {}", c, a),
                    (c, _) => c.to_string(),
                };

                spawn_ndjson_turn(agent.clone(), active_cancel.clone(), full_prompt, 0.0);
            }
            StdinCommand::UserInput { text } => {
                // Spawn so stdin stays readable while a turn (or its approval
                // gate) is blocked; ToolResponse lines must get through.
                spawn_ndjson_turn(agent.clone(), active_cancel.clone(), text, 0.85);
            }
            StdinCommand::Abort {} => {
                tracing::info!("Received abort command via stdin");
                let maybe_cancel = active_cancel
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .take();
                if let Some(token) = maybe_cancel {
                    token.cancel();
                } else {
                    break;
                }
            }
            StdinCommand::Configure {
                auto_approve,
                model,
            } => {
                tracing::info!(?auto_approve, ?model, "Received runtime configure command");
                if let Some(aa) = auto_approve {
                    runtime_config.agent.auto_approve = aa;
                }
                if let Some(m) = model {
                    runtime_config.provider.model = m;
                }
                let updated_cfg = runtime_config.clone();
                let agent_ref = agent.clone();
                tokio::spawn(async move {
                    if let Ok(key) = updated_cfg.get_api_key(&updated_cfg.provider.default) {
                        let custom_url = updated_cfg
                            .provider
                            .custom_endpoints
                            .get(&updated_cfg.provider.default)
                            .cloned();
                        if let Ok(new_provider) =
                            crate::agent::provider::create_provider_with_base_url(
                                &updated_cfg.provider.default,
                                &key,
                                custom_url.as_deref(),
                            )
                        {
                            let mut guard = agent_ref.lock().await;
                            guard.update_config(updated_cfg, new_provider);
                        }
                    }
                });
            }
            StdinCommand::ToolResponse {
                tool_id, action, ..
            } => {
                let decision = match action.as_str() {
                    "approve" => Some(crate::agent::types::ApprovalDecision::Approve),
                    "reject" => Some(crate::agent::types::ApprovalDecision::Reject),
                    _ => None,
                };
                match decision {
                    Some(decision) => match approvals
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(&tool_id)
                    {
                        Some(sender) => {
                            let _ = sender.send(decision);
                        }
                        None => {
                            tracing::warn!(tool_id = %tool_id, "ToolResponse for unknown tool_id");
                        }
                    },
                    None => {
                        tracing::warn!(action = %action, "Unknown ToolResponse action");
                    }
                }
            }
            StdinCommand::InquiryResponse {
                inquiry_id,
                answers,
                cancelled,
            } => {
                let response = crate::agent::inquiry::InquiryResponse {
                    inquiry_id: inquiry_id.clone(),
                    answers,
                    cancelled,
                };
                match inquiries
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(&inquiry_id)
                {
                    Some(sender) => {
                        let _ = sender.send(response);
                    }
                    None => {
                        tracing::warn!(inquiry_id = %inquiry_id, "InquiryResponse for unknown inquiry_id");
                    }
                }
            }
        }
    }

    Ok(())
}

/// Interactive mode entrypoint (Plain REPL or full-screen Aura Ratatui TUI)
async fn run_interactive_mode(
    workspace: &Path,
    config: &Config,
    resume_session_id: Option<&str>,
) -> Result<()> {
    let api_key_res = config.get_api_key(&config.provider.default);
    let custom_url = config.get_provider_base_url(&config.provider.default);
    let (provider, startup_err) = crate::agent::provider::create_provider_or_fallback(
        &config.provider.default,
        api_key_res,
        custom_url.as_deref(),
    );
    let mut agent = AgentLoop::with_session(workspace, config.clone(), provider, resume_session_id);

    let past_events = if let Some(sid) = resume_session_id {
        let store = session::store::SessionStore::with_workspace(workspace);
        match store.load_session(sid) {
            Ok(events) => {
                tracing::info!(
                    session_id = sid,
                    count = events.len(),
                    "Resumed previous session history"
                );
                events
            }
            Err(e) => {
                tracing::warn!(session_id = sid, error = %e, "Failed to load previous session to resume");
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };

    if let Some(sid) = resume_session_id {
        if !past_events.is_empty() {
            agent.hydrate_from_events(sid, &past_events);
        }
    }

    if config.ui.plain {
        println!(
            "minicode v{} (Plain Accessible REPL)",
            env!("CARGO_PKG_VERSION")
        );
        println!("Workspace: {}", workspace.display());
        println!(
            "Model: {} ({})\n",
            config.provider.model, config.provider.default
        );
        if let Some(ref err_msg) = startup_err {
            println!(
                "\x1b[33m⚠️ Provider warning:\x1b[0m {}\n\
                 \x1b[90m💡 Tip: Run \x1b[1;36mminicode setup\x1b[0m\x1b[90m to set up providers or API keys.\x1b[0m\n",
                err_msg
            );
        }
        if let Some(sid) = resume_session_id {
            println!(
                "Resumed session: {} ({} events loaded)\n",
                sid,
                past_events.len()
            );
        }
        println!("Type a prompt to begin, or /exit to quit.\n");

        use std::io::{self, BufRead, Write};
        let stdin = io::stdin();
        let mut handle = stdin.lock();
        let mut mut_agent = agent;

        loop {
            print!("❯ ");
            io::stdout().flush().ok();

            let mut input = String::new();
            if handle.read_line(&mut input).is_err() || input.is_empty() {
                break;
            }

            let trimmed = input.trim();
            if trimmed == "/exit" || trimmed == "/quit" {
                println!("Goodbye!");
                break;
            }
            if trimmed.is_empty() {
                continue;
            }

            let (tx, mut rx) = mpsc::unbounded_channel::<AgentEvent>();
            let event_consumer = tokio::spawn(async move {
                while let Some(event) = rx.recv().await {
                    print_plain_agent_event(event);
                }
            });

            if let Err(e) = mut_agent.execute_turn(trimmed, tx, None).await {
                eprintln!("Error: {}", e);
            }
            event_consumer.await.ok();
            println!();
        }
    } else {
        // Run the interactive Aura Ratatui TUI
        let mut app = App::new(workspace, config.clone());
        if let Some(ref err_msg) = startup_err {
            app.add_timeline_status(format!(
                "⚠️ Provider '{}' issue: {}. Press F2 or run /model to switch providers or enter your API key.",
                config.provider.default, err_msg
            ));
        }
        if !past_events.is_empty() {
            app.hydrate_session(&past_events);
        }
        let run_res = app.run(agent).await;
        let _ = dev::registry::get_global_dev_registry()
            .shutdown_for_exit()
            .await;
        run_res?;
        if let Some(restart_bin) = app.restart_after_update_path() {
            minicode::update::reexec_updated_binary(&restart_bin);
        }
        std::process::exit(0);
    }

    // Guarantee that session workers, tasks, and headless browsers are reaped (preserving active GUI browser + backing dev server)
    let _ = dev::registry::get_global_dev_registry()
        .shutdown_for_exit()
        .await;

    // Cleanly terminate process and all thread pools
    std::process::exit(0);
}

fn handle_economy_cli(
    workspace: &std::path::Path,
    action: Option<EconomyCommands>,
    json: bool,
) -> anyhow::Result<()> {
    use minicode::context::budget::economy::{MicroSkillStore, MiniEconomy};

    match action.unwrap_or(EconomyCommands::Status) {
        EconomyCommands::Status => {
            let snap = MiniEconomy::status_snapshot(workspace);
            if json {
                println!("{}", serde_json::to_string_pretty(&snap)?);
            } else {
                print!("{}", MiniEconomy::format_status_report(&snap));
            }
        }
        EconomyCommands::Skills => {
            let store = MicroSkillStore::load(workspace);
            if json {
                println!("{}", serde_json::to_string_pretty(&store.skills)?);
            } else if store.skills.is_empty() {
                println!(
                    "No repository micro-skills learned yet. Facts are automatically learned from command fail→recover observations and promoted after 2 corroborated sessions."
                );
            } else {
                println!("### Repository Micro-Skills ({})\n", store.skills.len());
                for skill in &store.skills {
                    let status = if skill.active {
                        "ACTIVE"
                    } else if skill.contradictions > 0 {
                        "EVICTED"
                    } else {
                        "CANDIDATE"
                    };
                    println!(
                        "- [{}] {} (confirmations: {}, contradictions: {})",
                        status, skill.fact, skill.confirmations, skill.contradictions
                    );
                }
            }
        }
        EconomyCommands::Restore { tool } => {
            let restored = MiniEconomy::restore_tools(workspace, tool.as_deref());
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "restored": restored,
                        "tool": tool,
                    }))?
                );
            } else if let Some(name) = tool {
                if restored > 0 {
                    println!("Restored pruned tool `{name}` back into active rotation.");
                } else {
                    println!("Tool `{name}` was not marked as pruned.");
                }
            } else {
                println!("Restored {restored} pruned tool(s) back into active rotation.");
            }
        }
        EconomyCommands::Reset => {
            MiniEconomy::reset(workspace);
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({ "reset": true }))?
                );
            } else {
                println!("Cleared all MiniEconomy data (.minicode/economy/) for this workspace.");
            }
        }
    }
    Ok(())
}

fn handle_toon_cli(action: ToonCommands) -> Result<()> {
    use minicode::context::budget::compressor::ContextCompressor;
    use minicode::context::budget::toon::{DelimiterMode, ToonCodec, ToonDelimiter, ToonOptions};
    use std::io::Read;

    let read_input = |file: Option<PathBuf>| -> Result<String> {
        if let Some(path) = file {
            std::fs::read_to_string(&path).map_err(|e| {
                std::io::Error::new(e.kind(), format!("Failed to read {}: {e}", path.display()))
                    .into()
            })
        } else {
            let mut buf = String::new();
            std::io::stdin().read_to_string(&mut buf)?;
            Ok(buf)
        }
    };

    match action {
        ToonCommands::Encode {
            file,
            delimiter,
            no_key_folding,
            stats,
        } => {
            let raw = read_input(file)?;
            let delim_mode = match delimiter.to_ascii_lowercase().as_str() {
                "auto" => DelimiterMode::Auto,
                "comma" | "," => DelimiterMode::Fixed(ToonDelimiter::Comma),
                "pipe" | "|" => DelimiterMode::Fixed(ToonDelimiter::Pipe),
                "tab" | "\\t" => DelimiterMode::Fixed(ToonDelimiter::Tab),
                other => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        format!(
                            "Unsupported delimiter '{other}' (expected: auto, comma, pipe, tab)"
                        ),
                    )
                    .into());
                }
            };
            let opts = ToonOptions {
                delimiter: delim_mode,
                key_folding: !no_key_folding,
                ..ToonOptions::default()
            };
            let parsed: serde_json::Value = serde_json::from_str(raw.trim()).map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("Invalid JSON input: {e}"),
                )
            })?;
            let encoded = ToonCodec::encode_value(&parsed, &opts);
            println!("{encoded}");
            if stats {
                let raw_toks = ContextCompressor::count_tokens_fast(&raw);
                let toon_toks = ContextCompressor::count_tokens_fast(&encoded);
                let saved_pct = if raw_toks > 0 {
                    (raw_toks.saturating_sub(toon_toks) as f64 / raw_toks as f64) * 100.0
                } else {
                    0.0
                };
                eprintln!(
                    "TOON stats: {}B -> {}B | ~{} -> ~{} tokens ({:.1}% saved)",
                    raw.len(),
                    encoded.len(),
                    raw_toks,
                    toon_toks,
                    saved_pct
                );
            }
        }
        ToonCommands::Decode {
            file,
            compact,
            no_expand_paths,
        } => {
            let raw = read_input(file)?;
            let decoded =
                ToonCodec::decode_value_with_options(&raw, !no_expand_paths).map_err(|e| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("Invalid TOON input: {e}"),
                    )
                })?;
            if compact {
                println!("{}", serde_json::to_string(&decoded)?);
            } else {
                println!("{}", serde_json::to_string_pretty(&decoded)?);
            }
        }
    }
    Ok(())
}

async fn handle_auth_cli(workspace: &Path, action: AuthCommands) -> anyhow::Result<()> {
    use minicode::auth;

    match action {
        AuthCommands::Login {
            provider,
            device_code,
            browser,
            no_browser,
            import_codex,
            no_activate,
        } => {
            let norm = provider.trim().to_ascii_lowercase();
            if !matches!(norm.as_str(), "openai-codex" | "chatgpt" | "codex") {
                anyhow::bail!(
                    "OAuth login is currently supported for 'openai-codex' (aliases: chatgpt, codex). \
                     For API-key providers, run `minicode setup` or set the provider's API key env var."
                );
            }

            let creds = if import_codex {
                let imported = auth::import_from_codex_cli(None)?;
                println!(
                    "  ⚠ Imported read-only snapshot from Codex CLI (~/.codex/auth.json) into {}.",
                    auth::codex_auth_store_path().display()
                );
                println!(
                    "    Note: avoid refreshing simultaneously in Codex CLI & minicode; run `minicode auth login openai-codex` for an independent OAuth session."
                );
                imported
            } else if device_code && !browser {
                auth::login_device_code(|url, code| {
                    println!();
                    println!("  ChatGPT / Codex OAuth (Device Code)");
                    println!("  1. Open:       {url}");
                    println!("  2. Enter code: {code}");
                    println!();
                    println!("  Waiting for ChatGPT approval...");
                })
                .await?
            } else {
                auth::login_browser_pkce(!no_browser, |url| {
                    println!();
                    println!("  ChatGPT / Codex OAuth (Browser PKCE)");
                    if no_browser {
                        println!("  Open this URL in your browser to sign in:");
                    } else {
                        println!("  Opening browser... If it doesn't open, visit:");
                    }
                    println!("  {url}");
                    println!();
                    println!("  Listening on http://localhost:1455/auth/callback ...");
                })
                .await?
            };

            let plan = creds.plan_type.as_deref().unwrap_or("subscription");
            let identity = creds
                .email
                .as_deref()
                .or(creds.account_id.as_deref())
                .unwrap_or("ChatGPT account");
            println!();
            println!("  ✔ Signed in to openai-codex ({identity} · {plan})");
            println!(
                "    Credentials: {}",
                auth::codex_auth_store_path().display()
            );

            if !no_activate {
                let mut cfg = ui::setup::SetupWizard::load_global_config_for_setup(workspace);
                cfg.provider.default = "openai-codex".to_string();
                cfg.provider.model = cfg.get_default_model_for_provider("openai-codex");
                ui::configure::ConfigMenu::save_all(&cfg, workspace)?;
                println!("    Active:      openai-codex / {}", cfg.provider.model);
            }
            println!();
        }
        AuthCommands::Status { json } => {
            let store_path = auth::codex_auth_store_path();
            let env_override = std::env::var("OPENAI_CODEX_TOKEN")
                .or_else(|_| std::env::var("CHATGPT_OAUTH_TOKEN"))
                .ok()
                .filter(|v| !v.trim().is_empty())
                .is_some();
            let creds = auth::load_openai_codex_credentials();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);

            if json {
                let payload = serde_json::json!({
                    "provider": "openai-codex",
                    "authenticated": env_override || creds.is_some(),
                    "env_token_set": env_override,
                    "store_path": store_path.display().to_string(),
                    "endpoint": auth::codex_responses_endpoint(),
                    "account_id": creds.as_ref().and_then(|c| c.account_id.clone()),
                    "email": creds.as_ref().and_then(|c| c.email.clone()),
                    "plan_type": creds.as_ref().and_then(|c| c.plan_type.clone()),
                    "source": creds.as_ref().map(|c| c.source.clone()),
                    "has_refresh_token": creds.as_ref().and_then(|c| c.refresh_token.as_ref()).is_some(),
                    "expires_in_secs": creds.as_ref().and_then(|c| c.remaining_secs(now)),
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
                return Ok(());
            }

            println!();
            println!("  ChatGPT / Codex OAuth Status (openai-codex)");
            println!("  Store:    {}", store_path.display());
            println!("  Endpoint: {}", auth::codex_responses_endpoint());
            if let Some(c) = creds {
                println!("  Status:   ✔ Authenticated ({})", c.source);
                if let Some(ref email) = c.email {
                    println!("  Email:    {email}");
                }
                if let Some(ref acct) = c.account_id {
                    println!("  Account:  {acct}");
                }
                if let Some(ref plan) = c.plan_type {
                    println!("  Plan:     {plan}");
                }
                if let Some(rem) = c.remaining_secs(now) {
                    if rem > 0 {
                        println!(
                            "  Expiry:   in {} min (auto-refresh enabled: {})",
                            rem / 60,
                            c.refresh_token.is_some()
                        );
                    } else {
                        println!(
                            "  Expiry:   expired (will auto-refresh on next request: {})",
                            c.refresh_token.is_some()
                        );
                    }
                }
            } else if env_override {
                println!("  Status:   ✔ Authenticated via OPENAI_CODEX_TOKEN / CHATGPT_OAUTH_TOKEN env var");
            } else {
                println!("  Status:   ○ Not signed in");
                println!("  Sign in:  minicode auth login openai-codex");
                println!("  SSH/VPS:  minicode auth login openai-codex --device-code");
            }
            println!();
        }
        AuthCommands::Logout { provider } => {
            let norm = provider.trim().to_ascii_lowercase();
            if !matches!(norm.as_str(), "openai-codex" | "chatgpt" | "codex") {
                anyhow::bail!("Unsupported OAuth provider '{provider}' (expected: openai-codex).");
            }
            let cleared = auth::logout_openai_codex()?;
            if cleared {
                println!(
                    "  ✔ Cleared stored openai-codex OAuth credentials from {}.",
                    auth::codex_auth_store_path().display()
                );
            } else {
                println!("  ○ No stored openai-codex OAuth credentials were found.");
            }
        }
    }
    Ok(())
}
