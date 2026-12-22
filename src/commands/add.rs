use crate::agents::{build_agent_configs, detect_installed_agents, find_agent};
use crate::config::AppConfig;
use crate::error::XSkillError;
use crate::git;
use crate::hub::HubClient;
use crate::installer::{self, canonical_store_root, paths_equal, sanitize_name};
use crate::lock;
use crate::output;
use crate::prompts::{self, SelectItem};
use crate::skills::{self, compute_dir_hash, filter_skills};
use crate::source_parser::{self, display_source};
use crate::t;
use crate::types::{
    AddOptions, AgentConfig, DiscoverOptions, InstallMode, LockEntry, Scope, Skill, SourceType,
};
use console::style;
use std::collections::BTreeSet;

pub fn run(source: &str, opts: &AddOptions, cfg: &AppConfig) -> anyhow::Result<()> {
    output::show_logo();
    println!();

    let project_root = std::env::current_dir()?;
    let parsed = source_parser::parse_source(source)?;

    // Skill Suite / Collection installation (`x-skill add hub:collection/<slug>`)
    if parsed.source_type == SourceType::HubCollection {
        return install_collection(&parsed.url, opts, cfg);
    }

    // Resolve source directory (RAII guards guarantee temp dir cleanup on all exit paths)
    let (skills_root, commit_sha, _cloned_guard, _hub_guard) = match parsed.source_type {
        SourceType::Local => {
            let local_path = parsed
                .local_path
                .as_ref()
                .ok_or_else(|| XSkillError::InvalidSource(source.to_string()))?;
            if !local_path.exists() {
                return Err(XSkillError::LocalPathNotFound(local_path.clone()).into());
            }
            (local_path.clone(), None, None, None)
        }
        SourceType::Hub => {
            let hub = HubClient::from_config(cfg)?;
            let spinner = cliclack::spinner();
            spinner.start(t!("hub_downloading", "slug" => &parsed.url, "hub" => hub.base_url()));
            match hub.download_package(&parsed.url) {
                Ok(pkg) => {
                    spinner.stop(t!("hub_download_complete"));
                    let dir = pkg.path.clone();
                    (dir, None, None, Some(pkg))
                }
                Err(e) => {
                    spinner.error(t!("hub_download_failed"));
                    return Err(e);
                }
            }
        }
        _ => {
            let spinner = cliclack::spinner();
            spinner.start(t!("clone_start", "url" => &parsed.url));
            match git::clone_repo(&parsed.url, parsed.ref_branch.as_deref()) {
                Ok(cloned) => {
                    spinner.stop(t!("clone_complete"));
                    let dir = cloned.path.clone();
                    let sha = cloned.commit.clone();
                    (dir, Some(sha), Some(cloned), None)
                }
                Err(e) => {
                    spinner.error(t!("clone_failed"));
                    return Err(e);
                }
            }
        }
    };

    // Discover skills
    let discover_opts = DiscoverOptions {
        include_internal: false,
        full_depth: opts.full_depth,
    };
    let mut discovered =
        skills::discover_skills(&skills_root, parsed.subpath.as_deref(), &discover_opts)?;

    if discovered.is_empty() {
        cliclack::log::warning(t!("no_skills_found"))?;
        return Ok(());
    }

    // Apply @skill filter from source string
    if let Some(ref filter) = parsed.skill_filter {
        discovered.retain(|s| s.name.eq_ignore_ascii_case(filter));
        if discovered.is_empty() {
            return Err(XSkillError::SkillNotFound(filter.clone()).into());
        }
    }

    // List-only mode
    if opts.list_only {
        println!(
            "  {}\n",
            t!("skills_found_count", "count" => discovered.len())
        );
        for s in &discovered {
            println!("  {} {}", style("•").dim(), style(&s.name).bold());
            if !s.description.is_empty() {
                println!("    {}", style(&s.description).dim());
            }
        }
        return Ok(());
    }

    // Skill selection
    let selected_skills = select_skills(&discovered, opts)?;
    if selected_skills.is_empty() {
        cliclack::log::info(t!("no_skills_selected"))?;
        return Ok(());
    }

    // Agent selection
    let all_configs = build_agent_configs(cfg, &project_root);
    let selected_agents = select_agents(&all_configs, opts, cfg)?;
    if selected_agents.is_empty() {
        cliclack::log::warning(t!("no_agents_selected"))?;
        return Ok(());
    }

    // Scope selection
    let interactive = !opts.yes && prompts::is_interactive();
    let scope = if opts.global {
        Scope::Global
    } else if interactive && selected_agents.iter().any(|a| a.global_dir.is_some()) {
        let is_global: bool = cliclack::select(t!("scope_prompt"))
            .item(false, t!("scope_project"), t!("scope_project_hint"))
            .item(true, t!("scope_global"), t!("scope_global_hint"))
            .interact()?;
        if is_global {
            Scope::Global
        } else {
            Scope::Project
        }
    } else {
        Scope::Project
    };

    // Determine whether any target differs from the canonical store directory
    let store_root = canonical_store_root(scope, &project_root);
    let needs_link_choice = selected_agents.iter().any(|a| {
        a.skills_dir(scope, &project_root)
            .map(|d| !paths_equal(&d, &store_root))
            .unwrap_or(false)
    });

    // Mode selection: --copy > config.default_mode > interactive prompt > default Symlink
    let mode = if opts.copy {
        InstallMode::Copy
    } else if let Some(cfg_mode) = cfg.default_mode {
        cfg_mode
    } else if interactive && needs_link_choice {
        let method: &str = cliclack::select(t!("method_prompt"))
            .item("symlink", t!("method_symlink"), t!("method_symlink_hint"))
            .item("copy", t!("method_copy"), t!("method_copy_hint"))
            .interact()?;
        if method == "copy" {
            InstallMode::Copy
        } else {
            InstallMode::Symlink
        }
    } else {
        InstallMode::Symlink
    };

    // Summary
    println!(
        "\n  {}\n",
        t!("installing_summary",
            "skills" => style(selected_skills.len()).bold(),
            "agents" => style(selected_agents.len()).bold()
        )
    );
    for s in &selected_skills {
        println!("  {} {}", style("•").green(), s.name);
    }
    println!();
    for a in &selected_agents {
        println!("  {} {}", style("→").dim(), a.display_name);
    }
    println!();

    // Confirmation
    if interactive {
        let should_continue = cliclack::confirm(t!("confirm_continue"))
            .initial_value(true)
            .interact()?;
        if !should_continue {
            cliclack::outro_cancel(t!("cancelled"))?;
            return Ok(());
        }
    }

    // Install loop
    let mut success_count = 0usize;
    let mut fail_count = 0usize;
    let mut current_lock = lock::read_lock(scope, &project_root);
    let now = lock::now_iso8601();
    let display_src = display_source(&parsed);

    for skill in &selected_skills {
        let mut installed_agents = BTreeSet::new();

        for agent in &selected_agents {
            let result = installer::install_skill_for_agent(
                &skill.path,
                &skill.name,
                agent,
                scope,
                &project_root,
                mode,
            );

            if result.success {
                success_count += 1;
                installed_agents.insert(agent.id.clone());

                let mode_label = if result.direct_store {
                    t!("mode_store")
                } else if result.mode == InstallMode::Symlink {
                    t!("mode_symlink")
                } else {
                    String::new()
                };

                cliclack::log::success(format!(
                    "{} → {} [{}{}]",
                    skill.name,
                    style(&agent.display_name).dim(),
                    result.path.display(),
                    mode_label,
                ))?;

                if result.symlink_fallback {
                    cliclack::log::warning(t!("symlink_fallback", "agent" => &agent.display_name))?;
                }
            } else {
                fail_count += 1;
                let reason = result.error.unwrap_or_default();
                let err = XSkillError::InstallFailed {
                    skill: skill.name.clone(),
                    agent: agent.display_name.clone(),
                    reason,
                };
                cliclack::log::error(format!("{err}"))?;
            }
        }

        // Update lock entry for this scope only when at least one agent succeeded
        if !installed_agents.is_empty() {
            let key = sanitize_name(&skill.name);
            let content_hash = compute_dir_hash(&skill.path).unwrap_or_default();

            let (installed_at, merged_agents) = if let Some(prev) = current_lock.skills.get(&key) {
                let mut set: BTreeSet<String> = prev.agents.iter().cloned().collect();
                set.extend(installed_agents);
                (prev.installed_at.clone(), set.into_iter().collect())
            } else {
                (now.clone(), installed_agents.into_iter().collect())
            };

            current_lock.skills.insert(
                key,
                LockEntry {
                    source: display_src.clone(),
                    source_type: parsed.source_type,
                    url: parsed.url.clone(),
                    ref_branch: parsed.ref_branch.clone(),
                    subpath: parsed.subpath.clone(),
                    skill_name: skill.name.clone(),
                    commit: commit_sha.clone(),
                    content_hash,
                    agents: merged_agents,
                    mode,
                    installed_at,
                    updated_at: now.clone(),
                },
            );
        }
    }

    lock::write_lock(scope, &project_root, &current_lock)?;

    println!();
    if fail_count == 0 {
        cliclack::log::success(t!("install_success", "count" => success_count))?;
    } else {
        cliclack::log::warning(
            t!("install_partial", "success" => success_count, "fail" => fail_count),
        )?;
    }

    Ok(())
}

