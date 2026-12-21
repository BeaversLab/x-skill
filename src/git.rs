use crate::constants::GIT_TIMEOUT_SECS;
use crate::error::XSkillError;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// A shallow-cloned repository backed by an RAII `TempDir`.
/// Automatically cleaned up when dropped, even on errors or early returns.
pub struct ClonedRepo {
    _temp: tempfile::TempDir,
    pub path: PathBuf,
    pub commit: String,
}

/// Clone a git repository using the system `git` CLI (inherits SSH config, proxies,
/// enterprise CA certificates, and credential helpers).
pub fn clone_repo(url: &str, ref_branch: Option<&str>) -> anyhow::Result<ClonedRepo> {
    let temp_dir = tempfile::Builder::new().prefix("x-skill-").tempdir()?;
    let dest = temp_dir.path().to_path_buf();

    let (auth_url, secret) = inject_github_token(url);

    let mut args = vec!["clone", "--depth", "1"];
    if let Some(branch) = ref_branch {
        args.push("--branch");
        args.push(branch);
    }
    args.push(&auth_url);

    let dest_str = dest.to_string_lossy().to_string();
    args.push(&dest_str);

    let output = run_git(&args, None, Duration::from_secs(GIT_TIMEOUT_SECS), false)?;
    if !output.success {
        let msg = redact_secret(&output.stderr, secret.as_deref());
        return Err(XSkillError::GitFailed { message: msg }.into());
    }

    let commit = rev_parse_head(&dest)?;

    Ok(ClonedRepo {
        _temp: temp_dir,
        path: dest,
        commit,
    })
}

/// Query the latest commit SHA on a remote git repository without cloning.
/// Works for GitHub, GitLab, self-hosted enterprise Git, SSH, and local `file://` remotes.
pub fn ls_remote_commit(url: &str, ref_branch: Option<&str>) -> anyhow::Result<Option<String>> {
    let (auth_url, secret) = inject_github_token(url);
    let target_ref = ref_branch.unwrap_or("HEAD");

    let args = ["ls-remote", &auth_url, target_ref];
    let output = run_git(&args, None, Duration::from_secs(GIT_TIMEOUT_SECS), true)?;
    if !output.success {
        let msg = redact_secret(&output.stderr, secret.as_deref());
        return Err(XSkillError::GitFailed { message: msg }.into());
    }

    // Prefer exact branch/tag match when multiple refs are returned (e.g. annotated tags).
    let mut fallback: Option<String> = None;
    for line in output.stdout.lines() {
        let mut parts = line.split_whitespace();
        let Some(sha) = parts.next() else { continue };
        let Some(ref_name) = parts.next() else {
            continue;
        };

        if fallback.is_none() {
            fallback = Some(sha.to_string());
        }

        if let Some(branch) = ref_branch {
            if ref_name == format!("refs/heads/{branch}")
                || ref_name == format!("refs/tags/{branch}")
                || ref_name == branch
            {
                return Ok(Some(sha.to_string()));
            }
        } else if ref_name == "HEAD" {
            return Ok(Some(sha.to_string()));
        }
    }

    Ok(fallback)
}

fn rev_parse_head(repo_dir: &Path) -> anyhow::Result<String> {
    let output = run_git(
        &["rev-parse", "HEAD"],
        Some(repo_dir),
        Duration::from_secs(10),
        true,
    )?;
    if !output.success {
        return Err(XSkillError::GitFailed {
            message: output.stderr,
        }
        .into());
    }
    Ok(output.stdout.trim().to_string())
}

struct GitOutput {
    success: bool,
    stdout: String,
    stderr: String,
}

fn run_git(
    args: &[&str],
    cwd: Option<&Path>,
    timeout: Duration,
    non_interactive: bool,
) -> anyhow::Result<GitOutput> {
    let mut cmd = Command::new("git");
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    if non_interactive {
        cmd.env("GIT_TERMINAL_PROMPT", "0");
    }
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(XSkillError::GitNotFound.into());
        }
        Err(e) => return Err(e.into()),
    };

    // Drain stdout and stderr on background threads so pipes can never fill and deadlock.
    let stdout_handle = child.stdout.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut buf = String::new();
            let _ = pipe.read_to_string(&mut buf);
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut buf = String::new();
            let _ = pipe.read_to_string(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(XSkillError::GitTimeout {
                        secs: timeout.as_secs(),
                    }
                    .into());
                }
                thread::sleep(Duration::from_millis(25));
            }
        }
    };

    let stdout = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default()
        .trim()
        .to_string();

    Ok(GitOutput {
        success: status.success(),
        stdout,
        stderr,
    })
}

fn github_token_from_env() -> Option<String> {
    for key in ["GITHUB_TOKEN", "GH_TOKEN"] {
        if let Ok(token) = std::env::var(key) {
            let trimmed = token.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn inject_github_token(url: &str) -> (String, Option<String>) {
    if let Some(rest) = url.strip_prefix("https://github.com/") {
        if let Some(token) = github_token_from_env() {
            let auth_url = format!("https://x-access-token:{token}@github.com/{rest}");
            return (auth_url, Some(token));
        }
    }
    (url.to_string(), None)
}

fn redact_secret(text: &str, secret: Option<&str>) -> String {
    match secret {
        Some(s) if !s.is_empty() => text.replace(s, "***"),
        _ => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redact_secret() {
        let err =
            "fatal: repository 'https://x-access-token:ghp_secret123@github.com/a/b.git' not found";
        let redacted = redact_secret(err, Some("ghp_secret123"));
        assert!(!redacted.contains("ghp_secret123"));
        assert!(redacted.contains("***"));
    }

    #[test]
    fn test_clone_and_ls_remote_local_git_repo() {
        // Create a real local git repository to test clone + rev-parse + ls-remote offline.
        let origin = tempfile::tempdir().unwrap();
        let work = origin.path().join("repo");
        std::fs::create_dir_all(&work).unwrap();

        assert!(Command::new("git")
            .args(["init", "-b", "main"])
            .current_dir(&work)
            .output()
            .unwrap()
            .status
            .success());
        assert!(Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(&work)
            .output()
            .unwrap()
            .status
            .success());
        assert!(Command::new("git")
            .args(["config", "user.name", "Test"])
            .current_dir(&work)
            .output()
            .unwrap()
            .status
            .success());

        std::fs::write(
            work.join("SKILL.md"),
            "---\nname: git-test\ndescription: From git\n---\n# Git Test\n",
        )
        .unwrap();

        assert!(Command::new("git")
            .args(["add", "."])
            .current_dir(&work)
            .output()
            .unwrap()
            .status
            .success());
        assert!(Command::new("git")
            .args(["commit", "-m", "init"])
            .current_dir(&work)
            .output()
            .unwrap()
            .status
            .success());

        let url = format!("file://{}", work.display());
        let cloned = clone_repo(&url, Some("main")).unwrap();
        assert!(cloned.path.join("SKILL.md").exists());
        assert_eq!(cloned.commit.len(), 40);

        let remote_sha = ls_remote_commit(&url, Some("main")).unwrap();
        assert_eq!(remote_sha.as_deref(), Some(cloned.commit.as_str()));

        let cloned_path = cloned.path.clone();
        drop(cloned);
        assert!(!cloned_path.exists(), "TempDir should clean up on drop");
    }
}
