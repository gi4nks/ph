use owo_colors::OwoColorize;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PhConfig {
    #[serde(default = "default_endpoint")]
    pub endpoint: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default)]
    pub embed_model: Option<String>,
    #[serde(
        default,
        alias = "api_key",
        skip_serializing,
        deserialize_with = "deserialize_legacy_secret"
    )]
    pub api_key: Option<String>,
    #[serde(default)]
    pub db_path: Option<String>,
    #[serde(default)]
    pub sapiens_enabled: bool,
    #[serde(default)]
    pub sapiens_url: Option<String>,
    #[serde(default)]
    pub sapiens_scope: Option<String>,
    #[serde(
        default,
        alias = "sapiens_token",
        skip_serializing,
        deserialize_with = "deserialize_legacy_secret"
    )]
    pub sapiens_token: Option<String>,
    #[serde(default = "default_true")]
    pub sapiens_auto_sync: bool,
    #[serde(default = "default_true")]
    pub redact_secrets: bool,
}

fn default_endpoint() -> String {
    "http://localhost:11434/v1".to_string()
}

fn default_model() -> String {
    "qwen3.5:9b-mlx".to_string()
}

fn default_true() -> bool {
    true
}

fn legacy_secret_warning() -> &'static str {
    "Warning: api_key/sapiens_token in config.json are deprecated and will not be saved again; set PH_API_KEY / PH_SAPIENS_TOKEN in your environment instead."
}

fn deserialize_legacy_secret<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = Option::<String>::deserialize(deserializer)?;
    if val.as_ref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
        eprintln!("{}", legacy_secret_warning().yellow());
    }
    Ok(val)
}

impl Default for PhConfig {
    fn default() -> Self {
        Self {
            endpoint: default_endpoint(),
            model: default_model(),
            embed_model: None,
            api_key: None,
            db_path: None,
            sapiens_enabled: false,
            sapiens_url: None,
            sapiens_scope: None,
            sapiens_token: None,
            sapiens_auto_sync: true,
            redact_secrets: true,
        }
    }
}

pub fn ph_home_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("PH_HOME") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".ph");
    }
    PathBuf::from(".ph")
}

pub fn resolve_db_path(cfg: &PhConfig, home: &Path) -> PathBuf {
    if let Ok(env_db) = std::env::var("PH_DB") {
        if !env_db.trim().is_empty() {
            return PathBuf::from(env_db);
        }
    }
    if let Some(p) = &cfg.db_path {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    home.join("ph.redb")
}

pub fn load_config_from(dir: &Path) -> PhConfig {
    let path = dir.join("config.json");
    if !path.exists() {
        return PhConfig::default();
    }
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str::<PhConfig>(&raw).unwrap_or_default(),
        Err(_) => PhConfig::default(),
    }
}

pub fn save_config_to(dir: &Path, cfg: &PhConfig) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create config dir: {}", e))?;
    let path = dir.join("config.json");
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {}", e))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn resolve_endpoint(cfg: &PhConfig) -> String {
    let ep = cfg.endpoint.trim();
    if ep.is_empty() {
        default_endpoint()
    } else {
        ep.trim_end_matches('/').to_string()
    }
}

pub fn resolve_sapiens_url(cfg: &PhConfig) -> Option<String> {
    if !cfg.sapiens_enabled {
        return None;
    }
    std::env::var("PH_SAPIENS_URL")
        .ok()
        .or_else(|| std::env::var("SAPIENS_URL").ok())
        .or_else(|| cfg.sapiens_url.clone())
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
}

pub fn resolve_sapiens_token(cfg: &PhConfig) -> Option<String> {
    std::env::var("PH_SAPIENS_TOKEN")
        .ok()
        .or_else(|| std::env::var("SAPIENS_TOKEN").ok())
        .or_else(|| cfg.sapiens_token.clone())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Deterministic precedence for the redaction toggle:
/// `PH_REDACT_SECRETS` env var > `PhConfig::redact_secrets` (default `true`).
/// Recognized values (trimmed, case-insensitive): `1`/`true`/`yes`/`on`
/// enable redaction, `0`/`false`/`no`/`off` disable it; empty or
/// unrecognized values fall back to the config value.
pub fn resolve_redact_secrets(cfg: &PhConfig) -> bool {
    resolve_redact_secrets_with_env(cfg, std::env::var("PH_REDACT_SECRETS").ok())
}

/// Env-injected variant of [`resolve_redact_secrets`] for deterministic tests.
pub fn resolve_redact_secrets_with_env(cfg: &PhConfig, env_val: Option<String>) -> bool {
    match env_val.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => parse_redact_override(v).unwrap_or(cfg.redact_secrets),
        None => cfg.redact_secrets,
    }
}

