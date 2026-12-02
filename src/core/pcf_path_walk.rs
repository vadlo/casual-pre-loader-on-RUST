//! `core.util.pcf_path_walk`

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::config::Config;

use super::pcf::{extract_elements, get_pcf_element_names, merge_pcf_files, PcfFile, AttrValue};
use super::pcf_rebuild::load_particle_system_map;
use super::particle_splits::particle_splits;

/// get_vmt_dependencies — find texture files referenced in a VMT
pub fn get_vmt_dependencies(vmt_path: &Path) -> Option<Vec<PathBuf>> {
    let Ok(raw) = std::fs::read_to_string(vmt_path) else { return None };
    // skip commented lines, lowercase
    let mut content = String::new();
    for line in raw.lines() {
        if !line.trim().starts_with("//") {
            content.push_str(&line.to_lowercase());
            content.push('\n');
        }
    }
    let texture_params = ["$basetexture", "$detail", "$ramptexture", "$normalmap", "$normalmap2"];
    let mut texture_paths_list: Vec<PathBuf> = Vec::new();
    let bytes = content.as_bytes();

    for texture_param in texture_params {
        let mut start_pos = 0usize;
        loop {
            if !content.contains(texture_param) {
                break;
            }
            // find occurrence from start_pos
            let rest = &content[start_pos..];
            let Some(idx) = rest.find(texture_param) else { break };
            let pos = start_pos + idx;
            let param_end = pos + texture_param.len();
            if param_end < content.len() {
                let next = bytes[param_end];
                if !(next.is_ascii_whitespace() || next == b'"' || next == b'\'') {
                    start_pos = pos + 1;
                    continue;
                }
            }
            // find end of line
            let line_end_nl = content[pos..].find('\n').map(|p| pos + p).unwrap_or(content.len());
            let comment_pos = content[pos..].find("//").map(|p| pos + p);
            let mut line_end = line_end_nl;
            if let Some(cp) = comment_pos {
                // python: comment_pos != -1 and (comment_pos < line_end or line_end == -1)
                if cp < line_end || line_end == content.len() {
                    line_end = cp;
                }
            }
            let line = &content[pos..line_end];
            let trimmed = line.trim_end();
            let push_path = |texture_path: &str, out: &mut Vec<PathBuf>| {
                let texture_path = texture_path.trim();
                if let Some(stripped) = texture_path.strip_suffix(".vtf") {
                    out.push(PathBuf::from(texture_path));
                    out.push(PathBuf::from(format!("{stripped}.vmt")));
                } else if let Some(stripped) = texture_path.strip_suffix(".vmt") {
                    out.push(PathBuf::from(format!("{stripped}.vtf")));
                    out.push(PathBuf::from(texture_path));
                } else {
                    out.push(PathBuf::from(format!("{texture_path}.vtf")));
                    out.push(PathBuf::from(format!("{texture_path}.vmt")));
                }
            };
            if trimmed.ends_with('"') || trimmed.ends_with('\'') {
                let quote_char = trimmed.chars().last().unwrap();
                let value_end = trimmed.rfind(quote_char).unwrap_or(trimmed.len());
                let value_start = trimmed[..value_end.saturating_sub(1)].rfind(quote_char);
                if let Some(vs) = value_start {
                    let texture_path = trimmed[vs + 1..value_end].trim();
                    push_path(texture_path, &mut texture_paths_list);
                }
            } else {
                // faithful port (original uses absolute `param_end` against `line`, a known quirk)
                let mut p_end = param_end; // absolute in `content`
                let lb = line.as_bytes();
                while p_end < lb.len() && lb[p_end].is_ascii_whitespace() {
                    p_end += 1;
                }
                let value_start = p_end;
                let texture_path = line.get(value_start..).unwrap_or("").trim();
                push_path(texture_path, &mut texture_paths_list);
            }
            start_pos = line_end;
        }
    }
    Some(texture_paths_list)
}

/// get_mod_particles -> (mod_particles, sorted all_particles)
pub fn get_mod_particles(config: &Config) -> (HashMap<String, Vec<String>>, Vec<String>) {
    let mut mod_particles: HashMap<String, Vec<String>> = HashMap::new();
    let mut all_particles: HashSet<String> = HashSet::new();
    if !config.particles_dir.exists() {
        return (mod_particles, Vec::new());
    }
    if let Ok(rd) = std::fs::read_dir(&config.particles_dir) {
        for vpk_dir in rd.flatten() {
            let vpk_dir = vpk_dir.path();
            if !vpk_dir.is_dir() {
                continue;
            }
            let particle_dir = vpk_dir.join("actual_particles");
            if particle_dir.exists() {
                let mut particles: Vec<String> = super::fnmatch::glob(&particle_dir, "*.pcf")
                    .iter()
                    .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
                    .collect();
                particles.sort();
                for p in &particles {
                    all_particles.insert(p.clone());
                }
                let name = vpk_dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                mod_particles.insert(name, particles);
            }
        }
    }
    let mut sorted: Vec<String> = all_particles.into_iter().collect();
    sorted.sort();
    (mod_particles, sorted)
}

