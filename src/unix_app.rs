// =============================================================================
// Bypass Browser — Cross-Platform macOS & Linux Browser Engine (tao + wry)
// =============================================================================
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT License)
// =============================================================================

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::json;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use wry::dpi::{LogicalPosition, LogicalSize as WryLogicalSize};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebView, WebViewBuilder};

use crate::privacy::{
    build_stealth_script, discover_local_extensions, generate_session_identity,
    parse_input_to_uri, unpack_extension_file, SessionIdentity, SessionSandbox, APP_AUTHOR,
    APP_EMAIL, APP_LICENSE, APP_NAME, APP_VERSION,
};
use crate::updater::{
    check_for_remote_update, execute_updater_script, stage_remote_update, UpdateInfo,
};

const CHROME_H: f64 = 84.0;

#[derive(Debug, Clone)]
struct StagedUpdate {
    info: UpdateInfo,
    staging_path: PathBuf,
}

#[derive(Debug, Clone)]
enum UserEvent {
    ChromeIpc(String),
    TabTitle(usize, String),
    TabUrl(usize, String),
    OpenNewTabUrl(String),
    StatusText(String),
    UpdateReady(StagedUpdate),
    ExtensionsReloaded(Vec<PathBuf>, String),
    CheckUpdateEmpty,
}

#[derive(Deserialize, Debug)]
struct IpcCmd {
    action: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    tab_id: usize,
}

struct BrowserTab {
    id: usize,
    title: String,
    url: String,
    webview: WebView,
}

