#![allow(float_literal_f32_fallback)]
//! Wi-Fi and network state for the desktop shell.
//!
//! Uses NetworkManager's `nmcli` when NetworkManager is running in the live
//! session. Commands run on a background thread so the desktop never freezes
//! while a scan is in progress.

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
    pub networks: Vec<WifiNetwork>,
    pub error: Option<String>,
}

fn run_nmcli(args: &[&str]) -> Result<String, String> {
    let output = Command::new("timeout")
        .arg("6")
        .arg("nmcli")
        .args(args)
        .output()
        .map_err(|err| format!("nmcli not available: {err}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "NetworkManager is not running".to_string()
        } else {
            err
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Read the active connections, Wi-Fi device state and nearby networks.
pub fn scan() -> NetworkSnapshot {
    let mut snapshot = NetworkSnapshot::default();

    let devices = match run_nmcli(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device", "status"]) {
        Ok(text) => text,
        Err(err) => {
            snapshot.error = Some(err);
            return snapshot;
        }
    };
    snapshot.available = true;

    for line in devices.lines() {
        let mut parts = line.splitn(4, ':');
        let device = parts.next().unwrap_or("");
        let kind = parts.next().unwrap_or("");
        let state = parts.next().unwrap_or("");
        let connection = parts.next().unwrap_or("");
        if state == "connected" && !connection.is_empty() && connection != "--" {
            snapshot.connected_device = Some(device.to_string());
            if kind == "wifi" || connection.contains("wifi") || connection.contains("Wi-Fi") {
                snapshot.connected_ssid = Some(connection.to_string());
            }
        }
    }

    if let Ok(text) = run_nmcli(&["-t", "-f", "ACTIVE,SSID", "device", "wifi"]) {
        for line in text.lines() {
            let mut parts = line.splitn(2, ':');
            let active = parts.next().unwrap_or("");
            let ssid = parts.next().unwrap_or("");
            if active == "yes" && !ssid.is_empty() {
                snapshot.connected_ssid = Some(ssid.to_string());
            }
        }
    }

    if let Ok(text) = run_nmcli(&[
        "-t",
        "-f",
        "SSID,SIGNAL,SECURITY",
        "device",
        "wifi",
        "list",
        "--rescan",
        "yes",
    ]) {
        let mut networks: Vec<WifiNetwork> = Vec::new();
        for line in text.lines() {
            let mut parts = line.splitn(3, ':');
            let ssid = parts.next().unwrap_or("");
            let signal = parts.next().unwrap_or("0").parse::<u8>().unwrap_or(0);
            let security = parts.next().unwrap_or("").trim().to_string();
            if ssid.is_empty() {
                continue;
            }
            if let Some(existing) = networks.iter_mut().find(|n| n.ssid == ssid) {
                if signal > existing.signal {
                    existing.signal = signal;
                    existing.security = security;
                }
            } else {
                networks.push(WifiNetwork {
                    ssid: ssid.to_string(),
                    signal,
                    security,
                });
            }
        }
        networks.sort_by(|a, b| b.signal.cmp(&a.signal));
        snapshot.networks = networks;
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

pub fn connect(ssid: &str, password: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("timeout");
    cmd.arg("45").arg("nmcli").arg("device").arg("wifi").arg("connect").arg(ssid);
    if let Some(pw) = password {
        if !pw.is_empty() {
            cmd.arg("password").arg(pw);
        }
    }
    let output = cmd
        .output()
        .map_err(|err| format!("cannot run nmcli: {err}"))?;
    if output.status.success() {
        Ok(format!("Connected to {ssid}"))
    } else {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if err.is_empty() {
            "Connection failed".to_string()
        } else {
            err
        })
    }
}

pub fn disconnect(device: &str) -> Result<(), String> {
    let output = Command::new("timeout")
        .arg("15")
        .arg("nmcli")
        .args(["device", "disconnect", device])
        .output()
        .map_err(|err| format!("cannot run nmcli: {err}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}
