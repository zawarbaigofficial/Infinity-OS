// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! Real system state for the Infinity desktop: settings, battery, clock.
#![allow(float_literal_f32_fallback)]

use std::collections::BTreeMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::Color32;

extern "C" {
    fn tzset();
}

/// Home folder of the desktop user (live: /home/live, installed: /home/<name>).
pub fn home_dir() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if home.is_empty() || home == "/root" {
        "/home/live".to_string()
    } else {
        home
    }
}

pub fn config_file() -> String {
    format!("{}/.config/infinity-desktop/settings.conf", home_dir())
}

#[derive(Clone)]
pub struct DesktopPrefs {
    pub wallpaper: String,
    pub accent: Color32,
    pub timezone: String,
    pub clock_24h: bool,
    /// UI scale in percent (100 = normal, 125 = 125%%). Applied to egui apps.
    pub ui_scale: u32,
    /// Taskbar layout: "center" (Windows 11) or "left".
    pub taskbar_align: String,
    /// Colour mode: "dark" (default) or "light". The taskbar, its popups
    /// and (through Settings) GTK/libadwaita apps follow this.
    pub theme_mode: String,
}

impl DesktopPrefs {
    pub fn light(&self) -> bool {
        self.theme_mode == "light"
    }
}

fn accent_color(name: &str) -> Color32 {
    match name {
        "blue" => Color32::from_rgb(0x3B, 0x82, 0xF6),
        "purple" => Color32::from_rgb(0xA7, 0x7B, 0xFF),
        "green" => Color32::from_rgb(0x4A, 0xDE, 0x80),
        "orange" => Color32::from_rgb(0xFB, 0x92, 0x3C),
        "pink" => Color32::from_rgb(0xF4, 0x72, 0xB6),
        _ => Color32::from_rgb(0x63, 0xE2, 0xFF),
    }
}

impl Default for DesktopPrefs {
    fn default() -> Self {
        Self {
            wallpaper: "bloom".to_string(),
            accent: accent_color("cyan"),
            timezone: String::new(),
            clock_24h: true,
            ui_scale: 100,
            taskbar_align: "center".to_string(),
            theme_mode: "dark".to_string(),
        }
    }
}

/// Read one raw `key=value` from settings.conf.
pub fn setting_value(key: &str) -> Option<String> {
    let text = fs::read_to_string(config_file()).ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_string())
    })
}

/// Update one key in settings.conf, preserving every other line. The write
/// is atomic (temp file + rename in the same directory) so a crash mid-write
/// cannot truncate the user's settings. Keys/values with newlines or `=`
/// in the key are rejected.
pub fn set_setting(key: &str, value: &str) -> bool {
    if key.is_empty()
        || key.contains(|c: char| c == '=' || c.is_whitespace())
        || value.contains(['\n', '\r'])
    {
        return false;
    }
    let file = config_file();
    let mut lines: Vec<String> = fs::read_to_string(&file)
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default();
    let mut replaced = false;
    for line in &mut lines {
        if let Some((k, _)) = line.split_once('=') {
            if k.trim() == key {
                *line = format!("{key}={value}");
                replaced = true;
            }
        }
    }
    if !replaced {
        lines.push(format!("{key}={value}"));
    }
    let Some(parent) = std::path::Path::new(&file).parent() else {
        return false;
    };
    if fs::create_dir_all(parent).is_err() {
        return false;
    }
    let tmp = format!("{file}.tmp-{}", std::process::id());
    if fs::write(&tmp, lines.join("\n") + "\n").is_err() {
        return false;
    }
    fs::rename(&tmp, &file).is_ok()
}

pub fn load_prefs() -> DesktopPrefs {
    let mut map = BTreeMap::new();
    if let Ok(text) = fs::read_to_string(config_file()) {
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    let timezone = map.get("timezone").cloned().unwrap_or_default();
    let accent_name = map
        .get("accent")
        .cloned()
        .unwrap_or_else(|| "cyan".to_string());
    DesktopPrefs {
        wallpaper: map
            .get("wallpaper")
            .cloned()
            .unwrap_or_else(|| "bloom".to_string()),
        accent: accent_color(&accent_name),
        timezone,
        clock_24h: map.get("clock_24h").map(|v| v != "false").unwrap_or(true),
        ui_scale: map
            .get("ui_scale")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(100)
            .clamp(75, 200),
        taskbar_align: map
            .get("taskbar_align")
            .cloned()
            .unwrap_or_else(|| "center".to_string()),
        theme_mode: if map.get("theme_mode").map(String::as_str) == Some("light") {
            "light".to_string()
        } else {
            "dark".to_string()
        },
    }
}

/// Preferred mode of the first connected DRM output, for example "1366 × 768".
pub fn screen_mode() -> String {
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let dir = entry.path();
            let status = fs::read_to_string(dir.join("status")).unwrap_or_default();
            if status.trim() != "connected" {
                continue;
            }
            let modes = fs::read_to_string(dir.join("modes")).unwrap_or_default();
            if let Some(mode) = modes.lines().next() {
                if let Some((w, h)) = mode.trim().split_once('x') {
                    if w.parse::<u32>().ok().filter(|v| *v >= 640).is_some()
                        && h.parse::<u32>().ok().filter(|v| *v >= 480).is_some()
                    {
                        return format!("{w} × {h}");
                    }
                }
            }
        }
    }
    "Display".to_string()
}

