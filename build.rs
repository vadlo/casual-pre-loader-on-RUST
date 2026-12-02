use std::path::PathBuf;

fn main() {
    // splash asset (no build action needed; it's `include_bytes!`'d)
    println!("cargo:rerun-if-changed=assets/icons/cueki_splash.png");
    println!("cargo:rerun-if-changed=assets/icons/cueki_icon_old.png");

    #[cfg(windows)]
    {
        // produce a Windows .ico for the .exe file icon
        let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let ico_path = out_dir.join("cueki_icon.ico");
        let png_path = PathBuf::from("assets/icons/cueki_icon_old.png");
        if let Ok(img) = image::open(&png_path) {
            // resize to a square and emit ICO
            let img = img.resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
            let _ = img.save_with_format(&ico_path, image::ImageFormat::Ico);
        }

        let mut res = winresource::WindowsResource::new();
        if ico_path.exists() {
            res.set_icon(ico_path.to_str().unwrap_or(""));
        }
        res.set("ProductName", "casual-pre-loader");
        res.set("FileDescription", "Casual Pre-Loader");
        // compile the resource (no-op on non-Windows targets)
        let _ = res.compile();
    }
}
