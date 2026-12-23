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
    self, Color32, FontFamily, FontId, Margin, RichText, Rounding, Shadow, Stroke, TextStyle, Vec2,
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
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const ACCENT_RED: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);

/// Version string shown in Settings. Must match `RELEASE` and the Cargo
/// workspace version (`1.0.0-beta`).
pub const OS_VERSION_NAME: &str = "Infinity OS 1.0 Beta";
pub const OS_VERSION_NUMBER: &str = "1.0.0-beta";

pub fn config_dir() -> PathBuf {
    home_dir().join(".config/infinity-desktop")
}

pub fn config_file() -> PathBuf {
    config_dir().join("settings.conf")
}

pub fn home_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    if !home.is_empty() && home != "/root" {
        return PathBuf::from(home);
    }
    // Fall back to the real uid's /etc/passwd home, never a hardcoded path.
    let uid = unsafe { libc::getuid() };
    if let Ok(passwd) = fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let mut fields = line.split(':');
            let name = fields.next().unwrap_or("");
            let _pass = fields.next();
            let id = fields.next().unwrap_or("");
            let _gid = fields.next();
            let _gecos = fields.next();
            let dir = fields.next().unwrap_or("");
            if !name.is_empty() && id.parse::<u32>().ok() == Some(uid) && !dir.is_empty() {
                return PathBuf::from(dir);
            }
        }
    }
    PathBuf::from("/home/live")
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
    OS_VERSION_NAME.to_string()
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

// ---------------------------------------------------------------------------
// Colored vector badges and clean UI building blocks
// ---------------------------------------------------------------------------

/// Vector badge icons. They are drawn with the egui painter, so they never
/// depend on a font glyph being installed (no empty boxes, no red missing
/// glyph triangles).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BadgeIcon {
    System,
    Personalization,
    Network,
    Devices,
    Apps,
    Accounts,
    Time,
    Keyboard,
    Mouse,
    Privacy,
    Firewall,
    About,
    App,
    Package,
    Check,
    Dot,
}

pub fn badge_color(icon: BadgeIcon) -> Color32 {
    match icon {
        BadgeIcon::System => Color32::from_rgb(0x63, 0xB5, 0xFF),
        BadgeIcon::Personalization => Color32::from_rgb(0xA7, 0x7B, 0xFF),
        BadgeIcon::Network => Color32::from_rgb(0x3B, 0xE0, 0xD8),
        BadgeIcon::Devices => Color32::from_rgb(0x7A, 0x9C, 0xFF),
        BadgeIcon::Apps => Color32::from_rgb(0x4A, 0xDE, 0x80),
        BadgeIcon::Accounts => Color32::from_rgb(0xFB, 0x92, 0x3C),
        BadgeIcon::Time => Color32::from_rgb(0xFB, 0xBF, 0x24),
        BadgeIcon::Keyboard => Color32::from_rgb(0x2D, 0xD4, 0xBF),
        BadgeIcon::Mouse => Color32::from_rgb(0xF4, 0x72, 0xB6),
        BadgeIcon::Privacy => Color32::from_rgb(0xF8, 0x71, 0x71),
        BadgeIcon::Firewall => Color32::from_rgb(0xFF, 0xA8, 0x4D),
        BadgeIcon::About => Color32::from_rgb(0x63, 0xE2, 0xFF),
        BadgeIcon::App => Color32::from_rgb(0x7D, 0xC8, 0xFF),
        BadgeIcon::Package => Color32::from_rgb(0xB4, 0x7E, 0xFF),
        BadgeIcon::Check => ACCENT_GREEN,
        BadgeIcon::Dot => ACCENT,
    }
}

