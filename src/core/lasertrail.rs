//! `core.lasertrail` — Laser Trail editor and addon generator.
//!
//! Port of the upstream `vadlo/laser-trail_tf2` GUI (`gui/src/editor.rs` +
//! `gui/src/main.rs`, mod v1.0.8). The original app edits a loose mod folder in
//! place; here the pristine assets are embedded in the preloader and written to
//! a normal `lasertrail` addon, so the result is packed and preloaded by the
//! usual install pipeline.
//!
//! PCF handling intentionally mirrors the upstream implementation:
//! * every `DmeParticleSystemDefinition` whose name starts with `laser` is a
//!   layer;
//! * thickness scales `radius`/`Radius Random`;
//! * length changes `Lifetime Random` while keeping its min/max ratio;
//! * brightness scales `Alpha Fade and Decay.start_alpha`;
//! * density changes `emission_rate` and grows `max_particles` when needed;
//! * colour is written to the system colour and `Color Random`, with the core
//!   layer shaded lighter than the halo layers.

use std::path::{Path, PathBuf};

use super::pcf::{extract_elements, merge_pcf_files, AttrValue, PcfFile};

pub const EMBEDDED: include_dir::Dir<'_> =
    include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/lasertrail");

/// Rocket impact prediction (from RocketPrediction): an arrow at the rocket and
/// a traced particle that previews the explosion where the rocket will hit.
pub const PREDICTION: include_dir::Dir<'_> =
    include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/rocketprediction");



/// Folder name under `config.addons_dir`.
pub const ADDON_FOLDER: &str = "lasertrail";
pub const ADDON_NAME: &str = "Laser Trail";
pub const ADDON_TYPE: &str = "Misc";

/// Rockets travel at roughly this speed; used for the length estimate.
pub const ROCKET_SPEED: f32 = 1100.0;

/// PCFs edited by the original app.
pub const PCF_FILES: [&str; 2] = ["rockettrail.pcf", "rockettrail_dx80.pcf"];

// ---------------------------------------------------------------------------
// attribute helpers
// ---------------------------------------------------------------------------

fn attr<'a>(p: &'a PcfFile, elem: usize, name: &str) -> Option<&'a AttrValue> {
    p.elements.get(elem)?.attributes.get(name.as_bytes())
}

pub fn get_float(p: &PcfFile, elem: usize, name: &str) -> Option<f32> {
    match attr(p, elem, name) {
        Some(AttrValue::Float(x)) | Some(AttrValue::Time(x)) => Some(*x),
        _ => None,
    }
}

pub fn get_int(p: &PcfFile, elem: usize, name: &str) -> Option<i32> {
    match attr(p, elem, name) {
        Some(AttrValue::Integer(x)) => Some(*x),
        _ => None,
    }
}

pub fn get_str<'a>(p: &'a PcfFile, elem: usize, name: &str) -> Option<&'a [u8]> {
    match attr(p, elem, name) {
        Some(AttrValue::String(s)) => Some(s.as_slice()),
        _ => None,
    }
}

pub fn get_color(p: &PcfFile, elem: usize, name: &str) -> Option<[u8; 4]> {
    match attr(p, elem, name) {
        Some(AttrValue::Color(c)) => Some(*c),
        _ => None,
    }
}

pub fn element_array(p: &PcfFile, elem: usize, name: &str) -> Vec<u32> {
    match attr(p, elem, name) {
        Some(AttrValue::ElementArray(items)) => items.clone(),
        _ => Vec::new(),
    }
}

fn set_float(p: &mut PcfFile, elem: usize, name: &str, value: f32) {
    p.set_attribute_value(elem, name, AttrValue::Float(value));
}

fn set_int(p: &mut PcfFile, elem: usize, name: &str, value: i32) {
    p.set_attribute_value(elem, name, AttrValue::Integer(value));
}

fn set_color(p: &mut PcfFile, elem: usize, name: &str, value: [u8; 4]) {
    p.set_attribute_value(elem, name, AttrValue::Color(value));
}

// ---------------------------------------------------------------------------
// laser layer discovery
// ---------------------------------------------------------------------------

pub fn child_index(p: &PcfFile, sys: usize, list: &str, fn_name: &str) -> Option<usize> {
    for i in element_array(p, sys, list) {
        if get_str(p, i as usize, "functionName") == Some(fn_name.as_bytes()) {
            return Some(i as usize);
        }
    }
    None
}

pub fn laser_systems(p: &PcfFile) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, e) in p.elements.iter().enumerate() {
        if p.type_name(e) == b"DmeParticleSystemDefinition" && e.element_name.starts_with(b"laser") {
            out.push(i);
        }
    }
    out
}

pub fn layer_of(name: &[u8]) -> &'static str {
    let n = String::from_utf8_lossy(name).to_lowercase();
    if n.contains("core") {
        "core"
    } else if n.contains("halo4") {
        "halo4"
    } else if n.contains("halo3") {
        "halo3"
    } else if n.contains("halo2") {
        "halo2"
    } else if n.contains("halo1") {
        "halo1"
    } else if n.contains("glow") {
        "glow"
    } else {
        "trail"
    }
}

/// Halo layers keep the requested colour; inner layers are mixed towards white
/// so the core looks brighter than the surrounding glow.
pub fn shade(rgb: [u8; 3], layer: &str) -> [u8; 4] {
    let f = match layer {
        "core" => 0.60,
        "halo1" | "glow" => 0.25,
        "halo2" => 0.12,
        _ => 0.0,
    };
    let mix = |c: u8| -> u8 { (c as f32 + (255.0 - c as f32) * f).round() as u8 };
    [mix(rgb[0]), mix(rgb[1]), mix(rgb[2]), 255]
}

fn round3(x: f32) -> f32 {
    (x * 1000.0).round() / 1000.0
}

// ---------------------------------------------------------------------------
// state + edits
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct LayerState {
    pub index: usize,
    pub name: String,
    pub layer: String,
    pub radius: f32,
    pub lifetime_min: f32,
    pub lifetime_max: f32,
    pub alpha_start: f32,
    pub alpha_end: f32,
    pub rate: f32,
    pub max_particles: i32,
    pub color: [u8; 4],
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub layers: Vec<LayerState>,
    pub core_radius: f32,
    pub widest_radius: f32,
    pub core_alpha: f32,
    pub halo_alpha: f32,
    pub lifetime_min: f32,
    pub lifetime_max: f32,
    pub rate: f32,
    pub base_color: [u8; 3],
}

fn system_lifetime(p: &PcfFile, sys: usize) -> (f32, f32) {
    if let Some(i) = child_index(p, sys, "initializers", "Lifetime Random") {
        return (
            get_float(p, i, "lifetime_min").unwrap_or(0.0),
            get_float(p, i, "lifetime_max").unwrap_or(0.0),
        );
    }
    (0.0, 0.0)
}

