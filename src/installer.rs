use crate::constants::STORE_REL_DIR;
use crate::types::{AgentConfig, InstallMode, InstallResult, Scope};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Sanitize a skill name into a safe single directory component.
pub fn sanitize_name(name: &str) -> String {
    let sanitized: String = name
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = sanitized.trim_matches(|c: char| c == '.' || c == '-');
    let truncated = if trimmed.len() > 255 {
        &trimmed[..255]
    } else {
        trimmed
    };
    if truncated.is_empty() {
        "unnamed-skill".to_string()
    } else {
        truncated.to_string()
    }
}

/// Root directory of the canonical single-source-of-truth skill store for the given scope.
pub fn canonical_store_root(scope: Scope, project_root: &Path) -> PathBuf {
    match scope {
        Scope::Project => project_root.join(STORE_REL_DIR),
        Scope::Global => dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(STORE_REL_DIR),
    }
}

/// Verify that `target` stays strictly inside `base` (without following a symlink on `target`).
pub fn is_path_safe(base: &Path, target: &Path) -> bool {
    let norm_base = normalize_existing_ancestors(base);
    let norm_target = normalize_target_without_following_leaf(target);
    norm_target.starts_with(&norm_base) && norm_target != norm_base
}

/// Install a skill directory for one agent target using the unified Store + Targets model:
/// - If the agent's directory equals the canonical store directory for this scope, writes directly
///   into the store (never creates a self-referential symlink).
/// - Otherwise:
///   - `InstallMode::Symlink`: writes canonical copy to store and creates a clean relative symlink
///     (project scope) or absolute symlink (global scope), falling back to Copy if symlinks fail.
///   - `InstallMode::Copy`: copies directly to the agent's directory.
pub fn install_skill_for_agent(
    skill_path: &Path,
    skill_name: &str,
    agent: &AgentConfig,
    scope: Scope,
    project_root: &Path,
    mode: InstallMode,
) -> InstallResult {
    let sanitized = sanitize_name(skill_name);
    let Some(agent_base) = agent.skills_dir(scope, project_root) else {
        return InstallResult {
            success: false,
            path: PathBuf::new(),
            mode,
            direct_store: false,
            symlink_fallback: false,
            error: Some("no skills directory configured for this agent and scope".into()),
        };
    };

    let target_dir = agent_base.join(&sanitized);
    if !is_path_safe(&agent_base, &target_dir) {
        return InstallResult {
            success: false,
            path: target_dir,
            mode,
            direct_store: false,
            symlink_fallback: false,
            error: Some("path traversal detected in install target".into()),
        };
    }

    let store_dir = canonical_store_root(scope, project_root).join(&sanitized);

    // Case 1: Target IS the canonical store directory -> write directly (no symlink ever!)
    if paths_equal(&target_dir, &store_dir) {
        return match copy_skill_if_different(skill_path, &store_dir) {
            Ok(()) => InstallResult {
                success: true,
                path: store_dir,
                mode: InstallMode::Copy,
                direct_store: true,
                symlink_fallback: false,
                error: None,
            },
            Err(e) => InstallResult {
                success: false,
                path: store_dir,
                mode: InstallMode::Copy,
                direct_store: true,
                symlink_fallback: false,
                error: Some(e.to_string()),
            },
        };
    }

    // Case 2: Target differs from canonical store
    match mode {
        InstallMode::Copy => match copy_skill_if_different(skill_path, &target_dir) {
            Ok(()) => InstallResult {
                success: true,
                path: target_dir,
                mode: InstallMode::Copy,
                direct_store: false,
                symlink_fallback: false,
                error: None,
            },
            Err(e) => InstallResult {
                success: false,
                path: target_dir,
                mode: InstallMode::Copy,
                direct_store: false,
                symlink_fallback: false,
                error: Some(e.to_string()),
            },
        },
        InstallMode::Symlink => {
            if let Err(e) = copy_skill_if_different(skill_path, &store_dir) {
                return InstallResult {
                    success: false,
                    path: target_dir,
                    mode: InstallMode::Symlink,
                    direct_store: false,
                    symlink_fallback: false,
                    error: Some(e.to_string()),
                };
            }

            let link_dest = match scope {
                Scope::Project => {
                    let parent = target_dir.parent().unwrap_or(project_root);
                    relative_path(
                        &normalize_existing_ancestors(parent),
                        &normalize_existing_ancestors(&store_dir),
                    )
                }
                Scope::Global => normalize_existing_ancestors(&store_dir),
            };

            match create_dir_symlink(&link_dest, &target_dir) {
                Ok(()) => InstallResult {
                    success: true,
                    path: target_dir,
                    mode: InstallMode::Symlink,
                    direct_store: false,
                    symlink_fallback: false,
                    error: None,
                },
                Err(_) => match copy_skill_if_different(skill_path, &target_dir) {
                    Ok(()) => InstallResult {
                        success: true,
                        path: target_dir,
                        mode: InstallMode::Copy,
                        direct_store: false,
                        symlink_fallback: true,
                        error: None,
                    },
                    Err(e) => InstallResult {
                        success: false,
                        path: target_dir,
                        mode: InstallMode::Copy,
                        direct_store: false,
                        symlink_fallback: true,
                        error: Some(e.to_string()),
                    },
                },
            }
        }
    }
}

