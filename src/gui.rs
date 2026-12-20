//! egui GUI reimplementation of `gui/*`.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui;

use crate::core::addons::{AddonInfo, AddonService};
use crate::core::config::Config;
use crate::core::conflicts::{detect_addon_overwrites, scan_for_legacy_conflicts};
use crate::core::constants::*;
use crate::core::i18n;
use crate::core::install::{InstallOptions, InstallService};
use crate::core::lasertrail;
use crate::core::particle_splits::migrate_old_particle_files;
use crate::core::particles::{calculate_particle_availability, expand_group_selections, prune_selections};
use crate::core::pcf_path_walk::{apply_particle_selections, get_mod_particles};
use crate::core::settings::{self, AddonMetadata, Profile, Settings};
use crate::core::sourcemod::{get_sourcemod, get_sourcemod_or_default, validate_game_directory, Sourcemods};
use crate::core::text::bullet_list;

// ---- theme (gui.theme) ----
pub mod theme {
    use eframe::egui::Color32;
    pub const PRIMARY: Color32 = Color32::from_rgb(0x9b, 0x7b, 0xc9);
    pub const PRIMARY_LIGHT: Color32 = Color32::from_rgb(0xb9, 0x9b, 0xdf);
    pub const BG_DEFAULT: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x1f);
    pub const FG_DEFAULT: Color32 = Color32::from_rgb(0xe4, 0xe2, 0xe8);
    pub const FG_MUTED: Color32 = Color32::from_rgb(0x9e, 0x9b, 0xa3);
    pub const FG_LIGHTER: Color32 = Color32::from_rgb(0x76, 0x74, 0x7c);
    pub const FG_LIGHTEST: Color32 = Color32::from_rgb(0x5a, 0x58, 0x5f);
    pub const CODE_BG: Color32 = Color32::from_rgb(0x2d, 0x2b, 0x32);
    pub const KBD_BG: Color32 = Color32::from_rgb(0x45, 0x43, 0x4a);
    pub const WARNING: Color32 = Color32::from_rgb(0xd9, 0xa6, 0x5c);
    pub const DANGER: Color32 = Color32::from_rgb(0xc9, 0x53, 0x4a);
    pub const SUCCESS: Color32 = Color32::from_rgb(0x4c, 0xaf, 0x50);
    pub const FONT_SIZE_SMALL: f32 = 11.0;
    pub const FONT_SIZE_NORMAL: f32 = 14.0;
    pub const FONT_SIZE_HEADER: f32 = 18.0;
}

use theme::*;

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Particles,
    Addons,
    CompVM,
    LaserTrail,
    Settings,
}

#[derive(Clone)]
struct ConfirmDialog {
    title: String,
    message: String,
    action: ConfirmAction,
}

