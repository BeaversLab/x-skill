use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

/// Installation scope: current project or user-global.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Project,
    Global,
}

/// How a skill is placed into an agent's directory when it differs from the canonical store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallMode {
    #[default]
    Symlink,
    Copy,
}

/// Supported source kinds for private-first local, Git, and Skill Hub management.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceType {
    Local,
    Github,
    Gitlab,
    #[default]
    Git,
    Hub,
    HubCollection,
}

/// Result of parsing a user-supplied source string.
#[derive(Debug, Clone, Default)]
pub struct ParsedSource {
    pub source_type: SourceType,
    /// Canonical git clone URL or canonical local path string.
    pub url: String,
    pub local_path: Option<PathBuf>,
    pub ref_branch: Option<String>,
    pub subpath: Option<String>,
    pub skill_filter: Option<String>,
}

/// Data-driven configuration for one AI coding agent.
#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub id: String,
    pub display_name: String,
    /// Relative directory under project root (e.g. ".claude/skills").
    pub project_dir: String,
    /// Absolute global skills directory.
    pub global_dir: Option<PathBuf>,
    /// Paths whose existence indicates this agent is installed on the machine.
    pub detect_paths: Vec<PathBuf>,
}

impl AgentConfig {
    pub fn is_installed(&self) -> bool {
        self.detect_paths.iter().any(|p| p.exists())
    }

    pub fn skills_dir(&self, scope: Scope, project_root: &std::path::Path) -> Option<PathBuf> {
        match scope {
            Scope::Project => Some(project_root.join(&self.project_dir)),
            Scope::Global => self.global_dir.clone(),
        }
    }
}

/// A discovered skill package on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<HashMap<String, serde_json::Value>>,
    /// Relative file paths inside the skill directory (for inspection & future Hub analysis).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// Result of installing a single skill into one agent target.
#[derive(Debug, Clone)]
pub struct InstallResult {
    pub success: bool,
    pub path: PathBuf,
    pub mode: InstallMode,
    pub direct_store: bool,
    pub symlink_fallback: bool,
    pub error: Option<String>,
}

/// Unified lock entry shared by both project (`./skills-lock.json`) and global (`~/.x-skill/lock.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockEntry {
    /// Original user-provided source string (or normalized shorthand/URL).
    pub source: String,
    pub source_type: SourceType,
    /// Canonical git clone URL or absolute local path.
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
    /// Original skill name from SKILL.md frontmatter (used to re-select on update/install).
    pub skill_name: String,
    /// Git commit SHA at install/update time (for Git sources).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Deterministic SHA-256 hash of the skill directory contents.
    pub content_hash: String,
    /// Agent IDs this skill is installed into.
    pub agents: Vec<String>,
    pub mode: InstallMode,
    pub installed_at: String,
    pub updated_at: String,
}

/// Unified lock file format (sorted by sanitized skill key).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockFile {
    pub version: u32,
    pub skills: BTreeMap<String, LockEntry>,
}

/// Options for the `add` command.
#[derive(Debug, Clone, Default)]
pub struct AddOptions {
    pub global: bool,
    pub yes: bool,
    pub list_only: bool,
    pub all: bool,
    pub agents: Vec<String>,
    pub skills: Vec<String>,
    pub full_depth: bool,
    pub copy: bool,
}

/// Options for skill discovery.
#[derive(Debug, Clone, Default)]
pub struct DiscoverOptions {
    pub include_internal: bool,
    pub full_depth: bool,
}
