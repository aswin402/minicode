//! Live End-to-End Toolchain Verification Suite for ALL Built-in MiniKit Stacks & Variants.
//!
//! Scaffolds each built-in stack into an isolated temp directory and executes the REAL local
//! runtime toolchain (`bun install`, `oxlint`, `oxfmt`, `biome`, `tsc`, `vitest`, `vite build`,
//! `uv sync`, `ruff`, `pyrefly`, `ty`, `pytest`, `cargo clippy`, `cargo test`, `go vet`, `go test`,
//! `go build`, `flutter pub get`, `flutter analyze`, `flutter test`).
//!
//! Marked `#[ignore]` so default offline `cargo test` remains instant. Run live with:
//! `cargo test --test live_minikit_e2e -- --ignored --nocapture`
//! Optionally filter one stack via `MINIKIT_E2E_FILTER=<substring>`.

use minicode::tools::minikit::scaffolder::MiniKitScaffolder;
use minicode::tools::minikit::stacks::builtin::builtin_stacks;
use std::path::Path;
use std::process::Command;
use std::time::Instant;
use tempfile::tempdir;

fn run_step(
    cwd: &Path,
    program: &str,
    args: &[&str],
    extra_env: &[(&str, &str)],
) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .env("CI", "1")
        .env("NEXT_TELEMETRY_DISABLED", "1")
        .env("ASTRO_TELEMETRY_DISABLED", "1");
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("failed to spawn `{program} {}`: {e}", args.join(" ")))?;

    if !out.status.success() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "`{program} {}` exited {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
            args.join(" "),
            out.status.code(),
            stdout.trim(),
            stderr.trim()
        ));
    }
    Ok(())
}

fn has_script(app_dir: &Path, script: &str) -> bool {
    let Ok(raw) = std::fs::read_to_string(app_dir.join("package.json")) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    v.get("scripts")
        .and_then(|s| s.get(script))
        .and_then(|v| v.as_str())
        .is_some()
}

fn verify_stack_live(
    stack_name: &str,
    runtime: &str,
    app_dir: &Path,
    shared_cargo_target: &Path,
) -> Result<Vec<&'static str>, String> {
    let mut ran = Vec::new();
    match runtime {
        "static" => {
            if !app_dir.join("index.html").is_file() {
                return Err("missing index.html".into());
            }
            ran.push("static-html");
        }
        "bun" | "node" => {
            run_step(app_dir, "bun", &["install", "--no-progress"], &[])?;
            ran.push("bun-install");

            // Stacks with Prisma need `prisma generate` before `tsc` / `next build`
            if stack_name == "hono-full" || stack_name == "next-template" {
                run_step(app_dir, "bunx", &["prisma", "generate"], &[])?;
                ran.push("prisma-gen");
            } else if stack_name == "pern" {
                run_step(
                    &app_dir.join("backend"),
                    "bunx",
                    &["prisma", "generate"],
                    &[],
                )?;
                ran.push("prisma-gen");
            }

            if has_script(app_dir, "lint") {
                run_step(app_dir, "bun", &["run", "lint"], &[])?;
                ran.push("lint");
            }
            if has_script(app_dir, "typecheck") {
                run_step(app_dir, "bun", &["run", "typecheck"], &[])?;
                ran.push("typecheck");
            }
            if has_script(app_dir, "test") {
                run_step(app_dir, "bun", &["run", "test"], &[])?;
                ran.push("test");
            }
            if has_script(app_dir, "build") {
                run_step(app_dir, "bun", &["run", "build"], &[])?;
                ran.push("build");
            }
        }
        "uv" | "python" => {
            run_step(app_dir, "uv", &["sync"], &[])?;
            ran.push("uv-sync");
            run_step(app_dir, "uv", &["run", "ruff", "check", "."], &[])?;
            ran.push("ruff-check");
            if stack_name == "python-data" {
                run_step(app_dir, "uv", &["run", "ty", "check"], &[])?;
                ran.push("ty-check");
            } else {
                run_step(app_dir, "uv", &["run", "pyrefly", "check"], &[])?;
                ran.push("pyrefly-check");
            }
            run_step(app_dir, "uv", &["run", "pytest"], &[])?;
            ran.push("pytest");
        }
        "cargo" | "rust" => {
            let target_str = shared_cargo_target.to_string_lossy();
            let cargo_env = [("CARGO_TARGET_DIR", target_str.as_ref())];
            run_step(
                app_dir,
                "cargo",
                &["clippy", "-j", "2", "--all-targets", "--", "-D", "warnings"],
                &cargo_env,
            )?;
            ran.push("clippy");
            run_step(app_dir, "cargo", &["test", "-j", "2"], &cargo_env)?;
            ran.push("cargo-test");
        }
        "go" => {
            if std::fs::read_to_string(app_dir.join("go.mod"))
                .unwrap_or_default()
                .contains("require ")
            {
                run_step(app_dir, "go", &["mod", "tidy"], &[])?;
                ran.push("go-mod-tidy");
            }
            run_step(app_dir, "go", &["vet", "./..."], &[])?;
            ran.push("go-vet");
            run_step(app_dir, "go", &["test", "./..."], &[])?;
            ran.push("go-test");
            run_step(app_dir, "go", &["build", "./..."], &[])?;
            ran.push("go-build");
        }
        "flutter" => {
            run_step(app_dir, "flutter", &["pub", "get"], &[])?;
            ran.push("pub-get");
            run_step(app_dir, "flutter", &["analyze"], &[])?;
            ran.push("flutter-analyze");
            if app_dir.join("test").is_dir() {
                run_step(app_dir, "flutter", &["test"], &[])?;
                ran.push("flutter-test");
            }
        }
        other => return Err(format!("unhandled runtime: {other}")),
    }
    Ok(ran)
}

