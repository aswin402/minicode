//! Pure-Rust OpenAI Codex / ChatGPT Subscription OAuth 2.0 Manager.
//!
//! Supports:
//! - Browser PKCE login (`http://localhost:1455/auth/callback`, RFC 7636 S256)
//! - Headless/SSH Device Code login (`https://auth.openai.com/codex/device`)
//! - Optional read-only snapshot import from Codex CLI (`~/.codex/auth.json`)
//! - Isolated atomic `0600` credential storage (`~/.config/minicode/auth.json`) so
//!   `minicode` never races against Codex CLI over rotating single-use refresh tokens
//! - Process-wide single-flight automatic token refresh before expiry / on HTTP 401

use crate::error::{MinicodeError, ProviderError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use uuid::Uuid;

/// Default OpenAI OAuth issuer base URL (overridable via `OPENAI_CODEX_AUTH_BASE_URL`).
pub const DEFAULT_CODEX_OAUTH_ISSUER: &str = "https://auth.openai.com";
/// Default OpenAI Codex OAuth public client ID (overridable via `OPENAI_CODEX_CLIENT_ID`).
pub const DEFAULT_CODEX_OAUTH_CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
/// Default local loopback port used by OpenAI Codex OAuth PKCE redirects.
pub const DEFAULT_CODEX_CALLBACK_PORT: u16 = 1455;
/// Default redirect URI registered for Codex CLI PKCE OAuth flows.
pub const DEFAULT_CODEX_REDIRECT_URI: &str = "http://localhost:1455/auth/callback";
/// Default Codex Responses API endpoint for ChatGPT Plus/Pro/Team/Enterprise subscriptions.
pub const DEFAULT_CODEX_RESPONSES_URL: &str = "https://chatgpt.com/backend-api/codex/responses";
/// OAuth scopes requested for ChatGPT / Codex subscription inference + refresh tokens.
pub const CODEX_OAUTH_SCOPE: &str = "openid profile email offline_access";
/// Proactive refresh skew window before JWT `exp` (seconds).
const REFRESH_SKEW_SECS: i64 = 120;
/// Maximum wait time for the browser OAuth PKCE callback.
const BROWSER_CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);
/// Maximum wait time for headless device-code authorization.
const DEVICE_FLOW_TIMEOUT: Duration = Duration::from_secs(900);

static CODEX_REFRESH_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn refresh_lock() -> &'static Mutex<()> {
    CODEX_REFRESH_LOCK.get_or_init(|| Mutex::new(()))
}

/// Persisted root document stored at `~/.config/minicode/auth.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AuthStoreFile {
    #[serde(default = "default_store_version")]
    version: u32,
    #[serde(default)]
    openai_codex: Option<CodexOAuthCredentials>,
}

fn default_store_version() -> u32 {
    1
}

/// Stored OAuth credentials for the `openai-codex` (ChatGPT subscription) provider.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CodexOAuthCredentials {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_type: Option<String>,
    /// Unix epoch seconds when `access_token` expires (0 if unknown).
    #[serde(default)]
    pub expires_at: i64,
    /// Origin of this credential (`oauth_pkce`, `oauth_device`, `codex_import`).
    #[serde(default)]
    pub source: String,
}

impl CodexOAuthCredentials {
    /// Returns true if the token is missing or within `skew_secs` of expiration.
    #[must_use]
    pub fn needs_refresh(&self, now_epoch_secs: i64, skew_secs: i64) -> bool {
        if self.access_token.trim().is_empty() {
            return true;
        }
        if self.expires_at <= 0 {
            return false;
        }
        now_epoch_secs.saturating_add(skew_secs) >= self.expires_at
    }

    /// Returns remaining seconds until expiration (`None` if expiry unknown).
    #[must_use]
    pub fn remaining_secs(&self, now_epoch_secs: i64) -> Option<i64> {
        if self.expires_at <= 0 {
            None
        } else {
            Some(self.expires_at - now_epoch_secs)
        }
    }
}

/// Validated short-lived bearer token + optional workspace account ID for API requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexAuthToken {
    pub access_token: String,
    pub account_id: Option<String>,
}

/// Resolved OpenAI OAuth issuer URL (honors `OPENAI_CODEX_AUTH_BASE_URL`).
#[must_use]
pub fn codex_oauth_issuer() -> String {
    std::env::var("OPENAI_CODEX_AUTH_BASE_URL")
        .ok()
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_CODEX_OAUTH_ISSUER.to_string())
}

/// Resolved OpenAI OAuth client ID (honors `OPENAI_CODEX_CLIENT_ID`).
#[must_use]
pub fn codex_oauth_client_id() -> String {
    std::env::var("OPENAI_CODEX_CLIENT_ID")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_CODEX_OAUTH_CLIENT_ID.to_string())
}

/// Resolved Codex Responses API URL (honors `OPENAI_CODEX_BASE_URL`).
#[must_use]
pub fn codex_responses_endpoint() -> String {
    std::env::var("OPENAI_CODEX_BASE_URL")
        .ok()
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_CODEX_RESPONSES_URL.to_string())
}

