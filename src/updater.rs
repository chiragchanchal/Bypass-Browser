// =============================================================================
// Bypass Browser — Cross-Platform GitHub-Synchronized Auto-Update Engine
// =============================================================================
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT License)
// =============================================================================

use std::fs;
#[cfg(target_os = "windows")]
use std::io::{self, Cursor};
#[cfg(target_os = "windows")]
use std::path::Component;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::privacy::{APP_AUTHOR, APP_VERSION};

pub const UPDATE_MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/chiragchanchal/Bypass-Browser/main/version.json";
pub const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/chiragchanchal/Bypass-Browser/releases/latest";

#[derive(Deserialize, Debug, Clone, Default)]
pub struct PlatformDownloads {
    #[serde(default)]
    pub windows: String,
    #[serde(default)]
    pub macos: String,
    #[serde(default)]
    pub linux: String,
    #[serde(default)]
    pub android: String,
}

#[derive(Deserialize, Debug, Clone)]
pub struct VersionManifest {
    pub version: String,
    #[serde(default)]
    pub release_notes: String,
    #[serde(default)]
    pub download_url: String,
    #[serde(default)]
    pub installers: PlatformDownloads,
    #[serde(default)]
    pub platforms: PlatformDownloads,
}

#[derive(Deserialize, Debug, Clone)]
struct GitHubAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
}

#[derive(Deserialize, Debug, Clone)]
struct GitHubRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub remote_version: String,
    pub release_notes: String,
    pub download_url: String,
}

pub fn parse_version_tuple(v: &str) -> (u32, u32, u32) {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean.split('.').filter_map(|p| {
        let digits: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse::<u32>().ok()
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn current_platform_key() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn is_setup_installed() -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return dir.join("unins000.exe").is_file();
            }
        }
        return false;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Ok(exe) = std::env::current_exe() {
            if exe.starts_with("/opt/bypass-browser") && Path::new("/usr/bin/dpkg").is_file() {
                return true;
            }
        }
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        false
    }
}

pub fn select_manifest_url_for(
    manifest: &VersionManifest,
    platform: &str,
    prefer_setup: bool,
) -> String {
    let pick = |pd: &PlatformDownloads| -> String {
        let s = match platform {
            "windows" => &pd.windows,
            "macos" => &pd.macos,
            "linux" => &pd.linux,
            "android" => &pd.android,
            _ => "",
        };
        s.trim().to_string()
    };

    if prefer_setup && (platform == "windows" || platform == "linux") {
        let inst = pick(&manifest.installers);
        if !inst.is_empty() {
            return inst;
        }
    }

    let specific = pick(&manifest.platforms);
    if !specific.is_empty() {
        specific
    } else if platform == "windows" {
        manifest.download_url.trim().to_string()
    } else {
        String::new()
    }
}

fn parse_manifest_candidate(
    bytes: &[u8],
    platform: &str,
    prefer_setup: bool,
) -> Option<UpdateInfo> {
    let manifest: VersionManifest = serde_json::from_slice(bytes).ok()?;
    let url = select_manifest_url_for(&manifest, platform, prefer_setup);
    if url.is_empty() {
        return None;
    }
    Some(UpdateInfo {
        remote_version: manifest.version.trim().trim_start_matches(['v', 'V']).to_string(),
        release_notes: manifest.release_notes,
        download_url: url,
    })
}

fn asset_matches_platform(asset_name: &str, platform: &str, prefer_setup: bool) -> bool {
    let lower = asset_name.to_lowercase();
    match platform {
        "windows" if prefer_setup => lower.contains("windows") && lower.ends_with(".exe"),
        "windows" => lower.contains("windows") && lower.ends_with(".zip"),
        "macos" => (lower.contains("macos") || lower.contains("darwin")) && lower.ends_with(".zip"),
        "linux" if prefer_setup => lower.contains("linux") && lower.ends_with(".deb"),
        "linux" => lower.contains("linux") && (lower.ends_with(".tar.gz") || lower.ends_with(".tgz")),
        _ => false,
    }
}

