mod agents;
mod cli;
mod commands;
mod config;
mod constants;
mod error;
mod frontmatter;
mod git;
mod hub;
mod i18n;
mod installer;
mod lock;
mod output;
mod prompts;
mod skills;
mod source_parser;
mod types;

use clap::Parser;
use cli::{Cli, Commands};
use types::Scope;

fn main() -> anyhow::Result<()> {
    let app_cfg = config::load_config();
    i18n::set_lang(config::resolve_language(&app_cfg));

    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Add {
            source,
            global,
            yes,
            list,
            all,
            agent,
            skill,
            full_depth,
            copy,
        }) => {
            let opts = types::AddOptions {
                global,
                yes,
                list_only: list,
                all,
                agents: agent,
                skills: skill,
                full_depth,
                copy,
            };
            commands::add::run(&source, &opts, &app_cfg)?;
        }
        Some(Commands::Find {
            query,
            tag,
            risk,
            limit,
            json,
        }) => {
            let joined = query.join(" ");
            let q = if joined.trim().is_empty() {
                None
            } else {
                Some(joined.as_str())
            };
            commands::find::run(q, tag.as_deref(), risk.as_deref(), limit, json, &app_cfg)?;
        }
        Some(Commands::Publish {
            path,
            slug,
            name,
            admin_key,
        }) => {
            commands::publish::run(
                path.as_deref(),
                slug.as_deref(),
                name.as_deref(),
                admin_key.as_deref(),
                &app_cfg,
            )?;
        }
        Some(Commands::Curate {
            slug,
            showcase,
            image,
            caption_zh,
            caption_en,
            admin_key,
        }) => {
            commands::curate::run(
                &slug,
                showcase.as_deref(),
                image.as_deref(),
                caption_zh.as_deref(),
                caption_en.as_deref(),
                admin_key.as_deref(),
                &app_cfg,
            )?;
        }
        Some(Commands::List { json, global }) => {
            let scope = if global {
                Scope::Global
            } else {
                Scope::Project
            };
            commands::list::run(json, scope, &app_cfg)?;
        }
        Some(Commands::Remove {
            skill,
            agent,
            all,
            source,
            global,
            yes,
        }) => {
            let scope = if global {
                Scope::Global
            } else {
                Scope::Project
            };
            commands::remove::run(
                skill.as_deref(),
                agent.as_deref(),
                all,
                source.as_deref(),
                scope,
                yes,
                &app_cfg,
            )?;
        }
        Some(Commands::Check { global }) => {
            let scope = if global {
                Scope::Global
            } else {
                Scope::Project
            };
            commands::check::run(scope, &app_cfg)?;
        }
        Some(Commands::Update { skill, global }) => {
            let scope = if global {
                Scope::Global
            } else {
                Scope::Project
            };
            commands::update::run(skill.as_deref(), scope, &app_cfg)?;
        }
        Some(Commands::Install) => {
            commands::install::run(&app_cfg)?;
        }
        Some(Commands::Init { name }) => {
            commands::init::run(name.as_deref())?;
        }
        Some(Commands::Config {
            show,
            lang,
            mode,
            hub_url,
            hub_token,
        }) => {
            commands::config::run(
                show,
                lang.as_deref(),
                mode.as_deref(),
                hub_url.as_deref(),
                hub_token.as_deref(),
            )?;
        }
        None => {
            output::show_banner();
        }
    }

    Ok(())
}
