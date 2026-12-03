// Build Script for Bypass Browser
// Embeds PE VersionInfo metadata, Windows Manifest, and App Icon.
// Ensures WebView2Loader.dll is available beside GNU builds if needed.
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)

fn main() {
    #[cfg(target_os = "windows")]
    {
        use std::env;
        use std::fs;
        use std::path::PathBuf;

        println!("cargo:rerun-if-changed=assets/app_icon.ico");
        println!("cargo:rerun-if-changed=assets/bypass.manifest");
        println!("cargo:rerun-if-env-changed=BYPASS_BUILD_VERSION");

        let raw_ver = env::var("BYPASS_BUILD_VERSION")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "2.0.0".to_string())
            });
        let base_ver = raw_ver
            .trim()
            .trim_start_matches('v')
            .split('-')
            .next()
            .unwrap_or("2.0.0");
        let ver_quad = format!("{}.0", base_ver);

        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app_icon.ico");
        res.set_manifest_file("assets/bypass.manifest");
        res.set("ProductName", "Bypass Browser");
        res.set(
            "FileDescription",
            "Bypass Browser - Anti-Fingerprint & Zero-Footprint Web Browser",
        );
        res.set("CompanyName", "Chirag Chanchal");
        res.set(
            "LegalCopyright",
            "Copyright (c) 2026 Chirag Chanchal. Open Source (MIT License).",
        );
        res.set("OriginalFilename", "BypassBrowser.exe");
        res.set("InternalName", "BypassBrowser");
        res.set("ProductVersion", &ver_quad);
        res.set("FileVersion", &ver_quad);

        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to embed Windows resources: {}", e);
        }

        // On GNU toolchain, copy WebView2Loader.dll beside the compiled executable
        if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            if let Ok(out_dir) = env::var("OUT_DIR") {
                let out_path = PathBuf::from(out_dir);
                // out_dir = target/<profile>/build/<pkg>/<hash>/out
                let mut ancestor = out_path.as_path();
                while let Some(parent) = ancestor.parent() {
                    if parent.file_name().and_then(|n| n.to_str()) == Some("build") {
                        if let Some(profile_dir) = parent.parent() {
                            let wv_dir = parent.join("webview2-com-sys");
                            if let Ok(entries) = fs::read_dir(&wv_dir) {
                                let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
                                    Ok("x86_64") => "x64",
                                    Ok("aarch64") => "arm64",
                                    _ => "x86",
                                };
                                for entry in entries.flatten() {
                                    let dll_src = entry.path().join("out").join(arch).join("WebView2Loader.dll");
                                    if dll_src.is_file() {
                                        let _ = fs::copy(&dll_src, profile_dir.join("WebView2Loader.dll"));
                                        break;
                                    }
                                }
                            }
                        }
                        break;
                    }
                    ancestor = parent;
                }
            }
        }
    }
}