fn parse_github_release_candidate(
    bytes: &[u8],
    platform: &str,
    prefer_setup: bool,
) -> Option<UpdateInfo> {
    let rel: GitHubRelease = serde_json::from_slice(bytes).ok()?;
    let ver = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    if ver.is_empty() {
        return None;
    }
    let asset = rel
        .assets
        .iter()
        .find(|a| asset_matches_platform(&a.name, platform, prefer_setup) && !a.browser_download_url.is_empty())
        .or_else(|| {
            if prefer_setup {
                rel.assets
                    .iter()
                    .find(|a| asset_matches_platform(&a.name, platform, false) && !a.browser_download_url.is_empty())
            } else {
                None
            }
        })?;
    let notes = if rel.body.trim().is_empty() {
        format!("Automated release v{}", ver)
    } else {
        rel.body.trim().to_string()
    };
    Some(UpdateInfo {
        remote_version: ver,
        release_notes: notes,
        download_url: asset.browser_download_url.clone(),
    })
}

fn pick_newer_update(
    local_version: &str,
    candidates: Vec<Option<UpdateInfo>>,
) -> Option<UpdateInfo> {
    let local_tuple = parse_version_tuple(local_version);
    let mut best: Option<UpdateInfo> = None;

    for cand in candidates.into_iter().flatten() {
        let cand_tuple = parse_version_tuple(&cand.remote_version);
        if cand_tuple > local_tuple && !cand.download_url.is_empty() {
            let replace = match &best {
                None => true,
                Some(prev) => cand_tuple > parse_version_tuple(&prev.remote_version),
            };
            if replace {
                best = Some(cand);
            }
        }
    }
    best
}

#[cfg(target_os = "windows")]
fn http_get_bytes(url_str: &str) -> Result<Vec<u8>, String> {
    use std::os::windows::process::CommandExt;

    // Prefer built-in Windows 10/11 curl.exe (fast Happy Eyeballs & TLS 1.3),
    // falling back to native WinHTTP for proxy environments without curl.
    let sys_curl = std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("curl.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("curl.exe"));

    let ua = format!("BypassBrowser/{} ({})", APP_VERSION, APP_AUTHOR);
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if let Ok(out) = Command::new(sys_curl)
        .args(["-fsSL", "--max-time", "30", "-A", &ua, url_str])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() && !out.stdout.is_empty() {
            return Ok(out.stdout);
        }
    }

    http_get_bytes_winhttp(url_str)
}

#[cfg(target_os = "windows")]
fn http_get_bytes_winhttp(url_str: &str) -> Result<Vec<u8>, String> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Networking::WinHttp::*;

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct HandleGuard(*mut core::ffi::c_void);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    unsafe {
        let wide_url = to_wide(url_str);
        let mut uc = URL_COMPONENTS {
            dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
            ..Default::default()
        };
        let mut scheme_buf = vec![0u16; 16];
        let mut host_buf = vec![0u16; 256];
        let mut path_buf = vec![0u16; 2048];
        uc.lpszScheme = PWSTR(scheme_buf.as_mut_ptr());
        uc.dwSchemeLength = scheme_buf.len() as u32;
        uc.lpszHostName = PWSTR(host_buf.as_mut_ptr());
        uc.dwHostNameLength = host_buf.len() as u32;
        uc.lpszUrlPath = PWSTR(path_buf.as_mut_ptr());
        uc.dwUrlPathLength = path_buf.len() as u32;

        WinHttpCrackUrl(&wide_url, 0, &mut uc)
            .map_err(|e| format!("URL parse failed: {}", e))?;

        let is_https = uc.nScheme.0 == 2;
        let host: Vec<u16> = host_buf[..uc.dwHostNameLength as usize]
            .iter()
            .copied()
            .chain(std::iter::once(0))
            .collect();
        let path: Vec<u16> = path_buf[..uc.dwUrlPathLength as usize]
            .iter()
            .copied()
            .chain(std::iter::once(0))
            .collect();

        let ua = to_wide(&format!("BypassBrowser/{} ({})", APP_VERSION, APP_AUTHOR));
        let h_session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if h_session.is_null() {
            return Err("WinHttpOpen failed".into());
        }
        let _g_session = HandleGuard(h_session);

        let _ = WinHttpSetTimeouts(h_session, 10000, 25000, 15000, 60000);

        let h_connect = WinHttpConnect(h_session, PCWSTR(host.as_ptr()), uc.nPort, 0);
        if h_connect.is_null() {
            return Err("WinHttpConnect failed".into());
        }
        let _g_connect = HandleGuard(h_connect);

        let verb = to_wide("GET");
        let flags = if is_https { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let h_req = WinHttpOpenRequest(
            h_connect,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null_mut(),
            flags,
        );
        if h_req.is_null() {
            return Err("WinHttpOpenRequest failed".into());
        }
        let _g_req = HandleGuard(h_req);

        WinHttpSendRequest(h_req, None, None, 0, 0, 0)
            .map_err(|e| format!("WinHttpSendRequest failed: {}", e))?;
        WinHttpReceiveResponse(h_req, std::ptr::null_mut())
            .map_err(|e| format!("WinHttpReceiveResponse failed: {}", e))?;

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32) as *mut core::ffi::c_void),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("Status query failed: {}", e))?;

        if status != 200 {
            return Err(format!("HTTP status {}", status));
        }

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            WinHttpQueryDataAvailable(h_req, &mut avail)
                .map_err(|e| format!("QueryDataAvailable failed: {}", e))?;
            if avail == 0 {
                break;
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            WinHttpReadData(
                h_req,
                chunk.as_mut_ptr() as *mut core::ffi::c_void,
                avail,
                &mut read,
            )
            .map_err(|e| format!("ReadData failed: {}", e))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }

        Ok(body)
    }
}

