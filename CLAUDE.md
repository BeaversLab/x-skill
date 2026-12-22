# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

`x-skill` is a private-first, local-first Rust CLI manager for AI coding agent skills (`SKILL.md` directories).
- **Step 1 (current)**: Zero-telemetry, synchronous, pure-Rust CLI using the system `git` CLI and local filesystem to install, list, check, update, restore, and remove skills across project and global scopes.
- **Step 2 (planned)**: Optional integration with a self-hosted private Skill Hub (`x-skill-site`) configured via `hub_url` in `~/.x-skill/config.json`.

## Build and Verification Commands

```bash
cargo build
cargo build --release
cargo test
cargo fmt --check
cargo clippy -- -D warnings
```

## Architecture

| Module | Purpose |
|--------|---------|
| `main.rs` | Sync entry point, loads `AppConfig` & locale before `Cli::parse()` |
| `cli.rs` | Clap CLI definition (`add`, `list`, `remove`, `check`, `update`, `install`, `init`, `config`) |
| `config.rs` | `~/.x-skill/config.json` (`X_SKILL_HOME` override), locale resolution (`X_SKILL_LANG` > config > system locale), `custom_agents`, reserved `hub_url` |
| `i18n.rs` | Dynamic lock-free en/zh lookup backed by `locales/{en,zh}.yaml` |
| `types.rs` | Core domain models (`Scope`, `InstallMode`, `SourceType`, `AgentConfig`, `Skill`, `LockFile`, `LockEntry`) |
| `agents.rs` | Data-driven built-in agent table (41 agents) merged with user `custom_agents` |
| `source_parser.rs` | Parses local paths, GitHub/GitLab shorthand & tree URLs, self-hosted GitLab, SSH, and generic Git URLs |
| `git.rs` | System `git` CLI wrapper with timeout, RAII `ClonedRepo` (`TempDir`), `rev-parse HEAD`, and `git ls-remote` |
| `hub.rs` | Sync `ureq` + `.tar.gz` client for self-hosted/public `x-skill-site` Hub (`search`, `get_skill`, `download_package` with SHA-256 verification, `publish_package`, optional `Bearer` token) |
| `frontmatter.rs` | LF/CRLF-safe YAML frontmatter parser for `SKILL.md` |
| `skills.rs` | Skill discovery, relative file inventory, and deterministic SHA-256 content hashing |
| `installer.rs` | Unified Canonical Store (`.agents/skills`) + Target distribution (relative project symlinks, absolute global symlinks, safe symlink/dir removal) |
| `lock.rs` | Symmetric project (`./skills-lock.json`) and global (`~/.x-skill/lock.json`) lock file persistence |
| `commands/` | Individual CLI subcommands (`add`, `list`, `remove`, `check`, `update`, `install`, `init`, `config`) |

## Key Invariants

- **No silent external calls**: `x-skill` must never send telemetry or hit third-party SaaS endpoints by default.
- **No startup prompts**: Language resolution never blocks `--help`, `--version`, `--json`, or scripts.
- **Scope isolation**: Project installs write only `./skills-lock.json`; global installs write only `~/.x-skill/lock.json`.
- **Store vs Target rule**: If an agent's resolved skills dir equals the canonical store dir for that scope, copy directly; never create self-referential symlinks.
- **Safe removal**: Always use `installer::remove_path_safely` (checks `symlink_metadata`) so symlinks and broken symlinks are unlinked without touching target directories.