fn select_skills(discovered: &[Skill], opts: &AddOptions) -> anyhow::Result<Vec<Skill>> {
    if opts.all || (opts.skills.len() == 1 && opts.skills[0] == "*") {
        return Ok(discovered.to_vec());
    }

    if !opts.skills.is_empty() {
        let filtered = filter_skills(discovered, &opts.skills);
        if filtered.is_empty() {
            return Err(XSkillError::SkillNotFound(opts.skills.join(", ")).into());
        }
        return Ok(filtered);
    }

    if discovered.len() == 1 || opts.yes || !prompts::is_interactive() {
        return Ok(discovered.to_vec());
    }

    let items: Vec<SelectItem<String>> = discovered
        .iter()
        .map(|s| SelectItem {
            label: s.name.clone(),
            hint: s.description.clone(),
            value: s.name.clone(),
        })
        .collect();

    let selected = prompts::multiselect(&t!("select_skills"), &items, &[])?;
    Ok(discovered
        .iter()
        .filter(|s| selected.contains(&s.name))
        .cloned()
        .collect())
}

fn select_agents<'a>(
    configs: &'a [AgentConfig],
    opts: &AddOptions,
    cfg: &AppConfig,
) -> anyhow::Result<Vec<&'a AgentConfig>> {
    if opts.all || opts.agents.iter().any(|a| a == "*") {
        return Ok(configs.iter().collect());
    }

    // Explicit --agent flag: strictly respect what the user asked for.
    if !opts.agents.is_empty() {
        let mut selected = Vec::new();
        for id in &opts.agents {
            match find_agent(configs, id) {
                Some(agent) => {
                    if !selected.iter().any(|a: &&AgentConfig| a.id == agent.id) {
                        selected.push(agent);
                    }
                }
                None => return Err(XSkillError::AgentNotFound(id.clone()).into()),
            }
        }
        return Ok(selected);
    }

    let detected = detect_installed_agents(configs);
    let configured_defaults: Vec<&AgentConfig> = cfg
        .default_agents
        .iter()
        .filter_map(|id| find_agent(configs, id))
        .collect();

    // Non-interactive or --yes: use configured defaults, else detected installed agents
    if opts.yes || !prompts::is_interactive() {
        if !configured_defaults.is_empty() {
            return Ok(configured_defaults);
        }
        if !detected.is_empty() {
            return Ok(detected);
        }
        cliclack::log::warning(t!("no_agents_detected_hint"))?;
        return Ok(Vec::new());
    }

    // Interactive multiselect: show detected agents (or all if none detected), preselecting defaults
    let candidates: Vec<&AgentConfig> = if !detected.is_empty() {
        detected
    } else {
        configs.iter().collect()
    };

    let items: Vec<SelectItem<String>> = candidates
        .iter()
        .map(|a| SelectItem {
            label: a.display_name.clone(),
            hint: a.id.clone(),
            value: a.id.clone(),
        })
        .collect();

    let preselected: Vec<String> = if !configured_defaults.is_empty() {
        configured_defaults.iter().map(|a| a.id.clone()).collect()
    } else if candidates.len() <= 8 {
        candidates.iter().map(|a| a.id.clone()).collect()
    } else {
        Vec::new()
    };

    let selected_ids = prompts::multiselect(&t!("select_agents"), &items, &preselected)?;
    Ok(configs
        .iter()
        .filter(|a| selected_ids.contains(&a.id))
        .collect())
}