#[tokio::test]
#[ignore = "Live network/toolchain E2E test — run with `cargo test --test live_minikit_e2e -- --ignored --nocapture`"]
async fn test_live_e2e_all_builtin_stacks() {
    let isolated_stacks_dir = tempdir().expect("create isolated stacks dir");
    std::env::set_var("MINIKIT_STACKS_DIR", isolated_stacks_dir.path());
    MiniKitScaffolder::clear_cache();

    let filter = std::env::var("MINIKIT_E2E_FILTER").ok();
    let runtime_filter = std::env::var("MINIKIT_E2E_RUNTIME").ok();
    let shared_cargo_target = tempdir().expect("create shared cargo target dir");
    let stacks = builtin_stacks();
    let mut failures: Vec<(String, String)> = Vec::new();
    let mut passed = 0usize;

    println!(
        "\n=== MiniKit Live E2E Toolchain Matrix ({} stacks) ===",
        stacks.len()
    );
    for stack in stacks {
        if let Some(ref f) = filter {
            let matches = f
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .any(|pat| stack.name.contains(pat));
            if !matches {
                continue;
            }
        }
        if let Some(ref rt) = runtime_filter {
            let matches = rt
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .any(|pat| stack.runtime == pat);
            if !matches {
                continue;
            }
        }

        let started = Instant::now();
        let temp = tempdir().expect("create tempdir");
        let app_name = format!("e2e_{}", stack.name.replace('-', "_"));

        // Use live scaffold (no_install=true so we capture every individual toolchain phase cleanly)
        let scaffold_res = MiniKitScaffolder::scaffold_with_options(
            temp.path(),
            &stack.name,
            Some(&app_name),
            true,
            false,
            false,
        )
        .await;

        let app_dir = temp.path().join(&app_name);
        let outcome = match scaffold_res {
            Ok(_) => verify_stack_live(
                &stack.name,
                &stack.runtime,
                &app_dir,
                shared_cargo_target.path(),
            ),
            Err(e) => Err(format!("scaffold failed: {e}")),
        };

        let elapsed = started.elapsed().as_secs_f32();
        match outcome {
            Ok(steps) => {
                passed += 1;
                println!(
                    "  [PASS] {:<24} ({:<7}) {:>5.1}s  steps: {}",
                    stack.name,
                    stack.runtime,
                    elapsed,
                    steps.join(" -> ")
                );
            }
            Err(err) => {
                println!(
                    "  [FAIL] {:<24} ({:<7}) {:>5.1}s\n{}\n",
                    stack.name, stack.runtime, elapsed, err
                );
                failures.push((stack.name.clone(), err));
            }
        }
    }

    println!(
        "\n=== Summary: {} passed, {} failed ===\n",
        passed,
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "{} stack(s) failed live E2E verification:\n{}",
        failures.len(),
        failures
            .iter()
            .map(|(n, e)| format!("--- {n} ---\n{e}"))
            .collect::<Vec<_>>()
            .join("\n\n")
    );
}
