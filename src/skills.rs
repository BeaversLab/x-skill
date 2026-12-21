use crate::constants::{MAX_DISCOVERY_DEPTH, SKILL_MD, SKIP_DIRS};
use crate::frontmatter::extract_frontmatter;
use crate::types::{DiscoverOptions, Skill};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Priority sub-directories to scan for skills (in order).
const PRIORITY_DIRS: &[&str] = &[
    "",
    "skills",
    "skills/.curated",
    "skills/.experimental",
    "skills/.system",
    ".agents/skills",
    ".agent/skills",
    ".claude/skills",
    ".cursor/skills",
    ".codex/skills",
    ".gemini/skills",
    ".github/skills",
    ".windsurf/skills",
    ".opencode/skills",
];

pub fn discover_skills(
    base_path: &Path,
    subpath: Option<&str>,
    options: &DiscoverOptions,
) -> anyhow::Result<Vec<Skill>> {
    let search_path = if let Some(sp) = subpath {
        if !is_subpath_safe(base_path, sp) {
            anyhow::bail!("unsafe subpath: {sp}");
        }
        base_path.join(sp)
    } else {
        base_path.to_path_buf()
    };

    if !search_path.exists() {
        return Ok(Vec::new());
    }

    let include_internal = options.include_internal || is_internal_env_set();

    // 1. Direct SKILL.md at search_path (single-skill directory)
    let direct = search_path.join(SKILL_MD);
    if direct.is_file() && !options.full_depth {
        if let Some(skill) = parse_skill_file(&direct, include_internal) {
            return Ok(vec![skill]);
        }
    }

    // 2. Priority directories
    let mut skills = Vec::new();
    let mut seen_paths = HashSet::new();

    for subdir in PRIORITY_DIRS {
        let dir = if subdir.is_empty() {
            search_path.clone()
        } else {
            search_path.join(subdir)
        };
        if dir.is_dir() {
            scan_dir_children(&dir, &mut skills, &mut seen_paths, include_internal);
        }
    }

    // 3. Recursive fallback if nothing found or full_depth requested
    if skills.is_empty() || options.full_depth {
        find_skill_dirs(
            &search_path,
            0,
            &mut skills,
            &mut seen_paths,
            include_internal,
        );
    }

    skills.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(skills)
}

fn scan_dir_children(
    dir: &Path,
    skills: &mut Vec<Skill>,
    seen: &mut HashSet<PathBuf>,
    include_internal: bool,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let skill_file = path.join(SKILL_MD);
        if skill_file.is_file() {
            let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.insert(canonical) {
                if let Some(skill) = parse_skill_file(&skill_file, include_internal) {
                    skills.push(skill);
                }
            }
        }
    }
}

fn find_skill_dirs(
    dir: &Path,
    depth: usize,
    skills: &mut Vec<Skill>,
    seen: &mut HashSet<PathBuf>,
    include_internal: bool,
) {
    if depth > MAX_DISCOVERY_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // Skip symlinks during recursive walk to avoid cycles
        if entry.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            continue;
        }
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if SKIP_DIRS.contains(&name_str.as_ref()) {
            continue;
        }

        let skill_file = path.join(SKILL_MD);
        if skill_file.is_file() {
            let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.insert(canonical) {
                if let Some(skill) = parse_skill_file(&skill_file, include_internal) {
                    skills.push(skill);
                }
            }
        }

        find_skill_dirs(&path, depth + 1, skills, seen, include_internal);
    }
}

pub fn parse_skill_file(skill_md_path: &Path, include_internal: bool) -> Option<Skill> {
    let content = fs::read_to_string(skill_md_path).ok()?;
    let (fm, _body) = extract_frontmatter(&content)?;

    let name = fm.name?.trim().to_string();
    let description = fm.description?.trim().to_string();
    if name.is_empty() {
        return None;
    }

    if let Some(ref meta) = fm.metadata {
        if meta.get("internal").and_then(|v| v.as_bool()) == Some(true) && !include_internal {
            return None;
        }
    }

    let skill_dir = skill_md_path.parent()?.to_path_buf();
    let files = list_skill_files(&skill_dir);

    Some(Skill {
        name,
        description,
        path: skill_dir,
        metadata: fm.metadata,
        files,
    })
}

