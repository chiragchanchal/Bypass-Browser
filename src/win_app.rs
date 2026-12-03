// =============================================================================
// Bypass Browser — Windows Native Win32 + WebView2 COM Implementation
// =============================================================================
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT License)
// Repository: https://github.com/chiragchanchal/Bypass-Browser
// =============================================================================

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2BrowserExtension,
    ICoreWebView2Controller, ICoreWebView2Environment, ICoreWebView2Environment10,
    ICoreWebView2Profile2, ICoreWebView2Profile7, ICoreWebView2Settings4,
    ICoreWebView2_13, ICoreWebView2_2,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    BrowserExtensionEnableCompletedHandler, ClearBrowsingDataCompletedHandler,
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DocumentTitleChangedEventHandler,
    ExecuteScriptCompletedHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    ProfileAddBrowserExtensionCompletedHandler, SourceChangedEventHandler,
};
use windows::core::{w, Interface, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_CONTROL, VK_DELETE, VK_F5, VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT,
    VK_SHIFT,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, ShellExecuteW, FOS_FILEMUSTEXIST, FOS_PICKFOLDERS,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::privacy::{
    build_stealth_script, discover_local_extensions, generate_session_identity,
    parse_input_to_uri, unpack_extension_file, SessionIdentity, SessionSandbox, APP_AUTHOR,
    APP_EMAIL, APP_LICENSE, APP_NAME, APP_VERSION, REPO_URL,
};
use crate::updater::{
    check_for_remote_update, execute_updater_script, stage_remote_update, UpdateInfo,
};

// Control IDs
const ID_BACK: i32 = 101;
const ID_FORWARD: i32 = 102;
const ID_RELOAD: i32 = 103;
const ID_HOME: i32 = 104;
const ID_URL_BOX: i32 = 105;
const ID_NEW_TAB: i32 = 106;
const ID_CLOSE_TAB: i32 = 107;
const ID_EXTENSIONS: i32 = 108;
const ID_RESET: i32 = 109;
const ID_ABOUT: i32 = 110;
const ID_BADGE: i32 = 111;
const ID_STATUS_LEFT: i32 = 112;
const ID_STATUS_RIGHT: i32 = 113;

// Popup menu items
const MENU_EXT_UNPACKED: usize = 2001;
const MENU_EXT_PACKAGE: usize = 2002;
const MENU_EXT_FOLDER: usize = 2003;
const MENU_EXT_LIST: usize = 2004;

// Custom WM_APP messages
const WM_APP_UPDATE_READY: u32 = WM_APP + 1;
const WM_APP_MANUAL_UPDATE_RESULT: u32 = WM_APP + 2;
const WM_APP_SET_STATUS: u32 = WM_APP + 3;

const TOOLBAR_H: i32 = 46;
const TABBAR_H: i32 = 30;
const STATUSBAR_H: i32 = 24;

// Win32 Static control style flags
const SS_LEFT_STYLE: u32 = 0x0000;
const SS_CENTER_STYLE: u32 = 0x0001;
const SS_RIGHT_STYLE: u32 = 0x0002;
const SS_NOTIFY_STYLE: u32 = 0x0100;
const SS_CENTERIMAGE_STYLE: u32 = 0x0200;

// Dark Palette COLORREF (0x00BBGGRR)
const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

const COL_BG_ROOT: COLORREF = rgb(18, 20, 26); // #12141a
const COL_BG_TOOLBAR: COLORREF = rgb(26, 29, 38); // #1a1d26
const COL_BG_BTN: COLORREF = rgb(37, 41, 54); // #252936
const COL_BG_BTN_EXT: COLORREF = rgb(39, 45, 61); // #272d3d
const COL_BG_BTN_RESET: COLORREF = rgb(45, 51, 69); // #2d3345
const COL_BG_BADGE: COLORREF = rgb(20, 43, 36); // #142b24
const COL_BG_INPUT: COLORREF = rgb(15, 17, 23); // #0f1117
const COL_BORDER: COLORREF = rgb(46, 52, 68); // #2e3444
const COL_TEXT: COLORREF = rgb(243, 244, 246); // #f3f4f6
const COL_TEXT_MUTED: COLORREF = rgb(156, 163, 175); // #9ca3af
const COL_BLUE: COLORREF = rgb(96, 165, 250); // #60a5fa
const COL_GREEN: COLORREF = rgb(16, 185, 129); // #10b981
const COL_TAB_INACTIVE: COLORREF = rgb(26, 29, 38); // #1a1d26
const COL_TAB_ACTIVE: COLORREF = rgb(18, 20, 26); // #12141a

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn get_window_text_string(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

fn set_window_text_str(hwnd: HWND, text: &str) {
    let w = to_wide(text);
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
    }
}

struct TabItem {
    id: usize,
    title: String,
    current_url: String,
    pending_url: String,
    can_go_back: bool,
    can_go_forward: bool,
    controller: Option<ICoreWebView2Controller>,
    core: Option<ICoreWebView2>,
    stealth_script_id: Option<String>,
}

struct ThemeResources {
    br_root: HBRUSH,
    br_toolbar: HBRUSH,
    br_input: HBRUSH,
    br_badge: HBRUSH,
    font_ui: HFONT,
    font_bold: HFONT,
    font_small: HFONT,
    font_url: HFONT,
}

impl ThemeResources {
    fn new() -> Self {
        unsafe {
            let create_font = |height: i32, weight: i32| -> HFONT {
                CreateFontW(
                    height,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    (DEFAULT_PITCH.0 as u32) | (FF_DONTCARE.0 as u32),
                    w!("Segoe UI"),
                )
            };
            Self {
                br_root: CreateSolidBrush(COL_BG_ROOT),
                br_toolbar: CreateSolidBrush(COL_BG_TOOLBAR),
                br_input: CreateSolidBrush(COL_BG_INPUT),
                br_badge: CreateSolidBrush(COL_BG_BADGE),
                font_ui: create_font(-14, FW_NORMAL.0 as i32),
                font_bold: create_font(-13, FW_SEMIBOLD.0 as i32),
                font_small: create_font(-12, FW_NORMAL.0 as i32),
                font_url: create_font(-15, FW_NORMAL.0 as i32),
            }
        }
    }
}

impl Drop for ThemeResources {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.br_root.into());
            let _ = DeleteObject(self.br_toolbar.into());
            let _ = DeleteObject(self.br_input.into());
            let _ = DeleteObject(self.br_badge.into());
            let _ = DeleteObject(self.font_ui.into());
            let _ = DeleteObject(self.font_bold.into());
            let _ = DeleteObject(self.font_small.into());
            let _ = DeleteObject(self.font_url.into());
        }
    }
}

struct StagedUpdatePayload {
    info: UpdateInfo,
    staging_path: PathBuf,
}

struct AppState {
    hwnd: HWND,
    tabbar_hwnd: HWND,
    btn_back: HWND,
    btn_forward: HWND,
    btn_reload: HWND,
    btn_home: HWND,
    url_box: HWND,
    btn_new_tab: HWND,
    btn_close_tab: HWND,
    btn_extensions: HWND,
    btn_reset: HWND,
    btn_about: HWND,
    lbl_badge: HWND,
    status_left: HWND,
    status_right: HWND,
    orig_url_proc: isize,
    theme: ThemeResources,

    sandbox: SessionSandbox,
    identity: SessionIdentity,
    loaded_extensions: Vec<PathBuf>,
    env: Option<ICoreWebView2Environment>,
    tabs: Vec<TabItem>,
    tab_rects: Vec<RECT>,
    active_tab_id: usize,
    next_tab_id: usize,
    pending_update: Option<StagedUpdatePayload>,
    self_rc: Option<Rc<RefCell<AppState>>>,
}

thread_local! {
    static STATE_MAP: RefCell<HashMap<isize, Rc<RefCell<AppState>>>> = RefCell::new(HashMap::new());
}

fn register_state(hwnd: HWND, state: Rc<RefCell<AppState>>) {
    STATE_MAP.with(|m| {
        m.borrow_mut().insert(hwnd.0 as isize, state);
    });
}

fn get_state(hwnd: HWND) -> Option<Rc<RefCell<AppState>>> {
    STATE_MAP.with(|m| m.borrow().get(&(hwnd.0 as isize)).cloned())
}

fn unregister_state(hwnd: HWND) {
    STATE_MAP.with(|m| {
        m.borrow_mut().remove(&(hwnd.0 as isize));
    });
}

