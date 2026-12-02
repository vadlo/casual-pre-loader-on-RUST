//! Valve VPK format reader/writer + in-place patching.
//! Faithful port of `valve_parsers.VPKFile` (version 1.2.2).

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::fnmatch::fnmatch;

pub const VPK_MAGIC: u32 = 0x55AA1234;
pub const VPK_HEADER_SIZE: usize = 28;
pub const VPK_ARCHIVE_INDEX_DIR: u16 = 0x7FFF;

#[derive(Debug, Clone, Default)]
pub struct VpkDirectoryEntry {
    pub crc: u32,
    pub preload_bytes: u16,
    pub archive_index: u16,
    pub entry_offset: u32,
    pub entry_length: u32,
    pub preload_data: Vec<u8>,
}

/// directory[extension][path][filename]
pub type VpkDirectory = BTreeMap<String, BTreeMap<String, BTreeMap<String, VpkDirectoryEntry>>>;

#[derive(Debug, Clone)]
pub struct VpkFile {
    pub vpk_path: PathBuf,
    pub directory: VpkDirectory,
    pub is_dir_vpk: bool,
    pub dir_path: PathBuf,
    pub base_path: PathBuf,
    pub header_and_tree_offset: u64,
    pub parsed: bool,
}

pub fn parse_vpk_path(filepath: &str) -> (String, String, String) {
    let filepath = filepath.replace('\\', "/").to_lowercase();
    let (directory, filename_ext) = match filepath.rfind('/') {
        Some(idx) => (filepath[..idx].to_string(), filepath[idx + 1..].to_string()),
        None => (" ".to_string(), filepath.clone()),
    };
    let (filename, extension) = match filename_ext.rfind('.') {
        Some(idx) if idx > 0 => (filename_ext[..idx].to_string(), filename_ext[idx + 1..].to_string()),
        _ => (filename_ext.clone(), " ".to_string()),
    };
    (extension, directory, filename)
}

// read null string from a byte slice at offset
fn read_null_string_at(buf: &[u8], pos: &mut usize) -> String {
    let start = *pos;
    let mut i = start;
    while i < buf.len() && buf[i] != 0 {
        i += 1;
    }
    let raw = &buf[start..i];
    *pos = i + 1; // skip null
    let result: Vec<u8> = raw.iter().cloned().filter(|&b| (32..=126).contains(&b)).collect();
    String::from_utf8_lossy(&result).to_string()
}

impl VpkFile {
    pub fn open(vpk_path: &Path) -> std::io::Result<VpkFile> {
        let mut vpk = Self::setup_paths(vpk_path);
        if !vpk.is_dir_vpk {
            vpk.calculate_header_and_tree_offset();
        }
        vpk.parse_directory()?;
        Ok(vpk)
    }

    pub fn open_no_parse_public(vpk_path: &Path) -> VpkFile {
        let mut v = Self::setup_paths(vpk_path);
        if !v.is_dir_vpk {
            v.calculate_header_and_tree_offset();
        }
        v
    }

    fn setup_paths(vpk_path: &Path) -> VpkFile {
        let s = vpk_path.to_string_lossy().to_string();
        if s.ends_with("_dir.vpk") {
            let base = &s[..s.len() - "_dir.vpk".len()];
            VpkFile {
                vpk_path: vpk_path.to_path_buf(),
                directory: BTreeMap::new(),
                is_dir_vpk: true,
                dir_path: vpk_path.to_path_buf(),
                base_path: PathBuf::from(base),
                header_and_tree_offset: 0,
                parsed: false,
            }
        } else {
            let mut path_without_ext = match vpk_path.with_extension("").to_str() {
                Some(s) => s.to_string(),
                None => s.clone(),
            };
            let len = path_without_ext.len();
            // `_NNN` suffix?
            if len >= 4 {
                let bytes = path_without_ext.as_bytes();
                if bytes[len - 4] == b'_'
                    && bytes[len - 3].is_ascii_digit()
                    && bytes[len - 2].is_ascii_digit()
                    && bytes[len - 1].is_ascii_digit()
                {
                    path_without_ext = path_without_ext[..len - 4].to_string();
                }
            }
            let possible_dir = PathBuf::from(format!("{path_without_ext}_dir.vpk"));
            if possible_dir.exists() {
                VpkFile {
                    vpk_path: vpk_path.to_path_buf(),
                    directory: BTreeMap::new(),
                    is_dir_vpk: true,
                    dir_path: possible_dir,
                    base_path: PathBuf::from(path_without_ext),
                    header_and_tree_offset: 0,
                    parsed: false,
                }
            } else {
                VpkFile {
                    vpk_path: vpk_path.to_path_buf(),
                    directory: BTreeMap::new(),
                    is_dir_vpk: false,
                    dir_path: vpk_path.to_path_buf(),
                    base_path: vpk_path.with_extension(""),
                    header_and_tree_offset: 0,
                    parsed: false,
                }
            }
        }
    }

