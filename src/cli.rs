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
    /// Install skills from a local path, Git repository, or configured Skill Hub (`hub:<slug>`)
    #[command(visible_alias = "a")]
    Add {
        /// Source to install from (local path, Git URL/shorthand, or `hub:<slug>`)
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

    /// Search skills from the configured Skill Hub
    #[command(visible_aliases = ["search", "f", "s"])]
    Find {
        /// Search query (keywords or natural language task description)
        #[arg(num_args = 0..)]
        query: Vec<String>,

        /// Filter by tag slug
        #[arg(short, long)]
        tag: Option<String>,

        /// Filter by security risk level(s), comma-separated (e.g. safe,low)
        #[arg(short, long)]
        risk: Option<String>,

        /// Maximum number of results
        #[arg(short, long, default_value_t = 10)]
        limit: usize,

        /// Output raw JSON response
        #[arg(long)]
        json: bool,
    },

    /// Pack and publish a local skill directory to the configured Skill Hub
    Publish {
        /// Path to the skill directory containing SKILL.md (defaults to current directory)
        path: Option<String>,

        /// Explicit slug to create or update on the Hub
        #[arg(long)]
        slug: Option<String>,

        /// Override display name
        #[arg(long)]
        name: Option<String>,

        /// Hub Admin API key (or set X_SKILL_ADMIN_KEY)
        #[arg(long)]
        admin_key: Option<String>,
    },

    /// Attach or update curated showcase metadata and demo images for a Hub skill
    Curate {
        /// Target skill slug on the Skill Hub
        slug: String,

        /// Path to showcase YAML or JSON file (verified agents, author notes, examples)
        #[arg(long)]
        showcase: Option<String>,

        /// Path to demo/preview image (.png, .jpg, .webp, .gif)
        #[arg(long)]
        image: Option<String>,

        /// Chinese caption for uploaded image
        #[arg(long)]
        caption_zh: Option<String>,

        /// English caption for uploaded image
        #[arg(long)]
        caption_en: Option<String>,

        /// Hub Admin API key (or set X_SKILL_ADMIN_KEY)
        #[arg(long)]
        admin_key: Option<String>,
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

        /// Remove every installed skill in this scope
        #[arg(long, conflicts_with_all = ["skill", "source"])]
        all: bool,

        /// Only remove skills whose recorded source matches this URL, shorthand, or hub slug
        #[arg(long, conflicts_with = "skill")]
        source: Option<String>,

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

    /// View or modify x-skill configuration (language, defaults, Skill Hub URL/token)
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

        /// Set Skill Hub URL (pass empty string "" to clear)
        #[arg(long)]
        hub_url: Option<String>,

        /// Set Skill Hub Bearer token / PAT (pass empty string "" to clear)
        #[arg(long)]
        hub_token: Option<String>,
    },
}