pub struct BatteryInfo {
    pub percent: Option<u32>,
    pub status: String,
    pub detail: String,
}

fn read_number(path: &std::path::Path) -> Option<f64> {
    fs::read_to_string(path).ok()?.trim().parse::<f64>().ok()
}

/// Read the real battery state from sysfs. Returns None when the machine has
/// no battery (a desktop or a VM on AC power).
pub fn battery_info() -> Option<BatteryInfo> {
    let entries = fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("BAT") {
            continue;
        }
        let dir = entry.path();
        let mut percent = read_number(&dir.join("capacity")).map(|v| v.round() as u32);
        if percent.is_none() {
            let now = read_number(&dir.join("energy_now"))
                .or_else(|| read_number(&dir.join("charge_now")));
            let full = read_number(&dir.join("energy_full"))
                .or_else(|| read_number(&dir.join("charge_full")));
            if let (Some(now), Some(full)) = (now, full) {
                if full > 0.0 {
                    percent = Some(((now / full) * 100.0).round().clamp(0.0, 100.0) as u32);
                }
            }
        }
        let percent = percent?;
        let status = fs::read_to_string(dir.join("status"))
            .unwrap_or_else(|_| "Unknown".to_string())
            .trim()
            .to_string();
        let power = read_number(&dir.join("power_now"))
            .or_else(|| read_number(&dir.join("current_now")));
        let energy = read_number(&dir.join("energy_now"))
            .or_else(|| read_number(&dir.join("charge_now")));
        let energy_full = read_number(&dir.join("energy_full"))
            .or_else(|| read_number(&dir.join("charge_full")));
        let mut detail = format!("{percent}% · {status}");
        if let (Some(power), Some(energy)) = (power, energy) {
            if power > 0.0 && status.eq_ignore_ascii_case("Discharging") {
                let hours = energy / power;
                detail.push_str(&format!(" · {:.0}h {:02}m left", hours.floor(), ((hours.fract()) * 60.0) as u32));
            } else if power > 0.0 && status.eq_ignore_ascii_case("Charging") {
                if let Some(full) = energy_full {
                    let hours = ((full - energy).max(0.0)) / power;
                    detail.push_str(&format!(" · {:.0}h {:02}m to full", hours.floor(), ((hours.fract()) * 60.0) as u32));
                }
            }
        }
        let ac = fs::read_dir("/sys/class/power_supply")
            .ok()
            .map(|it| {
                it.flatten().any(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    (n.starts_with("AC") || n.starts_with("ADP"))
                        && fs::read_to_string(e.path().join("online"))
                            .map(|v| v.trim() == "1")
                            .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        if ac && status.eq_ignore_ascii_case("Full") {
            detail = format!("{percent}% · Plugged in · Fully charged");
        }
        return Some(BatteryInfo {
            percent: Some(percent),
            status,
            detail,
        });
    }
    None
}

pub fn clock_strings(prefs: &DesktopPrefs) -> (String, String) {
    if !prefs.timezone.is_empty() && prefs.timezone != "Etc/UTC" {
        if let Ok(zone) = std::ffi::CString::new(prefs.timezone.as_str()) {
            unsafe {
                libc::setenv(b"TZ\0".as_ptr() as *const i8, zone.as_ptr(), 1);
                tzset();
            }
        }
    } else {
        unsafe {
            libc::unsetenv(b"TZ\0".as_ptr() as *const i8);
            tzset();
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&secs, &mut tm).is_null() };
    if !ok {
        return ("--:--".to_string(), String::new());
    }
    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = months.get(tm.tm_mon as usize).copied().unwrap_or("Jan");
    let weekday = weekdays.get(tm.tm_wday as usize).copied().unwrap_or("Sun");
    let clock = if prefs.clock_24h {
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    } else {
        let h = if tm.tm_hour % 12 == 0 { 12 } else { tm.tm_hour % 12 };
        format!("{h}:{:02} {}", tm.tm_min, if tm.tm_hour < 12 { "AM" } else { "PM" })
    };
    (clock, format!("{weekday}, {month} {:02}", tm.tm_mday))
}
