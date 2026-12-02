//! `core.operations.decal_merge` + `core.handlers.vtf_handler`

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// DECAL_MAPPING (position, size)
pub const DECAL_MAPPING: &[(&str, ((i32, i32), (i32, i32)))] = &[
    ("decal/flesh/blood1", ((384, 64), (64, 64))),
    ("decal/flesh/blood2", ((448, 0), (64, 64))),
    ("decal/flesh/blood3", ((448, 64), (64, 64))),
    ("decal/flesh/blood4", ((512, 0), (64, 64))),
    ("decal/flesh/blood5", ((512, 64), (64, 64))),
    ("decal/blood1", ((384, 128), (128, 128))),
    ("decal/blood2", ((512, 128), (128, 128))),
    ("decal/blood3", ((640, 128), (128, 128))),
    ("decal/blood4", ((768, 128), (128, 128))),
    ("decal/blood5", ((256, 256), (128, 128))),
    ("decal/blood6", ((384, 256), (128, 128))),
];

pub fn get_decal_info(file_path: &str) -> (Option<String>, Option<((i32, i32), (i32, i32))>) {
    if file_path.starts_with("decal/") {
        if let Some((_, info)) = DECAL_MAPPING.iter().find(|(n, _)| *n == file_path) {
            return (Some(file_path.to_string()), Some(*info));
        }
        return (None, None);
    }
    let path = Path::new(file_path);
    let file_name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut potential_paths = vec![format!("decal/{file_name}"), format!("decal/flesh/{file_name}")];
    if file_path.contains("flesh") {
        potential_paths.reverse();
    }
    for decal_path in potential_paths {
        if let Some((_, info)) = DECAL_MAPPING.iter().find(|(n, _)| *n == decal_path) {
            return (Some(decal_path), Some(*info));
        }
    }
    (None, None)
}

// ---------------- VTFHandler ----------------

pub struct VtfHandler {
    pub working_dir: PathBuf,
    pub vtf_cmd_path: PathBuf,
    pub vtf_available: bool,
}

impl VtfHandler {
    pub fn new(working_dir: &Path) -> VtfHandler {
        let _ = std::fs::create_dir_all(working_dir);
        let vtf_cmd_path = PathBuf::from("vtfedit").join("VTFCmd.exe").canonicalize().unwrap_or_else(|_| PathBuf::from("vtfedit").join("VTFCmd.exe"));
        let vtf_available = vtf_cmd_path.exists();
        VtfHandler { working_dir: working_dir.to_path_buf(), vtf_cmd_path, vtf_available }
    }

    fn run_vtf_command(&self, args: &[&str]) -> bool {
        let cmd_path = self.vtf_cmd_path.clone();
        let mut full_cmd: Vec<String> = Vec::new();
        if cfg!(not(windows)) {
            full_cmd.push("wine".to_string());
            full_cmd.push(cmd_path.to_string_lossy().to_string());
        } else {
            full_cmd.push(cmd_path.to_string_lossy().to_string());
        }
        full_cmd.extend(args.iter().map(|s| s.to_string()));
        match std::process::Command::new(&full_cmd[0]).args(&full_cmd[1..]).output() {
            Ok(out) => out.status.success(),
            Err(_) => false,
        }
    }

    pub fn convert_vtf_to_png(&self, vtf_file: &Path, relative_to: &str) -> Option<PathBuf> {
        if !self.vtf_available {
            return None;
        }
        let vtf_path = vtf_file.to_path_buf();
        // rel path
        let rel = vtf_path.strip_prefix(vtf_path.components().next().map(|c| PathBuf::from(c.as_os_str())).unwrap_or_default().join(relative_to)).unwrap_or(&vtf_path).to_path_buf();
        let temp_vtf = self.working_dir.join(vtf_path.file_name()?);
        let _ = std::fs::copy(&vtf_path, &temp_vtf);
        let success = self.run_vtf_command(&["-file", &temp_vtf.to_string_lossy(), "-output", ".", "-exportformat", "png"]);
        if !success {
            return None;
        }
        let temp_png = self.working_dir.join(format!("{}.png", temp_vtf.file_stem()?.to_string_lossy()));
        let final_dir = self.working_dir.join(relative_to).join(rel.parent().unwrap_or(Path::new("")));
        let _ = std::fs::create_dir_all(&final_dir);
        let final_png = final_dir.join(format!("{}.png", vtf_path.file_stem()?.to_string_lossy()));
        let _ = std::fs::rename(&temp_png, &final_png);
        Some(final_png)
    }

    pub fn convert_png_to_vtf(&self, png_file: &Path, img_format: &str) -> Option<PathBuf> {
        if !self.vtf_available {
            return None;
        }
        let out_dir = self.working_dir.clone();
        let success = self.run_vtf_command(&["-file", &png_file.to_string_lossy(), "-output", ".", "-format", img_format]);
        if success {
            let stem = png_file.file_stem()?.to_string_lossy().to_string();
            Some(out_dir.join(format!("{stem}.vtf")))
        } else {
            None
        }
    }
}

// ---------------- DecalMerge ----------------

pub struct DecalMerge {
    pub working_dir: PathBuf,
    pub vtf_handler: VtfHandler,
    pub debug: bool,
}

