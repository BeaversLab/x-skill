/// Canonical single-source-of-truth directory for installed skills.
/// Project scope: `<cwd>/.agents/skills`
/// Global scope:  `~/.agents/skills`
pub const STORE_REL_DIR: &str = ".agents/skills";

pub const SKILL_MD: &str = "SKILL.md";
pub const LOCAL_LOCK_FILENAME: &str = "skills-lock.json";
pub const GLOBAL_LOCK_FILENAME: &str = "lock.json";
pub const CONFIG_FILENAME: &str = "config.json";

pub const LOCK_VERSION: u32 = 1;

pub const GIT_TIMEOUT_SECS: u64 = 60;

/// Directories to skip during recursive skill discovery and hashing.
pub const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "dist",
    "build",
    "target",
    "__pycache__",
];

/// Maximum recursion depth for skill discovery.
pub const MAX_DISCOVERY_DEPTH: usize = 5;
