//! `core.quickprecache` — make_precache_list + QuickPrecache + StudioMDL + r_rootlod.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::constants::{QUICKPRECACHE_FILE_SUFFIXES, QUICKPRECACHE_MODEL_LIST};
use super::vpk::VpkFile;

pub const MAX_SPLIT_SIZE: usize = 2048;

pub fn get_model_name(model: &str) -> String {
    format!("$modelname \"{model}.mdl\"\n")
}

pub fn get_include_model(include: &str) -> String {
    format!("$includemodel \"{include}\"\n")
}

pub fn get_precache_string_builder(index: usize) -> String {
    get_model_name(&format!("precache_{index}"))
}

pub fn header_reserve() -> usize {
    get_precache_string_builder(9999).chars().count()
}

pub fn handle_string(input: &str) -> String {
    let mut s = input.trim().to_string();
    s = s.replace('"', "");
    if let Some(rest) = s.strip_prefix("models/") {
        s = rest.to_string();
    }
    if let Some(idx) = s.find("//") {
        s = s[..idx].trim().to_string();
    }
    if !s.ends_with(".mdl") {
        s.push_str(".mdl");
    }
    s
}

pub fn load_list_from_file(list_file: &str) -> HashSet<String> {
    let mut model_list = HashSet::new();
    if let Ok(content) = std::fs::read_to_string(list_file) {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            let model = handle_string(line);
            if !model.is_empty() {
                model_list.insert(model);
            }
        }
    }
    model_list
}

// ---------------- precache_list ----------------

fn should_quickprecache(file_path: &str) -> bool {
    let lower = file_path.to_lowercase();
    QUICKPRECACHE_MODEL_LIST.iter().any(|kw| lower.contains(kw))
}

fn process_file_to_model_path(file_path: &str) -> String {
    for suffix in QUICKPRECACHE_FILE_SUFFIXES {
        if file_path.ends_with(suffix) {
            return format!("{}.mdl", &file_path[..file_path.len() - suffix.len()]);
        }
    }
    file_path.to_string()
}

pub fn manage_folder(folder_path: &Path) -> HashSet<String> {
    let mut model_set = HashSet::new();
    for file_path in super::fsutil::walk_files(folder_path) {
        let rel = super::fsutil::relpath(&file_path, folder_path);
        // Python str(relative) uses OS sep; keep native then check
        let relative_path = rel.to_string_lossy().to_string();
        if !should_quickprecache(&relative_path) {
            continue;
        }
        if QUICKPRECACHE_FILE_SUFFIXES.iter().any(|s| relative_path.ends_with(s)) {
            let model_path = super::fsutil::path_to_unix(Path::new(&process_file_to_model_path(&relative_path))).to_lowercase();
            model_set.insert(model_path);
        }
    }
    model_set
}

pub fn manage_vpk(vpk_path: &Path) -> HashSet<String> {
    let mut model_set = HashSet::new();
    if let Ok(vpk_file) = VpkFile::open(vpk_path) {
        let model_files = vpk_file.find_files("models/");
        for file_path in model_files {
            if !should_quickprecache(&file_path) {
                continue;
            }
            if QUICKPRECACHE_FILE_SUFFIXES.iter().any(|s| file_path.ends_with(s)) {
                if let Some(relative) = file_path.strip_prefix("models/") {
                    let model_path = process_file_to_model_path(relative).to_lowercase();
                    model_set.insert(model_path);
                }
            }
        }
    }
    model_set
}

pub fn make_precache_list(game_path: &Path) -> HashSet<String> {
    let mut model_list = HashSet::new();
    let custom_folder = game_path.join("tf").join("custom");
    if custom_folder.is_dir() {
        if let Ok(rd) = std::fs::read_dir(&custom_folder) {
            for file in rd.flatten() {
                let p = file.path();
                if p.is_dir() && !p.file_name().map(|n| n.to_string_lossy().contains("disabled")).unwrap_or(false) {
                    model_list.extend(manage_folder(&p));
                } else if p.is_file() && p.file_name().map(|n| n.to_string_lossy().ends_with(".vpk")).unwrap_or(false) {
                    model_list.extend(manage_vpk(&p));
                }
            }
        }
    }
    let exclusions = ["decompiled ", "competitive_badge", "gameplay_cosmetic", "player/items/", "workshop/player/items/"];
    model_list.into_iter().filter(|m| !exclusions.iter().any(|e| m.contains(e))).collect()
}