#[cfg(not(target_os = "windows"))]
fn http_get_bytes(url_str: &str) -> Result<Vec<u8>, String> {
    let ua = format!("BypassBrowser/{} ({})", APP_VERSION, APP_AUTHOR);
    let out = Command::new("curl")
        .args(["-fsSL", "--max-time", "45", "-A", &ua, url_str])
        .output()
        .map_err(|e| format!("curl failed: {}", e))?;
    if !out.status.success() {
        return Err(format!("HTTP fetch failed with status {:?}", out.status.code()));
    }
    Ok(out.stdout)
}

pub fn check_for_remote_update() -> Option<UpdateInfo> {
    let platform = current_platform_key();
    let prefer_setup = is_setup_installed();
    let from_manifest = http_get_bytes(UPDATE_MANIFEST_URL)
        .ok()
        .and_then(|b| parse_manifest_candidate(&b, platform, prefer_setup));
    let from_release = http_get_bytes(GITHUB_LATEST_RELEASE_API)
        .ok()
        .and_then(|b| parse_github_release_candidate(&b, platform, prefer_setup));

    pick_newer_update(APP_VERSION, vec![from_release, from_manifest])
}

pub fn stage_remote_update(info: &UpdateInfo) -> Result<PathBuf, String> {
    let staging_dir = std::env::temp_dir().join(format!("bypass_update_{}", info.remote_version));
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(&staging_dir);
    }
    fs::create_dir_all(&staging_dir).map_err(|e| format!("mkdir failed: {}", e))?;

    let bytes = http_get_bytes(&info.download_url)?;

    #[cfg(target_os = "windows")]
    {
        let is_exe = info.download_url.to_ascii_lowercase().ends_with(".exe")
            || bytes.starts_with(b"MZ");
        if is_exe {
            if bytes.len() < 64 * 1024 || !bytes.starts_with(b"MZ") {
                return Err("Invalid Windows setup executable payload".into());
            }
            let setup_path = staging_dir.join("BypassBrowser-Setup.exe");
            fs::write(&setup_path, &bytes).map_err(|e| format!("Write setup failed: {}", e))?;
            return Ok(setup_path);
        }

        let mut archive =
            zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("ZIP error: {}", e))?;

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            if rel
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
            {
                continue;
            }
            let target = staging_dir.join(&rel);
            if entry.is_dir() {
                let _ = fs::create_dir_all(&target);
            } else {
                if let Some(p) = target.parent() {
                    let _ = fs::create_dir_all(p);
                }
                let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
                io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            }
        }

        let sub_candidate = staging_dir.join("BypassBrowser");
        if sub_candidate.is_dir() {
            Ok(sub_candidate)
        } else {
            Ok(staging_dir)
        }
    }

    #[cfg(target_os = "macos")]
    {
        let zip_path = staging_dir.join("update.zip");
        fs::write(&zip_path, &bytes).map_err(|e| format!("Write failed: {}", e))?;
        let out = Command::new("/usr/bin/ditto")
            .args([
                "-x",
                "-k",
                &zip_path.to_string_lossy(),
                &staging_dir.to_string_lossy(),
            ])
            .output()
            .map_err(|e| format!("ditto failed: {}", e))?;
        let _ = fs::remove_file(&zip_path);
        if !out.status.success() {
            return Err("Failed to extract macOS update archive".into());
        }

        // Prefer extracted *.app bundle (e.g. BypassBrowser.app)
        if let Ok(entries) = fs::read_dir(&staging_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.extension().and_then(|e| e.to_str()) == Some("app") {
                    return Ok(p);
                }
            }
        }
        let sub_candidate = staging_dir.join("BypassBrowser");
        if sub_candidate.is_dir() {
            Ok(sub_candidate)
        } else {
            Ok(staging_dir)
        }
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let is_deb = info.download_url.to_ascii_lowercase().ends_with(".deb")
            || bytes.starts_with(b"!<arch>\n");
        if is_deb {
            if bytes.len() < 32 * 1024 || !bytes.starts_with(b"!<arch>\n") {
                return Err("Invalid Debian package payload".into());
            }
            let deb_path = staging_dir.join("BypassBrowser-Setup.deb");
            fs::write(&deb_path, &bytes).map_err(|e| format!("Write .deb failed: {}", e))?;
            return Ok(deb_path);
        }

        let tgz_path = staging_dir.join("update.tar.gz");
        fs::write(&tgz_path, &bytes).map_err(|e| format!("Write failed: {}", e))?;
        let out = Command::new("tar")
            .args([
                "-xzf",
                &tgz_path.to_string_lossy(),
                "-C",
                &staging_dir.to_string_lossy(),
            ])
            .output()
            .map_err(|e| format!("tar failed: {}", e))?;
        let _ = fs::remove_file(&tgz_path);
        if !out.status.success() {
            return Err("Failed to extract Linux update archive".into());
        }
        let sub_candidate = staging_dir.join("BypassBrowser");
        if sub_candidate.is_dir() {
            Ok(sub_candidate)
        } else {
            Ok(staging_dir)
        }
    }
}

