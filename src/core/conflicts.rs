//! `core.services.conflicts`

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

pub const LEGACY_MCP_FOLDERS: &[&str] = &["_modern casual preloader"];
pub const LEGACY_MCP_FILES: &[&str] = &[
    "_mcp hellfire hale fix.vpk",
    "_mcp mvm victory screen fix.vpk",
    "_mcp saxton hale fix.vpk",
];

/// detect_addon_overwrites
pub fn detect_addon_overwrites(
    load_order: &[String],
    addon_contents: &BTreeMap<String, Vec<String>>,
    addon_name_mapping: Option<&BTreeMap<String, String>>,
) -> BTreeMap<String, BTreeMap<String, Vec<String>>> {
    let empty = BTreeMap::new();
    let mapping = addon_name_mapping.unwrap_or(&empty);
    let mut all_overwrites: BTreeMap<String, BTreeMap<String, Vec<String>>> = BTreeMap::new();

    for (pos, addon_name) in load_order.iter().enumerate() {
        let folder_name = mapping.get(addon_name).cloned().unwrap_or_else(|| addon_name.clone());
        let Some(addon_files) = addon_contents.get(&folder_name) else { continue };
        let addon_files_set: HashSet<&String> = addon_files.iter().collect();
        let mut overwrites: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (other_pos, other_name) in load_order.iter().enumerate() {
            if other_pos > pos {
                let other_folder_name = mapping.get(other_name).cloned().unwrap_or_else(|| other_name.clone());
                if let Some(other_files) = addon_contents.get(&other_folder_name) {
                    let other_set: HashSet<&String> = other_files.iter().collect();
                    let common: Vec<String> = addon_files_set.intersection(&other_set).map(|s| (*s).clone()).collect();
                    if !common.is_empty() {
                        overwrites.insert(other_name.clone(), common);
                    }
                }
            }
        }
        if !overwrites.is_empty() {
            all_overwrites.insert(addon_name.clone(), overwrites);
        }
    }
    all_overwrites
}

pub fn scan_for_legacy_conflicts(custom_dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    if !custom_dir.exists() {
        return found;
    }
    for folder_name in LEGACY_MCP_FOLDERS {
        let p = custom_dir.join(folder_name);
        if p.exists() && p.is_dir() {
            found.push(format!("Folder: {folder_name}"));
        }
    }
    for file_name in LEGACY_MCP_FILES {
        let p = custom_dir.join(file_name);
        if p.exists() && p.is_file() {
            found.push(format!("File: {file_name}"));
        }
    }
    found
}
