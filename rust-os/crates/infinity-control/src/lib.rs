// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! Shared helpers for Infinity Settings and the other Infinity control apps.
#![allow(float_literal_f32_fallback)]

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use eframe::egui::{
    self, Color32, FontFamily, FontId, Margin, Rounding, Shadow, Stroke, TextStyle, Vec2,
};

pub const CANVAS: Color32 = Color32::from_rgb(0x0F, 0x11, 0x17);
pub const SURFACE: Color32 = Color32::from_rgb(0x18, 0x1B, 0x24);
pub const ELEVATED: Color32 = Color32::from_rgb(0x22, 0x26, 0x34);
pub const HOVER: Color32 = Color32::from_rgb(0x2A, 0x30, 0x44);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x12, 0x15, 0x1E);
pub const BORDER: Color32 = Color32::from_rgba_premultiplied(28, 28, 28, 28);
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xEC, 0xF5);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x9A, 0xA4, 0xB8);
pub const ACCENT: Color32 = Color32::from_rgb(0x63, 0xE2, 0xFF);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);

pub fn config_dir() -> PathBuf {
    home_dir().join(".config/infinity-desktop")
}

pub fn config_file() -> PathBuf {
    config_dir().join("settings.conf")
}

pub fn home_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/live".to_string());
    if home.is_empty() || home == "/root" {
        PathBuf::from("/home/live")
    } else {
        PathBuf::from(home)
    }
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(20.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.interact_size = Vec2::new(38.0, 30.0);

    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = CANVAS;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_rounding = Rounding::same(12.0);
    visuals.window_shadow = Shadow {
        offset: Vec2::new(0.0, 12.0),
        blur: 32.0,
        spread: 0.0,
        color: Color32::from_black_alpha(120),
    };
    visuals.extreme_bg_color = Color32::from_rgb(0x0C, 0x0E, 0x14);
    visuals.faint_bg_color = Color32::from_rgb(0x14, 0x17, 0x20);
    visuals.selection = egui::style::Selection {
        bg_fill: Color32::from_rgba_unmultiplied(0x63, 0xE2, 0xFF, 70),
        stroke: Stroke::new(1.0, ACCENT),
    };
    let inactive = egui::style::WidgetVisuals {
        bg_fill: ELEVATED,
        weak_bg_fill: ELEVATED,
        bg_stroke: Stroke::new(1.0, BORDER),
        rounding: Rounding::same(7.0),
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    let hovered = egui::style::WidgetVisuals {
        bg_fill: HOVER,
        weak_bg_fill: HOVER,
        bg_stroke: Stroke::new(1.0, Color32::from_white_alpha(40)),
        rounding: Rounding::same(7.0),
        fg_stroke: Stroke::new(1.0, Color32::WHITE),
        expansion: 0.0,
    };
    visuals.widgets.noninteractive = inactive;
    visuals.widgets.inactive = inactive;
    visuals.widgets.hovered = hovered;
    visuals.widgets.active = hovered;
    visuals.widgets.open = inactive;
    style.visuals = visuals;
    ctx.set_style(style);
    // Apply the display scale saved by Infinity Settings (100 = normal).
    let scale = config_value(&read_config(), "ui_scale", "100")
        .parse::<f32>()
        .unwrap_or(100.0)
        .clamp(75.0, 200.0)
        / 100.0;
    ctx.set_zoom_factor(scale);
}

/// A card with the Windows 11 settings style: rounded surface, thin border.
pub fn card(ui: &mut egui::Ui, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(SURFACE)
        .rounding(Rounding::same(10.0))
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(title).size(15.5).strong());
            ui.add_space(4.0);
            add_contents(ui);
        });
    ui.add_space(10.0);
}

pub fn section_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).size(24.0).strong());
    ui.label(egui::RichText::new(subtitle).color(TEXT_DIM).size(12.5));
    ui.add_space(12.0);
}

pub fn button(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(13.0))
            .fill(ELEVATED)
            .min_size(Vec2::new(86.0, 32.0)),
    )
    .clicked()
}

pub fn primary_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).size(13.0).strong())
            .fill(ACCENT_BLUE)
            .min_size(Vec2::new(92.0, 32.0)),
    )
    .clicked()
}

pub fn read_config() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Ok(text) = fs::read_to_string(config_file()) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    map
}

pub fn write_config(map: &BTreeMap<String, String>) -> Result<(), String> {
    fs::create_dir_all(config_dir()).map_err(|e| e.to_string())?;
    let mut text = String::from("# Infinity OS desktop settings\n");
    for (k, v) in map {
        text.push_str(k);
        text.push('=');
        text.push_str(v);
        text.push('\n');
    }
    fs::write(config_file(), text).map_err(|e| e.to_string())
}

