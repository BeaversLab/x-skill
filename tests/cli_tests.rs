use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::path::Path;
use std::process::Command as StdCommand;

fn x_skill(home: &Path, x_skill_home: &Path) -> Command {
    let mut cmd = Command::cargo_bin("x-skill").unwrap();
    cmd.env("HOME", home)
        .env("X_SKILL_HOME", x_skill_home)
        .env("X_SKILL_LANG", "en")
        .env("CI", "1");
    cmd
}

fn create_skill_dir(dir: &Path, name: &str, desc: &str, body: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {desc}\n---\n{body}\n"),
    )
    .unwrap();
}

fn git_cmd(cwd: &Path, args: &[&str]) {
    let out = StdCommand::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn test_no_args_shows_banner() {
    let tmp = tempfile::tempdir().unwrap();
    x_skill(tmp.path(), &tmp.path().join(".x-skill"))
        .assert()
        .success()
        .stdout(predicate::str::contains("x-skill <command>"));
}

#[test]
fn test_version_and_help_never_prompt() {
    let tmp = tempfile::tempdir().unwrap();
    x_skill(tmp.path(), &tmp.path().join(".x-skill"))
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("x-skill"));

    x_skill(tmp.path(), &tmp.path().join(".x-skill"))
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Private-first local manager"));
}

#[test]
fn test_config_bilingual_and_show() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg_home = tmp.path().join(".x-skill");

    // Set zh language and hub_url via flags
    let mut cmd = Command::cargo_bin("x-skill").unwrap();
    cmd.env("HOME", tmp.path())
        .env("X_SKILL_HOME", &cfg_home)
        .env_remove("X_SKILL_LANG")
        .args([
            "config",
            "--lang",
            "zh",
            "--mode",
            "copy",
            "--hub-url",
            "https://hub.internal.corp/",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("配置已保存"));

    // Verify JSON output
    let mut show_cmd = Command::cargo_bin("x-skill").unwrap();
    show_cmd
        .env("HOME", tmp.path())
        .env("X_SKILL_HOME", &cfg_home)
        .args(["config", "--show"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"language\": \"zh\""))
        .stdout(predicate::str::contains("\"default_mode\": \"copy\""))
        .stdout(predicate::str::contains(
            "\"hub_url\": \"https://hub.internal.corp\"",
        ));
}

#[test]
fn test_init_lifecycle() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg_home = tmp.path().join(".x-skill");

    x_skill(tmp.path(), &cfg_home)
        .args(["init", "my-test-skill"])
        .current_dir(tmp.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("Created"));

    let skill_md = tmp.path().join("my-test-skill/SKILL.md");
    assert!(skill_md.is_file());

    // Running init inside existing skill dir fails
    x_skill(tmp.path(), &cfg_home)
        .arg("init")
        .current_dir(tmp.path().join("my-test-skill"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("already exists"));
}

