//! `core.services.setup`

use std::path::Path;

use super::config::Config;

pub fn is_valid_userdata_folder(userdata_path: &Path) -> bool {
    userdata_path.is_dir() && userdata_path.join("data").is_dir() && userdata_path.join("config").is_dir()
}

pub fn import_userdata(config: &Config, userdata_path: &Path) -> (bool, Vec<String>) {
    if !is_valid_userdata_folder(userdata_path) {
        return (false, vec![format!("Source is not a valid userdata folder (missing data/ or config/): {}", userdata_path.display())]);
    }
    let src_data = userdata_path.join("data");
    let src_config = userdata_path.join("config");
    let items: Vec<(std::path::PathBuf, std::path::PathBuf)> = vec![
        (src_data.join(config.mods_dir.file_name().unwrap_or_default()), config.mods_dir.clone()),
        (src_data.join(config.modsinfo_file.file_name().unwrap_or_default()), config.modsinfo_file.clone()),
        (src_config.join(config.app_settings_file.file_name().unwrap_or_default()), config.app_settings_file.clone()),
        (src_config.join(config.addon_metadata_file.file_name().unwrap_or_default()), config.addon_metadata_file.clone()),
    ];
    let mut warnings = Vec::new();
    for (src, dst) in items {
        // resolve compare
        if src == dst {
            continue;
        }
        if !src.exists() {
            warnings.push(format!("Not present in source: {}", src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
            continue;
        }
        let _ = super::fsutil::delete(&dst, true);
        let result = if src.is_file() {
            super::fsutil::copyfile(&src, &dst).map(|_| ())
        } else {
            super::fsutil::copytree(&src, &dst)
        };
        if let Err(e) = result {
            warnings.push(format!("Failed to import {}: {e}", src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
        }
    }
    (true, warnings)
}
