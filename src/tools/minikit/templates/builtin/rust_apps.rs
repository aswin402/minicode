#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

/// Production-ready async Rust Web API using Axum 0.8 + Tokio + Tower-HTTP + Serde + Tracing.
pub fn rust_axum() -> Stack {
    Stack {
        hooks: vec![],
        name: "rust-axum".into(),
        runtime: "cargo".into(),
        description: "Async Rust Web API with Axum 0.8, Tokio, Tower-HTTP, Serde, Tracing & Tests"
            .into(),
        packages: vec![
            "axum".into(),
            "tokio".into(),
            "tower".into(),
            "tower-http".into(),
            "serde".into(),
            "serde_json".into(),
            "tracing".into(),
            "tracing-subscriber".into(),
            "thiserror".into(),
            "dotenvy".into(),
        ],
        dev_packages: vec![],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "Cargo.toml".into(),
                content: r##"[package]
name = "{{project_slug}}"
version = "0.1.0"
edition = "2021"

[dependencies]
axum = "{{pkg:axum}}"
dotenvy = "{{pkg:dotenvy}}"
serde = { version = "{{pkg:serde:^1}}", features = ["derive"] }
serde_json = "{{pkg:serde_json:^1}}"
thiserror = "{{pkg:thiserror}}"
tokio = { version = "{{pkg:tokio:^1}}", features = ["rt-multi-thread", "macros", "signal"] }
tower = { version = "{{pkg:tower}}", features = ["util"] }
tower-http = { version = "{{pkg:tower-http}}", features = ["cors", "trace"] }
tracing = "{{pkg:tracing}}"
tracing-subscriber = { version = "{{pkg:tracing-subscriber}}", features = ["env-filter"] }
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: ".cargo/config.toml".into(),
                content: "[build]\njobs = 2\n".into(),
                binary_content: None,
            },
            StackFile {
                path: "src/lib.rs".into(),
                content: r##"use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use thiserror::Error;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

#[derive(Clone, Debug)]
pub struct AppState {
    pub service_name: Arc<str>,
}

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("invalid request: {0}")]
    BadRequest(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            ApiError::BadRequest(reason) => (StatusCode::BAD_REQUEST, reason),
        };
        (status, Json(serde_json::json!({ "error": msg }))).into_response()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub service: String,
}

#[derive(Debug, Deserialize)]
pub struct EchoRequest {
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EchoResponse {
    pub echoed: String,
}

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        service: state.service_name.to_string(),
    })
}

async fn echo(Json(payload): Json<EchoRequest>) -> Result<Json<EchoResponse>, ApiError> {
    let trimmed = payload.message.trim();
    if trimmed.is_empty() {
        return Err(ApiError::BadRequest("message must not be empty".to_string()));
    }
    Ok(Json(EchoResponse {
        echoed: trimmed.to_string(),
    }))
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/echo", post(echo))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_endpoint_returns_ok() {
        let app = build_router(AppState {
            service_name: Arc::from("{{project_slug}}"),
        });

        let req = Request::builder()
            .uri("/health")
            .body(Body::empty())
            .expect("build request");
        let resp = app.oneshot(req).await.expect("dispatch request");
        assert_eq!(resp.status(), StatusCode::OK);
    }
}
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "src/main.rs".into(),
                content: r##"use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use {{project_ident}}::{build_router, AppState};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=debug".into()),
        )
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    let app = build_router(AppState {
        service_name: Arc::from("{{project_slug}}"),
    });

    tracing::info!(%addr, "listening");
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: ".env.example".into(),
                content: "PORT=3000\nRUST_LOG=info,tower_http=debug\n".into(),
                binary_content: None,
            },
            layers::rust_justfile(
                "$RUST_DRIVER run",
                "$RUST_DRIVER clippy --all-targets -- -D warnings",
                "$RUST_DRIVER fmt",
                "$RUST_DRIVER check --all-targets",
                "$RUST_DRIVER test",
                "$RUST_DRIVER build --release",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "/target/\n.env\n".into(),
                binary_content: None,
            },
        ],
    }
}

