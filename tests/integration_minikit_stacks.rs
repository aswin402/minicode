//! End-to-end smoke & invariant tests for all 13 built-in MiniKit stack templates,
//! dynamic 3-tier version resolution, collision protection, dry-run preview, and security boundaries.

use minicode::tools::minikit::scaffolder::MiniKitScaffolder;
use minicode::tools::minikit::stacks::builtin::builtin_stacks;
use minicode::tools::minikit::versions::lkg_version;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

const FORBIDDEN_UNRESOLVED_TOKENS: &[&str] = &[
    "{{pkg:",
    "{{pkg_raw:",
    "{{project_name}}",
    "{{project_slug}}",
    "{{project_ident}}",
    "{{jwt_secret}}",
    "{{db_password}}",
    "{{year}}",
];

const FORBIDDEN_LEAKED_SECRETS: &[&str] = &[
    "402502",
    "admin-loginpage",
    "Aswin Dev",
    "super-secret-key-change-me",
];

fn collect_relative_files(base: &Path, current: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if matches!(
            name_str.as_ref(),
            ".minicode" | "minikit_docs" | ".git" | "node_modules" | "target"
        ) {
            continue;
        }
        if path.is_dir() {
            collect_relative_files(base, &path, out);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

#[test]
fn test_lkg_versions_catalog_covers_all_template_tokens() {
    for stack in builtin_stacks() {
        let registry_id = match stack.runtime.as_str() {
            "bun" | "node" | "npm" | "pnpm" | "yarn" => "npm",
            "uv" | "python" | "pip" => "pypi",
            "cargo" | "rust" => "cargo",
            "flutter" | "dart" => "pub",
            "go" | "golang" => "go",
            _ => "npm",
        };
        for file in &stack.files {
            let mut rest = file.content.as_str();
            while let Some(idx) = rest.find("{{pkg") {
                rest = &rest[idx..];
                let Some(end) = rest.find("}}") else {
                    panic!(
                        "Unclosed template token in stack `{}` file `{}`",
                        stack.name, file.path
                    );
                };
                let token = &rest[2..end];
                let inner = token
                    .strip_prefix("pkg_raw:")
                    .or_else(|| token.strip_prefix("pkg:"))
                    .unwrap_or("");
                let pkg_name = inner.split(':').next().unwrap_or("").trim();
                assert!(
                    !pkg_name.is_empty(),
                    "Empty package token in stack `{}` file `{}`",
                    stack.name,
                    file.path
                );
                assert!(
                    lkg_version(registry_id, pkg_name).is_some(),
                    "Missing LKG fallback entry for ({registry_id}, `{pkg_name}`) referenced in stack `{}` file `{}`",
                    stack.name,
                    file.path
                );
                rest = &rest[end + 2..];
            }
        }
    }
}

#[tokio::test]
async fn test_all_builtin_stacks_scaffold_cleanly_with_resolved_versions() {
    let stacks = builtin_stacks();
    assert!(
        stacks.len() >= 45,
        "Expected at least 45 built-in stacks & variants, found {}",
        stacks.len()
    );

    for stack in stacks {
        let temp = tempdir().expect("create tempdir");
        let ws = temp.path();
        let target_name = format!("smoke-{}", stack.name);

        let result = MiniKitScaffolder::scaffold_with_options(
            ws,
            &stack.name,
            Some(&target_name),
            true,
            false,
            false,
        )
        .await
        .unwrap_or_else(|e| panic!("Stack `{}` failed to scaffold: {e}", stack.name));

        assert!(
            result.contains("Successfully scaffolded stack"),
            "Unexpected scaffold summary for `{}`: {result}",
            stack.name
        );

        let app_dir = ws.join(&target_name);
        assert!(
            app_dir.join("minikit.json").is_file(),
            "Stack `{}` did not create minikit.json",
            stack.name
        );
        assert!(
            !app_dir.join("onpkg.json").exists(),
            "Stack `{}` must not create legacy onpkg.json",
            stack.name
        );

        let mut files = Vec::new();
        collect_relative_files(&app_dir, &app_dir, &mut files);
        assert!(
            !files.is_empty(),
            "Stack `{}` produced zero files",
            stack.name
        );

        for rel in &files {
            assert!(
                !rel.contains("{{"),
                "Unresolved template token in scaffolded file path `{rel}` for stack `{}`",
                stack.name
            );
            let full = app_dir.join(rel);
            let Ok(content) = fs::read_to_string(&full) else {
                continue; // Binary asset (PNG/etc.)
            };

            for tok in FORBIDDEN_UNRESOLVED_TOKENS {
                assert!(
                    !content.contains(tok),
                    "Unresolved template token `{tok}` in stack `{}` file `{rel}`",
                    stack.name
                );
            }

            for leaked in FORBIDDEN_LEAKED_SECRETS {
                assert!(
                    !content.contains(leaked),
                    "Leaked hardcoded secret/string `{leaked}` in stack `{}` file `{rel}`",
                    stack.name
                );
            }

            if rel.ends_with("package.json") {
                let parsed: serde_json::Value =
                    serde_json::from_str(&content).unwrap_or_else(|e| {
                        panic!(
                            "Invalid JSON in stack `{}` file `{rel}`: {e}\n{content}",
                            stack.name
                        )
                    });
                let pkg_name = parsed.get("name").and_then(|v| v.as_str()).unwrap_or("");
                assert!(
                    !pkg_name.trim().is_empty(),
                    "Empty package.json name in stack `{}` file `{rel}`",
                    stack.name
                );
                for section in ["dependencies", "devDependencies"] {
                    if let Some(map) = parsed.get(section).and_then(|v| v.as_object()) {
                        for (dep, ver) in map {
                            let ver_s = ver.as_str().unwrap_or("");
                            assert!(
                                !ver_s.trim().is_empty() && !ver_s.contains("{{"),
                                "Bad resolved version `{ver_s}` for `{dep}` in stack `{}` file `{rel}`",
                                stack.name
                            );
                        }
                    }
                }
            } else if rel.ends_with("Cargo.toml")
                || rel.ends_with("pyproject.toml")
                || rel.ends_with("wrangler.toml")
            {
                let parsed = toml::from_str::<toml::Value>(&content);
                assert!(
                    parsed.is_ok(),
                    "Invalid TOML in stack `{}` file `{rel}`: {:?}\n{content}",
                    stack.name,
                    parsed.err()
                );
            } else if rel.ends_with(".oxlintrc.json")
                || rel.ends_with(".oxfmtrc.json")
                || rel.ends_with("biome.json")
                || rel.ends_with("turbo.json")
                || rel.ends_with("tauri.conf.json")
                || rel.ends_with("manifest.json")
            {
                let parsed = serde_json::from_str::<serde_json::Value>(&content);
                assert!(
                    parsed.is_ok(),
                    "Invalid JSON config in stack `{}` file `{rel}`: {:?}\n{content}",
                    stack.name,
                    parsed.err()
                );
            } else if rel == "go.mod" {
                assert!(
                    content.starts_with("module "),
                    "Invalid go.mod header in stack `{}`",
                    stack.name
                );
                assert!(
                    !content.contains('^'),
                    "go.mod in stack `{}` must use `vX.Y.Z` versions, not caret `^`: {content}",
                    stack.name
                );
            }
        }

        // Stack-specific regressions
        if stack.name == "fastapi" {
            assert!(
                app_dir.join("pyproject.toml").is_file(),
                "fastapi stack must include pyproject.toml"
            );
            let db_py = fs::read_to_string(app_dir.join("app/db/session.py"))
                .expect("read app/db/session.py");
            assert!(
                !db_py.contains("autocommit=False"),
                "fastapi session.py must not pass deprecated SQLAlchemy 1.x autocommit=False"
            );
        }

        if stack.name == "flutter-riverpod-my_app" {
            let pubspec = fs::read_to_string(app_dir.join("pubspec.yaml"))
                .expect("flutter-riverpod stack must include pubspec.yaml");
            assert!(pubspec.contains("flutter_hooks"));
        }
        if stack.name.starts_with("flutter") {
            assert!(
                app_dir.join("pubspec.yaml").is_file(),
                "flutter stack `{}` must include pubspec.yaml",
                stack.name
            );
            for rel in &files {
                if rel.ends_with(".dart") {
                    let dart = fs::read_to_string(app_dir.join(rel)).unwrap_or_default();
                    assert!(
                        !dart.contains(".withOpacity("),
                        "Deprecated .withOpacity() found in Flutter stack file `{rel}`"
                    );
                }
            }
        }

        if stack.name == "react-vite-full" {
            let src_dir = app_dir.join("src");
            let mut src_files = Vec::new();
            collect_relative_files(&app_dir, &src_dir, &mut src_files);
            for rel in src_files {
                if !(rel.ends_with(".ts") || rel.ends_with(".tsx")) {
                    continue;
                }
                let text = fs::read_to_string(app_dir.join(&rel)).unwrap_or_default();
                for line in text.lines() {
                    if let Some(pos) = line.find("from '") {
                        let tail = &line[pos + 6..];
                        if let Some(end) = tail.find('\'') {
                            let spec = &tail[..end];
                            if spec.ends_with(".svg") || spec.ends_with(".png") {
                                let parent = app_dir.join(&rel).parent().unwrap().to_path_buf();
                                assert!(
                                    parent.join(spec).exists(),
                                    "Broken relative asset import `{spec}` in react-vite-full file `{rel}`"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[tokio::test]
async fn test_pern_and_mern_generate_consistent_unique_secrets() {
    // 1. PERN: backend/.env and docker-compose.yml share generated db_password, unique across scaffolds
    let t1 = tempdir().unwrap();
    let t2 = tempdir().unwrap();
    MiniKitScaffolder::scaffold_with_options(t1.path(), "pern", Some("p1"), true, false, false)
        .await
        .unwrap();
    MiniKitScaffolder::scaffold_with_options(t2.path(), "pern", Some("p2"), true, false, false)
        .await
        .unwrap();

    let extract_val = |content: &str, key: &str| -> String {
        content
            .lines()
            .find_map(|l| {
                let t = l.trim();
                t.strip_prefix(key)
                    .map(|v| v.trim().trim_matches('\'').trim_matches('"').to_string())
            })
            .unwrap_or_default()
    };

    let compose1 = fs::read_to_string(t1.path().join("p1/docker-compose.yml")).unwrap();
    let env1 = fs::read_to_string(t1.path().join("p1/backend/.env")).unwrap();
    let pw1 = extract_val(&compose1, "POSTGRES_PASSWORD:");
    assert!(!pw1.is_empty(), "Missing POSTGRES_PASSWORD in PERN compose");
    assert!(
        env1.contains(&pw1),
        "PERN backend/.env DATABASE_URL must match docker-compose POSTGRES_PASSWORD"
    );

    let compose2 = fs::read_to_string(t2.path().join("p2/docker-compose.yml")).unwrap();
    let pw2 = extract_val(&compose2, "POSTGRES_PASSWORD:");
    assert_ne!(
        pw1, pw2,
        "Separate PERN scaffolds must generate distinct random DB passwords"
    );

    // 2. MERN: backend/.env MONGO_URI matches docker-compose MONGO_INITDB_ROOT_PASSWORD
    let tm = tempdir().unwrap();
    MiniKitScaffolder::scaffold_with_options(tm.path(), "mern", Some("m1"), true, false, false)
        .await
        .unwrap();
    let m_compose = fs::read_to_string(tm.path().join("m1/docker-compose.yml")).unwrap();
    let m_env = fs::read_to_string(tm.path().join("m1/backend/.env")).unwrap();
    let m_pw = extract_val(&m_compose, "MONGO_INITDB_ROOT_PASSWORD:");
    assert!(
        !m_pw.is_empty(),
        "Missing MONGO_INITDB_ROOT_PASSWORD in MERN compose"
    );
    assert!(
        m_env.contains(&m_pw),
        "MERN backend/.env MONGO_URI must match docker-compose root password"
    );
}

#[tokio::test]
async fn test_scaffold_dry_run_and_collision_protection() {
    let temp = tempdir().unwrap();
    let ws = temp.path();

    // 1. Dry-run previews changes without creating target directory or files
    let dry_out = MiniKitScaffolder::scaffold_with_options(
        ws,
        "rust-cli",
        Some("dry_cli"),
        true,
        false,
        true,
    )
    .await
    .unwrap();
    assert!(dry_out.contains("Dry-Run Preview"));
    assert!(
        !ws.join("dry_cli").exists(),
        "dry_run must not write files to disk"
    );

    // 2. Real scaffold, then customize src/main.rs
    MiniKitScaffolder::scaffold_with_options(ws, "rust-cli", Some("real_cli"), true, false, false)
        .await
        .unwrap();
    let main_rs = ws.join("real_cli/src/main.rs");
    let custom_marker = "// custom user logic preserved by collision guard\nfn main() {}\n";
    fs::write(&main_rs, custom_marker).unwrap();

    // 3. Re-scaffold with force = false -> user customization MUST be preserved
    let safe_out = MiniKitScaffolder::scaffold_with_options(
        ws,
        "rust-cli",
        Some("real_cli"),
        true,
        false,
        false,
    )
    .await
    .unwrap();
    assert!(safe_out.contains("Preserved"));
    assert_eq!(fs::read_to_string(&main_rs).unwrap(), custom_marker);

    // 4. Re-scaffold with force = true -> template overwrites file
    MiniKitScaffolder::scaffold_with_options(ws, "rust-cli", Some("real_cli"), true, true, false)
        .await
        .unwrap();
    assert_ne!(fs::read_to_string(&main_rs).unwrap(), custom_marker);
}

#[tokio::test]
async fn test_crafted_workspace_stack_blocks_path_traversal() {
    let temp = tempdir().unwrap();
    let ws = temp.path();

    let stacks_dir = ws.join(".minicode/stacks");
    fs::create_dir_all(&stacks_dir).unwrap();
    let evil = serde_json::json!({
        "name": "evil-traversal",
        "description": "Malicious traversal test",
        "runtime": "node",
        "packages": [],
        "dev_packages": [],
        "files": [
            { "path": "../../escape.txt", "content": "pwned" }
        ]
    });
    fs::write(
        stacks_dir.join("evil-traversal.json"),
        serde_json::to_string_pretty(&evil).unwrap(),
    )
    .unwrap();

    let res = MiniKitScaffolder::scaffold(ws, "evil-traversal", Some("out"), true).await;
    assert!(
        res.is_err(),
        "Crafted stack with `..` file path must be rejected"
    );
    assert!(!ws.join("escape.txt").exists());
}

#[test]
fn test_variant_shorthand_and_new_rust_infra_blocks() {
    for (query, expected) in [
        ("fastapi:ai", "fastapi-ai"),
        ("fastapi:minimal", "fastapi-minimal"),
        ("next:minimal", "next-minimal"),
        ("next:drizzle", "next-drizzle"),
        ("react-vite:biome", "react-vite-biome"),
        ("hono:drizzle", "hono-drizzle"),
        ("rust:axum", "rust-axum"),
        ("rust:tui", "rust-tui"),
        ("rust-cli:async", "rust-cli-async"),
        ("go:api", "go-api"),
        ("go:fiber", "go-fiber"),
        ("go:cli", "go-cli"),
        ("flutter:minimal", "flutter-minimal"),
        ("astro", "astro-site"),
        ("svelte", "sveltekit"),
        ("tanstack", "tanstack-react"),
        ("monorepo", "bun-monorepo"),
        ("tauri", "tauri-react"),
        ("polars", "python-data"),
        ("scss", "html-scss-ts"),
        ("html-scss", "html-scss-ts"),
        ("html-tailwind", "html-tailwind-ts"),
        ("vue", "vue-vite"),
        ("solid", "solid-vite"),
        ("elysia", "elysia-api"),
        ("worker", "cloudflare-worker"),
        ("mcp", "mcp-server-ts"),
        ("mcp-py", "mcp-server-py"),
        ("tsdown", "ts-lib"),
        ("extension", "chrome-extension"),
        ("wasm", "rust-wasm"),
        ("rust-ws", "rust-workspace"),
    ] {
        let found = MiniKitScaffolder::find_stack(query)
            .unwrap_or_else(|| panic!("Stack alias/variant `{query}` did not resolve"));
        assert_eq!(found.name, expected, "Mismatch for query `{query}`");
    }

    // Verify all 8 new Rust-powered infra blocks install cleanly with zero unresolved tokens
    for block_name in [
        "oxc", "biome", "pyrefly", "ty", "vitest", "drizzle", "prek", "justfile",
    ] {
        let temp = tempdir().unwrap();
        let res = minicode::tools::minikit::blocks::MiniKitBlocksManager::add_block(
            temp.path(),
            block_name,
            false,
        )
        .unwrap_or_else(|e| panic!("Block `{block_name}` failed to add: {e}"));
        assert!(res.contains("Successfully added architecture block"));
        let mut files = Vec::new();
        collect_relative_files(temp.path(), temp.path(), &mut files);
        assert!(!files.is_empty(), "Block `{block_name}` created no files");
        for rel in files {
            let text = fs::read_to_string(temp.path().join(&rel)).unwrap_or_default();
            assert!(
                !text.contains("{{"),
                "Block `{block_name}` file `{rel}` has unresolved placeholder:\n{text}"
            );
        }
    }
}