#[cfg(target_os = "windows")]
pub fn execute_updater_script(staging_path: &Path, restart: bool) {
    use std::os::windows::process::CommandExt;

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));

    let pid = std::process::id();
    let bat_path = std::env::temp_dir().join("apply_bypass_update.bat");

    let restart_block = if restart {
        format!(
            "cd /d \"{}\"\r\nif exist \"BypassBrowser.exe\" start \"\" \"BypassBrowser.exe\"\r\n",
            exe_dir.display()
        )
    } else {
        String::new()
    };

    let is_setup_exe = staging_path.is_file()
        && staging_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);

    let bat_content = if is_setup_exe {
        let cleanup_dir = staging_path.parent().unwrap_or(staging_path);
        format!(
            "@echo off\r\nsetlocal\r\nfor /L %%i in (1,1,30) do (\r\n  tasklist /FI \"PID eq {pid}\" /NH | findstr /R /C:\" {pid} \" >nul\r\n  if errorlevel 1 goto apply_setup\r\n  timeout /t 1 /nobreak >nul\r\n)\r\n:apply_setup\r\ntimeout /t 1 /nobreak >nul\r\n\"{setup}\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /SP- /DIR=\"{dst}\"\r\nrmdir /s /q \"{cleanup}\" >nul 2>&1\r\n{restart_block}del \"%~f0\" >nul 2>&1\r\n",
            pid = pid,
            setup = staging_path.display(),
            dst = exe_dir.display(),
            cleanup = cleanup_dir.display(),
            restart_block = restart_block
        )
    } else {
        format!(
            "@echo off\r\nsetlocal\r\nfor /L %%i in (1,1,30) do (\r\n  tasklist /FI \"PID eq {pid}\" /NH | findstr /R /C:\" {pid} \" >nul\r\n  if errorlevel 1 goto apply_copy\r\n  timeout /t 1 /nobreak >nul\r\n)\r\n:apply_copy\r\ntimeout /t 1 /nobreak >nul\r\nfor /L %%r in (1,1,8) do (\r\n  xcopy /E /Y /I \"{src}\\*\" \"{dst}\\\" >nul 2>&1\r\n  if not errorlevel 1 goto copy_done\r\n  timeout /t 1 /nobreak >nul\r\n)\r\n:copy_done\r\nrmdir /s /q \"{src}\" >nul 2>&1\r\n{restart_block}del \"%~f0\" >nul 2>&1\r\n",
            pid = pid,
            src = staging_path.display(),
            dst = exe_dir.display(),
            restart_block = restart_block
        )
    };

    if fs::write(&bat_path, bat_content).is_ok() {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("cmd.exe")
            .args(["/c", &bat_path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

#[cfg(target_os = "macos")]
pub fn execute_updater_script(staging_path: &Path, restart: bool) {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("BypassBrowser"));
    let pid = std::process::id();
    let sh_path = std::env::temp_dir().join("apply_bypass_update.sh");

    // Walk up from Contents/MacOS/BypassBrowser to locate the enclosing *.app bundle
    let app_bundle = exe_path.ancestors().find(|p| {
        p.extension().and_then(|e| e.to_str()) == Some("app")
    });

    let script = if let (Some(target_app), true) = (
        app_bundle,
        staging_path.extension().and_then(|e| e.to_str()) == Some("app"),
    ) {
        let relaunch = if restart {
            format!("open -n \"{}\"\n", target_app.display())
        } else {
            String::new()
        };
        format!(
            "#!/bin/sh\nwhile kill -0 {pid} 2>/dev/null; do sleep 0.5; done\nsleep 0.5\nrm -rf \"{dst}.bak\"\nmv \"{dst}\" \"{dst}.bak\" 2>/dev/null || true\nif /usr/bin/ditto \"{src}\" \"{dst}\"; then\n  rm -rf \"{dst}.bak\"\nelse\n  rm -rf \"{dst}\" && mv \"{dst}.bak\" \"{dst}\" 2>/dev/null || true\nfi\nxattr -cr \"{dst}\" 2>/dev/null || true\nrm -rf \"{src}\"\n{relaunch}rm -f \"$0\"\n",
            pid = pid,
            src = staging_path.display(),
            dst = target_app.display(),
            relaunch = relaunch
        )
    } else {
        let exe_dir = exe_path.parent().unwrap_or_else(|| Path::new("."));
        let src_bin = staging_path.join("BypassBrowser");
        let relaunch = if restart {
            format!("\"{}\" >/dev/null 2>&1 &\n", exe_path.display())
        } else {
            String::new()
        };
        format!(
            "#!/bin/sh\nwhile kill -0 {pid} 2>/dev/null; do sleep 0.5; done\nsleep 0.5\nif [ -f \"{src_bin}\" ]; then\n  cp -f \"{src_bin}\" \"{dst_exe}\"\nelse\n  cp -Rf \"{src}/.\" \"{dst_dir}/\"\nfi\nchmod +x \"{dst_exe}\"\nxattr -cr \"{dst_exe}\" 2>/dev/null || true\nrm -rf \"{src}\"\n{relaunch}rm -f \"$0\"\n",
            pid = pid,
            src = staging_path.display(),
            src_bin = src_bin.display(),
            dst_exe = exe_path.display(),
            dst_dir = exe_dir.display(),
            relaunch = relaunch
        )
    };

    if fs::write(&sh_path, script).is_ok() {
        let _ = Command::new("nohup")
            .args(["/bin/sh", &sh_path.to_string_lossy()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
pub fn execute_updater_script(staging_path: &Path, restart: bool) {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("BypassBrowser"));
    let exe_dir = exe_path.parent().unwrap_or_else(|| Path::new("."));
    let pid = std::process::id();
    let sh_path = std::env::temp_dir().join("apply_bypass_update.sh");

    let relaunch = if restart {
        format!("\"{}\" >/dev/null 2>&1 &\n", exe_path.display())
    } else {
        String::new()
    };

    let is_deb = staging_path.is_file()
        && staging_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.eq_ignore_ascii_case("deb"))
            .unwrap_or(false);

    let script = if is_deb {
        let cleanup_dir = staging_path.parent().unwrap_or(staging_path);
        format!(
            "#!/bin/sh\nwhile kill -0 {pid} 2>/dev/null; do sleep 0.5; done\nsleep 0.5\nif command -v pkexec >/dev/null 2>&1; then\n  pkexec dpkg -i \"{deb}\" >/dev/null 2>&1 || true\nelse\n  xdg-open \"{deb}\" >/dev/null 2>&1 || true\nfi\nrm -rf \"{cleanup}\"\n{relaunch}rm -f \"$0\"\n",
            pid = pid,
            deb = staging_path.display(),
            cleanup = cleanup_dir.display(),
            relaunch = relaunch
        )
    } else {
        format!(
            "#!/bin/sh\nwhile kill -0 {pid} 2>/dev/null; do sleep 0.5; done\nsleep 0.5\ncp -Rf \"{src}/.\" \"{dst_dir}/\"\nchmod +x \"{dst_exe}\"\nrm -rf \"{src}\"\n{relaunch}rm -f \"$0\"\n",
            pid = pid,
            src = staging_path.display(),
            dst_dir = exe_dir.display(),
            dst_exe = exe_path.display(),
            relaunch = relaunch
        )
    };

    if fs::write(&sh_path, script).is_ok() {
        let _ = Command::new("nohup")
            .args(["/bin/sh", &sh_path.to_string_lossy()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_tuples_across_prefixes() {
        assert_eq!(parse_version_tuple("v2.0.1"), (2, 0, 1));
        assert_eq!(parse_version_tuple("2.10.3-beta"), (2, 10, 3));
        assert!(parse_version_tuple("2.0.1") > parse_version_tuple("2.0.0"));
    }

    #[test]
    fn selects_correct_platform_url_from_version_json() {
        let json = br#"{
          "version": "2.0.5",
          "release_notes": "macOS + Windows sync",
          "download_url": "https://example.com/BypassBrowser-Windows-x64-Setup.exe",
          "installers": {
            "windows": "https://example.com/BypassBrowser-Windows-x64-Setup.exe",
            "macos": "https://example.com/BypassBrowser-macOS-Universal.dmg",
            "linux": "https://example.com/BypassBrowser-Linux-x86_64.deb",
            "android": "https://example.com/BypassBrowser-Android.apk"
          },
          "platforms": {
            "windows": "https://example.com/BypassBrowser-Windows-x64.zip",
            "macos": "https://example.com/BypassBrowser-macOS-Universal.zip",
            "linux": "https://example.com/BypassBrowser-Linux-x86_64.tar.gz",
            "android": "https://example.com/BypassBrowser-Android.apk"
          }
        }"#;

        let win_zip = parse_manifest_candidate(json, "windows", false).unwrap();
        let win_setup = parse_manifest_candidate(json, "windows", true).unwrap();
        let mac = parse_manifest_candidate(json, "macos", false).unwrap();
        let lin = parse_manifest_candidate(json, "linux", false).unwrap();
        assert!(win_zip.download_url.ends_with("BypassBrowser-Windows-x64.zip"));
        assert!(win_setup.download_url.ends_with("BypassBrowser-Windows-x64-Setup.exe"));
        assert!(mac.download_url.ends_with("BypassBrowser-macOS-Universal.zip"));
        assert!(lin.download_url.ends_with("BypassBrowser-Linux-x86_64.tar.gz"));
    }

    #[test]
    fn picks_highest_remote_release_across_manifest_and_api() {
        let api_json = br#"{
          "tag_name": "v2.0.4",
          "body": "Latest CI build",
          "assets": [
            {"name": "BypassBrowser-Windows-x64-Setup.exe", "browser_download_url": "https://gh.example/win-setup.exe"},
            {"name": "BypassBrowser-Windows-x64.zip", "browser_download_url": "https://gh.example/win.zip"},
            {"name": "BypassBrowser-macOS-Universal.zip", "browser_download_url": "https://gh.example/mac.zip"}
          ]
        }"#;
        let stale_manifest = br#"{
          "version": "2.0.2",
          "platforms": {
            "macos": "https://cdn.example/old-mac.zip"
          }
        }"#;

        let rel = parse_github_release_candidate(api_json, "macos", false);
        let man = parse_manifest_candidate(stale_manifest, "macos", false);
        let chosen = pick_newer_update("2.0.0", vec![rel, man]).unwrap();
        assert_eq!(chosen.remote_version, "2.0.4");
        assert_eq!(chosen.download_url, "https://gh.example/mac.zip");
        let win_setup = parse_github_release_candidate(api_json, "windows", true).unwrap();
        assert_eq!(win_setup.download_url, "https://gh.example/win-setup.exe");
        assert!(pick_newer_update("2.0.4", vec![parse_github_release_candidate(api_json, "macos", false)]).is_none());
    }
}
