//! `core.handlers.file_handler`

use std::path::{Path, PathBuf};

use super::config::Config;
use super::pcf::PcfFile;
use super::vpk::VpkFile;

pub struct FileHandler {
    pub vpk: VpkFile,
    pub temp_dir: PathBuf,
}

pub fn generate_config(has_mastercomfig: bool, needs_quickprecache: bool, show_console: bool) -> String {
    let mut config_parts = vec![
        "sv_pure -1; sv_allow_point_servercommand always; map itemtest; wait 10; script_execute randommenumusic; disconnect; wait 1; clear".to_string(),
    ];
    if has_mastercomfig {
        config_parts.push("exec comfig/echo".to_string());
    }
    if needs_quickprecache {
        config_parts.push("exec quickprecache.cfg".to_string());
    }
    let mut final_part = "playmenumusic".to_string();
    if show_console {
        final_part += "; showconsole";
    }
    final_part += "; exec w/kitty.cfg";
    config_parts.push(final_part);
    config_parts.join("; ") + "\n"
}

pub fn copy_config_files(config: &Config, custom_content_dir: &Path) {
    let backup_dir = config.builtin_backup_dir();
    for file in [
        "cfg/w/config.cfg",
        "cfg/w/kitty.cfg",
        "scripts/vscripts/randommenumusic.nut",
        "resource/ui/vguipreload.res",
    ] {
        let src = backup_dir.join(file);
        let dst = custom_content_dir.join(file);
        let _ = super::fsutil::copyfile(&src, &dst);
    }
}

impl FileHandler {
    pub fn new(config: &Config, vpk_file: &Path) -> FileHandler {
        FileHandler {
            vpk: VpkFile::open(vpk_file).unwrap_or_else(|_| VpkFile::open_no_parse_public(vpk_file)),
            temp_dir: config.temp_dir.clone(),
        }
    }

    pub fn list_pcf_files(&self) -> Vec<String> {
        self.vpk.find_files("*.pcf")
    }

    pub fn list_vmt_files(&self) -> Vec<String> {
        self.vpk.find_files("*.vmt")
    }

    pub fn process_file_bytes(&self, file_name: &str, content: &[u8]) -> bool {
        // if it's just a filename, find its full path
        let full_path = if !file_name.contains('/') {
            match self.vpk.find_file_path(file_name) {
                Some(p) => p,
                None => {
                    eprintln!("Could not find file: {file_name}");
                    return false;
                }
            }
        } else {
            file_name.to_string()
        };

        let file_info = match self.vpk.get_file_info(&full_path) {
            Some(i) => i,
            None => {
                eprintln!("Failed to get file info for {full_path}");
                return false;
            }
        };
        let original_size = file_info.entry_length as usize;

        let mut new_data = content.to_vec();
        if new_data.len() != original_size {
            if new_data.len() < original_size {
                let padding_needed = original_size - new_data.len();
                new_data.extend(std::iter::repeat(b' ').take(padding_needed));
            } else {
                eprintln!(
                    "{file_name} is {} bytes larger than original!",
                    new_data.len() - original_size
                );
                return false;
            }
        }

        self.vpk.patch_file(&full_path, &new_data, false)
    }

    pub fn process_file_pcf(&self, file_name: &str, pcf: &PcfFile) -> bool {
        let temp_path = self.temp_dir.join(format!("temp_{}", Path::new(file_name).file_name().and_then(|s| s.to_str()).unwrap_or("temp")));
        if let Some(parent) = temp_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let bytes = pcf.encode_bytes();
        let result = self.process_file_bytes(file_name, &bytes);
        let _ = std::fs::remove_file(&temp_path);
        result
    }
}
