use crate::config::AppConfig;
use crate::hub::{HubClient, HubSkillSummary};
use crate::i18n;
use crate::output;
use crate::t;
use console::style;

pub fn run(
    query: Option<&str>,
    tag: Option<&str>,
    risk: Option<&str>,
    limit: usize,
    json: bool,
    cfg: &AppConfig,
) -> anyhow::Result<()> {
    if !json {
        output::show_logo();
        println!();
    }

    let hub = HubClient::from_config(cfg)?;

    let spinner = if !json {
        let sp = cliclack::spinner();
        sp.start(t!("hub_searching", "hub" => hub.base_url()));
        Some(sp)
    } else {
        None
    };

    let resp = match hub.search(query, tag, risk, limit) {
        Ok(r) => r,
        Err(e) => {
            if let Some(sp) = spinner {
                sp.error(t!("hub_search_failed"));
            }
            return Err(e);
        }
    };

    if json {
        println!("{}", serde_json::to_string_pretty(&resp)?);
        return Ok(());
    }

    if resp.results.is_empty() {
        if let Some(sp) = spinner {
            sp.stop(t!("hub_no_results"));
        }
        return Ok(());
    }

    if let Some(sp) = spinner {
        sp.stop(t!("hub_results_found", "count" => resp.results.len(), "method" => &resp.method));
    }
    println!();

    let zh = i18n::is_zh();
    for item in &resp.results {
        print_skill_result(item, zh);
    }

    Ok(())
}

fn print_skill_result(s: &HubSkillSummary, zh: bool) {
    let score_badge = s
        .ai_score
        .map(|v| format!(" {}", style(format!("★ {:.0}", v)).yellow()))
        .unwrap_or_default();

    let risk_badge = match s.security_risk.as_str() {
        "safe" => format!(" {}", style("[safe]").green()),
        "low" => format!(" {}", style("[low]").cyan()),
        "medium" => format!(" {}", style("[medium]").yellow()),
        "high" => format!(" {}", style("[high]").red()),
        _ => String::new(),
    };

    println!(
        "  {} {}{}{}",
        style("•").green(),
        style(&s.name).bold(),
        score_badge,
        risk_badge
    );

    let summary = pick_localized(&s.one_line_value_zh, &s.one_line_value_en, zh);
    let desc = pick_localized(&s.description_zh, &s.description_en, zh);
    if !summary.is_empty() {
        println!("    {}", summary);
    } else if !desc.is_empty() {
        println!("    {}", style(desc).dim());
    }

    if !s.tags.is_empty() {
        println!("    {}", style(format!("#{}", s.tags.join(" #"))).dim());
    }

    let install_cmd = if s.has_package || s.source_type == "hosted" {
        format!("x-skill add hub:{}", s.slug)
    } else {
        format!("x-skill add {}", s.source)
    };
    println!("    {}", style(install_cmd).cyan());
    println!();
}

fn pick_localized<'a>(zh: &'a str, en: &'a str, prefer_zh: bool) -> &'a str {
    if prefer_zh {
        if !zh.is_empty() {
            zh
        } else {
            en
        }
    } else if !en.is_empty() {
        en
    } else {
        zh
    }
}
