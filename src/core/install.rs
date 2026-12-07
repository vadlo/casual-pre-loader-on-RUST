//! `core.services.install` — InstallService.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::backup_manager::{prepare_working_copy, EMBEDDED_QUICKPRECACHE_VPK};
use super::config::Config;
use super::constants::*;
use super::file_handler::{copy_config_files, generate_config, FileHandler};
use super::file_processors::{check_game_type, game_type, get_from_custom_dir, initialize_pcf};
use super::mdl::{relocate_mdl_paths, FileOrigin};
use super::paint::{disable_paints, enable_paints};
use super::pcf::{extract_elements, update_materials, PcfFile};
use super::pcf::{check_parents, remove_duplicate_elements};
use super::pcf_rebuild::load_particle_system_map;
use super::quickprecache::{make_precache_list, QuickPrecache};
use super::skybox::{handle_skybox_mods, restore_particle_files, restore_skybox_files};
use super::sound::process_temp_sound_mods;
use super::sourcemod::Sourcemods;
use super::vmt_gen::generate_missing_vmt_files;
use super::vpk::{create_vpk, get_vpk_name, VpkFile};
use super::vgui_preload::{generate_vgui_preload, patch_mainmenuoverride};

pub type ProgressCallback = Box<dyn Fn(i32, &str) + Send>;

pub struct InstallService {
    pub config: Config,
    pub cancel_requested: Arc<AtomicBool>,
}

pub struct InstallOptions {
    pub disable_paint_colors: bool,
    pub show_console_on_startup: bool,
    pub fix_mdl_paths: bool,
    pub skip_quickprecache: bool,
    pub sourcemod: Sourcemods,
}

impl InstallService {
    pub fn new(config: Config) -> InstallService {
        InstallService { config, cancel_requested: Arc::new(AtomicBool::new(false)) }
    }

    pub fn request_cancel(&self) {
        self.cancel_requested.store(true, Ordering::SeqCst);
    }

    fn check_cancelled(&self) -> Result<(), String> {
        if self.cancel_requested.load(Ordering::SeqCst) {
            Err("Installation cancelled by user".to_string())
        } else {
            Ok(())
        }
    }

    pub fn is_modified(tf_path: Option<&Path>) -> bool {
        let Some(tf_path) = tf_path else { return false };
        let gameinfo_path = tf_path.join("gameinfo.txt");
        if gameinfo_path.is_file() {
            check_game_type(&gameinfo_path)
        } else {
            false
        }
    }