fn system_alpha(p: &PcfFile, sys: usize) -> (f32, f32) {
    if let Some(i) = child_index(p, sys, "operators", "Alpha Fade and Decay") {
        return (
            get_float(p, i, "start_alpha").unwrap_or(0.0),
            get_float(p, i, "end_alpha").unwrap_or(0.0),
        );
    }
    (0.0, 0.0)
}

fn system_rate(p: &PcfFile, sys: usize) -> f32 {
    for i in element_array(p, sys, "emitters") {
        if let Some(r) = get_float(p, i as usize, "emission_rate") {
            return r;
        }
    }
    0.0
}

pub fn read_state(p: &PcfFile) -> State {
    let mut st = State::default();
    for sys in laser_systems(p) {
        let (lmin, lmax) = system_lifetime(p, sys);
        let (a0, a1) = system_alpha(p, sys);
        st.layers.push(LayerState {
            index: sys,
            name: String::from_utf8_lossy(&p.elements[sys].element_name).to_string(),
            layer: layer_of(&p.elements[sys].element_name).to_string(),
            radius: get_float(p, sys, "radius").unwrap_or(1.0),
            lifetime_min: lmin,
            lifetime_max: lmax,
            alpha_start: a0,
            alpha_end: a1,
            rate: system_rate(p, sys),
            max_particles: get_int(p, sys, "max_particles").unwrap_or(0),
            color: get_color(p, sys, "color").unwrap_or([255, 255, 255, 255]),
        });
    }
    if st.layers.is_empty() {
        return st;
    }
    st.core_radius = st
        .layers
        .iter()
        .find(|l| l.layer == "core")
        .map(|l| l.radius)
        .unwrap_or(0.0);
    st.widest_radius = st.layers.iter().map(|l| l.radius).fold(0.0f32, f32::max);
    st.core_alpha = st
        .layers
        .iter()
        .find(|l| l.layer == "core")
        .map(|l| l.alpha_start)
        .unwrap_or(0.0);
    st.halo_alpha = st
        .layers
        .iter()
        .find(|l| l.layer == "halo4")
        .or_else(|| st.layers.iter().find(|l| l.layer.starts_with("halo")))
        .map(|l| l.alpha_start)
        .unwrap_or(0.0);
    st.lifetime_min = st.layers[0].lifetime_min;
    st.lifetime_max = st.layers[0].lifetime_max;
    st.rate = st.layers[0].rate;
    let base = st
        .layers
        .iter()
        .find(|l| l.layer == "halo4")
        .or_else(|| st.layers.iter().find(|l| l.layer.starts_with("halo")))
        .or_else(|| st.layers.iter().find(|l| l.layer == "core"))
        .map(|l| l.color)
        .unwrap_or([255, 255, 255, 255]);
    st.base_color = [base[0], base[1], base[2]];
    st
}

pub struct Edit {
    pub scale: f32,
    pub lifetime_max: f32,
    pub rate: f32,
    pub alpha_scale: f32,
    pub color: [u8; 3],
    pub change_scale: bool,
    pub change_lifetime: bool,
    pub change_rate: bool,
    pub change_alpha: bool,
    pub change_color: bool,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        !(self.change_scale
            || self.change_lifetime
            || self.change_rate
            || self.change_alpha
            || self.change_color)
    }
}

pub fn apply(p: &mut PcfFile, st: &State, e: &Edit) {
    let ratio = if st.lifetime_min > 0.0 {
        (st.lifetime_max / st.lifetime_min).max(1.0)
    } else {
        1.2
    };
    let lmax = if e.change_lifetime {
        e.lifetime_max
    } else {
        st.lifetime_max
    };
    let lmin = if e.change_lifetime {
        lmax / ratio
    } else {
        st.lifetime_min
    };
    let rate = if e.change_rate { e.rate } else { st.rate };

    for li in &st.layers {
        if e.change_scale {
            let r = round3(li.radius * e.scale);
            set_radius(p, li.index, r);
        }
        if e.change_lifetime {
            set_lifetime(p, li.index, round3(lmin), round3(lmax));
        }
        if e.change_rate {
            set_emission_rate(p, li.index, e.rate);
        }
        if e.change_rate || e.change_lifetime {
            let needed = ((rate.max(1.0) * lmax * 1.5) as i32).clamp(32, 4000);
            if needed > li.max_particles {
                set_int(p, li.index, "max_particles", needed);
            }
        }
        if e.change_alpha {
            let a = (li.alpha_start * e.alpha_scale).clamp(0.0, 1.0);
            set_alpha(p, li.index, round3(a));
        }
        if e.change_color {
            set_layer_color(p, li.index, e.color);
        }
    }
}

pub fn set_radius(p: &mut PcfFile, sys: usize, r: f32) {
    set_float(p, sys, "radius", r);
    for i in element_array(p, sys, "initializers") {
        if get_str(p, i as usize, "functionName") == Some(b"Radius Random") {
            set_float(p, i as usize, "radius_min", r);
            set_float(p, i as usize, "radius_max", r);
        }
    }
}

pub fn set_lifetime(p: &mut PcfFile, sys: usize, min: f32, max: f32) {
    if let Some(i) = child_index(p, sys, "initializers", "Lifetime Random") {
        set_float(p, i, "lifetime_min", min);
        set_float(p, i, "lifetime_max", max);
    }
}

pub fn set_emission_rate(p: &mut PcfFile, sys: usize, rate: f32) {
    for i in element_array(p, sys, "emitters") {
        set_float(p, i as usize, "emission_rate", rate);
    }
}

pub fn set_alpha(p: &mut PcfFile, sys: usize, start: f32) {
    if let Some(i) = child_index(p, sys, "operators", "Alpha Fade and Decay") {
        set_float(p, i, "start_alpha", start);
    }
}

pub fn set_layer_color(p: &mut PcfFile, sys: usize, rgb: [u8; 3]) {
    let layer = layer_of(&p.elements[sys].element_name);
    let col = shade(rgb, layer);
    set_color(p, sys, "color", col);
    for i in element_array(p, sys, "initializers") {
        if get_str(p, i as usize, "functionName") == Some(b"Color Random") {
            set_color(p, i as usize, "color1", col);
            set_color(p, i as usize, "color2", col);
        }
    }
}

// ---------------------------------------------------------------------------
// embedded assets + addon generation
// ---------------------------------------------------------------------------

pub fn addon_dir(addons_dir: &Path) -> PathBuf {
    addons_dir.join(ADDON_FOLDER)
}

/// Return a ready-to-edit addon, creating it from the embedded mod if needed.
pub fn create_addon(addons_dir: &Path) -> Result<PathBuf, String> {
    ensure_addon(addons_dir)
}