fn badge_arc(p: &egui::Painter, center: egui::Pos2, radius: f32, start: f32, end: f32, stroke: Stroke) {
    let steps = 10;
    let pts: Vec<egui::Pos2> = (0..=steps)
        .map(|i| {
            let t = start + (end - start) * i as f32 / steps as f32;
            egui::Pos2::new(center.x + radius * t.cos(), center.y + radius * t.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts, stroke));
}

/// Draw a colored rounded badge with a crisp vector icon inside `rect`.
pub fn paint_badge(painter: &egui::Painter, rect: egui::Rect, icon: BadgeIcon) {
    let color = badge_color(icon);
    let radius = Rounding::same(rect.width() * 0.26);
    painter.rect_filled(
        rect,
        radius,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 44),
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 150)),
    );
    let c = rect.center();
    let s = rect.width().min(rect.height()) / 24.0;
    let white = Color32::from_rgb(0xF4, 0xF7, 0xFD);
    let st = Stroke::new((1.7 * s).max(1.1), white);
    let dot = |x: f32, y: f32, r: f32| {
        painter.circle_filled(c + egui::Vec2::new(x * s, y * s), r * s, white);
    };
    match icon {
        BadgeIcon::System => {
            let screen = egui::Rect::from_center_size(c + egui::Vec2::new(0.0, -1.5 * s), egui::Vec2::new(13.0 * s, 9.0 * s));
            painter.rect_stroke(screen, Rounding::same(1.6 * s), st);
            painter.line_segment([c + egui::Vec2::new(0.0, 3.0 * s), c + egui::Vec2::new(0.0, 6.5 * s)], st);
            painter.line_segment([c + egui::Vec2::new(-4.5 * s, 6.5 * s), c + egui::Vec2::new(4.5 * s, 6.5 * s)], st);
        }
        BadgeIcon::Personalization => {
            painter.circle_stroke(c, 6.0 * s, st);
            dot(-2.4, -1.8, 1.0);
            dot(1.2, -2.8, 1.0);
            dot(2.8, 0.8, 1.0);
        }
        BadgeIcon::Network => {
            dot(0.0, 4.6, 1.3);
            badge_arc(painter, c + egui::Vec2::new(0.0, 4.6 * s), 4.6 * s, -135f32.to_radians(), -45f32.to_radians(), st);
            badge_arc(painter, c + egui::Vec2::new(0.0, 4.6 * s), 8.2 * s, -135f32.to_radians(), -45f32.to_radians(), st);
        }
        BadgeIcon::Devices => {
            painter.line_segment([c + egui::Vec2::new(0.0, -6.5 * s), c + egui::Vec2::new(0.0, 6.5 * s)], st);
            for pts in [
                [(0.0, -6.5), (4.2, -3.2), (-3.2, 2.4)],
                [(0.0, 6.5), (4.2, 3.2), (-3.2, -2.4)],
            ] {
                painter.add(egui::Shape::line(
                    pts.iter().map(|(x, y)| c + egui::Vec2::new(x * s, y * s)).collect(),
                    st,
                ));
            }
        }
        BadgeIcon::Apps => {
            for (x, y) in [(-4.6, -4.6), (1.2, -4.6), (-4.6, 1.2), (1.2, 1.2)] {
                let r = egui::Rect::from_min_size(c + egui::Vec2::new(x * s, y * s), egui::Vec2::splat(3.4 * s));
                painter.rect_filled(r, Rounding::same(0.8 * s), white);
            }
        }
        BadgeIcon::Accounts => {
            painter.circle_filled(c + egui::Vec2::new(0.0, -3.2 * s), 2.8 * s, white);
            let body = egui::Rect::from_min_size(c + egui::Vec2::new(-5.5 * s, 1.2 * s), egui::Vec2::new(11.0 * s, 5.6 * s));
            painter.rect_filled(body, Rounding::same(2.6 * s), white);
        }
        BadgeIcon::Time => {
            painter.circle_stroke(c, 6.2 * s, st);
            painter.line_segment([c + egui::Vec2::new(0.0, -3.4 * s), c], st);
            painter.line_segment([c, c + egui::Vec2::new(2.8 * s, 1.8 * s)], st);
        }
        BadgeIcon::Keyboard => {
            let r = egui::Rect::from_center_size(c, egui::Vec2::new(14.0 * s, 9.0 * s));
            painter.rect_stroke(r, Rounding::same(1.6 * s), st);
            for x in [-4.2, -1.4, 1.4, 4.2] {
                dot(x, -2.0, 0.75);
            }
            painter.line_segment([c + egui::Vec2::new(-3.5 * s, 2.2 * s), c + egui::Vec2::new(3.5 * s, 2.2 * s)], st);
        }
        BadgeIcon::Mouse => {
            let r = egui::Rect::from_center_size(c, egui::Vec2::new(7.6 * s, 13.0 * s));
            painter.rect_stroke(r, Rounding::same(3.8 * s), st);
            painter.line_segment([c + egui::Vec2::new(0.0, -6.5 * s), c + egui::Vec2::new(0.0, -1.6 * s)], st);
        }
        BadgeIcon::Privacy => {
            let pts = vec![
                c + egui::Vec2::new(0.0, -7.0 * s),
                c + egui::Vec2::new(5.8 * s, -4.6 * s),
                c + egui::Vec2::new(5.2 * s, 1.8 * s),
                c + egui::Vec2::new(0.0, 7.0 * s),
                c + egui::Vec2::new(-5.2 * s, 1.8 * s),
                c + egui::Vec2::new(-5.8 * s, -4.6 * s),
            ];
            painter.add(egui::Shape::convex_polygon(pts, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 190), st));
            painter.add(egui::Shape::line(
                vec![
                    c + egui::Vec2::new(-2.6 * s, 0.2 * s),
                    c + egui::Vec2::new(-0.4 * s, 2.6 * s),
                    c + egui::Vec2::new(3.0 * s, -2.0 * s),
                ],
                Stroke::new((1.9 * s).max(1.2), white),
            ));
        }
        BadgeIcon::Firewall => {
            let r = egui::Rect::from_center_size(c, egui::Vec2::new(13.0 * s, 11.0 * s));
            painter.rect_stroke(r, Rounding::same(1.4 * s), st);
            painter.line_segment([c + egui::Vec2::new(-6.5 * s, 0.0), c + egui::Vec2::new(6.5 * s, 0.0)], st);
            painter.line_segment([c + egui::Vec2::new(-2.2 * s, -5.5 * s), c + egui::Vec2::new(-2.2 * s, 0.0)], st);
            painter.line_segment([c + egui::Vec2::new(2.2 * s, 0.0), c + egui::Vec2::new(2.2 * s, 5.5 * s)], st);
        }
        BadgeIcon::About => {
            painter.circle_stroke(c + egui::Vec2::new(-3.0 * s, 0.0), 3.6 * s, st);
            painter.circle_stroke(c + egui::Vec2::new(3.0 * s, 0.0), 3.6 * s, st);
        }
        BadgeIcon::App => {
            let r = egui::Rect::from_center_size(c, egui::Vec2::new(12.0 * s, 10.5 * s));
            painter.rect_stroke(r, Rounding::same(1.8 * s), st);
            painter.line_segment([c + egui::Vec2::new(-6.0 * s, -2.6 * s), c + egui::Vec2::new(6.0 * s, -2.6 * s)], st);
            dot(-3.8, -4.3, 0.8);
            dot(-1.6, -4.3, 0.8);
        }
        BadgeIcon::Package => {
            let r = egui::Rect::from_center_size(c, egui::Vec2::new(11.5 * s, 11.0 * s));
            painter.rect_stroke(r, Rounding::same(1.4 * s), st);
            painter.line_segment([c + egui::Vec2::new(-5.7 * s, -2.6 * s), c + egui::Vec2::new(5.7 * s, -2.6 * s)], st);
            painter.line_segment([c + egui::Vec2::new(0.0, -2.6 * s), c + egui::Vec2::new(0.0, -5.5 * s)], st);
            dot(0.0, 2.2, 1.1);
        }
        BadgeIcon::Check => {
            painter.add(egui::Shape::line(
                vec![
                    c + egui::Vec2::new(-4.4 * s, 0.2 * s),
                    c + egui::Vec2::new(-1.2 * s, 3.4 * s),
                    c + egui::Vec2::new(4.6 * s, -3.4 * s),
                ],
                Stroke::new((2.2 * s).max(1.4), white),
            ));
        }
        BadgeIcon::Dot => {
            dot(0.0, 0.0, 3.2);
        }
    }
}

