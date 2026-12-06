//! Data tables derived from CompVMInstaller v1.4.1.
//!
//! Source: `Yttrium-tYcLief/CompVMInstaller` tag `v1.4.1`, files `Form2.vb` and
//! `Form2.Designer.vb` (GPL-3.0). Regenerate with `tools/generate_compvm_data.ps1`.

#[derive(Debug, Clone, Copy)]
pub struct OptionDef {
    /// Stable identifier used for persistence.
    pub key: &'static str,
    pub label: &'static str,
    /// Hidden options still apply when restored from saved settings.
    pub visible: bool,
    pub enabled: bool,
    pub default_checked: bool,
    /// `studiomdl` SMD base names rewritten when this option is selected.
    pub files: &'static [&'static str],
    /// Guide image stem under `assets/compvm/guides/<stem>.jpg`.
    pub guide: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct GroupDef {
    pub title: &'static str,
    pub options: &'static [OptionDef],
}

#[derive(Debug, Clone, Copy)]
pub struct ClassDef {
    pub id: &'static str,
    pub name: &'static str,
    /// Lower-case folder/file fragment (`c_<folder>_animations`).
    pub folder: &'static str,
    /// Additional SMDs rewritten whenever the class has any change.
    pub always_files: &'static [&'static str],
    pub groups: &'static [GroupDef],
}