    fn calculate_header_and_tree_offset(&mut self) -> u64 {
        match File::open(&self.dir_path) {
            Ok(mut f) => {
                let mut header = [0u8; VPK_HEADER_SIZE];
                match f.read_exact(&mut header) {
                    Ok(()) => {
                        let tree_size = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
                        self.header_and_tree_offset = VPK_HEADER_SIZE as u64 + tree_size as u64;
                        self.header_and_tree_offset
                    }
                    Err(_) => {
                        self.header_and_tree_offset = 0;
                        0
                    }
                }
            }
            Err(_) => {
                self.header_and_tree_offset = 0;
                0
            }
        }
    }

    pub fn parse_directory(&mut self) -> std::io::Result<()> {
        let data = std::fs::read(&self.dir_path)?;
        let tree_offset = 7 * 4; // `<7I`
        let mut pos = tree_offset;
        self.directory.clear();
        loop {
            let extension = read_null_string_at(&data, &mut pos);
            if extension.is_empty() {
                break;
            }
            loop {
                let path = read_null_string_at(&data, &mut pos);
                if path.is_empty() {
                    break;
                }
                loop {
                    let filename = read_null_string_at(&data, &mut pos);
                    if filename.is_empty() {
                        break;
                    }
                    // entry: <IHHII (16 bytes) + preload + <H
                    if pos + 16 > data.len() {
                        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "truncated VPK"));
                    }
                    let crc = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
                    let preload_bytes = u16::from_le_bytes([data[pos + 4], data[pos + 5]]);
                    let archive_index = u16::from_le_bytes([data[pos + 6], data[pos + 7]]);
                    let entry_offset = u32::from_le_bytes([data[pos + 8], data[pos + 9], data[pos + 10], data[pos + 11]]);
                    let entry_length = u32::from_le_bytes([data[pos + 12], data[pos + 13], data[pos + 14], data[pos + 15]]);
                    pos += 16;
                    let mut preload_data = Vec::new();
                    if preload_bytes > 0 {
                        let n = preload_bytes as usize;
                        if pos + n <= data.len() {
                            preload_data = data[pos..pos + n].to_vec();
                        }
                        pos += n;
                    }
                    // terminator <H (0xFFFF), we don't validate strictly
                    if pos + 2 <= data.len() {
                        pos += 2;
                    }
                    let entry = VpkDirectoryEntry {
                        crc,
                        preload_bytes,
                        archive_index,
                        entry_offset,
                        entry_length,
                        preload_data,
                    };
                    self.directory
                        .entry(extension.clone())
                        .or_default()
                        .entry(path.clone())
                        .or_default()
                        .insert(filename.clone(), entry);
                }
            }
        }
        self.parsed = true;
        Ok(())
    }

    fn get_archive_path(&self, archive_index: u16) -> PathBuf {
        if !self.is_dir_vpk {
            return self.vpk_path.clone();
        }
        if archive_index == VPK_ARCHIVE_INDEX_DIR {
            return self.dir_path.clone();
        }
        PathBuf::from(format!("{}_{:03}.vpk", self.base_path.to_string_lossy(), archive_index))
    }

    pub fn list_files(&self) -> Vec<String> {
        self.list_files_filtered(None, None)
    }

    pub fn list_files_extension(&self, extension: &str) -> Vec<String> {
        self.list_files_filtered(Some(extension), None)
    }

    pub fn list_files_filtered(&self, extension: Option<&str>, path: Option<&str>) -> Vec<String> {
        let mut files = Vec::new();
        // extensions = [extension] or all keys
        let exts: Vec<&String> = match extension {
            Some(e) => match self.directory.get_key_value(e) {
                Some((k, _)) => vec![k],
                None => return files,
            },
            None => self.directory.keys().collect(),
        };
        for ext in exts {
            let Some(paths) = self.directory.get(ext) else { continue };
            // paths = [path] or all keys
            match path {
                Some(p) => {
                    if let Some(fnames) = paths.get(p) {
                        for filename in fnames.keys() {
                            files.push(full_path(p, filename, ext));
                        }
                    }
                }
                None => {
                    for (p, fnames) in paths {
                        for filename in fnames.keys() {
                            files.push(full_path(p, filename, ext));
                        }
                    }
                }
            }
        }
        files
    }

    pub fn find_files(&self, pattern: &str) -> Vec<String> {
        let all = self.list_files();
        if pattern.ends_with('/') {
            return all.into_iter().filter(|f| f.starts_with(pattern)).collect();
        }
        all.into_iter().filter(|f| fnmatch(f, pattern)).collect()
    }

    pub fn find_file_path(&self, filename: &str) -> Option<String> {
        let (name, ext) = match filename.rfind('.') {
            Some(idx) => (&filename[..idx], &filename[idx + 1..]),
            None => return None,
        };
        let ext_map = self.directory.get(ext)?;
        for (path, fnames) in ext_map {
            if fnames.contains_key(name) {
                return Some(if !path.is_empty() && path != " " {
                    format!("{path}/{filename}")
                } else {
                    filename.to_string()
                });
            }
        }
        None
    }

    fn get_file_entry(&self, filepath: &str) -> Option<(String, String, VpkDirectoryEntry)> {
        let (extension, directory, filename) = parse_vpk_path(filepath);
        if let Some(ext_map) = self.directory.get(&extension) {
            if let Some(dir_map) = ext_map.get(&directory) {
                if let Some(entry) = dir_map.get(&filename) {
                    return Some((extension, directory, entry.clone()));
                }
            }
        }
        None
    }

    pub fn file_exists(&self, filepath: &str) -> bool {
        self.get_file_entry(filepath).is_some()
    }

    pub fn get_file_info(&self, filepath: &str) -> Option<VpkDirectoryEntry> {
        self.get_file_entry(filepath).map(|(_, _, e)| e)
    }

    fn read_from_archive(&self, archive_index: u16, offset: u64, size: usize) -> Option<Vec<u8>> {
        let archive_path = self.get_archive_path(archive_index);
        let mut f = File::open(&archive_path).ok()?;
        let adjusted = offset + if self.is_dir_vpk { 0 } else { self.header_and_tree_offset };
        f.seek(SeekFrom::Start(adjusted)).ok()?;
        let mut buf = vec![0u8; size];
        match f.read_exact(&mut buf) {
            Ok(()) => Some(buf),
            Err(_) => {
                // read what we can (Python f.read(size) returns short)
                let mut out = Vec::new();
                f.seek(SeekFrom::Start(adjusted)).ok()?;
                f.read_to_end(&mut out).ok()?;
                if out.is_empty() { None } else { Some(out) }
            }
        }
    }

    pub fn get_file_data(&self, filepath: &str) -> Option<Vec<u8>> {
        let (_, _, entry) = self.get_file_entry(filepath)?;
        let file_data = self.read_from_archive(entry.archive_index, entry.entry_offset as u64, entry.entry_length as usize)?;
        let mut result = Vec::new();
        if entry.preload_bytes > 0 {
            result.extend_from_slice(&entry.preload_data);
        }
        result.extend_from_slice(&file_data);
        Some(result)
    }

    pub fn extract_file(&self, filepath: &str, output_path: &Path) -> bool {
        let Some((_, _, entry)) = self.get_file_entry(filepath) else { return false };
        let Some(file_data) = self.read_from_archive(entry.archive_index, entry.entry_offset as u64, entry.entry_length as usize) else { return false };
        if let Some(parent) = output_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match File::create(output_path) {
            Ok(mut f) => {
                if entry.preload_bytes > 0 {
                    let _ = f.write_all(&entry.preload_data);
                }
                let _ = f.write_all(&file_data);
                true
            }
            Err(_) => false,
        }
    }

    pub fn patch_file(&self, filepath: &str, new_data: &[u8], create_backup: bool) -> bool {
        let Some((_, _, entry)) = self.get_file_entry(filepath) else { return false };
        if new_data.len() != entry.entry_length as usize {
            eprintln!(
                "VPK patch error: modified file {filepath} does not match original ({} != {} bytes)",
                new_data.len(),
                entry.entry_length
            );
            return false;
        }
        let archive_path = self.get_archive_path(entry.archive_index);
        if create_backup {
            let backup_path = PathBuf::from(format!("{}.backup", archive_path.to_string_lossy()));
            if !backup_path.exists() {
                let _ = std::fs::copy(&archive_path, &backup_path);
            }
        }
        match OpenOptions::new().read(true).write(true).open(&archive_path) {
            Ok(mut f) => {
                if f.seek(SeekFrom::Start(entry.entry_offset as u64)).is_err() {
                    return false;
                }
                f.write_all(new_data).is_ok()
            }
            Err(_) => false,
        }
    }

    pub fn extract_all(&self, output_dir: &Path, pattern: Option<&str>) -> usize {
        let _ = std::fs::create_dir_all(output_dir);
        let mut extracted = 0usize;
        let mut files_to_extract: Vec<(String, String, String, VpkDirectoryEntry)> = Vec::new();
        let matching: Option<std::collections::HashSet<String>> = pattern.map(|p| self.find_files(p).into_iter().collect());
        for (extension, dirs) in &self.directory {
            for (directory, fnames) in dirs {
                for (filename, entry) in fnames {
                    let filepath = full_path(directory, filename, extension);
                    let include = match &matching {
                        Some(set) => set.contains(&filepath),
                        None => true,
                    };
                    if include {
                        files_to_extract.push((extension.clone(), directory.clone(), filename.clone(), entry.clone()));
                    }
                }
            }
        }
        files_to_extract.sort_by_key(|x| (x.3.archive_index, x.3.entry_offset));
        for (extension, directory, filename, entry) in files_to_extract {
            let full_output_path = if directory != " " {
                let parent = output_dir.join(&directory);
                let _ = std::fs::create_dir_all(&parent);
                parent.join(format!("{filename}.{extension}"))
            } else {
                output_dir.join(format!("{filename}.{extension}"))
            };
            let archive_path = self.get_archive_path(entry.archive_index);
            let adjusted = entry.entry_offset as u64 + if self.is_dir_vpk { 0 } else { self.header_and_tree_offset };
            if let Ok(mut f) = File::open(&archive_path) {
                if f.seek(SeekFrom::Start(adjusted)).is_ok() {
                    let mut buf = vec![0u8; entry.entry_length as usize];
                    let mut got = 0usize;
                    while got < buf.len() {
                        match f.read(&mut buf[got..]) {
                            Ok(0) => break,
                            Ok(n) => got += n,
                            Err(_) => break,
                        }
                    }
                    buf.truncate(got);
                    if let Ok(mut out) = File::create(&full_output_path) {
                        if entry.preload_bytes > 0 {
                            let _ = out.write_all(&entry.preload_data);
                        }
                        let _ = out.write_all(&buf);
                        extracted += 1;
                    }
                }
            }
        }
        extracted
    }
}

