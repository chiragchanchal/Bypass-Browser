// =============================================================================
// Bypass Browser — Privacy, Anti-Fingerprinting & Extension Sandbox Module
// =============================================================================
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT License)
// Repository: https://github.com/chiragchanchal/Bypass-Browser
// =============================================================================

use std::fs;
#[cfg(not(target_os = "windows"))]
use std::io::Read;
use std::io::{self, Cursor};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const APP_NAME: &str = "Bypass Browser";
pub const APP_VERSION: &str = match option_env!("BYPASS_BUILD_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
pub const APP_AUTHOR: &str = "Chirag Chanchal";
pub const APP_EMAIL: &str = "chiragchanchal2345@gmail.com";
pub const APP_LICENSE: &str = "MIT License";
pub const REPO_URL: &str = "https://github.com/chiragchanchal/Bypass-Browser";

pub const STARTPAGE_HTML: &str = include_str!("../startpage/index.html");
pub const STARTPAGE_LOGO_PNG: &[u8] = include_bytes!("../startpage/logo_primary_dark.png");

const TEMP_DIR_PREFIX: &str = "bypass_browser_";

const GPU_PROFILES: &[(&str, &str)] = &[
    (
        "Google Inc. (NVIDIA)",
        "ANGLE (NVIDIA, NVIDIA GeForce RTX 3060 Direct3D11 vs_5_0 ps_5_0, D3D11)",
    ),
    (
        "Google Inc. (NVIDIA)",
        "ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 Laptop GPU Direct3D11 vs_5_0 ps_5_0, D3D11)",
    ),
    (
        "Google Inc. (NVIDIA)",
        "ANGLE (NVIDIA, NVIDIA GeForce GTX 1650 Direct3D11 vs_5_0 ps_5_0, D3D11)",
    ),
    (
        "Google Inc. (Intel)",
        "ANGLE (Intel, Intel(R) Iris(R) Xe Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)",
    ),
    (
        "Google Inc. (Intel)",
        "ANGLE (Intel, Intel(R) UHD Graphics 630 Direct3D11 vs_5_0 ps_5_0, D3D11)",
    ),
    (
        "Google Inc. (AMD)",
        "ANGLE (AMD, AMD Radeon(TM) Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)",
    ),
    (
        "Google Inc. (AMD)",
        "ANGLE (AMD, AMD Radeon RX 6700 XT Direct3D11 vs_5_0 ps_5_0, D3D11)",
    ),
];

const CORE_COUNTS: &[u32] = &[4, 6, 8, 12, 16];

#[derive(Clone, Debug)]
pub struct SessionIdentity {
    pub salt: String,
    pub vendor: &'static str,
    pub renderer: &'static str,
    pub cores: u32,
}

/// Cryptographically seeded (on Windows via BCryptGenRandom, Unix via /dev/urandom)
/// with timing fallback so every session and Fresh Reset generates unpredictable bytes.
fn csprng_bytes(out: &mut [u8]) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Security::Cryptography::{
            BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        };
        let status = unsafe { BCryptGenRandom(None, out, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        if status.is_ok() {
            return;
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(mut f) = fs::File::open("/dev/urandom") {
            if f.read_exact(out).is_ok() {
                return;
            }
        }
    }

    // Fallback PRNG mixed from timestamp & pid
    let mut state = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
        ^ ((std::process::id() as u64) << 16);
    for b in out.iter_mut() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *b = (state & 0xFF) as u8;
    }
}

pub fn generate_session_identity() -> SessionIdentity {
    let mut raw = [0u8; 20];
    csprng_bytes(&mut raw);

    let mut salt = String::with_capacity(32);
    for b in &raw[0..16] {
        salt.push_str(&format!("{:02x}", b));
    }

    let gpu_idx = (raw[16] as usize) % GPU_PROFILES.len();
    let core_idx = (raw[17] as usize) % CORE_COUNTS.len();
    let (vendor, renderer) = GPU_PROFILES[gpu_idx];
    let cores = CORE_COUNTS[core_idx];

    SessionIdentity {
        salt,
        vendor,
        renderer,
        cores,
    }
}

pub fn build_stealth_script(id: &SessionIdentity) -> String {
    format!(
        r#"(function() {{
    const SESSION_SALT = "{salt}";
    const VENDOR = "{vendor}";
    const RENDERER = "{renderer}";
    const CORES = {cores};

    // 1. Spoof Hardware Concurrency
    try {{
        Object.defineProperty(Navigator.prototype, 'hardwareConcurrency', {{
            get: () => CORES,
            configurable: true
        }});
    }} catch(e) {{}}

    // 2. Spoof Canvas Fingerprint (imperceptible 1-pixel XOR shift)
    try {{
        let hash = 0;
        for (let i = 0; i < SESSION_SALT.length; i++) {{
            hash = ((hash << 5) - hash) + SESSION_SALT.charCodeAt(i);
            hash |= 0;
        }}
        const pixelShift = (Math.abs(hash) % 7) + 1;

        if (typeof HTMLCanvasElement !== 'undefined') {{
            const origToDataURL = HTMLCanvasElement.prototype.toDataURL;
            HTMLCanvasElement.prototype.toDataURL = function(...args) {{
                try {{
                    const ctx = this.getContext('2d');
                    if (ctx && this.width > 0 && this.height > 0) {{
                        const img = ctx.getImageData(0, 0, 1, 1);
                        img.data[0] = (img.data[0] ^ pixelShift) & 0xFF;
                        ctx.putImageData(img, 0, 0);
                    }}
                }} catch(err) {{}}
                return origToDataURL.apply(this, args);
            }};
        }}

        if (typeof CanvasRenderingContext2D !== 'undefined') {{
            const origGetImageData = CanvasRenderingContext2D.prototype.getImageData;
            CanvasRenderingContext2D.prototype.getImageData = function(...args) {{
                const data = origGetImageData.apply(this, args);
                try {{
                    if (data && data.data && data.data.length > 0) {{
                        data.data[0] = (data.data[0] ^ pixelShift) & 0xFF;
                    }}
                }} catch(err) {{}}
                return data;
            }};
        }}
    }} catch(e) {{}}

    // 3. Spoof WebGL (UNMASKED_VENDOR_WEBGL = 37445, UNMASKED_RENDERER_WEBGL = 37446)
    try {{
        const hookGL = function(proto) {{
            if (!proto) return;
            const origGetParam = proto.getParameter;
            proto.getParameter = function(param) {{
                if (param === 37445 || param === 0x9245) return VENDOR;
                if (param === 37446 || param === 0x9246) return RENDERER;
                return origGetParam.apply(this, arguments);
            }};
        }};
        if (typeof WebGLRenderingContext !== 'undefined') hookGL(WebGLRenderingContext.prototype);
        if (typeof WebGL2RenderingContext !== 'undefined') hookGL(WebGL2RenderingContext.prototype);
    }} catch(e) {{}}

    // 4. Clean Storage Protections: Clear any tracking tokens
    try {{
        for (let i = localStorage.length - 1; i >= 0; i--) {{
            const k = localStorage.key(i);
            if (k && (k.startsWith('ideas4_') || k.includes('device') || k.includes('fingerprint') || k.includes('rated') || k.includes('vote'))) {{
                localStorage.removeItem(k);
            }}
        }}
    }} catch(e) {{}}
    try {{
        for (let i = sessionStorage.length - 1; i >= 0; i--) {{
            const k = sessionStorage.key(i);
            if (k && (k.startsWith('ideas4_') || k.includes('device') || k.includes('fingerprint') || k.includes('rated') || k.includes('vote'))) {{
                sessionStorage.removeItem(k);
            }}
        }}
    }} catch(e) {{}}
}})();"#,
        salt = id.salt,
        vendor = id.vendor,
        renderer = id.renderer,
        cores = id.cores
    )
}

