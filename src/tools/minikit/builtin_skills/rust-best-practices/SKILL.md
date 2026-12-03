---
name: "rust-best-practices"
description: "Idiomatic, robust, maintainable Rust authoring standards (morganlinton/BeautifulRust): synthesized from Google Rust Style Guide, Rust API Guidelines, Effective Rust, Rust Design Patterns, and Microsoft Pragmatic Rust Guidelines — ownership without borrow-checker clones, type-driven invalid-state elimination, API/trait conventions, error design, and #[expect(..., reason)] lint hygiene."
category: "runtime"
kind: "reference"
globs: ["*.rs", "Cargo.toml"]
triggers: ["rust-best-practices", "beautiful rust", "idiomatic rust", "rust style", "rust api guidelines", "effective rust", "borrow checker", "rust lifetimes", "rust traits", "cargo clippy"]
allowed_tools: ["read_file", "write_file", "patch_file", "exec_cmd", "power_verify", "power_review"]
always_apply: false
---

# Idiomatic Rust Best Practices (`morganlinton/BeautifulRust`)

Synthesized from the **Google Rust Style Guide**, **Rust API Guidelines**, **Effective Rust**, **Rust Design Patterns**, and **Microsoft Pragmatic Rust Guidelines**.

## 1. Core Mindset
- **Write Rust-Shaped Code**: Model failure with `Result`, resources with ownership & `Drop`, polymorphism with traits/enums, and absence with `Option`. Never emulate inheritance with `Deref` or `Manager`/`Factory`/`Util` catch-all structs.
- **Make Invalid States Unrepresentable**: Encode invariants in data-carrying enums, validated newtypes (`TryFrom` / `FromStr` / `try_new`), and `Option` — never sentinel values (`-1`, `""`) or boolean parameter pairs (`Widget::new(true, false)`).
- **Library vs. Application Discipline**: Public library crates strictly follow API evolution rules (`thiserror` enums, `#[non_exhaustive]`, `Debug` on all public types, `#[must_use]`, iterators over forced `Vec` returns). Application crates favor directness (`anyhow`, concrete `&str`/`String`, no speculative generality).

## 2. Ownership, Borrowing & Signatures
- **Never Clone Just to Pacify the Borrow Checker**: Try in order: (1) narrow borrow scope with a block/`let`, (2) move out of `&mut self` with `std::mem::take` / `std::mem::replace` / `Option::take`, (3) split structs for disjoint field borrows, (4) clone small immutable values deliberately.
- **Accept Generalized Borrows**: Take `&str` (not `&String`), `&[T]` (not `&Vec<T>`), `&T` (not `&Box<T>`), `Option<&T>` (not `&Option<T>`), and `impl AsRef<Path>` on read-only path APIs (store owned `PathBuf`/`String` in structs).
- **Take Ownership Only When Consuming**: If a function stores or consumes `T`, accept `T` by value rather than `&T` plus an internal `.clone()`. Keep `Rc`/`Arc`/`RefCell` out of public signatures (wrap `Arc<Inner>` internally for cheap `Clone` handles).
- **Freeze After Setup**: Rebind `let data = data;` after mutation so later code cannot alter it accidentally.

## 3. Naming, Standard Traits & Safety
- **Naming**: Zero `get_` prefixes on getters (`fn len(&self)` + `fn is_empty(&self)`). Prefixes signal cost/ownership: `as_` (cheap borrow), `to_` (allocating/expensive), `into_` (consumes `self`). Error types read verb-object-error (`ParsePortError`).
- **Eager Standard Traits**: Derive `Debug` (hand-write to redact secrets), `Clone`, `PartialEq`/`Eq`, `PartialOrd`/`Ord` (never mix hand-written `Ord` with derived `PartialEq`/`Hash`), `Hash`, and `Default` alongside `new()`. Implement `From`/`TryFrom` (not `Into`) and `FromStr`. Put trait bounds on `impl` blocks, not `struct` declarations.
- **Errors & `unsafe`**: Zero `.unwrap()` / `.expect()` on reachable non-test paths. Every `unsafe` block MUST carry a concrete `// SAFETY:` invariant justification. Never hold a `MutexGuard` across `.await`.
- **Lint Hygiene**: Configure lints in `Cargo.toml` (`[lints]` / `[workspace.lints]`), never `#![deny(warnings)]` in source. Prefer `#[expect(clippy::..., reason = "...")]` over bare `#[allow]` and verify with `cargo fmt`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test`.
