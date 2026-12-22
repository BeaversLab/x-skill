use crate::config::AppConfig;
use crate::error::XSkillError;
use crate::hub::HubClient;
use crate::output;
use crate::t;
use console::style;
use std::path::PathBuf;

pub fn run(
    path: Option<&str>,
    slug: Option<&str>,
    name: Option<&str>,
    admin_key: Option<&str>,
    cfg: &AppConfig,
) -> anyhow::Result<()> {
    output::show_logo();
    println!();

    let dir = match path {
        Some(p) => PathBuf::from(p),
        None => std::env::current_dir()?,
    };
    if !dir.exists() {
        return Err(XSkillError::LocalPathNotFound(dir).into());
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
    let spinner = cliclack::spinner();
    spinner.start(t!("hub_publishing", "hub" => hub.base_url()));

    let resp = match hub.publish_package(&dir, slug, name, resolved_admin_key.as_deref()) {
        Ok(r) => {
            spinner.stop(t!("hub_publish_success", "slug" => style(&r.slug).bold()));
            r
        }
        Err(e) => {
            spinner.error(t!("hub_publish_failed"));
            return Err(e);
        }
    };

    println!();
    println!(
        "  {} {}",
        style(t!("hub_install_hint")).dim(),
        style(format!("x-skill add hub:{}", resp.slug)).cyan()
    );
    if !resp.content_hash.is_empty() {
        println!(
            "  {} {}",
            style("SHA-256:").dim(),
            &resp.content_hash[..resp.content_hash.len().min(12)]
        );
    }

    Ok(())
}
