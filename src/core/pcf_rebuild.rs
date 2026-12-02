//! `core.operations.pcf_rebuild`

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::pcf::{extract_elements, get_pcf_element_names, merge_pcf_files, PcfFile};

pub fn load_particle_system_map(map_path: &Path) -> Result<HashMap<String, Vec<String>>, String> {
    let data = std::fs::read_to_string(map_path).map_err(|e| e.to_string())?;
    serde_json::from_str(&data).map_err(|e| e.to_string())
}

pub fn build_reverse_element_map(particle_map: &HashMap<String, Vec<String>>) -> HashMap<String, String> {
    super::pcf::build_reverse_element_map(particle_map)
}

/// `rebuild_particle_files` returns (pcf filename, element set, source pcf)
pub fn rebuild_particle_files(mod_pcf_path: &Path, particle_map: &HashMap<String, Vec<String>>) -> Vec<(String, HashSet<String>, PcfFile)> {
    let Ok(mod_pcf) = PcfFile::load(mod_pcf_path) else { return Vec::new() };
    let mod_elements = get_pcf_element_names(&mod_pcf);
    let element_to_pcf = build_reverse_element_map(particle_map);
    let mut pcf_to_elements: HashMap<String, HashSet<String>> = HashMap::new();
    for element in mod_elements {
        if let Some(target_pcf) = element_to_pcf.get(&element) {
            pcf_to_elements.entry(target_pcf.clone()).or_default().insert(element);
        }
    }
    pcf_to_elements
        .into_iter()
        .map(|(filepath, set)| {
            let name = PathBuf::from(&filepath).file_name().and_then(|s| s.to_str()).unwrap_or(&filepath).to_string();
            (name, set, mod_pcf.clone())
        })
        .collect()
}

// re-export extract_elements for callers
pub use super::pcf::extract_elements as extract_elements_fn;
pub fn extract(pcf: &PcfFile, names: &[String]) -> PcfFile {
    extract_elements(pcf, names)
}
