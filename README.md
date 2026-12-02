# Casual Pre-Loader (Rust rewrite)

A faithful Rust reimplementation of [cueki/casual-pre-loader](https://github.com/cueki/casual-pre-loader)
(originally Python + PyQt6), packaged as a single standalone `.exe`.

*Load custom TF2 particles, models, materials, and more on Valve casual servers.*

## Build

```sh
cargo build --release
```

Output binary: `target/release/casual-preloader-rs.exe` (Windows).

All assets (vanilla `backup/`, `data/particle_system_map.json`, `data/mod_urls.json`,
`_QuickPrecache.vpk`, bundled `studiomdl.exe`, icons) are embedded into the binary
via `include_dir` / `include_bytes!`, so the resulting `.exe` is fully self-contained.

## Core functionality (ported 1:1)

- **Valve PCF** binary particle format: full parser/serializer (`DmeParticleSystemDefinition`,
  `DmeParticleChild`, `DmeParticleOperator`, all attribute types, string dictionary), plus
  - `merge_pcf_files`, `extract_elements`, `find_child_elements`, `rebuild_particle_files`
  - `remove_duplicate_elements` (combined cleanup pass, duplicate-array dedup, string-dictionary
    optimization, default-attribute stripping)
  - `update_materials`, `check_parents`, `get_parent_elements`
  - particle splits (`item_fx.pcf` → `item_fx_unusuals.pcf` / `item_fx_gameplay.pcf`),
    `AdvancedParticleMerger`, `migrate_old_particle_files`, `PARTICLE_SYSTEM_MAP`
- **Valve VPK** archive format: reader, `_dir.vpk` + chunk `_NNN.vpk`, preload, CRC32,
  in-place `patch_file`, `extract_all`, and `VPKFile.create` equivalent (single + split multi-VPK
  with MD5 checksums), `normalize_vpk_paths`, `get_vpk_name`, `find_files` (fnmatch)
- **Source MDL**: `materialDirectories[]`/`materials[]` parsing + `rewrite_material_dirs` /
  `rewrite_materials`, and full `relocate_mdl_paths` pipeline (`console/` prefixing, on-disk
  material tree moves/merges with addon load-order collision resolution, case-insensitive
  resolution, VMT reference rewriting with regex-boundary matching)
- **Install pipeline** (`InstallService`):
  - addon staging, `mod.json`, HUD installs, `sound.cache`/sound-script skipping
  - restore skybox / vanilla particles / paints, `$ignorez` cleanup (`get_from_custom_dir`)
  - `apply_particle_selections`, `duplicate_effects`, `blood_trail`→`npc_fx`, DX8 `_dx80.pcf`
    variants, `update_materials` for `disguise.pcf`, vanilla-element fill-in
  - sound mods (`SoundHandler`, VPK-based canonical path mapping, sound-script rewriting,
    special-prefix handling, `misc/` placement, vo/ui/misc exception)
  - skybox mods, paint disabling (`ItemTintColor`→`XtemTintColor`)
  - `game_type` gameinfo editing (`//type multiplayer_only`), `is_modified`
  - `copy_config_files`, `generate_config`, `cfg/w/config.cfg` injection into `_casual_preloader_dir.vpk`
  - `patch_mainmenuoverride`, `generate_vgui_preload`, `generate_missing_vmt_files`
  - `_casual_preloader.vpk` creation (split `2**31`), legacy VPK cleanup, `sound.cache` cleanup,
    `BACKUP_MAINMENU_FOLDER` cleanup
  - **QuickPrecache**: model scanning (`make_precache_list`, `manage_folder`, `manage_vpk`,
    exclusions, `QUICKPRECACHE_*` constants), `r_rootlod`, QC chunking (`constrained_batches`,
    `MAX_SPLIT_SIZE=2048`, `HEADER_RESERVE`), `precache_*.mdl` + `precache.mdl` compilation via
    bundled `studiomdl.exe`, `_QuickPrecache.vpk`, `quickprecache.cfg`, `mastercomfig` detection,
    flush + `skip_quickprecache`
  - **uninstall / restore** + `cleanup_huds`, full `prepare_working_copy` / `prepare_runtime_environment`
- **Addons**: `mod.json`, grouping, scanning, `addon_metadata.json`, delete, conflicts
  (`detect_addon_overwrites`, legacy MCP scan), load order (reversed install order), **export as VPK**
- **Particles**: `PARTICLE_GROUP_MAPPING`, `calculate_particle_availability`, `expand_group_selections`,
  `prune_selections`, `get_mod_particles`, particle mod delete, `get_vmt_dependencies`, ...
- **Import**: folders, ZIP (with structure validation + sanitization), VPK extraction +
  AdvancedParticleMerger, `StructureValidator`, `normalize_vpk_paths`
- **Settings/profiles**: `app_settings.json` (profiles mapping, `matrix_selections`,
  `matrix_selections_simple`, `addon_selections`, ...), migrations, **multiple sourcemods**
  (`TF2`, `DEFAULT`, `TF2C`, `TF2GR`, `get_sourcemod`, `auto_detect_sourcemod`, ...), **portable mode**
- **Recommended mods**: `check_mods`, `download_mods`, `modsinfo.json`, GitHub releases (`mods.zip`)
- **Auto-updater**: `check_for_updates`, `perform_updates` (GitHub API, `casual-preloader(-win).*.zip`)
- **Decal merge** (`DECAL_MAPPING`, shadow effect, sprite-sheet paste, VTFHandler→VTFCmd) and **VTF handler**
- **CLI**: `--no-portable`, `--no-update`, `--no-migrate`, `-v/--verbose`, `-V/--version`,
  `gui`, `print_sourcemods`, `reset`, `--profile`
- **`$ignorez` `get_val` patching**, `fnmatch` globbing, VPK patching, `migrate()`, `cleanup`, ...

## GUI (egui/eframe, dark lavender theme)

Sidebar nav **Particles / Addons / Settings**; profile selector + add; **Install** + **Restore**;
- **ConflictMatrix**: per-mod rows, per-particle (or group, **Simple Mode** toggle) columns,
  Select-All per row, one-mod-per-column, saved selections, counts; **Deselect All**
- **Mod drop zone** drag&drop (VPK/ZIP/folders) with validation + progress
- **Addons**: grouped list, search, checkboxes, load order with reorder + conflict warnings,
  addon details, **edit mod.json**, **export VPK**, open folder, refresh, delete
- **Settings**: console on startup, update suppression, launch-option popups, disable paints,
  fix broken models, skip QuickPrecache, **Download cueki's Mods**, **Restore Game Files**, version
- **First-time setup** (tf/ dir, auto-detect, import previous userdata), **profile editor**,
  **update dialog**, confirmations, progress dialog with cancel, message popups, launch-option reminders

Version `2.3.1`. Licensed GPL-3.0-or-later (same as original).
