//! `core.util.sourcemod`

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sourcemods {
    Tf2,
    Default,
    Tf2c,
    Tf2gr,
}

impl Sourcemods {
    pub fn appid(self) -> i64 {
        match self {
            Sourcemods::Tf2 => 440,
            Sourcemods::Default => 440,
            Sourcemods::Tf2c => 3545060,
            Sourcemods::Tf2gr => 3826520,
        }
    }
    pub fn full_name(self) -> &'static str {
        match self {
            Sourcemods::Tf2 => "Team Fortress 2",
            Sourcemods::Default => "Team Fortress 2",
            Sourcemods::Tf2c => "Team Fortress 2 Classified",
            Sourcemods::Tf2gr => "Team Fortress 2: Gold Rush",
        }
    }
    pub fn is_tf2(self) -> bool { matches!(self, Sourcemods::Tf2 | Sourcemods::Default) }
    pub fn name(self) -> &'static str {
        match self {
            Sourcemods::Tf2 => "TF2",
            Sourcemods::Default => "TF2", // Enum alias for TF2
            Sourcemods::Tf2c => "TF2C",
            Sourcemods::Tf2gr => "TF2GR",
        }
    }
    pub fn from_name(name: &str) -> Option<Sourcemods> {
        match name {
            "TF2" => Some(Sourcemods::Tf2),
            "DEFAULT" => Some(Sourcemods::Tf2),
            "TF2C" => Some(Sourcemods::Tf2c),
            "TF2GR" => Some(Sourcemods::Tf2gr),
            _ => None,
        }
    }
}

pub fn clean_name(name: &str) -> String {
    // remove whitespace + punctuation
    name.chars().filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation()).collect::<String>()
}

/// `get_sourcemod`
pub fn get_sourcemod(sourcemod: Option<&str>) -> Result<Sourcemods, String> {
    let Some(sourcemod) = sourcemod else { return Ok(Sourcemods::Tf2) };
    if sourcemod.is_empty() {
        return Ok(Sourcemods::Tf2);
    }
    // numeric steam id
    if let Ok(id) = sourcemod.parse::<i64>() {
        for m in [Sourcemods::Tf2, Sourcemods::Default, Sourcemods::Tf2c, Sourcemods::Tf2gr] {
            if id == m.appid() {
                return Ok(m);
            }
        }
        return Err(format!("Unknown sourcemod with steam id {id}"));
    }
    let cleaned = clean_name(&sourcemod.to_uppercase());
    if let Some(m) = Sourcemods::from_name(&cleaned) {
        return Ok(m);
    }
    // exact full_name match
    for m in [Sourcemods::Tf2, Sourcemods::Default, Sourcemods::Tf2c, Sourcemods::Tf2gr] {
        if m.full_name() == sourcemod {
            return Ok(m);
        }
    }
    // clean full name
    for m in [Sourcemods::Tf2, Sourcemods::Default, Sourcemods::Tf2c, Sourcemods::Tf2gr] {
        if clean_name(&m.full_name().to_uppercase()) == cleaned {
            return Ok(m);
        }
    }
    Err(format!("Unknown sourcemod with name/alias or abbreviation thereof `{sourcemod}`"))
}

pub fn get_sourcemod_or_default(s: Option<&str>) -> Sourcemods {
    get_sourcemod(s).unwrap_or(Sourcemods::Tf2)
}

pub fn auto_detect_sourcemod(sourcemod: Sourcemods) -> Result<PathBuf, String> {
    let steam_paths: Vec<PathBuf> = if cfg!(windows) {
        vec![
            PathBuf::from("C:/Program Files (x86)/Steam/steamapps/common"),
            PathBuf::from("D:/Program Files (x86)/Steam/steamapps/common"),
        ]
    } else {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        vec![
            PathBuf::from(format!("{home}/.steam/steam/steamapps/common")),
            PathBuf::from(format!("{home}/.local/share/Steam/steamapps/common")),
        ]
    };
    let name_lower = sourcemod.full_name().to_lowercase();
    let name_lower_clean = clean_name(&name_lower);
    for steam_path in steam_paths {
        if !steam_path.is_dir() {
            continue;
        }
        if let Ok(rd) = std::fs::read_dir(&steam_path) {
            for game_folder in rd.flatten() {
                let game_folder = game_folder.path();
                if !game_folder.is_dir() {
                    continue;
                }
                let gname = game_folder.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                if !(gname == name_lower || clean_name(&gname) == name_lower_clean) {
                    continue;
                }
                if let Ok(rd2) = std::fs::read_dir(&game_folder) {
                    for subdir in rd2.flatten() {
                        let subdir = subdir.path();
                        if subdir.is_dir() && subdir.join("gameinfo.txt").is_file() {
                            return Ok(subdir);
                        }
                    }
                }
            }
        }
    }
    Err(format!("Cannot find installation path for sourcemod `{}`", sourcemod.name()))
}

pub fn validate_game_directory(path: Option<&Path>) -> bool {
    let Some(path) = path else { return false };
    if !path.is_dir() {
        return false;
    }
    path.join("gameinfo.txt").is_file()
}




/// Diagnostic reason a path is not a valid game directory.
pub fn diagnose_game_directory(path: Option<&Path>) -> Result<std::path::PathBuf, String> {
    let Some(path) = path else { return Err("No path given".to_string()); };
    let raw = path.to_string_lossy().trim().to_string();
    if raw.is_empty() { return Err("Empty path".to_string()); }
    // strip surrounding quotes
    let cleaned = raw.trim_matches('\"').trim().to_string();
    let path = std::path::Path::new(&cleaned);
    if !path.exists() { return Err(format!("Directory does not exist: {}", path.display())); }
    if !path.is_dir() { return Err(format!("Not a directory: {}", path.display())); }
    if path.join("gameinfo.txt").is_file() { return Ok(path.to_path_buf()); }
    // fall back to `<path>/tf`
    let tf_sub = path.join("tf");
    if tf_sub.is_dir() && tf_sub.join("gameinfo.txt").is_file() { return Ok(tf_sub); }
    Err(format!("gameinfo.txt not found in {} (nor in {}/tf). Select the `tf` folder (e.g. .../Team Fortress 2/tf).", path.display(), path.display()))
}




