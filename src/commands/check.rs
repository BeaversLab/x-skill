use crate::config::AppConfig;
use crate::git;
use crate::hub::HubClient;
use crate::lock;
use crate::output;
use crate::skills::compute_dir_hash;
use crate::t;
use crate::types::{Scope, SourceType};
use console::style;
use std::collections::HashMap;
use std::path::Path;

pub fn run(scope: Scope, cfg: &AppConfig) -> anyhow::Result<()> {
    output::show_logo();
    println!();

    let project_root = std::env::current_dir()?;
    let current_lock = lock::read_lock(scope, &project_root);

    if current_lock.skills.is_empty() {
        cliclack::log::warning(t!("no_skills_installed"))?;
        return Ok(());
    }

    println!(
        "  {}\n",
        t!("checking_updates", "count" => current_lock.skills.len())
    );

    // Cache `git ls-remote` results per (url, ref_branch) so monorepos are queried only once.
    let mut remote_cache: HashMap<(String, Option<String>), Result<Option<String>, String>> =
        HashMap::new();
    let hub_client = HubClient::from_config(cfg).ok();

    let mut updates_available = 0usize;
    let mut errors = 0usize;

    for (key, entry) in &current_lock.skills {
        match entry.source_type {
            SourceType::Local => {
                let src_path = Path::new(&entry.url);
                if !src_path.exists() {
                    cliclack::log::warning(
                        t!("local_source_missing", "name" => style(key).dim(), "path" => &entry.url),
                    )?;
                    continue;
                }
                match compute_dir_hash(src_path) {
                    Ok(latest_hash) => {
                        if latest_hash != entry.content_hash {
                            updates_available += 1;
                            cliclack::log::info(t!("has_updates", "name" => style(key).bold()))?;
                        } else {
                            cliclack::log::success(t!("up_to_date", "name" => style(key).dim()))?;
                        }
                    }
                    Err(e) => {
                        errors += 1;
                        cliclack::log::error(t!("check_error", "name" => key, "error" => e))?;
                    }
                }
            }
            SourceType::Hub => {
                let Some(ref hub) = hub_client else {
                    errors += 1;
                    cliclack::log::error(
                        t!("check_error", "name" => key, "error" => crate::error::XSkillError::HubNotConfigured),
                    )?;
                    continue;
                };
                match hub.get_skill(&entry.url) {
                    Ok(detail) if !detail.content_hash.is_empty() => {
                        if detail.content_hash != entry.content_hash {
                            updates_available += 1;
                            cliclack::log::info(t!(
                                "has_updates_sha",
                                "name" => style(key).bold(),
                                "old" => style(short_sha(&entry.content_hash)).dim(),
                                "new" => style(short_sha(&detail.content_hash)).green()
                            ))?;
                        } else {
                            cliclack::log::success(t!("up_to_date", "name" => style(key).dim()))?;
                        }
                    }
                    Ok(_) => {
                        cliclack::log::warning(
                            t!("cannot_determine_version", "name" => style(key).dim()),
                        )?;
                    }
                    Err(e) => {
                        errors += 1;
                        cliclack::log::error(t!("check_error", "name" => key, "error" => e))?;
                    }
                }
            }
            _ => {
                let repo_key = (entry.url.clone(), entry.ref_branch.clone());
                let result = remote_cache.entry(repo_key).or_insert_with(|| {
                    git::ls_remote_commit(&entry.url, entry.ref_branch.as_deref())
                        .map_err(|e| e.to_string())
                });

                match result {
                    Ok(Some(latest_commit)) => {
                        let current_commit = entry.commit.as_deref().unwrap_or("");
                        if latest_commit != current_commit {
                            updates_available += 1;
                            let old_short = short_sha(current_commit);
                            let new_short = short_sha(latest_commit);
                            cliclack::log::info(t!(
                                "has_updates_sha",
                                "name" => style(key).bold(),
                                "old" => style(old_short).dim(),
                                "new" => style(new_short).green()
                            ))?;
                        } else {
                            cliclack::log::success(t!("up_to_date", "name" => style(key).dim()))?;
                        }
                    }
                    Ok(None) => {
                        cliclack::log::warning(
                            t!("cannot_determine_version", "name" => style(key).dim()),
                        )?;
                    }
                    Err(err_msg) => {
                        errors += 1;
                        cliclack::log::error(t!("check_error", "name" => key, "error" => err_msg))?;
                    }
                }
            }
        }
    }

    println!();
    if updates_available > 0 {
        let cmd = match scope {
            Scope::Global => "x-skill update -g",
            Scope::Project => "x-skill update",
        };
        cliclack::log::info(t!(
            "updates_available",
            "count" => updates_available,
            "cmd" => style(cmd).bold()
        ))?;
    } else if errors == 0 {
        cliclack::log::success(t!("all_up_to_date"))?;
    }

    Ok(())
}

fn short_sha(sha: &str) -> &str {
    if sha.is_empty() {
        "unknown"
    } else {
        &sha[..sha.len().min(7)]
    }
}
