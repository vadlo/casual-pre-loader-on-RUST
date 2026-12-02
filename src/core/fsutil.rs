//! Filesystem helpers mirroring `core.util.file`.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn delete(path: &Path, not_exist_ok: bool) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(md) => {
            if md.is_dir() {
                fs::remove_dir_all(path)?;
            } else {
                fs::remove_file(path)?;
            }
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if not_exist_ok {
                Ok(())
            } else {
                Err(e)
            }
        }
        Err(e) => Err(e),
    }
}

pub fn copyfile(src: &Path, dst: &Path) -> io::Result<PathBuf> {
    if src == dst {
        return Ok(dst.to_path_buf());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(src, dst)?;
    Ok(dst.to_path_buf())
}

/// `shutil.copytree` with dirs_exist_ok
pub fn copytree(src: &Path, dst: &Path) -> io::Result<()> {
    if src == dst {
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let ft = entry.file_type()?;
        if ft.is_dir() {
            copytree(&from, &to)?;
        } else if ft.is_symlink() {
            // follow symlinks (shutil default symlinks=False)
            match fs::metadata(&from) {
                Ok(md) if md.is_dir() => copytree(&from, &to)?,
                Ok(_) => {
                    fs::copy(&from, &to)?;
                }
                Err(_) => {}
            }
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// `shutil.move`
pub fn move_path(src: &Path, dst: &Path) -> io::Result<()> {
    if src == dst {
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    if src.is_dir() {
        // move directory: rename, fallback copy+delete
        if fs::rename(src, dst).is_ok() {
            return Ok(());
        }
        // dst exists?
        if dst.exists() {
            // shutil.move would move inside; but our callers pass non-existing dst
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "dst exists"));
        }
        copytree(src, dst)?;
        fs::remove_dir_all(src)?;
        Ok(())
    } else {
        // file: os.rename semantics on Windows replace
        match fs::rename(src, dst) {
            Ok(()) => Ok(()),
            Err(_) => {
                fs::copy(src, dst)?;
                fs::remove_file(src)?;
                Ok(())
            }
        }
    }
}

pub fn check_writable(file: &Path) -> bool {
    match fs::OpenOptions::new().read(true).write(true).open(file) {
        Ok(_) => true,
        Err(_) => false,
    }
}

/// `Path.walk()` collecting all files
pub fn walk_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn rec(dir: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(rd) = fs::read_dir(dir) {
            let mut entries: Vec<_> = rd.flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let p = e.path();
                if p.is_dir() {
                    rec(&p, out);
                } else if p.is_file() {
                    out.push(p);
                }
            }
        }
    }
    if root.is_dir() {
        rec(root, &mut out);
    }
    out
}

pub fn walk_dirs(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn rec(dir: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(rd) = fs::read_dir(dir) {
            let mut entries: Vec<_> = rd.flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let p = e.path();
                if p.is_dir() {
                    out.push(p.clone());
                    rec(&p, out);
                }
            }
        }
    }
    rec(root, &mut out);
    out
}

pub fn sweep_empty_subdirs(root: &Path) {
    let mut subdirs = walk_dirs(root);
    subdirs.sort_by_key(|p| p.components().count());
    subdirs.reverse();
    for d in subdirs {
        let _ = fs::remove_dir(&d);
    }
}

pub fn relpath(path: &Path, base: &Path) -> PathBuf {
    path.strip_prefix(base).unwrap_or(path).to_path_buf()
}

pub fn path_to_unix(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// case-insensitive path resolution (like Source engine on Windows)
pub fn resolve_ci(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.replace('\\', "/").to_lowercase();
    let rel = rel.trim_matches('/').to_string();
    if rel.is_empty() {
        return if root.exists() { Some(root.to_path_buf()) } else { None };
    }
    let mut current = root.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if current == root {
                return None;
            }
            current = current.parent()?.to_path_buf();
            if !current.exists() {
                return None;
            }
            continue;
        }
        let target = part.to_lowercase();
        let mut found: Option<PathBuf> = None;
        if let Ok(rd) = fs::read_dir(&current) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().to_lowercase() == target {
                    found = Some(e.path());
                    break;
                }
            }
        }
        match found {
            Some(p) => current = p,
            None => return None,
        }
    }
    Some(current)
}

/// Python's `Path.is_relative_to`
pub fn is_relative_to(p: &Path, base: &Path) -> bool {
    p.strip_prefix(base).is_ok()
}

pub fn read_text_lossy(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

pub fn last_modified_recursive(root: &Path) -> f64 {
    let mut best = 0.0f64;
    for f in walk_files(root) {
        if let Ok(md) = fs::metadata(&f) {
            if let Ok(mtime) = md.modified() {
                let secs = mtime
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                if secs > best {
                    best = secs;
                }
            }
        }
    }
    best
}

pub fn total_size(root: &Path) -> u64 {
    walk_files(root)
        .iter()
        .filter_map(|f| fs::metadata(f).ok().map(|m| m.len()))
        .sum()
}