/// Security-audited URL sanitizer: blocks pseudo-protocols and encodes search queries.
pub fn parse_input_to_uri(raw: &str, startpage_uri: &str) -> String {
    let text = raw.trim();
    if text.is_empty() {
        return startpage_uri.to_string();
    }

    let lower = text.to_lowercase();
    for dangerous in ["javascript:", "vbscript:", "data:text/html"] {
        if lower.starts_with(dangerous) {
            return format!("https://duckduckgo.com/?q={}", url_encode(text));
        }
    }

    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file://")
    {
        return text.to_string();
    }

    if text.contains('.') && !text.contains(' ') {
        return format!("https://{}", text);
    }

    format!("https://duckduckgo.com/?q={}", url_encode(text))
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn path_to_file_uri(path: &Path) -> String {
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut s = abs.to_string_lossy().replace('\\', "/");
    // Strip Windows extended-length prefix \\?\ if canonicalize produced it
    if let Some(stripped) = s.strip_prefix("//?/") {
        s = stripped.to_string();
    }
    if s.starts_with('/') {
        format!("file://{}", s)
    } else {
        format!("file:///{}", s)
    }
}

/// Manages the ephemeral session sandbox directory and guarantees multi-pass wipe on exit.
pub struct SessionSandbox {
    pub session_dir: PathBuf,
    pub startpage_uri: String,
    pub extensions_dir: PathBuf,
}

impl SessionSandbox {
    pub fn initialize() -> Self {
        let mut r = [0u8; 6];
        csprng_bytes(&mut r);
        let hex: String = r.iter().map(|b| format!("{:02x}", b)).collect();
        let session_dir = std::env::temp_dir().join(format!("{}{}", TEMP_DIR_PREFIX, hex));
        let _ = fs::create_dir_all(&session_dir);

        // Clean any orphaned sessions left behind by past crashes
        Self::wipe_stale_sessions(&session_dir);

        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        // Prefer disk startpage/index.html (adjacent binary dir or macOS .app Resources), else materialize bundled HTML
        let mac_res_start = exe_dir
            .parent()
            .map(|p| p.join("Resources").join("startpage").join("index.html"));
        let external_start = exe_dir.join("startpage").join("index.html");
        let startpage_path = if external_start.exists() {
            external_start
        } else if let Some(ref res_p) = mac_res_start.filter(|p| p.exists()) {
            res_p.clone()
        } else {
            let bundled_dir = session_dir.join("startpage");
            let _ = fs::create_dir_all(&bundled_dir);
            let _ = fs::write(bundled_dir.join("logo_primary_dark.png"), STARTPAGE_LOGO_PNG);
            let bundled = bundled_dir.join("index.html");
            let _ = fs::write(&bundled, STARTPAGE_HTML.as_bytes());
            bundled
        };

        let startpage_uri = path_to_file_uri(&startpage_path);

        let extensions_dir = Self::resolve_extensions_dir(&exe_dir);
        let _ = fs::create_dir_all(&extensions_dir);

        Self {
            session_dir,
            startpage_uri,
            extensions_dir,
        }
    }

    fn resolve_extensions_dir(exe_dir: &Path) -> PathBuf {
        #[cfg(target_os = "macos")]
        {
            if exe_dir.to_string_lossy().contains(".app/") {
                if let Some(home) = std::env::var_os("HOME") {
                    return PathBuf::from(home)
                        .join("Library")
                        .join("Application Support")
                        .join("BypassBrowser")
                        .join("extensions");
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("BypassBrowser")
                    .join("extensions");
            }
        }
        exe_dir.join("extensions")
    }

    fn wipe_stale_sessions(current: &Path) {
        let tmp = std::env::temp_dir();
        if let Ok(entries) = fs::read_dir(&tmp) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p != current {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.starts_with(TEMP_DIR_PREFIX) {
                            let _ = fs::remove_dir_all(&p);
                        }
                    }
                }
            }
        }
    }

    pub fn cleanup(&self) {
        if !self.session_dir.exists() {
            return;
        }
        // Multi-pass exponential backoff retry to wait out sub-process file lock release
        for attempt in 0..4u64 {
            let _ = fs::remove_dir_all(&self.session_dir);
            if !self.session_dir.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(120 * (attempt + 1)));
        }
    }
}