/// Interactive Rust Terminal UI (TUI) starter built with Ratatui + Crossterm + Tokio + Anyhow.
pub fn rust_tui() -> Stack {
    Stack {
        hooks: vec![],
        name: "rust-tui".into(),
        runtime: "cargo".into(),
        description:
            "Interactive Rust Terminal UI app with Ratatui, Crossterm, Tokio & TestBackend".into(),
        packages: vec![
            "ratatui".into(),
            "crossterm".into(),
            "tokio".into(),
            "anyhow".into(),
            "clap".into(),
        ],
        dev_packages: vec![],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "Cargo.toml".into(),
                content: r##"[package]
name = "{{project_slug}}"
version = "0.1.0"
edition = "2021"

[dependencies]
anyhow = "{{pkg:anyhow:^1}}"
clap = { version = "{{pkg:clap:^4}}", features = ["derive"] }
crossterm = "{{pkg:crossterm}}"
ratatui = "{{pkg:ratatui}}"
tokio = { version = "{{pkg:tokio:^1}}", features = ["rt-multi-thread", "macros", "time"] }
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: ".cargo/config.toml".into(),
                content: "[build]\njobs = 2\n".into(),
                binary_content: None,
            },
            StackFile {
                path: "src/app.rs".into(),
                content: r##"use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

#[derive(Debug, Default)]
pub struct AppState {
    pub counter: i64,
    pub should_quit: bool,
}

impl AppState {
    pub fn increment(&mut self) {
        self.counter = self.counter.saturating_add(1);
    }

    pub fn decrement(&mut self) {
        self.counter = self.counter.saturating_sub(1);
    }

    pub fn render(&self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(5), Constraint::Length(3)])
            .split(frame.area());

        let body = Paragraph::new(format!(
            "\n{{project_name}}\n\nCounter: {}\n",
            self.counter
        ))
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))
        .block(
            Block::default()
                .title(" {{project_name}} ")
                .borders(Borders::ALL),
        );
        frame.render_widget(body, chunks[0]);

        let footer = Paragraph::new(" ↑/k Increment · ↓/j Decrement · q Quit ")
            .alignment(Alignment::Center)
            .style(Style::default().fg(Color::DarkGray))
            .block(Block::default().borders(Borders::ALL));
        frame.render_widget(footer, chunks[1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn renders_counter_to_test_backend() {
        let mut app = AppState::default();
        app.increment();
        app.increment();

        let backend = TestBackend::new(60, 12);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        terminal.draw(|f| app.render(f)).expect("draw frame");

        let rendered: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(rendered.contains("Counter: 2"));
    }
}
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "src/main.rs".into(),
                content: r##"mod app;

use app::AppState;
use clap::Parser;
use crossterm::{
    event::{self, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(name = "{{project_slug}}", version, about = "Ratatui TUI scaffolded with MiniKit")]
struct Cli {}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _cli = Cli::parse();
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut state = AppState::default();
    let res = run_loop(&mut terminal, &mut state);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    res
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    state: &mut AppState,
) -> anyhow::Result<()> {
    while !state.should_quit {
        terminal.draw(|f| state.render(f))?;
        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => state.should_quit = true,
                    KeyCode::Up | KeyCode::Char('k') => state.increment(),
                    KeyCode::Down | KeyCode::Char('j') => state.decrement(),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}
"##
                .into(),
                binary_content: None,
            },
            layers::rust_justfile(
                "$RUST_DRIVER run",
                "$RUST_DRIVER clippy --all-targets -- -D warnings",
                "$RUST_DRIVER fmt",
                "$RUST_DRIVER check --all-targets",
                "$RUST_DRIVER test",
                "$RUST_DRIVER build --release",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "/target/\n.env\n".into(),
                binary_content: None,
            },
        ],
    }
}
