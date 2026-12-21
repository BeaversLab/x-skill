use crate::agents::{build_agent_configs, find_agent};
use crate::config::AppConfig;
use crate::constants::SKILL_MD;
use crate::error::XSkillError;
use crate::installer::{
    canonical_store_root, paths_equal, remove_path_safely, sanitize_name,
    store_has_external_references,
};
use crate::lock;
use crate::output;
use crate::prompts::{self, SelectItem};
use crate::t;
use crate::types::{AgentConfig, Scope};
use console::style;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub fn run(
    skill: Option<&str>,
    agent_filter: Option<&str>,
    scope: Scope,
    yes: bool,
    cfg: &AppConfig,
) -> anyhow::Result<()> {
    output::show_logo();
    println!();

    let project_root = std::env::current_dir()?;
    let configs = build_agent_configs(cfg, &project_root);
    let mut current_lock = lock::read_lock(scope, &project_root);

    // Collect all installed skill keys from BOTH lock file and disk scan
    let installed_keys = collect_installed_keys(&current_lock, &configs, scope, &project_root);

    if installed_keys.is_empty() {
        cliclack::log::warning(t!("no_skills_installed"))?;
        return Ok(());
    }

    // Validate optional --agent filter
    let target_agents: Vec<&AgentConfig> = if let Some(agent_id) = agent_filter {
        match find_agent(&configs, agent_id) {
            Some(a) => vec![a],
            None => return Err(XSkillError::AgentNotFound(agent_id.to_string()).into()),
        }
    } else {
        configs.iter().collect()
    };

    // Determine skills to remove
    let skill_keys: Vec<String> = if let Some(name) = skill {
        let sanitized = sanitize_name(name);
        if !installed_keys.contains(&sanitized) {
            return Err(XSkillError::SkillNotFound(name.to_string()).into());
        }
        vec![sanitized]
    } else if yes {
        installed_keys.iter().cloned().collect()
    } else if prompts::is_interactive() {
        let items: Vec<SelectItem<String>> = installed_keys
            .iter()
            .map(|k| {
                let hint = current_lock
                    .skills
                    .get(k)
                    .map(|e| e.agents.join(", "))
                    .unwrap_or_default();
                SelectItem {
                    label: k.clone(),
                    hint,
                    value: k.clone(),
                }
            })
            .collect();
        let chosen = prompts::multiselect(&t!("select_skills_remove"), &items, &[])?;
        if chosen.is_empty() {
            cliclack::outro_cancel(t!("cancelled"))?;
            return Ok(());
        }
        chosen
    } else {
        println!("  {}:", t!("installed_skills"));
        for (i, key) in installed_keys.iter().enumerate() {
            println!("  {} {}", style(format!("{}.", i + 1)).dim(), key);
        }
        println!("\n  {}", t!("remove_specify_name"));
        return Ok(());
    };

    // Confirmation
    if !yes && prompts::is_interactive() {
        println!("\n  {}", t!("will_remove", "count" => skill_keys.len()));
        for key in &skill_keys {
            println!("  {} {}", style("•").red(), key);
        }
        println!();
        let confirmed = cliclack::confirm(t!("confirm_continue"))
            .initial_value(false)
            .interact()?;
        if !confirmed {
            cliclack::outro_cancel(t!("cancelled"))?;
            return Ok(());
        }
    }

    let store_root = canonical_store_root(scope, &project_root);
    let mut removed_locations = 0usize;

    for key in &skill_keys {
        let store_dir = store_root.join(key);

        if let Some(only_agent_id) = agent_filter {
            // Selective removal from one agent only
            let agent = target_agents[0];
            if let Some(base) = agent.skills_dir(scope, &project_root) {
                let target_dir = base.join(key);
                let is_store_dir = paths_equal(&target_dir, &store_dir);

                if !is_store_dir {
                    match remove_path_safely(&target_dir) {
                        Ok(true) => removed_locations += 1,
                        Ok(false) => {}
                        Err(e) => {
                            cliclack::log::error(t!(
                                "remove_failed",
                                "skill" => key,
                                "agent" => &agent.display_name,
                                "error" => e
                            ))?;
                        }
                    }
                }
            }

            // Update lock entry's agents list
            let mut still_used_by_store_agent = false;
            if let Some(entry) = current_lock.skills.get_mut(key) {
                entry
                    .agents
                    .retain(|id| !id.eq_ignore_ascii_case(only_agent_id));

                // Check if any remaining agent still lives directly in canonical store
                for rem_id in &entry.agents {
                    if let Some(rem_agent) = find_agent(&configs, rem_id) {
                        if let Some(base) = rem_agent.skills_dir(scope, &project_root) {
                            if paths_equal(&base.join(key), &store_dir) {
                                still_used_by_store_agent = true;
                            }
                        }
                    }
                }

                if entry.agents.is_empty() {
                    current_lock.skills.remove(key);
                }
            }

            // Remove canonical store copy only when no remaining agent references it
            if !still_used_by_store_agent
                && !store_has_external_references(key, &store_dir, &configs, scope, &project_root)
                && !current_lock.skills.contains_key(key)
            {
                if let Ok(true) = remove_path_safely(&store_dir) {
                    removed_locations += 1;
                }
            }
        } else {
            // Full removal across all agents + canonical store
            for agent in &target_agents {
                let Some(base) = agent.skills_dir(scope, &project_root) else {
                    continue;
                };
                let target_dir = base.join(key);
                if paths_equal(&target_dir, &store_dir) {
                    continue;
                }
                match remove_path_safely(&target_dir) {
                    Ok(true) => removed_locations += 1,
                    Ok(false) => {}
                    Err(e) => {
                        cliclack::log::error(t!(
                            "remove_failed",
                            "skill" => key,
                            "agent" => &agent.display_name,
                            "error" => e
                        ))?;
                    }
                }
            }

            if let Ok(true) = remove_path_safely(&store_dir) {
                removed_locations += 1;
            }

            current_lock.skills.remove(key);
        }
    }

    lock::write_lock(scope, &project_root, &current_lock)?;

    cliclack::log::success(t!(
        "removed_success",
        "skills" => skill_keys.len(),
        "locations" => removed_locations
    ))?;

    Ok(())
}

fn collect_installed_keys(
    lock_file: &crate::types::LockFile,
    configs: &[AgentConfig],
    scope: Scope,
    project_root: &Path,
) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = lock_file.skills.keys().cloned().collect();

    let mut dirs_to_scan: Vec<_> = configs
        .iter()
        .filter_map(|c| c.skills_dir(scope, project_root))
        .collect();
    dirs_to_scan.push(canonical_store_root(scope, project_root));

    for dir in dirs_to_scan {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let is_broken_link = meta.file_type().is_symlink() && !path.exists();
            if is_broken_link || (path.is_dir() && path.join(SKILL_MD).is_file()) {
                keys.insert(entry.file_name().to_string_lossy().to_string());
            }
        }
    }

    keys
}