pub fn run() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_WIN95_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        let h_inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();

        // Register main window class
        let class_name = w!("BypassBrowserMainWnd");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: h_inst,
            hIcon: LoadIconW(Some(h_inst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: CreateSolidBrush(COL_BG_ROOT),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        // Register custom dark TabBar class
        let tab_class = w!("BypassBrowserTabBar");
        let twc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(tabbar_wnd_proc),
            hInstance: h_inst,
            hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
            hbrBackground: CreateSolidBrush(COL_BG_TOOLBAR),
            lpszClassName: tab_class,
            ..Default::default()
        };
        RegisterClassExW(&twc);

        let title = format!(
            "{} — Anti-Fingerprint & Zero Footprint | by {}",
            APP_NAME, APP_AUTHOR
        );
        let title_w = to_wide(&title);

        // Center initial 1240x820 window on primary monitor
        let scr_w = GetSystemMetrics(SM_CXSCREEN);
        let scr_h = GetSystemMetrics(SM_CYSCREEN);
        let win_w = 1240;
        let win_h = 820;
        let x = ((scr_w - win_w) / 2).max(0);
        let y = ((scr_h - win_h) / 2).max(0);

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            PCWSTR(title_w.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            win_w,
            win_h,
            None,
            None,
            Some(h_inst),
            None,
        )
        .expect("Failed to create main window");

        // Enable Windows 10/11 Dark Titlebar
        let dark: BOOL = BOOL::from(true);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const BOOL) as *const c_void,
            std::mem::size_of::<BOOL>() as u32,
        );

        let sandbox = SessionSandbox::initialize();
        let loaded_extensions = discover_local_extensions(&sandbox.extensions_dir);
        let identity = generate_session_identity();
        let theme = ThemeResources::new();

        let state = Rc::new(RefCell::new(AppState {
            hwnd,
            tabbar_hwnd: HWND::default(),
            btn_back: HWND::default(),
            btn_forward: HWND::default(),
            btn_reload: HWND::default(),
            btn_home: HWND::default(),
            url_box: HWND::default(),
            btn_new_tab: HWND::default(),
            btn_close_tab: HWND::default(),
            btn_extensions: HWND::default(),
            btn_reset: HWND::default(),
            btn_about: HWND::default(),
            lbl_badge: HWND::default(),
            status_left: HWND::default(),
            status_right: HWND::default(),
            orig_url_proc: 0,
            theme,
            sandbox,
            identity,
            loaded_extensions,
            env: None,
            tabs: Vec::new(),
            tab_rects: Vec::new(),
            active_tab_id: 0,
            next_tab_id: 1,
            pending_update: None,
            self_rc: None,
        }));
        state.borrow_mut().self_rc = Some(Rc::clone(&state));
        register_state(hwnd, Rc::clone(&state));

        create_controls(hwnd, h_inst, &state);
        layout_controls(hwnd, &state);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);

        // Initialize WebView2 environment cleanly
        init_webview_environment(Rc::clone(&state));

        // Background GitHub update worker (initial check + 30-min periodic poll)
        let hwnd_raw = hwnd.0 as isize;
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            loop {
                if let Some(info) = check_for_remote_update() {
                    let status_txt = format!(
                        "New update v{} found! Downloading in background...",
                        info.remote_version
                    );
                    let ptr = Box::into_raw(Box::new(status_txt)) as isize;
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut c_void)),
                        WM_APP_SET_STATUS,
                        WPARAM(0),
                        LPARAM(ptr),
                    );

                    if let Ok(staging_path) = stage_remote_update(&info) {
                        let payload = Box::new(StagedUpdatePayload { info, staging_path });
                        let p = Box::into_raw(payload) as isize;
                        let _ = PostMessageW(
                            Some(HWND(hwnd_raw as *mut c_void)),
                            WM_APP_UPDATE_READY,
                            WPARAM(0),
                            LPARAM(p),
                        );
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(1800));
            }
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            if handle_global_shortcut(&msg, &state) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Cleanup session sandbox
        {
            state.borrow().sandbox.cleanup();
        }
        unregister_state(hwnd);
        CoUninitialize();
    }
}

unsafe fn make_owner_btn(
    parent: HWND,
    h_inst: HINSTANCE,
    id: i32,
    text: &str,
    font: HFONT,
) -> HWND {
    let tw = to_wide(text);
    let btn = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("BUTTON"),
        PCWSTR(tw.as_ptr()),
        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(BS_OWNERDRAW as u32),
        0,
        0,
        32,
        30,
        Some(parent),
        Some(HMENU(id as isize as *mut c_void)),
        Some(h_inst),
        None,
    )
    .unwrap_or_default();
    SendMessageW(btn, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
    btn
}

unsafe fn create_controls(hwnd: HWND, h_inst: HINSTANCE, state_rc: &Rc<RefCell<AppState>>) {
    let font_ui = state_rc.borrow().theme.font_ui;
    let font_bold = state_rc.borrow().theme.font_bold;
    let font_small = state_rc.borrow().theme.font_small;
    let font_url = state_rc.borrow().theme.font_url;

    let btn_back = make_owner_btn(hwnd, h_inst, ID_BACK, "◀", font_bold);
    let btn_forward = make_owner_btn(hwnd, h_inst, ID_FORWARD, "▶", font_bold);
    let btn_reload = make_owner_btn(hwnd, h_inst, ID_RELOAD, "↻", font_bold);
    let btn_home = make_owner_btn(hwnd, h_inst, ID_HOME, "🏠", font_ui);

    let url_box = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        w!("EDIT"),
        w!(""),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32 | ES_LEFT as u32),
        160,
        9,
        400,
        28,
        Some(hwnd),
        Some(HMENU(ID_URL_BOX as isize as *mut c_void)),
        Some(h_inst),
        None,
    )
    .unwrap_or_default();
    SendMessageW(url_box, WM_SETFONT, Some(WPARAM(font_url.0 as usize)), Some(LPARAM(1)));
    SendMessageW(
        url_box,
        EM_SETCUEBANNER,
        Some(WPARAM(1)),
        Some(LPARAM(w!("Search or enter URL (zero traces left on disk)...").as_ptr() as isize)),
    );

    // Store parent HWND in GWLP_USERDATA of edit control & subclass
    SetWindowLongPtrW(url_box, GWLP_USERDATA, hwnd.0 as isize);
    let orig_url_proc = SetWindowLongPtrW(url_box, GWLP_WNDPROC, url_edit_proc as *const () as isize);

    let btn_new_tab = make_owner_btn(hwnd, h_inst, ID_NEW_TAB, "➕", font_ui);
    let btn_close_tab = make_owner_btn(hwnd, h_inst, ID_CLOSE_TAB, "✕", font_bold);
    let btn_extensions = make_owner_btn(hwnd, h_inst, ID_EXTENSIONS, "🧩", font_ui);
    let btn_reset = make_owner_btn(hwnd, h_inst, ID_RESET, "🧹 Fresh Reset", font_bold);
    let btn_about = make_owner_btn(hwnd, h_inst, ID_ABOUT, "ℹ", font_bold);

    let badge_w = to_wide("🔒 Bypass Mode");
    let lbl_badge = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("STATIC"),
        PCWSTR(badge_w.as_ptr()),
        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SS_CENTER_STYLE | SS_CENTERIMAGE_STYLE),
        0,
        0,
        108,
        30,
        Some(hwnd),
        Some(HMENU(ID_BADGE as isize as *mut c_void)),
        Some(h_inst),
        None,
    )
    .unwrap_or_default();
    SendMessageW(lbl_badge, WM_SETFONT, Some(WPARAM(font_bold.0 as usize)), Some(LPARAM(1)));

    // Custom dark TabStrip child window
    let tabbar_hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("BypassBrowserTabBar"),
        w!(""),
        WS_CHILD | WS_VISIBLE,
        0,
        TOOLBAR_H,
        1000,
        TABBAR_H,
        Some(hwnd),
        None,
        Some(h_inst),
        None,
    )
    .unwrap_or_default();
    register_state(tabbar_hwnd, Rc::clone(state_rc));

    let status_init = format!(
        "🔒 Bypass Identity Active ({}...) | 0 traces saved",
        &state_rc.borrow().identity.salt[..8]
    );
    let sleft_w = to_wide(&status_init);
    let status_left = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("STATIC"),
        PCWSTR(sleft_w.as_ptr()),
        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SS_LEFT_STYLE | SS_CENTERIMAGE_STYLE | SS_NOTIFY_STYLE),
        0,
        0,
        400,
        STATUSBAR_H,
        Some(hwnd),
        Some(HMENU(ID_STATUS_LEFT as isize as *mut c_void)),
        Some(h_inst),
        None,
    )
    .unwrap_or_default();
    SendMessageW(status_left, WM_SETFONT, Some(WPARAM(font_small.0 as usize)), Some(LPARAM(1)));

    let sright_txt = format!("{} v{} | Created by {} (MIT)", APP_NAME, APP_VERSION, APP_AUTHOR);
    let sright_w = to_wide(&sright_txt);
    let status_right = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("STATIC"),
        PCWSTR(sright_w.as_ptr()),
        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SS_RIGHT_STYLE | SS_CENTERIMAGE_STYLE),
        0,
        0,
        320,
        STATUSBAR_H,
        Some(hwnd),
        Some(HMENU(ID_STATUS_RIGHT as isize as *mut c_void)),
        Some(h_inst),
        None,
    )
    .unwrap_or_default();
    SendMessageW(status_right, WM_SETFONT, Some(WPARAM(font_small.0 as usize)), Some(LPARAM(1)));

    let mut st = state_rc.borrow_mut();
    st.tabbar_hwnd = tabbar_hwnd;
    st.btn_back = btn_back;
    st.btn_forward = btn_forward;
    st.btn_reload = btn_reload;
    st.btn_home = btn_home;
    st.url_box = url_box;
    st.btn_new_tab = btn_new_tab;
    st.btn_close_tab = btn_close_tab;
    st.btn_extensions = btn_extensions;
    st.btn_reset = btn_reset;
    st.btn_about = btn_about;
    st.lbl_badge = lbl_badge;
    st.status_left = status_left;
    st.status_right = status_right;
    st.orig_url_proc = orig_url_proc;
}

