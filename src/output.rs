use crate::t;
use console::style;

pub fn show_banner() {
    show_logo();
    println!();
    println!("  {}", style(t!("banner_tagline")).dim());
    println!();
    println!(
        "  {} x-skill <command> [options]",
        style(t!("banner_usage")).bold()
    );
    println!();
    println!(
        "  {}      {}  x-skill add <source>",
        style("add").green().bold(),
        t!("banner_add")
    );
    println!(
        "  {}     {}  x-skill find [query]",
        style("find").green().bold(),
        t!("banner_find")
    );
    println!(
        "  {}  {}  x-skill publish [dir]",
        style("publish").green().bold(),
        t!("banner_publish")
    );
    println!(
        "  {}     {}  x-skill list [-g] [--json]",
        style("list").green().bold(),
        t!("banner_list")
    );
    println!(
        "  {}   {}  x-skill remove [skill]",
        style("remove").green().bold(),
        t!("banner_remove")
    );
    println!(
        "  {}    {}  x-skill check [-g]",
        style("check").green().bold(),
        t!("banner_check")
    );
    println!(
        "  {}   {}  x-skill update [skill] [-g]",
        style("update").green().bold(),
        t!("banner_update")
    );
    println!(
        "  {}  {}  x-skill install",
        style("install").green().bold(),
        t!("banner_install")
    );
    println!(
        "  {}   {}  x-skill config",
        style("config").green().bold(),
        t!("banner_config")
    );
    println!();
    println!(
        "  {}",
        t!("banner_more_info", "cmd" => style("x-skill --help").bold())
    );
}

pub fn show_logo() {
    let logo = r#"
  ██╗  ██╗      ███████╗██╗  ██╗██╗██╗     ██╗
  ╚██╗██╔╝      ██╔════╝██║ ██╔╝██║██║     ██║
   ╚███╔╝ █████╗███████╗█████╔╝ ██║██║     ██║
   ██╔██╗ ╚════╝╚════██║██╔═██╗ ██║██║     ██║
  ██╔╝ ██╗      ███████║██║  ██╗██║███████╗███████╗
  ╚═╝  ╚═╝      ╚══════╝╚═╝  ╚═╝╚═╝╚══════╝╚══════╝"#;
    println!("{}", style(logo).dim());
}
