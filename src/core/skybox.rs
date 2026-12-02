//! `core.handlers.skybox_handler`

use std::path::{Path, PathBuf};

use super::file_handler::FileHandler;
use super::vpk::{get_vpk_name, VpkFile};

pub fn is_skybox_vmt(file_path: &Path) -> bool {
    let s = file_path.to_string_lossy().to_lowercase();
    s.contains("skybox") && s.ends_with(".vmt")
}

pub fn handle_skybox_mods(config: &super::config::Config, temp_dir: &Path, tf_path: &Path) -> usize {
    let skybox_dir = temp_dir.join("materials").join("skybox");
    if !skybox_dir.exists() {
        return 0;
    }
    let skybox_vmts: Vec<PathBuf> = super::fnmatch::glob(&skybox_dir, "*.vmt").into_iter().filter(|p| p.is_file()).collect();
    if skybox_vmts.is_empty() {
        return 0;
    }
    let vpk_file = tf_path.join(get_vpk_name(tf_path));
    let mut patched_count = 0;
    let file_handler = FileHandler::new(config, &vpk_file);
    for vmt_file in skybox_vmts {
        let Ok(vmt_content) = std::fs::read(&vmt_file) else { continue };
        let stem = vmt_file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let texture_path = format!("skybox/{stem}");
        // copy vtf with modified name
        let orig_vtf = vmt_file.with_extension("vtf");
        if orig_vtf.exists() {
            let new_vtf = temp_dir.join("materials").join(format!("{texture_path}.vtf"));
            if let Some(parent) = new_vtf.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = super::fsutil::move_path(&orig_vtf, &new_vtf);
        }
        let vmt_filename = vmt_file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let target_path = format!("materials/skybox/{vmt_filename}");
        let success = file_handler.process_file_bytes(&target_path, &vmt_content);
        let _ = std::fs::remove_file(&vmt_file);
        if success {
            patched_count += 1;
        }
    }
    patched_count
}

pub fn restore_skybox_files(config: &super::config::Config, tf_path: &Path) -> usize {
    let backup_skybox_dir = config.builtin_backup_dir().join("materials").join("skybox");
    if !backup_skybox_dir.exists() {
        return 0;
    }
    let Ok(vpk) = VpkFile::open(&tf_path.join(get_vpk_name(tf_path))) else { return 0 };
    let mut restored_count = 0;
    for skybox_vmt in super::fnmatch::glob(&backup_skybox_dir, "*.vmt") {
        let vmt_name = skybox_vmt.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let file_path = format!("materials/skybox/{vmt_name}");
        let Ok(original_content) = std::fs::read(&skybox_vmt) else { continue };
        if vpk.patch_file(&file_path, &original_content, false) {
            restored_count += 1;
        }
    }
    restored_count
}

pub fn restore_particle_files(config: &super::config::Config, tf_path: &Path) -> usize {
    let backup_particles_dir = config.backup_dir.join("particles");
    if !backup_particles_dir.is_dir() {
        // FileNotFoundError in original; treat as 0 for robustness
        return 0;
    }
    let vpk_name = get_vpk_name(tf_path);
    let vpk_path = tf_path.join(vpk_name);
    if !vpk_path.exists() {
        return 0;
    }
    let Ok(vpk) = VpkFile::open(&vpk_path) else { return 0 };
    let mut patched_count = 0;
    for pcf_file in super::fnmatch::glob(&backup_particles_dir, "*.pcf") {
        let file_name = pcf_file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let file_path = format!("particles/{file_name}");
        let Ok(original_content) = std::fs::read(&pcf_file) else { continue };
        if vpk.patch_file(&file_path, &original_content, false) {
            patched_count += 1;
        }
    }
    patched_count
}