/// apply_particle_selections — `selections` maps particle -> mod name
pub fn apply_particle_selections(config: &Config, selections: &HashMap<String, String>) -> bool {
    let mut required_materials: HashSet<String> = HashSet::new();
    let used_mods: HashSet<String> = selections.values().cloned().collect();

    // copy selected particles + collect required materials
    for mod_name in &used_mods {
        let mod_dir = config.particles_dir.join(mod_name);
        let source_particles_dir = mod_dir.join("actual_particles");
        if !source_particles_dir.exists() {
            continue;
        }
        for (particle_file, selected_mod) in selections {
            if selected_mod == mod_name {
                let source_file = source_particles_dir.join(format!("{particle_file}.pcf"));
                if source_file.exists() {
                    let dest = config.temp_to_be_patched_dir.join(format!("{particle_file}.pcf"));
                    let _ = super::fsutil::copyfile(&source_file, &dest);
                    if let Ok(pcf) = PcfFile::load(&source_file) {
                        for idx in pcf.get_elements_by_type("DmeParticleSystemDefinition") {
                            let element = &pcf.elements[idx];
                            if let Some(AttrValue::String(material_value)) = element.attributes.get(b"material".as_slice()) {
                                let material_path = String::from_utf8_lossy(material_value).to_string();
                                if material_path.is_empty() || material_path == "vgui/white" {
                                    continue;
                                }
                                if material_path.ends_with(".vmt") {
                                    required_materials.insert(material_path);
                                } else {
                                    required_materials.insert(format!("{material_path}.vmt"));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // copy required materials + texture dependencies
    for mod_name in &used_mods {
        let mod_dir = config.particles_dir.join(mod_name);
        for material_path in &required_materials {
            let full_material_path = mod_dir.join("materials").join(material_path.replace('\\', "/"));
            if full_material_path.exists() {
                let rel = full_material_path.strip_prefix(&mod_dir).unwrap_or(&full_material_path);
                let material_destination = config.temp_to_be_vpk_dir.join(rel);
                let _ = super::fsutil::copyfile(&full_material_path, &material_destination);
                if let Some(texture_paths) = get_vmt_dependencies(&full_material_path) {
                    for texture_path in texture_paths {
                        let full_texture_path = mod_dir.join("materials").join(super::fsutil::path_to_unix(&texture_path).replace('\\', "/"));
                        if full_texture_path.exists() {
                            let rel = full_texture_path.strip_prefix(&mod_dir).unwrap_or(&full_texture_path);
                            let texture_destination = config.temp_to_be_vpk_dir.join(rel);
                            let _ = super::fsutil::copyfile(&full_texture_path, &texture_destination);
                        }
                    }
                }
            }
        }
    }

    // merge split files back into original files
    let splits = particle_splits();
    for (original_file, split_names_list) in &splits {
        let mut split_files_in_temp: Vec<PathBuf> = Vec::new();
        for split_name in split_names_list {
            let split_path = config.temp_to_be_patched_dir.join(split_name);
            if split_path.exists() {
                split_files_in_temp.push(split_path);
            }
        }
        if !split_files_in_temp.is_empty() {
            let mut parts: Vec<PcfFile> = Vec::new();
            for split in &split_files_in_temp {
                if let Ok(p) = PcfFile::load(split) {
                    parts.push(p);
                }
            }
            if !parts.is_empty() {
                let mut merged = parts.remove(0);
                for pcf in &parts {
                    let _ = merge_pcf_files(&mut merged, pcf);
                }
                let output_path = config.temp_to_be_patched_dir.join(original_file);
                let _ = merged.save(&output_path);
            }
            for split in split_files_in_temp {
                let _ = std::fs::remove_file(split);
            }
        }
    }

    // fill in missing vanilla elements for reconstructed split files
    let particle_map = load_particle_system_map(&config.particle_system_map_file()).unwrap_or_default();
    for (original_file, _) in &splits {
        let merged_file = config.temp_to_be_patched_dir.join(original_file);
        if !merged_file.exists() {
            continue;
        }
        if let Ok(merged_pcf) = PcfFile::load(&merged_file) {
            let elements_we_have: HashSet<String> = get_pcf_element_names(&merged_pcf).into_iter().collect();
            let key = format!("particles/{original_file}");
            let mut elements_we_still_need: Vec<String> = Vec::new();
            if let Some(needed) = particle_map.get(&key) {
                for element in needed {
                    if !elements_we_have.contains(element) {
                        elements_we_still_need.push(element.clone());
                    }
                }
            }
            if !elements_we_still_need.is_empty() {
                let vanilla_file = config.temp_to_be_referenced_dir.join(original_file);
                if vanilla_file.exists() {
                    if let Ok(vanilla_pcf) = PcfFile::load(&vanilla_file) {
                        let vanilla_elements = extract_elements(&vanilla_pcf, &elements_we_still_need);
                        let mut complete = merged_pcf;
                        let _ = merge_pcf_files(&mut complete, &vanilla_elements);
                        let _ = complete.save(&merged_file);
                    }
                }
            }
        }
    }

    !selections.is_empty()
}

pub fn _unused() {}