/// Canonical path to minicode's isolated OAuth credential store (`~/.config/minicode/auth.json`).
/// Honors `MINICODE_AUTH_FILE` for isolated tests and container environments.
#[must_use]
pub fn codex_auth_store_path() -> PathBuf {
    if let Ok(custom) = std::env::var("MINICODE_AUTH_FILE") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(cfg_dir) = dirs::config_dir() {
        cfg_dir
            .join(crate::constants::CONFIG_DIR_NAME)
            .join(crate::constants::AUTH_STORE_FILE_NAME)
    } else {
        PathBuf::from(crate::constants::WORKSPACE_DIR_NAME)
            .join(crate::constants::AUTH_STORE_FILE_NAME)
    }
}

/// Default Codex CLI auth.json path (`$CODEX_HOME/auth.json` or `~/.codex/auth.json`).
#[must_use]
pub fn default_codex_cli_auth_path() -> Option<PathBuf> {
    if let Ok(codex_home) = std::env::var("CODEX_HOME") {
        let trimmed = codex_home.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("auth.json"));
        }
    }
    dirs::home_dir().map(|h| h.join(".codex").join("auth.json"))
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// RFC 4648 base64url encoder without padding (`=`), used for PKCE challenges and state tokens.
#[must_use]
pub fn base64url_encode_nopad(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        }
    }
    out
}

/// RFC 4648 base64 / base64url decoder tolerating missing `=` padding (for JWT payloads).
#[must_use]
pub fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    }

    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|&b| !b.is_ascii_whitespace() && b != b'=')
        .collect();
    if cleaned.len() % 4 == 1 {
        return None;
    }

    let mut out = Vec::with_capacity((cleaned.len() * 3) / 4);
    for chunk in cleaned.chunks(4) {
        let v0 = val(chunk[0])?;
        let v1 = val(chunk[1])?;
        out.push(((v0 << 2) | (v1 >> 4)) as u8);
        if chunk.len() > 2 {
            let v2 = val(chunk[2])?;
            out.push((((v1 & 0x0F) << 4) | (v2 >> 2)) as u8);
            if chunk.len() > 3 {
                let v3 = val(chunk[3])?;
                out.push((((v2 & 0x03) << 6) | v3) as u8);
            }
        }
    }
    Some(out)
}

/// Computes the RFC 7636 S256 PKCE code challenge (`BASE64URL(SHA256(verifier))`).
#[must_use]
pub fn pkce_s256_challenge(verifier: &str) -> String {
    let digest = tool_lattice::crypto::sha256_bytes(verifier.as_bytes());
    base64url_encode_nopad(&digest)
}

