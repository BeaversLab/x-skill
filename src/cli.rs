use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "x-skill",
    about = "Private-first local manager for AI agent skills",
    version
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Install skills from a local path or Git repository
    #[command(visible_alias = "a")]
    Add {
        /// Source to install from (local path, GitHub/GitLab shorthand, or any Git URL)
        source: String,

        /// Install to user-global scope
        #[arg(short, long)]
        global: bool,

        /// Skip interactive prompts
        #[arg(short, long)]
        yes: bool,

        /// List discovered skills in source and exit
        #[arg(short, long)]
        list: bool,

        /// Select all discovered skills and all configured agents
        #[arg(long)]
        all: bool,

        /// Target agent ID(s). Use '*' for all configured agents.
        #[arg(short, long, num_args = 1..)]
        agent: Vec<String>,

        /// Target skill name(s). Use '*' for all discovered skills.
        #[arg(short, long, num_args = 1..)]
        skill: Vec<String>,

        /// Recursively search all subdirectories for SKILL.md
        #[arg(long)]
        full_depth: bool,

        /// Copy files directly instead of creating symlinks
        #[arg(long)]
        copy: bool,
    },

    /// List installed skills
    #[command(visible_alias = "ls")]
    List {
        /// Output as JSON
        #[arg(long)]
        json: bool,

        /// List user-global skills instead of project skills
        #[arg(short, long)]
        global: bool,
    },

    /// Remove installed skills
    #[command(visible_aliases = ["rm", "r"])]
    Remove {
        /// Skill name to remove (interactive selection if omitted)
        skill: Option<String>,

        /// Only remove from a specific agent ID
        #[arg(short, long)]
        agent: Option<String>,

        /// Remove from user-global scope
        #[arg(short, long)]
        global: bool,

        /// Skip confirmation prompt
        #[arg(short, long)]
        yes: bool,
    },

    /// Check installed skills for updates
    Check {
        /// Check user-global skills instead of project skills
        #[arg(short, long)]
        global: bool,
    },

    /// Update outdated skills
    #[command(visible_alias = "upgrade")]
    Update {
        /// Specific skill name to update (updates all outdated skills if omitted)
        skill: Option<String>,

        /// Update user-global skills instead of project skills
        #[arg(short, long)]
        global: bool,
    },

    /// Restore project skills from ./skills-lock.json
    #[command(visible_alias = "i")]
    Install,

    /// Create a new SKILL.md template
    Init {
        /// Skill name (defaults to current directory name)
        name: Option<String>,
    },

    /// View or modify x-skill configuration (language, defaults, private hub URL)
    Config {
        /// Show current configuration as JSON
        #[arg(long)]
        show: bool,

        /// Set UI language (en or zh)
        #[arg(long)]
        lang: Option<String>,

        /// Set default install mode (symlink or copy)
        #[arg(long)]
        mode: Option<String>,

        /// Set private Skill Hub URL (pass empty string "" to clear)
        #[arg(long)]
        hub_url: Option<String>,
    },
}
