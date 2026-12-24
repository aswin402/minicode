#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

pub fn rust_cli() -> Stack {
    Stack {
        hooks: vec![],
        name: "rust-cli".into(),
        runtime: "cargo".into(),
        description: "Minimal Rust CLI application with clap derive and anyhow".into(),
        packages: vec!["clap".into(), "anyhow".into()],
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
clap = { version = "{{pkg:clap:^4}}", features = ["derive"] }
anyhow = "{{pkg:anyhow:^1}}"
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: ".cargo/config.toml".into(),
                content: r##"[build]
# Limit parallel compilation jobs to conserve CPU and RAM
jobs = 2
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "src/main.rs".into(),
                content: r##"use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "{{project_slug}}", version, about = "Minimal Rust CLI created with minicode")]
struct Args {
    /// Optional name argument
    #[arg(short, long)]
    name: Option<String>,
}

fn format_greeting(name: Option<&str>) -> String {
    format!("Hello, {}!", name.unwrap_or("World"))
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    println!("{}", format_greeting(args.name.as_deref()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_greeting() {
        assert_eq!(format_greeting(None), "Hello, World!");
        assert_eq!(format_greeting(Some("MiniKit")), "Hello, MiniKit!");
    }
}
"##
                .into(),
                binary_content: None,
            },
            layers::rust_justfile(
                "$RUST_DRIVER run -- --name Developer",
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
            StackFile {
                path: "README.md".into(),
                content: r##"# {{project_name}}

Scaffolded with minicode + MiniKit.

## Usage

```bash
cargo run -- --name Developer
just check
```
"##
                .into(),
                binary_content: None,
            },
        ],
    }
}

/// Async Rust CLI with Clap + Tokio + Reqwest (pure-Rust rustls) + Serde + Tracing + Anyhow.
pub fn rust_cli_async() -> Stack {
    Stack {
        hooks: vec![],
        name: "rust-cli-async".into(),
        runtime: "cargo".into(),
        description: "Async Rust CLI with Clap, Tokio, pure-Rust Reqwest (rustls), Serde, and Tracing".into(),
        packages: vec![
            "clap".into(),
            "tokio".into(),
            "reqwest".into(),
            "serde".into(),
            "serde_json".into(),
            "tracing".into(),
            "tracing-subscriber".into(),
            "anyhow".into(),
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
reqwest = { version = "{{pkg:reqwest}}", default-features = false, features = ["json", "rustls-tls"] }
serde = { version = "{{pkg:serde:^1}}", features = ["derive"] }
serde_json = "{{pkg:serde_json:^1}}"
tokio = { version = "{{pkg:tokio:^1}}", features = ["rt-multi-thread", "macros"] }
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
                path: "src/main.rs".into(),
                content: r##"use clap::{Parser, Subcommand};
use serde::Serialize;

#[derive(Parser, Debug)]
#[command(name = "{{project_slug}}", version, about = "Async Rust CLI scaffolded with MiniKit")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Emit structured JSON status output
    Status {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Serialize)]
struct StatusReport {
    service: &'static str,
    status: &'static str,
}

fn build_status() -> StatusReport {
    StatusReport {
        service: "{{project_slug}}",
        status: "ok",
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();
    match cli.command {
        Commands::Status { json } => {
            let report = build_status();
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                tracing::info!(service = report.service, status = report.status, "CLI ready");
                println!("{} is {}", report.service, report.status);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_status_report_serializes() {
        let report = build_status();
        let json = serde_json::to_string(&report).expect("serialize status");
        assert!(json.contains("\"status\":\"ok\""));
    }
}
"##
                .into(),
                binary_content: None,
            },
            layers::rust_justfile(
                "$RUST_DRIVER run -- status --json",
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
