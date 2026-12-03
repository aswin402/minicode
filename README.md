<a id="readme-top"></a>

<div align="center">

[![Release][release-shield]][release-url]
[![CI][ci-shield]][ci-url]
[![Rust][rust-shield]][rust-url]
[![Tools][tools-shield]](#capability-matrix)
[![Skills][skills-shield]](#core-superpowers--embedded-skill-vault)
[![Platforms][platforms-shield]][release-url]
[![License][license-shield]][license-url]
[![Stars][stars-shield]][stars-url]

</div>

<br />

<div align="center">
  <a href="https://github.com/aswin402/minicode">
    <img src="assets/logo.png" alt="minicode Pegasus & Rust Gear Logo" width="220" height="220" />
  </a>

  <h1 align="center">minicode</h1>

  <p align="center">
    <strong>Blazing-fast, pure-Rust TUI + CLI autonomous coding agent built for humans and AI orchestrators.</strong>
    <br />
    Zero Node/Python runtime overhead &nbsp;·&nbsp; <strong>218</strong> native tools &nbsp;·&nbsp; <strong>231</strong> embedded skills &nbsp;·&nbsp; <strong>23</strong> LLM providers &nbsp;·&nbsp; <strong>30</strong> themes (<code>Aura Dark Plus</code> OLED default)
    <br />
    <br />
    <a href="#one-command-installation"><strong>Quick Install »</strong></a>
    &nbsp;·&nbsp;
    <a href="#core-superpowers--embedded-skill-vault">Superpowers &amp; Skills</a>
    &nbsp;·&nbsp;
    <a href="#default-aura-dark-plus-theme--21-tab-studio">Aura Dark Plus TUI</a>
    &nbsp;·&nbsp;
    <a href="#minidoctor-universal-stack-health">MiniDoctor</a>
    &nbsp;·&nbsp;
    <a href="#architecture--module-anatomy">Architecture</a>
    &nbsp;·&nbsp;
    <a href="https://github.com/aswin402/minicode/issues/new?labels=bug">Report Bug</a>
    &nbsp;·&nbsp;
    <a href="https://github.com/aswin402/minicode/issues/new?labels=enhancement">Request Feature</a>
  </p>
</div>

<details>
  <summary><strong>Table of Contents</strong></summary>
  <ol>
    <li>
      <a href="#about-the-project">About The Project</a>
      <ul>
        <li><a href="#three-pillar-repository-contract">Three-Pillar Repository Contract</a></li>
        <li><a href="#capability-matrix">Capability Matrix</a></li>
        <li><a href="#built-with">Built With</a></li>
      </ul>
    </li>
    <li>
      <a href="#one-command-installation">One-Command Installation</a>
      <ul>
        <li><a href="#linux--macos">Linux &amp; macOS</a></li>
        <li><a href="#windows-powershell">Windows (PowerShell)</a></li>
        <li><a href="#build-from-source-cargo">Build From Source (Cargo)</a></li>
        <li><a href="#first-run-setup">First-Run Setup</a></li>
      </ul>
    </li>
    <li><a href="#core-superpowers--embedded-skill-vault">Core Superpowers &amp; Embedded Skill Vault</a></li>
    <li><a href="#default-aura-dark-plus-theme--21-tab-studio">Default Aura Dark Plus Theme &amp; 21-Tab Studio</a></li>
    <li>
      <a href="#usage--reference">Usage &amp; Reference</a>
      <ul>
        <li><a href="#interactive-tui--slash-commands">Interactive TUI &amp; Slash Commands</a></li>
        <li><a href="#cli-subcommands-ndjson--mcp-server">CLI Subcommands, NDJSON &amp; MCP Server</a></li>
        <li><a href="#minidoctor-universal-stack-health">MiniDoctor: Universal Stack Health</a></li>
      </ul>
    </li>
    <li><a href="#architecture--module-anatomy">Architecture &amp; Module Anatomy</a></li>
    <li><a href="#roadmap">Roadmap</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#license">License</a></li>
    <li><a href="#contact">Contact</a></li>
    <li><a href="#acknowledgments">Acknowledgments</a></li>
  </ol>
</details>

---

## About The Project

**`minicode`** is a single-binary, pure-Rust AI coding agent that brings full autonomous engineering, AST-aware code intelligence, native browser QA, security-audited skill orchestration, and multi-agent swarms directly into your terminal — with zero Electron bloat, zero Python/Node runtime dependencies, and zero OS OpenSSL requirements (`rustls-tls-webpki-roots`).

Instead of locking your terminal into rigid split-screen panes, `minicode` renders a fluid, low-latency inline streaming timeline (`ratatui`) styled in the flagship **`Aura Dark Plus` OLED** theme by default, while switching seamlessly into machine-readable NDJSON (`--json-stream`) or Model Context Protocol (`minicode serve`) for CI pipelines and external agent orchestrators.

### Three-Pillar Repository Contract

| Artifact | Audience | What It Defines |
| :--- | :--- | :--- |
| **[`README.md`](README.md)** | Humans & contributors | Project overview, install flows, capability matrix, default theme tokens, and architecture anatomy |
| **[`AGENTS.md`](AGENTS.md)** | Coding agents (`minicode`) | Safe build/test commands (`nice -n 19`, `-j 1`), error/logging invariants, Tree-sitter ABI rules, and module boundaries |
| **[`minikit_docs/core/design.md`](minikit_docs/core/design.md)** | Design & UI agents | Terminal design tokens, inline timeline rules, motion physics, and TUI presentation invariants |

### Capability Matrix

| Pillar | Technical Mechanism | Developer Impact |
| :--- | :--- | :--- |
| **218 Built-In Tools** | Lazy-activated domain toolpacks (`src/tools/`) verified at compile/test time (`TOTAL_TOOL_COUNT`) | Zero prompt bloat — loads AST edits, git, shell, browser, design/motion/unslop audits, REA evidence & hardening, benchmarks, graph queries, and memory on demand |
| **23 LLM Providers** | Pure-Rust async streaming HTTP/SSE client over `rustls` (`src/agent/providers/`) | Anthropic, OpenRouter, Gemini, OpenAI, DeepSeek, Groq, z.ai, Kimi, HuggingFace, NVIDIA, OpenCode, Cerebras, Mistral, Together, MiniMax, Agnes, Nara, OFox, AIHubMix + local **Ollama**, **LM Studio**, **vLLM**, and **Localhost** with 4-slot failover chains |
| **231 Embedded Native Skills** | Compiled directly into the binary via `src/vault/` + 15 domain skill packs (`include_str!`) | Instant zero-network access to Core Superpowers, Rust Craft, Web & Motion Craft, Design Systems, Fullstack, and Workflow playbooks |
| **SkillSpector, Evaluator & Opt** | Tree-sitter CST + `petgraph` taint analysis (`vault_scan`), 3-tier Skill Lift (`vault_eval`), Pareto consolidation (`vault_sleep`) | Automatically quarantines malicious or prompt-poisoning disk skills, scores routing F1/overlap, and prevents skill drift with auto-rollback |
| **Polyglot Knowledge Graph** | Tree-sitter AST RepoMap + bi-temporal `petgraph` code graph (`graph_query` + offline HTML explorer) | Structural blast-radius impact analysis, symbol/call tracing, and token-budgeted context compaction |
| **MiniPubs Swarm (14 Roles)** | Autonomous specialist wave orchestrator (`Scout`, `Architect`, `Planner`, `Designer`, `Frontend`, `Backend`, `Coder`, `Vision`, `ContentWriter`, `Debugger`, `Reviewer`, `Security`, `Tester`, `Simplifier`) | Isolated git worktrees, cooperative file leases, and per-role 4-slot model routing |
| **MiniDoctor (`minidoctor`)** | Native Rust multi-stack static analyzer (**44 AST + heuristic rules**) across Rust, TS/JS, React, Next.js, Hono, Python, Flutter/Dart, and Go | `0–100` health score, dead-code checks, `--diff` PR gates, SARIF exports, and shared `.minicode/minidoctor/NEEDEDFIX.md` fix ledger |
| **MiniBrowse (`minibrowse`)** | Ultra-low-RAM two-gear agentic browser: pure-Rust HTTP + DOM + Markdown extractor + live CDP / WebKit & Flutter VM inspector | Named isolated background Spaces (`space: "..."`), single-pass `window.mb` async scripting, HITL auth handoff, and AEAD-encrypted session profiles |
| **MiniKit & MiniBlocks** | 13 curated stacks (`react-vite`, `next-template`, `hono-api`, `fastapi`, `rust-cli`, `flutter-riverpod`, …), modular UI blocks & multi-registry lookup | One-command scaffolding (`minicode init`) and live package search across `npm`, `PyPI`, `crates.io`, and `pub.dev` |
| **Defense-in-Depth Sandbox** | Linux Landlock (`Scope::Signal` + filesystem rules), rlimit budgets, git worktrees, and atomic `/undo` transactions | Safe autonomous command execution with one-command rollback and background dev-server supervision (`/tasks`) |

### Built With

[![Rust][rust-badge]][rust-url]
[![Tokio][tokio-badge]][tokio-url]
[![Ratatui][ratatui-badge]][ratatui-url]
[![Tree-sitter][treesitter-badge]][treesitter-url]
[![Rustls][rustls-badge]][rustls-url]

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## One-Command Installation

Prebuilt release archives bundle **`minicode`**, **`minidoctor`**, and **`minibrowse`** together, automatically verify **SHA-256 checksums**, configure your `PATH`, and fall back to Cargo when needed.

### Linux & macOS

Supports **Linux (`x86_64`, `aarch64`)**, **macOS (`Apple Silicon`, `Intel`)**, **WSL**, and **Git Bash**:

```bash
curl -fsSL https://raw.githubusercontent.com/aswin402/minicode/main/install.sh | bash
```

<details>
<summary>Installer options &amp; environment variables (Linux / macOS)</summary>

```bash
# Pin a specific release version
MINICODE_VERSION=v0.6.9 curl -fsSL https://raw.githubusercontent.com/aswin402/minicode/main/install.sh | bash

# Custom install directory
MINICODE_INSTALL_DIR=/usr/local/bin curl -fsSL https://raw.githubusercontent.com/aswin402/minicode/main/install.sh | bash

# Dry-run (inspect detected target & release URL without modifying files)
MINICODE_DRY_RUN=1 curl -fsSL https://raw.githubusercontent.com/aswin402/minicode/main/install.sh | bash

# Skip optional Obscura helper or shell rc PATH edits
SKIP_OBSCURA=1 MINICODE_NO_PATH=1 curl -fsSL https://raw.githubusercontent.com/aswin402/minicode/main/install.sh | bash
```

</details>

### Windows (PowerShell)

Run in **Windows Terminal** or **PowerShell 5.1 / 7+**:

```powershell
irm https://raw.githubusercontent.com/aswin402/minicode/main/install.ps1 | iex
```

<details>
<summary>Installer options &amp; environment variables (Windows)</summary>

```powershell
# Pin a specific version or custom install directory
$env:MINICODE_VERSION = "v0.6.9"
$env:MINICODE_INSTALL_DIR = "$env:USERPROFILE\bin"
irm https://raw.githubusercontent.com/aswin402/minicode/main/install.ps1 | iex
```

</details>

### Build From Source (Cargo)

Requires Rust 1.80+ (`rustup`):

```bash
cargo install --git https://github.com/aswin402/minicode.git --locked minicode
```

Or clone and install the full 3-binary workspace (`minicode`, `minidoctor`, `minibrowse`):

```bash
git clone https://github.com/aswin402/minicode.git
cd minicode
bash localupdate.sh --clean
```

### First-Run Setup

Verify installation, configure your provider(s), and boot straight into the `Aura Dark Plus` TUI:

```bash
minicode --version
minicode setup      # Interactive wizard for cloud API keys, fallback chains & local Ollama/LM Studio
minicode            # Launch the interactive TUI in the current repository
```

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Core Superpowers & Embedded Skill Vault

`minicode` ships **231 embedded native skills** (`src/vault/builtin.rs` + 15 compiled packs in `src/vault/builtin_packs/`) with zero external downloads required — automatically routed by context, file globs, and intent triggers, and backed by native Rust execution engines (`power_*` tools).

### Flagship Core Superpowers (Native Rust Engines + Always-Ready Protocols)

| Superpower Suite | Native Engine / Tooling | Purpose |
| :--- | :--- | :--- |
| **SpecKit & Persistent Planning** | `power_speckit`, `power_plan`, `power_task`, `planning-with-files` | Bipartite `petgraph` requirement traceability, 5-dimension requirement quality checklists, append-only convergence, and disk-backed `task_plan.md` / `findings.md` / `progress.md` memory |
| **REA & Counter-REA Hardening** | `power_evidence`, `rea`, `bla` | Evidence-backed reverse-engineering ledgers with unknowns/corroboration tracking plus defensive binary/JS/WASM hardening, plaintext secret scans, and scope binding |
| **Performance Proof (`fast-anything`)** | `power_perf`, `fast-anything` | Baseline-first benchmarking with statistical speedup gates — no unmeasured optimization claims |
| **Anti-Slop & Prose Craft** | `unslop-anything`, `humanizer` | Deterministic code-slop, bloat, and AI-writing pattern detection & surgical cleanup |
| **Design Craft & Frontend QA** | `impeccable`, `design-md`, `taste-skill`, `motion-skills`, `front-end-checklist`, `shadcn-improve` | 9-section `DESIGN.md` architecture & 84+ brand presets, anti-generic UI taste guardrails, physics-calibrated motion curves, and pre-ship frontend checklists |
| **Engineering Discipline & Focus** | `karpathy-guidelines`, `agentic-best-practices`, `i-have-adhd`, `markdowner` | Minimal-diff surgical coding discipline, structured focus chunking, and crisp HTML-to-Markdown web distillation |

### Specialized Embedded Skill Packs (15 Compiled Packs)

- **Rust Systems & Safety (`rust_craft`)**: `beautiful-rust`, `rust-anything` (idiomatic Rust, ownership, async, safe FFI, zero-cost abstractions).
- **Web Architecture & Cloning (`web_craft`, `jakub_interfaces`)**: `hallmark` (verified design quality), `scroll-world` (editorial scroll choreography), `clone-website` (visual website replication), plus the 16-skill `jakubkrehel/skills` interface engineering suite.
- **Motion, Video & Diagrams (`motion_skills`, `motion_video`, `openmotion`, `gsap`, `diagrams_icons`)**: Motion (`motion/react`), Remotion programmatic video, OpenMotion, Lottie, GSAP ScrollTrigger/Timelines, Draw.io architecture diagrams, and SVG icon systems.
- **Fullstack & Workflows (`fullstack`, `effective_html`, `mattpocock`, `composio`, `builtin`)**: 38 fullstack framework skills, TypeScript mastery, `awesome-readme`, `skillspector`, `minibrowse-spaces`, and `browser-hitl-auth`.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Default Aura Dark Plus Theme & 21-Tab Studio

Every fresh installation of `minicode` boots straight into the handcrafted **`Aura Dark Plus` (OLED)** visual profile — tuned for crisp dark-room legibility, clean copy-pasteable output frames, and rich terminal typography without noisy borders.

### Out-of-the-Box Visual Tokens (`aura-dark-plus`)

| Token | Hex | Swatch | Role |
| :--- | :--- | :---: | :--- |
| `bg_primary` | `#0e0d13` | ![#0e0d13](https://img.shields.io/badge/%20-0e0d13?style=flat-square) | Deep OLED canvas background |
| `bg_elevated` | `#16141f` | ![#16141f](https://img.shields.io/badge/%20-16141f?style=flat-square) | Elevated cards, modals & drawers |
| `brand_accent` | `#b084ff` | ![#b084ff](https://img.shields.io/badge/%20-b084ff?style=flat-square) | Primary Aura Purple focus rails, pills & brand accents |
| `success` | `#54ffc4` | ![#54ffc4](https://img.shields.io/badge/%20-54ffc4?style=flat-square) | Neon Aura Mint completions, diffs & passing gates |
| `info` | `#78e6ff` | ![#78e6ff](https://img.shields.io/badge/%20-78e6ff?style=flat-square) | Aura Cyan links, symbols & streaming telemetry |
| `highlight` | `#fa9cff` | ![#fa9cff](https://img.shields.io/badge/%20-fa9cff?style=flat-square) | Aura Pink special badges & critic highlights |
| `warning` | `#ffd080` | ![#ffd080](https://img.shields.io/badge/%20-ffd080?style=flat-square) | Warm Gold advisories & caution states |
| `destructive` | `#ff5c5c` | ![#ff5c5c](https://img.shields.io/badge/%20-ff5c5c?style=flat-square) | Coral Red errors & destructive confirmations |
| `text_primary` | `#f5f4f7` | ![#f5f4f7](https://img.shields.io/badge/%20-f5f4f7?style=flat-square) | High-contrast starlight foreground text |
| `border` | `#443a6c` | ![#443a6c](https://img.shields.io/badge/%20-443a6c?style=flat-square) | Refined violet structural hairlines |

### Default Shipped TUI Chrome Preset

| Surface | Default Preset | Visual Detail |
| :--- | :--- | :--- |
| **Color Theme** | `aura-dark-plus` | OLED `#0e0d13` canvas + neon Aura Purple / Mint / Cyan / Pink accents (30 total themes available) |
| **Input Box & Toasts** | `left_bar` + `cyber` symbols | Sleek `┃` left accent spine on elevated surface with technical `✧ ❖ ⚙ ✔` toast symbols |
| **Status & Mode Bars** | `posh_slash` + `posh_slant` | Oh My Posh hairline slash telemetry (`model / effort / path / ⎇ branch`) + right-aligned diagonal slant mode ribbon |
| **Assistant Output** | `posh_pill` + `sparkle` (`✦`) | Rounded Oh My Posh capsule header (`✦ minicode ──`) with clean borderless copy-pasteable prose |
| **Tools & Intellisense** | `classic` cards + `symbols` icons + `nerdfont` menu | Universal 1-cell technical tool icons (`❯ ◎ ✎ ⎇`) and Nerd Font Codicon popup menus with zero-box Unicode fallback |
| **Activity & Telemetry** | `braille_wave` + `classic` + `detailed` summary | Smooth orbital Braille spinner, live thought-token counter enabled, compact KV/context meter, and bottom-right detailed turn summary |
| **Swarm, Todo & Doctor** | `stylish` swarm · `tree` todo · `aura` + `pulse` doctor | Clean tree plans, micro-meter swarm cards, and live ECG heartbeat MiniDoctor cards |

Run **`/theme`** inside the TUI at any time to open the **21-Tab Appearance Studio** with live miniature previews for all 30 color palettes, 19 animations, per-component chrome styles, and granular Show/Hide visibility toggles.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Usage & Reference

### Interactive TUI & Slash Commands

Launch `minicode` inside any repository:

```bash
cd your-project
minicode
```

| Command | Action |
| :--- | :--- |
| `/theme [preset]` | Open the live 21-tab TUI Appearance & Theme Studio |
| `/model` | Hot-swap active provider, reasoning effort, favorites, or 4-slot failover chain |
| `/doctor [flags \| fix]` | Run MiniDoctor health audit (inline animated card + `.minicode/minidoctor/NEEDEDFIX.md`) |
| `/doctor-style` / `/doctor-anim` | Switch between 10 Doctor card styles & 6 live working animations |
| `/goal [add \| done \| run \| reset]` | Drive persistent multi-step autonomous goal loops |
| `/todo` (`F8`) | Inspect and track structured session checklists |
| `/swarm` | Monitor live `MiniPubs` parallel agent waves, worktrees, and file leases |
| `/diff [--cached]` | Inspect syntax-colored workspace git diffs inline |
| `/review` | Run multi-agent adversarial code review on pending changes |
| `/undo` | Roll back the latest atomic workspace transaction |
| `/blocks` / `/tasks` | Manage MiniBlocks and live background dev-server processes |
| `/skills` | Browse, search, audit (`SkillSpector`), evaluate, or toggle embedded & workspace skills |
| `/resume [last \| id]` | Browse and resume persisted JSONL conversation sessions |
| `/copy [all]` | Copy latest response or full transcript to the OS clipboard |

### CLI Subcommands, NDJSON & MCP Server

Automate tasks in CI/CD pipelines, shell scripts, or external orchestrators:

```bash
# One-shot autonomous task execution
minicode run "Fix the failing unit tests in src/auth and verify cargo test passes"

# Machine-readable NDJSON event streaming for scripts & sub-orchestrators
minicode --json-stream run "Audit API routes for missing auth guards"

# Expose minicode workspace tools as a Model Context Protocol (MCP) server over stdio
minicode serve --dir ./my-repo

# Security-audit & evaluate agent skills with SkillSpector / SkillEvaluator / SkillOpt
minicode skill scan .minicode/skills/my-skill --format markdown
minicode skill eval --all
minicode skill sleep run

# Scaffold a production-ready MiniKit stack & query multi-ecosystem registries
minicode stack list
minicode init my-api --stack hono-api
minicode info axum --runtime cargo
```

### MiniDoctor: Universal Stack Health

Run **`minicode doctor`** (or the standalone **`minidoctor`** binary) on any repository for instant native-Rust static diagnostics:

```bash
# Full project audit + generate .minicode/minidoctor/NEEDEDFIX.md
minicode doctor

# Audit only git-changed files against main (ideal for PR CI gates)
minicode doctor --diff main --threshold 80

# Emit numeric health score (0-100) or SARIF for GitHub Code Scanning
minicode doctor --score
minicode doctor --format sarif > minidoctor.sarif

# Explain any specific rule ID
minicode doctor --explain rust/no-unwrap-prod
```

Every scan writes a severity-sorted remediation checklist to **`.minicode/minidoctor/NEEDEDFIX.md`** so humans and AI agents (including `minicode` via `/doctor fix`) share the exact same fix ledger.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Architecture & Module Anatomy

`minicode` is structured as a lean 3-crate Rust workspace with strict modularity, pure-Rust TLS, and zero runtime external interpreters.

```mermaid
flowchart LR
    User["Human (Ratatui TUI) / CI (--json-stream) / MCP Client"] --> Entry["src/main.rs (CLI & Mode Dispatch)"]
    Entry --> App["src/app/ (Event Loop, Commands & Modals)"]
    Entry --> MCP["src/mcp/ (MCP Server & Client)"]
    App --> UI["src/ui/ (Inline Timeline, Aura Dark Plus & 21-Tab Studio)"]
    App --> Agent["src/agent/ (Autonomous Loop, MiniPubs Swarm & MiniPower)"]
    Agent --> Providers["src/agent/providers/ (23 Cloud/Local LLMs via rustls)"]
    Agent --> Context["src/context/ (Tree-sitter AST, Graph & KV Optimizer)"]
    Agent --> Vault["src/vault/ (231 Skills, SkillSpector, Eval & Opt)"]
    Agent --> Tools["src/tools/ (218 Lazy-Activated Native Tools)"]
    Tools --> Sandbox["src/sandbox/ (Landlock, rlimit, Worktrees & Undo Tx)"]
    Tools --> MiniBrowse["crates/minibrowse (Low-RAM CDP / WebKit / Flutter)"]
    Tools --> MiniDoctor["crates/minidoctor (44-Rule Multi-Stack Health Engine)"]
```

### Numbered Workspace Module Anatomy

| # | Layer / Module | Path | Responsibility |
| :-: | :--- | :--- | :--- |
| 1 | **CLI & Dispatch** | [`src/main.rs`](src/main.rs) | Routes between interactive Ratatui TUI, `--json-stream` NDJSON, 22 CLI subcommands, and MCP `serve` |
| 2 | **App & Commands** | `src/app/` | TUI state machine, 74+ `/` slash commands, modal controllers, and session orchestration |
| 3 | **TUI & Theme Studio** | `src/ui/` | Inline streaming timeline, `Aura Dark Plus` default palette + 30 themes, 21-tab `/theme` Studio, Kneser-Ney intellisense |
| 4 | **Autonomous Agent & Swarm** | `src/agent/` | ReAct execution loop, 23 `rustls` LLM providers, 14-role `MiniPubs` swarm, `MiniPower` verification & evidence gates |
| 5 | **AST Context & Knowledge Graph** | `src/context/` | Tree-sitter polyglot AST RepoMap, bi-temporal `petgraph` knowledge graph, Smart Donut truncator & prefix KV cache |
| 6 | **Skill Vault & Security** | `src/vault/` | 231 compiled built-in skills across 15 packs, `SkillSpector` taint/malware quarantine, `SkillEvaluator`, and `SkillOpt` |
| 7 | **Native Tool Registry** | `src/tools/` | 218 modular tools (FS, AST patch, ripgrep, git, shell, browser, MiniKit, MiniDoctor, REA/BLA, benchmarks, wiki, memory) |
| 8 | **Sandbox, Git & Dev Supervisor** | `src/sandbox/`, `src/git/`, `src/dev/` | Linux Landlock isolation, atomic `/undo` transactions, worktrees, and background dev-server port/RSS supervision |
| 9 | **Config & Invariants** | [`src/config.rs`](src/config.rs), [`src/constants.rs`](src/constants.rs) | Layered TOML + `.env` configuration, non-destructive secret scrubbing, and compile/test invariants |
| 10 | **MiniDoctor Crate** | `crates/minidoctor/` | Standalone + embedded universal Rust codebase health analyzer (44 rules, SARIF/JSON, `NEEDEDFIX.md`) |
| 11 | **MiniBrowse Crate** | `crates/minibrowse/` | Two-gear low-RAM agentic browser, Markdown distiller, isolated Spaces, `window.mb` SDK & Flutter VM inspector |

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Roadmap

- [x] Pure-Rust dual-mode TUI (`ratatui`) + headless `--json-stream` + MCP `serve`
- [x] **218** lazy-activated built-in tools & **23** cloud/local LLM providers over `rustls`
- [x] **231** embedded native skills across 15 domain packs & 11 flagship Core Superpowers
- [x] `SkillSpector` runtime quarantine, 3-tier `SkillEvaluator`, and Pareto `SkillOpt` consolidation
- [x] Polyglot bi-temporal Knowledge Graph (`graph_query` + offline HTML explorer)
- [x] `MiniPubs` parallel specialist swarm (14 roles) with git worktrees & cooperative file leases
- [x] `MiniDoctor` native Rust universal codebase health engine + `.minicode/minidoctor/NEEDEDFIX.md`
- [x] `MiniBrowse` low-RAM two-gear browser, isolated Spaces, HITL auth handoff & Flutter VM inspector
- [x] **`Aura Dark Plus` OLED** default theme + 30 palettes & 21-tab `/theme` Appearance Studio
- [x] Single-command cross-platform release installers (`Linux x86_64/aarch64`, `macOS`, `Windows`)
- [ ] Homebrew tap (`brew install aswin402/tap/minicode`) & Winget / Scoop manifests
- [ ] Additional `MiniDoctor` AST packs (Java/Kotlin, C#, Swift, Elixir)
- [ ] Plugin SDK for community-authored MiniKit stacks and custom toolpacks

See the [open issues](https://github.com/aswin402/minicode/issues) for a full list of proposed features and known issues.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Contributing

Contributions make the open-source community thrive — PRs, bug reports, new `MiniDoctor` rules, skill packs, and `MiniKit` stacks are warmly welcome.

1. Fork the repository and create your feature branch (`git checkout -b feat/amazing-feature`).
2. Keep local builds laptop-friendly and enforce zero warnings:
   ```bash
   cargo fmt --check
   nice -n 19 cargo clippy --workspace --lib --bins --all-features --locked -j 1 -- -D warnings
   nice -n 19 cargo test -j 1
   ```
3. Commit your changes (`git commit -m 'feat: add amazing feature'`).
4. Push to the branch (`git push origin feat/amazing-feature`) and open a Pull Request.

Read [`AGENTS.md`](AGENTS.md) for engineering conventions (no `.unwrap()`/`.expect()` in non-test code, `tracing` logging instead of `println!`, Tree-sitter ABI alignment, pure-Rust TLS).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## License

Dual-licensed under **MIT** or **Apache-2.0**, at your option. See [`LICENSE`](LICENSE) and [`Cargo.toml`](Cargo.toml).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Contact

**Aswin** — [@aswin402](https://github.com/aswin402)

Project Link: [https://github.com/aswin402/minicode](https://github.com/aswin402/minicode)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Acknowledgments

- [Ratatui](https://ratatui.rs) — Modern Rust terminal UI rendering
- [Tree-sitter](https://tree-sitter.github.io) — Incremental multi-language AST parsing
- [Tokio](https://tokio.rs) & [Rustls](https://github.com/rustls/rustls) — Pure-Rust async runtime & TLS
- [VoltAgent/awesome-design-md](https://github.com/VoltAgent/awesome-design-md) & [Best-README-Template](https://github.com/othneildrew/Best-README-Template) — Documentation & README architecture inspiration

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<!-- MARKDOWN LINKS & IMAGES (Aura Dark Plus OLED Palette) -->
[release-shield]: https://img.shields.io/github/v/release/aswin402/minicode?style=for-the-badge&color=b084ff&labelColor=0e0d13
[release-url]: https://github.com/aswin402/minicode/releases
[ci-shield]: https://img.shields.io/github/actions/workflow/status/aswin402/minicode/ci.yml?branch=main&style=for-the-badge&label=CI&labelColor=0e0d13
[ci-url]: https://github.com/aswin402/minicode/actions/workflows/ci.yml
[rust-shield]: https://img.shields.io/badge/Rust-2021-54ffc4?style=for-the-badge&logo=rust&logoColor=0e0d13&labelColor=0e0d13
[rust-url]: https://www.rust-lang.org/
[tools-shield]: https://img.shields.io/badge/Built--in_Tools-218-78e6ff?style=for-the-badge&labelColor=0e0d13
[skills-shield]: https://img.shields.io/badge/Embedded_Skills-231-fa9cff?style=for-the-badge&labelColor=0e0d13
[platforms-shield]: https://img.shields.io/badge/Platforms-Linux%20%7C%20macOS%20%7C%20Windows-b084ff?style=for-the-badge&labelColor=0e0d13
[license-shield]: https://img.shields.io/badge/License-MIT%20%7C%20Apache--2.0-54ffc4?style=for-the-badge&labelColor=0e0d13
[license-url]: https://github.com/aswin402/minicode/blob/main/LICENSE
[stars-shield]: https://img.shields.io/github/stars/aswin402/minicode?style=for-the-badge&color=ffd080&labelColor=0e0d13
[stars-url]: https://github.com/aswin402/minicode/stargazers

[rust-badge]: https://img.shields.io/badge/Rust-0e0d13?style=for-the-badge&logo=rust&logoColor=54ffc4
[tokio-badge]: https://img.shields.io/badge/Tokio-0e0d13?style=for-the-badge&logo=rust&logoColor=78e6ff
[tokio-url]: https://tokio.rs/
[ratatui-badge]: https://img.shields.io/badge/Ratatui_TUI-0e0d13?style=for-the-badge&logo=gnometerminal&logoColor=b084ff
[ratatui-url]: https://ratatui.rs/
[treesitter-badge]: https://img.shields.io/badge/Tree--sitter_AST-0e0d13?style=for-the-badge&logo=treehouse&logoColor=54ffc4
[treesitter-url]: https://tree-sitter.github.io/
[rustls-badge]: https://img.shields.io/badge/Pure_Rust_TLS-0e0d13?style=for-the-badge&logo=letsencrypt&logoColor=fa9cff
[rustls-url]: https://github.com/rustls/rustls
