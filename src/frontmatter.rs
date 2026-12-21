use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct SkillFrontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub metadata: Option<HashMap<String, serde_json::Value>>,
}

/// Extract YAML frontmatter from SKILL.md content (supports both LF and CRLF).
/// Returns `(frontmatter, body)` if valid frontmatter is present.
pub fn extract_frontmatter(content: &str) -> Option<(SkillFrontmatter, String)> {
    let normalized = content.replace("\r\n", "\n");
    let trimmed = normalized.trim_start();
    let rest = trimmed.strip_prefix("---\n")?;

    // Find closing `---` on its own line (followed by `\n` or EOF).
    let (yaml_str, body) = if let Some(idx) = rest.find("\n---\n") {
        (&rest[..idx], &rest[idx + 5..])
    } else if let Some(stripped) = rest.strip_suffix("\n---") {
        (stripped, "")
    } else if rest.trim() == "---" {
        ("", "")
    } else {
        return None;
    };

    let fm: SkillFrontmatter = serde_yml::from_str(yaml_str).ok()?;
    Some((fm, body.trim_start_matches('\n').to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_frontmatter() {
        let input = "---\nname: my-skill\ndescription: A test skill\n---\n# Body";
        let (fm, body) = extract_frontmatter(input).unwrap();
        assert_eq!(fm.name.as_deref(), Some("my-skill"));
        assert_eq!(fm.description.as_deref(), Some("A test skill"));
        assert_eq!(body, "# Body");
    }

    #[test]
    fn test_crlf_frontmatter() {
        let input = "---\r\nname: win-skill\r\ndescription: CRLF test\r\n---\r\n# Win";
        let (fm, body) = extract_frontmatter(input).unwrap();
        assert_eq!(fm.name.as_deref(), Some("win-skill"));
        assert_eq!(body, "# Win");
    }

    #[test]
    fn test_closing_fence_at_eof() {
        let input = "---\nname: eof-skill\ndescription: No body\n---";
        let (fm, body) = extract_frontmatter(input).unwrap();
        assert_eq!(fm.name.as_deref(), Some("eof-skill"));
        assert_eq!(body, "");
    }

    #[test]
    fn test_no_frontmatter() {
        assert!(extract_frontmatter("# Just a heading").is_none());
    }

    #[test]
    fn test_malformed_yaml() {
        let input = "---\n: broken yaml [[\n---\nbody";
        assert!(extract_frontmatter(input).is_none());
    }

    #[test]
    fn test_with_metadata() {
        let input = "---\nname: test\ndescription: d\nmetadata:\n  internal: true\n---\ncontent";
        let (fm, _) = extract_frontmatter(input).unwrap();
        let meta = fm.metadata.unwrap();
        assert_eq!(meta.get("internal").and_then(|v| v.as_bool()), Some(true));
    }
}
