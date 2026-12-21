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
