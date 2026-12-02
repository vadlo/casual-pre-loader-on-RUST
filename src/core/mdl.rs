//! Source engine MDL (model) material relocation.
//! Faithful port of `valve_parsers.MDLFile` + `core.operations.mdl_relocate`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::fsutil::{move_path, resolve_ci, sweep_empty_subdirs};

pub const MDL_ID: &[u8; 4] = b"IDST";
const OFF_VERSION: usize = 4;
const OFF_CHECKSUM: usize = 8;
const OFF_NAME: usize = 12;
const OFF_DATA_LENGTH: usize = 76;
const OFF_MATERIAL_COUNT: usize = 204;
const OFF_MATERIAL_OFFSET: usize = 208;
const OFF_MATERIAL_DIR_COUNT: usize = 212;
const OFF_MATERIAL_DIR_OFFSET: usize = 216;
const MATERIAL_ENTRY_SIZE: usize = 64;
pub const SUPPORTED_VERSION_MIN: i32 = 44;
pub const SUPPORTED_VERSION_MAX_EXCLUSIVE: i32 = 50;

#[derive(Debug, Clone)]
pub struct MdlFile {
    pub path: PathBuf,
    pub version: i32,
    pub checksum: i32,
    pub name: String,
    pub data_length: i32,
    pub file_size: usize,
    pub materials: Vec<String>,
    pub material_dirs: Vec<String>,
    pub material_offset: usize,
    pub material_dir_offset: usize,
}

pub const DEFAULT_PREFIX: &str = "console";
pub const SAFE_PATH_ROOTS: &[&str] = &["console", "vgui/replay/thumbnails"];

const PATH_TAIL_CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_./-";

#[derive(Debug, Clone)]
pub struct Relocation {
    pub old_dir: String, // /-form with trailing slash
    pub new_dir: String,
}

