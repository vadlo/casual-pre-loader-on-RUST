//! `core.backup_manager`

use std::path::Path;

use super::config::Config;
use super::pcf_rebuild::load_particle_system_map;
use super::text::inline_list;

pub const EMBEDDED_BACKUP: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/backup");
pub const EMBEDDED_DATA: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/data");
pub const EMBEDDED_QUICKPRECACHE_VPK: &[u8] = include_bytes!("../../assets/_QuickPrecache.vpk");
pub const EMBEDDED_STUDIO: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/studio");
pub const EMBEDDED_ICONS: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/icons");

/// Extract embedded assets into `config.builtin_dir`.
pub fn extract_embedded_assets(config: &Config) -> Result<(), String> {
    let builtin = &config.builtin_dir;
    std::fs::create_dir_all(builtin).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(builtin.join("backup")).map_err(|e| e.to_string())?;
    EMBEDDED_BACKUP.extract(builtin.join("backup")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(builtin.join("data")).map_err(|e| e.to_string())?;
    EMBEDDED_DATA.extract(builtin.join("data")).map_err(|e| e.to_string())?;
    // quickprecache vpk
    std::fs::write(builtin.join("_QuickPrecache.vpk"), EMBEDDED_QUICKPRECACHE_VPK).map_err(|e| e.to_string())?;
    // studio
    std::fs::create_dir_all(builtin.join("studio")).map_err(|e| e.to_string())?;
    EMBEDDED_STUDIO.extract(builtin.join("studio")).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn prepare_working_copy(config: &Config) -> Option<String> {
    // populate temp staging folder with vanilla PCFs from backup_dir/particles
    let backup_particles_dir = config.backup_dir.join("particles");
    let particle_dest_dir = &config.temp_to_be_referenced_dir;
    let result = (|| -> Result<(), String> {
        super::fsutil::delete(&config.temp_dir, true).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&backup_particles_dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(particle_dest_dir).map_err(|e| e.to_string())?;
        for pcf_file in super::fnmatch::glob(&backup_particles_dir, "*.pcf") {
            if pcf_file.is_file() {
                let name = pcf_file.file_name().unwrap();
                super::fsutil::copyfile(&pcf_file, &particle_dest_dir.join(name)).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        return Some(format!("Failed to populate the temp staging folder.\n\n{e}\n\nSee the log for details:\n{}", config.log_file.display()));
    }

    let map_path = config.particle_system_map_file();
    let particle_map = match load_particle_system_map(&map_path) {
        Ok(m) => m,
        Err(e) => {
            return Some(format!(
                "Could not read the bundled particle_system_map.json:\n{}\n\n{e}\n\nThe preloader install appears to be incomplete or corrupted.",
                map_path.display()
            ));
        }
    };

    let expected: Vec<String> = particle_map.keys().map(|k| {
        Path::new(k).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    }).collect();
    let mut missing: Vec<String> = expected.iter().filter(|name| !particle_dest_dir.join(name).exists()).cloned().collect();
    missing.sort();
    if missing.is_empty() {
        return None;
    }
    if missing.len() == expected.len() {
        return Some(format!(
            "Vanilla particle staging folder is empty:\n{}\n\nNone of the vanilla .pcf files that ship with the preloader were copied into this folder.",
            particle_dest_dir.display()
        ));
    }
    let preview = inline_list(&missing.iter().map(|m| format!("'{m}'")).collect::<Vec<_>>(), super::text::DEFAULT_INLINE_LIMIT, "", "none");
    Some(format!(
        "Vanilla particle staging folder is missing {} of {} expected files:\n{}\n\nMissing: {preview}",
        missing.len(),
        expected.len(),
        particle_dest_dir.display()
    ))
}

pub fn prepare_runtime_environment(config: &Config) -> Option<String> {
    let bundled_backup = config.builtin_backup_dir();
    let working_backup = config.backup_dir.clone();
    let tmpdir = working_backup.with_file_name(format!("{}_", working_backup.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "backup".into())));

    let result = (|| -> Result<(), String> {
        super::fsutil::delete(&tmpdir, true).map_err(|e| e.to_string())?;
        super::fsutil::delete(&working_backup, true).map_err(|e| e.to_string())?;
        super::fsutil::copytree(&bundled_backup, &tmpdir).map_err(|e| e.to_string())?;
        super::fsutil::move_path(&tmpdir, &working_backup).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = super::fsutil::delete(&tmpdir, true);

    if let Err(e) = result {
        return Some(format!(
            "Failed to copy the bundled backup/ folder.\n\nSource: {}\nDestination: {}\n\n{e}",
            bundled_backup.display(),
            working_backup.display()
        ));
    }
    prepare_working_copy(config)
}

