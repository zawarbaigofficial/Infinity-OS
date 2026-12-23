// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! Shared library for the Infinity OS desktop shell, the taskbar/panel
//! windows and Infinity Terminal.
//!
//! `infinity-desktop` draws the desktop background (wallpaper, shortcuts and
//! the desktop context menu) in the always-on-bottom layer. `infinity-panel`
//! draws the always-on-top taskbar and its popup windows (Start menu, quick
//! settings, network, window menu, drives, toast). `infinity-terminal` is a
//! separate normal Wayland window managed by labwc.

pub mod apps;
pub mod icons;
pub mod network;
pub mod notify;
pub mod system;
pub mod terminal;
pub mod theme;
pub mod windows;

use std::fs;
use std::io::Write;

/// Log to stdout, to the serial console (for QEMU/CI) and to a shared log file.
pub fn log(msg: &str) {
    let line = format!("infinity-app: {msg}");
    println!("{line}");
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/infinity-apps.log")
    {
        let _ = writeln!(file, "{line}");
    }
    if let Ok(mut tty) = fs::OpenOptions::new().append(true).open("/dev/ttyS0") {
        let _ = writeln!(tty, "{line}");
    }
}
