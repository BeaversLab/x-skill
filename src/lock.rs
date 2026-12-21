use crate::config::config_dir;
use crate::constants::{GLOBAL_LOCK_FILENAME, LOCAL_LOCK_FILENAME, LOCK_VERSION};
use crate::types::{LockFile, Scope};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn lock_path(scope: Scope, project_root: &Path) -> PathBuf {
    match scope {
        Scope::Project => project_root.join(LOCAL_LOCK_FILENAME),
        Scope::Global => config_dir().join(GLOBAL_LOCK_FILENAME),
    }
}

pub fn read_lock(scope: Scope, project_root: &Path) -> LockFile {
    let path = lock_path(scope, project_root);
    let Ok(content) = std::fs::read_to_string(&path) else {
        return empty_lock();
    };
    match serde_json::from_str::<LockFile>(&content) {
        Ok(lock) if lock.version >= LOCK_VERSION => lock,
        _ => empty_lock(),
    }
}

pub fn write_lock(scope: Scope, project_root: &Path, lock: &LockFile) -> anyhow::Result<()> {
    let path = lock_path(scope, project_root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = serde_json::to_string_pretty(lock)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, format!("{content}\n"))?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn empty_lock() -> LockFile {
    LockFile {
        version: LOCK_VERSION,
        skills: BTreeMap::new(),
    }
}

/// Format current UTC time as RFC 3339 / ISO-8601 (`YYYY-MM-DDTHH:MM:SSZ`) without extra crates.
pub fn now_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format_unix_utc(secs)
}

fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil_from_days algorithm (days since 1970-01-01).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{InstallMode, LockEntry, SourceType};

    #[test]
    fn test_format_unix_utc() {
        assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(1_700_000_000), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn test_lock_read_write_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let mut lock = empty_lock();
        lock.skills.insert(
            "my-skill".into(),
            LockEntry {
                source: "owner/repo".into(),
                source_type: SourceType::Github,
                url: "https://github.com/owner/repo.git".into(),
                ref_branch: Some("main".into()),
                subpath: Some("skills/my-skill".into()),
                skill_name: "my-skill".into(),
                commit: Some("0123456789abcdef0123456789abcdef01234567".into()),
                content_hash: "deadbeef".into(),
                agents: vec!["claude-code".into(), "cursor".into()],
                mode: InstallMode::Symlink,
                installed_at: "2026-01-01T00:00:00Z".into(),
                updated_at: "2026-01-01T00:00:00Z".into(),
            },
        );

        write_lock(Scope::Project, tmp.path(), &lock).unwrap();
        let loaded = read_lock(Scope::Project, tmp.path());
        assert_eq!(loaded.version, LOCK_VERSION);
        assert_eq!(loaded.skills.len(), 1);
        let entry = &loaded.skills["my-skill"];
        assert_eq!(entry.agents, vec!["claude-code", "cursor"]);
        assert_eq!(entry.mode, InstallMode::Symlink);
    }
}