/// Generates a fresh `(code_verifier, code_challenge, state)` tuple using OS-backed CSPRNG UUIDv4 entropy.
#[must_use]
pub fn generate_pkce_pair() -> (String, String, String) {
    let mut verifier_bytes = [0u8; 32];
    verifier_bytes[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    verifier_bytes[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    let verifier = base64url_encode_nopad(&verifier_bytes);
    let challenge = pkce_s256_challenge(&verifier);
    let state = base64url_encode_nopad(Uuid::new_v4().as_bytes());
    (verifier, challenge, state)
}

/// Claims extracted from an OpenAI OAuth JWT (`id_token` or `access_token`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct JwtClaims {
    pub account_id: Option<String>,
    pub email: Option<String>,
    pub plan_type: Option<String>,
    pub exp: Option<i64>,
}

/// Decodes unverified JWT payload claims (expiry, `chatgpt_account_id`, email, plan type).
#[must_use]
pub fn decode_jwt_claims(token: &str) -> JwtClaims {
    let mut parts = token.split('.');
    let Some(_header) = parts.next() else {
        return JwtClaims::default();
    };
    let Some(payload_b64) = parts.next() else {
        return JwtClaims::default();
    };
    let Some(decoded) = base64url_decode(payload_b64) else {
        return JwtClaims::default();
    };
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&decoded) else {
        return JwtClaims::default();
    };

    let auth_ns = val.get("https://api.openai.com/auth");
    let account_id = auth_ns
        .and_then(|a| a.get("chatgpt_account_id"))
        .and_then(|v| v.as_str())
        .or_else(|| val.get("chatgpt_account_id").and_then(|v| v.as_str()))
        .or_else(|| val.get("account_id").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let plan_type = auth_ns
        .and_then(|a| a.get("chatgpt_plan_type"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let email = val
        .get("email")
        .and_then(|v| v.as_str())
        .or_else(|| {
            val.get("https://api.openai.com/profile")
                .and_then(|p| p.get("email"))
                .and_then(|v| v.as_str())
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let exp = val.get("exp").and_then(|v| v.as_i64());

    JwtClaims {
        account_id,
        email,
        plan_type,
        exp,
    }
}

/// Reads stored `openai-codex` credentials from `store_path` (if present and non-empty).
pub fn load_credentials_from_path(store_path: &Path) -> Option<CodexOAuthCredentials> {
    let content = std::fs::read_to_string(store_path).ok()?;
    let store: AuthStoreFile = serde_json::from_str(&content).ok()?;
    store
        .openai_codex
        .filter(|c| !c.access_token.trim().is_empty())
}

/// Reads stored `openai-codex` credentials from the canonical minicode auth store.
#[must_use]
pub fn load_openai_codex_credentials() -> Option<CodexOAuthCredentials> {
    load_credentials_from_path(&codex_auth_store_path())
}

/// Returns true if `openai-codex` has usable credentials (via env token or stored `auth.json`).
#[must_use]
pub fn has_openai_codex_credentials() -> bool {
    if env_codex_override_token().is_some() {
        return true;
    }
    load_openai_codex_credentials().is_some()
}

fn env_codex_override_token() -> Option<CodexAuthToken> {
    let token = std::env::var("OPENAI_CODEX_TOKEN")
        .or_else(|_| std::env::var("CHATGPT_OAUTH_TOKEN"))
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())?;
    let claims = decode_jwt_claims(&token);
    let account_id = std::env::var("OPENAI_CODEX_ACCOUNT_ID")
        .or_else(|_| std::env::var("CHATGPT_ACCOUNT_ID"))
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .or(claims.account_id);
    Some(CodexAuthToken {
        access_token: token,
        account_id,
    })
}

/// Atomically persists `openai-codex` credentials to `store_path` with `0600` Unix permissions.
pub fn save_credentials_to_path(store_path: &Path, creds: &CodexOAuthCredentials) -> Result<()> {
    if let Some(parent) = store_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut store = std::fs::read_to_string(store_path)
        .ok()
        .and_then(|s| serde_json::from_str::<AuthStoreFile>(&s).ok())
        .unwrap_or_default();
    store.version = 1;
    store.openai_codex = Some(creds.clone());

    let serialized = serde_json::to_string_pretty(&store)?;
    let tmp_name = format!(
        ".{}.tmp.{}.{}",
        store_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("auth.json"),
        std::process::id(),
        Uuid::new_v4()
    );
    let tmp_path = store_path.with_file_name(tmp_name);
    std::fs::write(&tmp_path, serialized)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
    }

    if let Err(rename_err) = std::fs::rename(&tmp_path, store_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(rename_err.into());
    }
    Ok(())
}

/// Removes stored `openai-codex` credentials from `store_path`. Returns `true` if credentials existed.
pub fn clear_credentials_at_path(store_path: &Path) -> Result<bool> {
    let Ok(content) = std::fs::read_to_string(store_path) else {
        return Ok(false);
    };
    let mut store: AuthStoreFile = serde_json::from_str(&content).unwrap_or_default();
    let had = store.openai_codex.take().is_some();
    if had {
        let serialized = serde_json::to_string_pretty(&store)?;
        std::fs::write(store_path, serialized)?;
    }
    Ok(had)
}

/// Logs out of `openai-codex` by clearing stored credentials from `~/.config/minicode/auth.json`.
pub fn logout_openai_codex() -> Result<bool> {
    clear_credentials_at_path(&codex_auth_store_path())
}

/// Imports a read-only snapshot of existing tokens from Codex CLI's `~/.codex/auth.json`
/// into minicode's isolated `~/.config/minicode/auth.json`. Never modifies Codex CLI's file.
pub fn import_from_codex_cli(source_path: Option<&Path>) -> Result<CodexOAuthCredentials> {
    let path = match source_path {
        Some(p) => p.to_path_buf(),
        None => default_codex_cli_auth_path().ok_or_else(|| {
            MinicodeError::Config(crate::error::ConfigError::InvalidValue {
                key: "codex.auth_path".to_string(),
                reason: "Unable to determine home directory for ~/.codex/auth.json".to_string(),
            })
        })?,
    };
    let dest = codex_auth_store_path();
    import_from_codex_cli_to(&path, &dest)
}

/// Imports Codex CLI credentials from `source_path` into `dest_store_path`.
pub fn import_from_codex_cli_to(
    source_path: &Path,
    dest_store_path: &Path,
) -> Result<CodexOAuthCredentials> {
    let raw = std::fs::read_to_string(source_path).map_err(|e| {
        ProviderError::Api {
            status: 401,
            message: format!(
                "Could not read Codex CLI credentials at {} ({e}). Run `codex login` first or use `minicode auth login openai-codex`.",
                source_path.display()
            ),
        }
    })?;
    let val: serde_json::Value = serde_json::from_str(&raw)?;
    let tok_obj = val.get("tokens").unwrap_or(&val);

    let access_token = tok_obj
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ProviderError::Api {
            status: 401,
            message: format!(
                "No OAuth `access_token` found in {} (API-key-only Codex logins cannot be imported as ChatGPT OAuth).",
                source_path.display()
            ),
        })?
        .to_string();

    let refresh_token = tok_obj
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let id_token = tok_obj
        .get("id_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let explicit_account = tok_obj
        .get("account_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let access_claims = decode_jwt_claims(&access_token);
    let id_claims = id_token
        .as_deref()
        .map(decode_jwt_claims)
        .unwrap_or_default();

    let creds = CodexOAuthCredentials {
        access_token,
        refresh_token,
        id_token,
        account_id: explicit_account
            .or(access_claims.account_id)
            .or(id_claims.account_id),
        email: id_claims.email.or(access_claims.email),
        plan_type: id_claims.plan_type.or(access_claims.plan_type),
        expires_at: access_claims.exp.or(id_claims.exp).unwrap_or(0),
        source: "codex_import".to_string(),
    };

    save_credentials_to_path(dest_store_path, &creds)?;
    Ok(creds)
}

#[derive(Debug, Deserialize)]
struct OAuthTokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    id_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

fn credentials_from_token_response(
    resp: OAuthTokenResponse,
    previous: Option<&CodexOAuthCredentials>,
    source: &str,
) -> CodexOAuthCredentials {
    let access_claims = decode_jwt_claims(&resp.access_token);
    let id_claims = resp
        .id_token
        .as_deref()
        .map(decode_jwt_claims)
        .unwrap_or_default();

    let expires_at = access_claims
        .exp
        .or_else(|| {
            resp.expires_in
                .map(|secs| now_unix_secs().saturating_add(secs))
        })
        .or(id_claims.exp)
        .unwrap_or(0);

    CodexOAuthCredentials {
        access_token: resp.access_token,
        refresh_token: resp
            .refresh_token
            .filter(|s| !s.trim().is_empty())
            .or_else(|| previous.and_then(|p| p.refresh_token.clone())),
        id_token: resp
            .id_token
            .filter(|s| !s.trim().is_empty())
            .or_else(|| previous.and_then(|p| p.id_token.clone())),
        account_id: access_claims
            .account_id
            .or(id_claims.account_id)
            .or_else(|| previous.and_then(|p| p.account_id.clone())),
        email: id_claims
            .email
            .or(access_claims.email)
            .or_else(|| previous.and_then(|p| p.email.clone())),
        plan_type: id_claims
            .plan_type
            .or(access_claims.plan_type)
            .or_else(|| previous.and_then(|p| p.plan_type.clone())),
        expires_at,
        source: source.to_string(),
    }
}

fn oauth_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_default()
}

/// Builds the full OpenAI OAuth PKCE authorization URL.
pub fn build_authorize_url(
    issuer: &str,
    client_id: &str,
    redirect_uri: &str,
    code_challenge: &str,
    state: &str,
) -> Result<String> {
    let base = format!("{}/oauth/authorize", issuer.trim_end_matches('/'));
    let url = url::Url::parse_with_params(
        &base,
        &[
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("scope", CODEX_OAUTH_SCOPE),
            ("code_challenge", code_challenge),
            ("code_challenge_method", "S256"),
            ("state", state),
            ("id_token_add_organizations", "true"),
            ("codex_cli_simplified_flow", "true"),
            ("originator", "minicode"),
        ],
    )
    .map_err(|e| ProviderError::Api {
        status: 400,
        message: format!("Failed to construct OAuth authorization URL: {e}"),
    })?;
    Ok(url.into())
}

/// Exchanges an authorization code + PKCE `code_verifier` at `{issuer}/oauth/token`.
pub async fn exchange_authorization_code(
    client: &reqwest::Client,
    issuer: &str,
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    code_verifier: &str,
    source: &str,
) -> Result<CodexOAuthCredentials> {
    let token_url = format!("{}/oauth/token", issuer.trim_end_matches('/'));
    let resp = client
        .post(&token_url)
        .header("User-Agent", crate::constants::WEB_USER_AGENT)
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("code_verifier", code_verifier),
        ])
        .send()
        .await?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(ProviderError::Api {
            status: status.as_u16(),
            message: format!(
                "OpenAI OAuth token exchange failed ({}): {}",
                status.as_u16(),
                truncate_error_snippet(&body)
            ),
        }
        .into());
    }

    let parsed: OAuthTokenResponse = serde_json::from_str(&body)
        .map_err(|e| ProviderError::StreamDecode(format!("Malformed OAuth token response: {e}")))?;
    Ok(credentials_from_token_response(parsed, None, source))
}