#[test]
fn test_local_add_list_remove_and_scope_isolation() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let cfg_home = home.join(".x-skill");
    let project = tmp.path().join("project");
    let skill_src = tmp.path().join("local-src/demo-skill");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&project).unwrap();
    create_skill_dir(&skill_src, "demo-skill", "A local demo skill", "# Demo v1");

    // 1. --list discovers without installing
    x_skill(&home, &cfg_home)
        .args(["add", &skill_src.to_string_lossy(), "--list"])
        .current_dir(&project)
        .assert()
        .success()
        .stdout(predicate::str::contains("demo-skill"));
    assert!(!project.join("skills-lock.json").exists());

    // 2. Project install for claude-code + cursor (strictly only these two!)
    x_skill(&home, &cfg_home)
        .args([
            "add",
            &skill_src.to_string_lossy(),
            "-a",
            "claude-code",
            "cursor",
            "-y",
        ])
        .current_dir(&project)
        .assert()
        .success();

    // Canonical store exists as real directory, claude-code is a valid symlink
    assert!(project.join(".agents/skills/demo-skill/SKILL.md").is_file());
    assert!(project.join(".claude/skills/demo-skill/SKILL.md").is_file());
    #[cfg(unix)]
    {
        assert!(
            !fs::symlink_metadata(project.join(".agents/skills/demo-skill"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(
            fs::symlink_metadata(project.join(".claude/skills/demo-skill"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    // Scope isolation: project lock exists, global lock does NOT exist
    assert!(project.join("skills-lock.json").is_file());
    assert!(!cfg_home.join("lock.json").exists());

    // 3. list --json reports both agents and status ok
    let list_out = x_skill(&home, &cfg_home)
        .args(["list", "--json"])
        .current_dir(&project)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let list_json: serde_json::Value = serde_json::from_slice(&list_out).unwrap();
    let arr = list_json.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["name"], "demo-skill");
    assert_eq!(arr[0]["status"], "ok");

    // 4. Selective remove from claude-code keeps store intact for cursor
    x_skill(&home, &cfg_home)
        .args(["remove", "demo-skill", "-a", "claude-code", "-y"])
        .current_dir(&project)
        .assert()
        .success();
    assert!(fs::symlink_metadata(project.join(".claude/skills/demo-skill")).is_err());
    assert!(project.join(".agents/skills/demo-skill/SKILL.md").is_file());

    // 5. Full remove cleans up store and lock entry
    x_skill(&home, &cfg_home)
        .args(["remove", "demo-skill", "-y"])
        .current_dir(&project)
        .assert()
        .success();
    assert!(!project.join(".agents/skills/demo-skill").exists());

    // 6. Global install for cursor writes to ~/.cursor/skills (not only ~/.agents/skills!)
    x_skill(&home, &cfg_home)
        .args([
            "add",
            &skill_src.to_string_lossy(),
            "-g",
            "-a",
            "cursor",
            "-y",
        ])
        .current_dir(&project)
        .assert()
        .success();
    assert!(home.join(".cursor/skills/demo-skill/SKILL.md").is_file());
    assert!(cfg_home.join("lock.json").is_file());
}

#[test]
fn test_remove_all_and_source_filter() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let cfg_home = home.join(".x-skill");
    let project = tmp.path().join("project");
    let src_a = tmp.path().join("src-a/repo-one");
    let src_b = tmp.path().join("src-b/repo-two");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&project).unwrap();
    create_skill_dir(&src_a, "skill-one", "From repo one", "# One");
    create_skill_dir(&src_b, "skill-two", "From repo two", "# Two");

    // Install two sources into project scope for claude-code
    for src in [&src_a, &src_b] {
        x_skill(&home, &cfg_home)
            .args(["add", &src.to_string_lossy(), "-a", "claude-code", "-y"])
            .current_dir(&project)
            .assert()
            .success();
    }
    assert!(project.join(".agents/skills/skill-one/SKILL.md").is_file());
    assert!(project.join(".agents/skills/skill-two/SKILL.md").is_file());

    // --all in non-interactive mode without -y refuses and lists instead
    x_skill(&home, &cfg_home)
        .args(["remove", "--all"])
        .current_dir(&project)
        .assert()
        .success()
        .stdout(predicate::str::contains("-y"));
    assert!(project.join("skills-lock.json").is_file());

    // --source removes only skills from the matching source
    x_skill(&home, &cfg_home)
        .args(["remove", "--source", &src_a.to_string_lossy(), "-y"])
        .current_dir(&project)
        .assert()
        .success();
    assert!(!project.join(".agents/skills/skill-one").exists());
    assert!(project.join(".agents/skills/skill-two/SKILL.md").is_file());

    // Source filter also matches a bare shorthand (substring, case-insensitive)
    x_skill(&home, &cfg_home)
        .args(["remove", "--source", "REPO-TWO", "-y"])
        .current_dir(&project)
        .assert()
        .success();
    assert!(!project.join(".agents/skills/skill-two").exists());
    let lock_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(project.join("skills-lock.json")).unwrap())
            .unwrap();
    assert_eq!(lock_json["skills"].as_object().map(|m| m.len()), Some(0));

    // Unmatched source warns and exits cleanly
    x_skill(&home, &cfg_home)
        .args(["add", &src_a.to_string_lossy(), "-a", "claude-code", "-y"])
        .current_dir(&project)
        .assert()
        .success();
    x_skill(&home, &cfg_home)
        .args(["remove", "--source", "does/not-exist", "-y"])
        .current_dir(&project)
        .assert()
        .success()
        .stderr(
            predicate::str::contains("does/not-exist")
                .or(predicate::str::contains("No installed skills match")),
        );
    assert!(project.join(".agents/skills/skill-one").exists());

    // --all -y wipes everything remaining in the scope
    x_skill(&home, &cfg_home)
        .args(["remove", "--all", "-y"])
        .current_dir(&project)
        .assert()
        .success();
    assert!(!project.join(".agents/skills/skill-one").exists());
    let lock_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(project.join("skills-lock.json")).unwrap())
            .unwrap();
    assert_eq!(lock_json["skills"].as_object().map(|m| m.len()), Some(0));
}

#[test]
fn test_git_full_lifecycle_add_check_update_install() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let cfg_home = home.join(".x-skill");
    let origin = tmp.path().join("origin-repo");
    let project = tmp.path().join("project");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&origin).unwrap();
    fs::create_dir_all(&project).unwrap();

    // Create a local Git repository with two skills
    git_cmd(&origin, &["init", "-b", "main"]);
    git_cmd(&origin, &["config", "user.email", "dev@corp.local"]);
    git_cmd(&origin, &["config", "user.name", "Dev"]);

    create_skill_dir(
        &origin.join("skills/alpha"),
        "alpha",
        "Alpha skill",
        "# Alpha v1",
    );
    create_skill_dir(
        &origin.join("skills/beta"),
        "beta",
        "Beta skill",
        "# Beta v1",
    );
    git_cmd(&origin, &["add", "."]);
    git_cmd(&origin, &["commit", "-m", "initial skills"]);

    let repo_url = format!("file://{}", origin.display());

    // 1. Install only `alpha` into `claude-code`
    x_skill(&home, &cfg_home)
        .args(["add", &repo_url, "-s", "alpha", "-a", "claude-code", "-y"])
        .current_dir(&project)
        .assert()
        .success();

    assert!(project.join(".claude/skills/alpha/SKILL.md").is_file());
    assert!(!project.join(".claude/skills/beta").exists());
    let v1 = fs::read_to_string(project.join(".claude/skills/alpha/SKILL.md")).unwrap();
    assert!(v1.contains("# Alpha v1"));

    // 2. Check reports up to date
    x_skill(&home, &cfg_home)
        .arg("check")
        .current_dir(&project)
        .assert()
        .success()
        .stderr(predicate::str::contains("All skills are up to date"));

    // 3. Push a new commit updating `alpha`
    create_skill_dir(
        &origin.join("skills/alpha"),
        "alpha",
        "Alpha skill",
        "# Alpha v2",
    );
    git_cmd(&origin, &["add", "."]);
    git_cmd(&origin, &["commit", "-m", "upgrade alpha to v2"]);

    // 4. Check detects the update
    x_skill(&home, &cfg_home)
        .arg("check")
        .current_dir(&project)
        .assert()
        .success()
        .stderr(predicate::str::contains("has updates"));

    // 5. Update upgrades `alpha` in-place (still ONLY `alpha`, NOT `beta`)
    x_skill(&home, &cfg_home)
        .arg("update")
        .current_dir(&project)
        .assert()
        .success()
        .stderr(predicate::str::contains("Updated alpha"));

    let v2 = fs::read_to_string(project.join(".claude/skills/alpha/SKILL.md")).unwrap();
    assert!(v2.contains("# Alpha v2"));
    assert!(!project.join(".claude/skills/beta").exists());

    // 6. Check now reports up to date again
    x_skill(&home, &cfg_home)
        .arg("check")
        .current_dir(&project)
        .assert()
        .success()
        .stderr(predicate::str::contains("All skills are up to date"));

    // 7. Wipe local skill directories and restore from ./skills-lock.json via `x-skill install`
    fs::remove_dir_all(project.join(".agents")).unwrap();
    fs::remove_dir_all(project.join(".claude")).unwrap();
    assert!(!project.join(".claude/skills/alpha").exists());

    x_skill(&home, &cfg_home)
        .arg("install")
        .current_dir(&project)
        .assert()
        .success()
        .stderr(predicate::str::contains("Restored alpha"));

    let restored = fs::read_to_string(project.join(".claude/skills/alpha/SKILL.md")).unwrap();
    assert!(restored.contains("# Alpha v2"));
}