fn write_embedded_file(rel: &Path, dest: &Path) -> Result<(), String> {
    let Some(file) = EMBEDDED.get_file(rel) else {
        return Err(format!("Bundled laser-trail asset is missing: {}", rel.display()));
    };
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
    }
    std::fs::write(dest, file.contents())
        .map_err(|e| format!("Could not write {}: {e}", dest.display()))
}

fn write_mod_json(dir: &Path) -> Result<(), String> {
    let metadata = serde_json::json!({
        "addon_name": ADDON_NAME,
        "contents": ["Particles", "Materials"],
        "description": "Laser projectile trails (laser-trail_tf2) tuned in the Laser Trail tab.",
        "type": ADDON_TYPE,
    });
    std::fs::write(
        dir.join("mod.json"),
        serde_json::to_string_pretty(&metadata).unwrap_or_default(),
    )
    .map_err(|e| format!("Could not write {}: {e}", dir.join("mod.json").display()))
}

fn copy_embedded_dir(dir: &include_dir::Dir<'_>, addon: &Path) -> Result<(), String> {
    for file in dir.files() {
        let rel = file.path();
        let dest = addon.join(rel);
        if !dest.exists() {
            write_embedded_file(rel, &dest)?;
        }
    }
    for sub in dir.dirs() {
        copy_embedded_dir(sub, addon)?;
    }
    Ok(())
}

/// Create the addon from the embedded mod and fill in anything that is
/// missing. Existing PCFs are left untouched so repeated applies do not undo
/// previous tuning; use [`reset_to_original`] to restore them.
pub fn ensure_addon(addons_dir: &Path) -> Result<PathBuf, String> {
    let dir = addon_dir(addons_dir);
    std::fs::create_dir_all(dir.join("particles"))
        .map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    copy_embedded_dir(&EMBEDDED, &dir)?;
    write_mod_json(&dir)?;
    Ok(dir)
}

fn decode_embedded(name: &str) -> Result<PcfFile, String> {
    let rel = format!("particles/{name}");
    let bytes = EMBEDDED
        .get_file(&rel)
        .ok_or_else(|| format!("Bundled {rel} is missing."))?
        .contents();
    let mut pcf = PcfFile::new(PathBuf::from(name));
    pcf.decode_bytes(bytes)
        .map_err(|e| format!("{name}: {e}"))?;
    Ok(pcf)
}

/// State of the pristine embedded mod (used before the addon is generated).
pub fn load_state_from_embedded() -> Result<State, String> {
    let pcf = decode_embedded(PCF_FILES[0])?;
    Ok(read_state(&pcf))
}

/// State of the generated addon, falling back to the embedded mod.
pub fn load_state(addons_dir: &Path) -> Result<State, String> {
    load_state_from_addon(addons_dir)
}

