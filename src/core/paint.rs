//! `core.handlers.paint_handler`

use std::path::{Path, PathBuf};

use super::constants::COSMETIC_VMT_PATHS;
use super::file_handler::FileHandler;
use super::vpk::{get_vpk_name, VpkFile};

pub fn find_cosmetics(config: &super::config::Config, tf_path: &Path, proxy_name: &[u8]) -> Vec<(String, Vec<u8>)> {
    let vpk_path = tf_path.join(get_vpk_name(tf_path));
    let Ok(vpk) = VpkFile::open(&vpk_path) else { return Vec::new() };
    let file_handler = FileHandler::new(config, &vpk_path);
    let mut results = Vec::new();
    for vmt_path in file_handler.list_vmt_files() {
        let normalized = vmt_path.replace('\\', "/");
        if !COSMETIC_VMT_PATHS.iter().any(|p| normalized.starts_with(p)) {
            continue;
        }
        if let Some(content) = vpk.get_file_data(&vmt_path) {
            if !content.is_empty() && contains_bytes(&content, proxy_name) {
                results.push((vmt_path, content));
            }
        }
    }
    results
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

pub fn replace_bytes(haystack: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(haystack.len());
    let mut i = 0;
    while i < haystack.len() {
        if i + needle.len() <= haystack.len() && &haystack[i..i + needle.len()] == needle {
            out.extend_from_slice(replacement);
            i += needle.len();
        } else {
            out.push(haystack[i]);
            i += 1;
        }
    }
    out
}

pub fn disable_paints(config: &super::config::Config, tf_path: &Path) -> usize {
    let file_handler = FileHandler::new(config, &tf_path.join(get_vpk_name(tf_path)));
    let painted = find_cosmetics(config, tf_path, b"\"ItemTintColor\"");
    let mut patched = 0;
    for (vmt_path, content) in painted {
        let modified = replace_bytes(&content, b"\"ItemTintColor\"", b"\"XtemTintColor\"");
        if file_handler.process_file_bytes(&vmt_path, &modified) {
            patched += 1;
        }
    }
    patched
}

pub fn enable_paints(config: &super::config::Config, tf_path: &Path) -> usize {
    let file_handler = FileHandler::new(config, &tf_path.join(get_vpk_name(tf_path)));
    let disabled = find_cosmetics(config, tf_path, b"\"XtemTintColor\"");
    if disabled.is_empty() {
        return 0;
    }
    let mut restored = 0;
    for (vmt_path, content) in disabled {
        let modified = replace_bytes(&content, b"\"XtemTintColor\"", b"\"ItemTintColor\"");
        if file_handler.process_file_bytes(&vmt_path, &modified) {
            restored += 1;
        }
    }
    restored
}

pub fn _unused(_: PathBuf) {}