const CHROME_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; }
  html, body { width: 100%; height: 100%; background: #181b24; color: #f3f4f6; overflow: hidden; user-select: none; }
  .toolbar { height: 48px; display: flex; align-items: center; gap: 6px; padding: 6px 10px; background: #181b24; border-bottom: 1px solid #262b38; }
  .btn { height: 32px; min-width: 32px; padding: 0 9px; border-radius: 7px; border: 1px solid #2a3142; background: #232836; color: #f3f4f6; font-size: 13px; font-weight: 600; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; gap: 5px; }
  .btn:hover { background: #2d3446; border-color: #3b445c; }
  .btn-reset { background: #2d1b22; border-color: #5c2b3a; color: #fca5a5; }
  .btn-reset:hover { background: #44222c; }
  .btn-update { background: #0f3d2e; border-color: #10b981; color: #6ee7b7; display: none; }
  .btn-update.show { display: inline-flex; }
  .omnibox { flex: 1; height: 32px; border-radius: 8px; border: 1px solid #2e3444; background: #0f1117; color: #f3f4f6; padding: 0 12px; font-size: 13px; outline: none; }
  .omnibox:focus { border-color: #3b82f6; }
  .badge { padding: 4px 10px; border-radius: 999px; background: #0f2922; border: 1px solid #164e3d; color: #10b981; font-size: 11px; font-weight: 600; white-space: nowrap; }
  .tabs { height: 36px; display: flex; align-items: center; gap: 6px; padding: 4px 10px; background: #12151e; border-bottom: 1px solid #232836; overflow-x: auto; }
  .tab { height: 26px; max-width: 190px; min-width: 110px; padding: 0 8px 0 10px; border-radius: 6px; background: #1c202b; border: 1px solid #272d3d; color: #9ca3af; font-size: 12px; display: inline-flex; align-items: center; justify-content: space-between; gap: 6px; cursor: pointer; flex-shrink: 0; }
  .tab.active { background: #232836; border-color: #3b82f6; color: #f3f4f6; font-weight: 600; }
  .tab-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tab-x { width: 16px; height: 16px; border-radius: 4px; border: none; background: transparent; color: #9ca3af; font-size: 11px; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; }
  .tab-x:hover { background: #3b4254; color: #fff; }
  .status { margin-left: auto; font-size: 11px; color: #9ca3af; white-space: nowrap; padding-left: 10px; }
</style>
</head>
<body>
  <div class="toolbar">
    <button class="btn" title="Back" onclick="send('back')">&#9664;</button>
    <button class="btn" title="Forward" onclick="send('forward')">&#9654;</button>
    <button class="btn" title="Reload" onclick="send('reload')">&#8635;</button>
    <button class="btn" title="Home" onclick="send('home')">&#127968;</button>
    <input id="omnibox" class="omnibox" type="text" placeholder="Search DuckDuckGo or type any website URL (⌘L)..." autocomplete="off" />
    <button class="btn" title="New Tab" onclick="send('new_tab')">+</button>
    <button class="btn" title="Install Extension (.crx / .xpi / .zip)" onclick="send('install_ext')">&#129513;</button>
    <button class="btn btn-reset" title="Fresh Identity Reset" onclick="send('reset')">&#129529; Fresh Reset</button>
    <button id="updateBtn" class="btn btn-update" onclick="send('apply_update')">&#11014; Install Update</button>
    <button class="btn" title="About &amp; Check Updates" onclick="send('check_update')">&#8505;</button>
    <span class="badge">&#128274; Bypass Mode</span>
  </div>
  <div class="tabs">
    <div id="tabList" style="display:flex;gap:6px;align-items:center;"></div>
    <span id="statusText" class="status">Zero persistence active</span>
  </div>
<script>
  const omnibox = document.getElementById('omnibox');
  const tabList = document.getElementById('tabList');
  const statusText = document.getElementById('statusText');
  const updateBtn = document.getElementById('updateBtn');

  function send(action, extra) {
    if (!window.ipc) return;
    window.ipc.postMessage(JSON.stringify(Object.assign({ action, value: '', tab_id: 0 }, extra || {})));
  }

  omnibox.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      send('navigate', { value: omnibox.value });
      omnibox.blur();
    }
  });
  omnibox.addEventListener('focus', () => omnibox.select());

  window.addEventListener('keydown', (e) => {
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === 't') { e.preventDefault(); send('new_tab'); }
    else if (mod && e.key.toLowerCase() === 'w') { e.preventDefault(); send('close_active_tab'); }
    else if (mod && e.key.toLowerCase() === 'l') { e.preventDefault(); omnibox.focus(); }
    else if (mod && e.key.toLowerCase() === 'r') { e.preventDefault(); send('reload'); }
  });

  window.__updateChrome = function(state) {
    if (document.activeElement !== omnibox) {
      omnibox.value = state.active_url || '';
    }
    statusText.textContent = state.status || '';
    if (state.update_version) {
      updateBtn.textContent = 'Install v' + state.update_version + ' & Restart';
      updateBtn.classList.add('show');
    } else {
      updateBtn.classList.remove('show');
    }
    tabList.innerHTML = '';
    for (const t of (state.tabs || [])) {
      const el = document.createElement('div');
      el.className = 'tab' + (t.id === state.active_id ? ' active' : '');
      el.onclick = () => send('switch_tab', { tab_id: t.id });
      const sp = document.createElement('span');
      sp.className = 'tab-title';
      sp.textContent = t.title || 'New Tab';
      const x = document.createElement('button');
      x.className = 'tab-x';
      x.textContent = '×';
      x.onclick = (ev) => { ev.stopPropagation(); send('close_tab', { tab_id: t.id }); };
      el.appendChild(sp);
      el.appendChild(x);
      tabList.appendChild(el);
    }
  };
</script>
</body>
</html>"#;

fn collect_extension_scripts(ext_dirs: &[PathBuf]) -> Vec<String> {
    let mut scripts = Vec::new();
    for dir in ext_dirs {
        let manifest_path = dir.join("manifest.json");
        if let Ok(text) = std::fs::read_to_string(&manifest_path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(arr) = val.get("content_scripts").and_then(|v| v.as_array()) {
                    for cs in arr {
                        if let Some(js_files) = cs.get("js").and_then(|v| v.as_array()) {
                            for jf in js_files {
                                if let Some(rel) = jf.as_str() {
                                    if rel.contains("..") {
                                        continue;
                                    }
                                    let p = dir.join(rel);
                                    if let Ok(code) = std::fs::read_to_string(&p) {
                                        scripts.push(code);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    scripts
}

fn chrome_bounds(window: &Window) -> Rect {
    let logical = window.inner_size().to_logical::<f64>(window.scale_factor());
    Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: WryLogicalSize::new(logical.width.max(320.0), CHROME_H).into(),
    }
}

fn content_bounds(window: &Window) -> Rect {
    let logical = window.inner_size().to_logical::<f64>(window.scale_factor());
    Rect {
        position: LogicalPosition::new(0.0, CHROME_H).into(),
        size: WryLogicalSize::new(
            logical.width.max(320.0),
            (logical.height - CHROME_H).max(120.0),
        )
        .into(),
    }
}

fn build_tab_webview(
    window: &Window,
    tab_id: usize,
    url: &str,
    identity: &SessionIdentity,
    ext_dirs: &[PathBuf],
    proxy: EventLoopProxy<UserEvent>,
) -> WebView {
    let stealth_js = build_stealth_script(identity);
    let ext_scripts = collect_extension_scripts(ext_dirs);
    let proxy_title = proxy.clone();
    let proxy_load = proxy.clone();
    let proxy_new = proxy.clone();

    let mut builder = WebViewBuilder::new()
        .with_incognito(true)
        .with_bounds(content_bounds(window))
        .with_url(url)
        .with_initialization_script(&stealth_js)
        .with_navigation_handler(|nav_url| {
            let lower = nav_url.trim().to_lowercase();
            lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("file://")
                || lower == "about:blank"
        })
        .with_new_window_req_handler(move |target_url, _features| {
            let lower = target_url.trim().to_lowercase();
            if lower.starts_with("http://") || lower.starts_with("https://") {
                let _ = proxy_new.send_event(UserEvent::OpenNewTabUrl(target_url));
            }
            NewWindowResponse::Deny
        })
        .with_document_title_changed_handler(move |title| {
            let _ = proxy_title.send_event(UserEvent::TabTitle(tab_id, title));
        })
        .with_on_page_load_handler(move |event, loaded_url| {
            if matches!(event, PageLoadEvent::Started | PageLoadEvent::Finished) {
                let _ = proxy_load.send_event(UserEvent::TabUrl(tab_id, loaded_url));
            }
        });

    for js in &ext_scripts {
        let wrapped = format!("\ntry {{\n{}\n}} catch(e) {{}}\n", js);
        builder = builder.with_initialization_script(&wrapped);
    }

    builder
        .build_as_child(window)
        .expect("Failed to initialize content WebView")
}

fn show_native_info(title: &str, msg: &str) {
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "display dialog {} with title {} buttons {{\"OK\"}} default button \"OK\"",
            serde_json::to_string(msg).unwrap_or_else(|_| "\"\"".into()),
            serde_json::to_string(title).unwrap_or_else(|_| "\"Bypass Browser\"".into())
        );
        let _ = Command::new("osascript").args(["-e", &script]).output();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = Command::new("zenity")
            .args(["--info", "--title", title, "--text", msg])
            .output();
    }
}

fn prompt_and_install_extension(extensions_dir: &Path, proxy: EventLoopProxy<UserEvent>) {
    #[cfg(target_os = "macos")]
    {
        let pick_script = "POSIX path of (choose file of type {\"crx\",\"xpi\",\"zip\",\"js\"} with prompt \"Select Chrome .crx, Firefox .xpi, .zip, or .js Extension\")";
        if let Ok(out) = Command::new("osascript").args(["-e", pick_script]).output() {
            if out.status.success() {
                let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let src = PathBuf::from(&chosen);
                if src.is_file() {
                    let stem = src
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("extension");
                    let dest = extensions_dir.join(stem);
                    if src.extension().and_then(|e| e.to_str()) == Some("js") {
                        let _ = std::fs::create_dir_all(&dest);
                        if let Some(fname) = src.file_name() {
                            let _ = std::fs::copy(&src, dest.join(fname));
                            let manifest = json!({
                                "manifest_version": 3,
                                "name": stem,
                                "version": "1.0",
                                "content_scripts": [{ "js": [fname.to_string_lossy()] }]
                            });
                            let _ = std::fs::write(
                                dest.join("manifest.json"),
                                serde_json::to_string_pretty(&manifest).unwrap_or_default(),
                            );
                        }
                    } else {
                        let _ = unpack_extension_file(&src, &dest);
                    }
                    let discovered = discover_local_extensions(extensions_dir);
                    let _ = proxy.send_event(UserEvent::ExtensionsReloaded(
                        discovered,
                        format!("Installed extension '{}'", stem),
                    ));
                    return;
                }
            }
        }
        let _ = Command::new("open").arg(extensions_dir).spawn();
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = Command::new("xdg-open").arg(extensions_dir).spawn();
        let discovered = discover_local_extensions(extensions_dir);
        let count = discovered.len();
        let _ = proxy.send_event(UserEvent::ExtensionsReloaded(
            discovered,
            format!("Loaded {} local extension(s)", count),
        ));
    }
}

pub fn run() {
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() {
        // Ensure child sub-view bounds work reliably on Linux desktops running Wayland
        std::env::set_var("GDK_BACKEND", "x11");
    }

    let sandbox = Arc::new(SessionSandbox::initialize());
    let identity = Arc::new(Mutex::new(generate_session_identity()));
    let mut ext_dirs = discover_local_extensions(&sandbox.extensions_dir);

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let title = format!(
        "{} — Anti-Fingerprint & Zero Footprint | by {}",
        APP_NAME, APP_AUTHOR
    );
    let window = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(1240.0, 820.0))
        .with_min_inner_size(LogicalSize::new(800.0, 500.0))
        .build(&event_loop)
        .expect("Failed to create window");

    let proxy_ipc = proxy.clone();
    let chrome_wv = WebViewBuilder::new()
        .with_bounds(chrome_bounds(&window))
        .with_html(CHROME_HTML)
        .with_devtools(false)
        .with_ipc_handler(move |req| {
            let _ = proxy_ipc.send_event(UserEvent::ChromeIpc(req.body().clone()));
        })
        .build_as_child(&window)
        .expect("Failed to initialize toolbar WebView");

    let mut next_tab_id: usize = 1;
    let first_id = {
        let id = next_tab_id;
        next_tab_id += 1;
        id
    };
    let first_wv = {
        let id_guard = identity.lock().unwrap();
        build_tab_webview(
            &window,
            first_id,
            &sandbox.startpage_uri,
            &id_guard,
            &ext_dirs,
            proxy.clone(),
        )
    };
    let mut tabs = vec![BrowserTab {
        id: first_id,
        title: "Start".to_string(),
        url: sandbox.startpage_uri.clone(),
        webview: first_wv,
    }];
    let mut active_tab_id: usize = first_id;
    let mut pending_update: Option<StagedUpdate> = None;
    let mut status_msg = {
        let id_guard = identity.lock().unwrap();
        format!(
            "Identity {} | v{} | 0 traces saved",
            &id_guard.salt[..8],
            APP_VERSION
        )
    };

    // Background update worker: checks on launch and every 30 minutes automatically
    let proxy_upd = proxy.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(2500));
        loop {
            if let Some(info) = check_for_remote_update() {
                let _ = proxy_upd.send_event(UserEvent::StatusText(format!(
                    "Downloading update v{}...",
                    info.remote_version
                )));
                if let Ok(staging_path) = stage_remote_update(&info) {
                    let _ = proxy_upd.send_event(UserEvent::UpdateReady(StagedUpdate {
                        info,
                        staging_path,
                    }));
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(1800));
        }
    });

    let sync_chrome = |chrome: &WebView,
                       tabs: &[BrowserTab],
                       active_id: usize,
                       startpage_uri: &str,
                       status: &str,
                       pending: &Option<StagedUpdate>| {
        let active_url = tabs
            .iter()
            .find(|t| t.id == active_id)
            .map(|t| {
                if t.url == startpage_uri || t.url.ends_with("/startpage/index.html") {
                    String::new()
                } else {
                    t.url.clone()
                }
            })
            .unwrap_or_default();

        let tab_json: Vec<serde_json::Value> = tabs
            .iter()
            .map(|t| json!({ "id": t.id, "title": t.title }))
            .collect();

        let state = json!({
            "active_id": active_id,
            "active_url": active_url,
            "status": status,
            "update_version": pending.as_ref().map(|p| p.info.remote_version.clone()),
            "tabs": tab_json,
        });
        let _ = chrome.evaluate_script(&format!("if (window.__updateChrome) window.__updateChrome({});", state));
    };

    sync_chrome(
        &chrome_wv,
        &tabs,
        active_tab_id,
        &sandbox.startpage_uri,
        &status_msg,
        &pending_update,
    );

    let sandbox_exit = Arc::clone(&sandbox);
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                let _ = chrome_wv.set_bounds(chrome_bounds(&window));
                let cb = content_bounds(&window);
                for tab in &tabs {
                    let _ = tab.webview.set_bounds(cb);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                for tab in &tabs {
                    let _ = tab.webview.clear_all_browsing_data();
                }
                tabs.clear();
                sandbox_exit.cleanup();
                if let Some(upd) = pending_update.take() {
                    execute_updater_script(&upd.staging_path, false);
                }
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(user_ev) => match user_ev {
                UserEvent::TabTitle(tid, new_title) => {
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tid) {
                        t.title = if new_title.is_empty() {
                            "New Tab".into()
                        } else {
                            new_title
                        };
                    }
                    sync_chrome(
                        &chrome_wv,
                        &tabs,
                        active_tab_id,
                        &sandbox.startpage_uri,
                        &status_msg,
                        &pending_update,
                    );
                }
                UserEvent::TabUrl(tid, new_url) => {
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tid) {
                        t.url = new_url;
                    }
                    sync_chrome(
                        &chrome_wv,
                        &tabs,
                        active_tab_id,
                        &sandbox.startpage_uri,
                        &status_msg,
                        &pending_update,
                    );
                }
                UserEvent::OpenNewTabUrl(target_url) => {
                    let tid = next_tab_id;
                    next_tab_id += 1;
                    let wv = {
                        let id_guard = identity.lock().unwrap();
                        build_tab_webview(
                            &window,
                            tid,
                            &target_url,
                            &id_guard,
                            &ext_dirs,
                            proxy.clone(),
                        )
                    };
                    for t in &tabs {
                        let _ = t.webview.set_visible(false);
                    }
                    let _ = wv.set_visible(true);
                    tabs.push(BrowserTab {
                        id: tid,
                        title: "Loading...".into(),
                        url: target_url,
                        webview: wv,
                    });
                    active_tab_id = tid;
                    sync_chrome(
                        &chrome_wv,
                        &tabs,
                        active_tab_id,
                        &sandbox.startpage_uri,
                        &status_msg,
                        &pending_update,
                    );
                }
                UserEvent::StatusText(txt) => {
                    status_msg = txt;
                    sync_chrome(
                        &chrome_wv,
                        &tabs,
                        active_tab_id,
                        &sandbox.startpage_uri,
                        &status_msg,
                        &pending_update,
                    );
                }
                UserEvent::UpdateReady(upd) => {
                    status_msg = format!(
                        "Update v{} ready! Click 'Install' or close to auto-apply.",
                        upd.info.remote_version
                    );
                    pending_update = Some(upd);
                    sync_chrome(
                        &chrome_wv,
                        &tabs,
                        active_tab_id,
                        &sandbox.startpage_uri,
                        &status_msg,
                        &pending_update,
                    );
                }
                UserEvent::ExtensionsReloaded(new_exts, msg) => {
                    ext_dirs = new_exts;
                    status_msg = msg;
                    let ext_js = collect_extension_scripts(&ext_dirs);
                    for tab in &tabs {
                        for code in &ext_js {
                            let _ = tab.webview.evaluate_script(code);
                        }
                    }
                    if let Some(active) = tabs.iter().find(|t| t.id == active_tab_id) {
                        let _ = active.webview.reload();
                    }
                    sync_chrome(
                        &chrome_wv,
                        &tabs,
                        active_tab_id,
                        &sandbox.startpage_uri,
                        &status_msg,
                        &pending_update,
                    );
                }
                UserEvent::CheckUpdateEmpty => {
                    status_msg = format!("Bypass Browser v{} is up to date.", APP_VERSION);
                    sync_chrome(
                        &chrome_wv,
                        &tabs,
                        active_tab_id,
                        &sandbox.startpage_uri,
                        &status_msg,
                        &pending_update,
                    );
                }
                UserEvent::ChromeIpc(raw) => {
                    let Ok(cmd) = serde_json::from_str::<IpcCmd>(&raw) else {
                        return;
                    };
                    match cmd.action.as_str() {
                        "navigate" => {
                            let target = parse_input_to_uri(&cmd.value, &sandbox.startpage_uri);
                            if let Some(t) = tabs.iter_mut().find(|t| t.id == active_tab_id) {
                                t.url = target.clone();
                                let _ = t.webview.load_url(&target);
                            }
                        }
                        "back" => {
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.go_back();
                            }
                        }
                        "forward" => {
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.go_forward();
                            }
                        }
                        "reload" => {
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.reload();
                            }
                        }
                        "home" => {
                            if let Some(t) = tabs.iter_mut().find(|t| t.id == active_tab_id) {
                                t.url = sandbox.startpage_uri.clone();
                                let _ = t.webview.load_url(&sandbox.startpage_uri);
                            }
                        }
                        "new_tab" => {
                            let _ = proxy.send_event(UserEvent::OpenNewTabUrl(
                                sandbox.startpage_uri.clone(),
                            ));
                        }
                        "switch_tab" => {
                            if tabs.iter().any(|t| t.id == cmd.tab_id) {
                                active_tab_id = cmd.tab_id;
                                for t in &tabs {
                                    let _ = t.webview.set_visible(t.id == active_tab_id);
                                }
                                sync_chrome(
                                    &chrome_wv,
                                    &tabs,
                                    active_tab_id,
                                    &sandbox.startpage_uri,
                                    &status_msg,
                                    &pending_update,
                                );
                            }
                        }
                        "close_tab" | "close_active_tab" => {
                            let target_id = if cmd.action == "close_active_tab" {
                                active_tab_id
                            } else {
                                cmd.tab_id
                            };
                            if tabs.len() <= 1 {
                                if let Some(t) = tabs.first_mut() {
                                    let _ = t.webview.clear_all_browsing_data();
                                    t.url = sandbox.startpage_uri.clone();
                                    t.title = "Start".into();
                                    let _ = t.webview.load_url(&sandbox.startpage_uri);
                                }
                            } else if let Some(pos) = tabs.iter().position(|t| t.id == target_id) {
                                let removed = tabs.remove(pos);
                                let _ = removed.webview.clear_all_browsing_data();
                                drop(removed);
                                if active_tab_id == target_id {
                                    let next_pos = pos.min(tabs.len() - 1);
                                    active_tab_id = tabs[next_pos].id;
                                    for t in &tabs {
                                        let _ = t.webview.set_visible(t.id == active_tab_id);
                                    }
                                }
                            }
                            sync_chrome(
                                &chrome_wv,
                                &tabs,
                                active_tab_id,
                                &sandbox.startpage_uri,
                                &status_msg,
                                &pending_update,
                            );
                        }
                        "reset" => {
                            let new_id = generate_session_identity();
                            {
                                *identity.lock().unwrap() = new_id.clone();
                            }
                            let new_stealth = build_stealth_script(&new_id);
                            for t in &mut tabs {
                                let _ = t.webview.clear_all_browsing_data();
                                let _ = t.webview.evaluate_script(&new_stealth);
                                if t.id == active_tab_id {
                                    t.url = sandbox.startpage_uri.clone();
                                    let _ = t.webview.load_url(&sandbox.startpage_uri);
                                }
                            }
                            status_msg = format!(
                                "Fresh Identity {} | Slate wiped!",
                                &new_id.salt[..8]
                            );
                            sync_chrome(
                                &chrome_wv,
                                &tabs,
                                active_tab_id,
                                &sandbox.startpage_uri,
                                &status_msg,
                                &pending_update,
                            );
                        }
                        "install_ext" => {
                            let ext_dir_clone = sandbox.extensions_dir.clone();
                            let p = proxy.clone();
                            std::thread::spawn(move || {
                                prompt_and_install_extension(&ext_dir_clone, p);
                            });
                        }
                        "apply_update" => {
                            if let Some(upd) = pending_update.take() {
                                for tab in &tabs {
                                    let _ = tab.webview.clear_all_browsing_data();
                                }
                                tabs.clear();
                                sandbox_exit.cleanup();
                                execute_updater_script(&upd.staging_path, true);
                                *control_flow = ControlFlow::Exit;
                            }
                        }
                        "check_update" => {
                            let msg = format!(
                                "{} v{}\nCreated by: {} ({})\nLicense: {}\n\nExtensions folder:\n{}\n\nChecking GitHub for updates...",
                                APP_NAME,
                                APP_VERSION,
                                APP_AUTHOR,
                                APP_EMAIL,
                                APP_LICENSE,
                                sandbox.extensions_dir.display()
                            );
                            std::thread::spawn(move || {
                                show_native_info("About Bypass Browser", &msg);
                            });
                            if pending_update.is_none() {
                                status_msg = "Checking GitHub for updates...".into();
                                sync_chrome(
                                    &chrome_wv,
                                    &tabs,
                                    active_tab_id,
                                    &sandbox.startpage_uri,
                                    &status_msg,
                                    &pending_update,
                                );
                                let p = proxy.clone();
                                std::thread::spawn(move || {
                                    if let Some(info) = check_for_remote_update() {
                                        if let Ok(staging_path) = stage_remote_update(&info) {
                                            let _ = p.send_event(UserEvent::UpdateReady(
                                                StagedUpdate { info, staging_path },
                                            ));
                                            return;
                                        }
                                    }
                                    let _ = p.send_event(UserEvent::CheckUpdateEmpty);
                                });
                            }
                        }
                        _ => {}
                    }
                }
            },
            _ => {}
        }
    });
}
