//! `core.handlers.sound_handler`

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use regex::Regex;

use super::vpk::VpkFile;

pub const SOUND_EXTENSIONS: &[&str] = &[".wav", ".mp3"];
const VPK_NO_PREFIX: &[&str] = &["misc", "vo", "ui"];
const SPECIAL_CHARS: &[char] = &['*', '#', '@', '>', '<', '^', '(', ')', '{', '}', '$', '!', '?', '&', '~', '`', '+', '%'];

pub struct SoundResult {
    pub files_moved: usize,
    pub scripts_updated: usize,
    pub scripts_copied: usize,
    pub message: String,
}

pub struct SoundMapping {
    pub source_file: PathBuf,
    pub canonical_path: String,
    pub final_path: String,
    pub filename: String,
}

pub fn process_temp_sound_mods(temp_mods_dir: &Path, backup_scripts_dir: &Path, vpk_paths: &[PathBuf]) -> Option<SoundResult> {
    let temp_sound_dir = temp_mods_dir.join("sound");
    if !temp_sound_dir.exists() {
        return None;
    }
    let all_sound_files: Vec<PathBuf> = super::fsutil::walk_files(&temp_sound_dir)
        .into_iter()
        .filter(|f| SOUND_EXTENSIONS.iter().any(|ext| f.to_string_lossy().to_lowercase().ends_with(ext)))
        .collect();
    if all_sound_files.is_empty() {
        return None;
    }

    let file_mappings = create_vpk_based_mappings(&all_sound_files, vpk_paths);
    if file_mappings.is_empty() {
        return Some(SoundResult {
            files_moved: 0,
            scripts_updated: 0,
            scripts_copied: 0,
            message: "No sound files found in VPK for mapping".to_string(),
        });
    }

    let canonical_paths: Vec<String> = file_mappings.iter().map(|m| m.canonical_path.clone()).collect();
    let needed_scripts = identify_needed_scripts(&canonical_paths, backup_scripts_dir);
    let temp_scripts_dir = temp_mods_dir.join("scripts");
    let copied_scripts = copy_needed_scripts(&needed_scripts, &temp_scripts_dir);
    let moved_files = move_sound_files(&file_mappings);
    let modified_scripts = if !copied_scripts.is_empty() && !file_mappings.is_empty() {
        update_script_paths(&copied_scripts, &file_mappings)
    } else {
        Vec::new()
    };
    Some(SoundResult {
        files_moved: moved_files.len(),
        scripts_updated: modified_scripts.len(),
        scripts_copied: copied_scripts.len(),
        message: format!("Moved {} sounds, updated {} scripts", moved_files.len(), copied_scripts.len()),
    })
}

pub fn identify_needed_scripts(canonical_paths: &[String], backup_scripts_dir: &Path) -> Vec<String> {
    let mut needed_scripts: HashSet<String> = HashSet::new();
    let mut paths_to_match: HashSet<String> = HashSet::new();
    for path in canonical_paths {
        let normalized_path = path.replace('\\', "/").to_lowercase();
        // Python `Path.with_suffix('')` + `.replace('\\','/')`
        paths_to_match.insert(strip_suffix_py(&normalized_path).replace('\\', "/"));
    }
    // scan all *sound*.txt
    let script_files = super::fnmatch::glob(backup_scripts_dir, "*sound*.txt");
    for script_file in script_files {
        let Ok(content) = super::fsutil::read_text_lossy(&script_file) else { continue };
        let normalized_content = content.to_lowercase().replace('\\', "/");
        for path in &paths_to_match {
            if normalized_content.contains(path.as_str()) {
                needed_scripts.insert(script_file.to_string_lossy().to_string());
            }
        }
    }
    needed_scripts.into_iter().collect()
}

fn strip_suffix_py(p: &str) -> String {
    // Python Path.with_suffix(''): strip last extension on final component
    let (dir, file) = match p.rfind('/') {
        Some(idx) => (&p[..idx], &p[idx + 1..]),
        None => ("", p),
    };
    let stem = match file.rfind('.') {
        Some(idx) if idx > 0 => &file[..idx],
        _ => file,
    };
    if dir.is_empty() {
        stem.to_string()
    } else {
        format!("{dir}/{stem}")
    }
}

pub fn copy_needed_scripts(needed_scripts: &[String], temp_scripts_dir: &Path) -> Vec<String> {
    let _ = std::fs::create_dir_all(temp_scripts_dir);
    let mut copied = Vec::new();
    for script_file in needed_scripts {
        let src = PathBuf::from(script_file);
        let name = src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let target = temp_scripts_dir.join(name);
        if super::fsutil::copyfile(&src, &target).is_ok() {
            copied.push(target.to_string_lossy().to_string());
        }
    }
    copied
}