/// State of the generated addon, falling back to the embedded mod.
pub fn load_state_from_addon(addons_dir: &Path) -> Result<State, String> {
    let path = addon_dir(addons_dir).join("particles").join(PCF_FILES[0]);
    if path.is_file() {
        let pcf = PcfFile::load(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(read_state(&pcf))
    } else {
        load_state_from_embedded()
    }
}

// ---------------------------------------------------------------------------
// rocket impact prediction
// ---------------------------------------------------------------------------

pub fn prediction_present(p: &PcfFile) -> bool {
    p.elements.iter().any(|e| {
        p.type_name(e) == b"DmeParticleSystemDefinition"
            && e.element_name == b"rockettrail_prediction"
    })
}

/// Whether the generated addon currently contains the prediction systems.
pub fn prediction_enabled(addons_dir: &Path) -> bool {
    let path = addon_dir(addons_dir).join("particles").join(PCF_FILES[0]);
    PcfFile::load(&path)
        .map(|pcf| prediction_present(&pcf))
        .unwrap_or(false)
}

fn decode_prediction(name: &str) -> Result<PcfFile, String> {
    let rel = format!("particles/{name}");
    let bytes = PREDICTION
        .get_file(&rel)
        .ok_or_else(|| format!("Bundled rocket prediction {rel} is missing."))?
        .contents();
    let mut pcf = PcfFile::new(PathBuf::from(name));
    pcf.decode_bytes(bytes)
        .map_err(|e| format!("rocket prediction {name}: {e}"))?;
    Ok(pcf)
}

fn prediction_system(p: &PcfFile, name: &str) -> Option<usize> {
    p.elements.iter().position(|e| {
        p.type_name(e) == b"DmeParticleSystemDefinition" && e.element_name == name.as_bytes()
    })
}

fn attach_prediction_children(p: &mut PcfFile, impact: bool, marker: bool) -> Result<(), String> {
    let rocket = prediction_system(p, "rockettrail")
        .ok_or_else(|| "rockettrail system not found for rocket prediction.".to_string())?;
    let mut children = element_array(p, rocket, "children");
    let mut attach = Vec::new();
    if impact {
        attach.push("rockettrail_prediction");
    }
    if marker {
        attach.push("rockettrail_arrow4");
    }
    for name in attach {
        let child = p
            .elements
            .iter()
            .enumerate()
            .find(|(_, e)| {
                p.type_name(e) == b"DmeParticleChild" && e.element_name == name.as_bytes()
            })
            .map(|(i, _)| i as u32)
            .ok_or_else(|| format!("rocket prediction child {name} was not merged."))?;
        if !children.contains(&child) {
            children.push(child);
        }
    }
    p.set_attribute_value(rocket, "children", AttrValue::ElementArray(children));
    Ok(())
}

fn add_prediction(p: &mut PcfFile, impact: bool, marker: bool) -> Result<(), String> {
    if !impact && !marker {
        return Ok(());
    }
    let mut names: Vec<String> = Vec::new();
    if impact {
        names.push("rockettrail_prediction".to_string());
        names.push("rockettrail_prediction_explosion".to_string());
    }
    if marker {
        names.push("rockettrail_arrow4".to_string());
    }
    let missing: Vec<String> = names
        .into_iter()
        .filter(|name| prediction_system(p, name).is_none())
        .collect();
    if !missing.is_empty() {
        let file_name = p
            .input_file
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let source = if file_name.eq_ignore_ascii_case("rockettrail_dx80.pcf") {
            "rockettrail_dx80.pcf"
        } else {
            "rockettrail.pcf"
        };
        let prediction = decode_prediction(source)?;
        let extracted = extract_elements(&prediction, &missing);
        merge_pcf_files(p, &extracted)
            .map_err(|e| format!("Could not merge rocket prediction: {e}"))?;
    }
    attach_prediction_children(p, impact, marker)
}

/// Values shown in the interface for the rocket prediction section.
#[derive(Debug, Clone, Copy)]
pub struct PredictionSettings {
    pub impact: bool,
    pub marker: bool,
    /// Multiplier applied to the explosion preview sphere.
    pub ball_scale: f32,
    pub ball_color: [u8; 3],
}

/// Desired prediction values written by Apply.
#[derive(Debug, Clone, Copy)]
pub struct PredictionOptions {
    pub impact: bool,
    pub marker: bool,
    pub ball_scale: f32,
    pub ball_color: [u8; 3],
}

impl Default for PredictionSettings {
    fn default() -> Self {
        PredictionSettings {
            impact: false,
            marker: false,
            ball_scale: 1.0,
            ball_color: [255, 108, 0],
        }
    }
}

fn ball_values(p: &PcfFile) -> Option<(f32, f32, f32, [u8; 3])> {
    let sys = prediction_system(p, "rockettrail_prediction_explosion")?;
    let system_radius = get_float(p, sys, "radius").unwrap_or(5.0);
    let (radius_min, radius_max) = child_index(p, sys, "initializers", "Radius Random")
        .map(|i| {
            (
                get_float(p, i, "radius_min").unwrap_or(150.0),
                get_float(p, i, "radius_max").unwrap_or(150.0),
            )
        })
        .unwrap_or((150.0, 150.0));
    let color = child_index(p, sys, "initializers", "Color Random")
        .and_then(|i| get_color(p, i, "color1"))
        .map(|c| [c[0], c[1], c[2]])
        .unwrap_or([255, 108, 0]);
    Some((system_radius, radius_min, radius_max, color))
}

/// Reference values from the bundled prediction mod, so size is a multiplier.
fn ball_defaults() -> (f32, f32, f32, [u8; 3]) {
    decode_prediction("rockettrail.pcf")
        .ok()
        .and_then(|pcf| ball_values(&pcf))
        .unwrap_or((5.0, 150.0, 150.0, [255, 108, 0]))
}

fn settings_from_pcf(p: &PcfFile) -> PredictionSettings {
    let impact = prediction_system(p, "rockettrail_prediction").is_some();
    let marker = prediction_system(p, "rockettrail_arrow4").is_some();
    let (_, _, base_max, base_color) = ball_defaults();
    let (ball_scale, ball_color) = ball_values(p)
        .map(|(_, _, radius_max, color)| {
            (
                if base_max.abs() > 1e-4 { radius_max / base_max } else { 1.0 },
                color,
            )
        })
        .unwrap_or((1.0, base_color));
    PredictionSettings {
        impact,
        marker,
        ball_scale: ball_scale.clamp(0.05, 20.0),
        ball_color,
    }
}

/// Currently applied prediction values of the generated addon.
pub fn read_prediction_settings(addons_dir: &Path) -> PredictionSettings {
    let path = addon_dir(addons_dir).join("particles").join(PCF_FILES[0]);
    match PcfFile::load(&path) {
        Ok(pcf) => settings_from_pcf(&pcf),
        Err(_) => PredictionSettings::default(),
    }
}

fn set_ball(p: &mut PcfFile, scale: f32, color: [u8; 3]) -> Result<(), String> {
    let Some(sys) = prediction_system(p, "rockettrail_prediction_explosion") else {
        return Ok(());
    };
    let (base_radius, base_min, base_max, _) = ball_defaults();
    let scale = if scale.is_finite() { scale.clamp(0.05, 20.0) } else { 1.0 };
    set_float(p, sys, "radius", base_radius * scale);
    if let Some(i) = child_index(p, sys, "initializers", "Radius Random") {
        set_float(p, i, "radius_min", base_min * scale);
        set_float(p, i, "radius_max", base_max * scale);
    }
    if let Some(i) = child_index(p, sys, "initializers", "Color Random") {
        set_color(p, i, "color1", [color[0], color[1], color[2], 255]);
        set_color(p, i, "color2", [color[0], color[1], color[2], 255]);
    }
    set_color(p, sys, "color", [color[0], color[1], color[2], 255]);
    Ok(())
}

fn write_prediction_assets(addon: &Path) -> Result<(), String> {
    for rel in [
        "materials/prediction/arrow4.vmt",
        "materials/prediction/arrow4.vtf",
    ] {
        let file = PREDICTION
            .get_file(rel)
            .ok_or_else(|| format!("Bundled rocket prediction asset {rel} is missing."))?;
        let dest = addon.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
        }
        std::fs::write(&dest, file.contents())
            .map_err(|e| format!("Could not write {}: {e}", dest.display()))?;
    }
    Ok(())
}

