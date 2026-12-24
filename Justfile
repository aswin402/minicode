# Justfile for minicode ⚡
# Uses `forge` (0xtlt/forge) when installed, falling back transparently to `cargo`.
# Optimized for low-resource environments (limited concurrency, low CPU/RAM usage).

# Set shell
set shell := ["bash", "-c"]

# Auto-detect `forge` (PATH or ~/.forge/bin/forge), falling back transparently to `cargo`.
# Override anytime with: just driver=cargo <recipe>  (or RUST_DRIVER=cargo)
driver := env_var_or_default("RUST_DRIVER", `if command -v forge >/dev/null 2>&1; then echo forge; elif [ -n "${HOME:-}" ] && [ -x "$HOME/.forge/bin/forge" ]; then echo "$HOME/.forge/bin/forge"; else echo cargo; fi`)

# Default recipe lists all available commands
default:
    @just --list

# Fast compilation check (2 parallel jobs)
check:
    {{driver}} check -j 2

# Fast check with all features enabled
check-all:
    {{driver}} check --all-features -j 2

# Build debug binary (2 parallel jobs)
build:
    {{driver}} build -j 2

# Build optimized release binary (2 parallel jobs)
build-release:
    {{driver}} build --release -j 2

# Build low-RAM local release binaries (1 job, nice -n 19)
build-local:
    nice -n 19 {{driver}} build --profile release-local --workspace --bins -j 1

# Run all unit and integration tests (2 jobs, 2 test threads to prevent lag)
test:
    {{driver}} test -j 2 -- --test-threads=2

# Run parallel process-per-test suite via `forge test --fast` (falls back to cargo test)
test-fast:
    @if [ "$(basename "{{driver}}")" = "forge" ]; then "{{driver}}" test --fast -j 2; else "{{driver}}" test -j 2 -- --test-threads=2; fi

# Run a specific test by name
test-exact name:
    {{driver}} test -j 2 -- {{name}} --exact

# Run release-mode tool management benchmark suite (p50/p95/p99 latency, tokens, recall, security)
bench-tools:
    nice -n 19 {{driver}} test --release -j 1 --test benchmark_tool_management -- --nocapture

# Run release-mode context management benchmark arena (10 workloads x 4 strategies, KV hits, cost, rot, security)
bench-context:
    nice -n 19 {{driver}} test --release -j 1 --test benchmark_context_management -- --nocapture

# Run clippy linter with strict warning enforcement
clippy:
    {{driver}} clippy -j 2 -- -D warnings

# Check code formatting without modifying files
fmt-check:
    {{driver}} fmt --check

# Auto-format all Rust source files
fmt:
    {{driver}} fmt

# Run interactive TUI mode (default)
run *args:
    {{driver}} run -j 2 -- {{args}}

# Run interactive configuration wizard
configure:
    {{driver}} run -j 2 -- configure

# Run headless machine-readable NDJSON streaming mode
run-stream *args:
    {{driver}} run -j 2 -- --json-stream {{args}}

# Run a one-shot autonomous task
run-task task *args:
    {{driver}} run -j 2 -- run "{{task}}" {{args}}

# Full developer pre-commit verification suite (fmt, check, clippy, test)
ci: fmt-check check clippy test
    @echo "✅ All CI checks passed cleanly!"

# Clean build artifacts to free disk space
clean:
    {{driver}} clean
