#![allow(float_literal_f32_fallback)]
//! Real Wi-Fi, Ethernet and NetworkManager state for the desktop shell.
//!
//! Every scan parses `nmcli`'s escaped terse output correctly, so SSIDs with
//! spaces or colons work. Commands run on background threads.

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
    pub wifi_enabled: bool,
    pub networks: Vec<WifiNetwork>,
    pub error: Option<String>,
}

fn run_nmcli(args: &[&str]) -> Result<String, String> {
    let output = Command::new("timeout")
        .arg("12")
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
        }
        if state == "connected" && !connection.is_empty() && connection != "--" {
            if kind == "wifi" {
                snapshot.connected_device = Some(device.to_string());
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
            .map(|t| t.lines().any(|l| split_terse(l).get(1).map(|s| s == "wifi").unwrap_or(false)))
            .unwrap_or(false);
    }

    if snapshot.wifi_enabled {
        let list = run_nmcli(&[
            "-t",
            "-f",
            "ACTIVE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
            "--rescan",
            "yes",
        ])
        .or_else(|_| {
            run_nmcli(&["-t", "-f", "ACTIVE,SSID,SIGNAL,SECURITY", "device", "wifi", "list"])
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

pub fn spawn_scan() -> Receiver<NetworkSnapshot> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(scan());
    });
    rx
}

pub fn enable_wifi() -> Result<String, String> {
    let _ = Command::new("rfkill").args(["unblock", "wifi"]).output();
    let _ = Command::new("nmcli")
        .args(["radio", "wifi", "on"])
        .output();
    let out = Command::new("timeout")
        .args(["15", "nmcli", "device", "wifi", "rescan"])
        .output()
        .map_err(|e| format!("cannot run nmcli: {e}"))?;
    if out.status.success() {
        Ok("Wi-Fi enabled".to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn connect(ssid: &str, password: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("timeout");
    cmd.arg("50")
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
        Err(if !err.is_empty() {
            err
        } else if !out.is_empty() {
            out
        } else {
            "Connection failed".to_string()
        })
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