fn install_collection(slug: &str, opts: &AddOptions, cfg: &AppConfig) -> anyhow::Result<()> {
    let hub = HubClient::from_config(cfg)?;
    let spinner = cliclack::spinner();
    spinner.start(t!("hub_fetching_collection", "slug" => slug));
    let coll = match hub.get_collection(slug) {
        Ok(c) => {
            spinner.stop(t!(
                "hub_collection_found",
                "slug" => &c.slug,
                "count" => c.skills.len()
            ));
            c
        }
        Err(e) => {
            spinner.error(t!("hub_download_failed"));
            return Err(e);
        }
    };

    if coll.skills.is_empty() {
        cliclack::log::warning(t!("no_skills_found"))?;
        return Ok(());
    }

    if opts.list_only {
        println!();
        for item in &coll.skills {
            println!(
                "  {}. {} ({})",
                item.position,
                style(&item.skill.name).bold(),
                style(&item.skill.slug).dim()
            );
        }
        return Ok(());
    }

    let mut child_opts = opts.clone();
    child_opts.yes = true;

    for item in &coll.skills {
        let member_source = if item.skill.has_package || item.skill.source_type == "hosted" {
            format!("hub:{}", item.skill.slug)
        } else {
            item.skill.source.clone()
        };
        run(&member_source, &child_opts, cfg)?;
    }

    Ok(())
}