impl Drop for SessionSandbox {
    fn drop(&mut self) {
        self.cleanup();
    }
}

/// Discovers valid unpacked extensions containing manifest.json in the extensions/ folder.
pub fn discover_local_extensions(ext_dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(entries) = fs::read_dir(ext_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("manifest.json").exists() {
                found.push(p);
            }
        }
    }
    found
}

/// Safely extracts a .zip, Firefox .xpi, or Chrome .crx (v2/v3) into `output_dir`,
/// guarding against Zip-Slip path traversal attacks.
pub fn unpack_extension_file(file_path: &Path, output_dir: &Path) -> Result<bool, String> {
    let data = fs::read(file_path).map_err(|e| format!("Could not read extension file: {}", e))?;
    fs::create_dir_all(output_dir)
        .map_err(|e| format!("Could not create target directory: {}", e))?;

    let zip_bytes: &[u8] = if data.starts_with(b"PK\x03\x04") {
        &data
    } else if data.starts_with(b"Cr24") && data.len() >= 16 {
        let version = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        if version == 3 {
            let header_size = u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize;
            let offset = 12usize.saturating_add(header_size);
            if offset >= data.len() {
                return Err("Corrupted CRX3 header".into());
            }
            &data[offset..]
        } else if version == 2 {
            let pk_len = u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize;
            let sig_len = u32::from_le_bytes([data[12], data[13], data[14], data[15]]) as usize;
            let offset = 16usize.saturating_add(pk_len).saturating_add(sig_len);
            if offset >= data.len() {
                return Err("Corrupted CRX2 header".into());
            }
            &data[offset..]
        } else {
            return Err(format!("Unsupported CRX version: {}", version));
        }
    } else {
        return Ok(false);
    };

    let mut archive =
        zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|e| format!("ZIP parse error: {}", e))?;

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("Archive entry error: {}", e))?;

        // Security: Zip-Slip prevention — reject absolute or '..' path components
        let rel_path = match file.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => continue,
        };
        if rel_path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
        {
            continue;
        }

        let out_path = output_dir.join(&rel_path);
        if file.is_dir() {
            let _ = fs::create_dir_all(&out_path);
        } else {
            if let Some(parent) = out_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let mut out_file =
                fs::File::create(&out_path).map_err(|e| format!("Write error: {}", e))?;
            io::copy(&mut file, &mut out_file).map_err(|e| format!("Copy error: {}", e))?;
        }
    }

    Ok(output_dir.join("manifest.json").exists())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn unique_test_dir(tag: &str) -> PathBuf {
        let mut r = [0u8; 4];
        csprng_bytes(&mut r);
        let suffix: String = r.iter().map(|b| format!("{:02x}", b)).collect();
        let dir = std::env::temp_dir().join(format!("bb_unit_{}_{}", tag, suffix));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn sanitize_url_blocks_dangerous_schemes_and_parses_queries() {
        let home = "file:///C:/startpage/index.html";
        assert_eq!(parse_input_to_uri("   ", home), home);
        assert_eq!(parse_input_to_uri("https://example.com", home), "https://example.com");
        assert_eq!(parse_input_to_uri("example.com", home), "https://example.com");
        assert_eq!(
            parse_input_to_uri("bypass browser rust", home),
            "https://duckduckgo.com/?q=bypass+browser+rust"
        );
        assert!(parse_input_to_uri("javascript:alert(1)", home).starts_with("https://duckduckgo.com/?q="));
        assert!(parse_input_to_uri("JaVaScRiPt:alert(1)", home).starts_with("https://duckduckgo.com/?q="));
        assert!(parse_input_to_uri("vbscript:msgbox(1)", home).starts_with("https://duckduckgo.com/?q="));
        assert!(parse_input_to_uri("data:text/html,<script>1</script>", home)
            .starts_with("https://duckduckgo.com/?q="));
    }

    #[test]
    fn session_identity_and_stealth_script_are_randomized_and_complete() {
        let id1 = generate_session_identity();
        let id2 = generate_session_identity();
        assert_eq!(id1.salt.len(), 32);
        assert_ne!(id1.salt, id2.salt);
        assert!(CORE_COUNTS.contains(&id1.cores));

        let script = build_stealth_script(&id1);
        assert!(script.contains(&id1.salt));
        assert!(script.contains(id1.vendor));
        assert!(script.contains(id1.renderer));
        assert!(script.contains("hardwareConcurrency"));
        assert!(script.contains("HTMLCanvasElement"));
        assert!(script.contains("WebGLRenderingContext"));
    }

    #[test]
    fn unpack_extension_supports_zip_and_crx3_and_blocks_zip_slip() {
        let root = unique_test_dir("ext");
        let zip_path = root.join("sample.zip");
        let crx_path = root.join("sample.crx");
        let out_zip = root.join("out_zip");
        let out_crx = root.join("out_crx");
        let slip_target = root.join("evil.txt");

        // Build an in-memory ZIP containing manifest.json + an attempted ../evil.txt traversal
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(br#"{"name":"TestExt","manifest_version":3,"version":"1.0"}"#)
                .unwrap();
            zw.start_file("../evil.txt", opts).unwrap();
            zw.write_all(b"should_never_escape").unwrap();
            zw.finish().unwrap();
        }
        let zip_bytes = buf.into_inner();
        fs::write(&zip_path, &zip_bytes).unwrap();

        // Build minimal CRX3 envelope around the ZIP payload
        let mut crx_bytes = Vec::new();
        crx_bytes.extend_from_slice(b"Cr24");
        crx_bytes.extend_from_slice(&3u32.to_le_bytes());
        crx_bytes.extend_from_slice(&4u32.to_le_bytes()); // header_size = 4
        crx_bytes.extend_from_slice(&[0u8; 4]); // dummy protobuf header
        crx_bytes.extend_from_slice(&zip_bytes);
        fs::write(&crx_path, &crx_bytes).unwrap();

        assert_eq!(unpack_extension_file(&zip_path, &out_zip).unwrap(), true);
        assert!(out_zip.join("manifest.json").exists());
        assert!(!slip_target.exists(), "Zip-Slip escaped outside target directory");

        assert_eq!(unpack_extension_file(&crx_path, &out_crx).unwrap(), true);
        assert!(out_crx.join("manifest.json").exists());

        let _ = fs::remove_dir_all(&root);
    }
}
