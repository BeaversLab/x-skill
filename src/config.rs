use crate::constants::CONFIG_FILENAME;
use crate::types::InstallMode;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// User-defined agent path entry inside `config.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomAgentConfig {
    pub id: String,
    pub display_name: String,
    pub project_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detect_paths: Vec<String>,
}

/// Persistent user/enterprise configuration (`~/.x-skill/config.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_mode: Option<InstallMode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub default_agents: Vec<String>,
    /// Self-hosted or public Skill Hub URL (e.g. x-skill-site).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_url: Option<String>,
    /// Optional Personal Access Token for authenticated Skill Hub access (enterprise SSO / user mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_token: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_agents: Vec<CustomAgentConfig>,
}

/// Root configuration/state directory for x-skill.
/// Override with `X_SKILL_HOME` for testing or enterprise environments.
pub fn config_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("X_SKILL_HOME") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".x-skill")
}

pub fn config_path() -> PathBuf {
    config_dir().join(CONFIG_FILENAME)
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    let Ok(content) = std::fs::read_to_string(&path) else {
        return AppConfig::default();
    };
    serde_json::from_str(&content).unwrap_or_default()
}

pub fn save_config(cfg: &AppConfig) -> anyhow::Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = serde_json::to_string_pretty(cfg)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, format!("{content}\n"))?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Resolve UI language without ever prompting or blocking CLI startup.
/// Priority: `X_SKILL_LANG` > `config.language` > system locale (`LC_ALL`/`LC_MESSAGES`/`LANG`) > `"en"`.
pub fn resolve_language(cfg: &AppConfig) -> &'static str {
    if let Ok(env_lang) = std::env::var("X_SKILL_LANG") {
        if let Some(normalized) = normalize_lang(&env_lang) {
            return normalized;
        }
    }

    if let Some(ref cfg_lang) = cfg.language {
        if let Some(normalized) = normalize_lang(cfg_lang) {
            return normalized;
        }
    }

    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            if let Some(normalized) = normalize_lang(&val) {
                return normalized;
            }
        }
    }

    "en"
}

pub fn normalize_lang(raw: &str) -> Option<&'static str> {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if lower.starts_with("zh") {
        Some("zh")
    } else if lower.starts_with("en") {
        Some("en")
    } else {
        None
    }
}

/// Resolve configured Hub URL (`X_SKILL_HUB_URL` env var overrides `config.json`).
pub fn resolve_hub_url(cfg: &AppConfig) -> Option<String> {
    if let Ok(env_url) = std::env::var("X_SKILL_HUB_URL") {
        let trimmed = env_url.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    cfg.hub_url
        .as_deref()
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Resolve optional Hub Bearer token (`X_SKILL_HUB_TOKEN` env var overrides `config.json`).
pub fn resolve_hub_token(cfg: &AppConfig) -> Option<String> {
    if let Ok(env_tok) = std::env::var("X_SKILL_HUB_TOKEN") {
        let trimmed = env_tok.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    cfg.hub_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Expand leading `~/` in user-configured paths.
pub fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_lang() {
        assert_eq!(normalize_lang("zh"), Some("zh"));
        assert_eq!(normalize_lang("zh_CN.UTF-8"), Some("zh"));
        assert_eq!(normalize_lang("en_US.UTF-8"), Some("en"));
        assert_eq!(normalize_lang("en"), Some("en"));
        assert_eq!(normalize_lang("fr_FR"), None);
        assert_eq!(normalize_lang(""), None);
    }

    #[test]
    fn test_app_config_roundtrip() {
        let cfg = AppConfig {
            language: Some("zh".into()),
            default_mode: Some(InstallMode::Symlink),
            default_agents: vec!["claude-code".into(), "cursor".into()],
            hub_url: Some("https://skills.internal.corp".into()),
            hub_token: Some("pat_test_123".into()),
            custom_agents: vec![CustomAgentConfig {
                id: "corp-agent".into(),
                display_name: "Corp Agent".into(),
                project_dir: ".corp/skills".into(),
                global_dir: Some("~/.corp/skills".into()),
                detect_paths: vec!["~/.corp".into()],
            }],
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let decoded: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.language.as_deref(), Some("zh"));
        assert_eq!(decoded.default_mode, Some(InstallMode::Symlink));
        assert_eq!(decoded.custom_agents.len(), 1);
        assert_eq!(
            decoded.hub_url.as_deref(),
            Some("https://skills.internal.corp")
        );
    }
}
