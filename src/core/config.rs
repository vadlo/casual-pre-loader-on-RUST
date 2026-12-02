//! `core.config` — folder layout + CLI args.
use std::path::{Path, PathBuf};

use super::constants::{PROGRAM_AUTHOR, PROGRAM_NAME};

#[derive(Debug, Clone)]
pub struct Config {
    pub portable: bool,
    pub update: bool,
    pub migrate: bool,
    pub verbose: bool,
    /// location the program is installed to
    pub install_dir: PathBuf,
    /// where static data is housed (embedded; extracted here)
    pub builtin_dir: PathBuf,
    /// location of userdata
    pub project_dir: PathBuf,
    /// location of configuration
    pub settings_dir: PathBuf,
    /// location of temporary files
    pub temp_dir: PathBuf,

    pub backup_dir: PathBuf,
    pub log_file: PathBuf,
    pub mods_dir: PathBuf,
    pub modsinfo_file: PathBuf,
    pub particles_dir: PathBuf,
    pub addons_dir: PathBuf,
    pub app_settings_file: PathBuf,
    pub addon_metadata_file: PathBuf,

    pub temp_to_be_processed_dir: PathBuf,
    pub temp_to_be_referenced_dir: PathBuf,
    pub temp_to_be_patched_dir: PathBuf,
    pub temp_to_be_vpk_dir: PathBuf,
}

impl Config {
    pub fn new(portable: bool, update: bool, migrate: bool, verbose: bool) -> Config {
        let install_dir = current_exe_dir();
        let (project_dir, settings_dir, temp_dir) = if portable {
            (
                install_dir.join("userdata").join("data"),
                install_dir.join("userdata").join("config"),
                install_dir.join("userdata").join("temp"),
            )
        } else {
            let base = dirs_user_data();
            (
                base.join("data"),
                base.join("config"),
                base.join("cache"),
            )
        };
        let builtin_dir = project_dir.join("_builtin");
        let backup_dir = project_dir.join("backup");
        let mods_dir = project_dir.join("mods");
        let settings_dir_c = settings_dir.clone();
        Config {
            portable,
            update,
            migrate,
            verbose,
            install_dir,
            builtin_dir: builtin_dir.clone(),
            project_dir: project_dir.clone(),
            settings_dir: settings_dir.clone(),
            temp_dir: temp_dir.clone(),
            backup_dir,
            log_file: project_dir.join("casual-pre-loader.log"),
            mods_dir: mods_dir.clone(),
            modsinfo_file: project_dir.join("modsinfo.json"),
            particles_dir: mods_dir.join("particles"),
            addons_dir: mods_dir.join("addons"),
            app_settings_file: settings_dir_c.join("app_settings.json"),
            addon_metadata_file: settings_dir.join("addon_metadata.json"),
            temp_to_be_processed_dir: temp_dir.join("to_be_processed"),
            temp_to_be_referenced_dir: temp_dir.join("to_be_referenced"),
            temp_to_be_patched_dir: temp_dir.join("to_be_patched"),
            temp_to_be_vpk_dir: temp_dir.join("to_be_vpk"),
        }
    }

    /// original `install_dir/backup`
    pub fn builtin_backup_dir(&self) -> PathBuf {
        self.builtin_dir.join("backup")
    }
    pub fn builtin_data_dir(&self) -> PathBuf {
        self.builtin_dir.join("data")
    }
    pub fn particle_system_map_file(&self) -> PathBuf {
        self.builtin_data_dir().join("particle_system_map.json")
    }
    pub fn mod_urls_file(&self) -> PathBuf {
        self.builtin_data_dir().join("mod_urls.json")
    }
}

pub fn current_exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn dirs_user_data() -> PathBuf {
    // platformdirs.user_data_path
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join(PROGRAM_NAME).join(PROGRAM_AUTHOR);
        }
    }
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local").join("share").join(PROGRAM_NAME)
}

pub fn ensure_dir(p: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(p)
}
