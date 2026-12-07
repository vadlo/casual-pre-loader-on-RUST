//! `core.settings` + `core.profile`

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::sourcemod::Sourcemods;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub game_path: PathBuf,
    #[serde(default = "default_sourcemod")]
    pub sourcemod: Sourcemods,
    #[serde(default)]
    pub addon_selections: Vec<String>,
    #[serde(default)]
    pub matrix_selections: BTreeMap<String, String>,
    #[serde(default)]
    pub matrix_selections_simple: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub simple_particle_mode: bool,
    #[serde(default = "default_true")]
    pub show_console_on_startup: bool,
    #[serde(default)]
    pub disable_paint_colors: bool,
    #[serde(default = "default_true")]
    pub fix_mdl_paths: bool,
    #[serde(default)]
    pub skip_quickprecache: bool,
    #[serde(default)]
    pub compvm_selections: BTreeMap<String, bool>,
    #[serde(default = "default_true")]
    pub compvm_preload_room: bool,
}

fn default_true() -> bool {
    true
}
fn default_sourcemod() -> Sourcemods {
    Sourcemods::Default
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: String::new(),
            game_path: PathBuf::new(),
            sourcemod: Sourcemods::Default,
            addon_selections: Vec::new(),
            matrix_selections: BTreeMap::new(),
            matrix_selections_simple: BTreeMap::new(),
            simple_particle_mode: true,
            show_console_on_startup: true,
            disable_paint_colors: false,
            fix_mdl_paths: true,
            skip_quickprecache: false,
            compvm_selections: BTreeMap::new(),
            compvm_preload_room: true,
        }
    }
}

impl Profile {
    pub fn new(name: &str, game_path: PathBuf, sourcemod: Sourcemods) -> Profile {
        Profile { name: name.to_string(), game_path, sourcemod, ..Default::default() }
    }
}

impl serde::Serialize for Sourcemods {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}
impl<'de> serde::Deserialize<'de> for Sourcemods {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = Option::<String>::deserialize(d)?;
        Ok(super::sourcemod::get_sourcemod_or_default(s.as_deref()))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub active_profile: Option<String>,
    pub language: String,
    pub details_collapsed: bool,
    pub done_initial_setup: bool,
    pub profiles: BTreeMap<String, Profile>,
    pub skip_launch_options_cleanup_popup: bool,
    pub skip_launch_options_popup: bool,
    pub skipped_update_version: Option<String>,
    pub suppress_update_notifications: bool,
}

