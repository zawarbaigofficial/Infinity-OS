// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! Shared app list, launchers and small drawing helpers for the Infinity
//! desktop background (`infinity-desktop`) and the taskbar/panel windows
//! (`infinity-panel`).
#![allow(float_literal_f32_fallback)]

use std::fs;
use std::process::{Command, Stdio};

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke, TextureHandle, Ui, Vec2,
};

use crate::icons::IconKind;
use crate::system;
use crate::theme;
use crate::windows::WindowInfo;

/// Height of the taskbar strip in pixels. The labwc rc.xml reserves this strip
/// with `<margin bottom="..."/>`, and the taskbar window is pinned there.
pub const TASKBAR_H: f32 = 56.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AppId {
    ThisPc,
    Files,
    Notepad,
    Terminal,
    Brave,
    Network,
    Monitor,
    Software,
    Settings,
    Installer,
    Screenshot,
    Trash,
}

pub struct AppEntry {
    pub id: AppId,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub icon: IconKind,
}

pub const APPS: &[AppEntry] = &[
    AppEntry {
        id: AppId::ThisPc,
        name: "This PC",
        subtitle: "Disks, partitions and home folder",
        icon: IconKind::ThisPc,
    },
    AppEntry {
        id: AppId::Files,
        name: "Infinity Files",
        subtitle: "File manager",
        icon: IconKind::Files,
    },
    AppEntry {
        id: AppId::Notepad,
        name: "Infinity Notepad",
        subtitle: "Fast text editor for notes and code",
        icon: IconKind::Notepad,
    },
    AppEntry {
        id: AppId::Terminal,
        name: "Infinity Terminal",
        subtitle: "Integrated Rust terminal",
        icon: IconKind::Terminal,
    },
    AppEntry {
        id: AppId::Brave,
        name: "Brave Browser",
        subtitle: "Default web browser",
        icon: IconKind::Brave,
    },
    AppEntry {
        id: AppId::Network,
        name: "Network & Wi-Fi",
        subtitle: "Connect to wireless networks",
        icon: IconKind::Network,
    },
    AppEntry {
        id: AppId::Monitor,
        name: "Infinity Task Manager",
        subtitle: "Task manager and performance",
        icon: IconKind::Monitor,
    },
    AppEntry {
        id: AppId::Software,
        name: "Software",
        subtitle: "Install apps and updates: Ubuntu APT and Flatpak",
        icon: IconKind::Software,
    },
    AppEntry {
        id: AppId::Settings,
        name: "Settings",
        subtitle: "System, display, network, privacy",
        icon: IconKind::Settings,
    },
    AppEntry {
        id: AppId::Installer,
        name: "Install Infinity OS",
        subtitle: "Install to a disk: partitions, user, password, sudo",
        icon: IconKind::Installer,
    },
    AppEntry {
        id: AppId::Screenshot,
        name: "Screenshot",
        subtitle: "Capture the screen to Pictures",
        icon: IconKind::Screenshot,
    },
    AppEntry {
        id: AppId::Trash,
        name: "Recycle Bin",
        subtitle: "Deleted files",
        icon: IconKind::Trash,
    },
];

pub const DESKTOP_APPS: &[AppId] = &[
    AppId::ThisPc,
    AppId::Files,
    AppId::Notepad,
    AppId::Terminal,
    AppId::Brave,
    AppId::Software,
    AppId::Settings,
    AppId::Installer,
    AppId::Trash,
];

pub const TASKBAR_APPS: &[AppId] = &[
    AppId::Files,
    AppId::Notepad,
    AppId::Brave,
    AppId::Terminal,
    AppId::Software,
    AppId::Settings,
    AppId::Monitor,
    AppId::Network,
];

pub fn app_slug(id: AppId) -> &'static str {
    match id {
        AppId::ThisPc => "thispc",
        AppId::Files => "files",
        AppId::Notepad => "notepad",
        AppId::Terminal => "terminal",
        AppId::Brave => "brave",
        AppId::Network => "network",
        AppId::Monitor => "monitor",
        AppId::Software => "software",
        AppId::Settings => "settings",
        AppId::Installer => "installer",
        AppId::Screenshot => "screenshot",
        AppId::Trash => "trash",
    }
}

