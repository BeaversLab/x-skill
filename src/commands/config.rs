use crate::config::{load_config, normalize_lang, save_config};
use crate::i18n;
use crate::output;
use crate::prompts;
use crate::t;
use crate::types::InstallMode;

pub fn run(
    show: bool,
    lang: Option<&str>,
    mode: Option<&str>,
    hub_url: Option<&str>,
    hub_token: Option<&str>,
) -> anyhow::Result<()> {
    let mut cfg = load_config();

    if show {
        println!("{}", serde_json::to_string_pretty(&cfg)?);
        return Ok(());
    }

    let has_flags = lang.is_some() || mode.is_some() || hub_url.is_some() || hub_token.is_some();

    if has_flags {
        if let Some(l) = lang {
            let normalized = normalize_lang(l)
                .ok_or_else(|| anyhow::anyhow!("unsupported language '{l}' (expected: en, zh)"))?;
            cfg.language = Some(normalized.to_string());
            i18n::set_lang(normalized);
        }

        if let Some(m) = mode {
            let parsed = match m.to_ascii_lowercase().as_str() {
                "symlink" => InstallMode::Symlink,
                "copy" => InstallMode::Copy,
                _ => anyhow::bail!("unsupported install mode '{m}' (expected: symlink, copy)"),
            };
            cfg.default_mode = Some(parsed);
        }

        if let Some(url) = hub_url {
            let trimmed = url.trim();
            if trimmed.is_empty() {
                cfg.hub_url = None;
            } else {
                cfg.hub_url = Some(trimmed.trim_end_matches('/').to_string());
            }
        }

        if let Some(tok) = hub_token {
            let trimmed = tok.trim();
            if trimmed.is_empty() {
                cfg.hub_token = None;
            } else {
                cfg.hub_token = Some(trimmed.to_string());
            }
        }

        save_config(&cfg)?;
        cliclack::log::success(
            t!("config_saved", "path" => crate::config::config_path().display()),
        )?;
        return Ok(());
    }

    if !prompts::is_interactive() {
        println!("{}", serde_json::to_string_pretty(&cfg)?);
        return Ok(());
    }

    output::show_logo();
    println!();

    let selected_lang: &str = cliclack::select("Language / 语言")
        .item("en", "English", "")
        .item("zh", "中文", "")
        .initial_value(i18n::lang())
        .interact()?;

    cfg.language = Some(selected_lang.to_string());
    i18n::set_lang(selected_lang);

    let default_mode: &str = cliclack::select(t!("config_mode_prompt"))
        .item("symlink", t!("method_symlink"), t!("method_symlink_hint"))
        .item("copy", t!("method_copy"), t!("method_copy_hint"))
        .initial_value(match cfg.default_mode {
            Some(InstallMode::Copy) => "copy",
            _ => "symlink",
        })
        .interact()?;

    cfg.default_mode = Some(if default_mode == "copy" {
        InstallMode::Copy
    } else {
        InstallMode::Symlink
    });

    save_config(&cfg)?;
    cliclack::log::success(t!("config_saved", "path" => crate::config::config_path().display()))?;

    Ok(())
}