fn full_path(p: &str, filename: &str, ext: &str) -> String {
    if p != " " && !p.is_empty() {
        format!("{p}/{filename}.{ext}")
    } else {
        format!("{filename}.{ext}")
    }
}

// ---------------- VPK creation ----------------

struct VpkStructureEntry {
    content: Vec<u8>,
}

type VpkStructure = BTreeMap<String, BTreeMap<String, BTreeMap<String, VpkStructureEntry>>>;

pub fn create_vpk(source_dir: &Path, output_base_path: &Path, split_size: Option<u64>) -> bool {
    match create_vpk_inner(source_dir, output_base_path, split_size) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("vpk create error: {e} | src={} out={}", source_dir.display(), output_base_path.display());
            false
        }
    }
}

fn create_vpk_inner(source_dir: &Path, output_base_path: &Path, split_size: Option<u64>) -> std::io::Result<bool> {
    if let Some(parent) = output_base_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // collect files (os.walk)
    let source_str = {
        let mut s = source_dir.to_string_lossy().replace('\\', "/");
        while s.ends_with('/') {
            s.pop();
        }
        s
    };
    let mut files: Vec<(String, String)> = Vec::new();
    collect_files(source_dir, &source_str, &mut files)?;
    if files.is_empty() {
        return Ok(false);
    }

    let mut structure: VpkStructure = BTreeMap::new();
    for (full_path, rel_path_str) in &files {
        let (extension, path, filename) = parse_vpk_path(rel_path_str);
        let content = std::fs::read(full_path)?;
        structure
            .entry(extension)
            .or_default()
            .entry(path)
            .or_default()
            .insert(filename, VpkStructureEntry { content });
    }

    match split_size {
        None => {
            let output_path = if output_base_path.to_string_lossy().ends_with(".vpk") {
                output_base_path.to_path_buf()
            } else {
                PathBuf::from(format!("{}.vpk", output_base_path.to_string_lossy()))
            };
            create_single_vpk(&structure, &output_path)
        }
        Some(split) => create_multi_vpk(&structure, output_base_path, split),
    }
}