/// Green/gray status pill: a colored dot plus a short label.
pub fn status_pill(ui: &mut egui::Ui, label: &str, active: bool) {
    let color = if active { ACCENT_GREEN } else { TEXT_DIM };
    let text = format!("{}  {}", if active { "Active" } else { "Inactive" }, label);
    let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(12.0), TEXT);
    let size = egui::vec2(galley.size().x + 34.0, 26.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(
        rect,
        Rounding::same(13.0),
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 34),
    );
    p.rect_stroke(
        rect,
        Rounding::same(13.0),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 160)),
    );
    p.circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 4.0, color);
    p.galley(egui::pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);
}

/// Horizontal usage bar (0.0..=1.0) with rounded ends.
pub fn usage_bar(ui: &mut egui::Ui, ratio: f32, color: Color32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 7.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(3.5), Color32::from_white_alpha(22));
    let filled = rect.width() * ratio.clamp(0.0, 1.0);
    if filled > 0.5 {
        p.rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(filled.max(7.0).min(rect.width()), rect.height())),
            Rounding::same(3.5),
            color,
        );
    }
}

/// A rounded stat card: colored badge, small label, value and optional bar.
pub fn stat_tile(
    ui: &mut egui::Ui,
    icon: BadgeIcon,
    label: &str,
    value: &str,
    bar: Option<(f32, Color32)>,
) {
    egui::Frame::none()
        .fill(ELEVATED)
        .rounding(Rounding::same(9.0))
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (badge_rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                paint_badge(ui.painter(), badge_rect, icon);
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(label).size(11.0).color(TEXT_DIM));
                    ui.add(
                        egui::Label::new(RichText::new(value).size(13.5).strong().color(TEXT))
                            .wrap(),
                    );
                });
            });
            if let Some((ratio, color)) = bar {
                ui.add_space(6.0);
                usage_bar(ui, ratio, color);
            }
        });
}

