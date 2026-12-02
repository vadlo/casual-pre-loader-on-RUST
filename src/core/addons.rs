//! `core.services.addons`

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;

use super::config::Config;
use super::settings::AddonMetadata;

#[derive(Debug, Clone, Default)]
pub struct AddonInfo {
    pub addon_name: String,
    pub type_: String,
    pub description: String,
    pub contents: Vec<String>,
    pub file_path: String,
    pub version: Option<String>,
    pub color: Option<String>,
    pub gamebanana_link: Option<String>,
    pub preloader_installed: bool,
}

pub struct AddonService<'a> {
    pub config: &'a Config,
    pub addons_cache: BTreeMap<String, AddonInfo>,
}

impl<'a> AddonService<'a> {
    pub fn new(config: &'a Config) -> AddonService<'a> {
        AddonService { config, addons_cache: BTreeMap::new() }
    }

    pub fn load_addon_info(&self, addon_name: &str) -> AddonInfo {
        let addon_path = self.config.addons_dir.join(addon_name);
        let mod_json_path = addon_path.join("mod.json");
        if mod_json_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&mod_json_path) {
                if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&content) {
                    return parse_addon_info(&map, addon_name);
                }
            }
        }
        AddonInfo {
            addon_name: addon_name.to_string(),
            type_: "Unknown".to_string(),
            description: String::new(),
            contents: vec!["Custom content".to_string()],
            file_path: addon_name.to_string(),
            ..Default::default()
        }
    }

    pub fn get_addons_grouped(&mut self) -> BTreeMap<String, Vec<AddonInfo>> {
        let mut addon_groups: BTreeMap<String, Vec<AddonInfo>> = BTreeMap::new();
        self.addons_cache.clear();
        let _ = std::fs::create_dir_all(&self.config.addons_dir);
        if let Ok(rd) = std::fs::read_dir(&self.config.addons_dir) {
            let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort();
            for addon_path in dirs {
                let name = addon_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let addon_info = self.load_addon_info(&name);
                let addon_type = addon_info.type_.to_lowercase();
                addon_groups.entry(addon_type).or_default().push(addon_info.clone());
                self.addons_cache.insert(addon_info.addon_name.clone(), addon_info);
            }
        }
        // groups already sorted by key; sort addons within
        for (_, list) in addon_groups.iter_mut() {
            list.sort_by_key(|x| x.addon_name.to_lowercase());
        }
        addon_groups
    }

    pub fn scan_addon_contents(&self, metadata: &mut AddonMetadata) -> bool {
        let _ = std::fs::create_dir_all(&self.config.addons_dir);
        let mut processed = 0;
        let mut new_or_updated = 0;
        let mut addons: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.config.addons_dir) {
            addons = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        }
        addons.sort();
        for addon_dir in addons {
            let addon_name = addon_dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let last_modified = super::fsutil::last_modified_recursive(&addon_dir);
            processed += 1;
            let _ = processed;
            // check unchanged
            let already = metadata
                .get(&addon_name)
                .and_then(|m| m.get("last_modified"))
                .and_then(|v| v.as_f64())
                .unwrap_or(-1.0);
            if already == last_modified {
                continue;
            }
            let mut addon_files: Vec<String> = Vec::new();
            for file_path in super::fsutil::walk_files(&addon_dir) {
                let name = file_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if name != "mod.json" && name != "sound.cache" {
                    let rel = super::fsutil::relpath(&file_path, &addon_dir);
                    addon_files.push(super::fsutil::path_to_unix(&rel));
                }
            }
            new_or_updated += 1;
            let entry = metadata.entry(addon_name).or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
            if !entry.is_object() { *entry = serde_json::Value::Object(serde_json::Map::new()); }
            if let Some(obj) = entry.as_object_mut() {
                obj.insert("last_modified".to_string(), serde_json::json!(last_modified));
                obj.insert("files".to_string(), serde_json::json!(addon_files));
                obj.insert("file_count".to_string(), serde_json::json!(addon_files.len()));
            }
        }
        new_or_updated > 0
    }

    pub fn delete_addons(&self, addon_dir_names: &[String], metadata: &mut AddonMetadata) -> (bool, String) {
        let mut errors = Vec::new();
        for folder_name in addon_dir_names {
            let addon_path = self.config.addons_dir.join(folder_name);
            if addon_path.exists() && addon_path.is_dir() {
                if super::fsutil::delete(&addon_path, true).is_err() {
                    errors.push(format!("Failed to delete {folder_name}"));
                }
            }
        }
        if !errors.is_empty() {
            return (false, super::text::bullet_list(&errors, super::text::DEFAULT_LIST_LIMIT, "errors", ""));
        }
        for folder_name in addon_dir_names {
            metadata.remove(folder_name);
        }
        (true, "Selected addons have been deleted.".to_string())
    }
}

fn parse_addon_info(map: &serde_json::Map<String, Value>, addon_name: &str) -> AddonInfo {
    AddonInfo {
        addon_name: map.get("addon_name").and_then(|v| v.as_str()).unwrap_or(addon_name).to_string(),
        type_: map.get("type").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string(),
        description: map.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        contents: map.get("contents").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
        file_path: addon_name.to_string(),
        version: map.get("version").and_then(|v| v.as_str()).map(|s| s.to_string()),
        color: map.get("color").and_then(|v| v.as_str()).map(|s| s.to_string()),
        gamebanana_link: map.get("gamebanana_link").and_then(|v| v.as_str()).map(|s| s.to_string()),
        preloader_installed: map.get("preloader_installed").and_then(|v| v.as_bool()).unwrap_or(false),
    }
}