/// Safely remove a file, symlink (including broken symlinks), or directory.
/// Never follows a symlink to delete its target directory.
/// Returns `Ok(true)` if an entry existed and was removed, `Ok(false)` if absent.
pub fn remove_path_safely(path: &Path) -> io::Result<bool> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };

    if meta.file_type().is_symlink() {
        #[cfg(unix)]
        {
            fs::remove_file(path)?;
        }
        #[cfg(windows)]
        {
            if fs::remove_dir(path).is_err() {
                fs::remove_file(path)?;
            }
        }
    } else if meta.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }

    Ok(true)
}

/// Check whether any agent directory (excluding the store itself) still points to `store_dir`.
pub fn store_has_external_references(
    skill_key: &str,
    store_dir: &Path,
    agents: &[AgentConfig],
    scope: Scope,
    project_root: &Path,
) -> bool {
    let norm_store = normalize_existing_ancestors(store_dir);

    for agent in agents {
        let Some(base) = agent.skills_dir(scope, project_root) else {
            continue;
        };
        let candidate = base.join(skill_key);
        if paths_equal(&candidate, store_dir) {
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(&candidate) {
            if meta.file_type().is_symlink() {
                if let Ok(resolved) = fs::canonicalize(&candidate) {
                    if resolved == norm_store {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn copy_skill_if_different(src: &Path, dest: &Path) -> io::Result<()> {
    if paths_equal(src, dest) {
        return Ok(());
    }
    remove_path_safely(dest)?;
    fs::create_dir_all(dest)?;
    copy_directory(src, dest)
}

fn copy_directory(src: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" || name == "node_modules" {
            continue;
        }
        let src_path = entry.path();
        let dest_path = dest.join(&name);
        let file_type = entry.file_type()?;

        if file_type.is_symlink() {
            // Copy target bytes only if it points to a regular file; skip broken or dir symlinks.
            if let Ok(target_meta) = fs::metadata(&src_path) {
                if target_meta.is_file() {
                    let bytes = fs::read(&src_path)?;
                    fs::write(&dest_path, bytes)?;
                }
            }
        } else if file_type.is_dir() {
            copy_directory(&src_path, &dest_path)?;
        } else if file_type.is_file() {
            fs::copy(&src_path, &dest_path)?;
        }
    }
    Ok(())
}

fn create_dir_symlink(target: &Path, link: &Path) -> io::Result<()> {
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent)?;
    }
    remove_path_safely(link)?;

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)?;
    }

    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)?;
    }

    Ok(())
}

/// Compute a clean relative path from directory `from_dir` to `to_path`.
pub fn relative_path(from_dir: &Path, to_path: &Path) -> PathBuf {
    let from_comps: Vec<Component<'_>> = from_dir.components().collect();
    let to_comps: Vec<Component<'_>> = to_path.components().collect();

    let mut common = 0;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }

    // If paths have different roots/prefixes (e.g. different Windows drives), return absolute target.
    if common == 0 && (from_dir.is_absolute() || to_path.is_absolute()) {
        return to_path.to_path_buf();
    }

    let mut result = PathBuf::new();
    for _ in common..from_comps.len() {
        result.push("..");
    }
    for comp in &to_comps[common..] {
        result.push(comp.as_os_str());
    }
    result
}

pub fn paths_equal(a: &Path, b: &Path) -> bool {
    normalize_target_without_following_leaf(a) == normalize_target_without_following_leaf(b)
}

fn normalize_target_without_following_leaf(path: &Path) -> PathBuf {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    match (abs.parent(), abs.file_name()) {
        (Some(parent), Some(name)) => normalize_existing_ancestors(parent).join(name),
        _ => normalize_existing_ancestors(&abs),
    }
}

