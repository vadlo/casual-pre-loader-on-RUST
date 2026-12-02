//! `core.services.particles`

use std::collections::{BTreeMap, HashMap};

use super::config::Config;
use super::constants::PARTICLE_GROUP_MAPPING;

/// expand group selections to individual particles
pub fn expand_group_selections(
    selections: &BTreeMap<String, String>,
    mod_particles_cache: &HashMap<String, Vec<String>>,
    simple_mode: bool,
) -> BTreeMap<String, String> {
    if !simple_mode {
        return selections.clone();
    }
    let mut expanded = BTreeMap::new();
    for (column_name, mod_name) in selections {
        if let Some(group) = PARTICLE_GROUP_MAPPING.iter().find(|(n, _)| n == column_name).map(|(_, p)| *p) {
            for particle_file in group {
                let particle_name = particle_file.replace(".pcf", "");
                if mod_particles_cache.get(mod_name).map(|v| v.contains(&particle_name)).unwrap_or(false) {
                    expanded.insert(particle_name, mod_name.clone());
                }
            }
        } else {
            expanded.insert(column_name.clone(), mod_name.clone());
        }
    }
    expanded
}

pub fn calculate_particle_availability(
    mod_name: &str,
    column_name: &str,
    simple_mode: bool,
    mod_particles: &std::collections::HashSet<String>,
    saved_selections: &BTreeMap<String, String>,
) -> (bool, bool) {
    if simple_mode {
        if let Some(group_particles) = PARTICLE_GROUP_MAPPING.iter().find(|(n, _)| *n == column_name).map(|(_, p)| *p) {
            let should_enable = group_particles.iter().any(|p| mod_particles.contains(&p.replace(".pcf", "")));
            let should_check = should_enable && group_particles.iter().any(|p| saved_selections.get(&p.replace(".pcf", "")).map(|m| m == mod_name).unwrap_or(false));
            return (should_enable, should_check);
        }
    }
    let should_enable = mod_particles.contains(column_name);
    let should_check = should_enable && saved_selections.get(column_name).map(|m| m == mod_name).unwrap_or(false);
    (should_enable, should_check)
}

pub fn delete_particle_mods(config: &Config, mod_names: &[String]) -> (bool, String) {
    let mut errors = Vec::new();
    for mod_name in mod_names {
        let mod_path = config.particles_dir.join(mod_name);
        if !mod_path.is_dir() {
            errors.push(format!("Could not find a particle mod folder for {mod_name}"));
            continue;
        }
        if super::fsutil::delete(&mod_path, true).is_err() {
            errors.push(format!("Failed to delete {mod_name}"));
        }
    }
    if !errors.is_empty() {
        return (false, super::text::bullet_list(&errors, super::text::DEFAULT_LIST_LIMIT, "errors", ""));
    }
    (true, "Selected particle mods have been deleted.".to_string())
}

pub fn prune_selections(selections: &BTreeMap<String, String>, mod_names: &[String]) -> BTreeMap<String, String> {
    let removed: std::collections::HashSet<&String> = mod_names.iter().collect();
    selections.iter().filter(|(_, mod_name)| !removed.contains(mod_name)).map(|(k, v)| (k.clone(), v.clone())).collect()
}
