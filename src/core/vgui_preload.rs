//! `core.operations.vgui_preload`

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::constants::*;
use super::fnmatch::fnmatchcase;
use super::vpk::{normalize_vpk_paths, VpkFile};

pub fn patch_mainmenuoverride(config: &super::config::Config, tf_path: &Path) {
    let custom_dir = tf_path.join("custom");
    if !custom_dir.is_dir() {
        return;
    }

    // VPKs
    if let Ok(rd) = std::fs::read_dir(&custom_dir) {
        let mut items: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        items.sort();
        for item in &items {
            let name_lower = item.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if name_lower.contains("_casual_preloader") {
                continue;
            }
            if item.is_file()
                && item.extension().map(|e| e.to_string_lossy().to_lowercase() == "vpk").unwrap_or(false)
                && !name_lower.contains("casual_preloader")
            {
                process_vpk(item);
            }
        }
    }

    // directories with mainmenuoverride.res
    let mut found_mainmenuoverride = false;
    if let Ok(rd) = std::fs::read_dir(&custom_dir) {
        let mut items: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        items.sort();
        for item in &items {
            let name_lower = item.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if name_lower.contains("_casual_preloader") {
                continue;
            }
            if item.is_dir() {
                let mainmenuoverride = item.join("resource").join("ui").join("mainmenuoverride.res");
                if mainmenuoverride.is_file() {
                    add_vguipreload_string(&mainmenuoverride);
                    found_mainmenuoverride = true;
                }
            }
        }
    }

    if !found_mainmenuoverride {
        let backup_folder = custom_dir.join(BACKUP_MAINMENU_FOLDER);
        let backup_folder_custom = backup_folder.join("resource").join("ui");
        let _ = std::fs::create_dir_all(&backup_folder_custom);
        let builtin = config.builtin_backup_dir();
        let _ = super::fsutil::copyfile(&builtin.join("resource").join("ui").join("mainmenuoverride.res"), &backup_folder_custom.join("mainmenuoverride.res"));
        let _ = super::fsutil::copyfile(&builtin.join("info.vdf"), &backup_folder.join("info.vdf"));
        add_vguipreload_string(&backup_folder_custom.join("mainmenuoverride.res"));
    }
}

pub fn add_vguipreload_string(file_path: &Path) -> bool {
    let Ok(content) = super::fsutil::read_text_lossy(file_path) else { return false };
    if !content.contains("vguipreload.res") {
        if std::fs::write(file_path, format!("#base \"vguipreload.res\"\n{content}")).is_ok() {
            return true;
        }
    }
    false
}

fn process_vpk(vpk_path: &Path) {
    let Ok(vpk_file) = VpkFile::open(vpk_path) else { return };
    let target_files = vpk_file.find_files("resource/ui/mainmenuoverride.res");
    if target_files.is_empty() {
        return;
    }
    let custom_dir = vpk_path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let vpk_name = vpk_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let extract_dir = custom_dir.join(vpk_name);
    let _ = std::fs::create_dir_all(&extract_dir);
    vpk_file.extract_all(&extract_dir, None);
    let extracted = extract_dir.join("resource").join("ui").join("mainmenuoverride.res");
    add_vguipreload_string(&extracted);
    let _ = std::fs::remove_file(vpk_path);
}

pub fn generate_vgui_preload(custom_content_dir: &Path, custom_dir: &Path) -> usize {
    let mut materials: HashSet<String> = index_folder(custom_content_dir);
    let mut vpk_paths: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(custom_dir) {
        let mut items: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        items.sort();
        for item in items {
            let name_lower = item.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if name_lower.contains("_casual_preloader") {
                continue;
            }
            if item.is_dir() {
                materials.extend(index_folder(&item));
            } else if item.extension().map(|e| e.to_string_lossy().to_lowercase() == "vpk").unwrap_or(false) {
                vpk_paths.push(item);
            }
        }
    }
    for vpk_path in normalize_vpk_paths(&vpk_paths) {
        materials.extend(index_vpk(&vpk_path));
    }

    let mut entries = String::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (group, include, exclude) in VGUI_PRELOAD_GROUPS {
        entries.push_str(&format!("\n\t\t// {}\n", group.to_uppercase()));
        for path in select_materials(&materials, include, exclude) {
            if seen.contains(&path) {
                continue;
            }
            seen.insert(path.clone());
            let name = path.rsplit('/').next().unwrap_or(&path);
            entries.push_str(&image_panel(name, &format!("../{path}.vmt")));
            entries.push_str(&image_panel(name, &format!("../{path}.vtf")));
        }
    }

    let output_file = custom_content_dir.join("resource").join("ui").join(VGUI_PRELOAD_FILE);
    if let Some(parent) = output_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let content = format!(
        "\"Resource/UI/MainMenuOverride.res\"\n{{\n\t\"PreloadPanel\"\n\t{{\n\t\t\"ControlName\"\t\"EditablePanel\"\n\t\t\"fieldName\"\t\"PreloadPanel\"\n\t\t\"xpos\"\t\"6969\"\n\t\t\"visible\"\t\"1\"\n{entries}\t}}\n}}\n"
    );
    let _ = std::fs::write(output_file, content);
    seen.len() * 2
}

fn index_folder(root: &Path) -> HashSet<String> {
    let mut materials = HashSet::new();
    if !root.is_dir() {
        return materials;
    }
    // materials/ case variants
    if let Ok(rd) = std::fs::read_dir(root) {
        for materials_dir in rd.flatten() {
            let p = materials_dir.path();
            if !p.is_dir() || p.file_name().map(|n| n.to_string_lossy().to_lowercase() != "materials").unwrap_or(true) {
                continue;
            }
            for file in super::fsutil::walk_files(&p) {
                let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                if ext == "vmt" || ext == "vtf" {
                    let rel = file.strip_prefix(&p).unwrap_or(&file);
                    let rel_str = super::fsutil::path_to_unix(rel);
                    let stem = match rel_str.rfind('.') {
                        Some(idx) => &rel_str[..idx],
                        None => &rel_str,
                    };
                    materials.insert(stem.to_lowercase());
                }
            }
        }
    }
    materials
}

fn index_vpk(vpk_path: &Path) -> HashSet<String> {
    let mut materials = HashSet::new();
    if let Ok(vpk_file) = VpkFile::open(vpk_path) {
        for extension in ["vmt", "vtf"] {
            for file_path in vpk_file.list_files_extension(extension) {
                let file_path = file_path.to_lowercase();
                if let Some(rest) = file_path.strip_prefix("materials/") {
                    let stem = rest.strip_suffix(&format!(".{extension}")).unwrap_or(rest);
                    materials.insert(stem.to_string());
                }
            }
        }
    }
    materials
}

fn select_materials(materials: &HashSet<String>, include: &[&str], exclude: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = materials
        .iter()
        .filter(|path| {
            include.iter().any(|p| fnmatchcase(path, p))
                && !VGUI_PRELOAD_EXCLUDE.contains(&path.as_str())
                && !exclude.iter().any(|p| fnmatchcase(path, p))
        })
        .cloned()
        .collect();
    out.sort();
    out
}

fn image_panel(name: &str, image: &str) -> String {
    format!(
        "\t\t\"{name}\"\n\t\t{{\n\t\t\t\"ControlName\"\t\"ImagePanel\"\n\t\t\t\"visible\"\t\"1\"\n\t\t\t\"image\"\t\"{image}\"\n\t\t}}\n"
    )
}
