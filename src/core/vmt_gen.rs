//! `core.operations.for_the_love_of_god_add_vmts_to_your_mods`

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::vpk::{get_vpk_name, VpkFile};

pub fn find_material_files(directory: &Path) -> (Vec<PathBuf>, HashSet<String>) {
    let mut vtf_files = Vec::new();
    let mut vmt_stems = HashSet::new();
    let target_dirs = [
        directory.join("materials").join("models").join("weapons"),
        directory.join("materials").join("patterns"),
    ];
    for target_dir in target_dirs {
        if target_dir.exists() {
            for file_path in super::fsutil::walk_files(&target_dir) {
                let suffix_lower = file_path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                if suffix_lower == "vtf" {
                    vtf_files.push(file_path.clone());
                } else if suffix_lower == "vmt" {
                    if let Some(stem) = file_path.file_stem() {
                        vmt_stems.insert(stem.to_string_lossy().to_lowercase());
                    }
                }
            }
        }
    }
    (vtf_files, vmt_stems)
}

pub fn get_texture_path(vtf_path: &Path, base_dir: &Path) -> PathBuf {
    let rel = vtf_path.strip_prefix(base_dir).unwrap_or(vtf_path);
    let stem_path = match rel.file_stem() {
        Some(s) => rel.with_file_name(s),
        None => rel.to_path_buf(),
    };
    // remove `materials/` prefix
    if stem_path.starts_with("materials") {
        match stem_path.strip_prefix("materials") {
            Ok(p) => p.to_path_buf(),
            Err(_) => stem_path,
        }
    } else {
        stem_path
    }
}

pub fn generate_vmt_content(texture_path: &Path, game_vpk: Option<&VpkFile>) -> String {
    let vmt_texture_path = super::fsutil::path_to_unix(texture_path);
    if let Some(vpk) = game_vpk {
        let vmt_path = format!("materials/{vmt_texture_path}.vmt");
        if let Some(vmt_content) = vpk.get_file_data(&vmt_path) {
            if !vmt_content.is_empty() {
                return String::from_utf8_lossy(&vmt_content).to_string();
            }
        }
    }
    format!("\"LightmappedGeneric\"\n{{\n\t\"$basetexture\" \"{vmt_texture_path}\"\n}}\n")
}

pub fn generate_missing_vmt_files(config: &super::config::Config, temp_mods_dir: Option<&Path>, tf_path: Option<&Path>) -> usize {
    let temp_mods_dir = temp_mods_dir.unwrap_or(&config.temp_to_be_vpk_dir);
    if !temp_mods_dir.is_dir() {
        return 0;
    }
    // game VPK
    let mut game_vpk: Option<VpkFile> = None;
    if let Some(tf) = tf_path {
        let game_vpk_path = tf.join(get_vpk_name(tf));
        if game_vpk_path.exists() {
            game_vpk = VpkFile::open(&game_vpk_path).ok();
        }
    }
    let (vtf_files, existing_vmts) = find_material_files(temp_mods_dir);
    if vtf_files.is_empty() {
        return 0;
    }
    let mut created_count = 0;
    for vtf_file in vtf_files {
        let vtf_stem = vtf_file.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        if existing_vmts.contains(&vtf_stem) {
            continue;
        }
        let vmt_path = vtf_file.with_extension("vmt");
        let texture_path = get_texture_path(&vtf_file, temp_mods_dir);
        let vmt_content = generate_vmt_content(&texture_path, game_vpk.as_ref());
        if std::fs::write(&vmt_path, vmt_content).is_ok() {
            created_count += 1;
        }
    }
    created_count
}
