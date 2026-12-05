<a id="readme-top"></a>

<div align="center">

[![Release][release-shield]][release-url]
[![CI][ci-shield]][ci-url]
[![Rust][rust-shield]][rust-url]
[![Platforms][platforms-shield]][release-url]
[![License][license-shield]][license-url]
[![Stars][stars-shield]][stars-url]

</div>

<br />

<div align="center">
  <a href="https://github.com/aswin402/minicode">
    <img src="assets/logo.svg" alt="minicode Animated Winged Stag Logo" width="220" height="220" />
  </a>

  <h1 align="center">minicode</h1>

  <p align="center">
    <strong>Minimal, blazing-fast pure-Rust TUI + CLI autonomous coding agent.</strong>
    <br />
    Zero Node/Python runtime overhead &nbsp;·&nbsp; Pure-Rust TLS &nbsp;·&nbsp; AST CodeGraph &nbsp;·&nbsp; 45 MiniKit Stacks &nbsp;·&nbsp; Self-Updating with Backups
    <br />
    <br />
    <a href="#getting-started"><strong>Quick Install »</strong></a>
    &nbsp;·&nbsp;
    <a href="#usage">Usage</a>
    &nbsp;·&nbsp;
    <a href="#updating--rollback">Updates &amp; Rollback</a>
    &nbsp;·&nbsp;
    <a href="#architecture">Architecture</a>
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
        <li><a href="#core-capabilities">Core Capabilities</a></li>
        <li><a href="#built-with">Built With</a></li>
      </ul>
    </li>
    <li>
      <a href="#getting-started">Getting Started</a>
      <ul>
        <li><a href="#linux--macos">Linux &amp; macOS</a></li>
        <li><a href="#windows-powershell">Windows (PowerShell)</a></li>
        <li><a href="#build-from-source-cargo">Build From Source</a></li>
        <li><a href="#first-run">First Run</a></li>
      </ul>
    </li>
    <li><a href="#usage">Usage</a></li>
    <li><a href="#updating--rollback">Updating &amp; Rollback</a></li>
    <li><a href="#architecture">Architecture</a></li>
    <li><a href="#roadmap">Roadmap</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#license">License</a></li>
    <li><a href="#contact">Contact</a></li>
    <li><a href="#acknowledgments">Acknowledgments</a></li>
  </ol>
</details>

---

## About The Project

**`minicode`** ships a single, self-contained Rust workspace (**`minicode`**, **`minidoctor`**, **`minibrowse`**) that brings autonomous coding, Tree-sitter AST intelligence, security-audited skills, and multi-agent swarms directly into your terminal — with zero Electron bloat, zero OS OpenSSL dependency (`rustls`), and an inline streaming timeline (`ratatui`) styled in the **`Aura Dark Plus` OLED** theme by default.

### Core Capabilities

| Pillar | What Ships Built-In |
| :--- | :--- |
| **Autonomous Agent & Verification** | Inline streaming TUI + headless `--json-stream` NDJSON + MCP `serve`, fresh-context independent diff critic, typed PreCompact/Phase lifecycle hooks, Bayesian cross-repo instincts, and deterministic `pass@k` / `pass^k` replay eval capsules |
| **23 LLM Providers & 218 Tools** | Pure-Rust streaming SSE over `rustls` (Anthropic, OpenRouter, Gemini, OpenAI, DeepSeek, Groq, Kimi, MiniMax, NVIDIA, Ollama, LM Studio, vLLM, …) with 4-slot failover chains and lazy-activated domain toolpacks |
| **Skill Vault, Spector & Evaluator** | Embedded native skills + 3-tier **SkillEvaluator** (0–100 static quality, zero-regex PII/path scan, Tree-sitter script linting, Smooth-IDF overlap & routing F1, synthetic anti-leakage evals, Wilson/McNemar/Bootstrap lift stats, SARIF 2.1.0) and **SkillSpector** taint quarantine |
| **Runtime MCP & Sandbox Shield** | Canonical FNV-1a schema rug-pull pinning, SSRF/pipe-to-shell MCP config audit, untrusted output isolation, Linux Landlock sandbox, git worktrees, and atomic `/undo` transactions |
| **Polyglot CodeGraph & Swarms** | Tree-sitter AST RepoMap + bi-temporal `petgraph` code graph, 14-role `MiniPubs` specialist swarms with closed-loop iterative context retrieval |
| **45 MiniKit Stacks & Companions** | Rust-native templates (`oxlint`, `oxfmt`, `biome`, `uv`, `ruff`, `pyrefly`, Tailwind v4, `justfile`), **`MiniDoctor`** (44-rule health + SARIF), and **`MiniBrowse`** (two-gear low-RAM browser + CDP/Flutter VM) |
| **Zen TUI & 30 Themes** | Animated winged-stag ASCII welcome crest sweeping live across the active theme palette, `Aura Dark Plus` OLED default, and a 21-tab `/theme` studio |