fn collect_files(dir: &Path, source_str: &str, out: &mut Vec<(String, String)>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, source_str, out)?;
        } else {
            let full = path.to_string_lossy().replace('\\', "/");
            let rel = full.strip_prefix(source_str).unwrap_or(&full).trim_start_matches('/').to_string();
            out.push((full, rel));
        }
    }
    Ok(())
}

fn write_vpk_header(f: &mut File, tree_size: u32, embed_chunk_length: u32) -> std::io::Result<()> {
    let mut header = Vec::with_capacity(VPK_HEADER_SIZE);
    for v in [VPK_MAGIC, 2, tree_size, embed_chunk_length, 0, 48, 0] {
        header.extend_from_slice(&v.to_le_bytes());
    }
    f.write_all(&header)
}

fn write_directory_tree_single(
    f: &mut File,
    structure: &VpkStructure,
) -> std::io::Result<(Vec<(u64, u32, u32)>, u32)> {
    let mut entry_positions: Vec<(u64, u32, u32)> = Vec::new();
    let mut archive_offset: u32 = 0;
    for (extension, paths) in structure {
        f.write_all(extension.as_bytes())?;
        f.write_all(&[0])?;
        for (path, fnames) in paths {
            f.write_all(path.as_bytes())?;
            f.write_all(&[0])?;
            for (filename, info) in fnames {
                f.write_all(filename.as_bytes())?;
                f.write_all(&[0])?;
                let crc = crc32fast::hash(&info.content);
                let pos = f.stream_position()? + 8;
                f.write_all(&crc.to_le_bytes())?;
                f.write_all(&0u16.to_le_bytes())?; // preload_bytes
                f.write_all(&VPK_ARCHIVE_INDEX_DIR.to_le_bytes())?;
                f.write_all(&0u32.to_le_bytes())?; // offset placeholder
                f.write_all(&(info.content.len() as u32).to_le_bytes())?;
                entry_positions.push((pos, archive_offset, info.content.len() as u32));
                archive_offset += info.content.len() as u32;
                f.write_all(&0xFFFFu16.to_le_bytes())?;
            }
            f.write_all(&[0])?;
        }
        f.write_all(&[0])?;
    }
    f.write_all(&[0])?;
    Ok((entry_positions, archive_offset))
}

