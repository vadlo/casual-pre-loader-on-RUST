//! `core.compvm` — CompVMInstaller-compatible competitive viewmodel generator.
//!
//! Port of the install flow from CompVMInstaller 1.4.1 (`Form2.vb`). The
//! original tool rewrote SMD skeletons, compiled nine animation-only models
//! with `studiomdl`, packed them into `tf/custom/compviewmodels.vpk` and set up
//! a preload map. This module produces an addon folder instead so the normal
//! preloader pipeline packs and installs the models.

use std::collections::BTreeSet;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use super::compvm_data::{OptionDef, CLASSES};

pub const EMBEDDED: include_dir::Dir<'_> =
    include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/compvm");

/// Folder name under `config.addons_dir`; matches the original
/// `tf/custom/compviewmodels` name so existing profiles keep working.
pub const ADDON_FOLDER: &str = "compviewmodels";
pub const ADDON_NAME: &str = "compviewmodels";
pub const ADDON_TYPE: &str = "Model";
pub const PRELOAD_MAP_LINE: &str = "map_background preload_room; wait 10; disconnect";
pub const PRELOAD_MAP_FILE: &str = "preload_room.bsp";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PRELOAD_ROOM_BSP: &[u8] = include_bytes!("../../assets/compvm/preload_room.bsp");

#[derive(Debug, Clone)]
pub struct InstallReport {
    pub addon_dir: PathBuf,
    pub classes: Vec<String>,
    pub models: Vec<PathBuf>,
    pub warnings: Vec<String>,
}

pub fn guide_image(stem: &str) -> Option<&'static [u8]> {
    EMBEDDED
        .get_file(format!("guides/{stem}.jpg"))
        .map(|file| file.contents())
}

/// True when at least one enabled option of this class is selected.
pub fn class_changed(class: &super::compvm_data::ClassDef, selections: &std::collections::BTreeMap<String, bool>) -> bool {
    class
        .groups
        .iter()
        .flat_map(|g| g.options.iter())
        .any(|option| option.enabled && selections.get(option.key).copied().unwrap_or(false))
}

/// SMD base names that need rewriting for a class, or `None` when the class
/// has no selected options.
pub fn class_files(
    class: &super::compvm_data::ClassDef,
    selections: &std::collections::BTreeMap<String, bool>,
) -> Option<Vec<&'static str>> {
    let mut files: Vec<&'static str> = Vec::new();
    for option in class.groups.iter().flat_map(|g| g.options.iter()) {
        if option.enabled && selections.get(option.key).copied().unwrap_or(false) {
            for file in option.files {
                if !files.contains(file) {
                    files.push(file);
                }
            }
        }
    }
    if files.is_empty() {
        return None;
    }
    for file in class.always_files {
        if !files.contains(file) {
            files.push(file);
        }
    }
    Some(files)
}

/// Faithful port of `Form2.EditFile`: truncate at the first `skeleton`
/// token, replace the skeleton with collapsed bones and re-emit the frame
/// count.
pub fn rewrite_smd(text: &str) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let nodes = lines
        .iter()
        .position(|line| *line == "nodes")
        .ok_or_else(|| "SMD is missing a `nodes` section".to_string())?;
    let skeleton = lines
        .iter()
        .position(|line| *line == "skeleton")
        .ok_or_else(|| "SMD is missing a `skeleton` section".to_string())?;
    if skeleton < nodes + 3 {
        return Err("SMD skeleton section is malformed".to_string());
    }
    let bones = skeleton - (nodes + 3);
    let frames = lines.iter().filter(|line| line.contains("time")).count();
    let index = text
        .find("skeleton")
        .ok_or_else(|| "SMD is missing a `skeleton` token".to_string())?;

    let mut out = String::with_capacity(text.len());
    // The original appends a newline before `skeleton`, which leaves the
    // blank line that separates `end` from the collapsed skeleton.
    out.push_str(&text[..index]);
    out.push('\n');
    out.push_str("skeleton\n");
    out.push_str("  time 0\n");
    for bone in 0..=bones {
        out.push_str(&format!("    {bone} -100 -100 -100 0 0 0\n"));
    }
    for frame in 1..frames {
        out.push_str(&format!("  time {frame}\n"));
    }
    out.push_str("End\r\n");
    Ok(out)
}

