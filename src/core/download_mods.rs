//! `core.download_mods`

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::config::Config;
use super::constants::REMOTE_REPO;
use super::github::{download_file, get_releases_with_asset, AssetMatcher, Update};
use super::ziputil::extract;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Modsinfo {
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub last_checked: Option<f64>, // unix timestamp seconds
}

impl Modsinfo {
    pub fn load(modsinfo_file: &Path) -> Modsinfo {
        let Ok(content) = std::fs::read_to_string(modsinfo_file) else { return Modsinfo::default() };
        serde_json::from_str(&content).unwrap_or_default()
    }
    pub fn save(&self, modsinfo_file: &Path) {
        if let Some(parent) = modsinfo_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(modsinfo_file, serde_json::to_string(self).unwrap_or_default());
    }
    pub fn version(&self) -> Option<&str> {
        self.tag.as_deref()
    }
}

fn now_unix() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// `check_mods`
pub fn check_mods(config: &Config, force: bool) -> Option<Update> {
    let modsinfo_file = config.modsinfo_file.clone();
    let mut modsinfo = Modsinfo::load(&modsinfo_file);
    let current_time = now_unix();

    if let Some(last_checked) = modsinfo.last_checked {
        if !force {
            let interval = 5.0 * 60.0;
            if last_checked + interval > current_time {
                return None;
            }
        }
    }

    let result = (|| -> Option<Update> {
        let updates = get_releases_with_asset(REMOTE_REPO, &AssetMatcher::Name("mods.zip".to_string()), Some(false), Some(false));
        let update = updates.into_iter().next()?;
        if let Some(version) = modsinfo.version() {
            if version_cmp(&update.version, version) == std::cmp::Ordering::Greater {
                // new release
            } else if update.version == version && update.asset.digest != modsinfo.digest {
                // same version, remote differs
            } else if force {
                // re-download
            } else {
                return None;
            }
        }
        Some(update)
    })();

    modsinfo.last_checked = Some(current_time);
    modsinfo.save(&modsinfo_file);
    result
}

/// simplistic semver-ish compare
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let pa = parse_version(a);
    let pb = parse_version(b);
    pa.cmp(&pb)
}

pub fn parse_version(v: &str) -> (u64, u64, u64, String) {
    let v = v.trim_start_matches('v');
    let (nums, rest) = match v.find(|c: char| !(c.is_ascii_digit() || c == '.')) {
        Some(i) => (&v[..i], &v[i..]),
        None => (v, ""),
    };
    let mut parts = nums.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        rest.to_string(),
    )
}

pub fn download_mods(config: &Config, update: &Update) -> Result<(), String> {
    let _ = std::fs::create_dir_all(&config.temp_dir);
    let archive_path = config.temp_dir.join(&update.asset.name);
    download_file(&update.asset.browser_download_url, &archive_path, 10)?;
    // extract strip=1
    let result = extract(&archive_path, &config.mods_dir, 1);
    let _ = std::fs::remove_file(&archive_path);
    result?;
    Modsinfo {
        tag: Some(update.release.tag_name.clone()),
        digest: update.asset.digest.clone(),
        last_checked: Some(now_unix()),
    }
    .save(&config.modsinfo_file);
    Ok(())
}
