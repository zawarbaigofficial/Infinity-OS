//! Shared library for the Infinity OS desktop shell and Infinity Terminal.
//!
//! `infinity-desktop` draws the shell (wallpaper, icons, taskbar, Start menu,
//! network and quick settings). `infinity-terminal` is a separate normal
//! Wayland window managed by labwc (move, resize, snap, maximize, Alt+Tab).

pub mod icons;
pub mod network;
pub mod system;
pub mod terminal;
pub mod theme;
pub mod windows;

use std::fs;
use std::io::Write;

/// Log to stdout and to the serial console so QEMU/CI can see app state.
pub fn log(msg: &str) {
    let line = format!("infinity-terminal: {msg}");
    println!("{line}");
    if let Ok(mut tty) = fs::OpenOptions::new().append(true).open("/dev/ttyS0") {
        let _ = writeln!(tty, "{line}");
    }
}