impl DecalMerge {
    pub fn new(working_dir: &Path, debug: bool) -> DecalMerge {
        let _ = std::fs::create_dir_all(working_dir);
        DecalMerge { working_dir: working_dir.to_path_buf(), vtf_handler: VtfHandler::new(working_dir), debug }
    }

    pub fn process_mod_decals(&self, _mod_dir: &Path, _output_dir: &Path) {
        // no-op in original
    }

    pub fn modify_mod2x_sprite_sheet(&self, decal_vtfs: &HashMap<String, PathBuf>, sprite_sheet_png: &Path) -> bool {
        use image::ImageBuffer;
        let Ok(mut sprite_sheet) = image::open(sprite_sheet_png) else { return false };
        for (decal_path, vtf_file) in decal_vtfs {
            let (decal_type, decal_info) = get_decal_info(decal_path);
            if decal_type.is_none() || decal_info.is_none() {
                continue;
            }
            let Some(splatter_png) = self.vtf_handler.convert_vtf_to_png(vtf_file, "materials") else { continue };
            let Ok(splatter) = image::open(&splatter_png) else { continue };
            let ((px, py), (w, h)) = decal_info.unwrap();
            let mut splatter = splatter.resize_exact(w as u32, h as u32, image::imageops::FilterType::Lanczos3);
            splatter = create_shadow_effect(splatter);
            let splatter_out = self.working_dir.join(format!("{}.png", Path::new(decal_path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
            let _ = splatter.save(&splatter_out);
            paste_with_full_transparency(&mut sprite_sheet, &splatter, px, py);
        }
        let modified_png = self.working_dir.join("modified_sprite_sheet.png");
        if sprite_sheet.save(&modified_png).is_err() {
            return false;
        }
        self.vtf_handler.convert_png_to_vtf(&modified_png, "rgba8888").is_some()
    }
}

pub fn create_shadow_effect(image: image::DynamicImage) -> image::DynamicImage {
    use image::Rgba;
    let mut img = image.to_rgba8();
    // dilate alpha by 1 (MaxFilter(3))
    let (w, h) = img.dimensions();
    let mut dilated = image::RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut max_a = 0u8;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0 && ny >= 0 && (nx as u32) < w && (ny as u32) < h {
                        let a = img.get_pixel(nx as u32, ny as u32)[3];
                        if a > max_a {
                            max_a = a;
                        }
                    }
                }
            }
            let mut px = *img.get_pixel(x, y);
            px[3] = max_a;
            dilated.put_pixel(x, y, px);
        }
    }
    // shadow
    let mut shadow = image::RgbaImage::from_pixel(w, h, Rgba([127, 127, 127, 255]));
    for y in 0..h {
        for x in 0..w {
            shadow.put_pixel(x, y, Rgba([127, 127, 127, dilated.get_pixel(x, y)[3]]));
        }
    }
    // result bg + shadow + original
    let mut result = image::RgbaImage::from_pixel(w, h, Rgba([125, 127, 125, 0]));
    alpha_composite(&mut result, &shadow);
    alpha_composite(&mut result, &img);
    image::DynamicImage::ImageRgba8(result)
}

fn alpha_composite(base: &mut image::RgbaImage, overlay: &image::RgbaImage) {
    let (w, h) = base.dimensions();
    for y in 0..h.min(overlay.height()) {
        for x in 0..w.min(overlay.width()) {
            let b = *base.get_pixel(x, y);
            let o = *overlay.get_pixel(x, y);
            let oa = o[3] as f32 / 255.0;
            let out_a = oa + (b[3] as f32 / 255.0) * (1.0 - oa);
            if out_a <= 0.0 {
                base.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
                continue;
            }
            let mut out = [0u8; 4];
            for c in 0..3 {
                let v = (o[c] as f32 * oa + b[c] as f32 * (b[3] as f32 / 255.0) * (1.0 - oa)) / out_a;
                out[c] = v.round().clamp(0.0, 255.0) as u8;
            }
            out[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            base.put_pixel(x, y, image::Rgba(out));
        }
    }
}

pub fn paste_with_full_transparency(base_img: &mut image::DynamicImage, overlay_img: &image::DynamicImage, x_start: i32, y_start: i32) {
    let overlay_width = overlay_img.width() as i32;
    let overlay_height = overlay_img.height() as i32;
    let base_width = base_img.width() as i32;
    let base_height = base_img.height() as i32;
    let x_end = (x_start + overlay_width).min(base_width);
    let y_end = (y_start + overlay_height).min(base_height);
    let mut base = base_img.to_rgba8();
    let overlay = overlay_img.to_rgba8();
    let mut y = y_start;
    while y < y_end {
        let mut x = x_start;
        while x < x_end {
            let overlay_x = x - x_start;
            let overlay_y = y - y_start;
            if overlay_x >= 0 && overlay_x < overlay_width && overlay_y >= 0 && overlay_y < overlay_height {
                base.put_pixel(x as u32, y as u32, *overlay.get_pixel(overlay_x as u32, overlay_y as u32));
            }
            x += 1;
        }
        y += 1;
    }
    *base_img = image::DynamicImage::ImageRgba8(base);
}