fn write_checksums(f: &mut File, dir_start: u64, dir_size: u64) -> std::io::Result<()> {
    // tree md5
    let end = f.stream_position()?;
    f.seek(SeekFrom::Start(dir_start))?;
    let mut tree_data = vec![0u8; dir_size as usize];
    f.read_exact(&mut tree_data)?;
    let tree_md5 = md5::compute(&tree_data);
    // restore position
    f.seek(SeekFrom::Start(end))?;
    // chunk hashes md5 of empty
    let chunk_hashes_md5 = md5::compute([]);
    // file md5: header up to dir_start + tree_md5 + chunk_hashes
    let mut file_md5 = md5::Context::new();
    f.seek(SeekFrom::Start(0))?;
    let mut header_data = vec![0u8; dir_start as usize];
    f.read_exact(&mut header_data)?;
    file_md5.consume(&header_data);
    file_md5.consume(tree_md5.as_ref());
    file_md5.consume(chunk_hashes_md5.as_ref());
    let file_md5 = file_md5.finalize();
    // append at end
    f.seek(SeekFrom::End(0))?;
    f.write_all(tree_md5.as_ref())?;
    f.write_all(chunk_hashes_md5.as_ref())?;
    f.write_all(file_md5.as_ref())?;
    Ok(())
}