// ---------------- r_rootlod ----------------

pub fn check_root_lod(game_path: &Path) -> bool {
    let config_file = game_path.join("tf").join("cfg").join("config.cfg");
    if !config_file.exists() {
        return false;
    }
    let Ok(mut config_text) = std::fs::read_to_string(&config_file) else { return false };
    if let Some(root_lod_index) = config_text.find("r_rootlod") {
        let end_index = config_text[root_lod_index..].find('\n').map(|p| root_lod_index + p).unwrap_or(config_text.len());
        let old_line = &config_text[root_lod_index..end_index];
        config_text = config_text.replace(old_line, "r_rootlod \"0\"");
    } else {
        if !config_text.ends_with('\n') {
            config_text.push('\n');
        }
        config_text.push_str("r_rootlod \"0\"\n");
    }
    let _ = std::fs::write(&config_file, config_text);
    true
}

// ---------------- StudioMDL ----------------

pub enum StudioMdlVersion {
    Missing,
    StudioMdl32, // game_path/bin/studiomdl.exe
    BundledSdk,
}

pub struct StudioMdl {
    pub game_path: PathBuf,
    pub bundled_studiomdl_path: PathBuf,
    pub version: StudioMdlVersion,
}

impl StudioMdl {
    pub fn new(game_path: &Path, bundled_studiomdl_path: PathBuf) -> Result<StudioMdl, String> {
        let studio32 = game_path.join("bin").join("studiomdl.exe");
        let version = if studio32.exists() {
            StudioMdlVersion::StudioMdl32
        } else if bundled_studiomdl_path.exists() {
            StudioMdlVersion::BundledSdk
        } else {
            StudioMdlVersion::Missing
        };
        if matches!(version, StudioMdlVersion::Missing) {
            return Err("StudioMDL.exe not found in game directory or bundled SDK location.\nPlease ensure TF2 is properly installed or check the installation.".to_string());
        }
        Ok(StudioMdl { game_path: game_path.to_path_buf(), bundled_studiomdl_path, version })
    }

    pub fn make_model(&self, qc_file: &Path) -> bool {
        if matches!(self.version, StudioMdlVersion::Missing) {
            return false;
        }
        let exe_path = match self.version {
            StudioMdlVersion::BundledSdk => self.bundled_studiomdl_path.clone(),
            StudioMdlVersion::StudioMdl32 => self.game_path.join("bin").join("studiomdl.exe"),
            StudioMdlVersion::Missing => return false,
        };
        let tf_path = self.game_path.join("tf");
        // windows
        let output = Command::new(&exe_path)
            .arg("-game")
            .arg(&tf_path)
            .arg("-nop4")
            .arg("-verbose")
            .arg(qc_file)
            .output();
        match output {
            Ok(out) => out.status.success(),
            Err(_) => false,
        }
    }
}

// ---------------- QuickPrecache ----------------

pub struct QuickPrecache {
    pub game_path: PathBuf,
    pub debug: bool,
    pub model_list: HashSet<String>,
    pub builder_index: usize,
    pub studio_mdl: Option<StudioMdl>,
    pub failed_vpks: Vec<PathBuf>,
    pub failed_compiles: Vec<String>,
    pub temp_dir: PathBuf,
    pub temp_files: Vec<PathBuf>,
    pub compiled_count: usize,
    pub total_compiles: usize,
    pub bundled_studiomdl_path: PathBuf,
    /// `_QuickPrecache.vpk` source (embedded asset extracted at runtime)
    pub quickprecache_vpk_source: PathBuf,
    pub custom_dir: PathBuf,
}

impl QuickPrecache {
    pub fn new(config: &super::config::Config, game_path: &Path, debug: bool) -> QuickPrecache {
        QuickPrecache {
            game_path: game_path.to_path_buf(),
            debug,
            model_list: HashSet::new(),
            builder_index: 0,
            studio_mdl: None,
            failed_vpks: Vec::new(),
            failed_compiles: Vec::new(),
            temp_dir: config.temp_dir.clone(),
            temp_files: Vec::new(),
            compiled_count: 0,
            total_compiles: 0,
            bundled_studiomdl_path: config.builtin_dir.join("studio").join("studiomdl.exe"),
            quickprecache_vpk_source: config.builtin_dir.join("_QuickPrecache.vpk"),
            custom_dir: game_path.join("tf").join("custom"),
        }
    }