pub fn create_vpk_based_mappings(sound_files: &[PathBuf], vpk_paths: &[PathBuf]) -> Vec<SoundMapping> {
    let mut vpk_files: Vec<VpkFile> = Vec::new();
    for vpk_path in vpk_paths {
        match VpkFile::open(vpk_path) {
            Ok(v) => vpk_files.push(v),
            Err(_) => {}
        }
    }
    if vpk_files.is_empty() {
        return Vec::new();
    }

    let mut file_mappings = Vec::new();
    let mut files_to_remove = Vec::new();

    for sound_file in sound_files {
        let filename = sound_file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let mut canonical_path: Option<String> = None;
        for vpk in &vpk_files {
            if let Some(p) = vpk.find_file_path(&filename) {
                // remove 'sound/' prefix
                canonical_path = Some(if p.len() >= 6 { p[6..].to_string() } else { p.clone() });
                break;
            }
        }
        if let Some(canonical) = canonical_path {
            let canonical_parts: Vec<&str> = canonical.split('/').collect();
            let first = canonical_parts.first().copied().unwrap_or("");
            let final_path = if VPK_NO_PREFIX.contains(&first) {
                canonical.clone()
            } else {
                format!("misc/{canonical}")
            };
            file_mappings.push(SoundMapping {
                source_file: sound_file.clone(),
                canonical_path: canonical,
                final_path,
                filename,
            });
        } else {
            files_to_remove.push(sound_file.clone());
        }
    }

    for file_to_remove in files_to_remove {
        let _ = std::fs::remove_file(file_to_remove);
    }
    file_mappings
}

pub fn move_sound_files(file_mappings: &[SoundMapping]) -> Vec<(String, String)> {
    let mut moved = Vec::new();
    for mapping in file_mappings {
        let source_file = &mapping.source_file;
        // find parent named 'sound'
        let mut sound_dir: Option<PathBuf> = None;
        for parent in source_file.ancestors() {
            if parent.file_name().map(|n| n.to_string_lossy() == "sound").unwrap_or(false) {
                sound_dir = Some(parent.to_path_buf());
                break;
            }
        }
        let Some(sound_dir) = sound_dir else { break };
        let target_path = sound_dir.join(&mapping.final_path);
        if let Some(parent) = target_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if source_file != &target_path {
            if super::fsutil::move_path(source_file, &target_path).is_ok() {
                moved.push((source_file.to_string_lossy().to_string(), target_path.to_string_lossy().to_string()));
            }
        }
    }
    moved
}

pub fn update_script_files(script_files: &[String], path_mappings: &[(String, String)]) -> Vec<String> {
    let mut modified_files = Vec::new();
    for script_file in script_files {
        let Ok(mut content) = super::fsutil::read_text_lossy(Path::new(script_file)) else { continue };
        let original_content = content.clone();
        for (old_path, new_path) in path_mappings {
            let old_path = old_path.replace('\\', "/");
            let new_path = new_path.replace('\\', "/");
            // escape old path, make slashes flexible
            let escaped_old = regex::escape(&old_path).replace('/', "[/\\\\]");
            let pattern_str = format!(r#"("wave"\s*")([^"]*{escaped_old}[^"]*?)(")"#);
            let Ok(pattern) = Regex::new(&format!("(?i){pattern_str}")) else { continue };
            let old_path_re = Regex::new(&format!("(?i){}", regex::escape(&old_path))).ok();

            let new_path_clone = new_path.clone();
            content = pattern
                .replace_all(&content, |caps: &regex::Captures| {
                    let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                    let wave_path = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                    let suffix = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                    // special prefix chars
                    let mut special_prefix = String::new();
                    let mut actual_path = wave_path.to_string();
                    let chars: Vec<char> = wave_path.chars().collect();
                    let mut idx = 0;
                    while idx < chars.len() && SPECIAL_CHARS.contains(&chars[idx]) {
                        special_prefix.push(chars[idx]);
                        idx += 1;
                    }
                    if idx > 0 {
                        actual_path = chars[idx..].iter().collect();
                    }
                    let normalized_actual = actual_path.replace('\\', "/");
                    if let Some(re) = &old_path_re {
                        if re.is_match(&normalized_actual) {
                            let new_actual = re.replace_all(&normalized_actual, new_path_clone.as_str()).to_string();
                            return format!("{prefix}{special_prefix}{new_actual}{suffix}");
                        }
                    }
                    caps.get(0).map(|m| m.as_str().to_string()).unwrap_or_default()
                })
                .to_string();
        }
        if content != original_content {
            if std::fs::write(script_file, &content).is_ok() {
                modified_files.push(script_file.clone());
            }
        }
    }
    modified_files
}

pub fn update_script_paths(script_files: &[String], file_mappings: &[SoundMapping]) -> Vec<String> {
    let mut path_mappings: HashMap<String, String> = HashMap::new();
    for mapping in file_mappings {
        let canonical = mapping.canonical_path.replace('\\', "/");
        let final_path = mapping.final_path.replace('\\', "/");
        path_mappings.insert(canonical, final_path);
    }
    let pairs: Vec<(String, String)> = path_mappings.into_iter().collect();
    update_script_files(script_files, &pairs)
}