fn parse_redact_override(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

pub fn resolve_sapiens_scope(cfg: &PhConfig) -> String {
    std::env::var("PH_SAPIENS_SCOPE")
        .ok()
        .or_else(|| cfg.sapiens_scope.clone())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "personal".to_string())
}

fn hex_digit(nibble: u8) -> char {
    if nibble < 10 {
        (b'0' + nibble) as char
    } else {
        (b'A' + nibble - 10) as char
    }
}

/// Encode every byte outside the RFC 3986 unreserved set as `%XX`.
/// Strict encoding keeps spaces, slashes, `&`, `?`, `#` and commas from
/// changing URL structure, with no external dependency.
fn percent_encode_unreserved(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            encoded.push(b as char);
        } else {
            encoded.push('%');
            encoded.push(hex_digit(b >> 4));
            encoded.push(hex_digit(b & 0x0f));
        }
    }
    encoded
}

pub fn percent_encode_query_component(input: &str) -> String {
    percent_encode_unreserved(input)
}

pub fn percent_encode_path_segment(input: &str) -> String {
    percent_encode_unreserved(input)
}

pub fn join_url(base: &str, path: &str) -> String {
    let suffix = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{}", path)
    };
    format!("{}{}", base.trim_end_matches('/'), suffix)
}

pub fn print_version(cfg: &PhConfig, home: &Path) {
    let db_path = resolve_db_path(cfg, home);
    let sapiens_badge = if !cfg.sapiens_enabled {
        "sapiens:off".dimmed().to_string()
    } else if let Some(url) = resolve_sapiens_url(cfg) {
        format!("sapiens:{}", url).green().to_string()
    } else {
        "sapiens:on(no-url)".yellow().to_string()
    };
    println!(
        "{} {}  {}  {}  {}",
        "ph".cyan().bold(),
        format!("v{}", env!("CARGO_PKG_VERSION")).dimmed(),
        format!("{} @ {}", cfg.model, resolve_endpoint(cfg))
            .bright_white()
            .bold(),
        format!("db:{}", db_path.display()).dimmed(),
        sapiens_badge
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn loads_defaults_and_persists_config() {
        let tmp = tempdir().unwrap();
        let mut cfg = load_config_from(tmp.path());
        assert_eq!(cfg.endpoint, "http://localhost:11434/v1");
        assert!(cfg.redact_secrets);

        cfg.endpoint = "http://localhost:8000/v1".into();
        cfg.sapiens_enabled = true;
        cfg.sapiens_url = Some("http://localhost:8787".into());
        save_config_to(tmp.path(), &cfg).unwrap();

        let reloaded = load_config_from(tmp.path());
        assert_eq!(reloaded, cfg);
        assert_eq!(
            resolve_sapiens_url(&reloaded).as_deref(),
            Some("http://localhost:8787")
        );

        cfg.sapiens_enabled = false;
        assert_eq!(resolve_sapiens_url(&cfg), None);
    }

    #[test]
    fn resolves_endpoint_and_custom_db_path() {
        let tmp = tempdir().unwrap();
        let mut cfg = PhConfig {
            endpoint: "http://localhost:8000/v1/".into(),
            ..Default::default()
        };
        assert_eq!(resolve_endpoint(&cfg), "http://localhost:8000/v1");
        assert_eq!(
            resolve_db_path(&cfg, tmp.path()),
            tmp.path().join("ph.redb")
        );

        cfg.db_path = Some("/tmp/custom-ph.redb".into());
        assert_eq!(
            resolve_db_path(&cfg, tmp.path()),
            PathBuf::from("/tmp/custom-ph.redb")
        );
    }

    #[test]
    fn never_serializes_secrets_and_loads_legacy_config() {
        let tmp = tempdir().unwrap();
        let legacy = r#"{
            "endpoint": "http://localhost:8000/v1",
            "apiKey": "legacy-api-key",
            "sapiensToken": "legacy-sapiens-token",
            "sapiensEnabled": true
        }"#;
        let path = tmp.path().join("config.json");
        fs::write(&path, legacy).unwrap();

        let cfg = load_config_from(tmp.path());
        assert_eq!(cfg.api_key.as_deref(), Some("legacy-api-key"));
        assert_eq!(cfg.sapiens_token.as_deref(), Some("legacy-sapiens-token"));
        assert!(legacy_secret_warning().contains("PH_API_KEY"));
        assert!(legacy_secret_warning().contains("PH_SAPIENS_TOKEN"));

        let snake: PhConfig =
            serde_json::from_str(r#"{"api_key":"snake-key","sapiens_token":"snake-token"}"#)
                .unwrap();
        assert_eq!(snake.api_key.as_deref(), Some("snake-key"));
        assert_eq!(snake.sapiens_token.as_deref(), Some("snake-token"));

        save_config_to(tmp.path(), &cfg).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("legacy-api-key"));
        assert!(!raw.contains("legacy-sapiens-token"));
        assert!(!raw.contains("api_key"));
        assert!(!raw.contains("sapiens_token"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let reloaded = load_config_from(tmp.path());
        assert_eq!(reloaded.api_key, None);
        assert_eq!(reloaded.sapiens_token, None);
        assert_eq!(reloaded.endpoint, "http://localhost:8000/v1");
    }

    #[test]
    fn percent_encodes_query_components_and_path_segments() {
        assert_eq!(
            percent_encode_query_component("work & life/team"),
            "work%20%26%20life%2Fteam"
        );
        assert_eq!(
            percent_encode_path_segment("identity/full name&alias"),
            "identity%2Ffull%20name%26alias"
        );
        assert_eq!(
            percent_encode_query_component("a,b?c#d=+~._-"),
            "a%2Cb%3Fc%23d%3D%2B~._-"
        );
        assert_eq!(
            percent_encode_path_segment("identity.full_name"),
            "identity.full_name"
        );
        assert_eq!(percent_encode_query_component("café"), "caf%C3%A9");
    }

    #[test]
    fn ph_redact_secrets_env_override_has_deterministic_precedence() {
        let mut cfg = PhConfig::default();
        // No env value: config decides (default on).
        assert!(resolve_redact_secrets_with_env(&cfg, None));
        cfg.redact_secrets = false;
        assert!(!resolve_redact_secrets_with_env(&cfg, None));

        // Env value wins over config in both directions.
        assert!(resolve_redact_secrets_with_env(&cfg, Some("true".into())));
        assert!(resolve_redact_secrets_with_env(&cfg, Some("1".into())));
        assert!(resolve_redact_secrets_with_env(&cfg, Some(" ON ".into())));
        cfg.redact_secrets = true;
        assert!(!resolve_redact_secrets_with_env(&cfg, Some("false".into())));
        assert!(!resolve_redact_secrets_with_env(&cfg, Some("0".into())));
        assert!(!resolve_redact_secrets_with_env(&cfg, Some("Off".into())));

        // Empty or unrecognized env values fall back to the config value.
        assert!(resolve_redact_secrets_with_env(&cfg, Some("".into())));
        assert!(resolve_redact_secrets_with_env(&cfg, Some("  ".into())));
        assert!(resolve_redact_secrets_with_env(&cfg, Some("maybe".into())));
        cfg.redact_secrets = false;
        assert!(!resolve_redact_secrets_with_env(&cfg, Some("maybe".into())));
    }

    #[test]
    fn joins_sapiens_base_and_path_without_duplicate_slashes() {
        assert_eq!(
            join_url(
                "http://localhost:8787/",
                "/v1/facts/canonical?scope=personal"
            ),
            "http://localhost:8787/v1/facts/canonical?scope=personal"
        );
        assert_eq!(
            join_url("http://localhost:8787///", "v1/live"),
            "http://localhost:8787/v1/live"
        );
        assert_eq!(
            join_url("http://localhost:8787/api", "/live"),
            "http://localhost:8787/api/live"
        );
    }
}
