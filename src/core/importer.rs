//! `core.services.importer`

use std::path::{Path, PathBuf};

use super::advanced_particle_merger::AdvancedParticleMerger;
use super::config::Config;
use super::validator::{StructureValidator, ValidationResult};
use super::vpk::VpkFile;
use super::ziputil::extract;

pub struct ImportService<'a> {
    pub config: &'a Config,
    pub validator: StructureValidator,
}

impl<'a> ImportService<'a> {
    pub fn new(config: &'a Config) -> ImportService<'a> {
        ImportService { config, validator: StructureValidator::new() }
    }

    pub fn process_folder(&self, folder_path: &Path, override_name: Option<&str>) -> (bool, String) {
        let folder_name = override_name.map(|s| s.to_string()).unwrap_or_else(|| folder_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        let validation_result = self.validator.validate_folder(folder_path);
        match self.process_folder_inner(folder_path, &folder_name, &validation_result) {
            Ok(()) => (true, format!("Successfully processed folder {folder_name}")),
            Err(e) => (false, format!("Error processing folder {folder_name}: {e}")),
        }
    }

    fn process_folder_inner(&self, folder_path: &Path, folder_name: &str, validation_result: &ValidationResult) -> Result<(), String> {
        let has_particles = !super::fnmatch::glob(&folder_path.join("particles"), "*.pcf").is_empty();
        if has_particles {
            let destination = self.config.particles_dir.join(folder_name);
            let _ = super::fsutil::delete(&destination, true);
            super::fsutil::copytree(folder_path, &destination).map_err(|e| e.to_string())?;
            let mut particle_merger = AdvancedParticleMerger::new(self.config, None);
            particle_merger.preprocess_vpk(&destination);
        } else {
            let destination = self.config.addons_dir.join(folder_name);
            let _ = super::fsutil::delete(&destination, true);
            super::fsutil::copytree(folder_path, &destination).map_err(|e| e.to_string())?;
            let mod_json_path = destination.join("mod.json");
            if !mod_json_path.exists() {
                let default_mod_info = serde_json::json!({
                    "addon_name": folder_name,
                    "type": title_case(&validation_result.type_detected),
                    "description": format!("Content from folder: {folder_name}"),
                    "contents": ["Custom content"],
                });
                std::fs::write(&mod_json_path, serde_json::to_string_pretty(&default_mod_info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn process_zip_file(&self, zip_path: &Path) -> (bool, String) {
        let zip_name = zip_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        // extract to temp
        let temp_dir = std::env::temp_dir().join(format!("cpl_zip_{}", unique()));
        let _ = std::fs::create_dir_all(&temp_dir);
        let result = self.process_zip_inner(zip_path, &temp_dir, &zip_name);
        let _ = super::fsutil::delete(&temp_dir, true);
        result
    }

    fn process_zip_inner(&self, zip_path: &Path, temp_path: &Path, zip_name: &str) -> (bool, String) {
        if let Err(e) = extract(zip_path, temp_path, 0) {
            return (false, format!("Error processing ZIP file {zip_name}: {e}"));
        }
        let mut extracted_items: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(temp_path) {
            extracted_items = rd.flatten().map(|e| e.path()).collect();
        }
        extracted_items.sort();

        if extracted_items.len() == 1 && extracted_items[0].is_dir() {
            let single_folder = &extracted_items[0];
            let validation_result = self.validator.validate_folder(single_folder);
            if validation_result.is_valid {
                return self.process_folder(single_folder, None);
            } else {
                let mut success_count = 0;
                if let Ok(rd) = std::fs::read_dir(single_folder) {
                    let mut subs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                    subs.sort();
                    for sub_item in subs {
                        if self.validator.validate_folder(&sub_item).is_valid {
                            let (success, _) = self.process_folder(&sub_item, None);
                            if success {
                                success_count += 1;
                            }
                        }
                    }
                }
                if success_count > 0 {
                    return (true, format!("Successfully processed {success_count} mods from {zip_name}"));
                }
                return (false, format!("No valid mods found in {zip_name}"));
            }
        } else {
            let root_validation = self.validator.validate_folder(temp_path);
            if root_validation.is_valid {
                return self.process_folder(temp_path, Some(zip_name));
            }
            let mut success_count = 0;
            for item in &extracted_items {
                if item.is_dir() && self.validator.validate_folder(item).is_valid {
                    let (success, _) = self.process_folder(item, None);
                    if success {
                        success_count += 1;
                    }
                }
            }
            if success_count > 0 {
                return (true, format!("Successfully processed {success_count} mods from {zip_name}"));
            }
            return (false, format!("No valid mods found in {zip_name}"));
        }
    }

    pub fn process_vpk_file(&self, file_path: &Path) -> (bool, String) {
        let mut vpk_name = file_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        // strip _NNN or _dir
        if vpk_name.len() >= 4 {
            let bytes = vpk_name.as_bytes();
            let len = vpk_name.len();
            let is_digit3 = bytes[len - 3].is_ascii_digit() && bytes[len - 2].is_ascii_digit() && bytes[len - 1].is_ascii_digit() && bytes[len - 4] == b'_';
            let is_dir = &vpk_name[len - 4..] == "_dir";
            if is_digit3 || is_dir {
                vpk_name = vpk_name[..len - 4].to_string();
            }
        }
        let validation_result = self.validator.validate_vpk(file_path);
        let extracted_particles_dir = self.config.particles_dir.join(&vpk_name);
        let extracted_addons_dir = self.config.addons_dir.join(&vpk_name);
        let _ = std::fs::create_dir_all(&extracted_particles_dir);

        let Ok(vpk_handler) = VpkFile::open(file_path) else {
            return (false, format!("Error processing VPK {}: cannot open", file_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
        };
        let has_particles = !vpk_handler.find_files("*.pcf").is_empty();
        let _extracted_count = vpk_handler.extract_all(&extracted_particles_dir, None);

        if has_particles {
            let mut particle_merger = AdvancedParticleMerger::new(self.config, None);
            particle_merger.preprocess_vpk(&extracted_particles_dir);
        } else {
            let _ = super::fsutil::delete(&extracted_addons_dir, true);
            let _ = super::fsutil::move_path(&extracted_particles_dir, &extracted_addons_dir);
            let mod_json_path = extracted_addons_dir.join("mod.json");
            if !mod_json_path.exists() {
                let default_mod_info = serde_json::json!({
                    "addon_name": vpk_name,
                    "type": if validation_result.type_detected != "unknown" { title_case(&validation_result.type_detected) } else { "Unknown".to_string() },
                    "description": format!("Content extracted from {}", file_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
                    "contents": ["Custom content"],
                });
                let _ = std::fs::write(&mod_json_path, serde_json::to_string_pretty(&default_mod_info).unwrap_or_default());
            }
        }
        (true, format!("Successfully processed VPK {vpk_name}"))
    }

    pub fn process_dropped_items(&self, item_paths: &[PathBuf]) -> (Vec<String>, Vec<(String, String)>) {
        let total_items = item_paths.len();
        let mut successful_items = Vec::new();
        let mut failed_items = Vec::new();
        for (index, item_path) in item_paths.iter().enumerate() {
            let _ = (index, total_items);
            let item_name = item_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let result: (bool, String) = if item_path.is_dir() {
                self.process_folder(item_path, None)
            } else if item_path.extension().map(|e| e.to_string_lossy().to_lowercase() == "zip").unwrap_or(false) {
                self.process_zip_file(item_path)
            } else if item_path.extension().map(|e| e.to_string_lossy().to_lowercase() == "vpk").unwrap_or(false) {
                self.process_vpk_file(item_path)
            } else {
                failed_items.push((item_name.clone(), format!("Unsupported file type: {item_name}")));
                continue;
            };
            if result.0 {
                successful_items.push(item_name);
            } else {
                failed_items.push((item_name, result.1));
            }
        }
        (successful_items, failed_items)
    }
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn unique() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0)
}