fn remove_prediction_assets(addon: &Path) {
    let dir = addon.join("materials").join("prediction");
    if dir.exists() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

// ---------------------------------------------------------------------------
// edits
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ApplyReport {
    pub addon_dir: PathBuf,
    pub layers: usize,
    pub state: State,
}

struct Targets {
    widest: f32,
    lifetime_max: f32,
    rate: f32,
    core_alpha: f32,
    color: [u8; 3],
}

fn targets_from(state: &State, edit: &Edit) -> Targets {
    Targets {
        widest: if edit.change_scale {
            (state.widest_radius * edit.scale).max(1e-4)
        } else {
            state.widest_radius
        },
        lifetime_max: if edit.change_lifetime {
            edit.lifetime_max
        } else {
            state.lifetime_max
        },
        rate: if edit.change_rate { edit.rate } else { state.rate },
        core_alpha: if edit.change_alpha {
            (state.core_alpha * edit.alpha_scale).clamp(0.0, 1.0)
        } else {
            state.core_alpha
        },
        color: if edit.change_color {
            edit.color
        } else {
            state.base_color
        },
    }
}

/// Convert absolute slider targets into the relative edit understood by [`apply`].
fn absolute_edit(state: &State, targets: &Targets) -> Edit {
    let scale = if state.widest_radius.is_finite() && state.widest_radius > 1e-4 {
        targets.widest / state.widest_radius
    } else {
        1.0
    };
    let alpha_scale = if state.core_alpha > 1e-4 {
        targets.core_alpha / state.core_alpha
    } else {
        1.0
    };
    Edit {
        scale,
        lifetime_max: targets.lifetime_max,
        rate: targets.rate,
        alpha_scale,
        color: targets.color,
        change_scale: true,
        change_lifetime: true,
        change_rate: true,
        change_alpha: true,
        change_color: true,
    }
}

fn write_pcf(pcf: &PcfFile, path: &Path) -> Result<(), String> {
    pcf.save(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Write the requested edits to both PCFs in the generated addon.
pub fn apply_edits(addons_dir: &Path, edit: &Edit) -> Result<ApplyReport, String> {
    apply_edits_with_prediction(addons_dir, edit, None)
}

/// Apply edits and optionally enable/disable both prediction parts.
///
/// Kept for callers that only need an on/off switch; the GUI uses
/// [`apply_edits_with_options`] for the separate marker and ball controls.
pub fn apply_edits_with_prediction(
    addons_dir: &Path,
    edit: &Edit,
    prediction: Option<bool>,
) -> Result<ApplyReport, String> {
    let current = read_prediction_settings(addons_dir);
    let options = prediction.map(|on| PredictionOptions {
        impact: on,
        marker: on,
        ball_scale: current.ball_scale,
        ball_color: current.ball_color,
    });
    apply_edits_with_options(addons_dir, edit, options.as_ref())
}

/// Apply laser edits and prediction options.
///
/// Toggling prediction rebuilds the PCFs from the embedded originals with the
/// currently shown absolute values, so turning it off leaves no orphan elements.
pub fn apply_edits_with_options(
    addons_dir: &Path,
    edit: &Edit,
    prediction: Option<&PredictionOptions>,
) -> Result<ApplyReport, String> {
    let dir = ensure_addon(addons_dir)?;
    let first = dir.join("particles").join(PCF_FILES[0]);
    let current_pcf = PcfFile::load(&first).map_err(|e| format!("{}: {e}", first.display()))?;
    let current = read_state(&current_pcf);
    if current.layers.is_empty() {
        return Err(format!("{}: no laser_* particle systems found.", first.display()));
    }
    let current_prediction = settings_from_pcf(&current_pcf);
    let desired = prediction
        .map(|options| PredictionSettings {
            impact: options.impact,
            marker: options.marker,
            ball_scale: options.ball_scale,
            ball_color: options.ball_color,
        })
        .unwrap_or(current_prediction);
    let toggled = desired.impact != current_prediction.impact
        || desired.marker != current_prediction.marker;
    let ball_tuning = desired.impact
        && ((desired.ball_scale - current_prediction.ball_scale).abs() > 1e-4
            || desired.ball_color != current_prediction.ball_color);
    if edit.is_empty() && !toggled && !ball_tuning {
        return Err("No changes to apply — move a slider first.".to_string());
    }
    let mut layers = current.layers.len();

    if toggled {
        let targets = targets_from(&current, edit);
        for name in PCF_FILES {
            write_embedded_file(
                &PathBuf::from("particles").join(name),
                &dir.join("particles").join(name),
            )?;
        }
        for name in PCF_FILES {
            let path = dir.join("particles").join(name);
            let mut pcf = PcfFile::load(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let state = read_state(&pcf);
            if state.layers.is_empty() {
                return Err(format!("{}: no laser_* particle systems found.", path.display()));
            }
            layers = state.layers.len();
            let full = absolute_edit(&state, &targets);
            apply(&mut pcf, &state, &full);
            add_prediction(&mut pcf, desired.impact, desired.marker)?;
            if desired.impact {
                set_ball(&mut pcf, desired.ball_scale, desired.ball_color)?;
            }
            write_pcf(&pcf, &path)?;
        }
    } else {
        for name in PCF_FILES {
            let path = dir.join("particles").join(name);
            let mut pcf = PcfFile::load(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let state = read_state(&pcf);
            if state.layers.is_empty() {
                return Err(format!("{}: no laser_* particle systems found.", path.display()));
            }
            layers = state.layers.len();
            apply(&mut pcf, &state, edit);
            if desired.impact {
                set_ball(&mut pcf, desired.ball_scale, desired.ball_color)?;
            }
            write_pcf(&pcf, &path)?;
        }
    }
    if desired.marker {
        write_prediction_assets(&dir)?;
    } else {
        remove_prediction_assets(&dir);
    }

    let state = load_state_from_addon(addons_dir)?;
    Ok(ApplyReport {
        addon_dir: dir,
        layers,
        state,
    })
}

/// Restore the embedded (pristine) PCFs in the addon.
pub fn reset_to_original(addons_dir: &Path) -> Result<State, String> {
    let dir = ensure_addon(addons_dir)?;
    for name in PCF_FILES {
        write_embedded_file(
            &PathBuf::from("particles").join(name),
            &dir.join("particles").join(name),
        )?;
    }
    remove_prediction_assets(&dir);
    load_state_from_addon(addons_dir)
}

pub fn remove_addon(addons_dir: &Path) -> Result<(), String> {
    let dir = addon_dir(addons_dir);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|e| format!("Could not remove {}: {e}", dir.display()))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lasertrail-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn embedded_assets_are_complete() {
        for rel in [
            "particles/rockettrail.pcf",
            "particles/rockettrail_dx80.pcf",
            "particles/halloween.pcf",
            "materials/effects/trails_laser_core.vmt",
            "materials/effects/trails_laser_core.vtf",
            "materials/effects/trails_laser_halo.vmt",
            "materials/particle/transformers_devastation/td_elec_arc.vtf",
            "materials/particle/transformers_devastation/td_toon_ring.vtf",
        ] {
            assert!(EMBEDDED.get_file(rel).is_some(), "missing embedded {rel}");
        }
    }

    #[test]
    fn embedded_pcfs_round_trip_byte_for_byte() {
        for name in [
            "rockettrail.pcf",
            "rockettrail_dx80.pcf",
            "halloween.pcf",
        ] {
            let rel = format!("particles/{name}");
            let original = EMBEDDED.get_file(&rel).unwrap().contents();
            let mut pcf = PcfFile::new(PathBuf::from(name));
            pcf.decode_bytes(original).unwrap();
            assert_eq!(pcf.encode_bytes(), original, "{name} did not round-trip");
        }
    }

    #[test]
    fn embedded_state_matches_the_official_defaults() {
        let st = load_state_from_embedded().unwrap();
        assert_eq!(st.layers.len(), 5);
        assert!((st.core_radius - 0.9).abs() < 1e-3);
        assert!((st.widest_radius - 4.8).abs() < 1e-3);
        assert!((st.lifetime_min - 2.0).abs() < 1e-3);
        assert!((st.lifetime_max - 2.4).abs() < 1e-3);
        assert!((st.rate - 32.0).abs() < 1e-3);
        assert!((st.core_alpha - 1.0).abs() < 1e-3);
        assert!((st.halo_alpha - 0.09).abs() < 1e-3);
        assert_eq!(st.base_color, [150, 60, 255]);
    }

    #[test]
    fn core_is_shaded_lighter_than_the_halo() {
        let halo = shade([60, 240, 255], "halo4");
        let core = shade([60, 240, 255], "core");
        assert_eq!(halo, [60, 240, 255, 255]);
        assert!(core[0] >= halo[0] && core[1] >= halo[1] && core[2] >= halo[2]);
        assert!(core[0] > halo[0] || core[1] > halo[1] || core[2] > halo[2]);
    }

    #[test]
    fn addon_is_created_with_metadata_and_assets() {
        let base = temp_dir("addon");
        let dir = ensure_addon(&base).unwrap();
        assert!(dir.join("mod.json").is_file());
        assert!(dir.join("particles/rockettrail.pcf").is_file());
        assert!(dir.join("particles/rockettrail_dx80.pcf").is_file());
        assert!(dir.join("particles/halloween.pcf").is_file());
        assert!(dir
            .join("materials/effects/trails_laser_core.vtf")
            .is_file());
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("mod.json")).unwrap()).unwrap();
        assert_eq!(meta["addon_name"], ADDON_NAME);
        assert_eq!(meta["type"], ADDON_TYPE);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn apply_writes_both_pcfs_and_all_parameters() {
        let base = temp_dir("apply");
        let edit = Edit {
            scale: 0.5,
            lifetime_max: 1.5,
            rate: 64.0,
            alpha_scale: 0.5,
            color: [255, 60, 60],
            change_scale: true,
            change_lifetime: true,
            change_rate: true,
            change_alpha: true,
            change_color: true,
        };
        let report = apply_edits(&base, &edit).unwrap();
        assert_eq!(report.layers, 5);

        let st = load_state_from_addon(&base).unwrap();
        assert!((st.core_radius - 0.45).abs() < 1e-3);
        assert!((st.widest_radius - 2.4).abs() < 1e-3);
        assert!((st.lifetime_max - 1.5).abs() < 1e-3);
        assert!((st.lifetime_min - 1.25).abs() < 1e-3);
        assert!((st.rate - 64.0).abs() < 1e-3);
        assert!((st.core_alpha - 0.5).abs() < 1e-3);
        assert!((st.halo_alpha - 0.045).abs() < 1e-3);
        assert_eq!(st.base_color, [255, 60, 60]);
        assert!(st.layers.iter().all(|l| l.max_particles >= 144));
        // The core stays lighter than its halo after recolouring.
        let core = st.layers.iter().find(|l| l.layer == "core").unwrap();
        let halo = st.layers.iter().find(|l| l.layer == "halo4").unwrap();
        assert!(core.color[0] >= halo.color[0]);

        // Both files are edited identically.
        for name in PCF_FILES {
            let pcf =
                PcfFile::load(&addon_dir(&base).join("particles").join(name)).unwrap();
            let st = read_state(&pcf);
            assert!((st.core_radius - 0.45).abs() < 1e-3, "{name}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reset_restores_the_embedded_bytes() {
        let base = temp_dir("reset");
        let edit = Edit {
            scale: 0.75,
            lifetime_max: 3.0,
            rate: 32.0,
            alpha_scale: 1.0,
            color: [0, 0, 0],
            change_scale: true,
            change_lifetime: false,
            change_rate: false,
            change_alpha: false,
            change_color: false,
        };
        apply_edits(&base, &edit).unwrap();
        reset_to_original(&base).unwrap();
        for name in PCF_FILES {
            let path = addon_dir(&base).join("particles").join(name);
            let restored = std::fs::read(&path).unwrap();
            let embedded = EMBEDDED
                .get_file(&format!("particles/{name}"))
                .unwrap()
                .contents();
            assert_eq!(restored, embedded, "{name} was not restored");
        }
        let st = load_state_from_addon(&base).unwrap();
        assert!((st.core_radius - 0.9).abs() < 1e-3);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn empty_edit_is_rejected() {
        let st = load_state_from_embedded().unwrap();
        let edit = Edit {
            scale: 1.0,
            lifetime_max: st.lifetime_max,
            rate: st.rate,
            alpha_scale: 1.0,
            color: st.base_color,
            change_scale: false,
            change_lifetime: false,
            change_rate: false,
            change_alpha: false,
            change_color: false,
        };
        assert!(edit.is_empty());
        let base = temp_dir("empty");
        assert!(apply_edits(&base, &edit).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn repeated_ensure_keeps_existing_tuning() {
        let base = temp_dir("idempotent");
        let edit = Edit {
            scale: 0.6,
            lifetime_max: 2.0,
            rate: 40.0,
            alpha_scale: 0.8,
            color: [10, 20, 30],
            change_scale: true,
            change_lifetime: true,
            change_rate: true,
            change_alpha: true,
            change_color: true,
        };
        apply_edits(&base, &edit).unwrap();
        let before = std::fs::read(addon_dir(&base).join("particles").join(PCF_FILES[0])).unwrap();
        ensure_addon(&base).unwrap();
        let after = std::fs::read(addon_dir(&base).join("particles").join(PCF_FILES[0])).unwrap();
        assert_eq!(before, after, "ensure_addon overwrote tuned files");
        let st = load_state_from_addon(&base).unwrap();
        assert_eq!(st.layers.len(), 5);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn install_pipeline_cleanup_keeps_the_five_laser_layers() {
        // `core::install` runs `remove_duplicate_elements` before packing a PCF;
        // make sure that pass does not drop or rename the rope layers.
        let base = temp_dir("pipeline");
        let edit = Edit {
            scale: 1.25,
            lifetime_max: 2.4,
            rate: 32.0,
            alpha_scale: 1.0,
            color: [150, 60, 255],
            change_scale: true,
            change_lifetime: false,
            change_rate: false,
            change_alpha: false,
            change_color: false,
        };
        apply_edits(&base, &edit).unwrap();
        for name in PCF_FILES {
            let mut pcf = PcfFile::load(&addon_dir(&base).join("particles").join(name)).unwrap();
            let before = read_state(&pcf).layers.len();
            super::super::pcf::remove_duplicate_elements(&mut pcf);
            let after = read_state(&pcf);
            assert_eq!(before, 5, "{name}");
            assert_eq!(after.layers.len(), 5, "{name}: layers lost during cleanup");
            assert!((after.core_radius - 1.125).abs() < 1e-3, "{name}");
            assert_eq!(after.base_color, [150, 60, 255], "{name}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cleaned_addon_pcfs_fit_vanilla_entry() {
        let base = temp_dir("staging");
        let addon = ensure_addon(&base).unwrap();
        let vanilla_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/backup/particles");
        for name in ["rockettrail.pcf", "rockettrail_dx80.pcf", "halloween.pcf"] {
            let mut pcf = PcfFile::load(&addon.join("particles").join(name)).unwrap();
            let raw = pcf.encode_bytes().len();
            super::super::pcf::remove_duplicate_elements(&mut pcf);
            let cleaned = pcf.encode_bytes().len();
            let vanilla_len = std::fs::metadata(vanilla_dir.join(name)).unwrap().len() as usize;
            assert!(cleaned < raw, "{name} was not cleaned");
            assert!(cleaned <= vanilla_len, "{name}: cleaned={cleaned} vanilla={vanilla_len}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn full_install_packs_pcfs_materials_and_registration_assets() {
        use super::super::addons::AddonService;
        use super::super::config::Config;
        use super::super::install::{InstallOptions, InstallService};
        use super::super::sourcemod::Sourcemods;
        use super::super::vpk::VpkFile;

        let base = temp_dir("full-install");
        let mut config = Config::new(true, false, false, false);
        config.install_dir = base.clone();
        config.project_dir = base.join("data");
        config.settings_dir = base.join("config");
        config.temp_dir = base.join("temp");
        config.builtin_dir = base.join("_builtin");
        config.backup_dir = base.join("backup");
        config.mods_dir = base.join("mods");
        config.particles_dir = base.join("mods/particles");
        config.addons_dir = base.join("mods/addons");
        config.addon_metadata_file = base.join("config/addon_metadata.json");
        config.app_settings_file = base.join("config/app_settings.json");
        config.temp_to_be_processed_dir = base.join("temp/to_be_processed");
        config.temp_to_be_referenced_dir = base.join("temp/to_be_referenced");
        config.temp_to_be_patched_dir = base.join("temp/to_be_patched");
        config.temp_to_be_vpk_dir = base.join("temp/to_be_vpk");

        super::super::backup_manager::extract_embedded_assets(&config).unwrap();
        let embedded_backup = super::super::backup_manager::EMBEDDED_BACKUP.clone();
        embedded_backup.extract(&config.backup_dir).unwrap();
        if let Some(error) = super::super::backup_manager::prepare_working_copy(&config) {
            panic!("prepare_working_copy failed: {error}");
        }

        let tf = base.join("tf");
        let custom = tf.join("custom");
        std::fs::create_dir_all(&custom).unwrap();
        std::fs::create_dir_all(config.addons_dir.clone()).unwrap();
        std::fs::write(tf.join("gameinfo.txt"), "\"GameInfo\" { game \"tf\" }").unwrap();

        let vpk_src = base.join("vpk-src/particles");
        std::fs::create_dir_all(&vpk_src).unwrap();
        for pcf in super::super::fnmatch::glob(&config.backup_dir.join("particles"), "*.pcf") {
            if pcf.is_file() {
                let name = pcf.file_name().unwrap().to_string_lossy().to_string();
                std::fs::copy(&pcf, vpk_src.join(name)).unwrap();
            }
        }
        let source_root = base.join("vpk-src");
        let vpk_base = tf.join("tf2_misc");
        assert!(super::super::vpk::create_vpk(
            &source_root,
            &vpk_base,
            Some(1u64 << 30),
        ));
        assert!(tf.join("tf2_misc_dir.vpk").exists(), "test misc VPK was not created");
        assert!(tf.join("tf2_misc_000.vpk").exists(), "test misc VPK archive was not created");

        let addon = ensure_addon(&config.addons_dir).unwrap();
        assert!(addon.is_dir());
        let mut service = AddonService::new(&config);
        let groups = service.get_addons_grouped();
        let discovered = groups.values().flatten().any(|a| a.file_path == ADDON_FOLDER || a.addon_name == ADDON_NAME);
        assert!(discovered, "generated addon was not discovered: {groups:?}");

        // Rocket prediction is optional and must travel through the same
        // addon -> staging -> VPK pipeline as the laser assets.
        let st = load_state_from_addon(&config.addons_dir).unwrap();
        let no_edit = Edit {
            scale: 1.0,
            lifetime_max: st.lifetime_max,
            rate: st.rate,
            alpha_scale: 1.0,
            color: st.base_color,
            change_scale: false,
            change_lifetime: false,
            change_rate: false,
            change_alpha: false,
            change_color: false,
        };
        assert!(no_edit.is_empty());
        apply_edits_with_prediction(&config.addons_dir, &no_edit, Some(true)).unwrap();
        assert!(prediction_enabled(&config.addons_dir));

        let opts = InstallOptions {
            disable_paint_colors: false,
            show_console_on_startup: false,
            fix_mdl_paths: false,
            skip_quickprecache: true,
            sourcemod: Sourcemods::Tf2,
        };
        let install = InstallService::new(config.clone());
        let result = install.install(
            &tf,
            &[ADDON_FOLDER.to_string()],
            None,
            None,
            &opts,
        );
        assert!(result.is_ok(), "install failed: {result:?}");

        let custom_vpk_path = custom.join("_casual_preloader_dir.vpk");
        assert!(custom_vpk_path.is_file(), "custom VPK was not created");
        let custom_vpk = VpkFile::open(&custom_vpk_path).unwrap();
        let custom_files = custom_vpk.list_files();
        for material in [
            "materials/effects/trails_laser_core.vmt",
            "materials/effects/trails_laser_core.vtf",
            "materials/effects/trails_laser_halo.vmt",
            "materials/particle/circle.vmt",
            "materials/particle/transformers_devastation/td_elec_arc.vmt",
            "materials/prediction/arrow4.vmt",
            "materials/prediction/arrow4.vtf",
        ] {
            assert!(custom_files.iter().any(|f| f.eq_ignore_ascii_case(material)), "{material} missing from custom VPK");
        }

        let misc_vpk = VpkFile::open(&tf.join("tf2_misc_dir.vpk")).unwrap();
        let misc_files = misc_vpk.list_files();
        for pcf in ["particles/rockettrail.pcf", "particles/rockettrail_dx80.pcf", "particles/halloween.pcf"] {
            assert!(misc_files.iter().any(|f| f.eq_ignore_ascii_case(pcf)), "{pcf} missing from misc VPK");
        }
        let rockettrail_bytes = misc_vpk.get_file_data("particles/rockettrail.pcf").unwrap();
        let mut patched = PcfFile::new(PathBuf::from("rockettrail.pcf"));
        patched.decode_bytes(&rockettrail_bytes).unwrap();
        assert_eq!(read_state(&patched).layers.len(), 5);
        assert!(prediction_present(&patched), "rocket prediction was lost during install");

        let halloween_bytes = misc_vpk.get_file_data("particles/halloween.pcf").unwrap();
        let mut halloween = PcfFile::new(PathBuf::from("halloween.pcf"));
        halloween.decode_bytes(&halloween_bytes).unwrap();
        let system_names = halloween.element_names_of_type("DmeParticleSystemDefinition");
        assert!(
            system_names.iter().any(|name| name == "rockettrail_airstrike_spin_1"),
            "nested addon halloween.pcf did not win over the generated vanilla copy"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn prediction_toggle_preserves_laser_settings_and_can_be_reverted() {
        let base = temp_dir("prediction");
        let tuning = Edit {
            scale: 0.5,
            lifetime_max: 2.0,
            rate: 40.0,
            alpha_scale: 0.5,
            color: [10, 20, 30],
            change_scale: true,
            change_lifetime: true,
            change_rate: true,
            change_alpha: true,
            change_color: true,
        };
        apply_edits(&base, &tuning).unwrap();
        let baseline = load_state_from_addon(&base).unwrap();
        assert!(!prediction_enabled(&base));

        let no_edit = Edit {
            scale: 1.0,
            lifetime_max: baseline.lifetime_max,
            rate: baseline.rate,
            alpha_scale: 1.0,
            color: baseline.base_color,
            change_scale: false,
            change_lifetime: false,
            change_rate: false,
            change_alpha: false,
            change_color: false,
        };
        assert!(no_edit.is_empty());

        // Enable only the prediction mechanic: every laser value must survive.
        apply_edits_with_prediction(&base, &no_edit, Some(true)).unwrap();
        assert!(prediction_enabled(&base));
        assert!(addon_dir(&base).join("materials/prediction/arrow4.vmt").is_file());
        let enabled = load_state_from_addon(&base).unwrap();
        assert_eq!(enabled.layers.len(), 5);
        assert!((enabled.widest_radius - baseline.widest_radius).abs() < 1e-3);
        assert!((enabled.core_radius - baseline.core_radius).abs() < 1e-3);
        assert!((enabled.lifetime_min - baseline.lifetime_min).abs() < 1e-3);
        assert!((enabled.lifetime_max - baseline.lifetime_max).abs() < 1e-3);
        assert!((enabled.rate - baseline.rate).abs() < 1e-3);
        assert!((enabled.core_alpha - baseline.core_alpha).abs() < 1e-3);
        assert!((enabled.halo_alpha - baseline.halo_alpha).abs() < 1e-3);
        assert_eq!(enabled.base_color, baseline.base_color);

        // Applied again with nothing pending: rejected like a plain empty edit,
        // and the merge itself is idempotent (no duplicate systems).
        assert!(apply_edits_with_prediction(&base, &no_edit, Some(true)).is_err());
        let pcf = PcfFile::load(&addon_dir(&base).join("particles").join(PCF_FILES[0])).unwrap();
        let prediction_systems = pcf
            .element_names_of_type("DmeParticleSystemDefinition")
            .iter()
            .filter(|name| name.as_str() == "rockettrail_prediction")
            .count();
        assert_eq!(prediction_systems, 1);

        // Disable: prediction elements and its material are removed, tuning stays.
        apply_edits_with_prediction(&base, &no_edit, Some(false)).unwrap();
        assert!(!prediction_enabled(&base));
        assert!(!addon_dir(&base).join("materials/prediction/arrow4.vmt").exists());
        let disabled = load_state_from_addon(&base).unwrap();
        assert_eq!(disabled.layers.len(), 5);
        assert!((disabled.widest_radius - baseline.widest_radius).abs() < 1e-3);
        assert!((disabled.core_radius - baseline.core_radius).abs() < 1e-3);
        assert!((disabled.core_alpha - baseline.core_alpha).abs() < 1e-3);
        assert_eq!(disabled.base_color, baseline.base_color);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn marker_and_explosion_ball_are_independent_settings() {
        let base = temp_dir("prediction-parts");
        let tuning = Edit {
            scale: 0.5,
            lifetime_max: 2.0,
            rate: 40.0,
            alpha_scale: 0.5,
            color: [10, 20, 30],
            change_scale: true,
            change_lifetime: true,
            change_rate: true,
            change_alpha: true,
            change_color: true,
        };
        apply_edits(&base, &tuning).unwrap();
        let baseline = load_state_from_addon(&base).unwrap();
        let no_edit = Edit {
            scale: 1.0,
            lifetime_max: baseline.lifetime_max,
            rate: baseline.rate,
            alpha_scale: 1.0,
            color: baseline.base_color,
            change_scale: false,
            change_lifetime: false,
            change_rate: false,
            change_alpha: false,
            change_color: false,
        };

        // Marker only: no impact preview, no prediction system.
        let marker_only = PredictionOptions {
            impact: false,
            marker: true,
            ball_scale: 1.0,
            ball_color: [255, 108, 0],
        };
        apply_edits_with_options(&base, &no_edit, Some(&marker_only)).unwrap();
        let settings = read_prediction_settings(&base);
        assert!(settings.marker);
        assert!(!settings.impact);
        assert!(addon_dir(&base).join("materials/prediction/arrow4.vmt").is_file());
        let pcf = PcfFile::load(&addon_dir(&base).join("particles").join(PCF_FILES[0])).unwrap();
        assert!(prediction_system(&pcf, "rockettrail_arrow4").is_some());
        assert!(prediction_system(&pcf, "rockettrail_prediction").is_none());
        assert_eq!(read_state(&pcf).layers.len(), 5);

        // Impact preview with a custom ball size/colour, marker kept.
        let both = PredictionOptions {
            impact: true,
            marker: true,
            ball_scale: 2.0,
            ball_color: [0, 255, 0],
        };
        apply_edits_with_options(&base, &no_edit, Some(&both)).unwrap();
        let settings = read_prediction_settings(&base);
        assert!(settings.impact);
        assert!(settings.marker);
        assert!((settings.ball_scale - 2.0).abs() < 1e-3, "{}", settings.ball_scale);
        assert_eq!(settings.ball_color, [0, 255, 0]);
        let state = load_state_from_addon(&base).unwrap();
        assert!((state.widest_radius - baseline.widest_radius).abs() < 1e-3);
        assert!((state.core_alpha - baseline.core_alpha).abs() < 1e-3);
        assert_eq!(state.base_color, baseline.base_color);

        // Marker off keeps the impact preview and its custom ball.
        let impact_only = PredictionOptions {
            marker: false,
            ..both
        };
        apply_edits_with_options(&base, &no_edit, Some(&impact_only)).unwrap();
        let settings = read_prediction_settings(&base);
        assert!(settings.impact);
        assert!(!settings.marker);
        assert!((settings.ball_scale - 2.0).abs() < 1e-3);
        assert!(!addon_dir(&base).join("materials/prediction/arrow4.vmt").exists());

        // Everything off restores the plain laser addon.
        let none = PredictionOptions {
            impact: false,
            marker: false,
            ..both
        };
        apply_edits_with_options(&base, &no_edit, Some(&none)).unwrap();
        let settings = read_prediction_settings(&base);
        assert!(!settings.impact);
        assert!(!settings.marker);
        let pcf = PcfFile::load(&addon_dir(&base).join("particles").join(PCF_FILES[0])).unwrap();
        assert!(prediction_system(&pcf, "rockettrail_prediction").is_none());
        assert_eq!(read_state(&pcf).layers.len(), 5);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn addon_can_be_removed() {
        let base = temp_dir("remove");
        let dir = ensure_addon(&base).unwrap();
        assert!(dir.is_dir());
        remove_addon(&base).unwrap();
        assert!(!dir.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
