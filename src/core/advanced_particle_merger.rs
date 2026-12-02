//! `core.operations.advanced_particle_merger`

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::config::Config;
use super::particle_splits::{particle_splits, save_split_files, splits_for};
use super::pcf::{extract_elements, get_pcf_element_names, merge_pcf_files, PcfFile};
use super::pcf_rebuild::{load_particle_system_map, rebuild_particle_files};

pub fn sequential_merge(pcf_files: &mut Vec<PcfFile>) -> Option<PcfFile> {
    if pcf_files.is_empty() {
        return None;
    }
    let mut result = pcf_files.remove(0);
    for pcf in pcf_files.iter() {
        if merge_pcf_files(&mut result, pcf).is_err() {
            continue; // skipping PCF due to merge error
        }
    }
    Some(result)
}

pub fn default_max_size_for_mod_merge(pcf_files: &[PathBuf]) -> usize {
    // max by file size, first occurrence on ties
    let mut best = 0usize;
    let mut best_size = 0u64;
    for (i, file) in pcf_files.iter().enumerate() {
        let size = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        if i == 0 || size > best_size {
            best = i;
            best_size = size;
        }
    }
    best
}

pub fn find_duplicate_elements(pcf_files: &[PcfFile]) -> HashMap<String, Vec<usize>> {
    let mut element_sources: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, pcf) in pcf_files.iter().enumerate() {
        for element_name in get_pcf_element_names(pcf) {
            element_sources.entry(element_name).or_default().push(i);
        }
    }
    element_sources.into_iter().filter(|(_, v)| v.len() > 1).collect()
}

pub struct AdvancedParticleMerger<'a> {
    pub config: &'a Config,
    pub particle_map: HashMap<String, Vec<String>>,
    pub vpk_groups: HashMap<String, HashMap<String, Vec<PathBuf>>>,
}

impl<'a> AdvancedParticleMerger<'a> {
    pub fn new(config: &'a Config, _progress: Option<()>) -> AdvancedParticleMerger<'a> {
        let particle_map = load_particle_system_map(&config.particle_system_map_file()).unwrap_or_default();
        AdvancedParticleMerger {
            config,
            particle_map,
            vpk_groups: HashMap::new(),
        }
    }

    pub fn preprocess_vpk(&mut self, vpk_path: &Path) {
        let vpk_folder_name = vpk_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let out_dir = self.config.particles_dir.join(&vpk_folder_name);
        let excluded_patterns = ["dx80", "dx90"];
        let particles_dir = out_dir.join("particles");
        let mut particles_filter: Vec<PathBuf> = super::fnmatch::glob(&particles_dir, "*.pcf")
            .into_iter()
            .filter(|f| !excluded_patterns.iter().any(|p| f.to_string_lossy().to_lowercase().contains(p)))
            .collect();
        particles_filter.sort();

        // group files by target particle file
        for particle in &particles_filter {
            for (particle_file_target, elements_to_extract, source_pcf) in rebuild_particle_files(particle, &self.particle_map) {
                let count = self.vpk_groups.entry(vpk_folder_name.clone()).or_default().entry(particle_file_target.clone()).or_default().len();
                let output_path = self.config.temp_to_be_processed_dir.join(format!("{count}_{particle_file_target}"));
                if let Some(parent) = output_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let names: Vec<String> = elements_to_extract.into_iter().collect();
                let _ = extract_elements(&source_pcf, &names).save(&output_path);
                self.vpk_groups.entry(vpk_folder_name.clone()).or_default().entry(particle_file_target).or_default().push(output_path);
            }
        }

        self.process_vpk_group(&vpk_folder_name, &out_dir);
    }

    pub fn process_vpk_group(&mut self, vpk_name: &str, out_dir: &Path) {
        let groups = self.vpk_groups.get(vpk_name).cloned().unwrap_or_default();
        let mut keys: Vec<String> = groups.keys().cloned().collect();
        keys.sort();
        let particle_map = self.particle_map.clone();

        for particle_group in keys {
            let group_files = groups.get(&particle_group).cloned().unwrap_or_default();
            let mut pcf_files: Vec<PcfFile> = Vec::new();
            for p in &group_files {
                if let Ok(pcf) = PcfFile::load(p) {
                    pcf_files.push(pcf);
                }
            }
            let duplicates = find_duplicate_elements(&pcf_files);

            let result: PcfFile;
            let elements_we_have: HashSet<String>;

            if !duplicates.is_empty() {
                let choice = default_max_size_for_mod_merge(&group_files);
                let chosen_pcf = pcf_files.get(choice).cloned();
                elements_we_have = chosen_pcf.as_ref().map(|c| get_pcf_element_names(c).into_iter().collect()).unwrap_or_default();
                let mut chosen_pcf = chosen_pcf.unwrap_or_else(|| PcfFile::new(PathBuf::new()));
                // elements_we_still_need
                let elements_we_still_need = still_needed(&particle_map, &particle_group, &elements_we_have);
                if !elements_we_still_need.is_empty() {
                    let game_file_path = self.config.temp_to_be_referenced_dir.join(&particle_group);
                    if let Some(parent) = game_file_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if let Ok(game_file_in) = PcfFile::load(&game_file_path) {
                        let game_elements = extract_elements(&game_file_in, &elements_we_still_need);
                        if merge_pcf_files(&mut chosen_pcf, &game_elements).is_err() {
                            // keep chosen_pcf
                        }
                    }
                }
                result = chosen_pcf;
            } else {
                let mut merged = sequential_merge(&mut pcf_files.clone()).unwrap_or_else(|| PcfFile::new(PathBuf::new()));
                let have: HashSet<String> = get_pcf_element_names(&merged).into_iter().collect();
                let elements_we_still_need = still_needed(&particle_map, &particle_group, &have);
                if !elements_we_still_need.is_empty() {
                    let game_file_path = self.config.temp_to_be_referenced_dir.join(&particle_group);
                    if let Some(parent) = game_file_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if let Ok(game_file_in) = PcfFile::load(&game_file_path) {
                        let game_elements = extract_elements(&game_file_in, &elements_we_still_need);
                        // sequential_merge(pcf_files + [game_elements])
                        let mut all = pcf_files.clone();
                        all.push(game_elements);
                        merged = sequential_merge(&mut all).unwrap_or(merged);
                    }
                }
                result = merged;
            }

            // splits
            let splits_config = particle_splits();
            let is_split = splits_config.iter().any(|(orig, _)| orig == &particle_group);
            if is_split {
                let splits = splits_for(&particle_group);
                save_split_files(&result, out_dir, &splits);
            } else {
                let actual_particles = out_dir.join("actual_particles").join(&particle_group);
                if let Some(parent) = actual_particles.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = result.save(&actual_particles);
            }
        }

        // clear temp processed dir
        if let Ok(rd) = std::fs::read_dir(&self.config.temp_to_be_processed_dir) {
            for f in rd.flatten() {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
}

fn still_needed(particle_map: &HashMap<String, Vec<String>>, particle_group: &str, elements_we_have: &HashSet<String>) -> Vec<String> {
    let key = format!("particles/{particle_group}");
    let mut need = Vec::new();
    if let Some(all) = particle_map.get(&key) {
        for element in all {
            if !elements_we_have.contains(element) {
                need.push(element.clone());
            }
        }
    }
    need
}