pub fn app_from_slug(slug: &str) -> Option<AppId> {
    DESKTOP_APPS.iter().copied().find(|id| app_slug(*id) == slug)
}

pub fn app_entry(id: AppId) -> &'static AppEntry {
    APPS.iter().find(|app| app.id == id).unwrap_or(&APPS[0])
}

fn spawn_detached(cmd: &mut Command, label: &str) -> bool {
    match cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(_) => {
            crate::log(&format!("launched {label}"));
            true
        }
        Err(err) => {
            crate::log(&format!("launch failed for {label}: {err}"));
            false
        }
    }
}

/// Open the Infinity File Manager in a folder.
pub fn launch_files(path: &str) -> bool {
    let mut c = Command::new("infinity-file-manager");
    c.arg(path);
    spawn_detached(&mut c, "Infinity File Manager")
}

/// Open Infinity Settings on a given page (for example "--personalization").
pub fn launch_settings_page(page: &str) -> bool {
    let mut c = Command::new("infinity-settings");
    c.arg(page);
    spawn_detached(&mut c, &format!("Settings ({page})"))
}

/// Directory used for popup pid files.
pub fn runtime_dir() -> String {
    std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/tmp".to_string())
}

/// Pid file of a panel popup window ("start", "quick", "network", ...).
pub fn popup_pid_file(mode: &str) -> String {
    format!("{}/infinity-panel-{mode}.pid", runtime_dir())
}

fn pid_alive(pid: i32) -> bool {
    pid > 0 && unsafe { libc::kill(pid, 0) } == 0
}

pub fn popup_pid(mode: &str) -> Option<i32> {
    let text = fs::read_to_string(popup_pid_file(mode)).ok()?;
    let pid = text.trim().parse::<i32>().ok()?;
    if !pid_alive(pid) {
        return None;
    }
    // A stale pid file must never make us signal an unrelated process that
    // recycled the PID after a panel crash: verify the process really is
    // this popup before reporting (or closing) it.
    let cmdline = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let argv: Vec<String> = cmdline
        .split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect();
    let is_panel = argv
        .first()
        .map(|exe| exe.rsplit('/').next() == Some("infinity-panel"))
        .unwrap_or(false);
    let want = format!("--{mode}");
    if is_panel && argv.iter().any(|arg| arg == &want) {
        Some(pid)
    } else {
        None
    }
}

/// Close a popup window if it is open.
pub fn close_popup(mode: &str) {
    if let Some(pid) = popup_pid(mode) {
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
    }
    let _ = fs::remove_file(popup_pid_file(mode));
}

/// Open a popup window (replacing any old one with the same mode).
pub fn open_popup(mode: &str, args: &[&str]) -> bool {
    close_popup(mode);
    let mut c = Command::new("infinity-panel");
    c.args(args);
    if spawn_detached(&mut c, &format!("panel --{mode}")) {
        true
    } else {
        false
    }
}

/// Toggle a popup window from the taskbar.
pub fn toggle_popup(mode: &str, args: &[&str]) -> bool {
    if popup_pid(mode).is_some() {
        close_popup(mode);
        true
    } else {
        open_popup(mode, args)
    }
}