/// Canonicalize the deepest existing ancestor so platform symlinks (e.g. `/var` -> `/private/var`
/// on macOS) match consistently even when leaf directories do not exist yet.
fn normalize_existing_ancestors(path: &Path) -> PathBuf {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut existing = abs.clone();
    let mut suffix = Vec::new();

    while !existing.exists() {
        if let Some(name) = existing.file_name() {
            suffix.push(name.to_os_string());
        } else {
            break;
        }
        if !existing.pop() {
            break;
        }
    }

    let mut base = fs::canonicalize(&existing).unwrap_or(existing);
    for part in suffix.into_iter().rev() {
        base.push(part);
    }
    lexical_clean(&base)
}

fn lexical_clean(path: &Path) -> PathBuf {
    let mut out = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out.iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_skill(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            "---\nname: demo\ndescription: demo skill\n---\n# Demo\n",
        )
        .unwrap();
    }

    #[test]
    fn test_sanitize_name() {
        assert_eq!(sanitize_name("My Skill"), "my-skill");
        assert_eq!(sanitize_name("skill@v2!"), "skill-v2");
        assert_eq!(sanitize_name("---"), "unnamed-skill");
        assert_eq!(sanitize_name("skill_v2.0"), "skill_v2.0");
    }

    #[test]
    fn test_relative_path_project_symlink() {
        let from = Path::new("/repo/.claude/skills");
        let to = Path::new("/repo/.agents/skills/my-skill");
        assert_eq!(
            relative_path(from, to),
            PathBuf::from("../../.agents/skills/my-skill")
        );
    }

    #[test]
    fn test_project_symlink_creates_valid_link_and_no_self_symlink() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src-skill");
        make_skill(&src);

        let project = tmp.path().join("project");
        fs::create_dir_all(&project).unwrap();

        let cursor = AgentConfig {
            id: "cursor".into(),
            display_name: "Cursor".into(),
            project_dir: ".agents/skills".into(),
            global_dir: Some(tmp.path().join("home/.cursor/skills")),
            detect_paths: vec![],
        };
        let claude = AgentConfig {
            id: "claude-code".into(),
            display_name: "Claude Code".into(),
            project_dir: ".claude/skills".into(),
            global_dir: Some(tmp.path().join("home/.claude/skills")),
            detect_paths: vec![],
        };

        // Cursor project_dir == canonical store -> direct write, NOT symlink
        let r_cursor = install_skill_for_agent(
            &src,
            "demo",
            &cursor,
            Scope::Project,
            &project,
            InstallMode::Symlink,
        );
        assert!(r_cursor.success);
        assert!(r_cursor.direct_store);
        assert!(project.join(".agents/skills/demo/SKILL.md").is_file());
        assert!(!fs::symlink_metadata(project.join(".agents/skills/demo"))
            .unwrap()
            .file_type()
            .is_symlink());

        // Claude project_dir != canonical store -> valid relative symlink
        let r_claude = install_skill_for_agent(
            &src,
            "demo",
            &claude,
            Scope::Project,
            &project,
            InstallMode::Symlink,
        );
        assert!(r_claude.success);
        assert!(!r_claude.direct_store);
        let claude_link = project.join(".claude/skills/demo");
        assert!(claude_link.join("SKILL.md").is_file());
        #[cfg(unix)]
        {
            assert!(fs::symlink_metadata(&claude_link)
                .unwrap()
                .file_type()
                .is_symlink());
            let raw_target = fs::read_link(&claude_link).unwrap();
            assert_eq!(raw_target, PathBuf::from("../../.agents/skills/demo"));
        }

        // Removing symlink must NOT delete canonical store
        assert!(remove_path_safely(&claude_link).unwrap());
        assert!(fs::symlink_metadata(&claude_link).is_err());
        assert!(project.join(".agents/skills/demo/SKILL.md").is_file());
    }

    #[test]
    fn test_global_install_respects_agent_specific_global_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src-skill");
        make_skill(&src);

        let fake_cursor_global = tmp.path().join("cursor-global-skills");
        let cursor = AgentConfig {
            id: "cursor".into(),
            display_name: "Cursor".into(),
            project_dir: ".agents/skills".into(),
            global_dir: Some(fake_cursor_global.clone()),
            detect_paths: vec![],
        };

        let res = install_skill_for_agent(
            &src,
            "demo",
            &cursor,
            Scope::Global,
            tmp.path(),
            InstallMode::Copy,
        );
        assert!(res.success);
        assert!(fake_cursor_global.join("demo/SKILL.md").is_file());
    }
}