/// Refreshes an expired or soon-to-expire token using `grant_type=refresh_token`.
pub async fn refresh_credentials_http(
    client: &reqwest::Client,
    issuer: &str,
    client_id: &str,
    existing: &CodexOAuthCredentials,
) -> Result<CodexOAuthCredentials> {
    let refresh_token = existing
        .refresh_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ProviderError::Api {
            status: 401,
            message: "ChatGPT OAuth session expired and no refresh_token is available. Run `minicode auth login openai-codex`.".to_string(),
        })?;

    let token_url = format!("{}/oauth/token", issuer.trim_end_matches('/'));
    let resp = client
        .post(&token_url)
        .header("User-Agent", crate::constants::WEB_USER_AGENT)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
        ])
        .send()
        .await?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let hint = if body.contains("refresh_token_reused")
            || status.as_u16() == 400
            || status.as_u16() == 401
        {
            " Re-authenticate with `minicode auth login openai-codex`."
        } else {
            ""
        };
        return Err(ProviderError::Api {
            status: status.as_u16(),
            message: format!(
                "ChatGPT OAuth token refresh failed ({}): {}.{}",
                status.as_u16(),
                truncate_error_snippet(&body),
                hint
            ),
        }
        .into());
    }

    let parsed: OAuthTokenResponse = serde_json::from_str(&body).map_err(|e| {
        ProviderError::StreamDecode(format!("Malformed OAuth refresh response: {e}"))
    })?;
    let source = if existing.source.is_empty() {
        "oauth_refresh"
    } else {
        &existing.source
    };
    Ok(credentials_from_token_response(
        parsed,
        Some(existing),
        source,
    ))
}

