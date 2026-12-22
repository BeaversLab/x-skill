use crate::config::expand_tilde;
use crate::error::XSkillError;
use crate::types::{ParsedSource, SourceType};
use regex::Regex;
use std::sync::LazyLock;

static RE_GITHUB_PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^github:(.+)$").unwrap());
static RE_GITLAB_PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^gitlab:(.+)$").unwrap());
static RE_GITHUB_TREE_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https?://github\.com/([^/]+)/([^/]+)/tree/([^/]+)/(.+)$").unwrap()
});
static RE_GITHUB_TREE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^https?://github\.com/([^/]+)/([^/]+)/tree/([^/]+)/?$").unwrap());
static RE_GITHUB_REPO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^https?://github\.com/([^/]+)/([^/]+?)(?:\.git)?/?$").unwrap());
static RE_GITLAB_TREE_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(https?)://([^/]+)/(.+?)/-/tree/([^/]+)/(.+)$").unwrap());
static RE_GITLAB_TREE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(https?)://([^/]+)/(.+?)/-/tree/([^/]+)/?$").unwrap());
static RE_GITLAB_REPO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^https?://gitlab\.com/(.+?)(?:\.git)?/?$").unwrap());
static RE_SSH_GIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:git@[^:]+:.+|ssh://.+)$").unwrap());
static RE_AT_SKILL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([^/\s:]+)/([^/\s@:]+)@([^/\s]+)$").unwrap());
static RE_SHORTHAND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([^/\s:]+)/([^/\s:]+)(?:/(.+))?$").unwrap());
static RE_WINDOWS_ABS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z]:[/\\]").unwrap());

