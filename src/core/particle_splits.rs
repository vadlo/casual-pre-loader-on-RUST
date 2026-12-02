//! `core.particle_splits` + PARTICLE_SPLITS + `migrate_old_particle_files`.

use std::collections::HashSet;
use std::path::PathBuf;

use super::config::Config;
use super::pcf::{extract_elements, get_pcf_element_names, PcfFile};

pub const PARTICLE_SPLITS_ITEM_FX: &str = "item_fx.pcf";
pub const PARTICLE_SPLITS_ITEM_FX_UNUSUALS: &str = "item_fx_unusuals.pcf";
pub const PARTICLE_SPLITS_ITEM_FX_GAMEPLAY: &str = "item_fx_gameplay.pcf";

/// ordered (original_file, [split_names])
pub fn particle_splits() -> Vec<(String, Vec<String>)> {
    vec![(
        PARTICLE_SPLITS_ITEM_FX.to_string(),
        vec![PARTICLE_SPLITS_ITEM_FX_UNUSUALS.to_string(), PARTICLE_SPLITS_ITEM_FX_GAMEPLAY.to_string()],
    )]
}

pub fn split_names() -> HashSet<String> {
    HashSet::new()
}

/// filter for item_fx_unusuals
pub fn item_fx_unusuals_filter(name: &str) -> bool {
    name.starts_with("unusual_") || name.starts_with("superrare_") || name == "superare_balloon"
}

/// save_split_files — `split_filters` resolved: for item_fx.pcf we hardcode
pub fn save_split_files(merged_pcf: &PcfFile, out_dir: &std::path::Path, split_names_ordered: &[(String, SplitFilter)]) {
    let mod_elements = get_pcf_element_names(merged_pcf);
    let mut split_elements: Vec<(String, HashSet<String>)> = Vec::new();
    let mut unmatched_elements: HashSet<String> = mod_elements.iter().cloned().collect();

    for (split_name, filter) in split_names_ordered {
        match filter {
            SplitFilter::EverythingElse => {
                if !unmatched_elements.is_empty() {
                    split_elements.push((split_name.clone(), unmatched_elements.clone()));
                }
            }
            SplitFilter::Predicate(_) => {
                let matched: HashSet<String> = mod_elements.iter().filter(|e| filter.matches(e)).cloned().collect();
                if !matched.is_empty() {
                    split_elements.push((split_name.clone(), matched.clone()));
                    for m in &matched {
                        unmatched_elements.remove(m);
                    }
                }
            }
        }
    }

    for (split_name, elements) in split_elements {
        let mut names: Vec<String> = elements.into_iter().collect();
        names.sort();
        let split_pcf = extract_elements(merged_pcf, &names);
        let output_path = out_dir.join("actual_particles").join(&split_name);
        if let Some(parent) = output_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = split_pcf.save(&output_path);
    }
}

pub enum SplitFilter {
    EverythingElse,
    Predicate(fn(&str) -> bool),
}

impl SplitFilter {
    pub fn matches(&self, name: &str) -> bool {
        match self {
            SplitFilter::EverythingElse => true,
            SplitFilter::Predicate(f) => f(name),
        }
    }
}

/// splits config for a given original file
pub fn splits_for(original_file: &str) -> Vec<(String, SplitFilter)> {
    if original_file == PARTICLE_SPLITS_ITEM_FX {
        vec![
            (PARTICLE_SPLITS_ITEM_FX_UNUSUALS.to_string(), SplitFilter::Predicate(item_fx_unusuals_filter)),
            (PARTICLE_SPLITS_ITEM_FX_GAMEPLAY.to_string(), SplitFilter::EverythingElse),
        ]
    } else {
        Vec::new()
    }
}

pub fn migrate_old_particle_files(config: &Config) {
    let _ = std::fs::create_dir_all(&config.particles_dir);
    let mut mods_to_migrate: Vec<PathBuf> = Vec::new();
    let mut mods_missing_source: Vec<String> = Vec::new();

    let splits = particle_splits();
    if let Ok(rd) = std::fs::read_dir(&config.particles_dir) {
        for mod_dir in rd.flatten() {
            let mod_dir = mod_dir.path();
            if !mod_dir.is_dir() {
                continue;
            }
            let actual_particles = mod_dir.join("actual_particles");
            if !actual_particles.exists() {
                continue;
            }
            for (original_file, split_names_list) in &splits {
                let old_file = actual_particles.join(original_file);
                if old_file.exists() {
                    let splits_exist = split_names_list.iter().any(|n| actual_particles.join(n).exists());
                    if !splits_exist {
                        let original_source = mod_dir.join("particles");
                        let has_pcf = original_source.exists() && !super::fnmatch::glob(&original_source, "*.pcf").is_empty();
                        if has_pcf {
                            if !mods_to_migrate.contains(&mod_dir) {
                                mods_to_migrate.push(mod_dir.clone());
                            }
                        } else if let Some(name) = mod_dir.file_name().map(|n| n.to_string_lossy().to_string()) {
                            if !mods_missing_source.contains(&name) {
                                mods_missing_source.push(name);
                            }
                        }
                    }
                }
            }
        }
    }

    if !mods_to_migrate.is_empty() {
        for mod_dir in &mods_to_migrate {
            let _ = (|| -> Result<(), String> {
                for (original_file, _) in &splits {
                    let old_file = mod_dir.join("actual_particles").join(original_file);
                    if old_file.exists() {
                        let _ = std::fs::remove_file(old_file);
                    }
                }
                super::advanced_particle_merger::AdvancedParticleMerger::new(config, None).preprocess_vpk(mod_dir);
                Ok(())
            })();
        }
    }

    if !mods_missing_source.is_empty() {
        for mod_name in &mods_missing_source {
            let mod_dir = config.particles_dir.join(mod_name);
            let actual_particles = mod_dir.join("actual_particles");
            for (original_file, _) in &splits {
                let old_file = actual_particles.join(original_file);
                if old_file.exists() {
                    if let Ok(pcf) = PcfFile::load(&old_file) {
                        save_split_files(&pcf, &mod_dir, &splits_for(original_file));
                        let _ = std::fs::remove_file(old_file);
                    }
                }
            }
        }
    }
}
