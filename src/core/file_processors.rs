//! `core.operations.file_processors`

use std::path::{Path, PathBuf};

use super::fnmatch::glob;
use super::fsutil::walk_files;
use super::pcf::{get_parent_elements, PcfFile};
use super::vpk::VpkFile;

pub fn pcf_empty_root_processor(pcf: &mut PcfFile) {
    if let Some(root) = pcf.elements.get_mut(0) {
        root.attributes.insert(b"particleSystemDefinitions".to_vec(), super::pcf::AttrValue::ElementArray(Vec::new()));
    }
}

/// find_pos: replace all occurrences of `val` in `data` with spaces, return count
pub fn find_pos(data: &mut Vec<u8>, val: &[u8]) -> usize {
    let mut count = 0;
    let val_len = val.len();
    let mut pos = 0usize;
    if val_len == 0 {
        return 0;
    }
    loop {
        match find_subslice(&data[pos..], val) {
            Some(idx) => {
                let abs = pos + idx;
                for b in data[abs..abs + val_len].iter_mut() {
                    *b = b' ';
                }
                count += 1;
                pos = abs + val_len;
            }
            None => break,
        }
    }
    count
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub const GET_VAL: &[&[u8]] = &[
    b"\"$ignorez\"\t\"1\"",
    b"\"$ignorez\"\t1",
    b"$ignorez\t\"1\"",
    b"$ignorez\t1",
    b"\"$ignorez\" \"1\"",
    b"\"$ignorez\" 1",
    b"$ignorez \"1\"",
    b"$ignorez 1",
];

/// `game_type` — comment/uncomment `type multiplayer_only` in gameinfo.txt
pub fn game_type(file_path: &Path, uninstall: bool) -> std::io::Result<bool> {
    let content = std::fs::read_to_string(file_path)?;
    // Python universal newlines -> '\n'
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = content.split_inclusive('\n').map(|s| s.to_string()).collect();
    if lines.is_empty() && !content.is_empty() {
        lines = vec![content.clone()];
    }
    // split_inclusive keeps ends; Python readlines() too
    let mut found = false;
    for line in lines.iter_mut() {
        if line.contains("type") && line.contains("multiplayer_only") {
            if uninstall && line.contains("//") {
                // remove first occurrence of "//"
                if let Some(idx) = line.find("//") {
                    line.replace_range(idx..idx + 2, "");
                }
                found = true;
            } else if !uninstall && !line.contains("//") {
                if let Some(idx) = line.find("type") {
                    line.replace_range(idx..idx, "//");
                }
                found = true;
            }
        }
    }
    if found {
        std::fs::write(file_path, lines.concat())?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn check_game_type(file_path: &Path) -> bool {
    let Ok(content) = std::fs::read_to_string(file_path) else { return false };
    let content = content.replace("\r\n", "\n").replace('\r', "\n");
    for line in content.split('\n') {
        if line.contains("type") && line.contains("multiplayer_only") && line.contains("//") {
            return true;
        }
    }
    false
}

pub fn should_process_file(file_path: &str) -> bool {
    let target_paths = [
        "materials/effects/",
        "materials/models/",
        "materials/particle/",
        "materials/particles/",
        "materials/prediction/",
        "materials/sprites/healbeam",
    ];
    let path_lower = file_path.to_lowercase();
    target_paths.iter().any(|t| path_lower.contains(t)) && path_lower.ends_with(".vmt")
}

/// `initialize_pcf`
pub fn initialize_pcf(dir: &Path) -> Result<(PcfFile, std::collections::HashSet<String>), String> {
    let default_base_path = dir.join("disguise.pcf");
    if !default_base_path.exists() {
        return Err(format!(
            "Vanilla particle staging folder is missing files:\n{}\n\nThe folder was populated at startup but is missing files now.",
            dir.display()
        ));
    }
    let default_base_pcf = PcfFile::load(&default_base_path).map_err(|e| e.to_string())?;
    let parents = get_parent_elements(&default_base_pcf);
    Ok((default_base_pcf, parents))
}

pub fn get_from_vpk(vpk_path: &Path) {
    // check if VPK contains target paths before processing
    let process = match VpkFile::open(vpk_path) {
        Ok(vpk) => vpk.list_files().iter().any(|f| should_process_file(f)),
        Err(_) => false,
    };
    if !process {
        return;
    }
    if let Ok(mut data) = std::fs::read(vpk_path).map(|d| d.to_vec()) {
        let mut total = 0usize;
        for val in GET_VAL {
            total += find_pos(&mut data, val);
        }
        if total > 0 {
            let _ = std::fs::write(vpk_path, data);
        }
    }
}

pub fn get_from_file(file_path: &Path) -> usize {
    let Ok(mut data) = std::fs::read(file_path).map(|d| d.to_vec()) else { return 0 };
    let mut total = 0usize;
    for val in GET_VAL {
        total += find_pos(&mut data, val);
    }
    if total > 0 {
        let _ = std::fs::write(file_path, data);
    }
    total
}

pub fn get_from_custom_dir(custom_dir: &Path) {
    if !custom_dir.exists() {
        return;
    }
    let target_paths = [
        "materials/effects/",
        "materials/models/",
        "materials/particle/",
        "materials/particles/",
        "materials/prediction/",
        "materials/sprites/healbeam",
    ];
    // process VPK files
    for vpk_file in glob(custom_dir, "*.vpk") {
        if vpk_file.is_file() {
            get_from_vpk(&vpk_file);
        }
    }
    // process files in subdirs
    if let Ok(rd) = std::fs::read_dir(custom_dir) {
        for directory in rd.flatten() {
            let directory = directory.path();
            if !directory.is_dir() {
                continue;
            }
            for file_path in walk_files(&directory) {
                let rel = super::fsutil::relpath(&file_path, &directory);
                let rel_s = super::fsutil::path_to_unix(&rel);
                if target_paths.iter().any(|t| rel_s.starts_with(t)) {
                    get_from_file(&file_path);
                }
            }
        }
    }
    let _ = PathBuf::new();
}