unsafe fn layout_controls(hwnd: HWND, state_rc: &Rc<RefCell<AppState>>) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() {
        return;
    }
    let w = (rc.right - rc.left).max(400);
    let h = (rc.bottom - rc.top).max(300);

    let st = state_rc.borrow();

    // Left toolbar buttons
    let _ = MoveWindow(st.btn_back, 8, 8, 34, 30, true);
    let _ = MoveWindow(st.btn_forward, 46, 8, 34, 30, true);
    let _ = MoveWindow(st.btn_reload, 84, 8, 34, 30, true);
    let _ = MoveWindow(st.btn_home, 122, 8, 34, 30, true);

    // Right toolbar controls
    let badge_x = w - 116;
    let about_x = badge_x - 36;
    let reset_x = about_x - 124;
    let ext_x = reset_x - 42;
    let close_x = ext_x - 40;
    let new_x = close_x - 40;

    let _ = MoveWindow(st.lbl_badge, badge_x, 8, 108, 30, true);
    let _ = MoveWindow(st.btn_about, about_x, 8, 30, 30, true);
    let _ = MoveWindow(st.btn_reset, reset_x, 8, 118, 30, true);
    let _ = MoveWindow(st.btn_extensions, ext_x, 8, 36, 30, true);
    let _ = MoveWindow(st.btn_close_tab, close_x, 8, 34, 30, true);
    let _ = MoveWindow(st.btn_new_tab, new_x, 8, 34, 30, true);

    let url_left = 164;
    let url_right = new_x - 10;
    let url_w = (url_right - url_left).max(80);
    let _ = MoveWindow(st.url_box, url_left, 9, url_w, 28, true);

    // Tab bar
    let _ = MoveWindow(st.tabbar_hwnd, 0, TOOLBAR_H, w, TABBAR_H, true);

    // Bottom status bar
    let sb_y = h - STATUSBAR_H;
    let right_w = 310;
    let left_w = (w - right_w - 20).max(100);
    let _ = MoveWindow(st.status_left, 10, sb_y, left_w, STATUSBAR_H, true);
    let _ = MoveWindow(st.status_right, w - right_w - 10, sb_y, right_w, STATUSBAR_H, true);

    // WebView bounds (between tabbar and statusbar)
    let wv_rect = RECT {
        left: 0,
        top: TOOLBAR_H + TABBAR_H,
        right: w,
        bottom: sb_y,
    };
    for tab in &st.tabs {
        if let Some(ctrl) = &tab.controller {
            let _ = ctrl.SetBounds(wv_rect);
        }
    }
    let _ = InvalidateRect(Some(st.tabbar_hwnd), None, true);
}

