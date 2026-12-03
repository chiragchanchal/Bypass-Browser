// =============================================================================
// Bypass Browser — Anti-Fingerprinting Zero-Footprint Web Browser (Native Rust)
// =============================================================================
// Author: Chirag Chanchal (chiragchanchal2345@gmail.com)
// Copyright (c) 2026 Chirag Chanchal | Open Source (MIT License)
// Repository: https://github.com/chiragchanchal/Bypass-Browser
// =============================================================================

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod privacy;
mod updater;

#[cfg(target_os = "windows")]
mod win_app;

#[cfg(not(target_os = "windows"))]
mod unix_app;

fn main() {
    #[cfg(target_os = "windows")]
    win_app::run();

    #[cfg(not(target_os = "windows"))]
    unix_app::run();
}
