#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod platform;
mod settings_ui;
mod ui_widgets;

use std::path::PathBuf;
use winimate_core::Config;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let config_path = parse_config_path(&args).unwrap_or_else(Config::default_path);

    if args.iter().any(|a| a == "--settings") {
        if let Err(err) = settings_ui::run_settings_window(config_path) {
            log::error!("Settings window failed: {err}");
            std::process::exit(1);
        }
        return;
    }

    if args.iter().any(|a| a == "--print-config-path") {
        println!("{}", config_path.display());
        return;
    }

    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("winimate - GPU window animations for Windows");
        println!("  winimate                Start daemon and open the Style Picker");
        println!("  winimate --background   Start daemon in tray only (no window)");
        println!("  winimate --settings     Open Style Picker window only");
        println!("  winimate --config PATH  Use a custom config.toml path");
        return;
    }

    let background = args.iter().any(|a| a == "--background" || a == "--minimized");
    if let Err(err) = platform::run_daemon(config_path, !background) {
        log::error!("winimate daemon exited with error: {err}");
        std::process::exit(1);
    }
}

fn parse_config_path(args: &[String]) -> Option<PathBuf> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--config" {
            return iter.next().map(PathBuf::from);
        }
        if let Some(rest) = arg.strip_prefix("--config=") {
            return Some(PathBuf::from(rest));
        }
    }
    None
}
