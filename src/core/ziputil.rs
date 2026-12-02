//! `core.util.zip`

use std::io::Read;
use std::path::{Path, PathBuf};

pub fn extract(zip_file: &Path, dst: &Path, strip: usize) -> Result<(), String> {
    let file = std::fs::File::open(zip_file).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;

    // collect names
    let names: Vec<String> = archive.file_names().map(|s| s.to_string()).collect();

    if strip > 0 {
        // find roots by descending `strip` levels
        let mut roots: Vec<String> = vec![String::new()];
        for _ in 0..strip {
            let prev = roots.clone();
            roots.clear();
            for root in &prev {
                // children dirs of root
                let prefix = if root.is_empty() { String::new() } else { format!("{root}/") };
                let mut found = false;
                for name in &names {
                    if name.starts_with(&prefix) {
                        let rest = &name[prefix.len()..];
                        if let Some((first, _)) = rest.split_once('/') {
                            let child = if root.is_empty() { first.to_string() } else { format!("{root}/{first}") };
                            if !roots.contains(&child) {
                                roots.push(child);
                            }
                            found = true;
                        }
                    }
                }
                if !found {
                    roots.push(root.clone());
                }
            }
            if roots.is_empty() {
                roots = prev;
                break;
            }
        }
        // extract members under each root
        for root in &roots {
            let prefix = if root.is_empty() { String::new() } else { format!("{root}/") };
            let member_names: Vec<String> = names.iter().filter(|n| n.starts_with(&prefix)).cloned().collect();
            for member_name in member_names {
                extract_member(&mut archive, &member_name, dst, &prefix)?;
            }
        }
    } else {
        for member_name in names {
            extract_member(&mut archive, &member_name, dst, "")?;
        }
    }
    Ok(())
}

fn extract_member(archive: &mut zip::ZipArchive<std::fs::File>, member_name: &str, dst: &Path, prefix: &str) -> Result<(), String> {
    // sanitize
    let mut name = member_name.replace('\\', "/");
    name = name.replace("/../", "/");
    if name.starts_with("../") {
        name = name.trim_start_matches('.').to_string();
    }
    if name.ends_with("/..") {
        name = name.trim_end_matches('.').to_string();
    }
    name = name.trim_start_matches('/').to_string();

    let rel = name.strip_prefix(prefix).unwrap_or(&name);
    let out_path = dst.join(rel);

    let is_dir = member_name.ends_with('/');
    if is_dir {
        std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    match archive.by_name(member_name) {
        Ok(mut entry) => {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            std::fs::write(&out_path, buf).map_err(|e| e.to_string())?;
        }
        Err(_) => {}
    }
    Ok(())
}

pub fn list_zip_names(zip_file: &Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(zip_file).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    Ok(archive.file_names().map(|s| s.to_string()).collect())
}
