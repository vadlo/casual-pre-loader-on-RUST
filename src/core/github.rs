//! `core.util.repo.github_api` — minimal GitHub REST client.

use serde_json::Value;

#[derive(Debug, Clone)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    pub digest: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub tag_name: String,
    pub body: Option<String>,
    pub assets: Vec<Asset>,
    pub draft: bool,
    pub prerelease: bool,
}

#[derive(Debug, Clone)]
pub struct Update {
    pub asset: Asset,
    pub release: Release,
    pub version: String,
}

pub fn get_releases(repo: &str, prerelease: Option<bool>, draft: Option<bool>) -> Vec<Release> {
    let url = format!("https://api.github.com/repos/{repo}/releases");
    let body = match http_get(&url) {
        Ok(b) => b,
        Err(_) => return Vec::new(),
    };
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&body) else { return Vec::new() };
    let mut out = Vec::new();
    for r in list {
        let release = Release {
            tag_name: r.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            body: r.get("body").and_then(|v| v.as_str()).map(|s| s.to_string()),
            assets: r
                .get("assets")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .map(|a| Asset {
                            name: a.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            browser_download_url: a.get("browser_download_url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            digest: a.get("digest").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            draft: r.get("draft").and_then(|v| v.as_bool()).unwrap_or(false),
            prerelease: r.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false),
        };
        let keep = match (prerelease, draft) {
            (Some(true), _) if release.prerelease => true,
            (Some(true), _) => false,
            (Some(false), _) => !release.prerelease,
            _ => true,
        };
        let keep = keep && match draft {
            Some(true) => release.draft,
            Some(false) => !release.draft,
            _ => true,
        };
        if keep {
            out.push(release);
        }
    }
    out
}

/// `get_releases_with_asset` — `asset` name or regex
pub fn get_releases_with_asset(repo: &str, asset_matcher: &AssetMatcher, prerelease: Option<bool>, draft: Option<bool>) -> Vec<Update> {
    let mut out = Vec::new();
    for release in get_releases(repo, prerelease, draft) {
        for asset in &release.assets {
            let matches = match asset_matcher {
                AssetMatcher::Name(name) => &asset.name == name,
                AssetMatcher::Regex(re) => re.is_match(&asset.name),
            };
            if matches {
                out.push(Update { asset: asset.clone(), release: release.clone(), version: release.tag_name.clone() });
                break;
            }
        }
    }
    out
}

pub enum AssetMatcher {
    Name(String),
    Regex(regex::Regex),
}

pub fn http_get(url: &str) -> Result<String, String> {
    http_get_bytes(url).map(|b| String::from_utf8_lossy(&b).to_string())
}

pub fn http_get_bytes(url: &str) -> Result<Vec<u8>, String> {
    let resp = ureq::get(url)
        .set("User-Agent", "casual-preloader-rs")
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    resp.into_reader().read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

pub fn download_file(url: &str, path: &std::path::Path, timeout_secs: u64) -> Result<(), String> {
    let tmp = path.with_extension("part");
    if let Some(parent) = tmp.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let resp = ureq::get(url)
        .set("User-Agent", "casual-preloader-rs")
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .call()
        .map_err(|e| format!("Error downloading file\n{url} -> {}\n{e}", path.display()))?;
    let mut buf = Vec::new();
    resp.into_reader().read_to_end(&mut buf).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, &buf).map_err(|e| e.to_string())?;
    super::fsutil::move_path(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

use std::io::Read;