fn create_single_vpk(structure: &VpkStructure, output_path: &Path) -> std::io::Result<bool> {
    let mut f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(output_path)?;
    write_vpk_header(&mut f, 0, 0)?;
    let dir_start = f.stream_position()?;
    let (entry_positions, _embed_chunk_length) = write_directory_tree_single(&mut f, structure)?;
    let dir_end = f.stream_position()?;
    let dir_size = dir_end - dir_start;
    // write data in sorted order
    for (_, paths) in structure {
        for (_, fnames) in paths {
            for (_, info) in fnames {
                f.write_all(&info.content)?;
            }
        }
    }
    // embed chunk length = total data
    let mut total_data: u32 = 0;
    for (_, paths) in structure {
        for (_, fnames) in paths {
            for (_, info) in fnames {
                total_data += info.content.len() as u32;
            }
        }
    }
    // patch entry offsets
    for (pos, offset, _length) in &entry_positions {
        f.seek(SeekFrom::Start(*pos))?;
        f.write_all(&offset.to_le_bytes())?;
    }
    write_checksums(&mut f, dir_start, dir_size)?;
    // patch tree size + embed chunk length
    f.seek(SeekFrom::Start(8))?;
    f.write_all(&(dir_size as u32).to_le_bytes())?;
    f.write_all(&total_data.to_le_bytes())?;
    Ok(true)
}

fn create_multi_vpk(structure: &VpkStructure, base_output_path: &Path, split_size: u64) -> std::io::Result<bool> {
    let mut archive_entries: BTreeMap<String, BTreeMap<String, BTreeMap<String, (u16, u32, u32, u32)>>> = BTreeMap::new();
    let mut current_archive_idx: u16 = 0;
    let mut current_size: u64 = 0;
    let mut current_archive_file: Option<File> = None;
    let mut current_archive_pos: u32 = 0;

    for (extension, paths) in structure {
        for (path, fnames) in paths {
            for (filename, info) in fnames {
                let size = info.content.len() as u64;
                if current_size + size > split_size && current_size > 0 {
                    current_archive_file = None;
                    current_archive_idx += 1;
                    current_size = 0;
                }
                if current_archive_file.is_none() {
                    let archive_path = PathBuf::from(format!("{}_{:03}.vpk", base_output_path.to_string_lossy(), current_archive_idx));
                    current_archive_file = Some(File::create(&archive_path)?);
                    current_archive_pos = 0;
                }
                let crc = crc32fast::hash(&info.content);
                archive_entries
                    .entry(extension.clone())
                    .or_default()
                    .entry(path.clone())
                    .or_default()
                    .insert(filename.clone(), (current_archive_idx, current_archive_pos, size as u32, crc));
                if let Some(f) = current_archive_file.as_mut() {
                    f.write_all(&info.content)?;
                }
                current_archive_pos += size as u32;
                current_size += size;
            }
        }
    }
    drop(current_archive_file);

    // directory file
    let dir_path = PathBuf::from(format!("{}_dir.vpk", base_output_path.to_string_lossy()));
    let mut dir_f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&dir_path)?;
    write_vpk_header(&mut dir_f, 0, 0)?;
    let dir_start = dir_f.stream_position()?;
    // write tree
    for (extension, paths) in &archive_entries {
        dir_f.write_all(extension.as_bytes())?;
        dir_f.write_all(&[0])?;
        for (path, fnames) in paths {
            dir_f.write_all(path.as_bytes())?;
            dir_f.write_all(&[0])?;
            for (filename, (archive_idx, offset, size, crc)) in fnames {
                dir_f.write_all(filename.as_bytes())?;
                dir_f.write_all(&[0])?;
                dir_f.write_all(&crc.to_le_bytes())?;
                dir_f.write_all(&0u16.to_le_bytes())?;
                dir_f.write_all(&archive_idx.to_le_bytes())?;
                dir_f.write_all(&offset.to_le_bytes())?;
                dir_f.write_all(&size.to_le_bytes())?;
                dir_f.write_all(&0xFFFFu16.to_le_bytes())?;
            }
            dir_f.write_all(&[0])?;
        }
        dir_f.write_all(&[0])?;
    }
    dir_f.write_all(&[0])?;
    let dir_end = dir_f.stream_position()?;
    let dir_size = dir_end - dir_start;
    write_checksums(&mut dir_f, dir_start, dir_size)?;
    dir_f.seek(SeekFrom::Start(8))?;
    dir_f.write_all(&(dir_size as u32).to_le_bytes())?;
    Ok(true)
}

