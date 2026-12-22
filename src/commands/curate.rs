use crate::config::AppConfig;
use crate::error::XSkillError;
use crate::hub::HubClient;
use crate::output;
use crate::t;
use console::style;
use std::path::Path;

pub fn run(
    slug: &str,
    showcase_file: Option<&str>,
    image_file: Option<&str>,
    caption_zh: Option<&str>,
    caption_en: Option<&str>,
    admin_key: Option<&str>,
    cfg: &AppConfig,
) -> anyhow::Result<()> {
    output::show_logo();
    println!();

    if showcase_file.is_none() && image_file.is_none() {
        anyhow::bail!("specify --showcase <file.yaml|json> and/or --image <demo.png>");
    }

    let resolved_admin_key = admin_key
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| {
            std::env::var("X_SKILL_ADMIN_KEY")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        });

    let hub = HubClient::from_config(cfg)?;

    if let Some(sc_path) = showcase_file {
        let p = Path::new(sc_path);
        if !p.is_file() {
            return Err(XSkillError::LocalPathNotFound(p.to_path_buf()).into());
        }
        let bytes = std::fs::read(p)?;
        let is_yaml = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("yaml") || e.eq_ignore_ascii_case("yml"))
            .unwrap_or(false);

        hub.update_showcase(slug, &bytes, is_yaml, resolved_admin_key.as_deref())?;
        cliclack::log::success(t!("hub_curate_showcase_ok", "slug" => style(slug).bold()))?;
    }

    if let Some(img_path) = image_file {
        let p = Path::new(img_path);
        if !p.is_file() {
            return Err(XSkillError::LocalPathNotFound(p.to_path_buf()).into());
        }
        let url = hub.upload_media(
            slug,
            p,
            caption_zh,
            caption_en,
            resolved_admin_key.as_deref(),
        )?;
        cliclack::log::success(t!("hub_curate_media_ok", "url" => style(url).cyan()))?;
    }

    Ok(())
}