/// Launch a shell app as its own normal window.
pub fn launch_external(id: AppId) -> bool {
    match id {
        AppId::ThisPc => open_popup(
            "drives",
            &["--drives"],
        ),
        AppId::Files => launch_files(&system::home_dir()),
        AppId::Trash => {
            let trash = format!("{}/.local/share/Trash", system::home_dir());
            if std::path::Path::new(&trash).is_dir() {
                launch_files(&trash)
            } else {
                launch_files(&system::home_dir())
            }
        }
        AppId::Brave => {
            let mut c = Command::new("brave-browser");
            spawn_detached(&mut c, "Brave Browser")
        }
        AppId::Monitor => {
            let mut c = Command::new("infinity-task-manager");
            spawn_detached(&mut c, "Infinity Task Manager")
        }
        AppId::Software => {
            let mut c = Command::new("gnome-software");
            spawn_detached(&mut c, "Software")
        }
        AppId::Notepad => {
            let mut c = Command::new("infinity-notepad");
            spawn_detached(&mut c, "Infinity Notepad")
        }
        AppId::Settings => {
            let mut c = Command::new("infinity-settings");
            spawn_detached(&mut c, "Settings")
        }
        AppId::Installer => {
            let mut c = Command::new("infinity-terminal");
            c.env("INFINITY_TERMINAL_SHELL", "/usr/bin/infinity-install");
            spawn_detached(&mut c, "Install Infinity OS")
        }
        AppId::Screenshot => {
            let mut c = Command::new("infinity-screenshot");
            spawn_detached(&mut c, "Screenshot")
        }
        AppId::Terminal => {
            let mut c = Command::new("infinity-terminal");
            spawn_detached(&mut c, "Infinity Terminal")
        }
        AppId::Network => false,
    }
}

/// Power off / restart through the setuid helper (root or passwordless sudo).
pub fn power_off() {
    crate::log("power off requested");
    run_power("poweroff");
}

pub fn restart() {
    crate::log("restart requested");
    run_power("reboot");
}

/// Lock the session with the Wayland lock screen (`infinity-lock`).
pub fn lock_screen() -> bool {
    let mut c = Command::new("infinity-lock");
    spawn_detached(&mut c, "Lock screen")
}