/// Write the generated addon folder. Existing generated content is replaced
/// only after all models have been compiled successfully.
pub fn write_addon(addons_dir: &Path, models: &[PathBuf]) -> Result<PathBuf, String> {
    let addon_dir = addons_dir.join(ADDON_FOLDER);
    if addon_dir.exists() {
        std::fs::remove_dir_all(&addon_dir)
            .map_err(|e| format!("Could not remove the previous {} addon: {e}", addon_dir.display()))?;
    }
    let models_dir = addon_dir.join("models").join("weapons").join("c_models");
    std::fs::create_dir_all(&models_dir).map_err(|e| e.to_string())?;
    for model in models {
        let name = model
            .file_name()
            .ok_or_else(|| format!("Invalid model path: {}", model.display()))?;
        std::fs::copy(model, models_dir.join(name))
            .map_err(|e| format!("Could not copy {}: {e}", model.display()))?;
    }
    let metadata = serde_json::json!({
        "addon_name": ADDON_NAME,
        "contents": ["Models"],
        "description": "Competitive viewmodel animations (generated by the CompVM tab).",
        "type": ADDON_TYPE,
    });
    std::fs::write(addon_dir.join("mod.json"), serde_json::to_string_pretty(&metadata).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    Ok(addon_dir)
}

pub fn remove_addon(addons_dir: &Path) -> Result<(), String> {
    let addon_dir = addons_dir.join(ADDON_FOLDER);
    if addon_dir.exists() {
        std::fs::remove_dir_all(&addon_dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Compile every changed class and write the resulting models into the
/// `compviewmodels` addon. `tf_path` is the game's `tf` directory.
pub fn install_models(
    config: &super::config::Config,
    tf_path: &Path,
    selections: &std::collections::BTreeMap<String, bool>,
    install_preload: bool,
    progress: &mut dyn FnMut(i32, &str),
) -> Result<InstallReport, String> {
    let changed: Vec<_> = CLASSES
        .iter()
        .filter(|class| class_changed(class, selections))
        .collect();
    if changed.is_empty() {
        return Err("Select at least one viewmodel option to install.".to_string());
    }
    if !tf_path.is_dir() || !tf_path.join("gameinfo.txt").is_file() {
        return Err(format!(
            "Not a game directory: {} (gameinfo.txt was not found).",
            tf_path.display()
        ));
    }

    let game_root = tf_path
        .parent()
        .ok_or_else(|| format!("Could not determine the game root from {}", tf_path.display()))?;
    let studio = if game_root.join("bin").join("studiomdl.exe").is_file() {
        game_root.join("bin").join("studiomdl.exe")
    } else {
        let bundled = config.builtin_dir.join("studio").join("studiomdl.exe");
        if bundled.is_file() {
            bundled
        } else {
            return Err(format!(
                "studiomdl.exe was not found in {} or {}.\n\nVerify the game files in Steam or restart the preloader so its bundled tools are extracted.",
                game_root.join("bin").display(),
                config.builtin_dir.join("studio").display()
            ));
        }
    };

    if PRELOAD_ROOM_BSP.is_empty() {
        return Err("Bundled preload_room.bsp is missing.".to_string());
    }

    // Work next to the game (like the original), where there is usually much
    // more free space than on the system drive.
    let work = tf_path.join("tmpcmpvm");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work)
        .map_err(|e| format!("Could not create the work folder {}: {e}", work.display()))?;

    progress(0, "Preparing animations...");
    let result = install_models_inner(
        config,
        tf_path,
        &studio,
        &work,
        &changed,
        selections,
        install_preload,
        progress,
    );
    let _ = std::fs::remove_dir_all(&work);

    // Never leave compiled loose models behind in the game's model folder.
    for class in &changed {
        let stray = tf_path
            .join("models")
            .join("weapons")
            .join("c_models")
            .join(format!("c_{}_animations.mdl", class.folder));
        let _ = std::fs::remove_file(stray);
    }

    result
}

fn install_models_inner(
    config: &super::config::Config,
    tf_path: &Path,
    studio: &Path,
    work: &Path,
    changed: &[&super::compvm_data::ClassDef],
    selections: &std::collections::BTreeMap<String, bool>,
    install_preload: bool,
    progress: &mut dyn FnMut(i32, &str),
) -> Result<InstallReport, String> {
    let zip_path = work.join("animations.zip");
    let zip_bytes = EMBEDDED
        .get_file("animations.zip")
        .map(|file| file.contents())
        .ok_or_else(|| "Bundled animations.zip is missing.".to_string())?;
    std::fs::write(&zip_path, zip_bytes)
        .map_err(|e| format!("Could not write {}: {e}", zip_path.display()))?;
    let folders: Vec<String> = changed.iter().map(|class| class.folder.to_string()).collect();
    extract_selected(&zip_path, work, &folders)
        .map_err(|e| format!("Could not extract animations.zip: {e}"))?;
    let _ = std::fs::remove_file(&zip_path);

    progress(15, "Rewriting viewmodel skeletons...");
    let mut warnings = Vec::new();
    for class in changed {
        let Some(files) = class_files(class, selections) else { continue };
        let smd_dir = work.join(format!("c_{}_animations_anims", class.folder));
        for file in files {
            let path = smd_dir.join(format!("{file}.smd"));
            if !path.is_file() {
                warnings.push(format!("{}: {} is missing from animations.zip", class.name, path.file_name().unwrap_or_default().to_string_lossy()));
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("Could not read {}: {e}", path.display()))?;
            let rewritten = rewrite_smd(&text)
                .map_err(|e| format!("Could not rewrite {}: {e}", path.display()))?;
            std::fs::write(&path, rewritten)
                .map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        }
    }

    let mut models = Vec::new();
    let count = changed.len().max(1);
    for (index, class) in changed.iter().enumerate() {
        let qc = work.join(format!("c_{}_animations.qc", class.folder));
        if !qc.is_file() {
            return Err(format!("Missing QC file: {}", qc.display()));
        }
        let percent = 20 + ((index as i32) * 65) / count as i32;
        progress(
            percent,
            &super::i18n::trf(
                "Compiling {class} viewmodel animations...",
                &[("class", super::i18n::tr(class.name))],
            ),
        );

        let mut command = Command::new(studio);
        command
            .arg("-game")
            .arg(tf_path)
            .arg("-nop4")
            .arg("-verbose")
            .arg(&qc);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let output = command
            .output()
            .map_err(|e| format!("Could not run {}: {e}", studio.display()))?;
        if !output.status.success() {
            let mut text = String::from_utf8_lossy(&output.stdout).to_string();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            let tail: String = text.lines().rev().take(18).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
            return Err(format!(
                "studiomdl failed for {} (exit code {:?}).\n\n{}",
                class.name,
                output.status.code(),
                if tail.trim().is_empty() { "No compiler output was captured." } else { &tail }
            ));
        }

        let compiled = tf_path
            .join("models")
            .join("weapons")
            .join("c_models")
            .join(format!("c_{}_animations.mdl", class.folder));
        if !compiled.is_file() {
            return Err(format!(
                "studiomdl reported success for {}, but {} was not created.",
                class.name,
                compiled.display()
            ));
        }
        let staged = work.join(format!("c_{}_animations.mdl", class.folder));
        std::fs::copy(&compiled, &staged)
            .map_err(|e| format!("Could not stage {}: {e}", compiled.display()))?;
        models.push(staged);
        let _ = std::fs::remove_file(&compiled);
    }

    progress(90, "Writing preloader addon...");
    // The standalone CompVMInstaller left a VPK at `tf/custom/compviewmodels.vpk`.
    // Remove it so it cannot shadow the newly packed addon.
    let _ = remove_legacy_install(tf_path);
    let addon_dir = write_addon(&config.addons_dir, &models)?;

    if install_preload {
        progress(96, "Installing preload map...");
        install_preload_room(tf_path)?;
    }

    progress(100, "Viewmodel addon generated.");
    let model_root = addon_dir.join("models").join("weapons").join("c_models");
    Ok(InstallReport {
        addon_dir: addon_dir.clone(),
        classes: changed.iter().map(|class| class.name.to_string()).collect(),
        models: models
            .iter()
            .filter_map(|path| path.file_name().map(|name| model_root.join(name)))
            .collect(),
        warnings,
    })
}

fn extract_selected(zip_path: &Path, destination: &Path, folders: &[String]) -> io::Result<()> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(io::Error::other)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(io::Error::other)?;
        let name = entry.name().to_string();
        let wanted = folders.iter().any(|folder| {
            name == format!("c_{folder}_animations.qc")
                || name.starts_with(&format!("c_{folder}_animations_anims/"))
        });
        if !wanted {
            continue;
        }
        let relative = Path::new(&name);
        if relative.components().any(|part| matches!(part, Component::ParentDir)) {
            continue;
        }
        let target = destination.join(relative);
        if entry.is_dir() || name.ends_with('/') {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut output = std::fs::File::create(&target)?;
        io::copy(&mut entry, &mut output)?;
    }
    Ok(())
}

/// Copy `preload_room.bsp` if it does not already exist and append the
/// background-map command to `autoexec.cfg` (idempotent).
pub fn install_preload_room(tf_path: &Path) -> Result<(), String> {
    let maps = tf_path.join("maps");
    std::fs::create_dir_all(&maps).map_err(|e| e.to_string())?;
    let map = maps.join(PRELOAD_MAP_FILE);
    if !map.exists() {
        std::fs::write(&map, PRELOAD_ROOM_BSP).map_err(|e| e.to_string())?;
    }

    let cfg_dir = tf_path.join("cfg");
    std::fs::create_dir_all(&cfg_dir).map_err(|e| e.to_string())?;
    let autoexec = cfg_dir.join("autoexec.cfg");
    let mut text = if autoexec.is_file() {
        std::fs::read_to_string(&autoexec).map_err(|e| e.to_string())?
    } else {
        String::new()
    };
    if !text.lines().any(|line| line.contains(PRELOAD_MAP_LINE)) {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str("\r\n");
        }
        text.push_str(PRELOAD_MAP_LINE);
        text.push_str("\r\n");
        std::fs::write(&autoexec, text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Remove artifacts left behind by the standalone CompVMInstaller (the
/// `tf/custom/compviewmodels.vpk` archive and its unpacked folder).
pub fn remove_legacy_install(tf_path: &Path) -> Result<(), String> {
    let custom = tf_path.join("custom");
    let folder = custom.join(ADDON_FOLDER);
    if folder.is_dir() {
        std::fs::remove_dir_all(&folder)
            .map_err(|e| format!("Could not remove {}: {e}", folder.display()))?;
    }
    let vpk = custom.join(format!("{ADDON_FOLDER}.vpk"));
    if vpk.is_file() {
        std::fs::remove_file(&vpk)
            .map_err(|e| format!("Could not remove {}: {e}", vpk.display()))?;
    }
    Ok(())
}

/// Remove the preload map and every occurrence of the autoexec command.
pub fn remove_preload_room(tf_path: &Path) -> Result<(), String> {
    let map = tf_path.join("maps").join(PRELOAD_MAP_FILE);
    if map.exists() {
        std::fs::remove_file(&map).map_err(|e| e.to_string())?;
    }
    let autoexec = tf_path.join("cfg").join("autoexec.cfg");
    if autoexec.is_file() {
        let text = std::fs::read_to_string(&autoexec).map_err(|e| e.to_string())?;
        if text.contains(PRELOAD_MAP_LINE) {
            std::fs::write(&autoexec, text.replace(PRELOAD_MAP_LINE, "")).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Remove generated models/addon and optionally the preload map setup.
pub fn uninstall(config: &super::config::Config, tf_path: &Path, remove_preload: bool) -> Result<(), String> {
    remove_addon(&config.addons_dir)?;
    if tf_path.is_dir() {
        let _ = remove_legacy_install(tf_path);
        if remove_preload {
            remove_preload_room(tf_path)?;
        }
    }
    Ok(())
}

/// Keys of every option in the data tables; useful for validation tests.
pub fn all_keys() -> BTreeSet<&'static str> {
    super::compvm_data::all_options().map(|option: &OptionDef| option.key).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_matches_the_original_algorithm() {
        let mut input = String::new();
        input.push_str("version 1\nnodes\n0 \"root\" -1\n1 \"bone\" 0\nend\n");
        input.push_str("skeleton\ntime 0\n0 0 0 0 0 0 0 0 0\n");
        input.push_str("time 1\n0 1 0 0 0 0 0 0 0\ntime 2\n0 2 0 0 0 0 0 0 0\nEnd\n");
        let output = rewrite_smd(&input).unwrap();
        assert!(output.contains("\nskeleton\n  time 0\n"));
        assert!(output.contains("    0 -100 -100 -100 0 0 0\n"));
        assert!(output.contains("    1 -100 -100 -100 0 0 0\n"));
        assert!(output.contains("  time 1\n"));
        assert!(output.contains("  time 2\n"));
        assert!(!output.contains("time 3"));
        assert!(output.trim_end().ends_with("End"));
    }

    #[test]
    fn missing_skeleton_is_an_error() {
        assert!(rewrite_smd("nodes\n").is_err());
    }

    #[test]
    fn soldier_always_rewrites_bet_animations() {
        let soldier = super::super::compvm_data::class_by_id("soldier").unwrap();
        let mut selections = std::collections::BTreeMap::new();
        selections.insert("soldierhiderockets".to_string(), true);
        let files = class_files(soldier, &selections).unwrap();
        assert!(files.contains(&"dh_idle"));
        assert!(files.contains(&"bet_idle"));
        assert!(files.contains(&"bet_reload_finish"));
    }

    #[test]
    fn hidden_options_are_preserved_and_can_still_apply() {
        let medic = super::super::compvm_data::class_by_id("medic").unwrap();
        let option = medic
            .groups
            .iter()
            .flat_map(|group| group.options.iter())
            .find(|option| option.key == "medichideprimaryinspect")
            .unwrap();
        assert!(!option.visible);
        assert!(option.enabled);
        assert!(!option.files.is_empty());

        let mut selections = std::collections::BTreeMap::new();
        selections.insert("medichideprimaryinspect".to_string(), true);
        assert!(class_changed(medic, &selections));
    }

    #[test]
    fn disabled_options_do_not_count_as_changes() {
        let spy = super::super::compvm_data::class_by_id("spy").unwrap();
        let mut selections = std::collections::BTreeMap::new();
        selections.insert("spyhidedisguisekit".to_string(), true);
        assert!(!class_changed(spy, &selections));
        assert!(class_files(spy, &selections).is_none());
    }

    #[test]
    fn option_keys_are_unique() {
        let all = super::super::compvm_data::all_options().count();
        assert_eq!(all_keys().len(), all);
    }

    #[test]
    fn every_guide_image_exists() {
        for option in super::super::compvm_data::all_options() {
            if option.guide.is_empty() {
                continue;
            }
            assert!(
                guide_image(option.guide).is_some(),
                "missing guide image for {}",
                option.key
            );
        }
    }

    #[test]
    fn preload_map_is_bundled() {
        assert!(!PRELOAD_ROOM_BSP.is_empty());
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("compvm-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn write_addon_creates_metadata_and_models() {
        let base = temp_dir("addon");
        let source = base.join("source");
        std::fs::create_dir_all(&source).unwrap();
        let model = source.join("c_scout_animations.mdl");
        std::fs::write(&model, b"MDL").unwrap();
        let addons = base.join("addons");

        let addon_dir = write_addon(&addons, std::slice::from_ref(&model)).unwrap();
        assert_eq!(addon_dir, addons.join(ADDON_FOLDER));
        assert!(addon_dir.join("models/weapons/c_models/c_scout_animations.mdl").is_file());
        let metadata: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(addon_dir.join("mod.json")).unwrap())
                .unwrap();
        assert_eq!(metadata["addon_name"], ADDON_NAME);
        assert_eq!(metadata["type"], ADDON_TYPE);

        // Re-running replaces the previous addon instead of merging into it.
        let second = source.join("c_sniper_animations.mdl");
        std::fs::write(&second, b"MDL").unwrap();
        write_addon(&addons, std::slice::from_ref(&second)).unwrap();
        assert!(!addon_dir.join("models/weapons/c_models/c_scout_animations.mdl").exists());
        assert!(addon_dir.join("models/weapons/c_models/c_sniper_animations.mdl").is_file());

        remove_addon(&addons).unwrap();
        assert!(!addon_dir.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Manual end-to-end check against a real Team Fortress 2 install.
    ///
    /// ```text
    /// COMPVM_TEST_TF="...\Team Fortress 2\tf" cargo test manual_compile -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore]
    fn manual_compile_single_class() {
        let tf = PathBuf::from(
            std::env::var("COMPVM_TEST_TF").expect("set COMPVM_TEST_TF to the game's tf folder"),
        );
        let base = temp_dir("manual");
        let config = super::super::config::Config {
            portable: true,
            update: false,
            migrate: false,
            verbose: true,
            install_dir: base.clone(),
            builtin_dir: base.join("_builtin"),
            project_dir: base.join("data"),
            settings_dir: base.join("config"),
            temp_dir: base.join("temp"),
            backup_dir: base.join("backup"),
            log_file: base.join("log.txt"),
            mods_dir: base.join("mods"),
            modsinfo_file: base.join("modsinfo.json"),
            particles_dir: base.join("mods/particles"),
            addons_dir: base.join("mods/addons"),
            app_settings_file: base.join("config/app_settings.json"),
            addon_metadata_file: base.join("config/addon_metadata.json"),
            temp_to_be_processed_dir: base.join("temp/a"),
            temp_to_be_referenced_dir: base.join("temp/b"),
            temp_to_be_patched_dir: base.join("temp/c"),
            temp_to_be_vpk_dir: base.join("temp/d"),
        };
        let mut selections = std::collections::BTreeMap::new();
        selections.insert("scouthidescatterguns".to_string(), true);
        let mut progress = |pct: i32, msg: &str| println!("{pct:3}% {msg}");
        let report = install_models(&config, &tf, &selections, false, &mut progress).unwrap();
        assert_eq!(report.classes, vec!["Scout".to_string()]);
        assert_eq!(report.models.len(), 1);
        assert!(report.models[0].is_file());
        assert!(report.addon_dir.join("mod.json").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn legacy_installer_output_is_removed() {
        let base = temp_dir("legacy");
        let tf = base.join("tf");
        let custom = tf.join("custom");
        std::fs::create_dir_all(custom.join(ADDON_FOLDER)).unwrap();
        std::fs::write(custom.join(ADDON_FOLDER).join("mod.json"), b"{}").unwrap();
        std::fs::write(custom.join(format!("{ADDON_FOLDER}.vpk")), b"VPK").unwrap();

        remove_legacy_install(&tf).unwrap();
        assert!(!custom.join(ADDON_FOLDER).exists());
        assert!(!custom.join(format!("{ADDON_FOLDER}.vpk")).exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn preload_room_is_added_once_and_removed() {
        let base = temp_dir("preload");
        let tf = base.join("tf");
        std::fs::create_dir_all(tf.join("cfg")).unwrap();
        let autoexec = tf.join("cfg").join("autoexec.cfg");
        std::fs::write(&autoexec, "// existing\r\n").unwrap();

        install_preload_room(&tf).unwrap();
        install_preload_room(&tf).unwrap();
        let text = std::fs::read_to_string(&autoexec).unwrap();
        assert_eq!(text.matches(PRELOAD_MAP_LINE).count(), 1);
        assert!(tf.join("maps").join(PRELOAD_MAP_FILE).is_file());

        remove_preload_room(&tf).unwrap();
        let text = std::fs::read_to_string(&autoexec).unwrap();
        assert!(!text.contains(PRELOAD_MAP_LINE));
        assert!(text.contains("// existing"));
        assert!(!tf.join("maps").join(PRELOAD_MAP_FILE).exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