unsafe fn init_webview_environment(state_rc: Rc<RefCell<AppState>>) {
    let (user_data, args) = {
        let st = state_rc.borrow();
        let mut browser_args = String::from(
            "--disable-features=ElasticOverscroll --disable-sync --no-first-run --no-default-browser-check --allow-file-access-from-files --enable-features=msEdgeExtensionAPI",
        );
        if !st.loaded_extensions.is_empty() {
            let joined: Vec<String> = st
                .loaded_extensions
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            browser_args.push_str(&format!(" --load-extension=\"{}\"", joined.join(",")));
        }
        (st.sandbox.session_dir.clone(), browser_args)
    };

    let options = CoreWebView2EnvironmentOptions::default();
    options.set_additional_browser_arguments(args);
    options.set_are_browser_extensions_enabled(true);

    let ud_w = to_wide(&user_data.to_string_lossy());
    let state_cb = Rc::clone(&state_rc);

    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |err, env_opt| {
            if err.is_err() || env_opt.is_none() {
                let st = state_cb.borrow();
                let res = MessageBoxW(
                    Some(st.hwnd),
                    w!("Microsoft Edge WebView2 Runtime is required to run Bypass Browser.\n\nWould you like to open Microsoft's download page now?"),
                    w!("Bypass Browser — WebView2 Runtime Required"),
                    MB_YESNO | MB_ICONWARNING,
                );
                if res == IDYES {
                    let _ = ShellExecuteW(
                        Some(st.hwnd),
                        w!("open"),
                        w!("https://go.microsoft.com/fwlink/p/?LinkId=2124703"),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    );
                }
                return Ok(());
            }

            let env = env_opt.unwrap();
            {
                state_cb.borrow_mut().env = Some(env.clone());
            }
            let start_uri = state_cb.borrow().sandbox.startpage_uri.clone();
            add_tab(&state_cb, &start_uri, "Start");
            Ok(())
        },
    ));

    let opt_iface: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2EnvironmentOptions =
        options.into();
    let res = CreateCoreWebView2EnvironmentWithOptions(
        PCWSTR::null(),
        PCWSTR(ud_w.as_ptr()),
        &opt_iface,
        &handler,
    );

    if res.is_err() {
        let st = state_rc.borrow();
        let choice = MessageBoxW(
            Some(st.hwnd),
            w!("Microsoft Edge WebView2 Runtime is missing or failed to initialize.\n\nWould you like to open Microsoft's official WebView2 download page?"),
            w!("Bypass Browser — WebView2 Error"),
            MB_YESNO | MB_ICONWARNING,
        );
        if choice == IDYES {
            let _ = ShellExecuteW(
                Some(st.hwnd),
                w!("open"),
                w!("https://go.microsoft.com/fwlink/p/?LinkId=2124703"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

unsafe fn add_tab(state_rc: &Rc<RefCell<AppState>>, url: &str, title: &str) {
    let (env_opt, hwnd, tab_id) = {
        let mut st = state_rc.borrow_mut();
        let tab_id = st.next_tab_id;
        st.next_tab_id += 1;

        for t in &st.tabs {
            if let Some(ctrl) = &t.controller {
                let _ = ctrl.SetIsVisible(false);
            }
        }

        st.tabs.push(TabItem {
            id: tab_id,
            title: title.to_string(),
            current_url: url.to_string(),
            pending_url: url.to_string(),
            can_go_back: false,
            can_go_forward: false,
            controller: None,
            core: None,
            stealth_script_id: None,
        });
        st.active_tab_id = tab_id;
        let _ = InvalidateRect(Some(st.tabbar_hwnd), None, true);
        (st.env.clone(), st.hwnd, tab_id)
    };

    let Some(env) = env_opt else {
        return;
    };

    let state_cb = Rc::clone(state_rc);
    let ctrl_handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |err, ctrl_opt| {
            if err.is_err() || ctrl_opt.is_none() {
                return Ok(());
            }
            let ctrl = ctrl_opt.unwrap();
            on_controller_ready(&state_cb, tab_id, ctrl);
            Ok(())
        },
    ));

    if let Ok(env10) = env.cast::<ICoreWebView2Environment10>() {
        if let Ok(ctrl_opts) = env10.CreateCoreWebView2ControllerOptions() {
            let _ = ctrl_opts.SetIsInPrivateModeEnabled(true);
            let _ = env10.CreateCoreWebView2ControllerWithOptions(hwnd, &ctrl_opts, &ctrl_handler);
            return;
        }
    }
    let _ = env.CreateCoreWebView2Controller(hwnd, &ctrl_handler);
}

unsafe fn on_controller_ready(
    state_rc: &Rc<RefCell<AppState>>,
    tab_id: usize,
    ctrl: ICoreWebView2Controller,
) {
    let Ok(core) = ctrl.CoreWebView2() else {
        return;
    };

    // Configure hardened browser settings
    if let Ok(settings) = core.Settings() {
        let _ = settings.SetAreHostObjectsAllowed(false);
        let _ = settings.SetIsWebMessageEnabled(false);
        let _ = settings.SetAreDevToolsEnabled(true);
        if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
            let _ = s4.SetIsPasswordAutosaveEnabled(false);
            let _ = s4.SetIsGeneralAutofillEnabled(false);
        }
    }

    // Set dark background color before rendering
    if let Ok(ctrl2) = ctrl.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller2>() {
        let bg = webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_COLOR {
            A: 255,
            R: 15,
            G: 17,
            B: 23,
        };
        let _ = ctrl2.SetDefaultBackgroundColor(bg);
    }

    // Inject Anti-Fingerprinting Stealth Script before any page scripts run
    let stealth_js = {
        let st = state_rc.borrow();
        build_stealth_script(&st.identity)
    };
    let stealth_w = to_wide(&stealth_js);
    let state_sc = Rc::clone(state_rc);
    let sc_handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
        move |err, id_str| {
            if err.is_ok() {
                if let Some(tab) = state_sc.borrow_mut().tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.stealth_script_id = Some(id_str);
                }
            }
            Ok(())
        },
    ));
    let _ = core.AddScriptToExecuteOnDocumentCreated(PCWSTR(stealth_w.as_ptr()), &sc_handler);

    // Load active extensions into this profile
    let ext_list = state_rc.borrow().loaded_extensions.clone();
    if !ext_list.is_empty() {
        if let Ok(core13) = core.cast::<ICoreWebView2_13>() {
            if let Ok(profile) = core13.Profile() {
                if let Ok(profile7) = profile.cast::<ICoreWebView2Profile7>() {
                    for ext_path in ext_list {
                        let pw = to_wide(&ext_path.to_string_lossy());
                        let add_h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                            move |err, ext_opt: Option<ICoreWebView2BrowserExtension>| {
                                if err.is_ok() {
                                    if let Some(ext) = ext_opt {
                                        let en_h = BrowserExtensionEnableCompletedHandler::create(
                                            Box::new(|_| Ok(())),
                                        );
                                        let _ = ext.Enable(true, &en_h);
                                    }
                                }
                                Ok(())
                            },
                        ));
                        let _ = profile7.AddBrowserExtension(PCWSTR(pw.as_ptr()), &add_h);
                    }
                }
            }
        }
    }

    // Attach DocumentTitleChanged handler
    let state_title = Rc::clone(state_rc);
    let title_h = DocumentTitleChangedEventHandler::create(Box::new(move |sender_opt, _| {
        if let Some(sender) = sender_opt {
            let mut raw = PWSTR::null();
            if sender.DocumentTitle(&mut raw).is_ok() && !raw.is_null() {
                let doc_title = raw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(raw.0 as *const c_void));
                if !doc_title.trim().is_empty() {
                    let short: String = if doc_title.chars().count() > 18 {
                        let s: String = doc_title.chars().take(18).collect();
                        format!("{}…", s)
                    } else {
                        doc_title
                    };
                    let tabbar = {
                        let mut st = state_title.borrow_mut();
                        if let Some(tab) = st.tabs.iter_mut().find(|t| t.id == tab_id) {
                            tab.title = short;
                        }
                        st.tabbar_hwnd
                    };
                    let _ = InvalidateRect(Some(tabbar), None, true);
                }
            }
        }
        Ok(())
    }));
    let mut tok = 0i64;
    let _ = core.add_DocumentTitleChanged(&title_h, &mut tok);

    // Attach NewWindowRequested handler (target="_blank" opens inside our tabs)
    let state_nw = Rc::clone(state_rc);
    let nw_h = NewWindowRequestedEventHandler::create(Box::new(move |_, args_opt| {
        if let Some(args) = args_opt {
            let _ = args.SetHandled(true);
            let mut raw = PWSTR::null();
            if args.Uri(&mut raw).is_ok() && !raw.is_null() {
                let uri = raw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(raw.0 as *const c_void));
                if !uri.is_empty() {
                    add_tab(&state_nw, &uri, "New Tab");
                }
            }
        }
        Ok(())
    }));
    let _ = core.add_NewWindowRequested(&nw_h, &mut tok);

    // Attach NavigationStarting handler
    let state_ns = Rc::clone(state_rc);
    let ns_h = NavigationStartingEventHandler::create(Box::new(move |_, args_opt| {
        if let Some(args) = args_opt {
            let mut raw = PWSTR::null();
            if args.Uri(&mut raw).is_ok() && !raw.is_null() {
                let uri = raw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(raw.0 as *const c_void));
                let ui_info = {
                    let mut st = state_ns.borrow_mut();
                    if let Some(t) = st.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.current_url = uri.clone();
                    }
                    if st.active_tab_id == tab_id {
                        Some((st.status_left, st.url_box, st.sandbox.startpage_uri.clone()))
                    } else {
                        None
                    }
                };
                if let Some((status_left, url_box, start_uri)) = ui_info {
                    let preview: String = uri.chars().take(50).collect();
                    set_window_text_str(status_left, &format!("Connecting to {}...", preview));
                    update_url_box_handles(url_box, &start_uri, &uri);
                }
            }
        }
        Ok(())
    }));
    let _ = core.add_NavigationStarting(&ns_h, &mut tok);

    // Attach SourceChanged handler
    let state_sc2 = Rc::clone(state_rc);
    let sc2_h = SourceChangedEventHandler::create(Box::new(move |sender_opt, _| {
        if let Some(sender) = sender_opt {
            let mut raw = PWSTR::null();
            if sender.Source(&mut raw).is_ok() && !raw.is_null() {
                let uri = raw.to_string().unwrap_or_default();
                CoTaskMemFree(Some(raw.0 as *const c_void));
                let mut can_back_b = BOOL(0);
                let _ = sender.CanGoBack(&mut can_back_b);
                let can_back = can_back_b.as_bool();
                let mut can_fwd_b = BOOL(0);
                let _ = sender.CanGoForward(&mut can_fwd_b);
                let can_fwd = can_fwd_b.as_bool();
                let ui_info = {
                    let mut st = state_sc2.borrow_mut();
                    if let Some(t) = st.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.current_url = uri.clone();
                        t.can_go_back = can_back;
                        t.can_go_forward = can_fwd;
                    }
                    if st.active_tab_id == tab_id {
                        Some((
                            st.url_box,
                            st.sandbox.startpage_uri.clone(),
                            st.btn_back,
                            st.btn_forward,
                        ))
                    } else {
                        None
                    }
                };
                if let Some((url_box, start_uri, btn_back, btn_forward)) = ui_info {
                    update_url_box_handles(url_box, &start_uri, &uri);
                    let _ = InvalidateRect(Some(btn_back), None, false);
                    let _ = InvalidateRect(Some(btn_forward), None, false);
                }
            }
        }
        Ok(())
    }));
    let _ = core.add_SourceChanged(&sc2_h, &mut tok);

    // Attach NavigationCompleted handler
    let state_nc = Rc::clone(state_rc);
    let nc_h = NavigationCompletedEventHandler::create(Box::new(move |sender_opt, args_opt| {
        let mut ok_b = BOOL(1);
        if let Some(a) = args_opt.as_ref() {
            let _ = a.IsSuccess(&mut ok_b);
        }
        let is_success = ok_b.as_bool();

        let mut back_b = BOOL(0);
        let mut fwd_b = BOOL(0);
        if let Some(s) = sender_opt.as_ref() {
            let _ = s.CanGoBack(&mut back_b);
            let _ = s.CanGoForward(&mut fwd_b);
        }
        let can_back = back_b.as_bool();
        let can_fwd = fwd_b.as_bool();

        let ui_info = {
            let mut st = state_nc.borrow_mut();
            if let Some(t) = st.tabs.iter_mut().find(|t| t.id == tab_id) {
                t.can_go_back = can_back;
                t.can_go_forward = can_fwd;
            }
            if st.active_tab_id == tab_id {
                let salt_prefix = st.identity.salt[..8.min(st.identity.salt.len())].to_string();
                Some((st.status_left, st.btn_back, st.btn_forward, salt_prefix))
            } else {
                None
            }
        };
        if let Some((status_left, btn_back, btn_forward, salt_prefix)) = ui_info {
            if is_success {
                set_window_text_str(
                    status_left,
                    &format!("🔒 Bypass Identity Active ({}...) | 0 traces saved", salt_prefix),
                );
            } else {
                set_window_text_str(
                    status_left,
                    "Failed to load page. Check URL or network connection.",
                );
            }
            let _ = InvalidateRect(Some(btn_back), None, false);
            let _ = InvalidateRect(Some(btn_forward), None, false);
        }
        Ok(())
    }));
    let _ = core.add_NavigationCompleted(&nc_h, &mut tok);

    // Attach AcceleratorKeyPressed handler so shortcuts work inside WebView2 focus too
    let state_acc = Rc::clone(state_rc);
    let acc_h = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args_opt| {
        if let Some(args) = args_opt {
            let mut key = 0u32;
            let mut kind =
                webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_KEY_EVENT_KIND::default();
            let _ = args.VirtualKey(&mut key);
            let _ = args.KeyEventKind(&mut kind);
            if kind
                == webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                || kind
                    == webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
            {
                if process_shortcut_vk(key as u16, &state_acc) {
                    let _ = args.SetHandled(true);
                }
            }
        }
        Ok(())
    }));
    let _ = ctrl.add_AcceleratorKeyPressed(&acc_h, &mut tok);

    // Attach controller bounds & navigate to initial target URL
    let (target_url, is_active, hwnd) = {
        let mut st = state_rc.borrow_mut();
        let is_active = st.active_tab_id == tab_id;
        let hwnd = st.hwnd;
        let pending;
        if let Some(tab) = st.tabs.iter_mut().find(|t| t.id == tab_id) {
            pending = tab.pending_url.clone();
            tab.controller = Some(ctrl.clone());
            tab.core = Some(core.clone());
        } else {
            let _ = ctrl.Close();
            return;
        }
        (pending, is_active, hwnd)
    };

    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let wv_rect = RECT {
        left: 0,
        top: TOOLBAR_H + TABBAR_H,
        right: (rc.right - rc.left).max(400),
        bottom: (rc.bottom - rc.top - STATUSBAR_H).max(200),
    };
    let _ = ctrl.SetBounds(wv_rect);
    let _ = ctrl.SetIsVisible(is_active);

    let target_w = to_wide(&target_url);
    let _ = core.Navigate(PCWSTR(target_w.as_ptr()));
}