/// Parse a user-supplied source string into a structured `ParsedSource`.
pub fn parse_source(input: &str) -> Result<ParsedSource, XSkillError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(XSkillError::InvalidSource(input.to_string()));
    }

    // 0. hub:collection/<slug> or hub:<slug> from configured Skill Hub
    if let Some(rest) = input.strip_prefix("hub:") {
        let rest = rest.trim();
        if let Some(coll_slug) = rest.strip_prefix("collection/") {
            let coll_slug = coll_slug.trim();
            if coll_slug.is_empty()
                || coll_slug.contains('/')
                || coll_slug.contains('\\')
                || coll_slug.contains("..")
                || coll_slug.chars().any(char::is_whitespace)
            {
                return Err(XSkillError::InvalidSource(input.to_string()));
            }
            return Ok(ParsedSource {
                source_type: SourceType::HubCollection,
                url: coll_slug.to_string(),
                ..Default::default()
            });
        }
        let slug = rest;
        if slug.is_empty()
            || slug.contains('/')
            || slug.contains('\\')
            || slug.contains("..")
            || slug.chars().any(char::is_whitespace)
        {
            return Err(XSkillError::InvalidSource(input.to_string()));
        }
        return Ok(ParsedSource {
            source_type: SourceType::Hub,
            url: slug.to_string(),
            ..Default::default()
        });
    }

    // 1. github: prefix
    if let Some(caps) = RE_GITHUB_PREFIX.captures(input) {
        return parse_source(caps.get(1).unwrap().as_str());
    }

    // 2. gitlab: prefix
    if let Some(caps) = RE_GITLAB_PREFIX.captures(input) {
        let rest = caps.get(1).unwrap().as_str();
        if let Some((repo_part, skill)) = rest.split_once('@') {
            let mut parsed = parse_source(&format!("https://gitlab.com/{repo_part}"))?;
            if !skill.is_empty() {
                parsed.skill_filter = Some(skill.to_string());
            }
            return Ok(parsed);
        }
        return parse_source(&format!("https://gitlab.com/{rest}"));
    }

    // 3. Local paths
    if is_local_path(input) {
        let expanded = expand_tilde(input);
        let resolved = std::path::absolute(&expanded).unwrap_or(expanded);
        return Ok(ParsedSource {
            source_type: SourceType::Local,
            url: resolved.to_string_lossy().into_owned(),
            local_path: Some(resolved),
            ..Default::default()
        });
    }

    // 4. GitHub tree URL with subpath
    if let Some(caps) = RE_GITHUB_TREE_PATH.captures(input) {
        let owner = caps.get(1).unwrap().as_str();
        let repo = caps.get(2).unwrap().as_str().trim_end_matches(".git");
        let ref_branch = caps.get(3).unwrap().as_str();
        let subpath = sanitize_subpath(caps.get(4).unwrap().as_str())?;
        return Ok(ParsedSource {
            source_type: SourceType::Github,
            url: format!("https://github.com/{owner}/{repo}.git"),
            ref_branch: Some(ref_branch.to_string()),
            subpath: Some(subpath),
            ..Default::default()
        });
    }

    // 5. GitHub tree URL (branch only)
    if let Some(caps) = RE_GITHUB_TREE.captures(input) {
        let owner = caps.get(1).unwrap().as_str();
        let repo = caps.get(2).unwrap().as_str().trim_end_matches(".git");
        let ref_branch = caps.get(3).unwrap().as_str();
        return Ok(ParsedSource {
            source_type: SourceType::Github,
            url: format!("https://github.com/{owner}/{repo}.git"),
            ref_branch: Some(ref_branch.to_string()),
            ..Default::default()
        });
    }

    // 6. GitHub repo URL
    if let Some(caps) = RE_GITHUB_REPO.captures(input) {
        let owner = caps.get(1).unwrap().as_str();
        let repo = caps.get(2).unwrap().as_str();
        return Ok(ParsedSource {
            source_type: SourceType::Github,
            url: format!("https://github.com/{owner}/{repo}.git"),
            ..Default::default()
        });
    }

    // 7. GitLab tree URL with subpath (any host, including self-hosted enterprise GitLab)
    if let Some(caps) = RE_GITLAB_TREE_PATH.captures(input) {
        let protocol = caps.get(1).unwrap().as_str();
        let hostname = caps.get(2).unwrap().as_str();
        let repo_path = caps.get(3).unwrap().as_str().trim_end_matches(".git");
        let ref_branch = caps.get(4).unwrap().as_str();
        let subpath = sanitize_subpath(caps.get(5).unwrap().as_str())?;
        if hostname != "github.com" {
            return Ok(ParsedSource {
                source_type: SourceType::Gitlab,
                url: format!("{protocol}://{hostname}/{repo_path}.git"),
                ref_branch: Some(ref_branch.to_string()),
                subpath: Some(subpath),
                ..Default::default()
            });
        }
    }

    // 8. GitLab tree URL (branch only, any host)
    if let Some(caps) = RE_GITLAB_TREE.captures(input) {
        let protocol = caps.get(1).unwrap().as_str();
        let hostname = caps.get(2).unwrap().as_str();
        let repo_path = caps.get(3).unwrap().as_str().trim_end_matches(".git");
        let ref_branch = caps.get(4).unwrap().as_str();
        if hostname != "github.com" {
            return Ok(ParsedSource {
                source_type: SourceType::Gitlab,
                url: format!("{protocol}://{hostname}/{repo_path}.git"),
                ref_branch: Some(ref_branch.to_string()),
                ..Default::default()
            });
        }
    }

    // 9. GitLab.com repo URL
    if let Some(caps) = RE_GITLAB_REPO.captures(input) {
        let repo_path = caps.get(1).unwrap().as_str();
        if repo_path.contains('/') {
            return Ok(ParsedSource {
                source_type: SourceType::Gitlab,
                url: format!("https://gitlab.com/{repo_path}.git"),
                ..Default::default()
            });
        }
    }

    // 10. SSH Git URL (github, gitlab, enterprise self-hosted git)
    if RE_SSH_GIT.is_match(input) {
        return Ok(ParsedSource {
            source_type: SourceType::Git,
            url: input.to_string(),
            ..Default::default()
        });
    }

    // 11. Generic HTTP(S) / file:// Git URL (self-hosted Gitea, Codeup, Bitbucket, local file://)
    if input.starts_with("https://") || input.starts_with("http://") || input.starts_with("file://")
    {
        return Ok(ParsedSource {
            source_type: SourceType::Git,
            url: input.to_string(),
            ..Default::default()
        });
    }

    // 12. GitHub shorthand with @skill filter: owner/repo@skill
    if let Some(caps) = RE_AT_SKILL.captures(input) {
        if !input.starts_with('.') && !input.starts_with('/') {
            let owner = caps.get(1).unwrap().as_str();
            let repo = caps.get(2).unwrap().as_str();
            let skill_filter = caps.get(3).unwrap().as_str();
            return Ok(ParsedSource {
                source_type: SourceType::Github,
                url: format!("https://github.com/{owner}/{repo}.git"),
                skill_filter: Some(skill_filter.to_string()),
                ..Default::default()
            });
        }
    }

    // 13. GitHub shorthand: owner/repo or owner/repo/subpath
    if let Some(caps) = RE_SHORTHAND.captures(input) {
        if !input.starts_with('.') && !input.starts_with('/') {
            let owner = caps.get(1).unwrap().as_str();
            let repo = caps.get(2).unwrap().as_str();
            let subpath = match caps.get(3) {
                Some(m) => Some(sanitize_subpath(m.as_str())?),
                None => None,
            };
            return Ok(ParsedSource {
                source_type: SourceType::Github,
                url: format!("https://github.com/{owner}/{repo}.git"),
                subpath,
                ..Default::default()
            });
        }
    }

    Err(XSkillError::InvalidSource(input.to_string()))
}