#[test]
fn test_hub_full_lifecycle_find_publish_add_check_update_install() {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    fn build_tar_gz_and_hash(body: &str) -> (Vec<u8>, String) {
        let skill_md = format!("---\nname: hub-demo\ndescription: Hosted hub demo\n---\n{body}\n");
        let bytes = skill_md.as_bytes();
        let mut h = Sha256::new();
        h.update(b"SKILL.md");
        h.update([0u8]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
        let sha = format!("{:x}", h.finalize());

        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        {
            let mut tb = tar::Builder::new(&mut enc);
            let mut hdr = tar::Header::new_gnu();
            hdr.set_size(bytes.len() as u64);
            hdr.set_mode(0o644);
            hdr.set_cksum();
            tb.append_data(&mut hdr, "SKILL.md", bytes).unwrap();
            tb.finish().unwrap();
        }
        (enc.finish().unwrap(), sha)
    }

    let (v1_tar, v1_sha) = build_tar_gz_and_hash("# Hub v1");
    let (v2_tar, v2_sha) = build_tar_gz_and_hash("# Hub v2");

    struct MockState {
        tar_bytes: Vec<u8>,
        sha: String,
        saw_bearer: bool,
        saw_admin_publish: bool,
    }
    let state = Arc::new(Mutex::new(MockState {
        tar_bytes: v1_tar,
        sha: v1_sha,
        saw_bearer: false,
        saw_admin_publish: false,
    }));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server_state = Arc::clone(&state);

    // Lightweight single-threaded HTTP/1.1 mock server for the duration of the test
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut data = Vec::new();
            let mut tmp_buf = [0u8; 4096];
            let mut header_end = None;
            let mut content_len = 0usize;

            while let Ok(n) = stream.read(&mut tmp_buf) {
                if n == 0 {
                    break;
                }
                data.extend_from_slice(&tmp_buf[..n]);
                if header_end.is_none() {
                    if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let end = pos + 4;
                        header_end = Some(end);
                        let hdr_str = String::from_utf8_lossy(&data[..end]);
                        for line in hdr_str.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(end) = header_end {
                    if data.len() >= end + content_len {
                        break;
                    }
                }
            }
            if data.is_empty() {
                continue;
            }
            let hdr_len = header_end.unwrap_or(data.len());
            let raw = String::from_utf8_lossy(&data[..hdr_len]);
            let first_line = raw.lines().next().unwrap_or("");
            let mut parts = first_line.split_whitespace();
            let method = parts.next().unwrap_or("");
            let path = parts.next().unwrap_or("");

            let has_bearer = raw
                .to_ascii_lowercase()
                .contains("authorization: bearer pat_enterprise_999");
            let has_admin = raw
                .to_ascii_lowercase()
                .contains("x-admin-key: secret-admin");

            let mut st = server_state.lock().unwrap();
            if has_bearer {
                st.saw_bearer = true;
            }

            if method == "GET" && path.starts_with("/api/search") {
                let body = r#"{"results":[{"slug":"hub-demo","name":"hub-demo","one_line_value_zh":"托管演示","one_line_value_en":"Hosted demo skill","description_zh":"演示","description_en":"Demo","source_type":"hosted","source":"hosted","tags":["demo"],"install_count":5,"ai_score":91.0,"security_risk":"safe","has_package":true}],"method":"hybrid"}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            } else if method == "POST" && path == "/api/admin/skills/upload" {
                if has_admin {
                    st.saw_admin_publish = true;
                    let body = format!(
                        r#"{{"slug":"hub-demo","content_hash":"{}","files":["SKILL.md"],"message":"stored"}}"#,
                        st.sha
                    );
                    let resp = format!(
                        "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else {
                    let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 23\r\nConnection: close\r\n\r\n{\"error\":\"invalid key\"}");
                }
            } else if method == "GET" && path == "/api/skills/hub-demo/download" {
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/gzip\r\nX-Content-SHA256: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    st.sha,
                    st.tar_bytes.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&st.tar_bytes);
            } else if method == "GET" && path == "/api/skills/hub-demo" {
                let body = format!(
                    r#"{{"slug":"hub-demo","name":"hub-demo","content_hash":"{}","has_package":true,"security_risk":"safe","ai_score":91.0}}"#,
                    st.sha
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            } else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    });

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let cfg_home = home.join(".x-skill");
    let project = tmp.path().join("project");
    let local_pkg = tmp.path().join("publish-src");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&project).unwrap();
    create_skill_dir(&local_pkg, "hub-demo", "Hosted hub demo", "# Hub v1");

    // 1. Without hub_url configured, `find` fails with clear guidance
    x_skill(&home, &cfg_home)
        .args(["find", "demo"])
        .current_dir(&project)
        .assert()
        .failure()
        .stderr(predicate::str::contains("Skill Hub URL is not configured"));

    // 2. Configure Hub URL + PAT token
    let hub_url = format!("http://{addr}");
    x_skill(&home, &cfg_home)
        .args([
            "config",
            "--hub-url",
            &hub_url,
            "--hub-token",
            "pat_enterprise_999",
        ])
        .current_dir(&project)
        .assert()
        .success();

    // 3. `find` queries mock Hub with Bearer token
    x_skill(&home, &cfg_home)
        .args(["find", "demo", "--risk", "safe"])
        .current_dir(&project)
        .assert()
        .success()
        .stdout(predicate::str::contains("x-skill add hub:hub-demo"));

    // 4. `publish` uploads local skill package with admin key
    x_skill(&home, &cfg_home)
        .args([
            "publish",
            &local_pkg.to_string_lossy(),
            "--slug",
            "hub-demo",
            "--admin-key",
            "secret-admin",
        ])
        .current_dir(&project)
        .assert()
        .success()
        .stdout(predicate::str::contains("x-skill add hub:hub-demo"));

    // 5. `add hub:hub-demo` downloads, verifies SHA-256, and installs
    x_skill(&home, &cfg_home)
        .args(["add", "hub:hub-demo", "-a", "claude-code", "-y"])
        .current_dir(&project)
        .assert()
        .success();
    let v1_installed =
        fs::read_to_string(project.join(".claude/skills/hub-demo/SKILL.md")).unwrap();
    assert!(v1_installed.contains("# Hub v1"));

    // 6. Publish v2 on mock Hub -> `check` detects update -> `update` upgrades cleanly
    {
        let mut st = state.lock().unwrap();
        st.tar_bytes = v2_tar;
        st.sha = v2_sha;
    }

    x_skill(&home, &cfg_home)
        .arg("check")
        .current_dir(&project)
        .assert()
        .success()
        .stderr(predicate::str::contains("has updates"));

    x_skill(&home, &cfg_home)
        .arg("update")
        .current_dir(&project)
        .assert()
        .success()
        .stderr(predicate::str::contains("Updated hub-demo"));

    let v2_installed =
        fs::read_to_string(project.join(".claude/skills/hub-demo/SKILL.md")).unwrap();
    assert!(v2_installed.contains("# Hub v2"));

    // 7. Wipe and restore from ./skills-lock.json via `x-skill install`
    fs::remove_dir_all(project.join(".agents")).unwrap();
    fs::remove_dir_all(project.join(".claude")).unwrap();
    x_skill(&home, &cfg_home)
        .arg("install")
        .current_dir(&project)
        .assert()
        .success()
        .stderr(predicate::str::contains("Restored hub-demo"));
    assert!(project.join(".claude/skills/hub-demo/SKILL.md").is_file());

    let st = state.lock().unwrap();
    assert!(
        st.saw_bearer,
        "expected Bearer token header on Hub requests"
    );
    assert!(st.saw_admin_publish, "expected X-Admin-Key on publish");
}