/// Resolves a valid short-lived ChatGPT OAuth bearer token, using a process-wide single-flight
/// lock to refresh proactively when within 2 minutes of expiry or when `force_refresh` is true.
pub async fn resolve_valid_codex_token(force_refresh: bool) -> Result<CodexAuthToken> {
    if !force_refresh {
        if let Some(env_tok) = env_codex_override_token() {
            return Ok(env_tok);
        }
    }

    let store_path = codex_auth_store_path();
    let issuer = codex_oauth_issuer();
    let client_id = codex_oauth_client_id();
    let client = oauth_http_client();

    resolve_valid_codex_token_with_store(&store_path, &issuer, &client_id, &client, force_refresh)
        .await
}

/// Testable core for single-flight OAuth token loading & refresh.
pub async fn resolve_valid_codex_token_with_store(
    store_path: &Path,
    issuer: &str,
    client_id: &str,
    client: &reqwest::Client,
    force_refresh: bool,
) -> Result<CodexAuthToken> {
    let now = now_unix_secs();

    if !force_refresh {
        if let Some(creds) = load_credentials_from_path(store_path) {
            if !creds.needs_refresh(now, REFRESH_SKEW_SECS) {
                return Ok(CodexAuthToken {
                    access_token: creds.access_token,
                    account_id: creds.account_id,
                });
            }
        }
    }

    // Serialize refresh so concurrent MiniPub workers never race on rotating refresh tokens.
    let _guard = refresh_lock().lock().await;
    let now_after_lock = now_unix_secs();
    let Some(creds) = load_credentials_from_path(store_path) else {
        if let Some(env_tok) = env_codex_override_token() {
            return Ok(env_tok);
        }
        return Err(ProviderError::Api {
            status: 401,
            message: "ChatGPT / Codex OAuth is not logged in. Run `minicode auth login openai-codex` (or `minicode auth login openai-codex --device-code` over SSH).".to_string(),
        }
        .into());
    };

    if !force_refresh && !creds.needs_refresh(now_after_lock, REFRESH_SKEW_SECS) {
        return Ok(CodexAuthToken {
            access_token: creds.access_token,
            account_id: creds.account_id,
        });
    }

    if creds
        .refresh_token
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
    {
        if !force_refresh && !creds.access_token.trim().is_empty() {
            return Ok(CodexAuthToken {
                access_token: creds.access_token,
                account_id: creds.account_id,
            });
        }
        return Err(ProviderError::Api {
            status: 401,
            message: "ChatGPT OAuth token expired and cannot be refreshed automatically. Run `minicode auth login openai-codex`.".to_string(),
        }
        .into());
    }

    tracing::info!("Refreshing ChatGPT / Codex OAuth access token");
    let refreshed = refresh_credentials_http(client, issuer, client_id, &creds).await?;
    save_credentials_to_path(store_path, &refreshed)?;
    Ok(CodexAuthToken {
        access_token: refreshed.access_token,
        account_id: refreshed.account_id,
    })
}

/// Runs the interactive Browser PKCE OAuth flow listening on `http://127.0.0.1:1455/auth/callback`.
/// Invokes `on_url` with the authorization URL before attempting a best-effort browser launch.
pub async fn login_browser_pkce<F>(open_browser: bool, on_url: F) -> Result<CodexOAuthCredentials>
where
    F: FnOnce(&str),
{
    let issuer = codex_oauth_issuer();
    let client_id = codex_oauth_client_id();
    let (verifier, challenge, state) = generate_pkce_pair();
    let bind_addr = format!("127.0.0.1:{DEFAULT_CODEX_CALLBACK_PORT}");
    let listener = TcpListener::bind(&bind_addr).await.map_err(|e| {
        ProviderError::Api {
            status: 500,
            message: format!(
                "Could not bind local OAuth callback listener on {bind_addr} ({e}). Close any running Codex login or use `minicode auth login openai-codex --device-code`."
            ),
        }
    })?;

    let auth_url = build_authorize_url(
        &issuer,
        &client_id,
        DEFAULT_CODEX_REDIRECT_URI,
        &challenge,
        &state,
    )?;
    on_url(&auth_url);
    if open_browser {
        try_open_browser(&auth_url);
    }

    let code = wait_for_oauth_callback(&listener, &state, BROWSER_CALLBACK_TIMEOUT).await?;
    let client = oauth_http_client();
    let creds = exchange_authorization_code(
        &client,
        &issuer,
        &client_id,
        DEFAULT_CODEX_REDIRECT_URI,
        &code,
        &verifier,
        "oauth_pkce",
    )
    .await?;

    save_credentials_to_path(&codex_auth_store_path(), &creds)?;
    Ok(creds)
}

