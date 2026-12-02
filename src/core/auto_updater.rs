//! `core.auto_updater`

use super::config::Config;
use super::constants::{REMOTE_REPO, VERSION};
use super::download_mods::{parse_version, version_cmp};
use super::github::{download_file, get_releases_with_asset, AssetMatcher, Update};

/// `check_for_updates` — returns updates sorted ascending chronological
pub fn check_for_updates() -> Vec<Update> {
    let platform_name = if cfg!(windows) { "win" } else { "linux" };
    let re = regex::Regex::new(&format!("^casual-pre-?loader(-{platform_name})?.*\\.zip")).unwrap();
    let mut releases = get_releases_with_asset(REMOTE_REPO, &AssetMatcher::Regex(re), Some(false), Some(false));
    // sort descending by version
    releases.sort_by(|a, b| version_cmp(&b.version, &a.version));
    let current = parse_version(VERSION);
    // updates[major][minor] = latest patch
    let mut updates: Vec<Update> = Vec::new();
    let current_tuple = (current.0, current.1, current.2);
    for update in &releases {
        let v = parse_version(&update.version);
        if (v.0, v.1, v.2) > current_tuple {
            // per (major, minor) keep first (highest patch) since sorted desc
            if !updates.iter().any(|u| {
                let uv = parse_version(&u.version);
                uv.0 == v.0 && uv.1 == v.1
            }) {
                updates.push(update.clone());
            }
        }
    }
    // sort ascending chronological
    updates.sort_by(|a, b| version_cmp(&a.version, &b.version));
    updates
}

pub fn perform_updates(config: &Config, updates: &[Update]) {
    for update in updates {
        let archive_path = config.temp_dir.join("update").join(format!("{}.zip", update.release.tag_name));
        if download_file(&update.asset.browser_download_url, &archive_path, 30).is_err() {
            break;
        }
        // Windows self-update is not supported in this rewrite; extract alongside.
        let _ = super::ziputil::extract(&archive_path, &config.temp_dir.join("update").join("extracted"), 0);
        let _ = std::fs::remove_file(&archive_path);
    }
}