    pub fn cleanup_huds(custom_dir: &Path) {
        let mut items_to_delete = Vec::new();
        if let Ok(rd) = std::fs::read_dir(custom_dir) {
            for item in rd.flatten() {
                let item = item.path();
                if item.is_dir() && !item.file_name().map(|n| n.to_string_lossy().starts_with('_')).unwrap_or(true) {
                    let mod_json = item.join("mod.json");
                    if mod_json.exists() {
                        if let Ok(content) = std::fs::read_to_string(&mod_json) {
                            if let Ok(serde_json::Value::Object(mod_info)) = serde_json::from_str::<serde_json::Value>(&content) {
                                let is_hud = mod_info.get("type").and_then(|v| v.as_str()).map(|s| s.to_lowercase() == "hud").unwrap_or(false);
                                let preloader_installed = mod_info.get("preloader_installed").and_then(|v| v.as_bool()).unwrap_or(false);
                                if is_hud && preloader_installed {
                                    items_to_delete.push(item.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
        for item in items_to_delete {
            let _ = super::fsutil::delete(&item, true);
        }
    }

    /// `apply_particle_selections` callback — we take selected particles directly.
    pub fn install(
        &self,
        tf_path: &Path,
        selected_addons: &[String],
        mut on_progress: Option<ProgressCallback>,
        selected_particles: Option<&HashMap<String, String>>,
        opts: &InstallOptions,
    ) -> Result<(), String> {
        let config = &self.config;
        let cancel = self.cancel_requested.clone();
        cancel.store(false, Ordering::SeqCst);

        let mut progress = |pct: i32, msg: &str| {
            if let Some(cb) = on_progress.as_mut() {
                cb(pct, msg);
            }
        };

        let result = self.install_inner(
            tf_path,
            selected_addons,
            &mut progress,
            selected_particles,
            opts,
            &cancel,
        );

        // `finally: prepare_working_copy()`
        prepare_working_copy(config);
        result
    }

    fn install_inner(
        &self,
        tf_path: &Path,
        selected_addons: &[String],
        progress: &mut dyn FnMut(i32, &str),
        selected_particles: Option<&HashMap<String, String>>,
        opts: &InstallOptions,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        let config = &self.config;
        let is_tf2 = opts.sourcemod.is_tf2();
        macro_rules! check_cancel {
            () => {
                if cancel.load(Ordering::SeqCst) {
                    return Err("Installation cancelled by user".to_string());
                }
            };
        }

        let mut file_handler: Option<FileHandler> = None;
        let mut base_default_pcf: Option<PcfFile> = None;
        let mut base_default_parents: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut base_default_name = String::new();

        if is_tf2 {
            let working_vpk_path = tf_path.join(get_vpk_name(tf_path));
            if !super::fsutil::check_writable(&working_vpk_path) {
                return Err(format!("Please close {} before installing.", opts.sourcemod.full_name()));
            }
            file_handler = Some(FileHandler::new(config, &working_vpk_path));
            let (p, parents) = initialize_pcf(&config.temp_to_be_referenced_dir).map_err(|e| e.to_string())?;
            base_default_name = p.input_file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            base_default_pcf = Some(p);
            base_default_parents = parents;
        }
        progress(0, &super::i18n::tr("Installing addons..."));

        // ---- collect files to copy ----
        let mut total_files = 0usize;
        let mut files_to_copy: Vec<(PathBuf, PathBuf, usize)> = Vec::new(); // (src, addon_dir, addon_index)
        let mut hud_addons: HashMap<String, PathBuf> = HashMap::new();

        for (addon_index, addon_path) in selected_addons.iter().enumerate() {
            let addon_dir = config.addons_dir.join(addon_path);
            if addon_dir.exists() && addon_dir.is_dir() {
                let mod_json_path = addon_dir.join("mod.json");
                if mod_json_path.exists() {
                    if let Ok(content) = std::fs::read_to_string(&mod_json_path) {
                        if let Ok(serde_json::Value::Object(mod_info)) = serde_json::from_str::<serde_json::Value>(&content) {
                            let is_hud = mod_info.get("type").and_then(|v| v.as_str()).map(|s| s.to_lowercase() == "hud").unwrap_or(false);
                            if is_hud {
                                let key = addon_path.to_lowercase();
                                if hud_addons.get(&key).is_none() {
                                    hud_addons.insert(key, addon_dir.clone());
                                    continue;
                                } else {
                                    return Err(format!(
                                        "There are 2 mods that have directory names which resolve to the same case-insensitive name:\n'{}'\n'{}'",
                                        hud_addons[&key].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                                        addon_dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
                                    ));
                                }
                            }
                        }
                    }
                }
                for src_path in super::fsutil::walk_files(&addon_dir) {
                    let name = src_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    if name != "mod.json" && name != "sound.cache" {
                        let rel_path = super::fsutil::relpath(&src_path, &addon_dir);
                        let parts: Vec<String> = rel_path.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
                        if parts.first().map(|p| p == "scripts").unwrap_or(false)
                            && parts.len() >= 2
                            && name.to_lowercase().contains("sound")
                            && src_path.extension().map(|e| e == "txt").unwrap_or(false)
                        {
                            continue;
                        }
                        total_files += 1;
                        files_to_copy.push((src_path, addon_dir.clone(), addon_index));
                    }
                }
            }
        }

        check_cancel!();

        let custom_dir = tf_path.join("custom");
        let _ = std::fs::create_dir_all(&custom_dir);

        if is_tf2 {
            Self::cleanup_huds(&custom_dir);
            for (addon_name, addon_dir) in &hud_addons {
                let hud_dest = custom_dir.join(addon_name);
                if hud_dest.exists() {
                    continue;
                }
                let _ = super::fsutil::copytree(addon_dir, &hud_dest);
                let hud_mod_json = hud_dest.join("mod.json");
                if hud_mod_json.exists() {
                    if let Ok(content) = std::fs::read_to_string(&hud_mod_json) {
                        if let Ok(serde_json::Value::Object(mut mod_info)) = serde_json::from_str::<serde_json::Value>(&content) {
                            mod_info.insert("preloader_installed".to_string(), serde_json::Value::Bool(true));
                            let _ = std::fs::write(&hud_mod_json, serde_json::to_string_pretty(&mod_info).unwrap_or_default());
                        }
                    }
                }
            }
        }

        check_cancel!();

        if is_tf2 {
            restore_skybox_files(config, tf_path);
            restore_particle_files(config, tf_path);
            enable_paints(config, tf_path);
        }

        check_cancel!();

        // apply particle selections
        if let Some(selections) = selected_particles {
            super::pcf_path_walk::apply_particle_selections(config, selections);
        }

        let mut file_origin: FileOrigin = HashMap::new();

        if !files_to_copy.is_empty() {
            let progress_range = 25;
            let completed_base = total_files;
            let mut completed_files = 0usize;
            progress(10, &super::i18n::trf(
                    "Installing addons... ({done}/{total} files)",
                    &[("done", "0".to_string()), ("total", total_files.to_string())],
                ));
            for (src_path, addon_dir, addon_index) in &files_to_copy {
                check_cancel!();
                let rel_path = super::fsutil::relpath(src_path, addon_dir);
                let dest_path = if src_path.extension().map(|e| e.to_string_lossy().to_lowercase() == "pcf").unwrap_or(false) {
                    // PCFs are patched into `particles/<name>.pcf` in the working
                    // VPK. Flatten them in `files_to_copy` order so addon load
                    // order, not directory traversal order, decides overrides.
                    let name = src_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    config.temp_to_be_patched_dir.join(name)
                } else {
                    config.temp_to_be_vpk_dir.join(&rel_path)
                };
                let _ = super::fsutil::copyfile(src_path, &dest_path);
                file_origin.insert(dest_path, *addon_index);
                completed_files += 1;
                let current_progress = 10 + ((completed_files * progress_range) / completed_base.max(1)) as i32;
                progress(current_progress, &super::i18n::trf(
                    "Installing addons... ({done}/{total} files)",
                    &[("done", completed_files.to_string()), ("total", total_files.to_string())],
                ));
            }

            if is_tf2 {
                progress(35, "Processing sound mods...");
                let backup_scripts_dir = config.backup_dir.join("scripts");
                let mut vpk_paths: Vec<PathBuf> = Vec::new();
                let misc_vpk = tf_path.join("tf2_sound_misc_dir.vpk");
                if misc_vpk.exists() {
                    vpk_paths.push(misc_vpk);
                }
                for v in super::fnmatch::glob(tf_path, "tf2_sound_vo_*_dir.vpk") {
                    vpk_paths.push(v);
                }
                if let Some(sound_result) = process_temp_sound_mods(&config.temp_to_be_vpk_dir, &backup_scripts_dir, &vpk_paths) {
                    progress(50, &sound_result.message);
                }
            }

            check_cancel!();

            if is_tf2 {
                handle_skybox_mods(config, &config.temp_to_be_vpk_dir, tf_path);
            }

            if is_tf2 && opts.disable_paint_colors {
                progress(52, "Disabling paint colors...");
                disable_paints(config, tf_path);
            }
        }

        if is_tf2 {
            let particle_map = load_particle_system_map(&config.particle_system_map_file()).map_err(|e| e.to_string())?;
            let duplicate_effects = ["item_fx.pcf", "halloween.pcf", "bigboom.pcf", "dirty_explode.pcf"];
            for duplicate_effect in duplicate_effects {
                let target_path = config.temp_to_be_patched_dir.join(duplicate_effect);
                if !target_path.exists() {
                    let source_path = config.temp_to_be_referenced_dir.join(duplicate_effect);
                    if let Some(parent) = target_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if source_path.exists() {
                        let key = format!("particles/{duplicate_effect}");
                        let names = particle_map.get(&key).cloned().unwrap_or_default();
                        if let Ok(src_pcf) = PcfFile::load(&source_path) {
                            let _ = extract_elements(&src_pcf, &names).save(&target_path);
                        }
                    }
                }
            }

            // blood_trail.pcf -> npc_fx.pcf
            let blood_trail = config.temp_to_be_patched_dir.join("blood_trail.pcf");
            if blood_trail.exists() {
                let _ = super::fsutil::move_path(&blood_trail, &config.temp_to_be_patched_dir.join("npc_fx.pcf"));
            }

            let mut particle_files = super::fnmatch::glob(&config.temp_to_be_patched_dir, "*.pcf");
            particle_files.retain(|p| p.is_file());
            let dx8_files = particle_files.iter().filter(|p| p.file_stem().map(|s| DX8_LIST.contains(&s.to_string_lossy().as_ref())).unwrap_or(false)).count();
            let total_pcf = particle_files.len() + dx8_files;
            let start_progress = 55;
            let progress_range = 25;
            let mut completed_files = 0usize;
            progress(start_progress, &super::i18n::trf(
                    "Processing particle files... ({done}/{total})",
                    &[("done", "0".to_string()), ("total", total_pcf.to_string())],
                ));

            let base_default_pcf_ref = base_default_pcf.as_ref().unwrap();
            let fh = file_handler.as_ref().unwrap();

            for pcf_file in &particle_files {
                check_cancel!();
                let base_name = pcf_file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let mut mod_pcf = match PcfFile::load(pcf_file) {
                    Ok(p) => p,
                    Err(_) => continue,
                };

                if base_name != base_default_name && check_parents(&mod_pcf, &base_default_parents) {
                    continue;
                }
                if base_name == base_default_name {
                    mod_pcf = update_materials(base_default_pcf_ref, &mod_pcf);
                }
                let mut processed_pcf = mod_pcf;
                remove_duplicate_elements(&mut processed_pcf);

                let stem = pcf_file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                if DX8_LIST.contains(&stem.as_str()) {
                    let dx_80_name = format!("{stem}_dx80.pcf");
                    fh.process_file_pcf(&dx_80_name, &processed_pcf);
                    completed_files += 1;
                    let current_progress = start_progress + ((completed_files * progress_range) / total_pcf.max(1)) as i32;
                    progress(current_progress, &super::i18n::trf(
                    "Processing particle files... ({done}/{total})",
                    &[("done", completed_files.to_string()), ("total", total_pcf.to_string())],
                ));
                }

                fh.process_file_pcf(&base_name, &processed_pcf);
                let _ = std::fs::remove_file(pcf_file);
                completed_files += 1;
                let current_progress = start_progress + ((completed_files * progress_range) / total_pcf.max(1)) as i32;
                progress(current_progress, &super::i18n::trf(
                    "Processing particle files... ({done}/{total})",
                    &[("done", completed_files.to_string()), ("total", total_pcf.to_string())],
                ));
            }
        } else {
            // non-TF2: move pcfs into temp_to_be_vpk/particles
            let mut particle_files = super::fnmatch::glob(&config.temp_to_be_patched_dir, "*.pcf");
            particle_files.retain(|p| p.is_file());
            if !particle_files.is_empty() {
                let particles_dir = config.temp_to_be_vpk_dir.join("particles");
                let _ = std::fs::create_dir_all(&particles_dir);
                let total = particle_files.len();
                let start_progress = 50;
                let progress_range = 30;
                progress(start_progress, &super::i18n::trf(
                    "Copying particle files... ({done}/{total})",
                    &[("done", "0".to_string()), ("total", total.to_string())],
                ));
                for (i, pcf_file) in particle_files.iter().enumerate() {
                    check_cancel!();
                    let name = pcf_file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let _ = super::fsutil::move_path(pcf_file, &particles_dir.join(name));
                    let current_progress = start_progress + (((i + 1) * progress_range) / total) as i32;
                    progress(current_progress, &super::i18n::trf(
                    "Copying particle files... ({done}/{total})",
                    &[("done", (i + 1).to_string()), ("total", total.to_string())],
                ));
                }
            }
        }

        check_cancel!();

        progress(80, "Making custom VPK");

        let _ = game_type(&tf_path.join("gameinfo.txt"), false);

        if is_tf2 {
            let backup_mainmenu_folder = custom_dir.join(BACKUP_MAINMENU_FOLDER);
            let _ = super::fsutil::delete(&backup_mainmenu_folder, true);
        }

        for custom_vpk in custom_vpk_names() {
            let vpk_path = custom_dir.join(custom_vpk);
            let cache_path = custom_dir.join(format!("{custom_vpk}.sound.cache"));
            if vpk_path.exists() {
                let _ = std::fs::remove_file(&vpk_path);
            }
            if cache_path.exists() {
                let _ = std::fs::remove_file(&cache_path);
            }
        }

        let custom_content_dir = config.temp_to_be_vpk_dir.clone();
        copy_config_files(config, &custom_content_dir);

        if is_tf2 {
            patch_mainmenuoverride(config, tf_path);
            if opts.fix_mdl_paths {
                progress(78, "Relocating model material paths...");
                relocate_mdl_paths(&custom_content_dir, "console", &mut file_origin);
            }
            generate_missing_vmt_files(config, Some(&custom_content_dir), Some(tf_path));
            generate_vgui_preload(&custom_content_dir, &custom_dir);
        }

        // remove old splits
        let split_pattern = format!("{CUSTOM_VPK_SPLIT_PATTERN}*.vpk");
        for split_file in super::fnmatch::glob(&custom_dir, &split_pattern) {
            let _ = std::fs::remove_file(&split_file);
            let cache = custom_dir.join(format!("{}.sound.cache", split_file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
            if cache.exists() {
                let _ = std::fs::remove_file(cache);
            }
        }

        if custom_content_dir.exists() && std::fs::read_dir(&custom_content_dir).map(|mut d| d.next().is_some()).unwrap_or(false) {
            let split_size: u64 = 1u64 << 31;
            let vpk_base_path = custom_dir.join(CUSTOM_VPK_NAME.trim_end_matches(".vpk"));
            let _ = std::fs::create_dir_all(&custom_content_dir);
            if !create_vpk(&custom_content_dir, &vpk_base_path, Some(split_size)) {
                return Err("Failed to create custom VPK".to_string());
            }
        }

        check_cancel!();

        if is_tf2 {
            // flush prior precache state
            {
                let mut qp = QuickPrecache::new(config, tf_path.parent().unwrap_or(tf_path), false);
                qp.run(false, "", true);
            }
            let quick_precache_path = custom_dir.join("_QuickPrecache.vpk");
            if quick_precache_path.exists() {
                let _ = std::fs::remove_file(&quick_precache_path);
            }
            let old_quick_precache_path = custom_dir.join("QuickPrecache.vpk");
            if old_quick_precache_path.exists() {
                let _ = std::fs::remove_file(&old_quick_precache_path);
            }

            if opts.skip_quickprecache {
                // skip
            } else {
                progress(85, "Scanning for models to precache...");
                let precache_prop_set = make_precache_list(tf_path.parent().unwrap_or(tf_path));
                if !precache_prop_set.is_empty() {
                    let mut precache = QuickPrecache::new(config, tf_path.parent().unwrap_or(tf_path), false);
                    precache.run(true, "", false);
                    // copy _QuickPrecache.vpk
                    let src = config.builtin_dir.join("_QuickPrecache.vpk");
                    let dst = custom_dir.join("_QuickPrecache.vpk");
                    if src.exists() {
                        let _ = super::fsutil::copyfile(&src, &dst);
                    } else {
                        let _ = std::fs::write(&dst, EMBEDDED_QUICKPRECACHE_VPK);
                    }
                }
            }

            check_cancel!();

            progress(95, "Configuring...");

            let mut has_mastercomfig = false;
            if let Ok(rd) = std::fs::read_dir(&custom_dir) {
                for item in rd.flatten() {
                    let p = item.path();
                    if p.is_file() && p.extension().map(|e| e == "vpk").unwrap_or(false) && p.file_name().map(|n| n.to_string_lossy().starts_with("mastercomfig")).unwrap_or(false) {
                        has_mastercomfig = true;
                        break;
                    }
                }
            }
            let needs_quickprecache = custom_dir.join("_QuickPrecache.vpk").exists();
            let config_content = generate_config(has_mastercomfig, needs_quickprecache, opts.show_console_on_startup);

            let custom_vpk_path = custom_dir.join(format!("{}_dir.vpk", CUSTOM_VPK_NAME.trim_end_matches(".vpk")));
            if custom_vpk_path.exists() {
                let vpk_handler = FileHandler::new(config, &custom_vpk_path);
                vpk_handler.process_file_bytes("cfg/w/config.cfg", config_content.as_bytes());
            }
        }

        progress(97, "Finalizing...");
        get_from_custom_dir(&custom_dir);
        progress(100, "Installation complete");
        Ok(())
    }

    pub fn uninstall(&self, tf_path: &Path, on_progress: Option<ProgressCallback>, sourcemod: Sourcemods) -> Result<(), String> {
        let mut progress = |pct: i32, msg: &str| {
            if let Some(cb) = on_progress.as_ref() {
                cb(pct, msg);
            }
        };
        let _ = &mut progress;
        let config = &self.config;
        prepare_working_copy(config);
        let result = (|| -> Result<(), String> {
            let custom_dir = tf_path.join("custom");
            let _ = std::fs::create_dir_all(&custom_dir);

            let _ = game_type(&tf_path.join("gameinfo.txt"), true);

            if sourcemod.is_tf2() {
                Self::cleanup_huds(&custom_dir);
                restore_skybox_files(config, tf_path);
                restore_particle_files(config, tf_path);
                enable_paints(config, tf_path);

                let mut qp = QuickPrecache::new(config, tf_path.parent().unwrap_or(tf_path), false);
                qp.run(false, "", true);
                let quick_precache_path = custom_dir.join("_QuickPrecache.vpk");
                if quick_precache_path.exists() {
                    let _ = std::fs::remove_file(&quick_precache_path);
                }
                let quick_precache_cache = custom_dir.join("_quickprecache.vpk.sound.cache");
                if quick_precache_cache.exists() {
                    let _ = std::fs::remove_file(&quick_precache_cache);
                }
                let old_quick_precache_path = custom_dir.join("QuickPrecache.vpk");
                if old_quick_precache_path.exists() {
                    let _ = std::fs::remove_file(&old_quick_precache_path);
                }
                let backup_mainmenu_folder = custom_dir.join(BACKUP_MAINMENU_FOLDER);
                let _ = super::fsutil::delete(&backup_mainmenu_folder, true);
            }

            for custom_vpk in custom_vpk_names() {
                let vpk_path = custom_dir.join(custom_vpk);
                let cache_path = custom_dir.join(format!("{custom_vpk}.sound.cache"));
                if vpk_path.exists() {
                    let _ = std::fs::remove_file(&vpk_path);
                }
                if cache_path.exists() {
                    let _ = std::fs::remove_file(&cache_path);
                }
            }
            let split_pattern = format!("{CUSTOM_VPK_SPLIT_PATTERN}*.vpk");
            for split_file in super::fnmatch::glob(&custom_dir, &split_pattern) {
                let _ = std::fs::remove_file(&split_file);
                let cache = custom_dir.join(format!("{}.sound.cache", split_file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                if cache.exists() {
                    let _ = std::fs::remove_file(cache);
                }
            }
            Ok(())
        })();
        // `finally: prepare_working_copy()`
        prepare_working_copy(config);
        result
    }
}