#[derive(Debug, Deserialize)]
struct DeviceUserCodeResponse {
    device_auth_id: String,
    #[serde(alias = "usercode")]
    user_code: String,
    #[serde(default)]
    interval: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct DevicePollResponse {
    #[serde(default)]
    authorization_code: Option<String>,
    #[serde(default)]
    code_verifier: Option<String>,
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    id_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

/// Runs the headless/SSH-friendly OpenAI Codex Device Code OAuth flow.
/// Invokes `on_prompt(verification_url, user_code)` so the caller can display instructions.
pub async fn login_device_code<F>(on_prompt: F) -> Result<CodexOAuthCredentials>
where
    F: FnOnce(&str, &str),
{
    let issuer = codex_oauth_issuer();
    let client_id = codex_oauth_client_id();
    let client = oauth_http_client();

    let usercode_url = format!("{}/api/accounts/deviceauth/usercode", issuer);
    let resp = client
        .post(&usercode_url)
        .header("User-Agent", crate::constants::WEB_USER_AGENT)
        .json(&serde_json::json!({ "client_id": client_id }))
        .send()
        .await?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(ProviderError::Api {
            status: status.as_u16(),
            message: format!(
                "Failed to initiate ChatGPT device-code login ({}): {}. If your ChatGPT workspace restricts device codes, retry with `minicode auth login openai-codex --browser`.",
                status.as_u16(),
                truncate_error_snippet(&body)
            ),
        }
        .into());
    }

    let device: DeviceUserCodeResponse = serde_json::from_str(&body)
        .map_err(|e| ProviderError::StreamDecode(format!("Malformed device-code response: {e}")))?;

    let verification_url = format!("{}/codex/device", issuer);
    on_prompt(&verification_url, &device.user_code);

    let mut poll_secs: u64 = match &device.interval {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(5),
        Some(serde_json::Value::String(s)) => s.trim().parse::<u64>().unwrap_or(5),
        _ => 5,
    }
    .clamp(3, 30);

    let poll_url = format!("{}/api/accounts/deviceauth/token", issuer);
    let deadline = tokio::time::Instant::now() + DEVICE_FLOW_TIMEOUT;

    loop {
        if tokio::time::Instant::now() >= deadline {
            return Err(ProviderError::Network(format!(
                "ChatGPT device-code login timed out after {} seconds",
                DEVICE_FLOW_TIMEOUT.as_secs()
            ))
            .into());
        }

        tokio::time::sleep(Duration::from_secs(poll_secs)).await;

        let poll_resp = client
            .post(&poll_url)
            .header("User-Agent", crate::constants::WEB_USER_AGENT)
            .json(&serde_json::json!({
                "device_auth_id": device.device_auth_id,
                "user_code": device.user_code,
            }))
            .send()
            .await?;

        let poll_status = poll_resp.status();
        let poll_body = poll_resp.text().await.unwrap_or_default();

        if poll_status.is_success() {
            let parsed: DevicePollResponse = serde_json::from_str(&poll_body).map_err(|e| {
                ProviderError::StreamDecode(format!(
                    "Malformed device-auth completion payload: {e}"
                ))
            })?;

            let creds = match (parsed.authorization_code, parsed.code_verifier) {
                (Some(auth_code), Some(verifier)) => {
                    let device_redirect = format!("{}/deviceauth/callback", issuer);
                    exchange_authorization_code(
                        &client,
                        &issuer,
                        &client_id,
                        &device_redirect,
                        &auth_code,
                        &verifier,
                        "oauth_device",
                    )
                    .await?
                }
                _ => {
                    if let Some(access_token) = parsed.access_token {
                        credentials_from_token_response(
                            OAuthTokenResponse {
                                access_token,
                                refresh_token: parsed.refresh_token,
                                id_token: parsed.id_token,
                                expires_in: parsed.expires_in,
                            },
                            None,
                            "oauth_device",
                        )
                    } else {
                        return Err(ProviderError::StreamDecode(
                            "Device-auth completion returned neither authorization_code nor access_token.".to_string(),
                        )
                        .into());
                    }
                }
            };

            save_credentials_to_path(&codex_auth_store_path(), &creds)?;
            return Ok(creds);
        }

        let code_u16 = poll_status.as_u16();
        let lower = poll_body.to_ascii_lowercase();
        if code_u16 == 403 || code_u16 == 404 || lower.contains("authorization_pending") {
            continue;
        }
        if code_u16 == 429 || lower.contains("slow_down") {
            poll_secs = (poll_secs + 2).min(30);
            continue;
        }
        return Err(ProviderError::Api {
            status: code_u16,
            message: format!(
                "ChatGPT device-code login failed ({code_u16}): {}",
                truncate_error_snippet(&poll_body)
            ),
        }
        .into());
    }
}

/// Waits for a valid `GET /auth/callback?code=...&state=...` request on `listener`.
async fn wait_for_oauth_callback(
    listener: &TcpListener,
    expected_state: &str,
    timeout: Duration,
) -> Result<String> {
    let deadline = tokio::time::Instant::now() + timeout;

    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err(ProviderError::Network(format!(
                "Timed out waiting for ChatGPT browser OAuth callback after {} seconds",
                timeout.as_secs()
            ))
            .into());
        }
        let remaining = deadline - now;

        let accept_res = tokio::time::timeout(remaining, listener.accept()).await;
        let (mut stream, _) = match accept_res {
            Ok(Ok(conn)) => conn,
            Ok(Err(e)) => {
                return Err(ProviderError::Api {
                    status: 500,
                    message: format!("OAuth callback listener failed: {e}"),
                }
                .into());
            }
            Err(_) => {
                return Err(ProviderError::Network(format!(
                    "Timed out waiting for ChatGPT browser OAuth callback after {} seconds",
                    timeout.as_secs()
                ))
                .into());
            }
        };

