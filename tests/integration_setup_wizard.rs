use minicode::ui::setup::SetupWizard;
use std::process::{Command, Stdio};

#[test]
fn test_setup_help_command() {
    let bin = env!("CARGO_BIN_EXE_minicode");
    let output = Command::new(bin)
        .args(["setup", "--help"])
        .output()
        .expect("Failed to execute minicode setup --help");

    assert!(
        output.status.success(),
        "minicode setup --help failed with status: {:?}",
        output.status
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("setup") || stdout.contains("Interactive configuration wizard"),
        "Help output should describe setup command: {}",
        stdout
    );
}

#[test]
fn test_configure_alias_help() {
    let bin = env!("CARGO_BIN_EXE_minicode");
    let output = Command::new(bin)
        .args(["configure", "--help"])
        .output()
        .expect("Failed to execute minicode configure --help");

    assert!(
        output.status.success(),
        "minicode configure --help failed with status: {:?}",
        output.status
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("setup") || stdout.contains("Interactive configuration wizard"),
        "Help output should describe setup/configure command: {}",
        stdout
    );
}

#[test]
fn test_config_alias_help() {
    let bin = env!("CARGO_BIN_EXE_minicode");
    let output = Command::new(bin)
        .args(["config", "--help"])
        .output()
        .expect("Failed to execute minicode config --help");

    assert!(
        output.status.success(),
        "minicode config --help failed with status: {:?}",
        output.status
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("setup") || stdout.contains("Interactive configuration wizard"),
        "Help output should describe setup/config command: {}",
        stdout
    );
}

#[test]
fn test_setup_non_interactive_fails_gracefully() {
    let bin = env!("CARGO_BIN_EXE_minicode");
    let output = Command::new(bin)
        .arg("setup")
        .stdin(Stdio::null())
        .output()
        .expect("Failed to execute minicode setup with Stdio::null");

    assert!(
        !output.status.success(),
        "minicode setup must fail when executed non-interactively"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let combined = format!("{stdout}\n{stderr}");

    assert!(
        !stderr.contains("panicked at"),
        "minicode setup should not panic in non-interactive environment: {}",
        stderr
    );
    assert!(
        combined.contains("interactive terminal"),
        "Expected error message mentioning interactive terminal, got: {}",
        combined
    );
}

#[test]
fn test_setup_wizard_provider_catalog_completeness() {
    let catalog = SetupWizard::provider_catalog();
    assert_eq!(
        catalog.len(),
        minicode::constants::SUPPORTED_PROVIDERS.len(),
        "SetupWizard::provider_catalog must cover every provider in SUPPORTED_PROVIDERS"
    );

    let expected_providers = [
        ("openai-codex", "OPENAI_CODEX_TOKEN"),
        ("anthropic", "ANTHROPIC_API_KEY"),
        ("openrouter", "OPENROUTER_API_KEY"),
        ("gemini", "GEMINI_API_KEY"),
        ("openai", "OPENAI_API_KEY"),
        ("deepseek", "DEEPSEEK_API_KEY"),
        ("groq", "GROQ_API_KEY"),
        ("cerebras", "CEREBRAS_API_KEY"),
        ("sambanova", "SAMBANOVA_API_KEY"),
        ("z.ai", "ZHIPU_API_KEY"),
        ("kimi", "KIMI_API_KEY"),
        ("mistral", "MISTRAL_API_KEY"),
        ("nvidia", "NVIDIA_API_KEY"),
        ("huggingface", "HF_TOKEN"),
        ("siliconflow", "SILICONFLOW_API_KEY"),
        ("modelscope", "MODELSCOPE_API_KEY"),
        ("longcat", "LONGCAT_API_KEY"),
        ("chutes", "CHUTES_API_KEY"),
        ("cohere", "COHERE_API_KEY"),
        ("scaleway", "SCALEWAY_API_KEY"),
        ("pollinations", "POLLINATIONS_API_KEY"),
        ("iflow", "IFLOW_API_KEY"),
        ("fireworks", "FIREWORKS_API_KEY"),
        ("cloudflare", "CLOUDFLARE_API_TOKEN"),
        ("opencode", "OPENCODE_API_KEY"),
        ("agnes", "AGNES_API_KEY"),
        ("nara", "NARA_API_KEY"),
        ("ofox", "OFOX_API_KEY"),
        ("aihubmix", "AIHUBMIX_API_KEY"),
        ("minimax", "MINIMAX_API_KEY"),
        ("together", "TOGETHER_API_KEY"),
        ("ollama", "OLLAMA_API_KEY"),
        ("lmstudio", "LMSTUDIO_API_KEY"),
        ("llamacpp", "LLAMACPP_API_KEY"),
        ("vllm", "VLLM_API_KEY"),
        ("localhost", "LOCALHOST_API_KEY"),
    ];

    for (id, expected_env) in expected_providers {
        let entry = catalog.iter().find(|(cat_id, _, _)| *cat_id == id);
        assert!(
            entry.is_some(),
            "Provider '{}' must be present in provider_catalog",
            id
        );

        let env_var = SetupWizard::env_var_for_provider(id);
        assert_eq!(
            env_var, expected_env,
            "Environment variable for '{}' must match {}",
            id, expected_env
        );

        let custom_env = SetupWizard::custom_env_var(id);
        assert_eq!(
            custom_env, expected_env,
            "custom_env_var for '{}' must match {}",
            id, expected_env
        );
    }
}

#[test]
fn test_main_help_lists_setup_subcommand() {
    let bin = env!("CARGO_BIN_EXE_minicode");
    let output = Command::new(bin)
        .arg("--help")
        .output()
        .expect("Failed to execute minicode --help");

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("setup") && stdout.contains("Interactive configuration wizard"),
        "minicode --help should list 'setup' subcommand: {}",
        stdout
    );
    assert!(
        stdout.contains("auth"),
        "minicode --help should list 'auth' subcommand: {}",
        stdout
    );
}