#[derive(Clone)]
enum ConfirmAction {
    DeselectAllParticles,
    DeselectAllAddons,
    DeleteParticles(String),
    DeleteAddons(Vec<String>),
    DeleteProfile(String),
    NoAddonsSelected,
    Restore,
    UninstallCompVm,
    ResetLaserTrail,
    UninstallLaserTrail,
    Unchecked, // generic
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompVmOutcome {
    Generated,
    Uninstalled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LaserOutcome {
    Applied(usize),
    Reset,
    Uninstalled,
}

enum Message {
    Progress(i32, String),
    Finished,
    Error(String),
    Success(String, bool /*is_uninstall*/),
    CompVmDone(Result<CompVmOutcome, String>),
    LaserDone(Result<LaserOutcome, String>),
}

pub struct App {
    config: Config,
    settings: Settings,
    addon_metadata: AddonMetadata,
    page: Page,

    // addon state
    addon_groups: BTreeMap<String, Vec<AddonInfo>>,
    addon_search: String,
    selected_addon: Option<String>,
    selected_addons: HashSet<String>,
    load_order: Vec<String>, // display order; top = highest priority
    addon_contents: BTreeMap<String, Vec<String>>,
    addon_name_mapping: BTreeMap<String, String>, // display name -> folder
    details_collapsed: bool,

    // particle state
    mod_particles: HashMap<String, Vec<String>>,
    all_particles: Vec<String>,
    simple_particle_mode: bool,
    // selections per (mode)
    matrix_selections: BTreeMap<String, String>,
    matrix_selections_simple: BTreeMap<String, String>,

    // profiles
    show_first_time_setup: bool,
    ftf_tf_path: String,
    ftf_validation: String,
    ftf_import_path: Option<PathBuf>,

    // profile dialog
    show_profile_dialog: bool,
    profile_dialog_name: String,
    profile_dialog_path: String,
    profile_dialog_sourcemod: String,
    profile_dialog_editing: Option<String>,

    // mod.json editor
    show_modjson_editor: bool,
    modjson_addon: Option<String>,
    modjson_name: String,
    modjson_type: String,
    modjson_version: String,
    modjson_description: String,
    modjson_gamebanana: String,
    modjson_color: String,
    modjson_contents: Vec<String>,

    // export vpk dialog
    show_export_dialog: bool,
    export_name: String,
    export_addon: Option<String>,

    // confirm
    confirm: Option<ConfirmDialog>,

    // progress
    processing: bool,
    progress: i32,
    progress_message: String,
    progress_title: String,
    cancel_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress_rx: Option<Receiver<Message>>,

    // message popup
    message_popup: Option<(String, String)>,

    // drag overlay
    drag_over: bool,

    tf_path: PathBuf,
    sourcemod: Sourcemods,

    rescan_done: bool,
    app_title: String,
    mod_urls: HashMap<String, String>,
    show_update_dialog: bool,
    update_info: Vec<crate::core::github::Update>,

    // splash
    splash_started: std::time::Instant,

    // particle selections staging for install
    pending_selections: BTreeMap<String, String>,

    // CompVM tab
    compvm_class: usize,
    compvm_selections: BTreeMap<String, bool>,
    compvm_preload_room: bool,
    compvm_guide: Option<String>,
    compvm_auto_install: bool,
    compvm_textures: HashMap<String, egui::TextureHandle>,

    // Laser Trail tab
    laser_state: Option<lasertrail::State>,
    laser_error: Option<String>,
    laser_scale: f32,
    laser_lifetime: f32,
    laser_rate: f32,
    laser_alpha: f32,
    laser_color: [u8; 3],
    laser_prediction: bool,
    laser_prediction_applied: bool,
    laser_marker: bool,
    laser_marker_applied: bool,
    laser_ball_scale: f32,
    laser_ball_color: [u8; 3],
    laser_ball_scale_applied: f32,
    laser_ball_color_applied: [u8; 3],
    laser_auto_install: bool,
    laser_status: String,
}

impl App {
    fn new(config: Config) -> App {
        let mut settings = Settings::load(&config.app_settings_file);
        let language = i18n::Language::from_code(&settings.language);
        language.set();
        if settings.language.trim().is_empty() {
            settings.language = language.code().to_string();
        }
        let addon_metadata = settings::load_addon_metadata(&config.addon_metadata_file);
        let simple = settings.active().map(|p| p.simple_particle_mode).unwrap_or(true);
        let matrix_selections = settings.active().map(|p| p.matrix_selections.clone()).unwrap_or_default();
        let matrix_selections_simple = settings.active().map(|p| p.matrix_selections_simple.clone()).unwrap_or_default();
        let tf_path = settings.active().map(|p| p.game_path.clone()).unwrap_or_default();
        let sourcemod = settings.active().map(|p| p.sourcemod).unwrap_or(Sourcemods::Default);
        let details_collapsed = settings.details_collapsed;
        let mut compvm_selections = settings.active().map(|p| p.compvm_selections.clone()).unwrap_or_default();
        if compvm_selections.is_empty() {
            compvm_selections = crate::core::compvm_data::default_selections();
        }
        let compvm_preload_room = settings.active().map(|p| p.compvm_preload_room).unwrap_or(true);

        let mut laser_state = None;
        let mut laser_error = None;
        let mut laser_lifetime = 2.4;
        let mut laser_rate = 32.0;
        let mut laser_color = [150u8, 60, 255];
        match lasertrail::load_state_from_addon(&config.addons_dir) {
            Ok(state) if !state.layers.is_empty() => {
                laser_lifetime = state.lifetime_max;
                laser_rate = state.rate;
                laser_color = state.base_color;
                laser_state = Some(state);
            }
            Ok(_) => {
                laser_error = Some(
                    "No laser_* particle systems were found in the bundled rockettrail.pcf."
                        .to_string(),
                );
            }
            Err(error) => laser_error = Some(error),
        }
        let laser_status = if laser_error.is_some() {
            String::new()
        } else {
            i18n::tr("Bundled laser trail loaded. Move a slider, then Apply.").to_string()
        };
        let prediction = lasertrail::read_prediction_settings(&config.addons_dir);
        let mod_urls = load_mod_urls(&config);

        App {
            config,
            settings,
            addon_metadata,
            page: Page::Particles,
            addon_groups: BTreeMap::new(),
            addon_search: String::new(),
            selected_addon: None,
            selected_addons: HashSet::new(),
            load_order: Vec::new(),
            addon_contents: BTreeMap::new(),
            addon_name_mapping: BTreeMap::new(),
            details_collapsed,
            mod_particles: HashMap::new(),
            all_particles: Vec::new(),
            simple_particle_mode: simple,
            matrix_selections,
            matrix_selections_simple,
            show_first_time_setup: false,
            ftf_tf_path: String::new(),
            ftf_validation: String::new(),
            ftf_import_path: None,
            show_profile_dialog: false,
            profile_dialog_name: String::new(),
            profile_dialog_path: String::new(),
            profile_dialog_sourcemod: i18n::tr("Team Fortress 2").to_string(),
            profile_dialog_editing: None,
            show_modjson_editor: false,
            modjson_addon: None,
            modjson_name: String::new(),
            modjson_type: i18n::tr("Misc").to_string(),
            modjson_version: String::new(),
            modjson_description: String::new(),
            modjson_gamebanana: String::new(),
            modjson_color: String::new(),
            modjson_contents: Vec::new(),
            show_export_dialog: false,
            export_name: String::new(),
            export_addon: None,
            confirm: None,
            processing: false,
            progress: 0,
            progress_message: String::new(),
            progress_title: String::new(),
            cancel_flag: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            progress_rx: None,
            message_popup: None,
            drag_over: false,
            tf_path,
            sourcemod,
            rescan_done: false,
            app_title: i18n::tr("cukei's casual pre-loader :)").to_string(),
            mod_urls,
            show_update_dialog: false,
            update_info: Vec::new(),
            splash_started: std::time::Instant::now(),
            pending_selections: BTreeMap::new(),
            compvm_class: 0,
            compvm_selections,
            compvm_preload_room,
            compvm_guide: None,
            compvm_auto_install: true,
            compvm_textures: HashMap::new(),
            laser_scale: laser_state
                .as_ref()
                .map(|state| state.widest_radius.max(1e-4))
                .unwrap_or(1.0),
            laser_lifetime,
            laser_rate,
            laser_alpha: laser_state
                .as_ref()
                .map(|state| state.core_alpha.clamp(0.0, 1.0))
                .unwrap_or(1.0),
            laser_color,
            laser_state,
            laser_error,
            laser_prediction: prediction.impact,
            laser_prediction_applied: prediction.impact,
            laser_marker: prediction.marker,
            laser_marker_applied: prediction.marker,
            laser_ball_scale: prediction.ball_scale,
            laser_ball_color: prediction.ball_color,
            laser_ball_scale_applied: prediction.ball_scale,
            laser_ball_color_applied: prediction.ball_color,
            laser_auto_install: true,
            laser_status,
        }
    }

    fn save_settings(&self) {
        let _ = self.settings.save(&self.config.app_settings_file);
    }

    fn set_language(&mut self, language: i18n::Language) {
        language.set();
        self.settings.language = language.code().to_string();
        self.save_settings();
    }

    fn save_addon_metadata(&self) {
        let _ = settings::save_addon_metadata(&self.config.addon_metadata_file, &self.addon_metadata);
    }

    fn save_compvm_settings(&mut self) {
        let selections = self.compvm_selections.clone();
        let preload_room = self.compvm_preload_room;
        if let Some(profile) = self.active_profile_mut() {
            profile.compvm_selections = selections;
            profile.compvm_preload_room = preload_room;
        }
        self.save_settings();
    }

    fn active_profile_mut(&mut self) -> Option<&mut Profile> {
        self.settings.active_mut()
    }

    // ---------- data loading ----------

    fn rescan_addons(&mut self) {
        let service = AddonService::new(&self.config);
        let mut metadata = self.addon_metadata.clone();
        service.scan_addon_contents(&mut metadata);
        self.addon_metadata = metadata;
        self.save_addon_metadata();
    }

    fn load_addons(&mut self) {
        self.rescan_addons();
        let mut service = AddonService::new(&self.config);
        self.addon_groups = service.get_addons_grouped();
        // rebuild contents mapping for conflicts
        self.addon_contents.clear();
        self.addon_name_mapping.clear();
        for (name, info) in &service.addons_cache {
            // folder name -> files
            let files = self
                .addon_metadata
                .get(&info.file_path)
                .and_then(|m| m.get("files"))
                .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
                .unwrap_or_default();
            self.addon_contents.insert(info.file_path.clone(), files);
            self.addon_name_mapping.insert(name.clone(), info.file_path.clone());
        }
        // also contents keyed by folder name
        for (folder, _) in &self.addon_contents {
            if !self.addon_name_mapping.values().any(|v| v == folder) {
                // keep
            }
        }
        self.apply_saved_addon_selections();
        self.update_load_order_display();
    }

    fn apply_saved_addon_selections(&mut self) {
        let saved: Vec<String> = self.settings.active().map(|p| p.addon_selections.clone()).unwrap_or_default();
        let all_addon_names: HashSet<String> = self.addon_groups.values().flatten().map(|a| a.addon_name.clone()).collect();
        let mut valid_selections: Vec<String> = Vec::new();
        for name in &saved {
            if all_addon_names.contains(name) {
                valid_selections.push(name.clone());
            }
        }
        // The saved list is in install order (last installed wins). The list shown in
        // the UI is the reverse: highest priority on top. Restoring it the other way
        // around flipped the load order on every launch.
        self.load_order = valid_selections.iter().rev().cloned().collect();
        if saved.len() != valid_selections.len() {
            if let Some(p) = self.active_profile_mut() {
                p.addon_selections = valid_selections;
            }
            self.save_settings();
        }
        // update addon selections from load order
        self.set_addon_selections_from_load_order();
    }

    fn set_addon_selections_from_load_order(&mut self) {
        // `get_load_order` reverses display; top item installed last & wins
        let order = self.get_load_order();
        if let Some(p) = self.active_profile_mut() {
            p.addon_selections = order.clone();
        }
        self.save_settings();
    }

    fn get_load_order(&self) -> Vec<String> {
        // display order top->bottom; reversed for install
        self.load_order.iter().rev().cloned().collect()
    }

    fn update_matrix(&mut self) {
        let (mod_particles, all_particles) = get_mod_particles(&self.config);
        self.mod_particles = mod_particles;
        self.all_particles = all_particles;
    }

    fn update_load_order_display(&mut self) {}

    fn selected_particles_map(&self) -> BTreeMap<String, String> {
        if self.simple_particle_mode {
            self.matrix_selections_simple.clone()
        } else {
            self.matrix_selections.clone()
        }
    }

    fn current_mod_particles_cache(&self) -> HashMap<String, Vec<String>> {
        self.mod_particles.clone()
    }

    // ---------- install ----------

    fn start_install(&mut self) {
        let selected_addons = self.get_selected_addons_for_install();
        if selected_addons.is_empty() {
            self.confirm = Some(ConfirmDialog {
                title: i18n::tr("No Addons Selected").to_string(),
                message: i18n::tr("No addons selected. Continue?").to_string(),
                action: ConfirmAction::NoAddonsSelected,
            });
            return;
        }
        self.do_install(selected_addons);
    }

    fn get_selected_addons_for_install(&self) -> Vec<String> {
        self.get_load_order()
            .into_iter()
            .filter_map(|name| self.addon_name_mapping.get(&name).cloned().or(Some(name)))
            .collect()
    }

    fn do_install(&mut self, selected_addons: Vec<String>) {
        let tf_path = match crate::core::sourcemod::diagnose_game_directory(Some(&self.tf_path)) {
            Ok(p) => p,
            Err(reason) => {
                self.message_popup = Some((i18n::tr("Invalid target directory!").to_string(), i18n::trf(
                    "No game directory configured! Set it in Settings.\n\n{reason}\n\nChecked path: {checked_path}",
                    &[
                        ("reason", reason.to_string()),
                        ("checked_path", self.tf_path.display().to_string()),
                    ],
                )));
                return;
            }
        };
        self.tf_path = tf_path.clone();
        self.set_addon_selections_from_load_order();

        // compute particle selections
        let raw = self.selected_particles_map();
        let cache = self.current_mod_particles_cache();
        let selections = expand_group_selections(&raw, &cache, self.simple_particle_mode);
        // convert to HashMap
        let selections_map: HashMap<String, String> = selections.into_iter().collect();

        self.processing = true;
        self.progress = 0;
        self.progress_message = String::new();
        let profile_name = self.settings.active().map(|p| p.name.clone()).unwrap_or_else(|| i18n::tr("game"));
        self.progress_title = i18n::trf("Installing to {name}...", &[("name", profile_name)]);
        self.cancel_flag.store(false, std::sync::atomic::Ordering::SeqCst);

        let (tx, rx) = channel::<Message>();
        self.progress_rx = Some(rx);

        let config = self.config.clone();
        let cancel = self.cancel_flag.clone();
        let opts = InstallOptions {
            disable_paint_colors: self.settings.active().map(|p| p.disable_paint_colors).unwrap_or(false),
            show_console_on_startup: self.settings.active().map(|p| p.show_console_on_startup).unwrap_or(true),
            fix_mdl_paths: self.settings.active().map(|p| p.fix_mdl_paths).unwrap_or(true),
            skip_quickprecache: self.settings.active().map(|p| p.skip_quickprecache).unwrap_or(false),
            sourcemod: self.sourcemod,
        };
        let tx2 = tx.clone();

        let service_cancel = cancel.clone();
        self.cancel_flag = service_cancel.clone();

        std::thread::spawn(move || {
            let service = InstallService {
                config,
                cancel_requested: service_cancel.clone(),
            };
            let tx_progress = tx2.clone();
            let cb: crate::core::install::ProgressCallback = Box::new(move |pct, msg| {
                let _ = tx_progress.send(Message::Progress(pct, msg.to_string()));
            });
            service_cancel.store(false, std::sync::atomic::Ordering::SeqCst);

            let result = service.install(&tf_path, &selected_addons, Some(cb), Some(&selections_map), &opts);
            match result {
                Ok(()) => {
                    let _ = tx2.send(Message::Success(i18n::tr("Mods installed successfully!").to_string(), false));
                }
                Err(e) => {
                    let was_cancelled = e.to_lowercase().contains("cancelled by user");
                    // attempt cleanup
                    let cleanup = service.uninstall(&tf_path, None, opts.sourcemod);
                    if was_cancelled {
                        let _ = tx2.send(Message::Finished);
                    } else {
                        match cleanup {
                            Ok(()) => {
                                let _ = tx2.send(Message::Error(i18n::trf(
                                    "Installation failed: {e}\n\nFiles have been restored to default state.",
                                    &[("e", e.to_string())],
                                )));
                            }
                            Err(ce) => {
                                let _ = tx2.send(Message::Error(i18n::trf(
                                    "Installation failed and cleanup also failed.\n\nOriginal error: {e}\nCleanup error: {ce}\n\nPlease verify your game files through Steam:\nLibrary > Right-click Team Fortress 2 > Properties > Installed Files > Verify integrity of game files",
                                    &[("e", e.to_string()), ("ce", ce.to_string())],
                                )));
                            }
                        }
                    }
                }
            }
            let _ = tx2.send(Message::Finished);
        });
    }

    fn start_compvm_install(&mut self) {
        let any_selected = crate::core::compvm_data::all_options()
            .any(|option| option.enabled && self.compvm_selections.get(option.key).copied().unwrap_or(false));
        if !any_selected {
            self.message_popup = Some((
                i18n::tr("No Viewmodels Selected").to_string(),
                i18n::tr("Select at least one option on the CompVM tab before installing.").to_string(),
            ));
            return;
        }
        let tf_path = match crate::core::sourcemod::diagnose_game_directory(Some(&self.tf_path)) {
            Ok(path) => path,
            Err(reason) => {
                self.message_popup = Some((
                    i18n::tr("Invalid target directory!").to_string(),
                    i18n::trf(
                        "No game directory configured! Set it in Settings.\n\n{reason}\n\nChecked path: {checked_path}",
                        &[
                            ("reason", reason.to_string()),
                            ("checked_path", self.tf_path.display().to_string()),
                        ],
                    ),
                ));
                return;
            }
        };
        self.tf_path = tf_path.clone();
        self.save_compvm_settings();

        let config = self.config.clone();
        let selections = self.compvm_selections.clone();
        let install_preload = self.compvm_preload_room;
        let (tx, rx) = channel::<Message>();
        self.progress_rx = Some(rx);
        self.processing = true;
        self.progress = 0;
        self.progress_title = i18n::tr("Generating competitive viewmodels...").to_string();
        self.progress_message = i18n::tr("Preparing animations...").to_string();

        std::thread::spawn(move || {
            let tx_progress = tx.clone();
            let mut callback = move |pct: i32, msg: &str| {
                let _ = tx_progress.send(Message::Progress(pct, msg.to_string()));
            };
            let result = crate::core::compvm::install_models(
                &config,
                &tf_path,
                &selections,
                install_preload,
                &mut callback,
            );
            let _ = tx.send(Message::CompVmDone(result.map(|_| CompVmOutcome::Generated)));
        });
    }

    fn start_compvm_uninstall(&mut self) {
        let tf_path = match crate::core::sourcemod::diagnose_game_directory(Some(&self.tf_path)) {
            Ok(path) => path,
            Err(reason) => {
                self.message_popup = Some((
                    i18n::tr("Invalid target directory!").to_string(),
                    i18n::trf("Could not locate the game directory: {reason}", &[("reason", reason.to_string())]),
                ));
                return;
            }
        };
        self.tf_path = tf_path.clone();
        let config = self.config.clone();
        // Uninstalling always cleans up the preload map, even if the user has
        // since disabled the option.
        let remove_preload = true;
        let (tx, rx) = channel::<Message>();
        self.progress_rx = Some(rx);
        self.processing = true;
        self.progress = 0;
        self.progress_title = i18n::tr("Removing competitive viewmodels...").to_string();
        self.progress_message = i18n::tr("Removing addon...").to_string();

        std::thread::spawn(move || {
            let _ = tx.send(Message::Progress(30, i18n::tr("Removing preload map...").to_string()));
            let result = crate::core::compvm::uninstall(&config, &tf_path, remove_preload);
            let _ = tx.send(Message::CompVmDone(result.map(|_| CompVmOutcome::Uninstalled)));
        });
    }

    // ---------- laser trail ----------

    fn reload_laser_state(&mut self) {
        match lasertrail::load_state_from_addon(&self.config.addons_dir) {
            Ok(state) if !state.layers.is_empty() => {
                self.laser_lifetime = state.lifetime_max;
                self.laser_rate = state.rate;
                self.laser_color = state.base_color;
                self.laser_scale = if state.widest_radius.is_finite() && state.widest_radius > 1e-4 {
                    state.widest_radius
                } else {
                    1.0
                };
                self.laser_alpha = if state.core_alpha.is_finite() {
                    state.core_alpha.clamp(0.0, 1.0)
                } else {
                    1.0
                };
                self.laser_state = Some(state);
                self.laser_error = None;
                let prediction = lasertrail::read_prediction_settings(&self.config.addons_dir);
                self.laser_prediction = prediction.impact;
                self.laser_prediction_applied = prediction.impact;
                self.laser_marker = prediction.marker;
                self.laser_marker_applied = prediction.marker;
                self.laser_ball_scale = prediction.ball_scale;
                self.laser_ball_scale_applied = prediction.ball_scale;
                self.laser_ball_color = prediction.ball_color;
                self.laser_ball_color_applied = prediction.ball_color;
            }
            Ok(_) => {
                self.laser_state = None;
                self.laser_error = Some(
                    i18n::tr("No laser_* particle systems were found in rockettrail.pcf.").to_string(),
                );
            }
            Err(error) => {
                self.laser_state = None;
                self.laser_error = Some(error);
            }
        }
    }

    fn laser_edit(&self) -> Option<lasertrail::Edit> {
        let state = self.laser_state.as_ref()?;
        let current_widest = if state.widest_radius.is_finite() && state.widest_radius > 1e-4 {
            state.widest_radius
        } else {
            1.0
        };
        let target_widest = if self.laser_scale.is_finite() {
            self.laser_scale.max(1e-4)
        } else {
            current_widest
        };
        let target_alpha = if self.laser_alpha.is_finite() {
            self.laser_alpha.clamp(0.0, 1.0)
        } else {
            state.core_alpha.clamp(0.0, 1.0)
        };
        // `apply_edits` scales radii / alpha relative to the currently saved
        // PCF. The sliders themselves show absolute currently applied values,
        // so convert target value -> relative adjustment here.
        let alpha_scale = if state.core_alpha > 1e-4 {
            target_alpha / state.core_alpha
        } else {
            1.0
        };
        Some(lasertrail::Edit {
            scale: target_widest / current_widest,
            lifetime_max: self.laser_lifetime,
            rate: self.laser_rate,
            alpha_scale,
            color: self.laser_color,
            change_scale: (self.laser_scale - state.widest_radius).abs() > 1e-4,
            change_lifetime: (self.laser_lifetime - state.lifetime_max).abs() > 1e-4,
            change_rate: (self.laser_rate - state.rate).abs() > 1e-4,
            change_alpha: (self.laser_alpha - state.core_alpha).abs() > 1e-4,
            change_color: self.laser_color != state.base_color,
        })
    }

    fn start_laser_apply(&mut self) {
        if self.processing {
            return;
        }
        let Some(edit) = self.laser_edit() else {
            self.laser_status = i18n::tr("Laser trail files are not loaded.").to_string();
            return;
        };
        let prediction = lasertrail::PredictionOptions {
            impact: self.laser_prediction,
            marker: self.laser_marker,
            ball_scale: self.laser_ball_scale,
            ball_color: self.laser_ball_color,
        };
        let prediction_dirty = self.laser_prediction != self.laser_prediction_applied
            || self.laser_marker != self.laser_marker_applied
            || (self.laser_prediction
                && ((self.laser_ball_scale - self.laser_ball_scale_applied).abs() > 1e-4
                    || self.laser_ball_color != self.laser_ball_color_applied));
        if edit.is_empty() && !prediction_dirty {
            self.laser_status = i18n::tr("No changes — move a slider first.").to_string();
            return;
        }
        let config = self.config.clone();
        let (tx, rx) = channel::<Message>();
        self.progress_rx = Some(rx);
        self.processing = true;
        self.progress = 0;
        self.progress_title = i18n::tr("Applying laser trail...").to_string();
        self.progress_message = i18n::tr("Writing particle files...").to_string();
        std::thread::spawn(move || {
            let _ = tx.send(Message::Progress(40, i18n::tr("Writing particle files...").to_string()));
            let result = lasertrail::apply_edits_with_options(&config.addons_dir, &edit, Some(&prediction))
                .map(|report| LaserOutcome::Applied(report.layers));
            let _ = tx.send(Message::LaserDone(result));
        });
    }

    fn start_laser_reset(&mut self) {
        if self.processing {
            return;
        }
        let config = self.config.clone();
        let (tx, rx) = channel::<Message>();
        self.progress_rx = Some(rx);
        self.processing = true;
        self.progress = 0;
        self.progress_title = i18n::tr("Restoring laser trail...").to_string();
        self.progress_message = i18n::tr("Restoring the original particle files...").to_string();
        std::thread::spawn(move || {
            let result = lasertrail::reset_to_original(&config.addons_dir)
                .map(|_| LaserOutcome::Reset);
            let _ = tx.send(Message::LaserDone(result));
        });
    }

    fn start_laser_uninstall(&mut self) {
        if self.processing {
            return;
        }
        let config = self.config.clone();
        let (tx, rx) = channel::<Message>();
        self.progress_rx = Some(rx);
        self.processing = true;
        self.progress = 0;
        self.progress_title = i18n::tr("Removing laser trail...").to_string();
        self.progress_message = i18n::tr("Removing the generated addon...").to_string();
        std::thread::spawn(move || {
            let result = lasertrail::remove_addon(&config.addons_dir)
                .map(|_| LaserOutcome::Uninstalled);
            let _ = tx.send(Message::LaserDone(result));
        });
    }

    fn register_laser_addon(&mut self) {
        self.load_addons();
        let display = self
            .addon_name_mapping
            .iter()
            .find(|(_, folder)| folder.as_str() == lasertrail::ADDON_FOLDER)
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| lasertrail::ADDON_NAME.to_string());
        self.load_order
            .retain(|name| name != &display && name != lasertrail::ADDON_FOLDER);
        self.load_order.insert(0, display);
        self.set_addon_selections_from_load_order();
    }

    fn start_restore(&mut self) {
        let tf_path = self.tf_path.clone();
        if tf_path.as_os_str().is_empty() {
            self.message_popup = Some((i18n::tr("Error").to_string(), i18n::tr("No game directory configured!").to_string()));
            return;
        }
        self.processing = true;
        self.progress = 0;
        let restoring_name = self.settings.active().map(|p| p.name.clone()).unwrap_or_else(|| tf_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        self.progress_title = i18n::trf("Restoring {name}...", &[("name", restoring_name)]);
        let (tx, rx) = channel::<Message>();
        self.progress_rx = Some(rx);
        let config = self.config.clone();
        let sourcemod = self.sourcemod;
        std::thread::spawn(move || {
            let service = InstallService::new(config);
            let result = service.uninstall(&tf_path, None, sourcemod);
            match result {
                Ok(()) => { let _ = tx.send(Message::Success(i18n::tr("Mods uninstalled successfully!").to_string(), true)); }
                Err(e) => { let _ = tx.send(Message::Error(i18n::trf("An error occurred while uninstalling: {e}", &[("e", e.to_string())]))); }
            }
            let _ = tx.send(Message::Finished);
        });
    }

    fn poll_messages(&mut self, ctx: &egui::Context) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.progress_rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        for m in msgs {
            match m {
                Message::Progress(p, msg) => {
                    self.progress = p;
                    self.progress_message = msg;
                }
                Message::Finished => {
                    self.processing = false;
                    self.progress_rx = None;
                }
                Message::CompVmDone(result) => {
                    self.processing = false;
                    self.progress_rx = None;
                    match result {
                        Ok(CompVmOutcome::Generated) => {
                            self.load_addons();
                            let display = self
                                .addon_name_mapping
                                .iter()
                                .find(|(_, folder)| folder.as_str() == crate::core::compvm::ADDON_FOLDER)
                                .map(|(name, _)| name.clone())
                                .unwrap_or_else(|| crate::core::compvm::ADDON_FOLDER.to_string());
                            self.load_order.retain(|name| {
                                name != &display && name != crate::core::compvm::ADDON_FOLDER
                            });
                            self.load_order.insert(0, display.clone());
                            self.set_addon_selections_from_load_order();
                            if self.compvm_auto_install {
                                self.start_install();
                            } else {
                                self.message_popup = Some((
                                    i18n::tr("Viewmodels generated").to_string(),
                                    i18n::trf(
                                        "The '{display}' addon is now at the top of the preloader load order.\n\nClick Install to pack and install it.",
                                        &[("display", display.to_string())],
                                    ),
                                ));
                            }
                        }
                        Ok(CompVmOutcome::Uninstalled) => {
                            self.load_addons();
                            let display = self
                                .addon_name_mapping
                                .iter()
                                .find(|(_, folder)| folder.as_str() == crate::core::compvm::ADDON_FOLDER)
                                .map(|(name, _)| name.clone())
                                .unwrap_or_else(|| crate::core::compvm::ADDON_FOLDER.to_string());
                            self.load_order.retain(|name| {
                                name != &display && name != crate::core::compvm::ADDON_FOLDER
                            });
                            if let Some(profile) = self.active_profile_mut() {
                                profile.addon_selections.retain(|name| {
                                    name != &display && name != crate::core::compvm::ADDON_FOLDER
                                });
                            }
                            self.set_addon_selections_from_load_order();
                            if self.compvm_auto_install {
                                self.start_install();
                            } else {
                                self.message_popup = Some((
                                    i18n::tr("Viewmodels removed").to_string(),
                                    "The competitive viewmodels addon and preload map were removed.\n\nClick Install to rebuild the preloader VPK without it."
                                        .to_string(),
                                ));
                            }
                        }
                        Err(error) => {
                            self.message_popup = Some((i18n::tr("CompVM install failed").to_string(), error));
                        }
                    }
                }
                Message::LaserDone(result) => {
                    self.processing = false;
                    self.progress_rx = None;
                    match result {
                        Ok(LaserOutcome::Uninstalled) => {
                            let display = self
                                .addon_name_mapping
                                .iter()
                                .find(|(_, folder)| folder.as_str() == lasertrail::ADDON_FOLDER)
                                .map(|(name, _)| name.clone())
                                .unwrap_or_else(|| lasertrail::ADDON_NAME.to_string());
                            self.load_addons();
                            self.load_order.retain(|name| {
                                name != &display && name != lasertrail::ADDON_FOLDER
                            });
                            self.set_addon_selections_from_load_order();
                            self.reload_laser_state();
                            self.laser_status = i18n::tr("Removed the generated laser trail addon.").to_string();
                            if self.laser_auto_install {
                                self.do_install(self.get_selected_addons_for_install());
                            } else {
                                self.message_popup = Some((
                                    i18n::tr("Laser Trail removed").to_string(),
                                    "The 'Laser Trail' addon was removed.\n\nClick Install to rebuild the preloader without it."
                                        .to_string(),
                                ));
                            }
                        }
                        Ok(outcome) => {
                            self.reload_laser_state();
                            self.register_laser_addon();
                            match outcome {
                                LaserOutcome::Applied(layers) => {
                                    self.laser_status = i18n::trf(
                                        "Applied to {layers} laser layers.",
                                        &[("layers", layers.to_string())],
                                    );
                                }
                                LaserOutcome::Reset => {
                                    self.laser_status =
                                        i18n::tr("Restored the original laser trail values.").to_string();
                                }
                                LaserOutcome::Uninstalled => unreachable!(),
                            }
                            if self.laser_auto_install {
                                self.start_install();
                            } else {
                                self.message_popup = Some((
                                    i18n::tr("Laser Trail ready").to_string(),
                                    i18n::trf(
                                        "The '{name}' addon is now at the top of the preloader load order.\n\nClick Install to pack and install it.",
                                        &[("name", lasertrail::ADDON_NAME.to_string())],
                                    ),
                                ));
                            }
                        }
                        Err(error) => {
                            self.laser_status = error.clone();
                            self.message_popup =
                                Some((i18n::tr("Laser Trail failed").to_string(), error));
                        }
                    }
                }
                Message::Error(msg) => {
                    self.message_popup = Some((i18n::tr("Error").to_string(), msg));
                }
                Message::Success(msg, is_uninstall) => {
                    self.message_popup = Some((i18n::tr("Success").to_string(), msg));
                    if !is_uninstall {
                        self.pending_launch_options_popup();
                    }
                }
            }
        }
        ctx.request_repaint();
    }

    fn pending_launch_options_popup(&mut self) {
        // launch options reminder handled as message
        let skip = self.settings.skip_launch_options_popup;
        if !skip {
            self.message_popup = Some((
                i18n::tr("Installation Complete - Launch Options Required").to_string(),
                i18n::tr("Installation completed successfully!\n\nIMPORTANT: You must add the following to your game's launch options:\n\n+exec w/config.cfg\n\nThis ensures the preloader works correctly with your game.").to_string(),
            ));
        }
    }

    // ---------- drag & drop ----------

    fn handle_dropped(&mut self, dropped: Vec<PathBuf>) {
        if self.processing {
            self.message_popup = Some((i18n::tr("Processing in Progress").to_string(), i18n::tr("Please wait for the current operation to complete.").to_string()));
            return;
        }
        if dropped.is_empty() {
            return;
        }
        self.processing = true;
        self.progress_title = i18n::tr("Processing...").to_string();
        let config = self.config.clone();
        let (tx, rx) = channel::<Message>();
        self.progress_rx = Some(rx);
        std::thread::spawn(move || {
            let service = crate::core::importer::ImportService::new(&config);
            let (successful, failed) = service.process_dropped_items(&dropped);
            for (_, err) in &failed {
                let _ = tx.send(Message::Error(err.clone()));
            }
            if !successful.is_empty() {
                let msg = if successful.len() == 1 {
                    i18n::trf("Successfully processed {name}", &[("name", successful[0].clone())])
                } else {
                    i18n::trf("Successfully processed {count} items", &[("count", successful.len().to_string())])
                };
                let _ = tx.send(Message::Success(msg, false));
            }
            let _ = tx.send(Message::Finished);
        });
        // rescan after
    }
}

/// Stacked halo bands around a lighter core, matching the in-game rope layers.
fn draw_laser_beam(ui: &mut egui::Ui, rgb: [u8; 3], core: f32, halo: f32) {
    let width = ui.available_width().max(240.0);
    let (response, painter) =
        ui.allocate_painter(egui::vec2(width, 140.0), egui::Sense::hover());
    let rect = response.rect;
    painter.rect_filled(rect, 8.0, egui::Color32::from_rgb(14, 14, 18));
    let center = rect.center();
    let ppu = (rect.height() * 0.44) / halo.max(0.01);
    for (k, alpha) in [
        (1.00f32, 0.09f32),
        (0.70, 0.18),
        (0.50, 0.35),
        (0.33, 0.55),
    ] {
        let height = halo * k * ppu;
        let color = egui::Color32::from_rgba_unmultiplied(
            rgb[0],
            rgb[1],
            rgb[2],
            (alpha * 255.0) as u8,
        );
        painter.rect_filled(
            egui::Rect::from_center_size(center, egui::vec2(rect.width(), 2.0 * height)),
            0.0,
            color,
        );
    }
    let core_color = lasertrail::shade(rgb, "core");
    painter.rect_filled(
        egui::Rect::from_center_size(center, egui::vec2(rect.width(), 2.0 * core * ppu)),
        0.0,
        egui::Color32::from_rgb(core_color[0], core_color[1], core_color[2]),
    );
}

#[cfg(test)]
mod laser_trail_tests {
    use super::*;

