//! Pure-Rust OAuth credential managers for subscription-backed providers (e.g. `openai-codex`).

pub mod codex_oauth;

pub use codex_oauth::{
    codex_auth_store_path, codex_responses_endpoint, has_openai_codex_credentials,
    import_from_codex_cli, load_openai_codex_credentials, login_browser_pkce, login_device_code,
    logout_openai_codex, resolve_valid_codex_token, CodexAuthToken, CodexOAuthCredentials,
};