fn is_local_path(input: &str) -> bool {
    std::path::Path::new(input).is_absolute()
        || input.starts_with("./")
        || input.starts_with("../")
        || input.starts_with("~/")
        || input == "."
        || input == ".."
        || RE_WINDOWS_ABS.is_match(input)
}

pub fn sanitize_subpath(subpath: &str) -> Result<String, XSkillError> {
    let trimmed = subpath.trim_matches('/');
    let normalized = trimmed.replace('\\', "/");
    for segment in normalized.split('/') {
        if segment == ".." {
            return Err(XSkillError::PathTraversal(subpath.to_string()));
        }
    }
    Ok(normalized)
}

/// Human-friendly display string for a parsed source.
pub fn display_source(parsed: &ParsedSource) -> String {
    match parsed.source_type {
        SourceType::Local => parsed
            .local_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| parsed.url.clone()),
        SourceType::Github => parsed
            .url
            .strip_prefix("https://github.com/")
            .map(|s| s.trim_end_matches(".git").to_string())
            .unwrap_or_else(|| parsed.url.clone()),
        SourceType::Gitlab | SourceType::Git => parsed.url.clone(),
        SourceType::Hub => format!("hub:{}", parsed.url),
        SourceType::HubCollection => format!("hub:collection/{}", parsed.url),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_github_prefix() {
        let p = parse_source("github:owner/repo").unwrap();
        assert_eq!(p.source_type, SourceType::Github);
        assert_eq!(p.url, "https://github.com/owner/repo.git");
    }

    #[test]
    fn test_gitlab_prefix_and_at_skill() {
        let p = parse_source("gitlab:org/team/repo@my-skill").unwrap();
        assert_eq!(p.source_type, SourceType::Gitlab);
        assert_eq!(p.url, "https://gitlab.com/org/team/repo.git");
        assert_eq!(p.skill_filter.as_deref(), Some("my-skill"));
    }

    #[test]
    fn test_local_paths() {
        assert_eq!(
            parse_source("/tmp/my-skill").unwrap().source_type,
            SourceType::Local
        );
        assert_eq!(
            parse_source("./my-skill").unwrap().source_type,
            SourceType::Local
        );
        assert_eq!(parse_source(".").unwrap().source_type, SourceType::Local);
        assert_eq!(
            parse_source("~/skills").unwrap().source_type,
            SourceType::Local
        );
    }

    #[test]
    fn test_github_tree_with_path() {
        let p = parse_source("https://github.com/owner/repo/tree/main/skills/my-skill").unwrap();
        assert_eq!(p.source_type, SourceType::Github);
        assert_eq!(p.url, "https://github.com/owner/repo.git");
        assert_eq!(p.ref_branch.as_deref(), Some("main"));
        assert_eq!(p.subpath.as_deref(), Some("skills/my-skill"));
    }

    #[test]
    fn test_self_hosted_gitlab_tree() {
        let p =
            parse_source("https://git.corp.internal/platform/skills/-/tree/v2/ops/k8s").unwrap();
        assert_eq!(p.source_type, SourceType::Gitlab);
        assert_eq!(p.url, "https://git.corp.internal/platform/skills.git");
        assert_eq!(p.ref_branch.as_deref(), Some("v2"));
        assert_eq!(p.subpath.as_deref(), Some("ops/k8s"));
    }

    #[test]
    fn test_ssh_and_self_hosted_git() {
        let ssh = parse_source("git@git.corp.internal:team/skills.git").unwrap();
        assert_eq!(ssh.source_type, SourceType::Git);
        assert_eq!(ssh.url, "git@git.corp.internal:team/skills.git");

        let https = parse_source("https://gitea.internal/team/skills.git").unwrap();
        assert_eq!(https.source_type, SourceType::Git);
    }

    #[test]
    fn test_shorthand_and_traversal_rejected() {
        let p = parse_source("owner/repo@my-skill").unwrap();
        assert_eq!(p.skill_filter.as_deref(), Some("my-skill"));

        assert!(parse_source("owner/repo/../../etc/passwd").is_err());
        assert!(parse_source("not-a-valid-source").is_err());
        assert!(parse_source("").is_err());
    }

    #[test]
    fn test_hub_source_parsing() {
        let p = parse_source("hub:code-review").unwrap();
        assert_eq!(p.source_type, SourceType::Hub);
        assert_eq!(p.url, "code-review");
        assert_eq!(display_source(&p), "hub:code-review");

        let c = parse_source("hub:collection/ask-matt").unwrap();
        assert_eq!(c.source_type, SourceType::HubCollection);
        assert_eq!(c.url, "ask-matt");
        assert_eq!(display_source(&c), "hub:collection/ask-matt");

        assert!(parse_source("hub:").is_err());
        assert!(parse_source("hub:collection/").is_err());
        assert!(parse_source("hub:../evil").is_err());
        assert!(parse_source("hub:a/b").is_err());
    }
}