fn read_i32(buf: &[u8], off: usize) -> i32 {
    if off + 4 > buf.len() {
        return 0;
    }
    i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn read_cstring_at(buf: &[u8], offset: usize) -> String {
    // `read_cstring_at`: find null, decode ascii with replace
    if offset >= buf.len() {
        return String::new();
    }
    let end = buf[offset..].iter().position(|&b| b == 0).map(|p| offset + p).unwrap_or(buf.len());
    let raw = &buf[offset..end];
    raw.iter().map(|&c| if c < 128 { c as char } else { '\u{FFFD}' }).collect()
}

fn read_fixed_string(buf: &[u8], offset: usize, length: usize) -> String {
    let end = (offset + length).min(buf.len());
    let chunk = if offset < buf.len() { &buf[offset..end] } else { &[][..] };
    let end_null = chunk.iter().position(|&b| b == 0).unwrap_or(chunk.len());
    chunk[..end_null].iter().map(|&c| if c < 128 { c as char } else { '\u{FFFD}' }).collect()
}

impl MdlFile {
    pub fn open(path: &Path) -> Result<MdlFile, String> {
        let buf = std::fs::read(path).map_err(|e| e.to_string())?;
        if buf.len() < OFF_MATERIAL_DIR_OFFSET + 4 {
            return Err(format!("not an MDL file: {}", path.display()));
        }
        if &buf[0..4] != MDL_ID {
            return Err(format!("not an MDL file: {}", path.display()));
        }
        let version = read_i32(&buf, OFF_VERSION);
        if !(SUPPORTED_VERSION_MIN..SUPPORTED_VERSION_MAX_EXCLUSIVE).contains(&version) {
            return Err(format!("unsupported MDL version {version} in {}", path.display()));
        }
        let checksum = read_i32(&buf, OFF_CHECKSUM);
        let name = read_fixed_string(&buf, OFF_NAME, 64);
        let data_length = read_i32(&buf, OFF_DATA_LENGTH);
        let mat_count = read_i32(&buf, OFF_MATERIAL_COUNT).max(0) as usize;
        let mat_offset = read_i32(&buf, OFF_MATERIAL_OFFSET).max(0) as usize;
        let dir_count = read_i32(&buf, OFF_MATERIAL_DIR_COUNT).max(0) as usize;
        let dir_offset = read_i32(&buf, OFF_MATERIAL_DIR_OFFSET).max(0) as usize;

        let mut materials = Vec::new();
        for i in 0..mat_count {
            let entry_pos = mat_offset + i * MATERIAL_ENTRY_SIZE;
            let name_rel = read_i32(&buf, entry_pos);
            let name_pos = (entry_pos as i64 + name_rel as i64).max(0) as usize;
            materials.push(read_cstring_at(&buf, name_pos));
        }
        let mut material_dirs = Vec::new();
        for i in 0..dir_count {
            let str_off = read_i32(&buf, dir_offset + i * 4).max(0) as usize;
            material_dirs.push(read_cstring_at(&buf, str_off));
        }
        Ok(MdlFile {
            path: path.to_path_buf(),
            version,
            checksum,
            name,
            data_length,
            file_size: buf.len(),
            materials,
            material_dirs,
            material_offset: mat_offset,
            material_dir_offset: dir_offset,
        })
    }

    pub fn rewrite_material_dirs(&mut self, new_dirs: &[String]) -> Result<(), String> {
        let mut buf = std::fs::read(&self.path).map_err(|e| e.to_string())?;
        if buf.len() < 4 || &buf[0..4] != MDL_ID {
            return Err(format!("not an MDL file: {}", self.path.display()));
        }
        let dir_count = read_i32(&buf, OFF_MATERIAL_DIR_COUNT) as usize;
        let dir_offset = read_i32(&buf, OFF_MATERIAL_DIR_OFFSET).max(0) as usize;

        let mut new_offsets: Vec<i32> = Vec::new();
        for s in new_dirs {
            new_offsets.push(buf.len() as i32);
            buf.extend_from_slice(ascii_encode(s).as_slice());
            buf.push(0);
        }

        let new_dir_offset: usize;
        if new_dirs.len() == dir_count {
            for (i, new_off) in new_offsets.iter().enumerate() {
                let pos = dir_offset + i * 4;
                if pos + 4 <= buf.len() {
                    buf[pos..pos + 4].copy_from_slice(&new_off.to_le_bytes());
                }
            }
            new_dir_offset = dir_offset;
        } else {
            new_dir_offset = buf.len();
            for new_off in &new_offsets {
                buf.extend_from_slice(&new_off.to_le_bytes());
            }
            buf[OFF_MATERIAL_DIR_COUNT..OFF_MATERIAL_DIR_COUNT + 4].copy_from_slice(&(new_dirs.len() as i32).to_le_bytes());
            buf[OFF_MATERIAL_DIR_OFFSET..OFF_MATERIAL_DIR_OFFSET + 4].copy_from_slice(&(new_dir_offset as i32).to_le_bytes());
        }
        // update dataLength
        let new_len = buf.len() as i32;
        buf[OFF_DATA_LENGTH..OFF_DATA_LENGTH + 4].copy_from_slice(&new_len.to_le_bytes());
        std::fs::write(&self.path, &buf).map_err(|e| e.to_string())?;
        self.material_dirs = new_dirs.to_vec();
        self.material_dir_offset = new_dir_offset;
        self.file_size = buf.len();
        self.data_length = buf.len() as i32;
        Ok(())
    }

    pub fn rewrite_materials(&mut self, new_materials: &[String]) -> Result<(), String> {
        let mut buf = std::fs::read(&self.path).map_err(|e| e.to_string())?;
        if buf.len() < 4 || &buf[0..4] != MDL_ID {
            return Err(format!("not an MDL file: {}", self.path.display()));
        }
        let mat_count = read_i32(&buf, OFF_MATERIAL_COUNT).max(0) as usize;
        let mat_offset = read_i32(&buf, OFF_MATERIAL_OFFSET).max(0) as usize;
        if new_materials.len() != mat_count {
            return Err(format!("new_materials has {} entries but MDL has {}", new_materials.len(), mat_count));
        }
        for (i, name) in new_materials.iter().enumerate() {
            let entry_pos = mat_offset + i * MATERIAL_ENTRY_SIZE;
            let new_off = buf.len() as i32;
            buf.extend_from_slice(ascii_encode(name).as_slice());
            buf.push(0);
            let rel = new_off - entry_pos as i32;
            if entry_pos + 4 <= buf.len() {
                buf[entry_pos..entry_pos + 4].copy_from_slice(&rel.to_le_bytes());
            }
        }
        let new_len = buf.len() as i32;
        buf[OFF_DATA_LENGTH..OFF_DATA_LENGTH + 4].copy_from_slice(&new_len.to_le_bytes());
        std::fs::write(&self.path, &buf).map_err(|e| e.to_string())?;
        self.materials = new_materials.to_vec();
        self.file_size = buf.len();
        self.data_length = buf.len() as i32;
        Ok(())
    }
}

fn ascii_encode(s: &str) -> Vec<u8> {
    s.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect()
}

// ---------------- mdl_relocate ----------------

fn norm(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

fn is_under_safe_root(dir_str: &str) -> bool {
    let normalized = dir_str.trim_start_matches('/').to_lowercase();
    SAFE_PATH_ROOTS.iter().any(|root| normalized.starts_with(&format!("{root}/")))
}

pub fn add_prefix(dir_str: &str, prefix: &str) -> String {
    if dir_str.is_empty() || dir_str == "/" || is_under_safe_root(dir_str) || dir_str.to_lowercase().starts_with(&format!("{}/", prefix.to_lowercase())) {
        return dir_str.to_string();
    }
    let stripped = dir_str.trim_start_matches('/');
    format!("{prefix}/{stripped}")
}

fn is_path_tail_char(b: u8) -> bool {
    PATH_TAIL_CHARS.contains(&b)
}

/// `file_origin` maps staged file path -> addon index
pub type FileOrigin = HashMap<PathBuf, usize>;

fn origin_matches(src_file: &Path, file_origin: &FileOrigin, mdl_addon_idx: Option<usize>) -> bool {
    match mdl_addon_idx {
        None => true,
        Some(idx) => match file_origin.get(src_file) {
            None => true,
            Some(&origin) => origin == idx,
        },
    }
}

fn move_with_origin(src: &Path, dst: &Path, file_origin: &mut FileOrigin, mdl_addon_idx: Option<usize>) -> std::io::Result<()> {
    match mdl_addon_idx {
        None => {
            let mut captured: Vec<(PathBuf, usize)> = Vec::new();
            for f in super::fsutil::walk_files(src) {
                if let Some(idx) = file_origin.remove(&f) {
                    let rel = f.strip_prefix(src).unwrap_or(&f).to_path_buf();
                    captured.push((rel, idx));
                }
            }
            move_path(src, dst)?;
            for (rel, idx) in captured {
                file_origin.insert(dst.join(rel), idx);
            }
            Ok(())
        }
        Some(_) => {
            std::fs::create_dir_all(dst)?;
            let files = super::fsutil::walk_files(src);
            for src_file in files {
                if !origin_matches(&src_file, file_origin, mdl_addon_idx) {
                    continue;
                }
                let rel = src_file.strip_prefix(src).unwrap_or(&src_file).to_path_buf();
                let dst_file = dst.join(&rel);
                if let Some(parent) = dst_file.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let idx = file_origin.remove(&src_file);
                move_path(&src_file, &dst_file)?;
                if let Some(idx) = idx {
                    file_origin.insert(dst_file, idx);
                }
            }
            sweep_empty_subdirs(src);
            Ok(())
        }
    }
}

fn merge_into(src: &Path, dst: &Path, file_origin: &mut FileOrigin, mdl_addon_idx: Option<usize>) -> std::io::Result<()> {
    let files = super::fsutil::walk_files(src);
    for src_file in files {
        if !origin_matches(&src_file, file_origin, mdl_addon_idx) {
            continue;
        }
        let rel = src_file.strip_prefix(src).unwrap_or(&src_file).to_path_buf();
        let dst_file = dst.join(&rel);
        let src_idx = file_origin.remove(&src_file).map(|i| i as i64).unwrap_or(-1);
        if dst_file.exists() {
            let dst_idx = file_origin.get(&dst_file).map(|i| *i as i64).unwrap_or(-1);
            if src_idx > dst_idx {
                let _ = std::fs::remove_file(&dst_file);
                if let Some(parent) = dst_file.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                move_path(&src_file, &dst_file)?;
                file_origin.insert(dst_file.clone(), src_idx as usize);
            } else {
                let _ = std::fs::remove_file(&src_file);
            }
        } else {
            if let Some(parent) = dst_file.parent() {
                std::fs::create_dir_all(parent)?;
            }
            move_path(&src_file, &dst_file)?;
            if src_idx != -1 {
                file_origin.insert(dst_file, src_idx as usize);
            }
        }
    }
    sweep_empty_subdirs(src);
    Ok(())
}

fn relocate_one_mdl(
    mdl_path: &Path,
    working_root: &Path,
    prefix: &str,
    file_origin: &mut FileOrigin,
    mdl_addon_idx: Option<usize>,
) -> Vec<Relocation> {
    let Ok(mut mdl) = MdlFile::open(mdl_path) else {
        return Vec::new();
    };
    let materials_root = working_root.join("materials");
    let mut new_dirs: Vec<String> = Vec::new();
    let mut fallback_dirs: Vec<String> = Vec::new();
    let mut relocations: Vec<Relocation> = Vec::new();

    let raw_dirs = mdl.material_dirs.clone();
    for raw in raw_dirs {
        let old = norm(&raw).trim_start_matches('/').to_string();
        let proposed = add_prefix(&old, prefix);
        if old == proposed {
            new_dirs.push(old);
            continue;
        }
        let old_rel = old.trim_end_matches('/');
        let new_rel = proposed.trim_end_matches('/');
        let src = resolve_ci(&materials_root, old_rel);
        let dst = resolve_ci(&materials_root, new_rel);
        let canonical_dst = materials_root.join(new_rel);

        if src.is_none() && dst.is_none() {
            new_dirs.push(old.clone());
            continue;
        }

        new_dirs.push(proposed.clone());
        if !fallback_dirs.contains(&old) {
            fallback_dirs.push(old.clone());
        }
        relocations.push(Relocation {
            old_dir: format!("{old_rel}/"),
            new_dir: format!("{new_rel}/"),
        });

        if let Some(src_path) = src {
            if dst.is_some() {
                let _ = merge_into(&src_path, &canonical_dst, file_origin, mdl_addon_idx);
            } else {
                let _ = move_with_origin(&src_path, &canonical_dst, file_origin, mdl_addon_idx);
            }
            // clean up src dir + empty parents
            let _ = std::fs::remove_dir(&src_path);
            let mut parent = src_path.parent().map(|p| p.to_path_buf());
            while let Some(p) = parent {
                if p == materials_root {
                    break;
                }
                if std::fs::remove_dir(&p).is_err() {
                    break;
                }
                parent = p.parent().map(|x| x.to_path_buf());
            }
        }
    }

    let mut all_dirs = new_dirs;
    all_dirs.extend(fallback_dirs);
    let _ = mdl.rewrite_material_dirs(&all_dirs);
    relocations
}

fn build_rewrite_pairs(relocations: &[Relocation]) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = relocations
        .iter()
        .map(|r| (r.old_dir.clone(), r.new_dir.clone()))
        .collect();
    pairs.sort();
    pairs.dedup();
    // longest first
    pairs.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    pairs
}

/// `_apply_path_rewrites` — implemented manually since Rust regex lacks variable-width lookbehind.
fn apply_path_rewrites(text: &str, pairs: &[(String, String)], materials_root: &Path) -> String {
    if pairs.is_empty() {
        return text.to_string();
    }
    let mapping: HashMap<String, String> = pairs.iter().map(|(o, n)| (o.to_lowercase(), n.clone())).collect();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    let mut consumed_until = 0usize;
    while i < len {
        // find match at position i
        let matched = if at_boundary(text, i) {
            match_prefix_at(bytes, i, pairs)
        } else {
            None
        };
        match matched {
            Some((old_len, old_key)) => {
                // greedily extend tail
                let mut tail_end = i + old_len;
                while tail_end < len && is_path_tail_char(bytes[tail_end]) {
                    tail_end += 1;
                }
                let tail = &text[i + old_len..tail_end];
                let prefix_matched_original = &text[i..i + old_len];
                let new_prefix = mapping.get(&old_key.to_lowercase()).cloned().unwrap_or_else(|| prefix_matched_original.to_string());
                let full_new = format!("{new_prefix}{tail}");
                let replacement_ok = if tail.is_empty() {
                    true
                } else {
                    let last_segment = tail.rsplit('/').next().unwrap_or("");
                    let candidates: Vec<String> = if last_segment.contains('.') {
                        vec![full_new.clone()]
                    } else {
                        vec![format!("{full_new}.vtf")]
                    };
                    candidates.iter().any(|c| resolve_ci(materials_root, c).is_some())
                };
                if replacement_ok {
                    // push unconsumed part before match
                    out.push_str(&text[consumed_until..i]);
                    out.push_str(&full_new);
                    consumed_until = tail_end;
                    i = tail_end;
                } else {
                    // regex still consumes the match; output unchanged
                    i = tail_end;
                }
            }
            None => {
                i = next_char_boundary(text, i + 1);
            }
        }
    }
    out.push_str(&text[consumed_until..]);
    out
}

fn at_boundary(text: &str, i: usize) -> bool {
    let bytes = text.as_bytes();
    // cond1: `(?<=materials/)` case-insensitive
    if i >= "materials/".len() {
        if i >= 10 && bytes[i - 10..i].eq_ignore_ascii_case(b"materials/") {
            return true;
        }
    }
    // cond2: `(?<=[^PATH_TAIL]/)`
    if i >= 2 {
        let p1 = bytes[i - 1];
        let p2 = bytes[i - 2];
        if p1 == b'/' && !is_path_tail_char(p2) {
            return true;
        }
    }
    // cond3: `(?<![PATH_TAIL])`
    if i == 0 {
        return true;
    }
    !is_path_tail_char(bytes[i - 1])
}

fn match_prefix_at(bytes: &[u8], i: usize, pairs: &[(String, String)]) -> Option<(usize, String)> {
    // pairs sorted longest-first
    for (old, _) in pairs {
        let old_b = old.as_bytes();
        if i + old_b.len() <= bytes.len() {
            let candidate = &bytes[i..i + old_b.len()];
            if candidate.eq_ignore_ascii_case(old_b) {
                return Some((old_b.len(), old.clone()));
            }
        }
    }
    None
}

fn relocate_material_names(working_root: &Path, mdl_paths: &[PathBuf], relocations: &[Relocation]) {
    if relocations.is_empty() {
        return;
    }
    let pairs = build_rewrite_pairs(relocations);
    let materials_root = working_root.join("materials");
    for mdl_path in mdl_paths {
        let Ok(mdl) = MdlFile::open(mdl_path) else { continue };
        let old_names = mdl.materials.clone();
        let mut new_names = Vec::new();
        for name in &old_names {
            new_names.push(rewrite_name(name, &pairs, &materials_root));
        }
        if new_names == old_names {
            continue;
        }
        let mut mdl = mdl;
        let _ = mdl.rewrite_materials(&new_names);
    }
}

fn rewrite_name(name: &str, pairs: &[(String, String)], materials_root: &Path) -> String {
    let normalized = norm(name).trim_start_matches('/').to_string();
    if !normalized.contains('/') {
        return name.to_string();
    }
    for (old, new) in pairs {
        let old = old.to_lowercase();
        let new = new.clone();
        if normalized.starts_with(&old) {
            let candidate = format!("{new}{}.vmt", &normalized[old.len()..]);
            if resolve_ci(materials_root, &candidate).is_none() {
                return name.to_string();
            }
            return format!("{new}{}", &normalized[old.len()..]);
        }
    }
    name.to_string()
}

fn update_vmt_refs(working_root: &Path, relocations: &[Relocation]) {
    let pairs = build_rewrite_pairs(relocations);
    if pairs.is_empty() {
        return;
    }
    let materials_root = working_root.join("materials");
    if !materials_root.exists() {
        return;
    }
    // rglob *.vmt
    let vmts = super::fnmatch::rglob(&materials_root, "*.vmt");
    for vmt in vmts {
        if !vmt.is_file() {
            continue;
        }
        let original = super::fsutil::read_text_lossy(&vmt).unwrap_or_default();
        let text = original.replace('\\', "/");
        let new_text = apply_path_rewrites(&text, &pairs, &materials_root);
        if new_text != original {
            let _ = std::fs::write(&vmt, new_text);
        }
    }
}

/// relocate_mdl_paths
pub fn relocate_mdl_paths(working_root: &Path, prefix: &str, file_origin: &mut FileOrigin) -> usize {
    let mut mdl_paths = super::fnmatch::rglob(working_root, "*.mdl");
    mdl_paths.retain(|p| p.is_file());
    mdl_paths.sort();
    if mdl_paths.is_empty() {
        return 0;
    }
    let mut all_relocations: Vec<Relocation> = Vec::new();
    for mdl_path in &mdl_paths {
        let mdl_addon_idx = file_origin.get(mdl_path).copied();
        let relocs = relocate_one_mdl(mdl_path, working_root, prefix, file_origin, mdl_addon_idx);
        all_relocations.extend(relocs);
    }
    relocate_material_names(working_root, &mdl_paths, &all_relocations);
    update_vmt_refs(working_root, &all_relocations);
    mdl_paths.len()
}





fn next_char_boundary(text: &str, mut i: usize) -> usize {
    while i < text.len() && !text.is_char_boundary(i) {
        i += 1;
    }
    i
}

