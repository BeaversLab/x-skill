use crate::agents::build_agent_configs;
use crate::commands::update::reinstall_entry;
use crate::config::AppConfig;
use crate::error::XSkillError;
use crate::git;
use crate::hub::HubClient;
use crate::installer::sanitize_name;
use crate::lock;
use crate::output;
use crate::skills;
use crate::t;
use crate::types::{DiscoverOptions, Scope, SourceType};
use console::style;
use std::collections::BTreeMap;
use std::path::Path;

/// Restore all project-scoped skills declared in `./skills-lock.json`.
/// Groups Git skills by `(url, ref_branch)` so each repository is cloned only once.
pub fn run(cfg: &AppConfig) -> anyhow::Result<()> {
    output::show_logo();
    println!();

    let project_root = std::env::current_dir()?;
    let configs = build_agent_configs(cfg, &project_root);
    let current_lock = lock::read_lock(Scope::Project, &project_root);

    if current_lock.skills.is_empty() {
        cliclack::log::warning(t!("no_lock_file", "cmd" => style("x-skill add <source>").bold()))?;
        return Ok(());
    }

    println!(
        "  {} {}\n",
        style("→").dim(),
        t!("installing_from_lock", "count" => current_lock.skills.len())
    );

    let mut local_keys: Vec<String> = Vec::new();
    let mut hub_keys: Vec<String> = Vec::new();
    let mut git_groups: BTreeMap<(String, Option<String>), Vec<String>> = BTreeMap::new();

    for (key, entry) in &current_lock.skills {
        match entry.source_type {
            SourceType::Local => local_keys.push(key.clone()),
            SourceType::Hub => hub_keys.push(key.clone()),
            _ => {
                git_groups
                    .entry((entry.url.clone(), entry.ref_branch.clone()))
                    .or_default()
                    .push(key.clone());
            }
        }
    }

    let mut success_count = 0usize;
    let mut fail_count = 0usize;

    // 1. Restore local skills
    for key in &local_keys {
        let entry = &current_lock.skills[key];
        let src = Path::new(&entry.url);
        if !src.exists() {
            fail_count += 1;
            cliclack::log::error(t!(
                "skill_install_failed",
                "name" => key,
                "error" => XSkillError::LocalPathNotFound(src.to_path_buf())
            ))?;
            continue;
        }
        match reinstall_entry(src, key, entry, &configs, Scope::Project, &project_root) {
            Ok(()) => {
                success_count += 1;
                cliclack::log::success(t!("skill_installed", "name" => style(key).bold()))?;
            }
            Err(e) => {
                fail_count += 1;
                cliclack::log::error(t!("skill_install_failed", "name" => key, "error" => e))?;
            }
        }
    }

    // 2. Restore Hub hosted skills
    if !hub_keys.is_empty() {
        let hub = HubClient::from_config(cfg)?;
        for key in &hub_keys {
            let entry = &current_lock.skills[key];
            match hub.download_package(&entry.url) {
                Ok(pkg) => {
                    match reinstall_entry(
                        &pkg.path,
                        key,
                        entry,
                        &configs,
                        Scope::Project,
                        &project_root,
                    ) {
                        Ok(()) => {
                            success_count += 1;
                            cliclack::log::success(
                                t!("skill_installed", "name" => style(key).bold()),
                            )?;
                        }
                        Err(e) => {
                            fail_count += 1;
                            cliclack::log::error(
                                t!("skill_install_failed", "name" => key, "error" => e),
                            )?;
                        }
                    }
                }
                Err(e) => {
                    fail_count += 1;
                    cliclack::log::error(t!("skill_install_failed", "name" => key, "error" => e))?;
                }
            }
        }
    }

    // 3. Restore Git skills (clone each repo once)
    for ((url, ref_branch), keys) in git_groups {
        let spinner = cliclack::spinner();
        spinner.start(t!("clone_start", "url" => &url));

        let cloned = match git::clone_repo(&url, ref_branch.as_deref()) {
            Ok(c) => {
                spinner.stop(t!("clone_complete"));
                c
            }
            Err(e) => {
                spinner.error(t!("clone_failed"));
                for key in &keys {
                    fail_count += 1;
                    cliclack::log::error(t!("skill_install_failed", "name" => key, "error" => &e))?;
                }
                continue;
            }
        };

        for key in &keys {
            let entry = &current_lock.skills[key];
            let discovered = match skills::discover_skills(
                &cloned.path,
                entry.subpath.as_deref(),
                &DiscoverOptions {
                    include_internal: true,
                    full_depth: false,
                },
            ) {
                Ok(d) => d,
                Err(e) => {
                    fail_count += 1;
                    cliclack::log::error(t!("skill_install_failed", "name" => key, "error" => e))?;
                    continue;
                }
            };

            let matched = discovered
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(&entry.skill_name))
                .or_else(|| discovered.iter().find(|s| sanitize_name(&s.name) == *key));

            let Some(skill) = matched else {
                fail_count += 1;
                cliclack::log::error(
                    t!("skill_install_failed", "name" => key, "error" => XSkillError::SkillNotFound(entry.skill_name.clone())),
                )?;
                continue;
            };

            match reinstall_entry(
                &skill.path,
                key,
                entry,
                &configs,
                Scope::Project,
                &project_root,
            ) {
                Ok(()) => {
                    success_count += 1;
                    cliclack::log::success(t!("skill_installed", "name" => style(key).bold()))?;
                }
                Err(e) => {
                    fail_count += 1;
                    cliclack::log::error(t!("skill_install_failed", "name" => key, "error" => e))?;
                }
            }
        }
    }

    println!();
    if fail_count == 0 {
        cliclack::log::success(t!("installed_from_lock", "count" => success_count))?;
    } else {
        cliclack::log::warning(
            t!("install_partial", "success" => success_count, "fail" => fail_count),
        )?;
    }

    Ok(())
}