fn run_power(mode: &str) {
    let direct = Command::new("/usr/bin/infinity-power")
        .arg(mode)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if direct.map(|s| s.success()).unwrap_or(false) {
        return;
    }
    let _ = Command::new("/usr/bin/sudo")
        .args(["-n", "/usr/bin/infinity-power", mode])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Pixel size that gives a sharp texture for a logical icon rectangle.
pub fn icon_px(ctx: &egui::Context, rect: Rect) -> u32 {
    let px = rect.width().max(rect.height()) * ctx.pixels_per_point();
    (px.round() as u32).clamp(16, 512)
}

/// Match an open window (from the Wayland protocol) to a pinned taskbar app.
pub fn app_window_matches(id: AppId, w: &WindowInfo) -> bool {
    let app_id = w.app_id.to_lowercase();
    let title = w.title.to_lowercase();
    match id {
        AppId::Files => {
            app_id.contains("file") || app_id.contains("slint") || title.contains("file manager")
        }
        AppId::Notepad => app_id.contains("notepad") || title.contains("notepad"),
        AppId::Brave => app_id.contains("brave") || app_id.contains("chrom") || title.contains("brave"),
        AppId::Terminal => {
            app_id.contains("terminal") || app_id.contains("foot") || title.contains("terminal")
        }
        AppId::Software => app_id.contains("gnome-software") || title.contains("software"),
        AppId::Settings => app_id.contains("settings") || title == "settings",
        AppId::Monitor => app_id.contains("task-manager") || title.contains("task manager"),
        AppId::ThisPc
        | AppId::Network
        | AppId::Screenshot
        | AppId::Trash
        | AppId::Installer => false,
    }
}

/// Pinned taskbar / shell app that belongs to an open window.
pub fn app_id_for_window(w: &WindowInfo) -> Option<AppId> {
    [
        AppId::Files,
        AppId::Notepad,
        AppId::Brave,
        AppId::Terminal,
        AppId::Software,
        AppId::Settings,
        AppId::Monitor,
    ]
    .into_iter()
    .find(|id| app_window_matches(*id, w))
}

/// Centered label with a soft dark shadow, readable on bright wallpapers.
pub fn paint_label_shadow(p: &Painter, pos: Pos2, text: &str, font: FontId, color: Color32) {
    p.text(
        pos + Vec2::new(0.0, 1.0),
        Align2::CENTER_CENTER,
        text,
        font.clone(),
        Color32::from_black_alpha(190),
    );
    p.text(pos, Align2::CENTER_CENTER, text, font, color);
}

/// Draw an app icon. Uses the pre-sized sharp texture when one exists,
/// otherwise a crisp vector glyph (installer, generic windows).
pub fn paint_icon(ui: &Ui, rect: Rect, tex: Option<&TextureHandle>, kind: IconKind) {
    if let Some(tex) = tex {
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    // Installer icon: green download arrow into a disk tray (drawn, no PNG).
    if let IconKind::Installer = kind {
        let p = ui.painter().clone();
        let green = Color32::from_rgb(0x4D, 0xFF, 0x7C);
        p.rect_filled(
            rect,
            Rounding::same(rect.width() * 0.22),
            Color32::from_rgb(0x08, 0x33, 0x1B),
        );
        p.rect_stroke(
            rect,
            Rounding::same(rect.width() * 0.22),
            Stroke::new(1.5, green),
        );
        let c = rect.center();
        let s = rect.width() / 48.0;
        p.line_segment(
            [c + Vec2::new(0.0, -15.0 * s), c + Vec2::new(0.0, 4.0 * s)],
            Stroke::new(3.0 * s, green),
        );
        for (x, y) in [(-7.0, -2.0), (7.0, -2.0)] {
            p.line_segment(
                [c + Vec2::new(x * s, y * s), c + Vec2::new(0.0, 5.0 * s)],
                Stroke::new(3.0 * s, green),
            );
        }
        for seg in [
            [Vec2::new(-12.0, 10.0), Vec2::new(12.0, 10.0)],
            [Vec2::new(-12.0, 10.0), Vec2::new(-12.0, 14.0)],
            [Vec2::new(12.0, 10.0), Vec2::new(12.0, 14.0)],
            [Vec2::new(-12.0, 14.0), Vec2::new(12.0, 14.0)],
        ] {
            p.line_segment(
                [
                    c + Vec2::new(seg[0].x * s, seg[0].y * s),
                    c + Vec2::new(seg[1].x * s, seg[1].y * s),
                ],
                Stroke::new(3.0 * s, green),
            );
        }
        return;
    }
    // Generic application window glyph for apps without a resolvable icon.
    let p = ui.painter().clone();
    let radius = rect.width() * 0.22;
    p.rect_filled(rect, Rounding::same(radius), theme::ELEVATED);
    p.rect_stroke(
        rect,
        Rounding::same(radius),
        Stroke::new(1.0, theme::BORDER_STRONG),
    );
    let win = Rect::from_center_size(
        rect.center(),
        Vec2::new(rect.width() * 0.52, rect.height() * 0.42),
    );
    p.rect_stroke(
        win,
        Rounding::same(rect.width() * 0.06),
        Stroke::new(1.4, theme::TEXT),
    );
    p.hline(
        win.x_range(),
        win.top() + win.height() * 0.32,
        Stroke::new(1.2, theme::TEXT),
    );
    p.circle_filled(
        Pos2::new(
            win.left() + win.height() * 0.16,
            win.top() + win.height() * 0.16,
        ),
        rect.width() * 0.028,
        theme::ACCENT_CYAN,
    );
}

pub fn draw_wifi_glyph(p: &Painter, base: Pos2, color: Color32) {
    p.circle_filled(base, 1.6, color);
    for (radius, width) in [(6.0, 1.5), (11.0, 1.5)] {
        p.add(egui::Shape::line(
            (0..13)
                .map(|i| {
                    let angle = (-135.0 + i as f32 * (90.0 / 12.0)).to_radians();
                    Pos2::new(base.x + radius * angle.cos(), base.y + radius * angle.sin())
                })
                .collect(),
            Stroke::new(width, color),
        ));
    }
}

pub fn draw_wifi_bars(p: &Painter, base: Pos2, signal: u8, accent: Color32) {
    let active = ((signal as f32 / 100.0) * 4.0).ceil().clamp(1.0, 4.0) as i32;
    for i in 0..4 {
        let height = 4.5 + i as f32 * 3.0;
        let bar = Rect::from_min_size(
            Pos2::new(base.x - 10.0 + i as f32 * 6.0, base.y - height),
            Vec2::new(4.0, height),
        );
        let color = if (i as i32) < active {
            accent
        } else {
            Color32::from_white_alpha(55)
        };
        p.rect_filled(bar, Rounding::same(1.0), color);
    }
}
