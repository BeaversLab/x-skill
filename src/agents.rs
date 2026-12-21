use crate::config::{expand_tilde, AppConfig};
use crate::types::AgentConfig;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

fn config_home() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| home().join(".config"))
}

fn codex_home() -> PathBuf {
    std::env::var("CODEX_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".codex"))
}

fn claude_home() -> PathBuf {
    std::env::var("CLAUDE_CONFIG_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".claude"))
}

fn openclaw_global_skills_dir(h: &Path) -> PathBuf {
    for name in [".openclaw", ".clawdbot", ".moltbot"] {
        let dir = h.join(name);
        if dir.exists() {
            return dir.join("skills");
        }
    }
    h.join(".openclaw/skills")
}

fn agent(
    id: &str,
    display_name: &str,
    project_dir: &str,
    global_dir: Option<PathBuf>,
    detect_paths: Vec<PathBuf>,
) -> AgentConfig {
    AgentConfig {
        id: id.to_string(),
        display_name: display_name.to_string(),
        project_dir: project_dir.to_string(),
        global_dir,
        detect_paths,
    }
}

/// Build the full data-driven list of supported agents, merging any user-defined
/// custom agents from `AppConfig` (matching IDs override built-ins).
pub fn build_agent_configs(cfg: &AppConfig, project_root: &Path) -> Vec<AgentConfig> {
    let h = home();
    let xdg = config_home();
    let codex = codex_home();
    let claude = claude_home();

    let mut agents = vec![
        agent(
            "amp",
            "Amp",
            ".agents/skills",
            Some(xdg.join("agents/skills")),
            vec![xdg.join("amp")],
        ),
        agent(
            "antigravity",
            "Antigravity",
            ".agent/skills",
            Some(h.join(".gemini/antigravity/skills")),
            vec![h.join(".gemini/antigravity")],
        ),
        agent(
            "augment",
            "Augment",
            ".augment/skills",
            Some(h.join(".augment/skills")),
            vec![h.join(".augment")],
        ),
        agent(
            "claude-code",
            "Claude Code",
            ".claude/skills",
            Some(claude.join("skills")),
            vec![claude.clone()],
        ),
        agent(
            "openclaw",
            "OpenClaw",
            "skills",
            Some(openclaw_global_skills_dir(&h)),
            vec![h.join(".openclaw"), h.join(".clawdbot"), h.join(".moltbot")],
        ),
        agent(
            "cline",
            "Cline",
            ".agents/skills",
            Some(h.join(".agents/skills")),
            vec![h.join(".cline")],
        ),
        agent(
            "codebuddy",
            "CodeBuddy",
            ".codebuddy/skills",
            Some(h.join(".codebuddy/skills")),
            vec![project_root.join(".codebuddy"), h.join(".codebuddy")],
        ),
        agent(
            "codex",
            "Codex",
            ".agents/skills",
            Some(codex.join("skills")),
            vec![codex.clone(), PathBuf::from("/etc/codex")],
        ),
        agent(
            "command-code",
            "Command Code",
            ".commandcode/skills",
            Some(h.join(".commandcode/skills")),
            vec![h.join(".commandcode")],
        ),
        agent(
            "continue",
            "Continue",
            ".continue/skills",
            Some(h.join(".continue/skills")),
            vec![project_root.join(".continue"), h.join(".continue")],
        ),
        agent(
            "cortex",
            "Cortex Code",
            ".cortex/skills",
            Some(h.join(".snowflake/cortex/skills")),
            vec![h.join(".snowflake/cortex")],
        ),
        agent(
            "crush",
            "Crush",
            ".crush/skills",
            Some(h.join(".config/crush/skills")),
            vec![h.join(".config/crush")],
        ),
        agent(
            "cursor",
            "Cursor",
            ".agents/skills",
            Some(h.join(".cursor/skills")),
            vec![h.join(".cursor")],
        ),
        agent(
            "droid",
            "Droid",
            ".factory/skills",
            Some(h.join(".factory/skills")),
            vec![h.join(".factory")],
        ),
        agent(
            "gemini-cli",
            "Gemini CLI",
            ".agents/skills",
            Some(h.join(".gemini/skills")),
            vec![h.join(".gemini")],
        ),
        agent(
            "github-copilot",
            "GitHub Copilot",
            ".agents/skills",
            Some(h.join(".copilot/skills")),
            vec![h.join(".copilot")],
        ),
        agent(
            "goose",
            "Goose",
            ".goose/skills",
            Some(xdg.join("goose/skills")),
            vec![xdg.join("goose")],
        ),
        agent(
            "iflow-cli",
            "iFlow CLI",
            ".iflow/skills",
            Some(h.join(".iflow/skills")),
            vec![h.join(".iflow")],
        ),
        agent(
            "junie",
            "Junie",
            ".junie/skills",
            Some(h.join(".junie/skills")),
            vec![h.join(".junie")],
        ),
        agent(
            "kilo",
            "Kilo Code",
            ".kilocode/skills",
            Some(h.join(".kilocode/skills")),
            vec![h.join(".kilocode")],
        ),
        agent(
            "kimi-cli",
            "Kimi Code CLI",
            ".agents/skills",
            Some(h.join(".config/agents/skills")),
            vec![h.join(".kimi")],
        ),
        agent(
            "kiro-cli",
            "Kiro CLI",
            ".kiro/skills",
            Some(h.join(".kiro/skills")),
            vec![h.join(".kiro")],
        ),
        agent(
            "kode",
            "Kode",
            ".kode/skills",
            Some(h.join(".kode/skills")),
            vec![h.join(".kode")],
        ),
        agent(
            "mcpjam",
            "MCPJam",
            ".mcpjam/skills",
            Some(h.join(".mcpjam/skills")),
            vec![h.join(".mcpjam")],
        ),
        agent(
            "mistral-vibe",
            "Mistral Vibe",
            ".vibe/skills",
            Some(h.join(".vibe/skills")),
            vec![h.join(".vibe")],
        ),
        agent(
            "mux",
            "Mux",
            ".mux/skills",
            Some(h.join(".mux/skills")),
            vec![h.join(".mux")],
        ),
        agent(
            "neovate",
            "Neovate",
            ".neovate/skills",
            Some(h.join(".neovate/skills")),
            vec![h.join(".neovate")],
        ),
        agent(
            "opencode",
            "OpenCode",
            ".agents/skills",
            Some(xdg.join("opencode/skills")),
            vec![xdg.join("opencode")],
        ),
        agent(
            "openhands",
            "OpenHands",
            ".openhands/skills",
            Some(h.join(".openhands/skills")),
            vec![h.join(".openhands")],
        ),
        agent(
            "pi",
            "Pi",
            ".pi/skills",
            Some(h.join(".pi/agent/skills")),
            vec![h.join(".pi/agent")],
        ),
        agent(
            "qoder",
            "Qoder",
            ".qoder/skills",
            Some(h.join(".qoder/skills")),
            vec![h.join(".qoder")],
        ),
        agent(
            "qwen-code",
            "Qwen Code",
            ".qwen/skills",
            Some(h.join(".qwen/skills")),
            vec![h.join(".qwen")],
        ),
        agent(
            "replit",
            "Replit",
            ".agents/skills",
            Some(xdg.join("agents/skills")),
            vec![project_root.join(".replit")],
        ),
        agent(
            "roo",
            "Roo Code",
            ".roo/skills",
            Some(h.join(".roo/skills")),
            vec![h.join(".roo")],
        ),
        agent(
            "trae",
            "Trae",
            ".trae/skills",
            Some(h.join(".trae/skills")),
            vec![h.join(".trae")],
        ),
        agent(
            "trae-cn",
            "Trae CN",
            ".trae/skills",
            Some(h.join(".trae-cn/skills")),
            vec![h.join(".trae-cn")],
        ),
        agent(
            "warp",
            "Warp",
            ".agents/skills",
            Some(h.join(".agents/skills")),
            vec![h.join(".warp")],
        ),
        agent(
            "windsurf",
            "Windsurf",
            ".windsurf/skills",
            Some(h.join(".codeium/windsurf/skills")),
            vec![h.join(".codeium/windsurf")],
        ),
        agent(
            "zencoder",
            "Zencoder",
            ".zencoder/skills",
            Some(h.join(".zencoder/skills")),
            vec![h.join(".zencoder")],
        ),
        agent(
            "pochi",
            "Pochi",
            ".pochi/skills",
            Some(h.join(".pochi/skills")),
            vec![h.join(".pochi")],
        ),
        agent(
            "adal",
            "AdaL",
            ".adal/skills",
            Some(h.join(".adal/skills")),
            vec![h.join(".adal")],
        ),
    ];

    // Merge user/enterprise custom agents (override by id if already exists)
    for custom in &cfg.custom_agents {
        let converted = AgentConfig {
            id: custom.id.clone(),
            display_name: custom.display_name.clone(),
            project_dir: custom.project_dir.clone(),
            global_dir: custom.global_dir.as_deref().map(expand_tilde),
            detect_paths: custom
                .detect_paths
                .iter()
                .map(|p| expand_tilde(p))
                .collect(),
        };
        if let Some(existing) = agents.iter_mut().find(|a| a.id == converted.id) {
            *existing = converted;
        } else {
            agents.push(converted);
        }
    }

    agents
}

pub fn detect_installed_agents(configs: &[AgentConfig]) -> Vec<&AgentConfig> {
    configs.iter().filter(|c| c.is_installed()).collect()
}

pub fn find_agent<'a>(configs: &'a [AgentConfig], id: &str) -> Option<&'a AgentConfig> {
    configs.iter().find(|c| c.id.eq_ignore_ascii_case(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CustomAgentConfig;

    #[test]
    fn test_builds_builtin_agents() {
        let configs = build_agent_configs(&AppConfig::default(), Path::new("."));
        assert_eq!(configs.len(), 41);
        assert!(find_agent(&configs, "claude-code").is_some());
        assert!(find_agent(&configs, "cursor").is_some());
        assert!(find_agent(&configs, "codex").is_some());
    }

    #[test]
    fn test_custom_agent_merge_and_override() {
        let cfg = AppConfig {
            custom_agents: vec![
                CustomAgentConfig {
                    id: "my-corp-ai".into(),
                    display_name: "Corp AI".into(),
                    project_dir: ".corp-ai/skills".into(),
                    global_dir: Some("~/.corp-ai/skills".into()),
                    detect_paths: vec![],
                },
                CustomAgentConfig {
                    id: "cursor".into(),
                    display_name: "Cursor Custom".into(),
                    project_dir: ".cursor-custom/skills".into(),
                    global_dir: None,
                    detect_paths: vec![],
                },
            ],
            ..Default::default()
        };

        let configs = build_agent_configs(&cfg, Path::new("."));
        assert_eq!(configs.len(), 42);
        let corp = find_agent(&configs, "my-corp-ai").unwrap();
        assert_eq!(corp.project_dir, ".corp-ai/skills");
        let cursor = find_agent(&configs, "cursor").unwrap();
        assert_eq!(cursor.display_name, "Cursor Custom");
        assert_eq!(cursor.project_dir, ".cursor-custom/skills");
    }
}
