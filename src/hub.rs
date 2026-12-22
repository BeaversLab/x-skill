use crate::config::{resolve_hub_token, resolve_hub_url, AppConfig};
use crate::constants::SKILL_MD;
use crate::error::XSkillError;
use crate::skills::{compute_dir_hash, list_skill_files};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

const MAX_PACKAGE_BYTES: usize = 50 * 1024 * 1024; // 50 MB safety cap

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubSkillSummary {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description_zh: String,
    #[serde(default)]
    pub description_en: String,
    #[serde(default)]
    pub one_line_value_zh: String,
    #[serde(default)]
    pub one_line_value_en: String,
    #[serde(default)]
    pub source_type: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub install_count: i64,
    #[serde(default)]
    pub ai_score: Option<f64>,
    #[serde(default)]
    pub security_risk: String,
    #[serde(default)]
    pub has_package: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubSearchResponse {
    #[serde(default)]
    pub results: Vec<HubSkillSummary>,
    #[serde(default)]
    pub method: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubSkillDetail {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub content_hash: String,
    #[serde(default)]
    pub has_package: bool,
    #[serde(default)]
    pub security_risk: String,
    #[serde(default)]
    pub ai_score: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishResponse {
    pub slug: String,
    #[serde(default)]
    pub content_hash: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub task_id: Option<i64>,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubCollectionSkillItem {
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub role_zh: String,
    #[serde(default)]
    pub role_en: String,
    pub skill: HubSkillSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubCollection {
    pub slug: String,
    #[serde(default)]
    pub name_zh: String,
    #[serde(default)]
    pub name_en: String,
    #[serde(default)]
    pub skills: Vec<HubCollectionSkillItem>,
}

/// An unpacked hosted skill package backed by an RAII `TempDir`.
pub struct DownloadedPackage {
    _temp: tempfile::TempDir,
    pub path: PathBuf,
    pub content_hash: String,
}

pub struct HubClient {
    base_url: String,
    token: Option<String>,
    agent: ureq::Agent,
}

impl HubClient {
    pub fn from_config(cfg: &AppConfig) -> Result<Self, XSkillError> {
        let base_url = resolve_hub_url(cfg).ok_or(XSkillError::HubNotConfigured)?;
        let token = resolve_hub_token(cfg);
        Ok(Self::new(base_url, token))
    }

    pub fn new(base_url: String, token: Option<String>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .user_agent(concat!("x-skill/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            token,
            agent,
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn apply_auth(&self, req: ureq::Request) -> ureq::Request {
        if let Some(ref tok) = self.token {
            req.set("Authorization", &format!("Bearer {tok}"))
        } else {
            req
        }
    }

    pub fn search(
        &self,
        query: Option<&str>,
        tag: Option<&str>,
        risk: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<HubSearchResponse> {
        let mut params = vec![format!("limit={limit}")];
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(format!("q={}", percent_encode(q)));
        }
        if let Some(t) = tag.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(format!("tag={}", percent_encode(t)));
        }
        if let Some(r) = risk.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(format!("risk={}", percent_encode(r)));
        }

        let url = format!("{}/api/search?{}", self.base_url, params.join("&"));
        let req = self.apply_auth(self.agent.get(&url));
        let resp = map_ureq_err(req.call())?;
        let body: HubSearchResponse = resp
            .into_json()
            .map_err(|e| XSkillError::HubRequest(format!("invalid search response JSON: {e}")))?;
        Ok(body)
    }

    pub fn get_skill(&self, slug: &str) -> anyhow::Result<HubSkillDetail> {
        let url = format!("{}/api/skills/{}", self.base_url, percent_encode(slug));
        let req = self.apply_auth(self.agent.get(&url));
        let resp = map_ureq_err(req.call())?;
        let detail: HubSkillDetail = resp
            .into_json()
            .map_err(|e| XSkillError::HubRequest(format!("invalid skill response JSON: {e}")))?;
        Ok(detail)
    }

    /// Download a hosted `.tar.gz` skill package from the Hub, verify SHA-256 if provided,
    /// and safely unpack it into an RAII temporary directory.
    pub fn download_package(&self, slug: &str) -> anyhow::Result<DownloadedPackage> {
        let url = format!(
            "{}/api/skills/{}/download",
            self.base_url,
            percent_encode(slug)
        );
        let req = self.apply_auth(self.agent.get(&url));
        let resp = map_ureq_err(req.call())?;

        let expected_sha = resp
            .header("X-Content-SHA256")
            .map(|s| s.trim().to_string());

        let mut bytes = Vec::new();
        resp.into_reader()
            .take((MAX_PACKAGE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_PACKAGE_BYTES {
            return Err(XSkillError::HubRequest(
                "downloaded package exceeds maximum allowed size".into(),
            )
            .into());
        }

        let temp_dir = tempfile::Builder::new().prefix("x-skill-hub-").tempdir()?;
        unpack_tar_gz_safely(&bytes, temp_dir.path())?;

        let actual_sha = compute_dir_hash(temp_dir.path())?;
        if let Some(expected) = expected_sha.filter(|s| !s.is_empty()) {
            if !expected.eq_ignore_ascii_case(&actual_sha) {
                return Err(XSkillError::HubRequest(format!(
                    "package integrity check failed (expected {expected}, got {actual_sha})"
                ))
                .into());
            }
        }

        let path = temp_dir.path().to_path_buf();
        Ok(DownloadedPackage {
            _temp: temp_dir,
            path,
            content_hash: actual_sha,
        })
    }

    /// Pack a local skill directory into `.tar.gz` and upload it to `POST /api/admin/skills/upload`.
    pub fn publish_package(
        &self,
        skill_dir: &Path,
        slug: Option<&str>,
        name: Option<&str>,
        admin_key: Option<&str>,
    ) -> anyhow::Result<PublishResponse> {
        if !skill_dir.join(SKILL_MD).is_file() {
            anyhow::bail!("SKILL.md not found in {}", skill_dir.display());
        }

        let archive_bytes = pack_dir_to_tar_gz(skill_dir)?;
        let boundary = "----xskillBoundary7MA4YWxkTrZu0gW";
        let mut body = Vec::new();

        if let Some(s) = slug.map(str::trim).filter(|s| !s.is_empty()) {
            append_form_field(&mut body, boundary, "slug", s);
        }
        if let Some(n) = name.map(str::trim).filter(|s| !s.is_empty()) {
            append_form_field(&mut body, boundary, "name", n);
        }

        let filename = format!(
            "{}.tar.gz",
            slug.or(name).unwrap_or("skill").replace(['/', '\\'], "-")
        );
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n\
                 Content-Type: application/gzip\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(&archive_bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let url = format!("{}/api/admin/skills/upload", self.base_url);
        let mut req = self.apply_auth(self.agent.post(&url));
        req = req.set(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        );
        if let Some(key) = admin_key.map(str::trim).filter(|s| !s.is_empty()) {
            req = req.set("X-Admin-Key", key);
        }

        let resp = map_ureq_err(req.send_bytes(&body))?;
        let parsed: PublishResponse = resp
            .into_json()
            .map_err(|e| XSkillError::HubRequest(format!("invalid publish response JSON: {e}")))?;
        Ok(parsed)
    }

    pub fn get_collection(&self, slug: &str) -> anyhow::Result<HubCollection> {
        let url = format!("{}/api/collections/{}", self.base_url, percent_encode(slug));
        let req = self.apply_auth(self.agent.get(&url));
        let resp = map_ureq_err(req.call())?;
        let coll: HubCollection = resp.into_json().map_err(|e| {
            XSkillError::HubRequest(format!("invalid collection response JSON: {e}"))
        })?;
        Ok(coll)
    }

    /// Upload a curated showcase overlay (YAML or JSON) for any skill (hosted or external Git).
    pub fn update_showcase(
        &self,
        slug: &str,
        content: &[u8],
        is_yaml: bool,
        admin_key: Option<&str>,
    ) -> anyhow::Result<()> {
        let url = format!(
            "{}/api/admin/skills/{}/showcase",
            self.base_url,
            percent_encode(slug)
        );
        let ct = if is_yaml {
            "application/yaml"
        } else {
            "application/json"
        };
        let mut req = self
            .apply_auth(self.agent.put(&url))
            .set("Content-Type", ct);
        if let Some(key) = admin_key.map(str::trim).filter(|s| !s.is_empty()) {
            req = req.set("X-Admin-Key", key);
        }
        let _ = map_ureq_err(req.send_bytes(content))?;
        Ok(())
    }

    /// Upload a demo/preview image and attach it to a skill's curated showcase.
    pub fn upload_media(
        &self,
        slug: &str,
        image_path: &Path,
        caption_zh: Option<&str>,
        caption_en: Option<&str>,
        admin_key: Option<&str>,
    ) -> anyhow::Result<String> {
        let image_bytes = fs::read(image_path)?;
        let filename = image_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("demo.png");

        let boundary = "----xskillMediaBoundary9KA2";
        let mut body = Vec::new();
        if let Some(c) = caption_zh.map(str::trim).filter(|s| !s.is_empty()) {
            append_form_field(&mut body, boundary, "caption_zh", c);
        }
        if let Some(c) = caption_en.map(str::trim).filter(|s| !s.is_empty()) {
            append_form_field(&mut body, boundary, "caption_en", c);
        }
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n\
                 Content-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(&image_bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let url = format!(
            "{}/api/admin/skills/{}/media",
            self.base_url,
            percent_encode(slug)
        );
        let mut req = self.apply_auth(self.agent.post(&url)).set(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        );
        if let Some(key) = admin_key.map(str::trim).filter(|s| !s.is_empty()) {
            req = req.set("X-Admin-Key", key);
        }
        let resp = map_ureq_err(req.send_bytes(&body))?;
        let val: serde_json::Value = resp.into_json()?;
        Ok(val
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or(filename)
            .to_string())
    }
}

pub fn pack_dir_to_tar_gz(skill_dir: &Path) -> anyhow::Result<Vec<u8>> {
    let files = list_skill_files(skill_dir);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    {
        let mut tar_builder = tar::Builder::new(&mut encoder);
        for rel in &files {
            let abs = skill_dir.join(rel);
            let data = fs::read(&abs)?;
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar_builder.append_data(&mut header, rel, data.as_slice())?;
        }
        tar_builder.finish()?;
    }
    Ok(encoder.finish()?)
}

pub fn unpack_tar_gz_safely(data: &[u8], dest_dir: &Path) -> anyhow::Result<()> {
    let decoder = GzDecoder::new(data);
    let mut archive = tar::Archive::new(decoder);
    let mut total_bytes = 0usize;

    for entry_res in archive.entries()? {
        let mut entry = entry_res?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let rel = entry.path()?.into_owned();
        if !is_safe_archive_rel_path(&rel) {
            return Err(XSkillError::PathTraversal(rel.display().to_string()).into());
        }

        let target = dest_dir.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }

        let mut buf = Vec::new();
        entry
            .by_ref()
            .take((MAX_PACKAGE_BYTES - total_bytes + 1) as u64)
            .read_to_end(&mut buf)?;
        total_bytes += buf.len();
        if total_bytes > MAX_PACKAGE_BYTES {
            return Err(
                XSkillError::HubRequest("unpacked archive exceeds size limit".into()).into(),
            );
        }
        fs::write(&target, &buf)?;
    }

    Ok(())
}

fn is_safe_archive_rel_path(path: &Path) -> bool {
    if path.is_absolute() {
        return false;
    }
    for comp in path.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
            Component::CurDir | Component::Normal(_) => {}
        }
    }
    true
}

fn append_form_field(buf: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    buf.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
    );
}

fn map_ureq_err(res: Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, XSkillError> {
    match res {
        Ok(r) => Ok(r),
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            let detail = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
                .unwrap_or_else(|| body.trim().to_string());
            if detail.is_empty() {
                Err(XSkillError::HubRequest(format!("HTTP {code}")))
            } else {
                Err(XSkillError::HubRequest(format!("HTTP {code}: {detail}")))
            }
        }
        Err(ureq::Error::Transport(t)) => Err(XSkillError::HubRequest(t.to_string())),
    }
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pack_and_unpack_roundtrip_hash_matches() {
        let src = tempfile::tempdir().unwrap();
        fs::create_dir_all(src.path().join("scripts")).unwrap();
        fs::write(
            src.path().join("SKILL.md"),
            "---\nname: pack-test\ndescription: Pack test\n---\n# Pack\n",
        )
        .unwrap();
        fs::write(src.path().join("scripts/hello.sh"), "echo hi\n").unwrap();

        let h1 = compute_dir_hash(src.path()).unwrap();
        let bytes = pack_dir_to_tar_gz(src.path()).unwrap();

        let dest = tempfile::tempdir().unwrap();
        unpack_tar_gz_safely(&bytes, dest.path()).unwrap();

        let h2 = compute_dir_hash(dest.path()).unwrap();
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_safe_archive_rel_path_rejects_traversal() {
        assert!(is_safe_archive_rel_path(Path::new("SKILL.md")));
        assert!(is_safe_archive_rel_path(Path::new("scripts/run.sh")));
        assert!(!is_safe_archive_rel_path(Path::new("../evil.txt")));
        assert!(!is_safe_archive_rel_path(Path::new("/etc/passwd")));
    }
}
