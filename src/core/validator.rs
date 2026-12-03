//! `core.structure_validator`

use std::collections::HashSet;
use std::path::Path;

use super::constants::VALID_MOD_ROOT_FOLDERS;
use super::text::{bullet_list, inline_list};
use super::vpk::VpkFile;

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub is_valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub type_detected: String,
}

impl ValidationResult {
    pub fn invalid(error: String, type_detected: &str) -> ValidationResult {
        ValidationResult { is_valid: false, errors: vec![error], warnings: Vec::new(), type_detected: type_detected.to_string() }
    }
}

const MAX_DEPTH: usize = 10;
const HUD_INDICATORS: &[&str] = &["info.vdf", "resource/ui", "scripts/hudlayout.res"];

pub fn validate_mod_structure(folder_path: &Path) -> ValidationResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut found_valid_folders: Vec<String> = Vec::new();
    let mut found_vpk_files: Vec<(String, String)> = Vec::new();
    let folder_name = folder_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();

    // VPK check
    let vpk_files = super::fnmatch::glob(folder_path, "*.vpk");
    if !vpk_files.is_empty() {
        let vpk_names: Vec<String> = vpk_files.iter().map(|v| v.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect();
        let quoted: Vec<String> = vpk_names.iter().map(|n| format!("'{n}'")).collect();
        errors.push(format!(
            "Folder '{folder_name}' contains VPK files: {}\n\nPlease drag the VPK files directly instead of the folder containing them.\nVPK files should be dragged individually for proper processing.",
            inline_list(&quoted, 5, "VPK files", "none")
        ));
        return ValidationResult { is_valid: false, errors, warnings, type_detected: "vpk_container".to_string() };
    }

    // immediate subdirectories
    let mut subdirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(folder_path) {
        subdirs = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    }
    subdirs.sort();
    let subdir_names: HashSet<String> = subdirs.iter().filter_map(|d| d.file_name().map(|n| n.to_string_lossy().to_lowercase())).collect();

    for subdir in &subdirs {
        let sub_vpks = super::fnmatch::glob(subdir, "*.vpk");
        let subdir_name = subdir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        for vpk in sub_vpks {
            found_vpk_files.push((subdir_name.clone(), vpk.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
        }
    }
    if !found_vpk_files.is_empty() {
        let locations: Vec<String> = found_vpk_files.iter().map(|(s, v)| format!("{s}/{v}")).collect();
        errors.push(format!(
            "Folder '{folder_name}' contains VPK files in subdirectories:\n{}\n\nPlease extract and drag the VPK files directly instead of the folder containing them.",
            bullet_list(&locations, 10, "VPK files", "\u{2022} ")
        ));
        return ValidationResult { is_valid: false, errors, warnings, type_detected: "vpk_container".to_string() };
    }

    for valid_folder in VALID_MOD_ROOT_FOLDERS {
        if subdir_names.contains(&valid_folder.to_lowercase()) {
            found_valid_folders.push(valid_folder.to_string());
        }
    }

    if found_valid_folders.is_empty() {
        let subdir_names_list: Vec<String> = subdirs.iter().filter_map(|d| d.file_name().map(|n| format!("'{}'", n.to_string_lossy()))).collect();
        errors.push(format!(
            "Folder '{folder_name}' does not contain any valid mod structure folders.\nExpected at least one of: {}\nFound subdirectories: {}",
            VALID_MOD_ROOT_FOLDERS.join(", "),
            inline_list(&subdir_names_list, 5, "", "none")
        ));
        return ValidationResult { is_valid: false, errors, warnings, type_detected: "unknown".to_string() };
    }

    let mut type_detected = "unknown".to_string();
    let any_ui = subdirs
        .iter()
        .filter_map(|s| s.file_name())
        .any(|name| name.to_string_lossy().to_lowercase().contains("ui"));
    if found_valid_folders.iter().any(|f| f == "resource") || any_ui {
        let resource_dir = folder_path.join("resource");
        if resource_dir.exists() {
            let ui_dir = resource_dir.join("ui");
            // A HUD ships its layouts in `resource/ui` and/or a root-level `info.vdf`.
            // Only look inside this mod folder: a sibling addon's `info.vdf` must not
            // turn an unrelated mod into a HUD.
            if ui_dir.exists() || folder_path.join("info.vdf").exists() {
                type_detected = "hud".to_string();
            }
        }
    }

    // scan for other issues
    let scan = scan_directory(folder_path, 0);
    ValidationResult {
        is_valid: errors.is_empty() && scan.is_valid,
        errors: [errors, scan.errors].concat(),
        warnings: [warnings, scan.warnings].concat(),
        type_detected: if type_detected != "unknown" { type_detected } else { scan.type_detected },
    }
}

fn scan_directory(folder_path: &Path, current_depth: usize) -> ValidationResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut found_files: HashSet<String> = HashSet::new();
    let mut found_dirs: HashSet<String> = HashSet::new();
    if current_depth > MAX_DEPTH {
        warnings.push(format!("Maximum directory depth ({MAX_DEPTH}) exceeded"));
        return ValidationResult { is_valid: true, errors, warnings, type_detected: "unknown".to_string() };
    }
    if let Ok(rd) = std::fs::read_dir(folder_path) {
        for item in rd.flatten() {
            let path = item.path();
            if path.is_file() {
                found_files.insert(item.file_name().to_string_lossy().to_lowercase());
            } else if path.is_dir() {
                found_dirs.insert(item.file_name().to_string_lossy().to_lowercase());
                let sub = scan_directory(&path, current_depth + 1);
                errors.extend(sub.errors);
                warnings.extend(sub.warnings);
            }
        }
    }
    let type_detected = detect_type(&found_files, &found_dirs);
    ValidationResult { is_valid: errors.is_empty(), errors, warnings, type_detected }
}

fn detect_type(files: &HashSet<String>, dirs: &HashSet<String>) -> String {
    if HUD_INDICATORS.iter().any(|i| files.contains(*i)) || HUD_INDICATORS.iter().any(|i| dirs.contains(*i)) {
        return "hud".to_string();
    }
    "unknown".to_string()
}

pub struct StructureValidator;

impl StructureValidator {
    pub fn new() -> StructureValidator {
        StructureValidator
    }

    pub fn validate_folder(&self, folder_path: &Path) -> ValidationResult {
        if !folder_path.exists() || !folder_path.is_dir() {
            return ValidationResult::invalid(format!("Path does not exist or is not a directory: {}", folder_path.display()), "unknown");
        }
        let mod_structure_result = validate_mod_structure(folder_path);
        if !mod_structure_result.is_valid {
            return mod_structure_result;
        }
        let scan_result = scan_directory(folder_path, 0);
        ValidationResult {
            is_valid: mod_structure_result.is_valid && scan_result.is_valid,
            errors: [mod_structure_result.errors, scan_result.errors].concat(),
            warnings: [mod_structure_result.warnings, scan_result.warnings].concat(),
            type_detected: if mod_structure_result.type_detected != "unknown" { mod_structure_result.type_detected } else { scan_result.type_detected },
        }
    }

    pub fn validate_zip(&self, zip_path: &Path) -> ValidationResult {
        if !zip_path.exists() || !zip_path.is_file() {
            return ValidationResult::invalid(format!("Path does not exist or is not a file: {}", zip_path.display()), "unknown");
        }
        if zip_path.extension().map(|e| e.to_string_lossy().to_lowercase() != "zip").unwrap_or(true) {
            return ValidationResult::invalid(format!("File is not a zip file: {}", zip_path.display()), "unknown");
        }
        let Ok(file_list) = super::ziputil::list_zip_names(zip_path) else {
            return ValidationResult::invalid(format!("Invalid or corrupted zip file: {}", zip_path.display()), "unknown");
        };
        validate_zip_structure(&file_list)
    }

    pub fn validate_vpk(&self, vpk_path: &Path) -> ValidationResult {
        if !vpk_path.exists() || !vpk_path.is_file() {
            return ValidationResult::invalid(format!("Path does not exist or is not a file: {}", vpk_path.display()), "unknown");
        }
        if vpk_path.extension().map(|e| e.to_string_lossy().to_lowercase() != "vpk").unwrap_or(true) {
            return ValidationResult::invalid(format!("File is not a VPK file: {}", vpk_path.display()), "unknown");
        }
        validate_vpk_structure(vpk_path)
    }
}

pub fn validate_zip_structure(file_list: &[String]) -> ValidationResult {
    let mut errors = Vec::new();
    let warnings = Vec::new();
    let mut found_mod_folders: Vec<(String, Vec<String>)> = Vec::new();

    let vpk_files: Vec<&String> = file_list.iter().filter(|f| f.to_lowercase().ends_with(".vpk")).collect();
    if !vpk_files.is_empty() {
        let list: Vec<String> = vpk_files.iter().map(|s| s.to_string()).collect();
        errors.push(format!(
            "ZIP file contains VPK files:\n{}\n\nPlease extract the VPK files from the ZIP and drag them directly instead.\nVPK files should be dragged individually for proper processing.",
            bullet_list(&list, 10, "VPK files", "\u{2022} ")
        ));
        return ValidationResult { is_valid: false, errors, warnings, type_detected: "vpk_container".to_string() };
    }

    let mut potential_mod_dirs: HashSet<String> = HashSet::new();
    let mut second_level_structure: std::collections::HashMap<String, HashSet<String>> = std::collections::HashMap::new();
    for file_path in file_list {
        let parts: Vec<&str> = file_path.split('/').collect();
        if parts.len() >= 3 {
            let mod_dir = parts[0].to_string();
            potential_mod_dirs.insert(mod_dir.clone());
            second_level_structure.entry(mod_dir).or_default().insert(parts[1].to_lowercase());
        }
    }
    for mod_dir in &potential_mod_dirs {
        let subdirs = second_level_structure.get(mod_dir).cloned().unwrap_or_default();
        let mut valid_subdirs = Vec::new();
        for valid_folder in VALID_MOD_ROOT_FOLDERS {
            if subdirs.contains(&valid_folder.to_lowercase()) {
                valid_subdirs.push(valid_folder.to_string());
            }
        }
        if !valid_subdirs.is_empty() {
            found_mod_folders.push((mod_dir.clone(), valid_subdirs));
        }
    }

    if found_mod_folders.is_empty() {
        let mut top_level_dirs: HashSet<String> = HashSet::new();
        for file_path in file_list {
            let parts: Vec<&str> = file_path.split('/').collect();
            if parts.len() > 1 {
                top_level_dirs.insert(parts[0].to_lowercase());
            }
        }
        let mut root_valid_folders = Vec::new();
        for valid_folder in VALID_MOD_ROOT_FOLDERS {
            if top_level_dirs.contains(&valid_folder.to_lowercase()) {
                root_valid_folders.push(valid_folder.to_string());
            }
        }
        if !root_valid_folders.is_empty() {
            found_mod_folders.push(("root".to_string(), root_valid_folders));
        } else {
            let potential: Vec<String> = potential_mod_dirs.iter().map(|d| format!("'{d}'")).collect();
            errors.push(format!(
                "ZIP file does not contain any valid mod structure.\nExpected structure: mod_name/materials/... etc. \nFound potential mod directories: {}\nEach mod directory should contain at least one of: {}",
                inline_list(&potential, 5, "", "none"),
                VALID_MOD_ROOT_FOLDERS.join(", ")
            ));
            return ValidationResult { is_valid: false, errors, warnings, type_detected: "unknown".to_string() };
        }
    }

    let mut type_detected = "unknown".to_string();
    // HUD indicators
    for (name, valid_folders) in &found_mod_folders {
        if valid_folders.iter().any(|f| f.eq_ignore_ascii_case("resource")) {
            let prefix = format!("{name}/");
            let has_hud = file_list.iter().any(|f| f.starts_with(&prefix) && (f.contains("info.vdf") || f.contains("resource/ui")));
            if has_hud {
                type_detected = "hud".to_string();
            }
        }
    }

    ValidationResult { is_valid: errors.is_empty(), errors, warnings, type_detected }
}

pub fn validate_vpk_structure(vpk_path: &Path) -> ValidationResult {
    let mut errors = Vec::new();
    let warnings = Vec::new();
    let mut type_detected = "unknown".to_string();
    match VpkFile::open(vpk_path) {
        Ok(vpk) => {
            let file_list = vpk.list_files();
            let mut found_folders: HashSet<String> = HashSet::new();
            for file_path in &file_list {
                let parts: Vec<&str> = file_path.split('/').collect();
                if parts.len() >= 2 {
                    found_folders.insert(parts[0].to_lowercase());
                }
            }
            let valid_folders: Vec<&str> = VALID_MOD_ROOT_FOLDERS.iter().filter(|f| found_folders.contains(&f.to_lowercase())).copied().collect();
            if valid_folders.is_empty() {
                let mut sorted: Vec<String> = found_folders.iter().map(|f| format!("'{f}'")).collect();
                sorted.sort();
                errors.push(format!(
                    "VPK does not contain any valid mod folders.\nExpected at least one of: {}\nFound folders: {}",
                    VALID_MOD_ROOT_FOLDERS.join(", "),
                    inline_list(&sorted, 5, "folders", "none")
                ));
            }
            if found_folders.contains("resource") {
                let has_info_vdf = file_list.iter().any(|f| f.contains("info.vdf"));
                let has_resource_ui = file_list.iter().any(|f| f.contains("resource/ui"));
                if has_info_vdf && has_resource_ui {
                    type_detected = "hud".to_string();
                }
            }
        }
        Err(e) => errors.push(format!("Error validating VPK structure: {e}")),
    }
    ValidationResult { is_valid: errors.is_empty(), errors, warnings, type_detected }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cpl_validator_{}_{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn hud_detected_by_resource_ui() {
        let root = temp_dir("hud_ui");
        fs::create_dir_all(root.join("resource").join("ui")).unwrap();
        fs::write(root.join("resource").join("ui").join("hudlayout.res"), "").unwrap();
        let r = validate_mod_structure(&root);
        assert_eq!(r.type_detected, "hud");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hud_detected_by_root_info_vdf() {
        let root = temp_dir("hud_info");
        fs::create_dir_all(root.join("resource")).unwrap();
        fs::write(root.join("info.vdf"), "").unwrap();
        let r = validate_mod_structure(&root);
        assert_eq!(r.type_detected, "hud");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sibling_info_vdf_does_not_make_hud() {
        // A neighbouring mod's info.vdf (parent dir) must not classify this mod as HUD.
        let parent = temp_dir("sibling_info");
        fs::write(parent.join("info.vdf"), "").unwrap();
        let root = parent.join("SomeMod");
        fs::create_dir_all(root.join("resource")).unwrap();
        let r = validate_mod_structure(&root);
        assert_eq!(r.type_detected, "unknown");
        assert!(r.is_valid);
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn config_mod_is_not_hud() {
        let root = temp_dir("cfg_mod");
        fs::create_dir_all(root.join("cfg")).unwrap();
        fs::write(root.join("cfg").join("autoexec.cfg"), "").unwrap();
        let r = validate_mod_structure(&root);
        assert_eq!(r.type_detected, "unknown");
        let _ = fs::remove_dir_all(&root);
    }
}
