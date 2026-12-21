use crate::agents::build_agent_configs;
use crate::config::AppConfig;
use crate::constants::SKILL_MD;
use crate::frontmatter::extract_frontmatter;
use crate::installer::canonical_store_root;
use crate::lock;
use crate::output;
use crate::skills::compute_dir_hash;
use crate::t;
use crate::types::{InstallMode, Scope};
use console::style;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
pub struct ListedSkill {
    pub key: String,
    pub name: String,
    pub description: String,
    pub agents: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<InstallMode>,
    pub status: String,
    pub paths: Vec<String>,
}

struct SkillAcc {
    name: String,
    description: String,
    agents: BTreeSet<String>,
    paths: BTreeSet<PathBuf>,
    has_broken_link: bool,
    valid_dir: Option<PathBuf>,
}

pub fn run(json: bool, scope: Scope, cfg: &AppConfig) -> anyhow::Result<()> {
    if !json {
        output::show_logo();
        println!();
    }

    let project_root = std::env::current_dir()?;
    let configs = build_agent_configs(cfg, &project_root);
    let current_lock = lock::read_lock(scope, &project_root);

    let mut found: BTreeMap<String, SkillAcc> = BTreeMap::new();

    // 1. Scan every configured agent's skills directory
    for agent in &configs {
        let Some(dir) = agent.skills_dir(scope, &project_root) else {
            continue;
        };
        scan_target_dir(&dir, Some(&agent.id), &mut found);
    }

    // 2. Also scan canonical store so standalone store entries are never invisible
    let store_root = canonical_store_root(scope, &project_root);
    scan_target_dir(&store_root, None, &mut found);

    // 3. Correlate disk state with lock file
    let mut skills = Vec::new();
    for (key, acc) in found {
        let lock_entry = current_lock.skills.get(&key);

        let status = if acc.has_broken_link {
            "broken".to_string()
        } else if let Some(entry) = lock_entry {
            if let Some(ref dir) = acc.valid_dir {
                match compute_dir_hash(dir) {
                    Ok(h) if !entry.content_hash.is_empty() && h != entry.content_hash => {
                        "modified".to_string()
                    }
                    _ => "ok".to_string(),
                }
            } else {
                "ok".to_string()
            }
        } else {
            "untracked".to_string()
        };

        let agents = if !acc.agents.is_empty() {
            acc.agents.into_iter().collect()
        } else if let Some(entry) = lock_entry {
            entry.agents.clone()
        } else {
            Vec::new()
        };

        skills.push(ListedSkill {
            key: key.clone(),
            name: if acc.name.is_empty() { key } else { acc.name },
            description: acc.description,
            agents,
            source: lock_entry.map(|e| e.source.clone()),
            commit: lock_entry.and_then(|e| e.commit.clone()),
            mode: lock_entry.map(|e| e.mode),
            status,
            paths: acc
                .paths
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect(),
        });
    }

    if json {
        println!("{}", serde_json::to_string_pretty(&skills)?);
        return Ok(());
    }

    if skills.is_empty() {
        let key = match scope {
            Scope::Global => "list_no_skills_global",
            Scope::Project => "list_no_skills",
        };
        cliclack::log::warning(t!(key, "cmd" => style("x-skill add <source>").bold()))?;
        return Ok(());
    }

    let header_key = match scope {
        Scope::Global => "list_count_global",
        Scope::Project => "list_count",
    };
    println!(
        "  {}\n",
        t!(header_key, "count" => style(skills.len()).bold())
    );

    for skill in &skills {
        let status_badge = match skill.status.as_str() {
            "broken" => format!(" {}", style("[broken]").red()),
            "modified" => format!(" {}", style("[modified]").yellow()),
            "untracked" => format!(" {}", style("[untracked]").dim()),
            _ => String::new(),
        };
        println!(
            "  {} {}{}",
            style("•").green(),
            style(&skill.name).bold(),
            status_badge
        );
        if !skill.description.is_empty() {
            println!("    {}", style(&skill.description).dim());
        }
        if !skill.agents.is_empty() {
            println!(
                "    {} {}",
                style(t!("list_agents_label")).dim(),
                skill.agents.join(", ")
            );
        }
        if let Some(ref src) = skill.source {
            let rev = skill
                .commit
                .as_deref()
                .map(|c| format!(" @ {}", &c[..c.len().min(7)]))
                .unwrap_or_default();
            println!(
                "    {} {}{}",
                style(t!("list_source_label")).dim(),
                style(src).cyan(),
                style(rev).dim()
            );
        }
    }

    Ok(())
}

fn scan_target_dir(dir: &PathBuf, agent_id: Option<&str>, out: &mut BTreeMap<String, SkillAcc>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let key = entry.file_name().to_string_lossy().to_string();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };

        let is_symlink = meta.file_type().is_symlink();
        let is_broken = is_symlink && !path.exists();

        if is_broken {
            let acc = out.entry(key.clone()).or_insert_with(|| SkillAcc {
                name: key,
                description: String::new(),
                agents: BTreeSet::new(),
                paths: BTreeSet::new(),
                has_broken_link: false,
                valid_dir: None,
            });
            acc.has_broken_link = true;
            if let Some(id) = agent_id {
                acc.agents.insert(id.to_string());
            }
            acc.paths.insert(path);
            continue;
        }

        if !path.is_dir() {
            continue;
        }

        let skill_md = path.join(SKILL_MD);
        if !skill_md.is_file() {
            continue;
        }

        let (name, description) = fs::read_to_string(&skill_md)
            .ok()
            .and_then(|c| extract_frontmatter(&c))
            .map(|(fm, _)| {
                (
                    fm.name.unwrap_or_else(|| key.clone()),
                    fm.description.unwrap_or_default(),
                )
            })
            .unwrap_or_else(|| (key.clone(), String::new()));

        let acc = out.entry(key).or_insert_with(|| SkillAcc {
            name: name.clone(),
            description: description.clone(),
            agents: BTreeSet::new(),
            paths: BTreeSet::new(),
            has_broken_link: false,
            valid_dir: None,
        });

        if acc.name.is_empty() {
            acc.name = name;
        }
        if acc.description.is_empty() {
            acc.description = description;
        }
        if acc.valid_dir.is_none() {
            acc.valid_dir = Some(path.clone());
        }
        if let Some(id) = agent_id {
            acc.agents.insert(id.to_string());
        }
        acc.paths.insert(path);
    }
}
