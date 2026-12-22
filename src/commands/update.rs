use crate::agents::{build_agent_configs, find_agent};
use crate::config::AppConfig;
use crate::error::XSkillError;
use crate::git;
use crate::hub::HubClient;
use crate::installer::{self, sanitize_name};
use crate::lock;
use crate::output;
use crate::skills::{self, compute_dir_hash};
use crate::t;
use crate::types::{DiscoverOptions, LockEntry, Scope, SourceType};
use console::style;
use std::collections::BTreeMap;
use std::path::Path;

pub fn run(skill_filter: Option<&str>, scope: Scope, cfg: &AppConfig) -> anyhow::Result<()> {
    output::show_logo();
    println!();

    let project_root = std::env::current_dir()?;
    let configs = build_agent_configs(cfg, &project_root);
    let mut current_lock = lock::read_lock(scope, &project_root);

    if current_lock.skills.is_empty() {
        cliclack::log::warning(t!("no_skills_installed"))?;
        return Ok(());
    }

    let target_keys: Vec<String> = if let Some(name) = skill_filter {
        let key = sanitize_name(name);
        if !current_lock.skills.contains_key(&key) {
            return Err(XSkillError::SkillNotFound(name.to_string()).into());
        }
        vec![key]
    } else {
        current_lock.skills.keys().cloned().collect()
    };

    let spinner = cliclack::spinner();
    spinner.start(t!("checking_updates", "count" => target_keys.len()));

    let mut local_updates: Vec<String> = Vec::new();
    let mut hub_updates: Vec<String> = Vec::new();
    let mut git_groups: BTreeMap<(String, Option<String>), Vec<String>> = BTreeMap::new();
    let mut check_errors = 0usize;

    let hub_client = HubClient::from_config(cfg).ok();

    for key in &target_keys {
        let entry = &current_lock.skills[key];
        match entry.source_type {
            SourceType::Local => {
                let src = Path::new(&entry.url);
                if src.exists() {
                    if let Ok(latest_hash) = compute_dir_hash(src) {
                        if latest_hash != entry.content_hash {
                            local_updates.push(key.clone());
                        }
                    }
                }
            }
            SourceType::Hub => {
                if let Some(ref hub) = hub_client {
                    match hub.get_skill(&entry.url) {
                        Ok(detail)
                            if !detail.content_hash.is_empty()
                                && detail.content_hash != entry.content_hash =>
                        {
                            hub_updates.push(key.clone());
                        }
                        Ok(_) => {}
                        Err(_) => check_errors += 1,
                    }
                } else {
                    check_errors += 1;
                }
            }
            _ => {
                git_groups
                    .entry((entry.url.clone(), entry.ref_branch.clone()))
                    .or_default()
                    .push(key.clone());
            }
        }
    }

    struct OutdatedGitGroup {
        url: String,
        ref_branch: Option<String>,
        keys: Vec<String>,
    }

    let mut outdated_git_groups: Vec<OutdatedGitGroup> = Vec::new();

    for ((url, ref_branch), keys) in git_groups {
        match git::ls_remote_commit(&url, ref_branch.as_deref()) {
            Ok(Some(latest_sha)) => {
                let changed_keys: Vec<String> = keys
                    .into_iter()
                    .filter(|k| {
                        current_lock.skills[k].commit.as_deref() != Some(latest_sha.as_str())
                    })
                    .collect();
                if !changed_keys.is_empty() {
                    outdated_git_groups.push(OutdatedGitGroup {
                        url,
                        ref_branch,
                        keys: changed_keys,
                    });
                }
            }
            Ok(None) => {}
            Err(_) => {
                check_errors += 1;
            }
        }
    }

    let total_to_update = local_updates.len()
        + hub_updates.len()
        + outdated_git_groups
            .iter()
            .map(|g| g.keys.len())
            .sum::<usize>();

    if total_to_update == 0 {
        if check_errors > 0 {
            spinner.error(t!("update_check_failed"));
        } else {
            spinner.stop(t!("all_up_to_date"));
        }
        return Ok(());
    }

    spinner.stop(t!("skills_to_update", "count" => total_to_update));

    let mut updated_count = 0usize;
    let mut unchanged_count = 0usize;
    let mut fail_count = 0usize;
    let now = lock::now_iso8601();

    // 1. Apply local updates
    for key in &local_updates {
        let entry = current_lock.skills[key].clone();
        let src = Path::new(&entry.url);
        let new_hash = match compute_dir_hash(src) {
            Ok(h) => h,
            Err(e) => {
                fail_count += 1;
                cliclack::log::error(t!("update_failed", "name" => key, "error" => e))?;
                continue;
            }
        };

        match reinstall_entry(src, key, &entry, &configs, scope, &project_root) {
            Ok(()) => {
                if let Some(slot) = current_lock.skills.get_mut(key) {
                    slot.content_hash = new_hash;
                    slot.updated_at = now.clone();
                }
                updated_count += 1;
                cliclack::log::success(t!("updated", "name" => style(key).bold()))?;
            }
            Err(e) => {
                fail_count += 1;
                cliclack::log::error(t!("update_failed", "name" => key, "error" => e))?;
            }
        }
    }

    // 2. Apply Hub hosted package updates
    if !hub_updates.is_empty() {
        let hub = HubClient::from_config(cfg)?;
        for key in &hub_updates {
            let entry = current_lock.skills[key].clone();
            match hub.download_package(&entry.url) {
                Ok(pkg) => {
                    match reinstall_entry(&pkg.path, key, &entry, &configs, scope, &project_root) {
                        Ok(()) => {
                            if let Some(slot) = current_lock.skills.get_mut(key) {
                                slot.content_hash = pkg.content_hash;
                                slot.updated_at = now.clone();
                            }
                            updated_count += 1;
                            cliclack::log::success(t!("updated", "name" => style(key).bold()))?;
                        }
                        Err(e) => {
                            fail_count += 1;
                            cliclack::log::error(t!("update_failed", "name" => key, "error" => e))?;
                        }
                    }
                }
                Err(e) => {
                    fail_count += 1;
                    cliclack::log::error(t!("update_failed", "name" => key, "error" => e))?;
                }
            }
        }
    }

    // 3. Apply Git updates (clone each repo ONCE!)
    for OutdatedGitGroup {
        url,
        ref_branch,
        keys,
    } in outdated_git_groups
    {
        let clone_spinner = cliclack::spinner();
        clone_spinner.start(t!("clone_start", "url" => &url));

        let cloned = match git::clone_repo(&url, ref_branch.as_deref()) {
            Ok(c) => {
                clone_spinner.stop(t!("clone_complete"));
                c
            }
            Err(e) => {
                clone_spinner.error(t!("clone_failed"));
                for key in &keys {
                    fail_count += 1;
                    cliclack::log::error(t!("update_failed", "name" => key, "error" => &e))?;
                }
                continue;
            }
        };

        for key in &keys {
            let entry = current_lock.skills[key].clone();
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
                    cliclack::log::error(t!("update_failed", "name" => key, "error" => e))?;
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
                    t!("update_failed", "name" => key, "error" => XSkillError::SkillNotFound(entry.skill_name.clone())),
                )?;
                continue;
            };

            let new_hash = compute_dir_hash(&skill.path).unwrap_or_default();

            if !new_hash.is_empty() && new_hash == entry.content_hash {
                if let Some(slot) = current_lock.skills.get_mut(key) {
                    slot.commit = Some(cloned.commit.clone());
                    slot.updated_at = now.clone();
                }
                unchanged_count += 1;
                cliclack::log::info(t!("up_to_date", "name" => style(key).dim()))?;
                continue;
            }

            match reinstall_entry(&skill.path, key, &entry, &configs, scope, &project_root) {
                Ok(()) => {
                    if let Some(slot) = current_lock.skills.get_mut(key) {
                        slot.commit = Some(cloned.commit.clone());
                        slot.content_hash = new_hash;
                        slot.updated_at = now.clone();
                    }
                    updated_count += 1;
                    cliclack::log::success(t!("updated", "name" => style(key).bold()))?;
                }
                Err(e) => {
                    fail_count += 1;
                    cliclack::log::error(t!("update_failed", "name" => key, "error" => e))?;
                }
            }
        }
    }

    lock::write_lock(scope, &project_root, &current_lock)?;

    println!();
    if fail_count == 0 {
        cliclack::log::success(
            t!("update_summary", "success" => updated_count, "unchanged" => unchanged_count, "fail" => fail_count),
        )?;
    } else {
        cliclack::log::warning(
            t!("update_summary", "success" => updated_count, "unchanged" => unchanged_count, "fail" => fail_count),
        )?;
    }

    Ok(())
}

pub fn reinstall_entry(
    skill_path: &Path,
    key: &str,
    entry: &LockEntry,
    configs: &[crate::types::AgentConfig],
    scope: Scope,
    project_root: &Path,
) -> anyhow::Result<()> {
    if entry.agents.is_empty() {
        anyhow::bail!("no target agents recorded for skill '{key}'");
    }

    let mut any_ok = false;
    let mut last_err = None;

    for agent_id in &entry.agents {
        let Some(agent) = find_agent(configs, agent_id) else {
            last_err = Some(XSkillError::AgentNotFound(agent_id.clone()).to_string());
            continue;
        };

        let result = installer::install_skill_for_agent(
            skill_path,
            &entry.skill_name,
            agent,
            scope,
            project_root,
            entry.mode,
        );

        if result.success {
            any_ok = true;
        } else {
            last_err = result.error;
        }
    }

    if any_ok {
        Ok(())
    } else {
        anyhow::bail!(
            "{}",
            last_err.unwrap_or_else(|| "installation failed".to_string())
        )
    }
}