pub const CLASSES: &[ClassDef] = &[
    ClassDef {
        id: "scout",
        name: "Scout",
        folder: "scout",
        always_files: &[],
        groups: &[
            GroupDef {
                title: "Primary",
                options: &[
                    OptionDef { key: "scouthidescatterguns", label: "Hide Scatterguns", visible: true, enabled: true, default_checked: false, guide: "scout_scattergun", files: &["sg_draw", "sg_idle", "sg_fire", "sg_reload_start", "sg_reload_loop", "sg_reload_end"] },
                    OptionDef { key: "scouthidedoublebarrels", label: "Hide Double Barrels", visible: true, enabled: true, default_checked: false, guide: "scout_fan", files: &["db_draw", "db_idle", "db_fire", "db_reload"] },
                    OptionDef { key: "scouthideshortstop", label: "Hide Shortstop", visible: true, enabled: true, default_checked: false, guide: "scout_shortstop", files: &["ss_draw", "ss_idle", "ss_fire", "ss_reload"] },
                    OptionDef { key: "scouthideshortstoppush", label: "Hide Shortstop Push Anim", visible: true, enabled: true, default_checked: false, guide: "scout_push", files: &["ss_alt_fire"] },
                    OptionDef { key: "scouthideprimaryinspect", label: "Hide Primary Inspects", visible: true, enabled: true, default_checked: false, guide: "scout_scattergun_inspect", files: &["primary_inspect_start", "primary_inspect_idle", "primary_inspect_end", "primary_alt1_inspect_end", "primary_alt1_inspect_idle", "primary_alt1_inspect_start"] },
                ],
            },
            GroupDef {
                title: "Secondary",
                options: &[
                    OptionDef { key: "scouthidepistols", label: "Hide Pistols", visible: true, enabled: true, default_checked: false, guide: "scout_pistol", files: &["p_draw", "p_idle", "p_fire", "p_reload"] },
                    OptionDef { key: "scouthidethrowables", label: "Hide Throwables", visible: true, enabled: true, default_checked: false, guide: "scout_milk", files: &["throw_draw", "throw_idle", "throw_fire"] },
                    OptionDef { key: "scouthidedrinks", label: "Hide Consumables", visible: true, enabled: true, default_checked: false, guide: "scout_drink", files: &["ed_draw", "ed_idle", "ed_throw"] },
                    OptionDef { key: "scouthidesecondaryinspect", label: "Hide Secondary Inspects", visible: true, enabled: true, default_checked: false, guide: "scout_pistol_inspect", files: &["secondary_inspect_start", "secondary_inspect_idle", "secondary_inspect_end", "secondary_alt1_inspect_end", "secondary_alt1_inspect_idle", "secondary_alt1_inspect_start"] },
                ],
            },
            GroupDef {
                title: "Melee",
                options: &[
                    OptionDef { key: "scouthidemelee", label: "Hide Melee", visible: true, enabled: true, default_checked: false, guide: "scout_melee", files: &["b_idle", "b_draw", "b_swing_a", "b_swing_b", "b_swing_c", "b_throw", "wb_draw", "wb_idle", "wb_swing_a", "wb_swing_b", "wb_swing_c", "wb_fire", "wb_grab", "melee_allclass_idle", "melee_allclass_draw", "melee_allclass_swing"] },
                ],
            },
        ],
    },
    ClassDef {
        id: "sniper",
        name: "Sniper",
        folder: "sniper",
        always_files: &[],
        groups: &[
            GroupDef {
                title: "Primary",
                options: &[
                    OptionDef { key: "sniperhiderifles", label: "Hide Sniper Rifles", visible: true, enabled: true, default_checked: false, guide: "sniper_sniperrifle", files: &["draw", "fire", "idle"] },
                    OptionDef { key: "sniperhidehuntsman", label: "Hide Huntsman", visible: true, enabled: true, default_checked: false, guide: "sniper_huntsman", files: &["bw_idle", "bw_draw", "bw_charge", "bw_idle2", "bw_fire", "bw_noammo", "bw_idle3", "bw_shake", "bw_dryfire"] },
                    OptionDef { key: "sniperhideprimaryinspect", label: "Hide Primary Inspects", visible: true, enabled: true, default_checked: false, guide: "sniper_sniperrifle_inspect", files: &["primary_inspect_start", "primary_inspect_idle", "primary_inspect_end", "primary_alt1_inspect_start", "primary_alt1_inspect_idle", "primary_alt1_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Secondary",
                options: &[
                    OptionDef { key: "sniperhidesmgs", label: "Hide SMGs", visible: true, enabled: true, default_checked: false, guide: "sniper_smg", files: &["smg_draw", "smg_idle", "smg_fire", "smg_reload"] },
                    OptionDef { key: "sniperhidethrowables", label: "Hide Throwables", visible: true, enabled: true, default_checked: false, guide: "sniper_jarate", files: &["pj_draw", "pj_idle", "pj_fire"] },
                    OptionDef { key: "sniperhidesecondaryinspect", label: "Hide Secondary Inspects", visible: true, enabled: true, default_checked: false, guide: "sniper_smg_inspect", files: &["secondary_inspect_start", "secondary_inspect_idle", "secondary_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Melee",
                options: &[
                    OptionDef { key: "sniperhidemelee", label: "Hide Melee", visible: true, enabled: true, default_checked: false, guide: "sniper_melee", files: &["m_idle", "m_draw", "m_swing_a", "m_swing_b", "m_swing_c", "melee_allclass_idle", "melee_allclass_draw", "melee_allclass_swing_a", "melee_allclass_swing_b", "melee_allclass_swing_c"] },
                ],
            },
        ],
    },
    ClassDef {
        id: "soldier",
        name: "Soldier",
        folder: "soldier",
        always_files: &["bet_idle", "bet_fire", "bet_draw", "bet_reload_start", "bet_reload_loop", "bet_reload_finish"],
        groups: &[
            GroupDef {
                title: "Primary",
                options: &[
                    OptionDef { key: "soldierhiderockets", label: "Hide Rocket Launchers", visible: true, enabled: true, default_checked: false, guide: "soldier_rocketlauncher", files: &["dh_idle", "dh_fire", "dh_draw", "dh_reload_start", "dh_reload_loop", "dh_reload_finish", "dh_reload_start_alt", "dh_reload_loop_alt", "dh_reload_finish_alt", "mangler_fire_super", "mangler_reload_start", "mangler_reload_loop", "mangler_reload_finish"] },
                    OptionDef { key: "soldierhideoriginal", label: "Hide Original", visible: true, enabled: false, default_checked: true, guide: "soldier_original", files: &[] },
                    OptionDef { key: "soldierhideprimaryinspect", label: "Hide Primary Inspects", visible: true, enabled: true, default_checked: false, guide: "soldier_rocketlauncher_inspect", files: &["primary_inspect_start", "primary_inspect_idle", "primary_inspect_end", "primary_alt1_inspect_start", "primary_alt1_inspect_idle", "primary_alt1_inspect_end"] },
                    OptionDef { key: "soldierhidemangler", label: "Hide Cow Mangler", visible: false, enabled: true, default_checked: false, guide: "soldier_blank", files: &[] },
                ],
            },
            GroupDef {
                title: "Secondary",
                options: &[
                    OptionDef { key: "soldierhideshotguns", label: "Hide Shotguns", visible: true, enabled: true, default_checked: false, guide: "soldier_shotgun", files: &["draw", "idle", "fire", "reload_start", "reload_loop", "reload_end"] },
                    OptionDef { key: "soldierhidebanners", label: "Hide Banners", visible: true, enabled: true, default_checked: false, guide: "soldier_banner", files: &["bb_draw", "bb_idle", "bb_fire_red", "bb_fire_blue", "wh_draw", "wh_idle", "wh_fire_red", "wh_fire_blue"] },
                    OptionDef { key: "soldierhidebison", label: "Hide Bison", visible: true, enabled: true, default_checked: false, guide: "soldier_bison", files: &["bison_draw", "bison_idle", "bison_fire", "bison_reload_start", "bison_reload_loop", "bison_reload_end"] },
                    OptionDef { key: "soldierhidesecondaryinspect", label: "Hide Secondary Inspects", visible: true, enabled: true, default_checked: false, guide: "soldier_shotgun_inspect", files: &["secondary_inspect_start", "secondary_inspect_idle", "secondary_inspect_end", "secondary_alt1_inspect_start", "secondary_alt1_inspect_idle", "secondary_alt1_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Melee",
                options: &[
                    OptionDef { key: "soldierhidemelee", label: "Hide Melee", visible: true, enabled: true, default_checked: false, guide: "soldier_melee", files: &["s_draw", "s_idle", "s_swing_a", "s_swing_b", "s_swing_c", "melee_allclass_draw", "melee_allclass_idle", "melee_allclass_swing"] },
                ],
            },
        ],
    },
    ClassDef {
        id: "demo",
        name: "Demoman",
        folder: "demo",
        always_files: &[],
        groups: &[
            GroupDef {
                title: "Primary",
                options: &[
                    OptionDef { key: "demomanhidegrenades", label: "Hide Grenade Launchers", visible: true, enabled: true, default_checked: false, guide: "demo_grenadelauncher", files: &["g_draw", "g_idle", "g_fire", "g_auto_fire", "g_reload_start", "g_reload_loop", "g_reload_end", "loch_reload_start", "loch_reload_loop", "loch_reload_end"] },
                    OptionDef { key: "demomanhideprimaryinspect", label: "Hide Primary Inspects", visible: true, enabled: true, default_checked: false, guide: "demo_grenadelauncher_inspect", files: &["primary_inspect_start", "primary_inspect_idle", "primary_inspect_end", "primary_alt1_inspect_start", "primary_alt1_inspect_idle", "primary_alt1_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Secondary",
                options: &[
                    OptionDef { key: "demomanhidestickybombs", label: "Hide Stickybomb Launchers", visible: true, enabled: true, default_checked: false, guide: "demo_stickybomb", files: &["sb_idle", "sb_fire", "sb_draw", "sb_autofire", "sb_reload_start", "sb_reload_loop", "sb_reload_end"] },
                    OptionDef { key: "demomanhidesecondaryinspect", label: "Hide Secondary Inspects", visible: true, enabled: true, default_checked: false, guide: "demo_stickybomb_inspect", files: &["secondary_inspect_start", "secondary_inspect_idle", "secondary_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Melee",
                options: &[
                    OptionDef { key: "demomanhidemelee", label: "Hide Melee", visible: true, enabled: true, default_checked: false, guide: "demo_melee", files: &["b_draw", "b_idle", "b_swing_a", "b_swing_b", "b_swing_c", "melee_allclass_draw", "melee_allclass_idle", "melee_allclass_swing_a", "melee_allclass_swing_b", "melee_allclass_swing_c", "cm_draw", "cm_swing_a", "cm_swing_b", "cm_swing_c"] },
                ],
            },
        ],
    },
    ClassDef {
        id: "medic",
        name: "Medic",
        folder: "medic",
        always_files: &[],
        groups: &[
            GroupDef {
                title: "Primary",
                options: &[
                    OptionDef { key: "medichideprimaries", label: "Hide Primaries", visible: true, enabled: true, default_checked: false, guide: "medic_syringegun", files: &["sg_draw", "sg_idle", "sg_fire", "sg_reload"] },
                    OptionDef { key: "medichideprimaryinspect", label: "Hide Primary Inspects", visible: false, enabled: true, default_checked: false, guide: "medic_blank", files: &["primary_inspect_start", "primary_inspect_idle", "primary_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Secondary",
                options: &[
                    OptionDef { key: "medichidemediguns", label: "Hide Mediguns", visible: true, enabled: true, default_checked: false, guide: "medic_medigun", files: &["draw", "idle", "fire_on", "fire_loop", "fire_off"] },
                    OptionDef { key: "medichidesecondaryinspect", label: "Hide Secondary Inspects", visible: true, enabled: true, default_checked: false, guide: "medic_medigun_inspect", files: &["secondary_inspect_start", "secondary_inspect_idle", "secondary_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Melee",
                options: &[
                    OptionDef { key: "medichidemelee", label: "Hide Melee", visible: true, enabled: true, default_checked: false, guide: "medic_melee", files: &["bs_draw", "bs_idle", "bs_swing_a", "bs_swing_b", "bs_swing_c", "melee_allclass_draw", "melee_allclass_idle", "melee_allclass_swing"] },
                ],
            },
        ],
    },
    ClassDef {
        id: "heavy",
        name: "Heavy",
        folder: "heavy",
        always_files: &[],
        groups: &[
            GroupDef {
                title: "Primary",
                options: &[
                    OptionDef { key: "heavyhideminiguns", label: "Hide Miniguns", visible: true, enabled: true, default_checked: false, guide: "heavy_minigun", files: &["m_idle", "m_fire", "m_draw", "m_spool_up", "m_spool_down", "m_spool_idle"] },
                    OptionDef { key: "heavyhideprimaryinspect", label: "Hide Primary Inspects", visible: true, enabled: true, default_checked: false, guide: "heavy_minigun_inspect", files: &["primary_inspect_start", "primary_inspect_idle", "primary_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Secondary",
                options: &[
                    OptionDef { key: "heavyhideshotguns", label: "Hide Shotguns", visible: true, enabled: true, default_checked: false, guide: "heavy_shotgun", files: &["draw", "idle", "fire", "reload_start", "reload_loop", "reload_end"] },
                    OptionDef { key: "heavyhideconsumables", label: "Hide Consumables", visible: true, enabled: true, default_checked: false, guide: "heavy_sandvich", files: &["sw_draw", "sw_idle"] },
                    OptionDef { key: "heavyhidesecondaryinspect", label: "Hide Secondary Inspects", visible: true, enabled: true, default_checked: false, guide: "heavy_shotgun_inspect", files: &["secondary_inspect_start", "secondary_inspect_idle", "secondary_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Melee",
                options: &[
                    OptionDef { key: "heavyhidemelee", label: "Hide Melee", visible: true, enabled: true, default_checked: false, guide: "heavy_fists", files: &["f_swing_left", "f_swing_right", "f_swing_crit", "f_idle", "f_draw", "bg_swing_left", "bg_swing_right", "bg_swing_crit", "bg_idle", "bg_draw", "melee_allclass_draw", "melee_allclass_idle", "melee_allclass_swing"] },
                ],
            },
        ],
    },
    ClassDef {
        id: "pyro",
        name: "Pyro",
        folder: "pyro",
        always_files: &[],
        groups: &[
            GroupDef {
                title: "Primary",
                options: &[
                    OptionDef { key: "pyrohideflamethrowers", label: "Hide Flamethrowers", visible: true, enabled: true, default_checked: false, guide: "pyro_flamethrower", files: &["ft_idle", "ft_fire", "ft_draw", "ft_alt_fire", "df_idle", "df_fire"] },
                    OptionDef { key: "pyrohideprimaryinspect", label: "Hide Primary Inspects", visible: true, enabled: true, default_checked: false, guide: "pyro_flamethrower_inspect", files: &["primary_inspect_start", "primary_inspect_idle", "primary_inspect_end", "primary_alt1_inspect_start", "primary_alt1_inspect_idle", "primary_alt1_inspect_end", "dragons_fury_inspect_start", "dragons_fury_inspect_idle"] },
                ],
            },
            GroupDef {
                title: "Secondary",
                options: &[
                    OptionDef { key: "pyrohideshotguns", label: "Hide Shotguns", visible: true, enabled: true, default_checked: false, guide: "pyro_shotgun", files: &["draw", "idle", "fire", "reload_start", "reload_loop", "reload_end"] },
                    OptionDef { key: "pyrohideflareguns", label: "Hide Flare Guns", visible: true, enabled: true, default_checked: false, guide: "pyro_flaregun", files: &["fg_draw", "fg_idle", "fg_fire", "mm_draw", "mm_idle", "mm_fire"] },
                    OptionDef { key: "pyrohidethermalthruster", label: "Hide Thermal Thruster", visible: true, enabled: true, default_checked: false, guide: "pyro_thermalthruster", files: &["rocketpack_draw", "rocketpack_holster", "rocketpack_idle", "rocketpack_idle2"] },
                    OptionDef { key: "pyrohidegaspasser", label: "Hide Gas Passer", visible: true, enabled: true, default_checked: false, guide: "pyro_gaspasser", files: &["gascan_draw", "gascan_idle", "gascan_fire"] },
                    OptionDef { key: "pyrohidesecondaryinspect", label: "Hide Secondary Inspects", visible: true, enabled: true, default_checked: false, guide: "pyro_shotgun_inspect", files: &["secondary_inspect_start", "secondary_inspect_idle", "secondary_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Melee",
                options: &[
                    OptionDef { key: "pyrohidemelee", label: "Hide Melee", visible: true, enabled: true, default_checked: false, guide: "pyro_melee", files: &["fa_idle", "fa_draw", "fa_swing_a", "fa_swing_b", "fa_swing_c", "slap", "slap_draw", "slap_idle", "slap2", "slap3", "slap_idle2", "melee_allclass_draw", "melee_allclass_idle", "melee_allclass_swing"] },
                ],
            },
        ],
    },
    ClassDef {
        id: "spy",
        name: "Spy",
        folder: "spy",
        always_files: &[],
        groups: &[
            GroupDef {
                title: "Primary",
                options: &[
                    OptionDef { key: "spyhiderevolvers", label: "Hide Revolvers", visible: true, enabled: true, default_checked: false, guide: "spy_revolver", files: &["draw", "idle", "fire", "reload", "reload2"] },
                    OptionDef { key: "spyhideprimaryinspect", label: "Hide Primary Inspects", visible: true, enabled: true, default_checked: false, guide: "spy_revolver_inspect", files: &["secondary_inspect_start", "secondary_inspect_idle", "secondary_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Secondary",
                options: &[
                    OptionDef { key: "spyhidesappers", label: "Hide Sappers", visible: true, enabled: true, default_checked: false, guide: "spy_sapper", files: &["c_sapper_draw", "c_sapper_drawDeployed", "c_sapper_idle", "c_sd_sapper_draw", "c_sd_sapper_idle"] },
                ],
            },
            GroupDef {
                title: "Melee",
                options: &[
                    OptionDef { key: "spyhidemelee", label: "Hide Melee", visible: true, enabled: true, default_checked: false, guide: "spy_knife", files: &["eternal_draw", "eternal_idle", "eternal_stab_a", "eternal_stab_b", "eternal_stab_c", "eternal_backstab", "eternal_backstab_up", "eternal_backstab_down", "eternal_backstab_idle", "eternal_stun", "melee_allclass_draw", "melee_allclass_idle", "melee_allclass_swing", "acr_draw", "acr_idle", "acr_stab_a", "acr_stab_b", "acr_stab_c", "acr_backstab", "acr_backstab_up", "acr_backstab_down", "acr_backstab_idle", "acr_stun", "knife_draw", "knife_idle", "knife_stab_a", "knife_stab_b", "knife_stab_c", "knife_backstab", "knife_backstab_up", "knife_backstab_down", "knife_backstab_idle", "knife_stun"] },
                    OptionDef { key: "spyhidemeleeinspect", label: "Hide Melee Inspects", visible: true, enabled: true, default_checked: false, guide: "spy_knife_inspect", files: &["melee_inspect_start", "melee_inspect_idle", "melee_inspect_end"] },
                ],
            },
            GroupDef {
                title: "PDA",
                options: &[
                    OptionDef { key: "spyhideinviswatch", label: "Hide Invis Watches", visible: true, enabled: false, default_checked: false, guide: "spy_blank", files: &[] },
                    OptionDef { key: "spyhidedeadringer", label: "Hide Dead Ringer", visible: true, enabled: false, default_checked: false, guide: "spy_blank", files: &[] },
                    OptionDef { key: "spyhidedisguisekit", label: "Hide Disguise Kit", visible: true, enabled: false, default_checked: false, guide: "spy_blank", files: &["offhand_draw", "offhand_idle", "offhand_holster"] },
                ],
            },
        ],
    },
    ClassDef {
        id: "engineer",
        name: "Engineer",
        folder: "engineer",
        always_files: &[],
        groups: &[
            GroupDef {
                title: "Primary",
                options: &[
                    OptionDef { key: "engineerhideshotguns", label: "Hide Shotguns", visible: true, enabled: true, default_checked: false, guide: "engineer_shotgun", files: &["fj_draw", "fj_idle", "fj_fire", "fj_fire_alt", "fj_reload_start", "fj_reload_loop", "fj_reload_end"] },
                    OptionDef { key: "engineerhidepomson", label: "Hide Pomson", visible: true, enabled: true, default_checked: false, guide: "engineer_pomson", files: &["pomson_draw", "pomson_idle", "pomson_fire", "pomson_reload_start", "pomson_reload_loop", "pomson_reload_end"] },
                    OptionDef { key: "engineerhideprimaryinspect", label: "Hide Primary Inspects", visible: true, enabled: true, default_checked: false, guide: "engineer_shotgun_inspect", files: &["primary_inspect_start", "primary_inspect_idle", "primary_inspect_end", "primary_alt1_inspect_start", "primary_alt1_inspect_idle", "primary_alt1_inspect_end"] },
                ],
            },
            GroupDef {
                title: "Secondary",
                options: &[
                    OptionDef { key: "engineerhidepistols", label: "Hide Pistols", visible: true, enabled: true, default_checked: false, guide: "engineer_pistol", files: &["pstl_draw", "pstl_idle", "pstl_fire", "pstl_reload"] },
                    OptionDef { key: "engineerhidewrangler", label: "Hide Wrangler", visible: true, enabled: true, default_checked: false, guide: "engineer_wrangler", files: &["wgl_draw", "wgl_idle", "wgl_reload_start", "wgl_reload_loop", "wgl_reload_end", "wgl_idle_rare"] },
                    OptionDef { key: "engineerhidesecondaryinspect", label: "Hide Secondary Inspects", visible: true, enabled: true, default_checked: false, guide: "engineer_pistol_inspect", files: &["secondary_inspect_start", "secondary_inspect_idle", "secondary_inspect_end", "secondary_alt1_inspect_start", "secondary_alt1_inspect_idle", "secondary_alt1_inspect_end", "secondary_alt2_inspect_start", "secondary_alt2_inspect_idle", "secondary_alt2_inspect_end"] },
                    OptionDef { key: "engineerhideshortcircuit", label: "Hide Short Circuit", visible: false, enabled: true, default_checked: false, guide: "engineer_blank", files: &[] },
                ],
            },
            GroupDef {
                title: "Melee",
                options: &[
                    OptionDef { key: "engineerhidewrenches", label: "Hide Wrenches", visible: true, enabled: true, default_checked: false, guide: "engineer_wrench", files: &["pdq_idle_tap", "pdq_draw", "pdq_swing_a", "pdq_swing_b", "pdq_swing_c", "spk_idle_tap", "spk_draw", "spk_swing_a", "spk_swing_b", "spk_swing_c", "melee_allclass_idle", "melee_allclass_draw", "melee_allclass_swing"] },
                    OptionDef { key: "engineerhidegunslinger", label: "Hide Gunslinger", visible: true, enabled: true, default_checked: false, guide: "engineer_gunslinger", files: &["gun_idle", "gun_draw", "gun_swing_a", "gun_swing_B", "gun_idle_rare"] },
                    OptionDef { key: "engineerhidemeleeinspect", label: "Hide Melee Inspects", visible: true, enabled: true, default_checked: false, guide: "engineer_wrench_inspect", files: &["melee_inspect_start", "melee_inspect_idle", "melee_inspect_end"] },
                ],
            },
            GroupDef {
                title: "PDA",
                options: &[
                    OptionDef { key: "engineerhidepda", label: "Hide PDA", visible: true, enabled: true, default_checked: false, guide: "engineer_pda_build", files: &["pda_idle", "pda_draw", "bld_idle", "bld_draw"] },
                    OptionDef { key: "engineerhidetoolbox", label: "Hide Toolbox Carry Anim", visible: true, enabled: true, default_checked: false, guide: "engineer_toolbox", files: &["box_idle", "box_draw"] },
                ],
            },
        ],
    },
];

/// Look up a class by its stable id.
pub fn class_by_id(id: &str) -> Option<&'static ClassDef> {
    CLASSES.iter().find(|c| c.id == id)
}

/// All selectable options, flattened.
pub fn all_options() -> impl Iterator<Item = &'static OptionDef> {
    CLASSES.iter().flat_map(|c| c.groups.iter().flat_map(|g| g.options.iter()))
}

/// Initial selection map matching the defaults in the original installer.
pub fn default_selections() -> std::collections::BTreeMap<String, bool> {
    all_options()
        .map(|option| (option.key.to_string(), option.default_checked))
        .collect()
}