    #[test]
    fn reload_after_apply_shows_saved_values_in_all_sliders() {
        let base = std::env::temp_dir().join(format!("laser-gui-reload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let addons_dir = base.join("addons");
        std::fs::create_dir_all(&addons_dir).unwrap();

        let mut app = App::new(Config::new(true, false, false, false));
        app.config.addons_dir = addons_dir.clone();

        let edit = lasertrail::Edit {
            scale: 0.5,
            lifetime_max: 3.0,
            rate: 48.0,
            alpha_scale: 0.5,
            color: [12, 34, 56],
            change_scale: true,
            change_lifetime: true,
            change_rate: true,
            change_alpha: true,
            change_color: true,
        };
        lasertrail::apply_edits(&addons_dir, &edit).unwrap();

        app.reload_laser_state();

        let state = app.laser_state.as_ref().unwrap();
        let pcf_state = lasertrail::load_state_from_addon(&addons_dir).unwrap();
        assert!((app.laser_lifetime - pcf_state.lifetime_max).abs() < 1e-4);
        assert!((app.laser_lifetime - 3.0).abs() < 1e-4);
        assert!((app.laser_rate - pcf_state.rate).abs() < 1e-4);
        assert!((app.laser_rate - 48.0).abs() < 1e-4);
        assert_eq!(app.laser_color, pcf_state.base_color);
        assert_eq!(app.laser_color, [12, 34, 56]);
        assert!((state.core_radius - pcf_state.core_radius).abs() < 1e-4);
        assert!((state.core_radius - 0.45).abs() < 1e-3);
        assert!((state.widest_radius - 2.4).abs() < 1e-3);
        assert!((state.core_alpha - 0.5).abs() < 1e-3);
        assert!((state.halo_alpha - 0.045).abs() < 1e-3);
        assert!((state.lifetime_min - 2.5).abs() < 1e-3);
        assert!((state.lifetime_max - 3.0).abs() < 1e-3);
        assert!((app.laser_scale - pcf_state.widest_radius).abs() < 1e-4);
        assert!((app.laser_scale - 2.4).abs() < 1e-3);
        assert!((app.laser_alpha - pcf_state.core_alpha).abs() < 1e-4);
        assert!((app.laser_alpha - 0.5).abs() < 1e-3);
        assert!(app.laser_edit().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn absolute_slider_values_are_converted_to_relative_pcf_edits() {
        let base = std::env::temp_dir().join(format!("laser-gui-map-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let addons_dir = base.join("addons");
        std::fs::create_dir_all(&addons_dir).unwrap();

        let mut app = App::new(Config::new(true, false, false, false));
        app.config.addons_dir = addons_dir;
        app.reload_laser_state();

        let state = app.laser_state.clone().unwrap();
        app.laser_scale = state.widest_radius * 0.5;
        app.laser_alpha = state.core_alpha * 0.25;
        app.laser_lifetime = state.lifetime_max;
        app.laser_rate = state.rate;
        app.laser_color = state.base_color;

        let edit = app.laser_edit().unwrap();
        assert!(edit.change_scale);
        assert!(edit.change_alpha);
        assert!((edit.scale - 0.5).abs() < 1e-4);
        assert!((edit.alpha_scale - 0.25).abs() < 1e-4);
        assert!(!edit.change_lifetime);
        assert!(!edit.change_rate);
        assert!(!edit.change_color);

        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    fn many_addons_app() -> App {
        let mut app = App::new(Config::new(true, false, false, false));
        let mut groups: BTreeMap<String, Vec<AddonInfo>> = BTreeMap::new();
        let mut list = Vec::new();
        for i in 0..60 {
            let name = format!("test addon {i}");
            list.push(AddonInfo {
                addon_name: name.clone(),
                type_: "Misc".to_string(),
                file_path: format!("test_addon_{i}"),
                ..Default::default()
            });
            app.load_order.push(name);
        }
        groups.insert("Misc".to_string(), list);
        app.addon_groups = groups;
        app.selected_addon = Some("test addon 0".to_string());
        app.details_collapsed = false;
        app
    }

    #[test]
    fn addons_page_with_many_mods_stays_inside_the_window() {
        let mut app = many_addons_app();
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 700.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut overflow = None;
        let mut output = ctx.run_ui(input, |ui| {
            app.addons_page(ui);
            let used = ui.min_rect();
            let available = ui.max_rect();
            if used.bottom() > available.bottom() + 1.0 {
                overflow = Some((used, available));
            }
        });
        // A headless test has no renderer to consume the font texture upload.
        output.textures_delta.clear();
        assert!(overflow.is_none(), "addons page overflowed the window: {overflow:?}");
    }

}

fn install_localized_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for path in [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\calibri.ttf",
    ] {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let name = "localized_app".to_owned();
        fonts.font_data.insert(name.clone(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            family.insert(0, name.clone());
        }
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            family.push(name);
        }
        break;
    }
    ctx.set_fonts(fonts);
}

pub fn run(config: Config) -> Result<(), String> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons/cueki_icon_old.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("cukei's casual pre-loader :)")
        .with_min_inner_size([1200.0, 700.0])
        .with_inner_size([1200.0, 700.0])
        .with_drag_and_drop(true);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };

    eframe::run_native(
        "casual-pre-loader",
        options,
        Box::new(|cc| {
            install_localized_fonts(&cc.egui_ctx);
            // dark theme
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = BG_DEFAULT;
            visuals.window_fill = BG_DEFAULT;
            visuals.faint_bg_color = CODE_BG;
            visuals.extreme_bg_color = CODE_BG;
            visuals.widgets.noninteractive.bg_fill = CODE_BG;
            visuals.widgets.inactive.bg_fill = KBD_BG;
            visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, FG_LIGHTER);
            visuals.widgets.hovered.bg_fill = KBD_BG;
            visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, FG_LIGHTER);
            visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, FG_LIGHTEST);
            visuals.widgets.active.bg_fill = PRIMARY;
            visuals.selection.bg_fill = KBD_BG;
            visuals.hyperlink_color = PRIMARY;
            visuals.warn_fg_color = WARNING;
            visuals.error_fg_color = DANGER;
            cc.egui_ctx.set_visuals(visuals);

            let mut app = App::new(config);
            app.startup();
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    )
    .map_err(|e| e.to_string())
}

impl App {
    fn startup(&mut self) {
        // first-time setup
        if !self.settings.done_initial_setup {
            self.show_first_time_setup = true;
            self.ftf_tf_path = self.tf_path.to_string_lossy().to_string();
        }
        // ensure profile exists
        if self.settings.profiles.is_empty() {
            let name = self.settings.create_profile(Sourcemods::Default.name(), self.tf_path.clone(), Sourcemods::Default, true);
            let _ = name;
            self.save_settings();
        }
        // sync fields
        self.sourcemod = self.settings.active().map(|p| p.sourcemod).unwrap_or(Sourcemods::Default);
        self.tf_path = self.settings.active().map(|p| p.game_path.clone()).unwrap_or_default();

        migrate_old_particle_files(&self.config);
        self.update_matrix();
        self.load_addons();
        self.scan_for_mcp_files();

        // auto update check
        if self.config.update && self.settings.done_initial_setup {
            let updates = crate::core::auto_updater::check_for_updates();
            if !updates.is_empty() && self.settings.should_show_update_dialog(&updates[0].version) {
                self.update_info = updates;
                self.show_update_dialog = true;
            }
        }
    }

    fn scan_for_mcp_files(&self) {
        let custom_dir = self.tf_path.join("custom");
        let found = scan_for_legacy_conflicts(&custom_dir);
        let _ = found;
    }
}

// ---------- main UI ----------

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // splash screen (original `QSplashScreen` with `cueki_splash.png`, scaled 0.75, on top)
        if self.splash_started.elapsed() < std::time::Duration::from_millis(1500) {
            ctx.request_repaint();
            egui::CentralPanel::default().show(ui, |ui| {
                ui.centered_and_justified(|ui| {
                    let img = egui::Image::from_bytes("cueki_splash", include_bytes!("../assets/icons/cueki_splash.png"));
                    ui.add(img.fit_to_fraction(egui::vec2(0.75, 0.75)));
                });
            });
            return;
        }

        self.poll_messages(&ctx);

        // drag & drop
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        self.drag_over = !ctx.input(|i| i.raw.hovered_files.is_empty());
        if !dropped.is_empty() {
            self.handle_dropped(dropped);
            self.update_matrix();
            self.rescan_addons();
            self.load_addons();
        }

        // Language switch — intentionally stays at the top of the GUI.
        egui::Panel::top("language_bar").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.strong(i18n::tr("Language"));
                ui.separator();
                let language = i18n::Language::current();
                if ui
                    .selectable_label(language == i18n::Language::Russian, "Русский")
                    .clicked()
                {
                    self.set_language(i18n::Language::Russian);
                    ctx.request_repaint();
                }
                if ui
                    .selectable_label(language == i18n::Language::English, "English")
                    .clicked()
                {
                    self.set_language(i18n::Language::English);
                    ctx.request_repaint();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(i18n::tr("Choose interface language"));
                });
            });
            ui.add_space(4.0);
        });

        // sidebar
        egui::Panel::left("sidebar").exact_size(150.0).show(ui, |ui| {
            ui.style_mut().spacing.item_spacing.y = 2.0;
            // nav
            for (label, page, icon) in [
                ("Particles", Page::Particles, "\u{25C6}"),
                ("Addons", Page::Addons, "\u{25C7}"),
                ("CompVM", Page::CompVM, "\u{25B8}"),
                ("Laser Trail", Page::LaserTrail, "\u{2726}"),
                ("Settings", Page::Settings, "\u{2699}"),
            ] {
                let selected = self.page == page;
                let localized_label = i18n::tr(label);
                let btn = egui::Button::new(format!("  {icon}  {localized_label}")).fill(if selected { KBD_BG } else { CODE_BG }).min_size(egui::vec2(ui.available_width(), 44.0));
                if ui.add(btn).clicked() {
                    self.page = page;
                }
            }
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                // install button
                let install = egui::Button::new(egui::RichText::new(i18n::tr("Install")).strong().size(FONT_SIZE_NORMAL).color(egui::Color32::WHITE))
                    .fill(PRIMARY)
                    .min_size(egui::vec2(ui.available_width(), 36.0));
                if ui.add_enabled(!self.processing, install).clicked() {
                    self.start_install();
                }
                ui.add_space(10.0);
                // profile selector
                ui.label(egui::RichText::new(i18n::tr("Profile")).size(FONT_SIZE_SMALL).color(FG_MUTED));
                ui.horizontal(|ui| {
                    let active_name = self.settings.active().map(|p| p.name.clone()).unwrap_or_default();
                    let names: Vec<String> = self.settings.profiles.keys().cloned().collect();
                    egui::ComboBox::from_id_salt("profile_select").selected_text(format!(" {active_name}")).width(ui.available_width() - 30.0).show_ui(ui, |ui| {
                        for name in &names {
                            if ui.selectable_label(self.settings.active_profile.as_deref() == Some(name.as_str()), name).clicked() {
                                // save current load order
                                let saved_order = self.get_load_order();
                                if let Some(p) = self.active_profile_mut() {
                                    p.addon_selections = saved_order;
                                }
                                self.settings.active_profile = Some(name.clone());
                                self.save_settings();
                                self.sync_from_profile();
                            }
                        }
                    });
                    if ui.button(i18n::tr("+")).clicked() {
                        self.open_new_profile_dialog();
                    }
                });
                ui.add_space(8.0);
            });
        });

        // central
        egui::CentralPanel::default().show(ui, |ui| {
            match self.page {
                Page::Particles => self.particles_page(ui),
                Page::Addons => self.addons_page(ui),
                Page::CompVM => self.compvm_page(ui),
                Page::LaserTrail => self.laser_page(ui),
                Page::Settings => self.settings_page(ui),
            }
        });

        // modals
        self.first_time_setup_modal(&ctx);
        self.profile_modal(&ctx);
        self.modjson_modal(&ctx);
        self.export_modal(&ctx);
        self.confirm_modal(&ctx);
        self.progress_modal(&ctx);
        self.message_modal(&ctx);
        self.update_modal(&ctx);
    }
}