    pub fn flush_files(&self) -> usize {
        let models_folder = self.game_path.join("tf").join("models");
        let mut count = 0;
        if models_folder.exists() {
            if let Ok(rd) = std::fs::read_dir(&models_folder) {
                for file in rd.flatten() {
                    let name = file.file_name().to_string_lossy().to_string();
                    if name == "precache.mdl" || (name.starts_with("precache_") && name.ends_with(".mdl")) {
                        let _ = std::fs::remove_file(file.path());
                        count += 1;
                    }
                }
            }
        }
        count
    }

    pub fn split_into_builders(&self, strings: &HashSet<String>) -> Vec<String> {
        // constrained_batches(lines, MAX_SPLIT_SIZE - HEADER_RESERVE, strict=True)
        let mut sorted: Vec<String> = strings.iter().cloned().collect();
        sorted.sort();
        let lines: Vec<String> = sorted.iter().map(|s| get_include_model(s)).collect();
        let max_size = MAX_SPLIT_SIZE.saturating_sub(header_reserve());
        let mut batches: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut current_len = 0usize;
        for line in lines {
            let line_len = line.chars().count();
            if line_len > max_size {
                // strict=True would raise; produce single batch
                if !current.is_empty() {
                    batches.push(std::mem::take(&mut current));
                    current_len = 0;
                }
                batches.push(line);
                continue;
            }
            if current_len + line_len > max_size && current_len > 0 {
                batches.push(std::mem::take(&mut current));
                current_len = 0;
            }
            current.push_str(&line);
            current_len += line_len;
        }
        if !current.is_empty() {
            batches.push(current);
        }
        batches
    }

    fn write_temp_qc(&mut self, data: &str) -> PathBuf {
        let _ = std::fs::create_dir_all(&self.temp_dir);
        let name = format!("tmp{}.qc", uuid_like());
        let path = self.temp_dir.join(name);
        let _ = std::fs::write(&path, data);
        if !self.debug {
            self.temp_files.push(path.clone());
        }
        path
    }

    pub fn make_precache_sub_list(&mut self, strings: &HashSet<String>) {
        let bodies = self.split_into_builders(strings);
        self.total_compiles = bodies.len() + 1;
        self.compiled_count = 0;
        let start_index = self.builder_index;
        for (offset, body) in bodies.iter().enumerate() {
            let index = start_index + offset;
            let filename = format!("precache_{index}.qc");
            let data = format!("{}{}", get_precache_string_builder(index), body);
            let temp_path = self.write_temp_qc(&data);
            let ok = self.studio_mdl.as_ref().map(|s| s.make_model(&temp_path)).unwrap_or(false);
            self.compiled_count += 1;
            if !ok {
                self.failed_compiles.push(filename);
            }
        }
        self.builder_index += bodies.len();
    }

    pub fn make_precache_list_file(&mut self) -> bool {
        let mut data = get_model_name("precache");
        for i in 0..self.builder_index {
            data += &get_include_model(&format!("precache_{i}.mdl"));
        }
        let temp_path = self.write_temp_qc(&data);
        let result = self.studio_mdl.as_ref().map(|s| s.make_model(&temp_path)).unwrap_or(false);
        self.compiled_count += 1;
        result
    }

    pub fn cleanup(&self) {
        for temp_file in &self.temp_files {
            let _ = std::fs::remove_file(temp_file);
        }
    }

    pub fn run(&mut self, auto: bool, list_file: &str, flush: bool) -> bool {
        // step 1: flush old files
        self.flush_files();
        if flush {
            return true;
        }
        // init studio mdl
        match StudioMdl::new(&self.game_path, self.bundled_studiomdl_path.clone()) {
            Ok(s) => self.studio_mdl = Some(s),
            Err(_) => return false,
        }
        // step 2
        check_root_lod(&self.game_path);
        // step 3
        if auto {
            self.model_list = make_precache_list(&self.game_path);
            if !list_file.is_empty() {
                // save list
                let mut sorted: Vec<String> = self.model_list.iter().cloned().collect();
                sorted.sort();
                let _ = std::fs::write(list_file, sorted.join("\n") + "\n");
            }
        } else {
            let list_file = if list_file.is_empty() { "precachelist.txt" } else { list_file };
            self.model_list = load_list_from_file(list_file);
        }
        // step 4
        let list = self.model_list.clone();
        self.make_precache_sub_list(&list);
        self.make_precache_list_file();
        // step 5
        if !self.debug {
            self.cleanup();
        }
        true
    }
}

fn uuid_like() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{n:x}")
}