/// List relative file paths inside a skill directory (deterministic sorted order).
pub fn list_skill_files(skill_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_rel_paths(skill_dir, skill_dir, &mut files);
    files.sort();
    files
}

fn collect_rel_paths(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if SKIP_DIRS.contains(&name_str.as_ref()) {
            continue;
        }
        if entry.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            continue;
        }
        if path.is_dir() {
            collect_rel_paths(base, &path, out);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

/// Compute a deterministic SHA-256 content hash for a skill directory.
pub fn compute_dir_hash(skill_dir: &Path) -> anyhow::Result<String> {
    let files = list_skill_files(skill_dir);
    let mut hasher = Sha256::new();
    for rel in &files {
        let full = skill_dir.join(rel);
        let bytes = fs::read(&full)?;
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn is_subpath_safe(base_path: &Path, subpath: &str) -> bool {
    let base =
        normalize_path(&std::path::absolute(base_path).unwrap_or_else(|_| base_path.to_path_buf()));
    let target_raw = base_path.join(subpath);
    let target = normalize_path(&std::path::absolute(&target_raw).unwrap_or(target_raw));
    target.starts_with(&base)
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut components = Vec::new();
    for comp in path.components() {
        match comp {
            std::path::Component::ParentDir => {
                components.pop();
            }
            std::path::Component::CurDir => {}
            other => components.push(other),
        }
    }
    components.iter().collect()
}

fn is_internal_env_set() -> bool {
    std::env::var("INSTALL_INTERNAL_SKILLS")
        .ok()
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Filter skills by names (case-insensitive) or `"*"`.
pub fn filter_skills(skills: &[Skill], names: &[String]) -> Vec<Skill> {
    if names.iter().any(|n| n == "*") {
        return skills.to_vec();
    }
    skills
        .iter()
        .filter(|s| names.iter().any(|n| s.name.eq_ignore_ascii_case(n)))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_subpath_safe() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(is_subpath_safe(tmp.path(), "skills/my-skill"));
        assert!(!is_subpath_safe(tmp.path(), "../../etc/passwd"));
    }

    #[test]
    fn test_discover_direct_and_nested_skills() {
        let tmp = tempfile::tempdir().unwrap();
        let skill_dir = tmp.path().join("skills/my-skill");
        fs::create_dir_all(skill_dir.join("scripts")).unwrap();
        fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: my-skill\ndescription: desc\n---\n# My Skill",
        )
        .unwrap();
        fs::write(skill_dir.join("scripts/run.sh"), "#!/bin/sh\n").unwrap();

        let result = discover_skills(tmp.path(), None, &DiscoverOptions::default()).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "my-skill");
        assert_eq!(result[0].files, vec!["SKILL.md", "scripts/run.sh"]);
    }

    #[test]
    fn test_compute_dir_hash_deterministic_and_sensitive() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("SKILL.md"), "v1").unwrap();
        let h1 = compute_dir_hash(tmp.path()).unwrap();
        let h2 = compute_dir_hash(tmp.path()).unwrap();
        assert_eq!(h1, h2);

        fs::write(tmp.path().join("SKILL.md"), "v2").unwrap();
        let h3 = compute_dir_hash(tmp.path()).unwrap();
        assert_ne!(h1, h3);
    }

    #[test]
    fn test_internal_skill_filtered() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("SKILL.md"),
            "---\nname: secret\ndescription: hidden\nmetadata:\n  internal: true\n---\n# Secret",
        )
        .unwrap();
        let hidden = discover_skills(tmp.path(), None, &DiscoverOptions::default()).unwrap();
        assert!(hidden.is_empty());

        let shown = discover_skills(
            tmp.path(),
            None,
            &DiscoverOptions {
                include_internal: true,
                full_depth: false,
            },
        )
        .unwrap();
        assert_eq!(shown.len(), 1);
    }
}
