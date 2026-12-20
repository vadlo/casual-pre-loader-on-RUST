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
            // In simple mode the selection map is keyed by the group name
            // (`on_matrix_checkbox` stores it that way and the install step
            // expands groups later). Looking up individual particle names here
            // made every group checkbox appear unchecked after a click.
            let should_check = should_enable && saved_selections.get(column_name).map(|m| m == mod_name).unwrap_or(false);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn first_group() -> (&'static str, &'static [&'static str]) {
        let (name, particles) = PARTICLE_GROUP_MAPPING
            .iter()
            .find(|(_, particles)| !particles.is_empty())
            .expect("at least one particle group");
        (*name, *particles)
    }

    #[test]
    fn simple_mode_group_checkbox_reflects_the_saved_group_selection() {
        let (group, particles) = first_group();
        let particle = particles[0].replace(".pcf", "");
        let mod_particles: HashSet<String> = [particle].into_iter().collect();
        let saved: BTreeMap<String, String> =
            [(group.to_string(), "my mod".to_string())].into_iter().collect();

        let (enabled, checked) =
            calculate_particle_availability("my mod", group, true, &mod_particles, &saved);
        assert!(enabled, "group should be enabled for a mod that ships one of its particles");
        assert!(checked, "group selection must render as checked");

        let (_, other_checked) =
            calculate_particle_availability("other mod", group, true, &mod_particles, &saved);
        assert!(!other_checked, "only the selected mod may be checked");
    }

    #[test]
    fn simple_mode_group_is_disabled_when_the_mod_has_no_particles_from_it() {
        let (group, _) = first_group();
        let empty: HashSet<String> = HashSet::new();
        let saved: BTreeMap<String, String> =
            [(group.to_string(), "my mod".to_string())].into_iter().collect();
        let (enabled, checked) =
            calculate_particle_availability("my mod", group, true, &empty, &saved);
        assert!(!enabled);
        assert!(!checked);
    }

    #[test]
    fn advanced_mode_still_keys_selections_by_particle_name() {
        let particle = "some_particle";
        let mod_particles: HashSet<String> = [particle.to_string()].into_iter().collect();
        let saved: BTreeMap<String, String> =
            [(particle.to_string(), "my mod".to_string())].into_iter().collect();
        let (enabled, checked) =
            calculate_particle_availability("my mod", particle, false, &mod_particles, &saved);
        assert!(enabled);
        assert!(checked);
    }
}
