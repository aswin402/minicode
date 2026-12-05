#![allow(clippy::all, unused)]

mod backend_extra;
mod dev_stacks;
mod express;
mod fastapi;
mod flutter;
mod frontend_vanilla;
mod go_stacks;
mod hono;
mod mern;
mod next_template;
pub(crate) mod package_docs;
mod pern;
mod python_stacks;
mod react_vite;
mod rust_apps;
mod rust_cli;
mod static_website;
mod web_stacks;

pub use package_docs::react_package_docs;

use crate::tools::minikit::stacks::Stack;

pub fn builtin_stacks() -> Vec<Stack> {
    vec![
        // ── React / Vite ──────────────────────────────────────────
        react_vite::react_vite(),
        react_vite::react_vite_full(),
        react_vite::react_vite_gsap(),
        react_vite::react_vite_biome(),
        web_stacks::tanstack_react(),
        // ── Next.js ───────────────────────────────────────────────
        next_template::next_template(),
        next_template::next_minimal(),
        next_template::next_drizzle(),
        // ── Vanilla / Vue / Solid / Astro / Svelte / Static ───────
        frontend_vanilla::html_scss_ts(),
        frontend_vanilla::html_tailwind_ts(),
        frontend_vanilla::vue_vite(),
        frontend_vanilla::solid_vite(),
        web_stacks::astro_site(),
        web_stacks::sveltekit(),
        static_website::static_website(),
        // ── Bun / Node / Edge APIs ────────────────────────────────
        hono::hono_api(),
        hono::hono_drizzle(),
        hono::hono_full(),
        elysia_api_stack(),
        backend_extra::cloudflare_worker(),
        express::express_api(),
        // ── Fullstack / Monorepo / Desktop / Extensions / Libs ────
        web_stacks::bun_monorepo(),
        mern::mern(),
        pern::pern(),
        web_stacks::tauri_react(),
        dev_stacks::ts_lib(),
        dev_stacks::chrome_extension(),
        // ── MCP Servers (TypeScript & Python) ─────────────────────
        backend_extra::mcp_server_ts(),
        backend_extra::mcp_server_py(),
        // ── Python (uv + Ruff + Pyrefly / ty) ─────────────────────
        fastapi::fastapi(),
        fastapi::fastapi_minimal(),
        fastapi::fastapi_ai(),
        python_stacks::python_cli(),
        python_stacks::python_data(),
        // ── Rust (Cargo) ──────────────────────────────────────────
        rust_cli::rust_cli(),
        rust_cli::rust_cli_async(),
        rust_apps::rust_axum(),
        rust_apps::rust_tui(),
        dev_stacks::rust_wasm(),
        dev_stacks::rust_workspace(),
        // ── Go ────────────────────────────────────────────────────
        go_stacks::go_api(),
        go_stacks::go_fiber(),
        go_stacks::go_cli(),
        // ── Flutter ───────────────────────────────────────────────
        flutter::flutter_riverpod(None), // name: "flutter-riverpod-my_app"
        flutter::flutter_minimal(),
    ]
}

fn elysia_api_stack() -> Stack {
    backend_extra::elysia_api()
}