#[test]
fn test_auth_subcommand_help_and_status_json() {
    let bin = env!("CARGO_BIN_EXE_minicode");

    let help = Command::new(bin)
        .args(["auth", "--help"])
        .output()
        .expect("Failed to execute minicode auth --help");
    assert!(help.status.success());
    let help_out = String::from_utf8_lossy(&help.stdout);
    assert!(help_out.contains("login"));
    assert!(help_out.contains("status"));
    assert!(help_out.contains("logout"));

    let tmp = tempfile::TempDir::new().unwrap();
    let auth_file = tmp.path().join("auth.json");
    let status = Command::new(bin)
        .args(["auth", "status", "--json"])
        .env("MINICODE_AUTH_FILE", &auth_file)
        .env_remove("OPENAI_CODEX_TOKEN")
        .env_remove("CHATGPT_OAUTH_TOKEN")
        .output()
        .expect("Failed to execute minicode auth status --json");
    assert!(status.status.success());
    let parsed: serde_json::Value =
        serde_json::from_slice(&status.stdout).expect("valid JSON from auth status --json");
    assert_eq!(parsed["provider"], "openai-codex");
    assert_eq!(parsed["authenticated"], false);
}

#[test]
fn test_new_free_tier_providers_factory_and_keyless_pollinations() {
    let cfg = minicode::config::Config::default();

    // Pollinations works out-of-the-box without an API key
    assert!(cfg.is_keyless_optional_provider("pollinations"));
    assert_eq!(
        cfg.get_api_key("pollinations").expect("keyless allowed"),
        ""
    );
    let poll_prov =
        minicode::agent::providers::create_provider_with_base_url("pollinations", "", None)
            .expect("pollinations provider builds cleanly without key");
    assert_eq!(poll_prov.name(), "pollinations");

    // All new free-tier providers + openai-codex construct cleanly via factory
    for prov in [
        "openai-codex",
        "chatgpt",
        "codex",
        "sambanova",
        "siliconflow",
        "modelscope",
        "longcat",
        "chutes",
        "cohere",
        "scaleway",
        "pollinations",
        "iflow",
        "fireworks",
        "cloudflare",
    ] {
        let built =
            minicode::agent::providers::create_provider_with_base_url(prov, "test-key", None)
                .unwrap_or_else(|e| panic!("Factory must support provider '{prov}': {e}"));
        assert!(
            !built.default_model().is_empty(),
            "Provider '{prov}' must have a non-empty default model"
        );
    }
}