impl Settings {
    pub fn load(app_settings_file: &Path) -> Settings {
        if !app_settings_file.is_file() {
            return Settings::default();
        }
        let Ok(content) = std::fs::read_to_string(app_settings_file) else { return Settings::default() };
        let Ok(data) = serde_json::from_str::<Value>(&content) else { return Settings::default() };
        let mut settings = Settings::default();
        // top-level scalars
        if let Some(v) = data.get("language").and_then(|v| v.as_str()) {
            settings.language = v.to_string();
        }
        if let Some(v) = data.get("details_collapsed").and_then(|v| v.as_bool()) {
            settings.details_collapsed = v;
        }
        if let Some(v) = data.get("done_initial_setup").and_then(|v| v.as_bool()) {
            settings.done_initial_setup = v;
        }
        if let Some(v) = data.get("skip_launch_options_cleanup_popup").and_then(|v| v.as_bool()) {
            settings.skip_launch_options_cleanup_popup = v;
        }
        if let Some(v) = data.get("skip_launch_options_popup").and_then(|v| v.as_bool()) {
            settings.skip_launch_options_popup = v;
        }
        if let Some(v) = data.get("suppress_update_notifications").and_then(|v| v.as_bool()) {
            settings.suppress_update_notifications = v;
        }
        if let Some(v) = data.get("skipped_update_version").and_then(|v| v.as_str()) {
            settings.skipped_update_version = Some(v.to_string());
        }
        // active profile name
        let mut active_name = data
            .get("active_profile")
            .or_else(|| data.get("active_profile_id"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        if let Some(profiles_val) = data.get("profiles") {
            if let Some(map) = profiles_val.as_object() {
                for (name, p) in map {
                    if let Some(mut profile) = parse_profile(p) {
                        profile.name = name.clone();
                        settings.profiles.insert(name.clone(), profile);
                    }
                }
            } else if let Some(list) = profiles_val.as_array() {
                // migrate list -> mapping
                for p in list {
                    if let Some(mut profile) = parse_profile(p) {
                        let name = unique_profile_name(&profile.name, &settings.profiles);
                        // if active_profile references id, remap
                        if let Some(id) = p.get("id").and_then(|v| v.as_str()) {
                            if active_name.as_deref() == Some(id) {
                                active_name = Some(name.clone());
                            }
                        } else if let Some(id) = p.get("id").and_then(|v| v.as_i64()) {
                            if active_name.as_deref() == Some(id.to_string().as_str()) {
                                active_name = Some(name.clone());
                            }
                        }
                        profile.name = name.clone();
                        settings.profiles.insert(name, profile);
                    }
                }
                if !settings.profiles.is_empty() {
                    settings.done_initial_setup = true;
                }
            }
        } else if data.get("tf_directory").is_some() {
            // migrate old flat format
            if let Some(v) = data.get("skip_launch_options_popup").and_then(|v| v.as_bool()) {
                settings.skip_launch_options_popup = v;
            }
            if let Some(v) = data.get("suppress_update_notifications").and_then(|v| v.as_bool()) {
                settings.suppress_update_notifications = v;
            }
            let tf_dir = data.get("tf_directory").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let profile = Profile {
                name: "TF2".to_string(),
                game_path: PathBuf::from(tf_dir),
                sourcemod: Sourcemods::Tf2,
                addon_selections: data.get("addon_selections").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
                matrix_selections: data.get("matrix_selections").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
                matrix_selections_simple: data.get("matrix_selections_simple").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
                simple_particle_mode: data.get("simple_particle_mode").and_then(|v| v.as_bool()).unwrap_or(true),
                show_console_on_startup: data.get("show_console_on_startup").and_then(|v| v.as_bool()).unwrap_or(true),
                disable_paint_colors: data.get("disable_paint_colors").and_then(|v| v.as_bool()).unwrap_or(false),
                ..Default::default()
            };
            settings.profiles.insert("TF2".to_string(), profile);
            if let Some(gold) = data.get("goldrush_directory").and_then(|v| v.as_str()) {
                settings.profiles.insert(
                    "Gold Rush".to_string(),
                    Profile::new("Gold Rush", PathBuf::from(gold), Sourcemods::Tf2gr),
                );
            }
            active_name = Some("TF2".to_string());
        }

        if settings.profiles.is_empty() {
            settings.active_profile = None;
            settings.done_initial_setup = false;
        } else {
            settings.active_profile = match active_name {
                Some(name) if settings.profiles.contains_key(&name) => Some(name),
                _ => settings.profiles.keys().next().cloned(),
            };
        }
        settings
    }

    pub fn save(&self, app_settings_file: &Path) -> std::io::Result<()> {
        let mut profiles_json = serde_json::Map::new();
        for (name, profile) in &self.profiles {
            let mut pj = serde_json::to_value(profile).unwrap_or(Value::Null);
            // only save sourcemod name; delete 'name'
            if let Some(obj) = pj.as_object_mut() {
                obj.insert("sourcemod".to_string(), Value::String(profile.sourcemod.name().to_string()));
                obj.remove("name");
            }
            profiles_json.insert(name.clone(), pj);
        }
        let data = serde_json::json!({
            "active_profile": self.active_profile,
            "details_collapsed": self.details_collapsed,
            "language": self.language,
            "done_initial_setup": self.done_initial_setup,
            "profiles": profiles_json,
            "skip_launch_options_cleanup_popup": self.skip_launch_options_cleanup_popup,
            "skip_launch_options_popup": self.skip_launch_options_popup,
            "skipped_update_version": self.skipped_update_version,
            "suppress_update_notifications": self.suppress_update_notifications,
        });
        if let Some(parent) = app_settings_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(app_settings_file, serde_json::to_string_pretty(&data)?)?;
        Ok(())
    }

    pub fn active(&self) -> Option<&Profile> {
        self.active_profile.as_ref().and_then(|n| self.profiles.get(n))
    }
    pub fn active_mut(&mut self) -> Option<&mut Profile> {
        let name = self.active_profile.clone()?;
        self.profiles.get_mut(&name)
    }

    pub fn create_profile(&mut self, name: &str, game_path: PathBuf, sourcemod: Sourcemods, activate: bool) -> String {
        let name = unique_profile_name(name, &self.profiles);
        let profile = Profile::new(&name, game_path, sourcemod);
        self.profiles.insert(name.clone(), profile);
        if activate {
            self.active_profile = Some(name.clone());
        }
        name
    }

    pub fn delete_profile(&mut self, name: &str) {
        if !self.profiles.contains_key(name) {
            return;
        }
        let names: Vec<String> = self.profiles.keys().cloned().collect();
        let i = names.iter().position(|n| n == name).unwrap();
        self.profiles.remove(name);
        if self.active_profile.as_deref() == Some(name) {
            if i != 0 {
                self.active_profile = self.profiles.keys().nth(i - 1).cloned();
            } else if !self.profiles.is_empty() {
                self.active_profile = self.profiles.keys().next().cloned();
            } else {
                self.active_profile = None;
            }
        }
    }

    pub fn should_show_update_dialog(&self, version: &str) -> bool {
        !(self.suppress_update_notifications || self.skipped_update_version.as_deref() == Some(version))
    }
}

pub fn unique_profile_name(name: &str, profiles: &BTreeMap<String, Profile>) -> String {
    let mut name = name.to_string();
    while profiles.contains_key(&name) {
        name.push('_');
    }
    name
}

fn parse_profile(v: &Value) -> Option<Profile> {
    let obj = v.as_object()?;
    let name = obj.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let game_path = obj.get("game_path").and_then(|v| v.as_str()).map(PathBuf::from).unwrap_or_default();
    let sourcemod = obj
        .get("sourcemod")
        .or_else(|| obj.get("game_target"))
        .and_then(|v| v.as_str())
        .map(|s| super::sourcemod::get_sourcemod_or_default(Some(s)))
        .unwrap_or(Sourcemods::Default);
    let mut profile = Profile::new(&name, game_path, sourcemod);
    if let Some(v) = obj.get("addon_selections").and_then(|v| serde_json::from_value(v.clone()).ok()) {
        profile.addon_selections = v;
    }
    if let Some(v) = obj.get("matrix_selections").and_then(|v| serde_json::from_value(v.clone()).ok()) {
        profile.matrix_selections = v;
    }
    if let Some(v) = obj.get("matrix_selections_simple").and_then(|v| serde_json::from_value(v.clone()).ok()) {
        profile.matrix_selections_simple = v;
    }
    if let Some(v) = obj.get("simple_particle_mode").and_then(|v| v.as_bool()) {
        profile.simple_particle_mode = v;
    }
    if let Some(v) = obj.get("show_console_on_startup").and_then(|v| v.as_bool()) {
        profile.show_console_on_startup = v;
    }
    if let Some(v) = obj.get("disable_paint_colors").and_then(|v| v.as_bool()) {
        profile.disable_paint_colors = v;
    }
    if let Some(v) = obj.get("fix_mdl_paths").and_then(|v| v.as_bool()) {
        profile.fix_mdl_paths = v;
    }
    if let Some(v) = obj.get("skip_quickprecache").and_then(|v| v.as_bool()) {
        profile.skip_quickprecache = v;
    }
    if let Some(v) = obj.get("compvm_selections").and_then(|v| serde_json::from_value(v.clone()).ok()) {
        profile.compvm_selections = v;
    }
    if let Some(v) = obj.get("compvm_preload_room").and_then(|v| v.as_bool()) {
        profile.compvm_preload_room = v;
    }
    Some(profile)
}

// ---------------- AddonMetadata ----------------

pub type AddonMetadata = serde_json::Map<String, Value>;

pub fn load_addon_metadata(addon_metadata_file: &Path) -> AddonMetadata {
    if !addon_metadata_file.is_file() {
        return serde_json::Map::new();
    }
    let Ok(content) = std::fs::read_to_string(addon_metadata_file) else { return serde_json::Map::new() };
    if content.is_empty() {
        return serde_json::Map::new();
    }
    let Ok(Value::Object(mut map)) = serde_json::from_str::<Value>(&content) else { return serde_json::Map::new() };
    // remove redundant nesting
    if let Some(Value::Object(inner)) = map.remove("addon_metadata") {
        return inner;
    }
    map
}

pub fn save_addon_metadata(addon_metadata_file: &Path, metadata: &AddonMetadata) -> std::io::Result<()> {
    if let Some(parent) = addon_metadata_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(addon_metadata_file, serde_json::to_string_pretty(metadata)?)?;
    Ok(())
}