unsafe fn update_url_box_handles(url_box: HWND, startpage_uri: &str, url_str: &str) {
    if url_str.eq_ignore_ascii_case(startpage_uri) || url_str.contains("startpage/index.html") {
        set_window_text_str(url_box, "");
    } else {
        set_window_text_str(url_box, url_str);
    }
}

unsafe fn switch_to_tab(state_rc: &Rc<RefCell<AppState>>, target_id: usize) {
    let info = {
        let mut st = state_rc.borrow_mut();
        if st.active_tab_id == target_id {
            return;
        }
        st.active_tab_id = target_id;
        let mut active_url = String::new();
        let mut ctrls = Vec::new();
        for t in &st.tabs {
            let visible = t.id == target_id;
            if let Some(ctrl) = &t.controller {
                ctrls.push((ctrl.clone(), visible));
            }
            if visible {
                active_url = t.current_url.clone();
            }
        }
        (
            ctrls,
            st.url_box,
            st.sandbox.startpage_uri.clone(),
            active_url,
            st.tabbar_hwnd,
            st.btn_back,
            st.btn_forward,
        )
    };
    let (ctrls, url_box, start_uri, active_url, tabbar_hwnd, btn_back, btn_forward) = info;
    for (ctrl, vis) in ctrls {
        let _ = ctrl.SetIsVisible(vis);
    }
    update_url_box_handles(url_box, &start_uri, &active_url);
    let _ = InvalidateRect(Some(tabbar_hwnd), None, true);
    let _ = InvalidateRect(Some(btn_back), None, false);
    let _ = InvalidateRect(Some(btn_forward), None, false);
}

unsafe fn close_tab(state_rc: &Rc<RefCell<AppState>>, target_id: usize) {
    let single_reset = {
        let mut st = state_rc.borrow_mut();
        if st.tabs.len() <= 1 {
            let start_uri = st.sandbox.startpage_uri.clone();
            let core_opt = if let Some(tab) = st.tabs.first_mut() {
                tab.title = "Start".into();
                tab.current_url = start_uri.clone();
                tab.core.clone()
            } else {
                None
            };
            Some((
                core_opt,
                start_uri,
                st.status_left,
                st.url_box,
                st.tabbar_hwnd,
            ))
        } else {
            None
        }
    };

    if let Some((core_opt, start_uri, status_left, url_box, tabbar_hwnd)) = single_reset {
        if let Some(core) = core_opt {
            let w = to_wide(&start_uri);
            let _ = core.Navigate(PCWSTR(w.as_ptr()));
        }
        set_window_text_str(status_left, "Returned to clean start page.");
        update_url_box_handles(url_box, &start_uri, &start_uri);
        let _ = InvalidateRect(Some(tabbar_hwnd), None, true);
        return;
    }

    let remove_info = {
        let mut st = state_rc.borrow_mut();
        if let Some(pos) = st.tabs.iter().position(|t| t.id == target_id) {
            let removed = st.tabs.remove(pos);
            let mut next_ctrls = Vec::new();
            let mut next_url_opt = None;
            if st.active_tab_id == target_id {
                let next_idx = pos.min(st.tabs.len() - 1);
                let next_id = st.tabs[next_idx].id;
                st.active_tab_id = next_id;
                for t in &st.tabs {
                    let vis = t.id == next_id;
                    if let Some(ctrl) = &t.controller {
                        next_ctrls.push((ctrl.clone(), vis));
                    }
                    if vis {
                        next_url_opt = Some(t.current_url.clone());
                    }
                }
            }
            Some((
                removed.controller,
                next_ctrls,
                next_url_opt,
                st.url_box,
                st.sandbox.startpage_uri.clone(),
                st.tabbar_hwnd,
                st.btn_back,
                st.btn_forward,
            ))
        } else {
            None
        }
    };

    if let Some((
        removed_ctrl,
        next_ctrls,
        next_url_opt,
        url_box,
        start_uri,
        tabbar_hwnd,
        btn_back,
        btn_forward,
    )) = remove_info
    {
        if let Some(ctrl) = removed_ctrl {
            let _ = ctrl.Close();
        }
        for (ctrl, vis) in next_ctrls {
            let _ = ctrl.SetIsVisible(vis);
        }
        if let Some(next_url) = next_url_opt {
            update_url_box_handles(url_box, &start_uri, &next_url);
        }
        let _ = InvalidateRect(Some(tabbar_hwnd), None, true);
        let _ = InvalidateRect(Some(btn_back), None, false);
        let _ = InvalidateRect(Some(btn_forward), None, false);
    }
}

unsafe fn navigate_current(state_rc: &Rc<RefCell<AppState>>, url: &str) {
    let core_opt = {
        let st = state_rc.borrow();
        st.tabs
            .iter()
            .find(|t| t.id == st.active_tab_id)
            .and_then(|t| t.core.clone())
    };
    if let Some(core) = core_opt {
        let w = to_wide(url);
        let _ = core.Navigate(PCWSTR(w.as_ptr()));
    }
}

unsafe fn instant_fresh_reset(state_rc: &Rc<RefCell<AppState>>) {
    let new_id = generate_session_identity();
    let stealth_js = build_stealth_script(&new_id);
    let stealth_w = to_wide(&stealth_js);

    let (active_id, start_uri, tab_updates) = {
        let mut st = state_rc.borrow_mut();
        st.identity = new_id.clone();

        let mut list = Vec::new();
        for t in &st.tabs {
            if let Some(core) = &t.core {
                list.push((
                    t.id,
                    core.clone(),
                    t.stealth_script_id.clone(),
                    t.current_url.clone(),
                ));
            }
        }
        (st.active_tab_id, st.sandbox.startpage_uri.clone(), list)
    };

    for (tid, core, old_script_id, cur_url) in tab_updates {
        if let Ok(core2) = core.cast::<ICoreWebView2_2>() {
            if let Ok(cm) = core2.CookieManager() {
                let _ = cm.DeleteAllCookies();
            }
        }
        if let Ok(core13) = core.cast::<ICoreWebView2_13>() {
            if let Ok(profile) = core13.Profile() {
                if let Ok(p2) = profile.cast::<ICoreWebView2Profile2>() {
                    let h = ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
                    let _ = p2.ClearBrowsingDataAll(&h);
                }
            }
        }
        if let Some(old_id) = old_script_id {
            let ow = to_wide(&old_id);
            let _ = core.RemoveScriptToExecuteOnDocumentCreated(PCWSTR(ow.as_ptr()));
        }
        let state_sc = Rc::clone(state_rc);
        let sc_h = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
            move |err, new_sid| {
                if err.is_ok() {
                    if let Some(tab) = state_sc.borrow_mut().tabs.iter_mut().find(|t| t.id == tid) {
                        tab.stealth_script_id = Some(new_sid);
                    }
                }
                Ok(())
            },
        ));
        let _ = core.AddScriptToExecuteOnDocumentCreated(PCWSTR(stealth_w.as_ptr()), &sc_h);

        let clear_storage = w!("try { localStorage.clear(); sessionStorage.clear(); } catch(e){}");
        let ex_h = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = core.ExecuteScript(clear_storage, &ex_h);

        if tid == active_id {
            if cur_url.contains("startpage") {
                let sw = to_wide(&start_uri);
                let _ = core.Navigate(PCWSTR(sw.as_ptr()));
            } else {
                let _ = core.Reload();
            }
        }
    }

    let status_left = state_rc.borrow().status_left;
    set_window_text_str(
        status_left,
        &format!(
            "✨ Brand-New Identity Generated ({}...) — Slate completely wiped!",
            &new_id.salt[..8]
        ),
    );
}