// ---------- pages ----------

impl App {
    fn particles_page(&mut self, ui: &mut egui::Ui) {
        // bottom bar (fixed)
        egui::Panel::bottom("particle_bottom_bar").show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                if ui.add(egui::Button::new(i18n::tr("Deselect All")).min_size(egui::vec2(120.0, 30.0))).clicked() {
                    self.confirm = Some(ConfirmDialog {
                        title: i18n::tr("Deselect All").to_string(),
                        message: i18n::tr("Deselect all particle effects for every mod?").to_string(),
                        action: ConfirmAction::DeselectAllParticles,
                    });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let label = if self.simple_particle_mode { i18n::tr("Simple Mode: ON") } else { i18n::tr("Simple Mode: OFF") };
                    let mut toggle = egui::Button::new(label).min_size(egui::vec2(150.0, 30.0));
                    if self.simple_particle_mode {
                        toggle = toggle.fill(PRIMARY);
                    }
                    if ui.add(toggle).clicked() {
                        self.toggle_particle_mode();
                    }
                });
            });
            ui.add_space(8.0);
        });

        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.heading(egui::RichText::new(i18n::tr("Particle Selection")).size(FONT_SIZE_HEADER).strong().color(FG_DEFAULT));
        });
        ui.add_space(8.0);

        // conflict matrix
        egui::ScrollArea::both()
            .id_salt("particles_matrix_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.conflict_matrix_ui(ui);
            });
    }

    fn toggle_particle_mode(&mut self) {
        self.simple_particle_mode = !self.simple_particle_mode;
        let new_val = self.simple_particle_mode;
        if let Some(p) = self.active_profile_mut() {
            p.simple_particle_mode = new_val;
        }
        self.save_settings();
    }

    fn laser_trail_generated(&self) -> bool {
        let particles = self
            .config
            .addons_dir
            .join(lasertrail::ADDON_FOLDER)
            .join("particles");
        particles.join("rockettrail.pcf").is_file()
            && particles.join("rockettrail_dx80.pcf").is_file()
    }

    fn conflict_matrix_ui(&mut self, ui: &mut egui::Ui) {
        let mods: Vec<String> = self.mod_particles.keys().cloned().collect();
        let laser_trail = self.laser_trail_generated();

        if laser_trail {
            egui::Frame::group(ui.style())
                .fill(CODE_BG)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(i18n::tr("Laser Trail"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(i18n::tr("Open Laser Trail")).clicked() {
                                self.page = Page::LaserTrail;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(i18n::tr("Generated addon patches rockettrail.pcf, rockettrail_dx80.pcf and halloween.pcf."));
                    let layers = self
                        .laser_state
                        .as_ref()
                        .map(|state| state.layers.len())
                        .unwrap_or(5);
                    ui.label(i18n::trf(
                        "{layers} laser_* layers; halo + core trail effects.",
                        &[("layers", layers.to_string())],
                    ));
                });
            ui.add_space(8.0);
        }

        if mods.is_empty() {
            if !laser_trail {
                ui.label(i18n::tr("No particle mods. Drop a VPK, ZIP, or folder here!"));
            }
            return;
        }
        let columns: Vec<String> = if self.simple_particle_mode {
            PARTICLE_GROUP_MAPPING.iter().map(|(n, _)| format!(" {n} ")).collect()
        } else {
            self.all_particles.clone()
        };

        let saved = self.selected_particles_map();
        let cache = self.current_mod_particles_cache();
        let num_cols = columns.len() + 2;

        egui::Grid::new("conflict_matrix").num_columns(num_cols).spacing(egui::vec2(6.0, 4.0)).striped(true).min_col_width(20.0).show(ui, |ui| {
            // header
            ui.label(i18n::tr(""));
            ui.label(egui::RichText::new(i18n::tr("Select All")).strong().color(FG_DEFAULT));
            for col in &columns {
                ui.label(egui::RichText::new(col.trim()).strong().color(FG_DEFAULT));
            }
            ui.end_row();

            // rows
            let mods_clone = mods.clone();
            let columns_clone = columns.clone();
            let simple = self.simple_particle_mode;
            for mod_name in mods_clone {
                // mod name label (was Qt vertical header; shows `name (checked/total)`)
                let mod_particles_set: HashSet<String> = cache.get(&mod_name).cloned().unwrap_or_default().into_iter().collect();
                let mut checked_count = 0usize;
                let mut total_count = 0usize;
                for column_name in &columns_clone {
                    let col_name = column_name.trim().to_string();
                    let (should_enable, should_check) = calculate_particle_availability(&mod_name, &col_name, simple, &mod_particles_set, &saved);
                    if should_enable {
                        total_count += 1;
                        if should_check { checked_count += 1; }
                    }
                }
                let row_label = if total_count > 0 {
    i18n::trf(
        "{mod_name} ({checked_count}/{total_count})",
        &[
            ("mod_name", mod_name.clone()),
            ("checked_count", checked_count.to_string()),
            ("total_count", total_count.to_string()),
        ],
    )
} else { mod_name.clone() };
                let label_resp = ui.add(
                    egui::Label::new(egui::RichText::new(row_label).strong().color(FG_DEFAULT))
                        .sense(egui::Sense::click()),
                );
                label_resp.context_menu(|ui| self.particle_mod_context_menu(ui, &mod_name));
                // Select All button
                if ui.button(i18n::tr("Select All")).clicked() {
                    self.select_all_row(&mod_name);
                }
                for column_name in &columns_clone {
                    let col_name = column_name.trim().to_string();
                    let (should_enable, should_check) = calculate_particle_availability(&mod_name, &col_name, simple, &mod_particles_set, &saved);
                    if !should_enable {
                        ui.label(i18n::tr(""));
                    } else {
                        let mut checked = should_check;
                        if matrix_checkbox(ui, &mut checked).changed() {
                            self.on_matrix_checkbox(&col_name, &mod_name, checked);
                        }
                    }
                }
                ui.end_row();
            }
        });
    }

    fn select_all_row(&mut self, mod_name: &str) {
        // determine if any checked
        let columns: Vec<String> = if self.simple_particle_mode {
            PARTICLE_GROUP_MAPPING.iter().map(|(n, _)| n.to_string()).collect()
        } else {
            self.all_particles.clone()
        };
        let cache = self.current_mod_particles_cache();
        let mod_particles_set: HashSet<String> = cache.get(mod_name).cloned().unwrap_or_default().into_iter().collect();
        let saved = self.selected_particles_map();
        let mut any_checked = false;
        let mut enabled_cols = Vec::new();
        for col in &columns {
            let (enabled, checked) = calculate_particle_availability(mod_name, col, self.simple_particle_mode, &mod_particles_set, &saved);
            if enabled {
                enabled_cols.push(col.clone());
                if checked {
                    any_checked = true;
                }
            }
        }
        let should_check = !any_checked;
        for col in enabled_cols {
            self.on_matrix_checkbox(&col, mod_name, should_check);
        }
    }

    fn on_matrix_checkbox(&mut self, column_name: &str, mod_name: &str, checked: bool) {
        let map = if self.simple_particle_mode { &mut self.matrix_selections_simple } else { &mut self.matrix_selections };
        if checked {
            // uncheck column elsewhere
            let keys: Vec<String> = map.iter().filter(|(_, v)| *v == mod_name).map(|(k, _)| k.clone()).collect();
            // remove other rows' selection for this column
            map.remove(column_name);
            let _ = keys;
            map.insert(column_name.to_string(), mod_name.to_string());
        } else {
            map.remove(column_name);
        }
        // persist
        let simple = self.simple_particle_mode;
        let sel_simple = self.matrix_selections_simple.clone();
        let sel_adv = self.matrix_selections.clone();
        if let Some(p) = self.active_profile_mut() {
            if simple {
                p.matrix_selections_simple = sel_simple;
            } else {
                p.matrix_selections = sel_adv;
            }
        }
        self.save_settings();
    }

    fn addons_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.heading(egui::RichText::new(i18n::tr("Addon Management")).size(FONT_SIZE_HEADER).strong().color(FG_DEFAULT));
        });
        ui.add_space(8.0);

        // Bound both scroll areas explicitly. Previously the left list's
        // `auto_shrink(false)` scroll area consumed the full column height, so
        // the details panel was pushed below the window (and the scrollbar was
        // clipped) as soon as enough addons existed.
        let available_height = ui.available_height();
        let details_height = (available_height * 0.35).clamp(140.0, 320.0);
        let list_height = (available_height - details_height - 8.0).max(160.0);

        ui.columns(2, |cols| {
            // ---- left column: available addons ----
            let left_width = cols[0].available_width();
            cols[0].allocate_ui_with_layout(
                egui::vec2(left_width, list_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).fill(CODE_BG).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(i18n::tr("Available Addons"));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(i18n::tr("Open Folder")).clicked() {
                                    self.open_addons_folder();
                                }
                                if ui.button(i18n::tr("\u{21BB}")).clicked() {
                                    self.load_addons();
                                }
                                ui.add(egui::TextEdit::singleline(&mut self.addon_search).hint_text(i18n::tr("Search...")).desired_width(150.0));
                            });
                        });
                        egui::ScrollArea::vertical()
                            .id_salt("addons_available_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let groups = self.addon_groups.clone();
                                let search = self.addon_search.to_lowercase();
                                for (addon_type, list) in &groups {
                                    // "unknown" is rendered once below under its own header.
                                    // Rendering it here as well (without a header) made every
                                    // untyped addon appear twice and visually fall under the
                                    // previous group header (e.g. under "Hud").
                                    if addon_type == "unknown" || list.is_empty() {
                                        continue;
                                    }
                                    let has_match = search.is_empty() || list.iter().any(|i| i.addon_name.to_lowercase().contains(&search));
                                    if !has_match {
                                        continue;
                                    }
                                    ui.add_space(4.0);
                                    ui.label(egui::RichText::new(format!("\u{2500}\u{2500}\u{2500}\u{2500} {} \u{2500}\u{2500}\u{2500}\u{2500}", i18n::tr(&title_case(addon_type)))).color(FG_MUTED).small());
                                    for info in list {
                                        if !search.is_empty() && !info.addon_name.to_lowercase().contains(&search) {
                                            continue;
                                        }
                                        self.addon_row(ui, info);
                                    }
                                }
                                if groups
                                    .get("unknown")
                                    .map(|l| !l.is_empty() && (search.is_empty() || l.iter().any(|i| i.addon_name.to_lowercase().contains(&search))))
                                    .unwrap_or(false)
                                {
                                    ui.add_space(4.0);
                                    ui.label(egui::RichText::new(format!("\u{2500}\u{2500}\u{2500}\u{2500} {} \u{2500}\u{2500}\u{2500}\u{2500}", i18n::tr("Unknown Addons"))).color(FG_MUTED).small());
                                    for info in &groups["unknown"] {
                                        if !search.is_empty() && !info.addon_name.to_lowercase().contains(&search) {
                                            continue;
                                        }
                                        self.addon_row(ui, info);
                                    }
                                }
                            });
                    });
                },
            );

            // addon details
            cols[0].add_space(4.0);
            let remaining_height = (available_height - list_height - 4.0).max(120.0);
            cols[0].allocate_ui_with_layout(
                egui::vec2(left_width, remaining_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).fill(CODE_BG).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(i18n::tr("Addon Details"));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(if self.details_collapsed { "\u{25A1}" } else { "\u{2212}" }).clicked() {
                                    self.details_collapsed = !self.details_collapsed;
                                    self.settings.details_collapsed = self.details_collapsed;
                                    self.save_settings();
                                }
                            });
                        });
                        if !self.details_collapsed {
                            egui::ScrollArea::vertical()
                                .id_salt("addon_details_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| self.addon_details_ui(ui));
                        }
                    });
                },
            );

            // ---- right column: load order ----
            let right_width = cols[1].available_width();
            cols[1].allocate_ui_with_layout(
                egui::vec2(right_width, available_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).fill(CODE_BG).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(i18n::tr("Load Order (Drag to Reorder)"));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(i18n::tr("Deselect All")).clicked() {
                                    self.confirm = Some(ConfirmDialog {
                                        title: i18n::tr("Deselect All").to_string(),
                                        message: i18n::tr("Remove all mods from the load order?").to_string(),
                                        action: ConfirmAction::DeselectAllAddons,
                                    });
                                }
                            });
                        });
                        egui::ScrollArea::vertical()
                            .id_salt("addons_load_order_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let total = self.load_order.len();
                                let order_snapshot = self.load_order.clone();
                                let mut move_op: Option<(usize, usize)> = None;
                                let mut remove_op: Option<String> = None;
                                let overwrites = detect_addon_overwrites(&order_snapshot, &self.addon_contents, Some(&self.addon_name_mapping));
                                let mut has_conflicts = false;
                                for (pos, name) in order_snapshot.iter().enumerate() {
                                    let priority_number = total - pos;
                                    let has_conflict = overwrites.contains_key(name);
                                    has_conflicts = has_conflicts || has_conflict;
                                    let text = format!("[#{priority_number}] {name}{}", if has_conflict { " \u{26A0}" } else { "" });
                                    let resp = ui.selectable_label(false, egui::RichText::new(text).color(if has_conflict { WARNING } else { FG_DEFAULT }));
                                    if resp.double_clicked() {
                                        remove_op = Some(name.clone());
                                    }
                                    // simple reorder with buttons
                                    ui.horizontal(|ui| {
                                        if ui.small_button(i18n::tr("\u{25B2}")).clicked() && pos > 0 {
                                            move_op = Some((pos, pos - 1));
                                        }
                                        if ui.small_button(i18n::tr("\u{25BC}")).clicked() && pos + 1 < total {
                                            move_op = Some((pos, pos + 1));
                                        }
                                    });
                                }
                                if let Some((from, to)) = move_op {
                                    let item = self.load_order.remove(from);
                                    self.load_order.insert(to, item);
                                    self.set_addon_selections_from_load_order();
                                }
                                if let Some(name) = remove_op {
                                    self.toggle_addon_checked(&name, false);
                                }
                                if has_conflicts {
                                    ui.label(egui::RichText::new(i18n::tr("Conflicts detected, hover over ⚠ for details")).color(WARNING));
                                }
                            });
                    });
                },
            );
        });
    }

    /// One row of the "Available Addons" list: checkbox + name, selectable, with the
    /// original app's right-click context menu (Edit mod.json / Export as VPK /
    /// Enable / Disable / Delete).
    fn addon_row(&mut self, ui: &mut egui::Ui, info: &AddonInfo) {
        let name = info.addon_name.clone();
        let selected = self.selected_addon.as_deref() == Some(name.as_str());
        let checked = self.load_order.contains(&name);

        let desired = egui::vec2(ui.available_width(), 22.0);
        let (rect, response) = ui.allocate_exact_size(desired, egui::Sense::click());
        let cb_rect = egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 3.0), egui::vec2(16.0, 16.0));
        if ui.is_rect_visible(rect) {
            if selected {
                ui.painter().rect_filled(rect, 2.0, ui.visuals().selection.bg_fill);
            } else if response.hovered() {
                ui.painter().rect_filled(rect, 2.0, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let fill = if checked { PRIMARY } else { CODE_BG };
            ui.painter().rect_filled(cb_rect, 3.0, fill);
            ui.painter().rect_stroke(cb_rect, 3.0, egui::Stroke::new(1.0, FG_LIGHTER), egui::StrokeKind::Inside);
            if checked {
                let c = cb_rect.center();
                let stroke = egui::Stroke::new(2.0, egui::Color32::WHITE);
                ui.painter().line_segment([egui::pos2(c.x - 4.5, c.y), egui::pos2(c.x - 1.0, c.y + 3.5)], stroke);
                ui.painter().line_segment([egui::pos2(c.x - 1.0, c.y + 3.5), egui::pos2(c.x + 4.5, c.y - 3.5)], stroke);
            }
            ui.painter().text(
                egui::pos2(cb_rect.max.x + 8.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                &name,
                egui::FontId::proportional(14.0),
                FG_DEFAULT,
            );
        }

        if response.double_clicked() {
            self.toggle_addon_checked(&name, !checked);
        } else if response.clicked() {
            let on_checkbox = response.interact_pointer_pos().map(|p| cb_rect.contains(p)).unwrap_or(false);
            if on_checkbox {
                self.toggle_addon_checked(&name, !checked);
            } else {
                self.selected_addon = Some(name.clone());
            }
        }

        response.context_menu(|ui| self.addon_context_menu(ui, info));
    }

    fn addon_context_menu(&mut self, ui: &mut egui::Ui, info: &AddonInfo) {
        let name = info.addon_name.clone();
        if ui.button(i18n::tr("Edit mod.json")).clicked() {
            self.open_modjson_editor(info);
            ui.close();
        }
        if ui.button(i18n::tr("Export as VPK")).clicked() {
            self.export_addon = Some(info.file_path.clone());
            self.export_name = info.file_path.replace(' ', "_");
            self.show_export_dialog = true;
            ui.close();
        }
        ui.separator();
        let enabled = self.load_order.contains(&name);
        if ui.add_enabled(!enabled, egui::Button::new(i18n::tr("Enable"))).clicked() {
            self.toggle_addon_checked(&name, true);
            ui.close();
        }
        if ui.add_enabled(enabled, egui::Button::new(i18n::tr("Disable"))).clicked() {
            self.toggle_addon_checked(&name, false);
            ui.close();
        }
        ui.separator();
        if ui.button(i18n::tr("Delete")).clicked() {
            self.confirm = Some(ConfirmDialog {
                title: i18n::tr("Delete Addon").to_string(),
                message: i18n::trf("Permanently delete addon '{name}'? This cannot be undone.", &[("name", name.to_string())]),
                action: ConfirmAction::DeleteAddons(vec![name.clone()]),
            });
            ui.close();
        }
    }

    fn particle_mod_context_menu(&mut self, ui: &mut egui::Ui, mod_name: &str) {
        let url = self.mod_urls.get(mod_name).cloned();
        if let Some(url) = url {
            if ui.button(i18n::tr("Open mod page")).clicked() {
                let _ = open::that(url);
                ui.close();
            }
            ui.separator();
        }
        if ui.button(i18n::tr("Delete")).clicked() {
            self.confirm = Some(ConfirmDialog {
                title: i18n::tr("Delete Particle Mod").to_string(),
                message: i18n::trf("Permanently delete particle mod '{mod_name}'? This cannot be undone.", &[("mod_name", mod_name.to_string())]),
                action: ConfirmAction::DeleteParticles(mod_name.to_string()),
            });
            ui.close();
        }
    }

    fn addon_details_ui(&mut self, ui: &mut egui::Ui) {
        let Some(name) = self.selected_addon.clone() else {
            ui.label(i18n::tr("Select an addon to view details"));
            return;
        };
        let info = self.find_addon_info(&name);
        let Some(info) = info else {
            ui.label(i18n::tr("Select an addon to view details"));
            return;
        };
        ui.label(egui::RichText::new(&info.addon_name).size(16.0).strong());
        // type badge
        let color = mod_type_color(&info.type_, info.color.as_deref());
        let badge = egui::RichText::new(info.type_.to_uppercase()).strong().color(egui::Color32::WHITE);
        ui.add(egui::Label::new(badge));
        ui.painter().rect_filled(ui.cursor(), 4.0, color);
        // (badge styling simplified)
        ui.separator();
        if let Some(v) = &info.version {
            if !v.is_empty() {
                ui.label(egui::RichText::new(i18n::trf("Version: {v}", &[("v", v.to_string())])).color(FG_MUTED));
            }
        }
        ui.label(i18n::tr(&info.description));
        if let Some(link) = &info.gamebanana_link {
            if link.starts_with("https://gamebanana.com") {
                if ui.link(i18n::tr("View on GameBanana")).clicked() {
                    let _ = open::that(link);
                }
            }
        }
        if !info.contents.is_empty() {
            ui.label(egui::RichText::new(i18n::tr("Contains:")).strong());
            for c in &info.contents {
                ui.label(format!("\u{2022} {}", i18n::tr(c)));
            }
        }
        ui.horizontal(|ui| {
            if ui.button(i18n::tr("Edit mod.json")).clicked() {
                self.open_modjson_editor(&info);
            }
            if ui.button(i18n::tr("Export as VPK")).clicked() {
                self.export_addon = Some(info.file_path.clone());
                self.export_name = info.file_path.replace(' ', "_");
                self.show_export_dialog = true;
            }
        });
    }

    fn find_addon_info(&self, name: &str) -> Option<AddonInfo> {
        self.addon_groups.values().flatten().find(|a| a.addon_name == name).cloned()
    }

    fn toggle_addon_checked(&mut self, name: &str, checked: bool) {
        if checked {
            // add at top
            self.load_order.retain(|n| n != name);
            self.load_order.insert(0, name.to_string());
        } else {
            self.load_order.retain(|n| n != name);
        }
        self.set_addon_selections_from_load_order();
    }

    fn compvm_texture(&mut self, ctx: &egui::Context, stem: &str) -> Option<egui::TextureHandle> {
        if let Some(handle) = self.compvm_textures.get(stem) {
            return Some(handle.clone());
        }
        let bytes = crate::core::compvm::guide_image(stem)?;
        let image = image::load_from_memory(bytes).ok()?.to_rgba8();
        // Guides are 960x540; upload at most 560px wide to keep the texture
        // cache small while staying crisp at the preview size.
        let (width, height) = image.dimensions();
        let scale = (560.0 / width as f32).min(1.0);
        let (width, height, image) = if scale < 1.0 {
            let w = (width as f32 * scale).round().max(1.0) as u32;
            let h = (height as f32 * scale).round().max(1.0) as u32;
            (
                w,
                h,
                image::imageops::resize(&image, w, h, image::imageops::FilterType::Triangle),
            )
        } else {
            (width, height, image)
        };
        let color =
            egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], image.as_raw());
        let handle = ctx.load_texture(stem.to_string(), color, egui::TextureOptions::LINEAR);
        self.compvm_textures.insert(stem.to_string(), handle.clone());
        Some(handle)
    }

    fn compvm_page(&mut self, ui: &mut egui::Ui) {
        use crate::core::compvm::class_changed;
        use crate::core::compvm_data::{ClassDef, CLASSES};

        // ---- bottom action bar ----
        egui::Panel::bottom("compvm_bottom_bar").show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                let mut preload = self.compvm_preload_room;
                if ui
                    .checkbox(&mut preload, i18n::tr("Install preload map"))
                    .on_hover_text(
                        i18n::tr("Copies preload_room.bsp into tf/maps and adds\n`map_background preload_room; wait 10; disconnect`\nto autoexec.cfg so viewmodels preload with the game."),
                    )
                    .changed()
                {
                    self.compvm_preload_room = preload;
                    self.save_compvm_settings();
                }
                let mut auto = self.compvm_auto_install;
                if ui
                    .checkbox(&mut auto, i18n::tr("Install after generating"))
                    .on_hover_text(i18n::tr("Automatically pack and install the generated addon with the preloader."))
                    .changed()
                {
                    self.compvm_auto_install = auto;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let install = egui::Button::new(
                        egui::RichText::new(i18n::tr("Install Viewmodels"))
                            .strong()
                            .size(FONT_SIZE_NORMAL)
                            .color(egui::Color32::WHITE),
                    )
                    .fill(PRIMARY)
                    .min_size(egui::vec2(180.0, 34.0));
                    if ui.add_enabled(!self.processing, install).clicked() {
                        self.start_compvm_install();
                    }
                    let uninstall = egui::Button::new(i18n::tr("Uninstall")).min_size(egui::vec2(110.0, 34.0));
                    if ui.add_enabled(!self.processing, uninstall).clicked() {
                        self.confirm = Some(ConfirmDialog {
                            title: i18n::tr("Uninstall Viewmodels").to_string(),
                            message: i18n::tr("Remove the competitive viewmodels addon and the preload map from the game?").to_string(),
                            action: ConfirmAction::UninstallCompVm,
                        });
                    }
                });
            });
            ui.add_space(8.0);
        });

        // ---- header ----
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.heading(
                egui::RichText::new(i18n::tr("Competitive Viewmodels"))
                    .size(FONT_SIZE_HEADER)
                    .strong()
                    .color(FG_DEFAULT),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.label(
                egui::RichText::new(
                    i18n::tr("Hide selected viewmodels and their animations, then install them as a normal preloader addon. Hover an option to preview it."),
                )
                .size(FONT_SIZE_SMALL)
                .color(FG_MUTED),
            );
        });

        // ---- class tabs ----
        let selected_classes = CLASSES
            .iter()
            .filter(|class| class_changed(class, &self.compvm_selections))
            .count();
        ui.add_space(10.0);
        egui::ScrollArea::horizontal()
            .id_salt("compvm_class_tabs")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    for (index, class) in CLASSES.iter().enumerate() {
                        let changed = class_changed(class, &self.compvm_selections);
                        let localized_class = i18n::tr(class.name);
                        let label = if changed {
                            format!("{localized_class} \u{2022}")
                        } else {
                            localized_class
                        };
                        let mut button =
                            egui::Button::new(egui::RichText::new(label).size(FONT_SIZE_NORMAL))
                                .min_size(egui::vec2(104.0, 32.0));
                        if index == self.compvm_class {
                            button = button.fill(KBD_BG);
                        }
                        if ui.add(button).clicked() {
                            self.compvm_class = index;
                            self.compvm_guide = None;
                        }
                    }
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new(i18n::trf("{selected_classes} class(es) selected", &[("selected_classes", selected_classes.to_string())]))
                            .size(FONT_SIZE_SMALL)
                            .color(if selected_classes == 0 { WARNING } else { FG_LIGHTER }),
                    );
                });
            });

        // ---- options + guide ----
        let ctx = ui.ctx().clone();
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .id_salt("compvm_options")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    let left = &mut cols[0];
                    let class: &ClassDef =
                        &CLASSES[self.compvm_class.min(CLASSES.len().saturating_sub(1))];
                    let mut changed = false;

                    for group in class.groups {
                        egui::Frame::group(left.style())
                            .fill(CODE_BG)
                            .inner_margin(10.0)
                            .show(left, |ui| {
                                ui.label(
                                    egui::RichText::new(i18n::tr(group.title))
                                        .strong()
                                        .color(FG_DEFAULT),
                                );
                                ui.add_space(2.0);
                                for option in group.options {
                                    if !option.visible {
                                        continue;
                                    }
                                    let mut checked = self
                                        .compvm_selections
                                        .get(option.key)
                                        .copied()
                                        .unwrap_or(option.default_checked);
                                    let response = ui.add_enabled(
                                        option.enabled,
                                        egui::Checkbox::new(&mut checked, i18n::tr(option.label)),
                                    );
                                    if response.hovered() {
                                        self.compvm_guide = Some(option.guide.to_string());
                                    }
                                    if response.changed() {
                                        self.compvm_selections
                                            .insert(option.key.to_string(), checked);
                                        changed = true;
                                    }
                                }
                            });
                        left.add_space(6.0);
                    }

                    if changed {
                        self.save_compvm_settings();
                    }

                    // guide preview
                    let class = &CLASSES[self.compvm_class.min(CLASSES.len().saturating_sub(1))];
                    let guide = self.compvm_guide.clone().or_else(|| {
                        class
                            .groups
                            .iter()
                            .flat_map(|group| group.options.iter())
                            .find(|option| option.visible && !option.guide.is_empty())
                            .map(|option| option.guide.to_string())
                    });
                    let right = &mut cols[1];
                    egui::Frame::group(right.style())
                        .fill(CODE_BG)
                        .inner_margin(10.0)
                        .show(right, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(i18n::tr("Guide")).strong().color(FG_DEFAULT),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(i18n::tr(class.name))
                                                .size(FONT_SIZE_SMALL)
                                                .color(FG_MUTED),
                                        );
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            if let Some(stem) = guide {
                                self.compvm_guide = Some(stem.clone());
                                match self.compvm_texture(&ctx, &stem) {
                                    Some(handle) => {
                                        let width = ui.available_width().min(560.0);
                                        let height = width * 9.0 / 16.0;
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(width, height),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().image(
                                            handle.id(),
                                            rect,
                                            egui::Rect::from_min_max(
                                                egui::pos2(0.0, 0.0),
                                                egui::pos2(1.0, 1.0),
                                            ),
                                            egui::Color32::WHITE,
                                        );
                                    }
                                    None => {
                                        ui.label(
                                            egui::RichText::new(i18n::tr("Preview unavailable"))
                                                .color(FG_LIGHTER),
                                        );
                                    }
                                }
                                ui.add_space(6.0);
                                let caption = crate::core::compvm_data::all_options()
                                    .find(|option| option.guide == stem.as_str())
                                    .map(|option| option.label)
                                    .unwrap_or("Preview");
                                ui.label(
                                    egui::RichText::new(i18n::tr(caption))
                                        .size(FONT_SIZE_NORMAL)
                                        .color(FG_DEFAULT),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(i18n::tr("Hover an option to see its guide image."))
                                        .color(FG_MUTED),
                                );
                            }
                        });
                });
            });
    }

    fn laser_page(&mut self, ui: &mut egui::Ui) {
        // ---- bottom action bar ----
        egui::Panel::bottom("laser_bottom_bar").show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                let mut auto = self.laser_auto_install;
                if ui
                    .checkbox(&mut auto, i18n::tr("Install after applying"))
                    .on_hover_text(
                        i18n::tr("Automatically pack the Laser Trail addon into the preloader VPK and add it to the top of the load order."),
                    )
                    .changed()
                {
                    self.laser_auto_install = auto;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.0);
                    let apply = egui::Button::new(
                        egui::RichText::new(i18n::tr("Apply"))
                            .strong()
                            .size(FONT_SIZE_NORMAL)
                            .color(egui::Color32::WHITE),
                    )
                    .fill(PRIMARY)
                    .min_size(egui::vec2(180.0, 34.0));
                    if ui
                        .add_enabled(!self.processing && self.laser_state.is_some(), apply)
                        .clicked()
                    {
                        self.start_laser_apply();
                    }
                    let uninstall = egui::Button::new(i18n::tr("Uninstall")).min_size(egui::vec2(110.0, 34.0));
                    if ui.add_enabled(!self.processing, uninstall).clicked() {
                        self.confirm = Some(ConfirmDialog {
                            title: i18n::tr("Uninstall Laser Trail").to_string(),
                            message: i18n::tr("Remove the generated laser trail addon and rebuild the preloader without it?").to_string(),
                            action: ConfirmAction::UninstallLaserTrail,
                        });
                    }
                    let reset = egui::Button::new(i18n::tr("Restore Original")).min_size(egui::vec2(140.0, 34.0));
                    if ui.add_enabled(!self.processing, reset).clicked() {
                        self.confirm = Some(ConfirmDialog {
                            title: i18n::tr("Restore Original Laser Trail").to_string(),
                            message: i18n::tr("Restore the bundled rockettrail.pcf files and discard every thickness/length/brightness/colour change?").to_string(),
                            action: ConfirmAction::ResetLaserTrail,
                        });
                    }
                    if ui
                        .add_enabled(!self.processing, egui::Button::new(i18n::tr("Reload")))
                        .clicked()
                    {
                        self.reload_laser_state();
                        self.laser_status = i18n::tr("Reloaded from the addon.").to_string();
                    }
                    if ui
                        .add_enabled(!self.processing, egui::Button::new(i18n::tr("Open Folder")))
                        .clicked()
                    {
                        match lasertrail::ensure_addon(&self.config.addons_dir) {
                            Ok(dir) => {
                                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                            }
                            Err(error) => self.laser_status = error,
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                let color = if self.laser_error.is_some() { DANGER } else { FG_MUTED };
                ui.label(
                    egui::RichText::new(i18n::tr(&self.laser_status))
                        .size(FONT_SIZE_SMALL)
                        .color(color),
                );
            });
            ui.add_space(8.0);
        });

        // ---- header ----
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.heading(
                egui::RichText::new(i18n::tr("Laser Trail"))
                    .size(FONT_SIZE_HEADER)
                    .strong()
                    .color(FG_DEFAULT),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.label(
                egui::RichText::new(
                    i18n::tr("Tune the laser projectile trails from laser-trail_tf2. The result is written to a normal preloader addon and installed at the top of the load order."),
                )
                .size(FONT_SIZE_SMALL)
                .color(FG_MUTED),
            );
        });
        ui.add_space(10.0);

        if let Some(error) = &self.laser_error {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(egui::RichText::new(i18n::tr(error)).color(DANGER));
            });
            return;
        }
        let Some(state) = self.laser_state.clone() else {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(egui::RichText::new(i18n::tr("Laser trail files are not loaded.")).color(WARNING));
            });
            return;
        };

        // Every slider shows the currently saved value. Apply converts absolute
        // slider targets into the relative operations required by the PCF editor.
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.vertical(|ui| {
                ui.set_max_width(760.0);
                ui.group(|ui| {
                    ui.strong(i18n::tr("Currently applied in PCF"));
                    ui.add_space(4.0);
                    egui::Grid::new("laser_current_settings")
                        .num_columns(2)
                        .spacing([24.0, 4.0])
                        .show(ui, |ui| {
                            ui.label(i18n::tr("Thickness"));
                            ui.label(i18n::trf(
                                "core {core:.3}; widest halo {widest:.3}",
                                &[
                                    ("core", state.core_radius.to_string()),
                                    ("widest", state.widest_radius.to_string()),
                                ],
                            ));
                            ui.end_row();

                            ui.label(i18n::tr("Trail length"));
                            ui.label(i18n::trf(
                                "{min:.3}–{max:.3} s; tail ≈ {units:.0} units",
                                &[
                                    ("min", state.lifetime_min.to_string()),
                                    ("max", state.lifetime_max.to_string()),
                                    ("units", (state.lifetime_max * lasertrail::ROCKET_SPEED).to_string()),
                                ],
                            ));
                            ui.end_row();

                            ui.label(i18n::tr("Brightness"));
                            ui.label(i18n::trf(
                                "core {core:.3}; halo {halo:.3}",
                                &[
                                    ("core", state.core_alpha.to_string()),
                                    ("halo", state.halo_alpha.to_string()),
                                ],
                            ));
                            ui.end_row();

                            ui.label(i18n::tr("Density"));
                            ui.label(i18n::trf("{rate:.3} particles/s", &[("rate", state.rate.to_string())]));
                            ui.end_row();

                            ui.label(i18n::tr("Colour"));
                            ui.horizontal(|ui| {
                                let color = egui::Color32::from_rgb(
                                    state.base_color[0],
                                    state.base_color[1],
                                    state.base_color[2],
                                );
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(18.0, 18.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(rect, 3.0, color);
                                ui.painter().rect_stroke(
                                    rect,
                                    3.0,
                                    egui::Stroke::new(1.0, FG_MUTED),
                                    egui::StrokeKind::Inside,
                                );
                                ui.label(format!(
                                    "#{:02X}{:02X}{:02X}",
                                    state.base_color[0], state.base_color[1], state.base_color[2]
                                ));
                            });
                            ui.end_row();
                        });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            i18n::tr("All controls show currently applied values read back from PCF. Change a value and press Apply; the PCFs are read back again so the sliders match what was saved."),
                        )
                        .size(FONT_SIZE_SMALL)
                        .color(FG_MUTED),
                    );
                });
            });
        });
        ui.add_space(10.0);

        let pending_scale = if state.widest_radius.is_finite()
            && state.widest_radius > 1e-4
            && self.laser_scale.is_finite()
        {
            self.laser_scale / state.widest_radius
        } else {
            1.0
        };

        egui::ScrollArea::vertical()
            .id_salt("laser_scroll")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.vertical(|ui| {
                        ui.set_max_width(760.0);

                        // ---- thickness ----
                        ui.add_space(6.0);
                        ui.heading(i18n::tr("Beam thickness (widest halo)"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Slider::new(&mut self.laser_scale, 0.05..=12.0)
                                    .step_by(0.01)
                                    .fixed_decimals(3)
                                    .text(i18n::tr("widest")),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.laser_scale)
                                    .speed(0.01)
                                    .range(0.05..=12.0)
                                    .fixed_decimals(3),
                            );
                        });
                        ui.label(
                            egui::RichText::new(i18n::trf(
                                "core {core:.3} → {core_target:.3}     halo {halo:.3} → {halo_target:.3}; pending scale {pending_scale:.3}×",
                                &[
                                    ("core", state.core_radius.to_string()),
                                    ("core_target", (state.core_radius * pending_scale).to_string()),
                                    ("halo", state.widest_radius.to_string()),
                                    ("halo_target", (state.widest_radius * pending_scale).to_string()),
                                    ("pending_scale", pending_scale.to_string()),
                                ],
                            ))
                            .color(FG_MUTED),
                        );

                        // ---- length ----
                        ui.add_space(10.0);
                        ui.heading(i18n::tr("Trail length"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Slider::new(&mut self.laser_lifetime, 0.5..=5.0)
                                    .step_by(0.05)
                                    .fixed_decimals(2)
                                    .text(i18n::tr("s")),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.laser_lifetime)
                                    .speed(0.05)
                                    .range(0.5..=5.0)
                                    .fixed_decimals(2)
                                    .suffix(i18n::tr(" s")),
                            );
                        });
                        let ratio = if state.lifetime_max > 0.0 {
                            (state.lifetime_min / state.lifetime_max).clamp(0.5, 1.0)
                        } else {
                            1.0 / 1.2
                        };
                        ui.label(
                            egui::RichText::new(i18n::trf(
                                "tail ≈ {units:.0} units ({meters:.0} m); lifetime {min:.2}–{max:.2} s at ~{speed:.0} u/s",
                                &[
                                    ("units", (self.laser_lifetime * lasertrail::ROCKET_SPEED).to_string()),
                                    ("meters", (self.laser_lifetime * lasertrail::ROCKET_SPEED / 39.37).to_string()),
                                    ("min", (self.laser_lifetime * ratio).to_string()),
                                    ("max", self.laser_lifetime.to_string()),
                                    ("speed", lasertrail::ROCKET_SPEED.to_string()),
                                ],
                            ))
                            .color(FG_MUTED),
                        );

                        // ---- brightness ----
                        ui.add_space(10.0);
                        ui.heading(i18n::tr("Brightness / glow (core)"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Slider::new(&mut self.laser_alpha, 0.0..=1.0)
                                    .step_by(0.01)
                                    .fixed_decimals(3),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.laser_alpha)
                                    .speed(0.01)
                                    .range(0.0..=1.0)
                                    .fixed_decimals(3),
                            );
                        });
                        let alpha_scale = if state.core_alpha > 1e-4 {
                            self.laser_alpha / state.core_alpha
                        } else {
                            1.0
                        };
                        ui.label(
                            egui::RichText::new(i18n::trf(
                                "core {core:.3} → {core_target:.3}     halo {halo:.3} → {halo_target:.3}; pending scale {alpha_scale:.3}×",
                                &[
                                    ("core", state.core_alpha.to_string()),
                                    ("core_target", self.laser_alpha.clamp(0.0, 1.0).to_string()),
                                    ("halo", state.halo_alpha.to_string()),
                                    ("halo_target", (state.halo_alpha * alpha_scale).min(1.0).to_string()),
                                    ("alpha_scale", alpha_scale.to_string()),
                                ],
                            ))
                            .color(FG_MUTED),
                        );

                        // ---- density ----
                        ui.add_space(10.0);
                        ui.heading(i18n::tr("Density (jitter)"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Slider::new(&mut self.laser_rate, 8.0..=128.0)
                                    .step_by(1.0)
                                    .fixed_decimals(0)
                                    .text(i18n::tr("particles/s")),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.laser_rate)
                                    .speed(1.0)
                                    .range(8.0..=128.0)
                                    .fixed_decimals(0),
                            );
                        });
                        ui.label(
                            egui::RichText::new(i18n::trf(
                                "currently {rate:.0}; lower is smoother, higher follows the path more closely (default 32)",
                                &[("rate", state.rate.to_string())],
                            ))
                            .color(FG_MUTED),
                        );

                        // ---- colour ----
                        ui.add_space(10.0);
                        ui.heading(i18n::tr("Colour"));
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgb(&mut self.laser_color);
                            ui.label(format!(
                                "#{:02X}{:02X}{:02X}",
                                self.laser_color[0], self.laser_color[1], self.laser_color[2]
                            ));
                            if ui.button(i18n::tr("as in file")).clicked() {
                                self.laser_color = state.base_color;
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for (name, rgb) in [
                                ("Red", [255u8, 60, 60]),
                                ("Blue", [60, 140, 255]),
                                ("Green", [80, 255, 120]),
                                ("Cyan", [60, 240, 255]),
                                ("Orange", [255, 150, 50]),
                                ("Purple", [150, 60, 255]),
                                ("White", [235, 240, 255]),
                            ] {
                                if ui
                                    .selectable_label(self.laser_color == rgb, i18n::tr(name))
                                    .clicked()
                                {
                                    self.laser_color = rgb;
                                }
                            }
                        });

                        // ---- rocket impact prediction ----
                        ui.add_space(10.0);
                        ui.heading(i18n::tr("Rocket impact prediction"));
                        ui.horizontal(|ui| {
                            let mut impact = self.laser_prediction;
                            if ui
                                .checkbox(
                                    &mut impact,
                                    i18n::tr("Show predicted impact point and explosion preview"),
                                )
                                .changed()
                            {
                                self.laser_prediction = impact;
                            }
                            let mut marker = self.laser_marker;
                            if ui
                                .checkbox(&mut marker, i18n::tr("Show rocket marker"))
                                .changed()
                            {
                                self.laser_marker = marker;
                            }
                        });
                        ui.label(
                            egui::RichText::new(i18n::tr(
                                "Traces the rocket path and previews the explosion at the impact point. Press Apply to rebuild the particle files.",
                            ))
                            .color(FG_MUTED),
                        );
                        ui.label(
                            egui::RichText::new(i18n::tr(
                                "The rocket marker is a spinning arrow drawn around the projectile.",
                            ))
                            .color(FG_MUTED),
                        );
                        ui.add_enabled_ui(self.laser_prediction, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(i18n::tr("Explosion ball size"));
                                ui.add(
                                    egui::Slider::new(&mut self.laser_ball_scale, 0.25..=3.0)
                                        .step_by(0.01)
                                        .fixed_decimals(2)
                                        .text("×"),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label(i18n::tr("Explosion ball colour"));
                                ui.color_edit_button_srgb(&mut self.laser_ball_color);
                                ui.label(format!(
                                    "#{:02X}{:02X}{:02X}",
                                    self.laser_ball_color[0],
                                    self.laser_ball_color[1],
                                    self.laser_ball_color[2]
                                ));
                            });
                        });

                        // ---- preview ----
                        ui.add_space(10.0);
                        ui.heading(i18n::tr("Preview"));
                        draw_laser_beam(
                            ui,
                            self.laser_color,
                            state.core_radius * pending_scale,
                            state.widest_radius * pending_scale,
                        );

                        // ---- layers ----
                        ui.add_space(10.0);
                        egui::CollapsingHeader::new(i18n::tr("Layers"))
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::Grid::new("laser_layers")
                                    .num_columns(5)
                                    .striped(true)
                                    .spacing([18.0, 4.0])
                                    .show(ui, |ui| {
                                        ui.strong(i18n::tr("Layer"));
                                        ui.strong(i18n::tr("Radius"));
                                        ui.strong(i18n::tr("Becomes"));
                                        ui.strong(i18n::tr("Alpha"));
                                        ui.strong(i18n::tr("Max"));
                                        ui.end_row();
                                        for layer in &state.layers {
                                            ui.label(&layer.name);
                                            ui.label(format!("{:.2}", layer.radius));
                                            ui.label(format!(
                                                "{:.2}",
                                                layer.radius * pending_scale
                                            ));
                                            ui.label(format!(
                                                "{:.2} → {:.2}",
                                                layer.alpha_start, layer.alpha_end
                                            ));
                                            ui.label(format!("{}", layer.max_particles));
                                            ui.end_row();
                                        }
                                    });
                            });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button(i18n::tr("Reset sliders")).clicked() {
                                self.laser_scale = state.widest_radius.max(1e-4);
                                self.laser_alpha = state.core_alpha.clamp(0.0, 1.0);
                                self.laser_lifetime = state.lifetime_max;
                                self.laser_rate = state.rate;
                                self.laser_color = state.base_color;
                                self.laser_prediction = self.laser_prediction_applied;
                                self.laser_marker = self.laser_marker_applied;
                                self.laser_ball_scale = self.laser_ball_scale_applied;
                                self.laser_ball_color = self.laser_ball_color_applied;
                                self.laser_status =
                                    i18n::tr("Sliders reset to the current file values.").to_string();
                            }
                            ui.label(
                                egui::RichText::new(i18n::trf(
                                    "Addon folder: {path}",
                                    &[("path", self.config.addons_dir.join(lasertrail::ADDON_FOLDER).display().to_string())],
                                ))
                                .size(FONT_SIZE_SMALL)
                                .color(FG_LIGHTER),
                            );
                        });
                        ui.add_space(20.0);
                    });
                });
            });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.heading(egui::RichText::new(i18n::tr("Settings")).size(FONT_SIZE_HEADER).strong().color(FG_DEFAULT));
        });
        egui::ScrollArea::vertical()
            .id_salt("settings_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
            ui.add_space(8.0);
            // profile group
            egui::CollapsingHeader::new(i18n::tr("Profile Settings")).default_open(true).show(ui, |ui| {
                let active_name = self.settings.active().map(|p| p.name.clone()).unwrap_or_default();
                ui.label(egui::RichText::new(i18n::trf("Current profile: {active_name}", &[("active_name", active_name.clone())])).color(FG_MUTED));
                ui.horizontal(|ui| {
                    if ui.button(i18n::tr("Edit Profile...")).clicked() {
                        self.open_edit_profile_dialog();
                    }
                    if ui.button(i18n::tr("Delete Profile")).clicked() {
                        if self.settings.profiles.len() <= 1 {
                            self.message_popup = Some((i18n::tr("Cannot Delete").to_string(), i18n::tr("You must have at least one profile.").to_string()));
                        } else {
                            self.confirm = Some(ConfirmDialog {
                                title: i18n::tr("Delete Profile").to_string(),
                                message: i18n::trf("Delete profile '{active_name}'? This cannot be undone.", &[("active_name", active_name.clone())]),
                                action: ConfirmAction::DeleteProfile(active_name.clone()),
                            });
                        }
                    }
                });
            });

            egui::CollapsingHeader::new(i18n::tr("Preloader Settings")).default_open(true).show(ui, |ui| {
                // checkboxes bound to active profile / settings
                let mut console = self.settings.active().map(|p| p.show_console_on_startup).unwrap_or(true);
                if ui.checkbox(&mut console, i18n::tr("Enable TF2 console on startup")).changed() {
                    if let Some(p) = self.active_profile_mut() { p.show_console_on_startup = console; }
                    self.save_settings();
                }
                let mut suppress = self.settings.suppress_update_notifications;
                if ui.checkbox(&mut suppress, i18n::tr("Suppress update notifications")).changed() {
                    self.settings.suppress_update_notifications = suppress;
                    self.save_settings();
                }
                let mut skip_popup = self.settings.skip_launch_options_popup;
                if ui.checkbox(&mut skip_popup, i18n::tr("Suppress launch options reminder")).changed() {
                    self.settings.skip_launch_options_popup = skip_popup;
                    self.save_settings();
                }
                let mut skip_cleanup = self.settings.skip_launch_options_cleanup_popup;
                if ui.checkbox(&mut skip_cleanup, i18n::tr("Suppress launch options cleanup reminder")).changed() {
                    self.settings.skip_launch_options_cleanup_popup = skip_cleanup;
                    self.save_settings();
                }
            });

            egui::CollapsingHeader::new(i18n::tr("Advanced")).default_open(false).show(ui, |ui| {
                let mut paint = self.settings.active().map(|p| p.disable_paint_colors).unwrap_or(false);
                if ui.checkbox(&mut paint, i18n::tr("Disable paint colors on cosmetics")).changed() {
                    if let Some(p) = self.active_profile_mut() { p.disable_paint_colors = paint; }
                    self.save_settings();
                }
                let mut mdl = self.settings.active().map(|p| p.fix_mdl_paths).unwrap_or(true);
                if ui.checkbox(&mut mdl, i18n::tr("Attempt to automatically fix broken models. Try disabling this first if something is broken!")).changed() {
                    if let Some(p) = self.active_profile_mut() { p.fix_mdl_paths = mdl; }
                    self.save_settings();
                }
                let mut skip_qp = self.settings.active().map(|p| p.skip_quickprecache).unwrap_or(false);
                if ui.checkbox(&mut skip_qp, i18n::tr("Skip QuickPrecache (advanced users only! May cause model unloading for map props!)")).changed() {
                    if let Some(p) = self.active_profile_mut() { p.skip_quickprecache = skip_qp; }
                    self.save_settings();
                }
            });

            egui::CollapsingHeader::new(i18n::tr("Recommended Mods")).default_open(false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(i18n::tr("Download cueki's Mods")).clicked() {
                        self.download_cueki_mods();
                    }
                    ui.label(egui::RichText::new(i18n::tr("TF2 particles + addons personally fixed to work with this preloader (~77 MB)")).color(FG_MUTED));
                });
            });

            egui::CollapsingHeader::new(i18n::tr("Restore")).default_open(false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let btn = egui::Button::new(egui::RichText::new(i18n::tr("Restore Game Files")).strong()).fill(DANGER);
                    let enabled = InstallService::is_modified(Some(&self.tf_path));
                    if ui.add_enabled(enabled && !self.processing, btn).clicked() {
                        self.confirm = Some(ConfirmDialog {
                            title: i18n::tr("Confirm Restore").to_string(),
                            message: i18n::trf(
    "This will revert all changes made to {name} by this app.\nAre you sure?",
    &[("name", self.settings.active().map(|p| p.name.clone()).unwrap_or_default())],
),
                            action: ConfirmAction::Restore,
                        });
                    }
                    ui.label(egui::RichText::new(i18n::tr("Remove all installed mods and restore the game to its original state.")).color(FG_MUTED));
                });
            });

            ui.add_space(12.0);
            ui.label(egui::RichText::new(i18n::trf("Version: {VERSION}", &[("VERSION", VERSION.to_string())])).color(FG_LIGHTER));
        });
    }

    fn download_cueki_mods(&mut self) {
        let config = self.config.clone();
        let (tx, rx) = channel::<Message>();
        self.processing = true;
        self.progress_title = i18n::tr("Downloading Mods").to_string();
        self.progress = 0;
        self.progress_message = i18n::tr("Downloading cueki's mods (~77 MB)...").to_string();
        self.progress_rx = Some(rx);
        std::thread::spawn(move || {
            match crate::core::download_mods::check_mods(&config, false) {
                Some(update) => {
                    match crate::core::download_mods::download_mods(&config, &update) {
                        Ok(()) => { let _ = tx.send(Message::Success(i18n::tr("cueki's mods have been successfully downloaded and installed!").to_string(), false)); }
                        Err(e) => { let _ = tx.send(Message::Error(i18n::trf("Failed to download mods: {e}", &[("e", e.to_string())]))); }
                    }
                }
                None => { let _ = tx.send(Message::Success(i18n::tr("cueki's mods are already installed and up to date!").to_string(), false)); }
            }
            let _ = tx.send(Message::Finished);
        });
    }

    fn open_addons_folder(&self) {
        if self.config.addons_dir.is_dir() {
            let _ = open::that(&self.config.addons_dir);
        }
    }

    fn sync_from_profile(&mut self) {
        self.sourcemod = self.settings.active().map(|p| p.sourcemod).unwrap_or(Sourcemods::Default);
        self.tf_path = self.settings.active().map(|p| p.game_path.clone()).unwrap_or_default();
        self.simple_particle_mode = self.settings.active().map(|p| p.simple_particle_mode).unwrap_or(true);
        self.matrix_selections = self.settings.active().map(|p| p.matrix_selections.clone()).unwrap_or_default();
        self.matrix_selections_simple = self.settings.active().map(|p| p.matrix_selections_simple.clone()).unwrap_or_default();
        self.load_order = self.settings.active().map(|p| p.addon_selections.clone()).unwrap_or_default();
        self.compvm_selections = self.settings.active().map(|p| p.compvm_selections.clone()).unwrap_or_default();
        if self.compvm_selections.is_empty() {
            self.compvm_selections = crate::core::compvm_data::default_selections();
        }
        self.compvm_preload_room = self.settings.active().map(|p| p.compvm_preload_room).unwrap_or(true);
        self.compvm_guide = None;
        self.load_addons();
        self.update_matrix();
    }

    // ---------- modals ----------

    fn first_time_setup_modal(&mut self, ctx: &egui::Context) {
        if !self.show_first_time_setup {
            return;
        }
        let mut open = true;
        egui::Window::new(i18n::tr("First Time Setup")).open(&mut open).collapsible(false).resizable(false).default_size([650.0, 580.0]).show(ctx, |ui| {
            ui.heading(i18n::tr("Welcome to the casual pre-loader!"));
            ui.add_space(8.0);
            ui.label(i18n::tr("Please select your Team Fortress 2 'tf' directory.\nThis is usually located in:\n• Steam/steamapps/common/Team Fortress 2/tf/"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.ftf_tf_path).hint_text(i18n::tr("Select your tf/ directory...")).desired_width(380.0));
                if ui.button(i18n::tr("Browse")).clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.ftf_tf_path = dir.to_string_lossy().to_string();
                        self.validate_ftf();
                    }
                }
            });
            if ui.button(i18n::tr("Auto-Detect TF2 Installation")).clicked() {
                match crate::core::sourcemod::auto_detect_sourcemod(Sourcemods::Tf2) {
                    Ok(p) => {
                        self.ftf_tf_path = p.to_string_lossy().to_string();
                        self.validate_ftf();
                    }
                    Err(_) => {
                        self.ftf_validation = i18n::tr("Could not automatically detect TF2 installation.").to_string();
                    }
                }
            }
            let validation_ok = self.ftf_validation == i18n::tr("Valid Source mod directory detected!");
            ui.label(egui::RichText::new(i18n::tr(&self.ftf_validation)).color(if validation_ok { SUCCESS } else { DANGER }));
            ui.add_space(8.0);
            // import
            ui.collapsing(i18n::tr("Import Previous Settings"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(i18n::tr("Previous userdata folder:"));
                    if ui.button(i18n::tr("Browse")).clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.ftf_import_path = Some(dir);
                        }
                    }
                });
                if let Some(p) = &self.ftf_import_path {
                    ui.label(p.to_string_lossy());
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("Cancel")).clicked() {
                    self.show_first_time_setup = false;
                }
                let can_finish = !self.ftf_tf_path.is_empty() && std::path::Path::new(&self.ftf_tf_path).is_dir();
                if ui.add_enabled(can_finish, egui::Button::new(i18n::tr("Finish Setup"))).clicked() {
                    self.finish_first_time_setup();
                }
            });
        });
        if !open {
            self.show_first_time_setup = false;
        }
    }

    fn validate_ftf(&mut self) {
        let path = PathBuf::from(&self.ftf_tf_path);
        if !path.is_dir() {
            self.ftf_validation = i18n::tr("Directory does not exist!").to_string();
        } else if !path.join("gameinfo.txt").is_file() {
            self.ftf_validation = i18n::tr("gameinfo.txt not found - this doesn't appear to be a valid Source mod directory").to_string();
        } else {
            self.ftf_validation = i18n::tr("Valid Source mod directory detected!").to_string();
        }
    }

    fn finish_first_time_setup(&mut self) {
        let tf_dir = match crate::core::sourcemod::diagnose_game_directory(Some(&PathBuf::from(self.ftf_tf_path.trim()))) {
            Ok(p) => p,
            Err(reason) => {
                self.message_popup = Some((i18n::tr("Invalid Directory").to_string(), i18n::trf("The selected TF2 directory is not valid.\n\n{reason}", &[("reason", reason.to_string())])));
                return;
            }
        };
        if let Some(import_path) = self.ftf_import_path.clone() {
            let _ = crate::core::setup::import_userdata(&self.config, &import_path);
            self.settings = Settings::load(&self.config.app_settings_file);
            self.addon_metadata = settings::load_addon_metadata(&self.config.addon_metadata_file);
        } else {
            self.settings.create_profile(Sourcemods::Default.name(), tf_dir.clone(), Sourcemods::Default, true);
        }
        self.settings.done_initial_setup = true;
        self.save_settings();
        self.show_first_time_setup = false;
        self.tf_path = tf_dir;
        self.sync_from_profile();
    }

    fn open_new_profile_dialog(&mut self) {
        self.profile_dialog_editing = None;
        self.profile_dialog_name = String::new();
        self.profile_dialog_path = String::new();
        self.profile_dialog_sourcemod = i18n::tr("Team Fortress 2").to_string();
        self.show_profile_dialog = true;
    }

    fn open_edit_profile_dialog(&mut self) {
        if let Some(active) = self.settings.active().cloned() {
            self.profile_dialog_editing = Some(active.name.clone());
            self.profile_dialog_name = active.name.clone();
            self.profile_dialog_path = active.game_path.to_string_lossy().to_string();
            self.profile_dialog_sourcemod = active.sourcemod.full_name().to_string();
            self.show_profile_dialog = true;
        }
    }

    fn profile_modal(&mut self, ctx: &egui::Context) {
        if !self.show_profile_dialog {
            return;
        }
        let mut open = true;
        let title = if self.profile_dialog_editing.is_some() { i18n::tr("Edit Profile") } else { i18n::tr("New Profile") };
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(i18n::tr("Profile Name:"));
            ui.add(egui::TextEdit::singleline(&mut self.profile_dialog_name).hint_text(i18n::tr("e.g. Main, Testing, Competitive...")).desired_width(400.0));
            ui.label(i18n::tr("Sourcemod (For auto detection, optional):"));
            ui.add(egui::TextEdit::singleline(&mut self.profile_dialog_sourcemod).hint_text(i18n::tr("e.g. Team Fortress 2...")).desired_width(400.0));
            ui.label(i18n::tr("Game Directory:"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.profile_dialog_path).hint_text(i18n::tr("Select game directory containing gameinfo.txt...")).desired_width(320.0));
                if ui.button(i18n::tr("Browse...")).clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.profile_dialog_path = dir.to_string_lossy().to_string();
                    }
                }
            });
            if ui.button(i18n::tr("Auto-Detect")).clicked() {
                let sm = get_sourcemod(Some(&self.profile_dialog_sourcemod)).unwrap_or(Sourcemods::Default);
                if let Ok(p) = crate::core::sourcemod::auto_detect_sourcemod(sm) {
                    self.profile_dialog_path = p.to_string_lossy().to_string();
                }
            }
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("Cancel")).clicked() {
                    self.show_profile_dialog = false;
                }
                if ui.button(i18n::tr("Save")).clicked() {
                    self.save_profile_dialog();
                }
            });
        });
        if !open {
            self.show_profile_dialog = false;
        }
    }

    fn save_profile_dialog(&mut self) {
        let name = self.profile_dialog_name.trim().to_string();
        if name.is_empty() {
            self.message_popup = Some((i18n::tr("Validation Error").to_string(), i18n::tr("Please enter a profile name.").to_string()));
            return;
        }
        let game_path = PathBuf::from(&self.profile_dialog_path);
        let sourcemod = get_sourcemod(Some(&self.profile_dialog_sourcemod)).unwrap_or(Sourcemods::Default);
        if let Some(editing) = self.profile_dialog_editing.clone() {
            // update profile
            if let Some(profile) = self.settings.profiles.get_mut(&editing) {
                profile.game_path = game_path;
                profile.sourcemod = sourcemod;
                // rename
                if name != editing {
                    let mut profile = self.settings.profiles.remove(&editing).unwrap();
                    profile.name = name.clone();
                    self.settings.profiles.insert(name.clone(), profile);
                    if self.settings.active_profile.as_deref() == Some(editing.as_str()) {
                        self.settings.active_profile = Some(name);
                    }
                }
            }
            self.save_settings();
            self.sync_from_profile();
        } else {
            let name = self.settings.create_profile(&name, game_path, sourcemod, true);
            self.save_settings();
            self.sync_from_profile();
            let _ = name;
        }
        self.show_profile_dialog = false;
    }

    // ---------- mod.json editor ----------

    fn open_modjson_editor(&mut self, info: &AddonInfo) {
        self.modjson_addon = Some(info.file_path.clone());
        self.modjson_name = info.addon_name.clone();
        self.modjson_type = info.type_.clone();
        self.modjson_version = info.version.clone().unwrap_or_default();
        self.modjson_description = info.description.clone();
        self.modjson_gamebanana = info.gamebanana_link.clone().unwrap_or_default();
        self.modjson_color = info.color.clone().unwrap_or_default();
        self.modjson_contents = info.contents.clone();
        self.show_modjson_editor = true;
    }

    fn modjson_modal(&mut self, ctx: &egui::Context) {
        if !self.show_modjson_editor {
            return;
        }
        let mut open = true;
        egui::Window::new(i18n::trf("Edit {name}", &[("name", self.modjson_addon.clone().unwrap_or_default())])).open(&mut open).collapsible(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(i18n::tr("Addon Name:"));
                ui.add(egui::TextEdit::singleline(&mut self.modjson_name).desired_width(350.0));
            });
            ui.horizontal(|ui| {
                ui.label(i18n::tr("Type:"));
                egui::ComboBox::from_id_salt("modjson_type").selected_text(i18n::tr(&self.modjson_type)).show_ui(ui, |ui| {
                    for t in ["Skin", "Model", "Texture", "Misc", "Animation", "Experimental", "HUD", "Sound"] {
                        ui.selectable_value(&mut self.modjson_type, t.to_string(), i18n::tr(t));
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(i18n::tr("Color (optional):"));
                ui.add(egui::TextEdit::singleline(&mut self.modjson_color).hint_text(i18n::tr("#RRGGBB")).desired_width(120.0));
            });
            ui.horizontal(|ui| {
                ui.label(i18n::tr("Version:"));
                ui.add(egui::TextEdit::singleline(&mut self.modjson_version));
            });
            ui.label(i18n::tr("Description:"));
            ui.add(egui::TextEdit::multiline(&mut self.modjson_description).desired_rows(3));
            ui.horizontal(|ui| {
                ui.label(i18n::tr("GameBanana Link:"));
                ui.add(egui::TextEdit::singleline(&mut self.modjson_gamebanana).hint_text(i18n::tr("https://gamebanana.com/mods/...")).desired_width(300.0));
            });
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("Cancel")).clicked() {
                    self.show_modjson_editor = false;
                }
                if ui.button(i18n::tr("Save")).clicked() {
                    self.save_modjson();
                }
            });
        });
        if !open {
            self.show_modjson_editor = false;
        }
    }

    fn save_modjson(&mut self) {
        let Some(folder_name) = self.modjson_addon.clone() else { return };
        let mod_json_path = self.config.addons_dir.join(&folder_name).join("mod.json");
        let mut updated = serde_json::json!({
            "addon_name": self.modjson_name,
            "type": self.modjson_type,
            "version": self.modjson_version,
            "description": self.modjson_description,
            "gamebanana_link": self.modjson_gamebanana,
        });
        let color = self.modjson_color.trim();
        if !color.is_empty() && color.starts_with('#') {
            updated["color"] = serde_json::Value::String(color.to_string());
        }
        if !self.modjson_contents.is_empty() {
            updated["contents"] = serde_json::json!(self.modjson_contents);
        }
        if let Some(parent) = mod_json_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&mod_json_path, serde_json::to_string_pretty(&updated).unwrap_or_default()).is_ok() {
            self.show_modjson_editor = false;
            self.load_addons();
        }
    }

    fn export_modal(&mut self, ctx: &egui::Context) {
        if !self.show_export_dialog {
            return;
        }
        let mut open = true;
        egui::Window::new(i18n::trf("Export {name}", &[("name", self.export_addon.clone().unwrap_or_default())])).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(i18n::tr("VPK filename:"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.export_name).desired_width(300.0));
                ui.label(i18n::tr(".vpk"));
            });
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("Cancel")).clicked() {
                    self.show_export_dialog = false;
                }
                if ui.button(i18n::tr("Export")).clicked() {
                    self.do_export_vpk();
                }
            });
        });
        if !open {
            self.show_export_dialog = false;
        }
    }

    fn do_export_vpk(&mut self) {
        let Some(folder_name) = self.export_addon.clone() else { return };
        let addon_dir = self.config.addons_dir.join(&folder_name);
        let vpk_name = self.export_name.clone();
        if vpk_name.is_empty() {
            return;
        }
        let exports_dir = self.config.mods_dir.join("exports");
        let _ = std::fs::create_dir_all(&exports_dir);
        let _ = std::fs::create_dir_all(&addon_dir);
        let vpk_path = exports_dir.join(vpk_name);
        let total_size = crate::core::fsutil::total_size(&addon_dir);
        let split_size = if total_size >= MOD_EXPORT_VPK_SPLIT_SIZE { Some(MOD_EXPORT_VPK_SPLIT_SIZE) } else { None };
        if crate::core::vpk::create_vpk(&addon_dir, &vpk_path, split_size) {
            let _ = open::that(&exports_dir);
            self.show_export_dialog = false;
        } else {
            self.message_popup = Some((i18n::tr("Export Failed").to_string(), i18n::tr("Failed to create VPK file.").to_string()));
        }
    }

    fn confirm_modal(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.confirm.clone() else { return };
        let mut action = None;
        egui::Window::new(i18n::tr(&dialog.title)).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(i18n::tr(&dialog.message));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("Yes")).clicked() {
                    action = Some(true);
                }
                if ui.button(i18n::tr("No")).clicked() {
                    action = Some(false);
                }
            });
        });
        if let Some(yes) = action {
            self.confirm = None;
            if yes {
                self.execute_confirm_action(dialog.action);
            }
        }
    }

    fn execute_confirm_action(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::DeselectAllParticles => {
                self.matrix_selections.clear();
                self.matrix_selections_simple.clear();
                if let Some(p) = self.active_profile_mut() {
                    p.matrix_selections.clear();
                    p.matrix_selections_simple.clear();
                }
                self.save_settings();
            }
            ConfirmAction::DeselectAllAddons => {
                self.load_order.clear();
                self.set_addon_selections_from_load_order();
            }
            ConfirmAction::DeleteParticles(mod_name) => {
                let _ = crate::core::particles::delete_particle_mods(&self.config, &[mod_name.clone()]);
                // prune
                let name_vec = vec![mod_name];
                self.matrix_selections = prune_selections(&self.matrix_selections, &name_vec);
                self.matrix_selections_simple = prune_selections(&self.matrix_selections_simple, &name_vec);
                self.update_matrix();
            }
            ConfirmAction::DeleteAddons(names) => {
                let service = AddonService::new(&self.config);
                let mut metadata = self.addon_metadata.clone();
                // map display -> folder
                let folders: Vec<String> = names.iter().map(|n| self.addon_name_mapping.get(n).cloned().unwrap_or_else(|| n.clone())).collect();
                let _ = service.delete_addons(&folders, &mut metadata);
                self.addon_metadata = metadata;
                self.save_addon_metadata();
                for n in &names {
                    self.load_order.retain(|x| x != n);
                    if let Some(p) = self.active_profile_mut() {
                        p.addon_selections.retain(|x| x != n);
                    }
                }
                self.save_settings();
                self.load_addons();
            }
            ConfirmAction::DeleteProfile(name) => {
                self.settings.delete_profile(&name);
                self.save_settings();
                self.sync_from_profile();
            }
            ConfirmAction::NoAddonsSelected => {
                // proceed with empty selection
                let selected_addons = self.get_selected_addons_for_install();
                self.do_install(selected_addons);
            }
            ConfirmAction::Restore => {
                self.start_restore();
            }
            ConfirmAction::UninstallCompVm => {
                self.start_compvm_uninstall();
            }
            ConfirmAction::ResetLaserTrail => {
                self.start_laser_reset();
            }
            ConfirmAction::UninstallLaserTrail => {
                self.start_laser_uninstall();
            }
            ConfirmAction::Unchecked => {}
        }
    }

    fn progress_modal(&mut self, ctx: &egui::Context) {
        if !self.processing {
            return;
        }
        egui::Window::new(i18n::tr(&self.progress_title)).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).default_size([300.0, 100.0]).show(ctx, |ui| {
            let mut p = self.progress;
            ui.add(egui::ProgressBar::new((p.clamp(0, 100) as f32) / 100.0).text(format!("{p}%")));
            ui.label(i18n::tr(&self.progress_message));
            if ui.button(i18n::tr("Cancel")).clicked() {
                self.cancel_flag.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            p = self.progress;
            let _ = p;
        });
    }

    fn message_modal(&mut self, ctx: &egui::Context) {
        let Some((title, message)) = self.message_popup.clone() else { return };
        let mut action = None;
        egui::Window::new(i18n::tr(&title)).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(i18n::tr(&message));
            ui.add_space(8.0);
            if ui.button(i18n::tr("OK")).clicked() {
                action = Some(true);
            }
        });
        if action.is_some() {
            self.message_popup = None;
        }
    }

    fn update_modal(&mut self, ctx: &egui::Context) {
        if !self.show_update_dialog || self.update_info.is_empty() {
            return;
        }
        let mut action = None;
        let update = self.update_info[0].clone();
        let update_title = i18n::trf("Update Available: {name}", &[("name", update.release.tag_name.clone())]);
        egui::Window::new(update_title).collapsible(false).resizable(false).default_size([500.0, 400.0]).show(ctx, |ui| {
            ui.strong(i18n::tr("Release Notes:"));
            egui::ScrollArea::vertical()
                .id_salt("update_notes_scroll")
                .max_height(150.0)
                .show(ui, |ui| {
                ui.label(update.release.body.clone().unwrap_or_else(|| i18n::tr("No release notes available").to_string()));
            });
            ui.horizontal(|ui| {
                if ui.button(i18n::tr("Skip This Version")).clicked() {
                    action = Some(0);
                }
                if ui.button(i18n::tr("Remind Me Later")).clicked() {
                    action = Some(1);
                }
                if ui.button(i18n::tr("Update Now")).clicked() {
                    action = Some(2);
                }
            });
        });
        if let Some(a) = action {
            self.show_update_dialog = false;
            match a {
                0 => {
                    self.settings.skipped_update_version = Some(self.update_info.last().unwrap().version.clone());
                    self.save_settings();
                }
                1 => {}
                2 => {
                    let updates = self.update_info.clone();
                    let config = self.config.clone();
                    std::thread::spawn(move || {
                        crate::core::auto_updater::perform_updates(&config, &updates);
                    });
                    self.message_popup = Some((i18n::tr("Update").to_string(), i18n::tr("Update started; please restart the application.").to_string()));
                }
                _ => {}
            }
        }
    }
}