/// `normalize_vpk_paths`
pub fn normalize_vpk_paths(vpk_paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut normalized: Vec<(String, PathBuf)> = Vec::new();
    for vpk_path in vpk_paths {
        let stem = vpk_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let len = stem.len();
        let key: String;
        let value: PathBuf;
        if len >= 4
            && stem.as_bytes()[len - 4] == b'_'
            && (stem[len - 3..].bytes().all(|b| b.is_ascii_digit()) || &stem[len - 3..] == "dir")
        {
            let base_name = &stem[..len - 4];
            key = base_name.to_string();
            value = vpk_path.with_file_name(format!("{base_name}_dir.vpk"));
        } else {
            key = stem.clone();
            value = vpk_path.clone();
        }
        if let Some(slot) = normalized.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            normalized.push((key, value));
        }
    }
    normalized.into_iter().map(|(_, v)| v).collect()
}

pub fn get_vpk_name(_game_path: &Path) -> &'static str {
    "tf2_misc_dir.vpk"
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_quickprecache_vpk() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/_QuickPrecache.vpk");
        let vpk = VpkFile::open(&p).expect("open");
        let files = vpk.list_files();
        assert!(!files.is_empty(), "no files");
        // every file readable
        for f in &files {
            assert!(vpk.get_file_data(f).is_some(), "cannot read {f}");
        }
    }

    #[test]
    fn create_read_roundtrip() {
        let tmp = std::env::temp_dir().join("vpk_test_src");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("materials").join("models")).unwrap();
        std::fs::write(tmp.join("materials").join("a.vmt"), b"hello world").unwrap();
        std::fs::write(tmp.join("materials").join("models").join("b.vmt"), b"x").unwrap();
        let out = std::env::temp_dir().join("vpk_test_out");
        
        let base = std::env::temp_dir().join("vpk_test_roundtrip");
        assert!(create_vpk(&tmp, &base, Some(1 << 30)));
        let dir_vpk = PathBuf::from(format!("{}_dir.vpk", base.to_string_lossy()));
        let vpk = VpkFile::open(&dir_vpk).unwrap();
        let data = vpk.get_file_data("materials/a.vmt").unwrap();
        assert_eq!(data, b"hello world".to_vec());
        let data2 = vpk.get_file_data("materials/models/b.vmt").unwrap();
        assert_eq!(data2, b"x".to_vec());
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::remove_file(PathBuf::from(format!("{}_000.vpk", base.to_string_lossy())));
        let _ = std::fs::remove_file(dir_vpk);
    }
}