        let mut buf = [0u8; 8192];
        let n = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => continue,
        };
        let req_text = String::from_utf8_lossy(&buf[..n]);
        let Some(first_line) = req_text.lines().next() else {
            continue;
        };
        let mut parts = first_line.split_whitespace();
        let _method = parts.next();
        let Some(path_and_query) = parts.next() else {
            continue;
        };

        if !path_and_query.starts_with("/auth/callback") {
            let _ = write_http_response(&mut stream, "404 Not Found", "Not found").await;
            continue;
        }

        let dummy_url = format!("http://localhost{path_and_query}");
        let Ok(parsed_url) = url::Url::parse(&dummy_url) else {
            let _ =
                write_http_response(&mut stream, "400 Bad Request", "Invalid callback URL").await;
            continue;
        };

        let mut code_opt: Option<String> = None;
        let mut state_opt: Option<String> = None;
        let mut error_opt: Option<String> = None;
        let mut error_desc_opt: Option<String> = None;

        for (k, v) in parsed_url.query_pairs() {
            match k.as_ref() {
                "code" => code_opt = Some(v.into_owned()),
                "state" => state_opt = Some(v.into_owned()),
                "error" => error_opt = Some(v.into_owned()),
                "error_description" => error_desc_opt = Some(v.into_owned()),
                _ => {}
            }
        }

        if let Some(err) = error_opt {
            let detail = error_desc_opt.unwrap_or_default();
            let html = format!(
                "<!doctype html><html><body style='font-family:sans-serif;padding:2rem'>\
                 <h2>minicode Sign-In Failed</h2><p>{err}: {detail}</p></body></html>"
            );
            let _ = write_http_response(&mut stream, "400 Bad Request", &html).await;
            return Err(ProviderError::Api {
                status: 401,
                message: format!("OpenAI OAuth sign-in declined: {err} {detail}"),
            }
            .into());
        }

        if state_opt.as_deref() != Some(expected_state) {
            let html = "<!doctype html><html><body style='font-family:sans-serif;padding:2rem'>\
                 <h2>OAuth State Mismatch</h2><p>Please restart <code>minicode auth login openai-codex</code>.</p></body></html>";
            let _ = write_http_response(&mut stream, "400 Bad Request", html).await;
            return Err(ProviderError::Api {
                status: 400,
                message: "OAuth CSRF state mismatch on callback.".to_string(),
            }
            .into());
        }

        let Some(code) = code_opt.filter(|c| !c.trim().is_empty()) else {
            let _ =
                write_http_response(&mut stream, "400 Bad Request", "Missing authorization code")
                    .await;
            continue;
        };

        let success_html = "<!doctype html><html><body style='font-family:sans-serif;padding:2.5rem;max-width:520px;margin:auto;text-align:center'>\
            <h2>✔ Signed in to minicode</h2>\
            <p>Your ChatGPT / Codex OAuth session is ready. You may close this browser tab and return to your terminal.</p>\
            </body></html>";
        let _ = write_http_response(&mut stream, "200 OK", success_html).await;
        return Ok(code);
    }
}

async fn write_http_response(
    stream: &mut tokio::net::TcpStream,
    status_line: &str,
    body: &str,
) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await
}

