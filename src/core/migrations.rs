//! `core.migrations`

use super::config::Config;

pub fn migrate(config: &Config) {
    // delete
    let delete = [config.project_dir.join("temp")];
    // portable deletes
    let delete_portable: Vec<std::path::PathBuf> = vec![
        config.install_dir.join("core").join("updater_old.exe"),
        config.install_dir.join("RUNME.tmp.bat"),
        config.install_dir.join("particle_system_map.json"),
        config.install_dir.join("mod_urls.json"),
        config.install_dir.join("operations"),
        config.install_dir.join("quickprecache"),
        config.install_dir.join("temp"),
    ];
    let mut all_delete = delete.to_vec();
    if config.portable {
        all_delete.extend(delete_portable.iter().cloned());
    }
    for f in &all_delete {
        let _ = super::fsutil::delete(f, true);
    }
    // move portable
    if config.portable {
        let moves = [
            (config.install_dir.join("mods"), config.mods_dir.clone()),
            (config.install_dir.join("app_settings.json"), config.app_settings_file.clone()),
            (config.install_dir.join("addon_metadata.json"), config.addon_metadata_file.clone()),
            (config.install_dir.join("casual-pre-loader.log"), config.log_file.clone()),
            (config.install_dir.join("modsinfo.json"), config.modsinfo_file.clone()),
        ];
        for (src, dst) in moves {
            let _ = super::fsutil::move_path(&src, &dst);
        }
    }

}