pub fn config_value(map: &BTreeMap<String, String>, key: &str, default: &str) -> String {
    map.get(key).cloned().unwrap_or_else(|| default.to_string())
}

pub fn set_config(key: &str, value: &str) -> Result<(), String> {
    let mut map = read_config();
    map.insert(key.to_string(), value.to_string());
    write_config(&map)
}

pub fn cmd_output(program: &str, args: &[&str]) -> String {
    match Command::new(program).args(args).output() {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if text.is_empty() {
                text = err;
            } else if !err.is_empty() {
                text.push('\n');
                text.push_str(&err);
            }
            if text.is_empty() {
                format!("exit {}", out.status)
            } else {
                text
            }
        }
        Err(err) => format!("{program}: {err}"),
    }
}

/// Write a root-owned system file. Falls back to passwordless sudo when the
/// desktop runs as a normal user (live image and installed system).
pub fn write_system_file(path: &str, text: &str) -> bool {
    if fs::write(path, text).is_ok() {
        return true;
    }
    Command::new("/usr/bin/sudo")
        .args(["-n", "/usr/bin/tee", "--", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            child.wait()
        })
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn shell(script: &str) -> String {
    cmd_output("/bin/sh", &["-c", script])
}

pub fn read_trim(path: &str) -> String {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn os_pretty_name() -> String {
    let text = read_trim("/etc/os-release");
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
            return v.trim_matches('"').to_string();
        }
    }
    "Infinity OS 1.5".to_string()
}

pub fn installed_packages() -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    if let Ok(out) = Command::new("dpkg-query")
        .args(["-W", "-f=${Package} ${db:Status-Abbrev}\n"])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let mut it = line.split_whitespace();
            if let (Some(name), Some(status)) = (it.next(), it.next()) {
                if status.starts_with("ii") {
                    set.insert(name.to_string());
                }
            }
        }
    }
    set
}

pub fn package_installed(pkg: &str) -> bool {
    Command::new("dpkg-query")
        .args(["-W", "-f=${db:Status-Abbrev}", pkg])
        .output()
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).starts_with("ii"))
        .unwrap_or(false)
}

/// Run an apt command with a non-interactive frontend. Works as root or with
/// passwordless sudo on the live image. A non-root desktop user cannot run
/// apt-get directly, so go through sudo instead of failing on the dpkg lock.
pub fn apt_command(args: &[&str]) -> String {
    let is_root = unsafe { libc::getuid() } == 0;
    let output = if is_root {
        Command::new("/usr/bin/apt-get")
            .args(args)
            .env("DEBIAN_FRONTEND", "noninteractive")
            .env("APT_LISTCHANGES_FRONTEND", "none")
            .output()
    } else {
        Command::new("/usr/bin/sudo")
            .arg("-n")
            .arg("/usr/bin/apt-get")
            .args(args)
            .env("DEBIAN_FRONTEND", "noninteractive")
            .env("APT_LISTCHANGES_FRONTEND", "none")
            .output()
    };
    match output {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&out.stderr));
            if text.trim().is_empty() && !out.status.success() {
                text = format!(
                    "apt-get failed ({}); on an installed system, run `sudo apt {}` in Infinity Terminal",
                    out.status,
                    args.join(" ")
                );
            }
            text
        }
        Err(e) => format!("apt-get failed: {e}"),
    }
}

pub fn sync_time_now() -> String {
    if Path::new("/usr/lib/infinity/time-sync").is_file() {
        return cmd_output("/usr/lib/infinity/time-sync", &[]);
    }
    let header = cmd_output(
        "curl",
        &["-fsSI", "--max-time", "8", "https://www.cloudflare.com"],
    );
    for line in header.lines() {
        if let Some(value) = line
            .strip_prefix("date:")
            .or_else(|| line.strip_prefix("Date:"))
        {
            let value = value.trim();
            let out = cmd_output("date", &["-u", "-s", value]);
            return if out.is_empty() {
                "Time synced".to_string()
            } else {
                out
            };
        }
    }
    "Could not reach a time server".to_string()
}

pub fn run_background<F>(job: F) -> std::sync::mpsc::Receiver<String>
where
    F: FnOnce() -> String + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job());
    });
    rx
}

pub fn write_file(path: &str, content: &str) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut f = fs::File::create(path).map_err(|e| e.to_string())?;
    f.write_all(content.as_bytes()).map_err(|e| e.to_string())
}
