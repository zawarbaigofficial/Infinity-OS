// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! infinity-power — power off / restart helper for Infinity OS.
//!
//! The desktop session runs as a normal user without systemd or a login
//! manager, so `reboot(2)` needs the setuid bit (`chmod 4755` at install
//! time) or passwordless sudo. Usage: `infinity-power poweroff|reboot`.
use std::process::exit;

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let cmd = match mode.as_str() {
        "poweroff" => libc::RB_POWER_OFF,
        "reboot" => libc::RB_AUTOBOOT,
        _ => {
            eprintln!("usage: infinity-power poweroff|reboot");
            exit(2);
        }
    };
    unsafe {
        libc::sync();
        libc::reboot(cmd as libc::c_int);
    }
    // Not root: retry through passwordless sudo when the user has it.
    if std::env::var("INFINITY_POWER_SUDO").is_err() {
        let ok = std::process::Command::new("sudo")
            .args(["-n", "env", "INFINITY_POWER_SUDO=1", "/usr/bin/infinity-power", &mode])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            exit(0);
        }
    }
    eprintln!("infinity-power: reboot syscall was not permitted");
    exit(1);
}