/// Command output in a neat box that only appears when there is text. It is
/// collapsed by default so raw CLI lines do not fill the page.
pub fn collapsible_output(ui: &mut egui::Ui, id_salt: &str, title: &str, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    egui::CollapsingHeader::new(RichText::new(title).size(12.5).color(TEXT_DIM))
        .id_salt(id_salt)
        .default_open(false)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt((id_salt, "scroll"))
                .max_height(200.0)
                .show(ui, |ui| {
                    monospace(ui, text);
                });
        });
}

/// Small dark command-output box used by `collapsible_output`.
pub fn monospace(ui: &mut egui::Ui, text: &str) {
    egui::Frame::none()
        .fill(Color32::from_rgb(0x0B, 0x0E, 0x15))
        .rounding(Rounding::same(7.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(RichText::new(text).monospace().size(11.5).color(TEXT)).wrap(),
            );
        });
}

/// A permission/preference row: checkbox, title and short description.
pub fn toggle_row(ui: &mut egui::Ui, checked: &mut bool, title: &str, description: &str) -> bool {
    let mut changed = false;
    egui::Frame::none()
        .fill(ELEVATED)
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(12.0, 9.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            changed = ui.checkbox(checked, RichText::new(title).size(13.0)).changed();
            ui.add_space(2.0);
            ui.label(RichText::new(description).size(11.0).color(TEXT_DIM));
        });
    ui.add_space(4.0);
    changed
}