unsafe fn show_extensions_menu(state_rc: &Rc<RefCell<AppState>>) {
    let (hwnd, btn_ext, ext_count) = {
        let st = state_rc.borrow();
        (st.hwnd, st.btn_extensions, st.loaded_extensions.len())
    };
    let mut rc = RECT::default();
    let _ = GetWindowRect(btn_ext, &mut rc);

    if let Ok(menu) = CreatePopupMenu() {
        let i1 = to_wide("➕ Load Unpacked Extension (Folder)...");
        let i2 = to_wide("📦 Install Extension (.crx / .xpi / .zip)...");
        let i3 = to_wide("📁 Open Extensions Folder");
        let i4 = to_wide(&format!("📋 Installed Extensions ({})", ext_count));

        let _ = AppendMenuW(menu, MF_STRING, MENU_EXT_UNPACKED, PCWSTR(i1.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXT_PACKAGE, PCWSTR(i2.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXT_FOLDER, PCWSTR(i3.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXT_LIST, PCWSTR(i4.as_ptr()));

        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN,
            rc.left,
            rc.bottom,
            None,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);

        match cmd.0 as usize {
            MENU_EXT_UNPACKED => prompt_load_unpacked_extension(state_rc),
            MENU_EXT_PACKAGE => prompt_install_extension_package(state_rc),
            MENU_EXT_FOLDER => {
                let dir_w = to_wide(&state_rc.borrow().sandbox.extensions_dir.to_string_lossy());
                let _ = ShellExecuteW(
                    Some(hwnd),
                    w!("open"),
                    PCWSTR(dir_w.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
            }
            MENU_EXT_LIST => show_installed_extensions(state_rc),
            _ => {}
        }
    }
}

unsafe fn pick_dialog(hwnd: HWND, pick_folder: bool) -> Option<PathBuf> {
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
    let mut opts = dialog.GetOptions().ok()?;
    if pick_folder {
        opts |= FOS_PICKFOLDERS;
        let _ = dialog.SetTitle(w!("Select Unpacked Extension Folder (containing manifest.json)"));
    } else {
        opts |= FOS_FILEMUSTEXIST;
        let _ = dialog.SetTitle(w!("Select Chrome/Firefox Extension Package"));
        let filters = [
            COMDLG_FILTERSPEC {
                pszName: w!("Extension Packages (*.crx; *.xpi; *.zip)"),
                pszSpec: w!("*.crx;*.xpi;*.zip"),
            },
            COMDLG_FILTERSPEC {
                pszName: w!("All Files (*.*)"),
                pszSpec: w!("*.*"),
            },
        ];
        let _ = dialog.SetFileTypes(&filters);
    }
    let _ = dialog.SetOptions(opts);
    if dialog.Show(Some(hwnd)).is_err() {
        return None;
    }
    let item = dialog.GetResult().ok()?;
    let raw = item
        .GetDisplayName(windows::Win32::UI::Shell::SIGDN_FILESYSPATH)
        .ok()?;
    let path_str = raw.to_string().ok()?;
    CoTaskMemFree(Some(raw.0 as *const c_void));
    Some(PathBuf::from(path_str))
}

unsafe fn prompt_load_unpacked_extension(state_rc: &Rc<RefCell<AppState>>) {
    let hwnd = state_rc.borrow().hwnd;
    let Some(folder) = pick_dialog(hwnd, true) else {
        return;
    };
    if !folder.join("manifest.json").exists() {
        let _ = MessageBoxW(
            Some(hwnd),
            w!("Invalid extension folder: manifest.json was not found in the selected folder."),
            w!("Extension Error"),
            MB_OK | MB_ICONWARNING,
        );
        return;
    }
    apply_extension_to_session(state_rc, folder);
}

unsafe fn prompt_install_extension_package(state_rc: &Rc<RefCell<AppState>>) {
    let (hwnd, ext_dir) = {
        let st = state_rc.borrow();
        (st.hwnd, st.sandbox.extensions_dir.clone())
    };
    let Some(pkg_file) = pick_dialog(hwnd, false) else {
        return;
    };
    let stem = pkg_file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("extension");
    let target_dir = ext_dir.join(stem);

    match unpack_extension_file(&pkg_file, &target_dir) {
        Ok(true) => apply_extension_to_session(state_rc, target_dir),
        Ok(false) => {
            let _ = MessageBoxW(
                Some(hwnd),
                w!("Failed to parse extension: manifest.json was missing inside the package."),
                w!("Extension Error"),
                MB_OK | MB_ICONWARNING,
            );
        }
        Err(e) => {
            let ew = to_wide(&format!("Error unpacking extension: {}", e));
            let _ = MessageBoxW(
                Some(hwnd),
                PCWSTR(ew.as_ptr()),
                w!("Extension Error"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

unsafe fn apply_extension_to_session(state_rc: &Rc<RefCell<AppState>>, ext_path: PathBuf) {
    let (hwnd, cores) = {
        let mut st = state_rc.borrow_mut();
        if !st.loaded_extensions.contains(&ext_path) {
            st.loaded_extensions.push(ext_path.clone());
        }
        let cores: Vec<ICoreWebView2> = st.tabs.iter().filter_map(|t| t.core.clone()).collect();
        (st.hwnd, cores)
    };

    let pw = to_wide(&ext_path.to_string_lossy());
    for core in cores {
        if let Ok(core13) = core.cast::<ICoreWebView2_13>() {
            if let Ok(profile) = core13.Profile() {
                if let Ok(p7) = profile.cast::<ICoreWebView2Profile7>() {
                    let h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                        |err, ext_opt| {
                            if err.is_ok() {
                                if let Some(ext) = ext_opt {
                                    let en_h = BrowserExtensionEnableCompletedHandler::create(
                                        Box::new(|_| Ok(())),
                                    );
                                    let _ = ext.Enable(true, &en_h);
                                }
                            }
                            Ok(())
                        },
                    ));
                    let _ = p7.AddBrowserExtension(PCWSTR(pw.as_ptr()), &h);
                }
            }
        }
    }

    let ext_name = ext_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("extension");
    let msg = to_wide(&format!(
        "Extension '{}' installed and enabled for this session!\n\nFolder: {}",
        ext_name,
        ext_path.display()
    ));
    let _ = MessageBoxW(
        Some(hwnd),
        PCWSTR(msg.as_ptr()),
        w!("Extension Installed"),
        MB_OK | MB_ICONINFORMATION,
    );
    let status_left = state_rc.borrow().status_left;
    set_window_text_str(
        status_left,
        &format!("🧩 Extension '{}' enabled successfully.", ext_name),
    );
}

unsafe fn show_installed_extensions(state_rc: &Rc<RefCell<AppState>>) {
    let st = state_rc.borrow();
    let msg = if st.loaded_extensions.is_empty() {
        String::from(
            "No extensions currently loaded.\n\nClick 'Load Unpacked Extension' or place folders in the 'extensions/' directory.",
        )
    } else {
        let mut s = String::from("Currently Loaded Extensions:\n\n");
        for (idx, p) in st.loaded_extensions.iter().enumerate() {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("ext");
            s.push_str(&format!("{}. {} ({})\n", idx + 1, name, p.display()));
        }
        s
    };
    let mw = to_wide(&msg);
    let _ = MessageBoxW(
        Some(st.hwnd),
        PCWSTR(mw.as_ptr()),
        w!("Active Extensions"),
        MB_OK | MB_ICONINFORMATION,
    );
}

unsafe fn show_about(state_rc: &Rc<RefCell<AppState>>) {
    let hwnd = state_rc.borrow().hwnd;
    let about_text = format!(
        "{app} v{ver} (Native Rust Edition)\nCreated & Maintained by: {author} ({email})\n\nLicense: {lic}\nRepository: {repo}\n\nFeatures:\n• Zero Persistent Disk Storage (InPrivate RAM-only)\n• Hardware & Canvas Anti-Fingerprinting Engine\n• Chrome & Firefox Extension Mode Support\n• Automatic Background Updates Across All Devices\n• 1-Click Complete Slate Reset (Ctrl+Shift+Delete)\n• Multi-Tab Browsing & DuckDuckGo Search Integration\n\nWould you like to check for updates now?",
        app = APP_NAME,
        ver = APP_VERSION,
        author = APP_AUTHOR,
        email = APP_EMAIL,
        lic = APP_LICENSE,
        repo = REPO_URL
    );
    let tw = to_wide(&about_text);
    let cap = to_wide(&format!("About {}", APP_NAME));
    let res = MessageBoxW(
        Some(hwnd),
        PCWSTR(tw.as_ptr()),
        PCWSTR(cap.as_ptr()),
        MB_YESNO | MB_ICONINFORMATION,
    );

    if res == IDYES {
        let status_left = state_rc.borrow().status_left;
        set_window_text_str(status_left, "Checking GitHub for updates...");
        let hwnd_raw = hwnd.0 as isize;
        std::thread::spawn(move || {
            let found = check_for_remote_update();
            if let Some(info) = found {
                if let Ok(staging_path) = stage_remote_update(&info) {
                    let p =
                        Box::into_raw(Box::new(Some(StagedUpdatePayload { info, staging_path })))
                            as isize;
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut c_void)),
                        WM_APP_MANUAL_UPDATE_RESULT,
                        WPARAM(0),
                        LPARAM(p),
                    );
                    return;
                }
            }
            let p = Box::into_raw(Box::new(None::<StagedUpdatePayload>)) as isize;
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut c_void)),
                WM_APP_MANUAL_UPDATE_RESULT,
                WPARAM(0),
                LPARAM(p),
            );
        });
    }
}

unsafe fn prompt_apply_staged_update(state_rc: &Rc<RefCell<AppState>>) {
    let (hwnd, info_opt, staging_opt) = {
        let st = state_rc.borrow();
        match &st.pending_update {
            Some(p) => (st.hwnd, Some(p.info.clone()), Some(p.staging_path.clone())),
            None => return,
        }
    };
    if let (Some(info), Some(staging_path)) = (info_opt, staging_opt) {
        let msg = format!(
            "A new version of {} (v{}) has been downloaded!\n\nRelease Notes:\n{}\n\nWould you like to restart now to complete the update automatically?\n(Selecting 'No' applies the update silently when you close the browser.)",
            APP_NAME, info.remote_version, info.release_notes
        );
        let mw = to_wide(&msg);
        let cap = to_wide(&format!("Update Ready — {}", APP_NAME));
        if MessageBoxW(
            Some(hwnd),
            PCWSTR(mw.as_ptr()),
            PCWSTR(cap.as_ptr()),
            MB_YESNO | MB_ICONINFORMATION,
        ) == IDYES
        {
            let drained = {
                let mut st = state_rc.borrow_mut();
                st.pending_update = None;
                st.tabs.drain(..).collect::<Vec<_>>()
            };
            for t in drained {
                if let Some(ctrl) = t.controller {
                    let _ = ctrl.Close();
                }
            }
            state_rc.borrow().sandbox.cleanup();
            execute_updater_script(&staging_path, true);
            let _ = DestroyWindow(hwnd);
        }
    }
}

unsafe fn process_shortcut_vk(vk: u16, state_rc: &Rc<RefCell<AppState>>) -> bool {
    let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
    let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
    let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;

    if ctrl && vk == 'T' as u16 {
        let start = state_rc.borrow().sandbox.startpage_uri.clone();
        add_tab(state_rc, &start, "New Tab");
        return true;
    }
    if ctrl && vk == 'W' as u16 {
        let active = state_rc.borrow().active_tab_id;
        close_tab(state_rc, active);
        return true;
    }
    if (ctrl && vk == 'L' as u16) || (alt && vk == 'D' as u16) {
        let url_box = state_rc.borrow().url_box;
        let _ = SetFocus(Some(url_box));
        SendMessageW(url_box, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        return true;
    }
    if (ctrl && vk == 'R' as u16) || vk == VK_F5.0 {
        let st = state_rc.borrow();
        if let Some(tab) = st.tabs.iter().find(|t| t.id == st.active_tab_id) {
            if let Some(core) = &tab.core {
                let _ = core.Reload();
            }
        }
        return true;
    }
    if alt && vk == VK_LEFT.0 {
        let st = state_rc.borrow();
        if let Some(tab) = st.tabs.iter().find(|t| t.id == st.active_tab_id) {
            if let Some(core) = &tab.core {
                let _ = core.GoBack();
            }
        }
        return true;
    }
    if alt && vk == VK_RIGHT.0 {
        let st = state_rc.borrow();
        if let Some(tab) = st.tabs.iter().find(|t| t.id == st.active_tab_id) {
            if let Some(core) = &tab.core {
                let _ = core.GoForward();
            }
        }
        return true;
    }
    if ctrl && shift && vk == VK_DELETE.0 {
        instant_fresh_reset(state_rc);
        return true;
    }
    false
}

unsafe fn handle_global_shortcut(msg: &MSG, state_rc: &Rc<RefCell<AppState>>) -> bool {
    if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
        return process_shortcut_vk(msg.wParam.0 as u16, state_rc);
    }
    false
}

// Subclassed URL Edit proc to handle Enter key & Ctrl+A
unsafe extern "system" fn url_edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut c_void);
    let orig = get_state(parent).map(|s| s.borrow().orig_url_proc).unwrap_or(0);

    if msg == WM_KEYDOWN {
        let vk = wparam.0 as u16;
        if vk == VK_RETURN.0 {
            if let Some(state_rc) = get_state(parent) {
                let text = get_window_text_string(hwnd);
                let start = state_rc.borrow().sandbox.startpage_uri.clone();
                let target = parse_input_to_uri(&text, &start);
                navigate_current(&state_rc, &target);
            }
            return LRESULT(0);
        }
        let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
        if ctrl && vk == 'A' as u16 {
            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            return LRESULT(0);
        }
    } else if msg == WM_CHAR && wparam.0 as u16 == VK_RETURN.0 {
        return LRESULT(0); // Suppress Windows beep on Enter
    } else if msg == WM_LBUTTONUP {
        let mut sel_start = 0u32;
        let mut sel_end = 0u32;
        SendMessageW(
            hwnd,
            EM_GETSEL,
            Some(WPARAM(&mut sel_start as *mut u32 as usize)),
            Some(LPARAM(&mut sel_end as *mut u32 as isize)),
        );
        if sel_start == sel_end {
            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    if orig != 0 {
        let f: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
            std::mem::transmute(orig);
        f(hwnd, msg, wparam, lparam)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

// Custom Dark Tab Strip window proc
unsafe extern "system" fn tabbar_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let br_bg = CreateSolidBrush(COL_BG_TOOLBAR);
            FillRect(hdc, &rc, br_bg);
            let _ = DeleteObject(br_bg.into());

            if let Some(state_rc) = get_state(hwnd) {
                let mut rects = Vec::new();
                let (tabs_snapshot, active_id, font) = {
                    let st = state_rc.borrow();
                    let list: Vec<(usize, String)> =
                        st.tabs.iter().map(|t| (t.id, t.title.clone())).collect();
                    (list, st.active_tab_id, st.theme.font_small)
                };

                let total_w = (rc.right - rc.left).max(1);
                let count = tabs_snapshot.len().max(1) as i32;
                let tab_w = ((total_w - 16) / count).clamp(90, 200);
                let mut x = 8;

                let old_font = SelectObject(hdc, font.into());
                SetBkMode(hdc, TRANSPARENT);

                for (tid, title) in tabs_snapshot {
                    let tr = RECT {
                        left: x,
                        top: 3,
                        right: x + tab_w - 4,
                        bottom: TABBAR_H,
                    };
                    rects.push(tr);

                    let is_active = tid == active_id;
                    let fill_col = if is_active { COL_TAB_ACTIVE } else { COL_TAB_INACTIVE };
                    let br = CreateSolidBrush(fill_col);
                    FillRect(hdc, &tr, br);
                    let _ = DeleteObject(br.into());

                    if is_active {
                        let top_bar = RECT {
                            left: tr.left,
                            top: tr.top,
                            right: tr.right,
                            bottom: tr.top + 2,
                        };
                        let br_acc = CreateSolidBrush(COL_BLUE);
                        FillRect(hdc, &top_bar, br_acc);
                        let _ = DeleteObject(br_acc.into());
                        SetTextColor(hdc, COL_TEXT);
                    } else {
                        SetTextColor(hdc, COL_TEXT_MUTED);
                    }

                    let mut text_rc = RECT {
                        left: tr.left + 10,
                        top: tr.top + 2,
                        right: tr.right - 22,
                        bottom: tr.bottom,
                    };
                    let mut tw = to_wide(&title);
                    let tw_len = tw.len().saturating_sub(1);
                    DrawTextW(
                        hdc,
                        &mut tw[..tw_len],
                        &mut text_rc,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );

                    let mut x_rc = RECT {
                        left: tr.right - 20,
                        top: tr.top + 2,
                        right: tr.right - 4,
                        bottom: tr.bottom,
                    };
                    SetTextColor(hdc, COL_TEXT_MUTED);
                    let mut xw = to_wide("✕");
                    let xw_len = xw.len().saturating_sub(1);
                    DrawTextW(
                        hdc,
                        &mut xw[..xw_len],
                        &mut x_rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );

                    x += tab_w;
                }
                SelectObject(hdc, old_font);
                state_rc.borrow_mut().tab_rects = rects;
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(state_rc) = get_state(hwnd) {
                let pt_x = (lparam.0 & 0xFFFF) as i16 as i32;
                let clicked = {
                    let st = state_rc.borrow();
                    let mut hit: Option<(usize, bool)> = None;
                    for (idx, tr) in st.tab_rects.iter().enumerate() {
                        if pt_x >= tr.left && pt_x <= tr.right && idx < st.tabs.len() {
                            let is_close = pt_x >= tr.right - 22;
                            hit = Some((st.tabs[idx].id, is_close));
                            break;
                        }
                    }
                    hit
                };
                if let Some((tid, is_close)) = clicked {
                    if is_close {
                        close_tab(&state_rc, tid);
                    } else {
                        switch_to_tab(&state_rc, tid);
                    }
                }
            }
            LRESULT(0)
        }
        WM_MBUTTONDOWN => {
            if let Some(state_rc) = get_state(hwnd) {
                let pt_x = (lparam.0 & 0xFFFF) as i16 as i32;
                let hit = {
                    let st = state_rc.borrow();
                    st.tab_rects
                        .iter()
                        .enumerate()
                        .find(|(idx, tr)| {
                            pt_x >= tr.left && pt_x <= tr.right && *idx < st.tabs.len()
                        })
                        .map(|(idx, _)| st.tabs[idx].id)
                };
                if let Some(tid) = hit {
                    close_tab(&state_rc, tid);
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// Main Window Proc
unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            if let Some(state_rc) = get_state(hwnd) {
                let hdc = HDC(wparam.0 as *mut c_void);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let st = state_rc.borrow();
                FillRect(hdc, &rc, st.theme.br_root);
                let top_rc = RECT {
                    left: 0,
                    top: 0,
                    right: rc.right,
                    bottom: TOOLBAR_H,
                };
                FillRect(hdc, &top_rc, st.theme.br_toolbar);
                let bot_rc = RECT {
                    left: 0,
                    top: (rc.bottom - STATUSBAR_H).max(0),
                    right: rc.right,
                    bottom: rc.bottom,
                };
                FillRect(hdc, &bot_rc, st.theme.br_toolbar);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SIZE => {
            if let Some(state_rc) = get_state(hwnd) {
                layout_controls(hwnd, &state_rc);
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            mmi.ptMinTrackSize.x = 800;
            mmi.ptMinTrackSize.y = 500;
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            if let Some(state_rc) = get_state(hwnd) {
                let hdc = HDC(wparam.0 as *mut c_void);
                SetTextColor(hdc, COLORREF(0x00FFFFFF));
                SetBkColor(hdc, COL_BG_INPUT);
                return LRESULT(state_rc.borrow().theme.br_input.0 as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CTLCOLORSTATIC => {
            if let Some(state_rc) = get_state(hwnd) {
                let hdc = HDC(wparam.0 as *mut c_void);
                let ctrl = HWND(lparam.0 as *mut c_void);
                let id = GetDlgCtrlID(ctrl);
                let st = state_rc.borrow();
                if id == ID_BADGE {
                    SetTextColor(hdc, COL_GREEN);
                    SetBkColor(hdc, COL_BG_BADGE);
                    return LRESULT(st.theme.br_badge.0 as isize);
                } else {
                    if st.pending_update.is_some() && id == ID_STATUS_LEFT {
                        SetTextColor(hdc, COL_BLUE);
                    } else {
                        SetTextColor(hdc, COL_TEXT_MUTED);
                    }
                    SetBkColor(hdc, COL_BG_TOOLBAR);
                    return LRESULT(st.theme.br_toolbar.0 as isize);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DRAWITEM => {
            let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
            let id = dis.CtlID as i32;
            let hdc = dis.hDC;
            let mut rc = dis.rcItem;

            let (bg, fg) = match id {
                ID_EXTENSIONS => (COL_BG_BTN_EXT, COL_BLUE),
                ID_RESET => (COL_BG_BTN_RESET, COL_BLUE),
                ID_ABOUT => (COL_BG_BTN, COL_TEXT_MUTED),
                _ => (COL_BG_BTN, COL_TEXT),
            };
            let selected = (dis.itemState.0 & ODS_SELECTED.0) != 0;
            let final_bg = if selected { rgb(58, 66, 86) } else { bg };

            let br = CreateSolidBrush(final_bg);
            FillRect(hdc, &rc, br);
            let _ = DeleteObject(br.into());

            let pen = CreatePen(PS_SOLID, 1, COL_BORDER);
            let old_pen = SelectObject(hdc, pen.into());
            let old_br = SelectObject(hdc, GetStockObject(HOLLOW_BRUSH));
            let _ = Rectangle(hdc, rc.left, rc.top, rc.right, rc.bottom);
            SelectObject(hdc, old_br);
            SelectObject(hdc, old_pen);
            let _ = DeleteObject(pen.into());

            let txt = get_window_text_string(dis.hwndItem);
            let mut tw = to_wide(&txt);
            let tw_len = tw.len().saturating_sub(1);
            SetBkMode(hdc, TRANSPARENT);

            let mut text_col = fg;
            if let Some(state_rc) = get_state(hwnd) {
                let st = state_rc.borrow();
                if let Some(tab) = st.tabs.iter().find(|t| t.id == st.active_tab_id) {
                    if (id == ID_BACK && !tab.can_go_back)
                        || (id == ID_FORWARD && !tab.can_go_forward)
                    {
                        text_col = rgb(90, 96, 110);
                    }
                }
            }
            SetTextColor(hdc, text_col);
            DrawTextW(
                hdc,
                &mut tw[..tw_len],
                &mut rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            return LRESULT(1);
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if let Some(state_rc) = get_state(hwnd) {
                match id {
                    ID_BACK => {
                        let st = state_rc.borrow();
                        if let Some(tab) = st.tabs.iter().find(|t| t.id == st.active_tab_id) {
                            if let Some(core) = &tab.core {
                                let _ = core.GoBack();
                            }
                        }
                    }
                    ID_FORWARD => {
                        let st = state_rc.borrow();
                        if let Some(tab) = st.tabs.iter().find(|t| t.id == st.active_tab_id) {
                            if let Some(core) = &tab.core {
                                let _ = core.GoForward();
                            }
                        }
                    }
                    ID_RELOAD => {
                        let st = state_rc.borrow();
                        if let Some(tab) = st.tabs.iter().find(|t| t.id == st.active_tab_id) {
                            if let Some(core) = &tab.core {
                                let _ = core.Reload();
                            }
                        }
                    }
                    ID_HOME => {
                        let start = state_rc.borrow().sandbox.startpage_uri.clone();
                        navigate_current(&state_rc, &start);
                    }
                    ID_NEW_TAB => {
                        let start = state_rc.borrow().sandbox.startpage_uri.clone();
                        add_tab(&state_rc, &start, "New Tab");
                    }
                    ID_CLOSE_TAB => {
                        let active = state_rc.borrow().active_tab_id;
                        close_tab(&state_rc, active);
                    }
                    ID_EXTENSIONS => show_extensions_menu(&state_rc),
                    ID_RESET => instant_fresh_reset(&state_rc),
                    ID_ABOUT => show_about(&state_rc),
                    ID_STATUS_LEFT if code == STN_CLICKED => {
                        if state_rc.borrow().pending_update.is_some() {
                            prompt_apply_staged_update(&state_rc);
                        }
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_APP_SET_STATUS => {
            let txt = Box::from_raw(lparam.0 as *mut String);
            if let Some(state_rc) = get_state(hwnd) {
                let status_left = state_rc.borrow().status_left;
                set_window_text_str(status_left, &txt);
            }
            LRESULT(0)
        }
        WM_APP_UPDATE_READY => {
            let payload = *Box::from_raw(lparam.0 as *mut StagedUpdatePayload);
            if let Some(state_rc) = get_state(hwnd) {
                let ver = payload.info.remote_version.clone();
                let status_left = {
                    let mut st = state_rc.borrow_mut();
                    st.pending_update = Some(payload);
                    st.status_left
                };
                set_window_text_str(
                    status_left,
                    &format!("✨ Update v{} downloaded! Click here to restart and apply.", ver),
                );
                let _ = InvalidateRect(Some(status_left), None, true);
                prompt_apply_staged_update(&state_rc);
            }
            LRESULT(0)
        }
        WM_APP_MANUAL_UPDATE_RESULT => {
            let opt = *Box::from_raw(lparam.0 as *mut Option<StagedUpdatePayload>);
            if let Some(state_rc) = get_state(hwnd) {
                match opt {
                    Some(payload) => {
                        let ver = payload.info.remote_version.clone();
                        let status_left = {
                            let mut st = state_rc.borrow_mut();
                            st.pending_update = Some(payload);
                            st.status_left
                        };
                        set_window_text_str(
                            status_left,
                            &format!("✨ Update v{} downloaded! Click here to restart and apply.", ver),
                        );
                        prompt_apply_staged_update(&state_rc);
                    }
                    None => {
                        let status_left = state_rc.borrow().status_left;
                        set_window_text_str(
                            status_left,
                            &format!("{} v{} is up to date.", APP_NAME, APP_VERSION),
                        );
                        let msg = to_wide(&format!(
                            "You are running the latest version of {} (v{}).\n\nNo updates are needed.",
                            APP_NAME, APP_VERSION
                        ));
                        let _ = MessageBoxW(
                            Some(hwnd),
                            PCWSTR(msg.as_ptr()),
                            w!("Up to Date"),
                            MB_OK | MB_ICONINFORMATION,
                        );
                    }
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if let Some(state_rc) = get_state(hwnd) {
                let (drained, pending) = {
                    let mut st = state_rc.borrow_mut();
                    (st.tabs.drain(..).collect::<Vec<_>>(), st.pending_update.take())
                };
                for t in drained {
                    if let Some(ctrl) = t.controller {
                        let _ = ctrl.Close();
                    }
                }
                if let Some(p) = pending {
                    execute_updater_script(&p.staging_path, false);
                }
                state_rc.borrow().sandbox.cleanup();
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            if let Some(state_rc) = get_state(hwnd) {
                let mut st = state_rc.borrow_mut();
                let tabbar = st.tabbar_hwnd;
                st.self_rc = None;
                drop(st);
                unregister_state(tabbar);
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
