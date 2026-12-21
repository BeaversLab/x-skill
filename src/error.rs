use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum XSkillError {
    #[error("git CLI is not installed or not in PATH; please install git to use remote sources")]
    GitNotFound,

    #[error("git command failed: {message}")]
    GitFailed { message: String },

    #[error("git command timed out after {secs}s")]
    GitTimeout { secs: u64 },

    #[error("path traversal detected in: {0}")]
    PathTraversal(String),

    #[error("invalid source: {0}")]
    InvalidSource(String),

    #[error("local path does not exist: {}", .0.display())]
    LocalPathNotFound(PathBuf),

    #[error("skill not found: {0}")]
    SkillNotFound(String),

    #[error("agent not found: {0}")]
    AgentNotFound(String),

    #[error("installation failed for {skill} -> {agent}: {reason}")]
    InstallFailed {
        skill: String,
        agent: String,
        reason: String,
    },
}