### Built With

[![Rust][rust-badge]][rust-url]
[![Tokio][tokio-badge]][tokio-url]
[![Ratatui][ratatui-badge]][ratatui-url]
[![Tree-sitter][treesitter-badge]][treesitter-url]
[![Rustls][rustls-badge]][rustls-url]

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Getting Started

Prebuilt release archives bundle **`minicode`**, **`minidoctor`**, and **`minibrowse`**, verify **SHA-256 checksums**, and configure your `PATH`.

### Linux & macOS

```bash
curl -fsSL https://raw.githubusercontent.com/aswin402/minicode/main/install.sh | bash
```

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/aswin402/minicode/main/install.ps1 | iex
```

### Build From Source (Cargo)

```bash
cargo install --git https://github.com/aswin402/minicode.git --locked minicode
```

<details>
  <summary>Installer options &amp; local workspace build</summary>

```bash
# Pin a release or custom directory (Linux / macOS)
MINICODE_VERSION=v0.7.0 MINICODE_INSTALL_DIR=~/.local/bin \
  curl -fsSL https://raw.githubusercontent.com/aswin402/minicode/main/install.sh | bash

# Local source build of all 3 workspace binaries (laptop-friendly RAM profile)
git clone https://github.com/aswin402/minicode.git && cd minicode
bash localupdate.sh --clean
```

</details>

### First Run

```bash
minicode --version
minicode setup      # Configure cloud API keys, fallback chains, or local Ollama/LM Studio
minicode            # Launch the interactive TUI in the current repository
```

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Usage

```bash
# Interactive TUI in your repository
minicode

# Headless one-shot execution & CI NDJSON streaming
minicode run "Fix failing auth unit tests and verify cargo test passes"
minicode --json-stream run "Audit API routes for missing auth guards"

# Model Context Protocol (MCP) server over stdio
minicode serve --dir ./my-repo

# Codebase health & SkillEvaluator / SkillSpector audits
minicode doctor --diff main --threshold 80
minicode skill scan .minicode/skills/my-skill --format sarif
minicode skill eval --all

# Scaffold any of 45 curated MiniKit stacks
minicode stack list
minicode init my-app --stack next-template
```

<details>
  <summary>Essential TUI slash commands</summary>

| Command | Action |
| :--- | :--- |
| `/theme` | Open the 21-tab Appearance & Theme Studio (30 palettes, 19 spinners) |
| `/model` | Switch provider, reasoning effort, or 4-slot failover chain |
| `/doctor [fix]` | Run MiniDoctor health audit & `.minicode/minidoctor/NEEDEDFIX.md` ledger |
| `/swarm` · `/tasks` | Monitor `MiniPubs` parallel waves, worktrees & background dev servers |
| `/diff` · `/review` · `/undo` | Inspect git diffs, run adversarial review, or roll back last transaction |
| `/skills` · `/resume` · `/copy` | Manage skills, resume JSONL sessions, or copy transcript to clipboard |

</details>

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Updating & Rollback

When a newer stable release is published on GitHub Releases, `minicode` performs a non-blocking cached check on TUI startup and pops a clean **Update Available** dialog:

- **Update Now** — automatically backs up `~/.config/minicode/` (config, vault, MCP pins) and your current binaries to `~/.config/minicode/backups/`, downloads the platform archive, verifies **SHA-256** natively in Rust, smoke-tests the new binary, swaps atomically, and **restarts `minicode` cleanly in place**.
- **Later** — dismisses for the current session.
- **Skip `vX.Y.Z`** — suppresses prompts until an even newer release ships.

You can also manage updates directly from the terminal (or set `MINICODE_NO_UPDATE_CHECK=1` for airgapped/CI environments):

```bash
minicode update              # Back up data + binaries, verify SHA-256, and install latest
minicode update --check      # Check for a newer release without installing
minicode update --rollback   # Instantly restore the previous binary & config snapshot
```

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Architecture

```mermaid
flowchart LR
    User["Human (TUI) / CI (--json-stream) / MCP"] --> Main["src/main.rs & src/update.rs"]
    Main --> App["src/app/ (Event Loop & Modals)"]
    App --> UI["src/ui/ (Timeline, Animated Stag Crest & Themes)"]
    App --> Agent["src/agent/ (Loop, Critic, Lifecycle, Replay, Swarms)"]
    Agent --> Providers["src/agent/providers/ (23 LLMs via rustls)"]
    Agent --> Context["src/context/ (Tree-sitter AST, CodeGraph & CAPC)"]
    Agent --> Vault["src/vault/ (Skills, SkillSpector, SkillEvaluator, Opt)"]
    Agent --> Tools["src/tools/ & src/mcp/ (218 Tools, MiniKit & MCP Shield)"]
    Tools --> Companions["crates/minidoctor & crates/minibrowse"]
