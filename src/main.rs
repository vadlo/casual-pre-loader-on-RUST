#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Casual Pre-Loader — Rust rewrite.
mod core;
mod gui;

use core::config::Config;
use core::constants::{PROGRAM_NAME, VERSION};


fn main() {
    // ---- CLI parsing (subset of `core.config`, cappa-based in original) ----
    let mut portable = true;
    let mut update = true;
    let mut migrate_flag = true;
    let mut verbose = false;
    let mut profile: Option<String> = None;
    let mut subcommand: Option<String> = None;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--no-portable" | "-P" => portable = false,
            "--no-update" | "-U" => update = false,
            "--no-migrate" | "-M" => migrate_flag = false,
            "-v" | "--verbose" => verbose = true,
            "-V" | "--version" => {
                println!("{PROGRAM_NAME} {VERSION}");
                return;
            }
            "--profile" => {
                if i + 1 < args.len() {
                    profile = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "print_sourcemods" => subcommand = Some("print_sourcemods".to_string()),
            "reset" => subcommand = Some("reset".to_string()),
            "gui" => {}
            _ => {}
        }
        i += 1;
    }

    // logging
    let log_level = if verbose { "debug" } else { "info" };
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(format!("casual_preloader_rs={log_level},casual-preloader-rs={log_level}"))).try_init();

    let config = Config::new(portable, update, migrate_flag, verbose);

    // `.noportable`
    let noportable = config.install_dir.join(".noportable").is_file();

    // create dirs
    let _ = std::fs::create_dir_all(&config.project_dir);
    let _ = std::fs::create_dir_all(&config.settings_dir);
    let _ = std::fs::create_dir_all(&config.temp_dir);
    let _ = std::fs::create_dir_all(&config.mods_dir);

    // log file append
    if let Some(parent) = config.log_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    if subcommand.as_deref() == Some("print_sourcemods") {
        for m in [
            core::sourcemod::Sourcemods::Tf2,
            core::sourcemod::Sourcemods::Tf2c,
            core::sourcemod::Sourcemods::Tf2gr,
        ] {
            println!("{} (appid={}, {})", m.name(), m.appid(), m.full_name());
        }
        return;
    }

    if subcommand.as_deref() == Some("reset") {
        let app_settings = &config.app_settings_file;
        let addon_meta = &config.addon_metadata_file;
        if !app_settings.is_file() && !addon_meta.is_file() {
            println!("Nothing to reset");
            return;
        }
        let _ = std::fs::remove_file(app_settings);
        let _ = std::fs::remove_file(addon_meta);
        println!("Settings have been reset");
        return;
    }

    // `prepare_runtime_environment`
    if let Err(e) = core::backup_manager::extract_embedded_assets(&config) {
        eprintln!("extract_embedded_assets error: {e}");
        eprintln!("Preloader Setup Failed: {e}");
        return;
    }
    if let Some(error) = core::backup_manager::prepare_runtime_environment(&config) {
        eprintln!("Preloader Setup Failed: {error}");
        return;
    }

    // migrations
    if migrate_flag {
        core::migrations::migrate(&config);
    }

    let _ = noportable;
    let _ = profile;

    // launch GUI
    if let Err(e) = gui::run(config) {
        eprintln!("GUI error: {e}");
    }
}











