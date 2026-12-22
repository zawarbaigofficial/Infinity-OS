// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
#![allow(float_literal_f32_fallback)]
//! Real Wi-Fi, Ethernet and NetworkManager state for the desktop shell.
//!
//! Every scan parses `nmcli`'s escaped terse output correctly, so SSIDs with
//! spaces or colons work. Commands run on background threads.
//!
//! Scanning has two modes:
//!   * periodic refresh (`force_rescan = false`): read NetworkManager's cached
//!     list. This is fast and never blocks on a new radio scan.
//!   * explicit refresh (`force_rescan = true`): ask NetworkManager to rescan
//!     first. The UI throttles this so it does not spam the radio.

use std::process::Command;
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub security: String,
}

impl WifiNetwork {
    pub fn secured(&self) -> bool {
        !self.security.is_empty() && self.security != "--"
    }
}

#[derive(Debug, Clone, Default)]
pub struct NetworkSnapshot {
    pub available: bool,
    pub connected_ssid: Option<String>,
    pub connected_device: Option<String>,
    pub connected_wired: Option<String>,
    pub has_wifi: bool,
    pub wifi_device: Option<String>,
    pub wifi_enabled: bool,
    pub networks: Vec<WifiNetwork>,
    pub error: Option<String>,
}

fn run_nmcli_timeout(timeout_secs: u64, args: &[&str]) -> Result<String, String> {
    let output = Command::new("timeout")
        .arg(timeout_secs.to_string())
        .arg("nmcli")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|err| format!("nmcli not available: {err}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let out = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let msg = if !err.is_empty() { err } else { out };
        return Err(if msg.is_empty() {
            "NetworkManager is not running".to_string()
        } else {
            msg
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_nmcli(args: &[&str]) -> Result<String, String> {
    run_nmcli_timeout(12, args)
}

/// Split nmcli terse output on unescaped ':' and unescape `\:` and `\\`.
fn split_terse(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            ':' => {
                fields.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

/// Read the active connections, wired state, Wi-Fi radio and nearby networks.
pub fn scan() -> NetworkSnapshot {
    scan_with(false)
}

/// Scan with an explicit NetworkManager rescan first. Use this for the Refresh
/// button, not for the periodic poll.
pub fn scan_fresh() -> NetworkSnapshot {
    scan_with(true)
}

fn scan_with(force_rescan: bool) -> NetworkSnapshot {
    let mut snapshot = NetworkSnapshot {
        wifi_enabled: true,
        ..Default::default()
    };

    let devices = match run_nmcli(&[
        "-t",
        "-f",
        "DEVICE,TYPE,STATE,CONNECTION",
        "device",
        "status",
    ]) {
        Ok(text) => text,
        Err(err) => {
            snapshot.error = Some(err);
            return snapshot;
        }
    };
    snapshot.available = true;

    for line in devices.lines() {
        let f = split_terse(line);
        let device = f.first().map(String::as_str).unwrap_or("");
        let kind = f.get(1).map(String::as_str).unwrap_or("");
        let state = f.get(2).map(String::as_str).unwrap_or("");
        let connection = f.get(3).map(String::as_str).unwrap_or("");
        if kind == "wifi" {
            snapshot.has_wifi = true;
            if snapshot.wifi_device.is_none() {
                snapshot.wifi_device = Some(device.to_string());
            }
        }
        if state == "connected" && !connection.is_empty() && connection != "--" {
            if kind == "wifi" {
                snapshot.connected_device = Some(device.to_string());
                // Keep the profile name as a fallback. The active scan below
                // replaces it with the real SSID (profile names can differ).
                snapshot.connected_ssid = Some(connection.to_string());
            } else if kind == "ethernet" {
                snapshot.connected_wired = Some(connection.to_string());
            }
        }
    }

    if let Ok(radio) = run_nmcli(&["radio", "wifi"]) {
        snapshot.wifi_enabled = radio.trim() != "disabled";
    }

    if !snapshot.has_wifi && snapshot.connected_device.is_none() {
        // Still try to list networks below: nmcli may report a wifi device as
        // "unmanaged" in rare live-session states.
        snapshot.has_wifi = run_nmcli(&["-t", "-f", "DEVICE,TYPE", "device", "status"])
            .map(|t| {
                t.lines()
                    .any(|l| split_terse(l).get(1).map(|s| s == "wifi").unwrap_or(false))
            })
            .unwrap_or(false);
    }

    if snapshot.wifi_enabled && snapshot.has_wifi {
        let mut args = vec![
            "-t",
            "-f",
            "ACTIVE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
        ];
        if force_rescan {
            args.extend(["--rescan", "yes"]);
        } else {
            args.extend(["--rescan", "no"]);
        }
        // A fresh radio scan can take 10-20 s on weak hardware. The cached
        // list is much faster and is used for the periodic UI refresh.
        let timeout = if force_rescan { 25 } else { 10 };
        let list = run_nmcli_timeout(timeout, &args).or_else(|_| {
            run_nmcli(&[
                "-t",
                "-f",
                "ACTIVE,SSID,SIGNAL,SECURITY",
                "device",
                "wifi",
                "list",
            ])
        });
        if let Ok(text) = list {
            let mut networks: Vec<WifiNetwork> = Vec::new();
            for line in text.lines() {
                let f = split_terse(line);
                let ssid = f.get(1).cloned().unwrap_or_default();
                let signal = f
                    .get(2)
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .unwrap_or(0);
                let security = f
                    .get(3)
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if ssid.is_empty() || ssid == "--" {
                    continue;
                }
                if f.first().map(String::as_str) == Some("yes") {
                    snapshot.connected_ssid = Some(ssid.clone());
                }
                if let Some(existing) = networks.iter_mut().find(|n| n.ssid == ssid) {
                    if signal > existing.signal {
                        existing.signal = signal;
                        existing.security = security;
                    }
                } else {
                    networks.push(WifiNetwork {
                        ssid,
                        signal,
                        security,
                    });
                }
            }
            networks.sort_by(|a, b| b.signal.cmp(&a.signal));
            snapshot.networks = networks;
        }
    }

    snapshot
}

pub fn spawn_scan(force_rescan: bool) -> Receiver<NetworkSnapshot> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let snapshot = if force_rescan {
            scan_fresh()
        } else {
            scan()
        };
        let _ = tx.send(snapshot);
    });
    rx
}

pub fn enable_wifi() -> Result<String, String> {
    let _ = Command::new("rfkill").args(["unblock", "wifi"]).output();
    let _ = Command::new("nmcli")
        .args(["radio", "wifi", "on"])
        .output();
    // Give NetworkManager a moment to bring the radio up before rescanning.
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let rescan = Command::new("timeout")
        .args(["20", "nmcli", "device", "wifi", "rescan"])
        .env("LC_ALL", "C")
        .output();
    let radio_on = run_nmcli(&["radio", "wifi"])
        .map(|s| s.trim() == "enabled")
        .unwrap_or(false);
    match rescan {
        Ok(out) if out.status.success() => Ok("Wi-Fi enabled".to_string()),
        Ok(_out) if radio_on => Ok("Wi-Fi enabled (scan still running)".to_string()),
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if err.is_empty() {
                "Could not enable Wi-Fi".to_string()
            } else {
                err
            })
        }
        Err(e) => {
            if radio_on {
                Ok("Wi-Fi enabled".to_string())
            } else {
                Err(format!("cannot run nmcli: {e}"))
            }
        }
    }
}

pub fn connect(ssid: &str, password: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("timeout");
    cmd.arg("60")
        .arg("nmcli")
        .args(["device", "wifi", "connect", ssid]);
    if let Some(pw) = password {
        if !pw.is_empty() {
            cmd.arg("password").arg(pw);
        }
    }
    cmd.env("LC_ALL", "C");
    let output = cmd
        .output()
        .map_err(|err| format!("cannot run nmcli: {err}"))?;
    if output.status.success() {
        Ok(format!("Connected to {ssid}"))
    } else {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let out = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let msg = if !err.is_empty() {
            err
        } else if !out.is_empty() {
            out
        } else {
            "Connection failed".to_string()
        };
        Err(msg.replace("Error: ", ""))
    }
}

pub fn disconnect(device: &str) -> Result<(), String> {
    let output = Command::new("timeout")
        .arg("20")
        .arg("nmcli")
        .args(["device", "disconnect", device])
        .env("LC_ALL", "C")
        .output()
        .map_err(|err| format!("cannot run nmcli: {err}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}