```

For contributor invariants, build flags (`nice -n 19`, `-j 1`), and Tree-sitter ABI rules, read [`AGENTS.md`](AGENTS.md).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Roadmap

- [x] Pure-Rust TUI + headless `--json-stream` + MCP `serve`
- [x] 218 native tools, 23 `rustls` LLM providers & 45 verified MiniKit stacks
- [x] `SkillSpector` quarantine, full 3-tier `SkillEvaluator` (PII/AST lint, Wilson/McNemar/Bootstrap, SARIF) & `SkillOpt`
- [x] Runtime MCP Shield, Fresh-Context Critic, Bayesian instincts, Iterative Subagent Retrieval & Replay Eval (`pass@k` / `pass^k`)
- [x] Animated SVG & TUI ASCII winged-stag logo + native self-updater with backups & rollback
- [ ] Homebrew tap (`brew install aswin402/tap/minicode`), Winget & Scoop manifests
- [ ] Cosign / Sigstore release attestations alongside SHA-256 checksums
- [ ] Delta binary patches & canary/beta update channels

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Contributing

1. Fork the repo and create a branch (`git checkout -b feat/your-feature`).
2. Verify formatting, zero Clippy warnings, and tests:
   ```bash
   cargo fmt --check
   nice -n 19 cargo clippy -j 1 --workspace -- -D warnings
   nice -n 19 cargo test -j 1
   ```
3. Open a Pull Request. See [`AGENTS.md`](AGENTS.md) for code conventions.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## License

Dual-licensed under **MIT** or **Apache-2.0**, at your option. See [`LICENSE`](LICENSE) and [`Cargo.toml`](Cargo.toml).

## Contact

**Aswin** — [@aswin402](https://github.com/aswin402) · [github.com/aswin402/minicode](https://github.com/aswin402/minicode)

## Acknowledgments

[Ratatui](https://ratatui.rs) · [Tree-sitter](https://tree-sitter.github.io) · [Tokio](https://tokio.rs) · [Rustls](https://github.com/rustls/rustls) · [NVIDIA/SkillEvaluator](https://github.com/NVIDIA/SkillEvaluator) · [Best-README-Template](https://github.com/othneildrew/Best-README-Template)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<!-- MARKDOWN LINKS & IMAGES -->
[release-shield]: https://img.shields.io/github/v/release/aswin402/minicode?style=for-the-badge&color=b084ff&labelColor=0e0d13
[release-url]: https://github.com/aswin402/minicode/releases
[ci-shield]: https://img.shields.io/github/actions/workflow/status/aswin402/minicode/ci.yml?branch=main&style=for-the-badge&label=CI&labelColor=0e0d13
[ci-url]: https://github.com/aswin402/minicode/actions/workflows/ci.yml
[rust-shield]: https://img.shields.io/badge/Rust-2021-54ffc4?style=for-the-badge&logo=rust&logoColor=0e0d13&labelColor=0e0d13
[rust-url]: https://www.rust-lang.org/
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
