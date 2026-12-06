//! Constants from `core.constants`.

pub const CUSTOM_VPK_NAME: &str = "_casual_preloader.vpk";
pub const CUSTOM_VPK_SPLIT_PATTERN: &str = "_casual_preloader_";
pub const LEGACY_VPK_NAMES: &[&str] = &[
    "_wermware_2025.vpk",
    "_fragaholic_config.vpk",
    "_cuekicuttersolution.vpk",
    "_meow_meow_meow_sad_song_1_hour_compilation.vpk",
    "_pls_answer_my_email_eric.vpk",
    "_SUBJECT_LINE_VERY_POTENTIAL_LIKELY_BAD_THING_TF2.vpk",
    "_go_spin_the_badge.vpk",
    "_4_year_ban_for_this_btw.vpk",
    "_rgl_anti_anticheat.vpk",
];

pub fn custom_vpk_names() -> Vec<&'static str> {
    let mut v = vec![CUSTOM_VPK_NAME];
    v.extend_from_slice(LEGACY_VPK_NAMES);
    v
}

pub const BACKUP_MAINMENU_FOLDER: &str =
    "zz_run_preloader_again_if_you_add_a_custom_hud_or_else_i_will_kill_you_rahhhh_anyways_just_run_the_install_again_please";

pub const MOD_EXPORT_VPK_SPLIT_SIZE: u64 = 200 * (2u64.pow(20));

pub const QUICKPRECACHE_FILE_SUFFIXES: &[&str] = &[
    ".dx80.vtx", ".dx90.vtx", ".mdl", ".phy", ".sw.vtx", ".vvd",
];

pub const QUICKPRECACHE_MODEL_LIST: &[&str] = &[
    "prop", "flag", "bots", "ammo_box", "ammopack", "medkit", "currencypack", "cappoint_hologram",
];

pub const COSMETIC_VMT_PATHS: &[&str] = &[
    "materials/models/player/items/",
    "materials/models/workshop/player/items/",
    "materials/models/workshop_partner/player/items/",
];

pub const DX8_LIST: &[&str] = &[
    "burningplayer", "cig_smoke", "bigboom", "player_recent_teleport", "water", "bl_killtaunt",
    "blood_trail", "class_fx", "drg_cowmangler", "drg_pyro", "explosion", "eyeboss",
    "firstperson_weapon_fx", "flamethrower", "harbor_fx", "medicgun_beam", "muzzle_flash",
    "rockettrail", "shellejection", "smoke_blackbillow", "soldierbuff", "stickybomb",
];

pub const VALID_MOD_ROOT_FOLDERS: &[&str] = &[
    "cfg", "classes", "expressions", "maps", "materials", "media", "models", "particles",
    "resource", "scenes", "scripts", "servers", "sound",
];

pub const MOD_TYPE_COLORS: &[(&str, &str)] = &[
    ("skin", "#4CAF50"),
    ("model", "#2196F3"),
    ("texture", "#9C27B0"),
    ("misc", "#FF9800"),
    ("animation", "#392C52"),
    ("experimental", "#EED202"),
    ("hud", "#00BCD4"),
    ("sound", "#E91E63"),
    ("unknown", "#FF0000"),
];

pub const VGUI_PRELOAD_FILE: &str = "vguipreload_generated.res";

/// ordered groups: (name, include patterns, exclude patterns)
pub const VGUI_PRELOAD_GROUPS: &[(&str, &[&str], &[&str])] = &[
    (
        "backpackicons",
        &[
            "backpack/flaregun_*",
            "backpack/*weapons/*",
            "backpack/items/*",
            "backpack/player/items/mvm_loot/*/fob_*",
            "backpack/player/items/sniper/knife_shield*",
            "backpack/workshop/player/items/sniper/croc_shield/*",
            "backpack/workshop/player/items/sniper/xms_sniper_commandobackpack/*",
        ],
        &[],
    ),
    (
        "warpaints",
        &[
            "patterns/*",
            "models/*weapons/*/p_*",
            "models/weapons/c_models/weartest/*",
            "models/weapons/stattrack/*",
        ],
        &[],
    ),
    ("skyboxes", &["skybox/*"], &[]),
    (
        "maps",
        &[
            "brick/*", "concrete/*", "console/*", "cp_bloodstained/*", "cp_manor/*",
            "cp_mountainlab/*", "decals/*", "detail/*", "dev/*", "effects/*", "egypt/*",
            "harvest/*", "koth_viaduct_event/*", "medieval/*", "nature/*", "overlays/*",
            "pl_barnblitz/*", "pl_hoodoo/*", "props/*", "signs/*", "swamp/*", "tile/*",
            "winter/*", "wood/*", "models/flag/*", "models/items/*", "models/props_2fort/*",
            "models/props_badlands/*", "models/props_farm/*", "models/props_foliage/*",
            "models/props_forest/*", "models/props_gameplay/*", "models/props_halloween/*",
            "models/props_hydro/*", "models/props_manor/*", "models/props_medieval/*",
            "models/props_mining/*", "models/props_powerhouse/*", "models/props_spytech/*",
            "models/props_swamp/*", "models/props_trainyard/*", "models/props_vehicles/*",
            "models/props_well/*",
        ],
        &[
            "effects/workshop/boil_*", "effects/workshop/cor_sparkle2", "effects/workshop/crowstar",
            "effects/workshop/fable_feathers3", "effects/workshop/magicsparkle", "effects/workshop/null",
            "effects/workshop/radioactive/*", "effects/workshop/ray_simple",
            "effects/workshop/scaredsouls/*", "effects/workshop/smokelit2_depthblend",
            "effects/workshop/spirits/*", "effects/workshop/twirl", "effects/workshop/waste_unusual_floor_*",
            "models/items/australium_bar_*", "models/items/bullion*", "models/items/cash_pile",
            "models/items/crystal_ball_*", "models/items/festivizer_wire", "models/items/item_selfillum",
            "models/items/paintkit_tool/*", "models/items/staple_gun*", "models/items/target_duck*",
        ],
    ),
];