// ---------- helpers ----------

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn mod_type_color(addon_type: &str, custom: Option<&str>) -> egui::Color32 {
    if let Some(c) = custom {
        if c.starts_with('#') {
            if let Some(color) = parse_hex_color(c) {
                return color;
            }
        }
    }
    let name = addon_type.to_lowercase();
    let hex = MOD_TYPE_COLORS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c).unwrap_or("#757575");
    parse_hex_color(hex).unwrap_or(egui::Color32::GRAY)
}

fn parse_hex_color(s: &str) -> Option<egui::Color32> {
    let s = s.trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some(egui::Color32::from_rgb(r, g, b))
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
        Some(egui::Color32::from_rgb(r, g, b))
    } else {
        None
    }
}

fn load_mod_urls(config: &Config) -> HashMap<String, String> {
    let path = config.mod_urls_file();
    if let Ok(content) = std::fs::read_to_string(path) {
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        HashMap::new()
    }
}

// unused import keep










/// custom checkbox with visible border + contrasting check (avoids blending with background)
fn matrix_checkbox(ui: &mut egui::Ui, checked: &mut bool) -> egui::Response {
    let size = egui::vec2(18.0, 18.0);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let bg = if *checked { PRIMARY } else { KBD_BG };
        ui.painter().rect_filled(rect.shrink(1.0), 3.0, bg);
        ui.painter().rect_stroke(rect.shrink(1.0), 3.0, egui::Stroke::new(1.5, FG_LIGHTER), egui::StrokeKind::Inside);
        if *checked {
            let stroke = egui::Stroke::new(2.0, egui::Color32::WHITE);
            let c = rect.center();
            ui.painter().line_segment([egui::pos2(c.x - 5.0, c.y), egui::pos2(c.x - 1.5, c.y + 4.0)], stroke);
            ui.painter().line_segment([egui::pos2(c.x - 1.5, c.y + 4.0), egui::pos2(c.x + 5.0, c.y - 4.0)], stroke);
        }
        let _ = visuals;
    }
    response
}