fn try_open_browser(url: &str) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();

    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();

    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn truncate_error_snippet(raw: &str) -> String {
    let compact: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.len() <= 240 {
        compact
    } else {
        let mut end = 240;
        while !compact.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &compact[..end])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_pkce_s256_matches_rfc7636_test_vector() {
        // RFC 7636 Appendix B official test vector:
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(pkce_s256_challenge(verifier), expected);
    }

    #[test]
    fn test_base64url_roundtrip_various_lengths() {
        for input in [
            b"".as_slice(),
            b"a",
            b"ab",
            b"abc",
            b"abcd",
            b"{\"sub\":\"123\",\"email\":\"dev@example.com\"}",
        ] {
            let enc = base64url_encode_nopad(input);
            assert!(!enc.contains('='));
            assert!(!enc.contains('+'));
            assert!(!enc.contains('/'));
            let dec = base64url_decode(&enc).expect("valid base64url");
            assert_eq!(dec, input);
        }
    }

    #[test]
    fn test_decode_jwt_claims_extracts_openai_account_plan_email_and_exp() {
        let header = base64url_encode_nopad(br#"{"alg":"RS256","typ":"JWT"}"#);
        let payload = base64url_encode_nopad(
            br#"{"exp":1893456000,"email":"builder@example.com","https://api.openai.com/auth":{"chatgpt_account_id":"acct_xyz_99","chatgpt_plan_type":"plus"}}"#,
        );
        let fake_jwt = format!("{header}.{payload}.sig");

        let claims = decode_jwt_claims(&fake_jwt);
        assert_eq!(claims.account_id.as_deref(), Some("acct_xyz_99"));
        assert_eq!(claims.plan_type.as_deref(), Some("plus"));
        assert_eq!(claims.email.as_deref(), Some("builder@example.com"));
        assert_eq!(claims.exp, Some(1893456000));
    }

    #[test]
    fn test_atomic_store_save_load_and_clear_roundtrip() {
        let tmp = TempDir::new().unwrap();
        let store = tmp.path().join("auth.json");
        let creds = CodexOAuthCredentials {
            access_token: "tok_access_123".to_string(),
            refresh_token: Some("tok_refresh_456".to_string()),
            id_token: None,
            account_id: Some("acct_001".to_string()),
            email: Some("dev@example.com".to_string()),
            plan_type: Some("pro".to_string()),
            expires_at: 2_000_000_000,
            source: "oauth_pkce".to_string(),
        };

        save_credentials_to_path(&store, &creds).expect("save succeeds");
        let loaded = load_credentials_from_path(&store).expect("loaded");
        assert_eq!(loaded, creds);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&store).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "auth.json must have strict 0600 permissions");
        }

        assert!(clear_credentials_at_path(&store).unwrap());
        assert!(load_credentials_from_path(&store).is_none());
        assert!(!clear_credentials_at_path(&store).unwrap());
    }

    #[test]
    fn test_import_from_codex_cli_nested_tokens_format() {
        let tmp = TempDir::new().unwrap();
        let codex_auth = tmp.path().join("codex_auth.json");
        let minicode_auth = tmp.path().join("minicode_auth.json");

        let header = base64url_encode_nopad(br#"{"alg":"none"}"#);
        let payload = base64url_encode_nopad(
            br#"{"exp":1900000000,"email":"user@codex.test","https://api.openai.com/auth":{"chatgpt_account_id":"acct_codex_7","chatgpt_plan_type":"plus"}}"#,
        );
        let access_jwt = format!("{header}.{payload}.sig");

        let codex_json = serde_json::json!({
            "OPENAI_API_KEY": null,
            "tokens": {
                "access_token": access_jwt,
                "refresh_token": "rt_imported_999",
                "id_token": access_jwt,
                "account_id": "acct_codex_7"
            }
        });
        std::fs::write(
            &codex_auth,
            serde_json::to_string_pretty(&codex_json).unwrap(),
        )
        .unwrap();

        let imported =
            import_from_codex_cli_to(&codex_auth, &minicode_auth).expect("import succeeds");
        assert_eq!(imported.account_id.as_deref(), Some("acct_codex_7"));
        assert_eq!(imported.refresh_token.as_deref(), Some("rt_imported_999"));
        assert_eq!(imported.email.as_deref(), Some("user@codex.test"));
        assert_eq!(imported.plan_type.as_deref(), Some("plus"));
        assert_eq!(imported.source, "codex_import");

        let persisted = load_credentials_from_path(&minicode_auth).expect("persisted");
        assert_eq!(persisted, imported);
    }

    #[tokio::test]
    async fn test_oauth_callback_listener_and_token_refresh_flow() {
        // 1. Test callback listener validates state and extracts code
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = "state_nonce_42";

        let server_task = tokio::spawn(async move {
            wait_for_oauth_callback(&listener, state, Duration::from_secs(5)).await
        });

        let client = reqwest::Client::new();
        // Send a stray favicon request first to ensure listener skips it gracefully
        let fav_resp = client
            .get(format!("http://127.0.0.1:{port}/favicon.ico"))
            .send()
            .await
            .unwrap();
        assert_eq!(fav_resp.status().as_u16(), 404);

        let cb_resp = client
            .get(format!(
                "http://127.0.0.1:{port}/auth/callback?code=auth_code_xyz&state={state}"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(cb_resp.status().as_u16(), 200);
        assert_eq!(server_task.await.unwrap().unwrap(), "auth_code_xyz");

        // 2. Test single-flight refresh against a mock /oauth/token HTTP server
        let mock_issuer = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_port = mock_issuer.local_addr().unwrap().port();
        let mock_task = tokio::spawn(async move {
            let (mut sock, _) = mock_issuer.accept().await.unwrap();
            let mut req_buf = [0u8; 4096];
            let _ = sock.read(&mut req_buf).await;
            let body = r#"{"access_token":"fresh_access_tok","refresh_token":"fresh_rt_tok","expires_in":3600}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        let tmp = TempDir::new().unwrap();
        let store = tmp.path().join("auth.json");
        let expired = CodexOAuthCredentials {
            access_token: "stale_tok".to_string(),
            refresh_token: Some("old_rt_tok".to_string()),
            id_token: None,
            account_id: Some("acct_keep_me".to_string()),
            email: None,
            plan_type: Some("plus".to_string()),
            expires_at: 1000, // long expired
            source: "oauth_pkce".to_string(),
        };
        save_credentials_to_path(&store, &expired).unwrap();

        let issuer_url = format!("http://127.0.0.1:{mock_port}");
        let tok = resolve_valid_codex_token_with_store(
            &store,
            &issuer_url,
            "test_client",
            &client,
            false,
        )
        .await
        .expect("refresh succeeds");
        mock_task.await.unwrap();

        assert_eq!(tok.access_token, "fresh_access_tok");
        assert_eq!(tok.account_id.as_deref(), Some("acct_keep_me"));

        let saved = load_credentials_from_path(&store).unwrap();
        assert_eq!(saved.access_token, "fresh_access_tok");
        assert_eq!(saved.refresh_token.as_deref(), Some("fresh_rt_tok"));
        assert!(saved.expires_at > now_unix_secs() + 3000);
    }
}