pub const VGUI_PRELOAD_EXCLUDE: &[&str] = &[
    "models/props_halloween/misfortune_sign_flicker",
    "models/props_mining/track_lighting_blue",
    "models/props_mining/track_lighting_red",
    "swamp/water/water_murky",
];

/// particle system map key ordering (loaded from JSON at runtime), split config
pub const PARTICLE_SPLITS_ITEM_FX: &str = "item_fx.pcf";
pub const PARTICLE_SPLITS_ITEM_FX_UNUSUALS: &str = "item_fx_unusuals.pcf";
pub const PARTICLE_SPLITS_ITEM_FX_GAMEPLAY: &str = "item_fx_gameplay.pcf";

pub const DESCRIPTION: &str = "TF2 particle modifications via some wizardry.";
pub const PROGRAM_AUTHOR: &str = "cueki";
pub const PROGRAM_NAME: &str = "casual-pre-loader";
pub const REMOTE_REPO: &str = "cueki/casual-pre-loader";
pub const VERSION: &str = "2.4.0";

/// (particle file, list of particle names). "PARTICLE_GROUP_MAPPING"
pub const PARTICLE_GROUP_MAPPING: &[(&str, &[&str])] = &[
    ("explosions", &["drg_cowmangler.pcf", "stickybomb.pcf", "rocketbackblast.pcf", "explosion.pcf", "rockettrail.pcf", "classic_rocket_trail.pcf"]),
    ("fire", &["drg_pyro.pcf", "burningplayer.pcf", "flamethrower_mvm.pcf", "flamethrower.pcf"]),
    ("bullets", &["impact_fx.pcf", "shellejection.pcf", "bullet_tracers.pcf", "nailtrails.pcf", "muzzle_flash.pcf"]),
    ("blood", &["blood_impact.pcf", "blood_trail.pcf"]),
    ("weapons", &["rocketpack.pcf", "invasion_ray_gun_fx.pcf", "firstperson_weapon_fx.pcf", "items_engineer.pcf", "items_demo.pcf", "xms.pcf", "drg_engineer.pcf", "dxhr_fx.pcf", "drg_bison.pcf", "soldierbuff.pcf", "medicgun_attrib.pcf", "medicgun_beam.pcf"]),
    ("maps", &["urban_fx.pcf", "smoke_island_volcano.pcf", "doomsday_fx.pcf", "harbor_fx.pcf", "rain_custom.pcf", "stormfront.pcf", "dirty_explode.pcf", "water.pcf", "bigboom.pcf", "smoke_blackbillow.pcf"]),
    ("game_modes", &["powerups.pcf", "passtime_tv_projection.pcf", "passtime_beam.pcf", "passtime.pcf", "halloween.pcf", "mvm.pcf", "eyeboss.pcf", "scary_ghost.pcf", "flag_particles.pcf"]),
    ("unusuals_hats", &[
        "item_fx_unusuals.pcf", "unusual_burning_flames.pcf", "unusual_darkblaze.pcf", "unusual_demonflame.pcf",
        "unusual_ghostly_ghosts.pcf", "unusual_purple_energy.pcf", "unusual_scorching_flames.pcf", "unusual_tesla_coil.pcf",
        "halloween2015_unusuals.pcf", "halloween2016_unusuals.pcf", "halloween2018_unusuals.pcf", "halloween2019_unusuals.pcf",
        "halloween2020_unusuals.pcf", "halloween2021_unusuals.pcf", "halloween2022_unusuals.pcf", "halloween2023_unusuals.pcf",
        "halloween2024_unusuals.pcf", "halloween2025_unusuals.pcf", "halloween2026_unusuals.pcf", "invasion_unusuals.pcf",
        "smissmas2019_unusuals.pcf", "smissmas2020_unusuals.pcf", "smissmas2021_unusuals.pcf", "smissmas2022_unusuals.pcf",
        "smissmas2023_unusuals.pcf", "smissmas2024_unusuals.pcf", "summer2020_unusuals.pcf", "summer2021_unusuals.pcf",
        "summer2022_unusuals.pcf", "summer2023_unusuals.pcf", "summer2024_unusuals.pcf", "summer2025_unusuals.pcf",
    ]),
    ("unusual_weapons", &["weapon_unusual_cool.pcf", "weapon_unusual_energyorb.pcf", "weapon_unusual_hot.pcf", "weapon_unusual_isotope.pcf"]),
    ("player", &["taunt_fx.pcf", "rps.pcf", "killstreak.pcf", "bl_killtaunt.pcf", "class_fx.pcf", "conc_stars.pcf", "item_fx_gameplay.pcf", "disguise.pcf", "nemesis.pcf", "speechbubbles.pcf", "crit.pcf", "cig_smoke.pcf", "rocketjumptrail.pcf"]),
    ("buildings", &["teleport_status.pcf", "player_recent_teleport.pcf", "teleported_fx.pcf", "buildingdamage.pcf", "sparks.pcf"]),
    ("misc", &["bombinomicon.pcf", "training.pcf", "cinefx.pcf", "vgui_menu_particles.pcf", "rankup.pcf", "stamp_spin.pcf", "coin_spin.pcf", "npc_fx.pcf"]),
];
