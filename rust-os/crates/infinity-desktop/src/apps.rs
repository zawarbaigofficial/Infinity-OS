// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! Shared app list, launchers and small drawing helpers for the Infinity
//! desktop background (`infinity-desktop`) and the taskbar/panel windows
//! (`infinity-panel`).
#![allow(float_literal_f32_fallback)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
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

/// Like `app_from_slug`, but also finds apps that are not desktop shortcuts
/// (Network & Wi-Fi). Taskbar pins use this lookup.
pub fn app_from_slug_any(slug: &str) -> Option<AppId> {
    APPS.iter().map(|a| a.id).find(|id| app_slug(*id) == slug)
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
    // The taskbar options menu shares the windowmenu window rule/pid file.
    let alias = mode == "windowmenu" && argv.iter().any(|arg| arg == "--taskbarmenu");
    if is_panel && (alias || argv.iter().any(|arg| arg == &want)) {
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

// ---------------------------------------------------------------------------
// Dynamic application menu: installed `.desktop` entries
// ---------------------------------------------------------------------------

/// One installed application parsed from a `.desktop` file.
#[derive(Clone, Debug)]
pub struct DesktopApp {
    /// Desktop file stem, for example `org.gnome.Calculator`.
    pub id: String,
    pub name: String,
    pub comment: String,
    pub icon: String,
    /// Parsed argv with desktop field codes (`%u`, `%U`, `%f`, ...) removed.
    pub exec: Vec<String>,
    pub terminal: bool,
    pub startup_wm_class: String,
}

/// Application directories scanned for `.desktop` files. User directories come
/// after system directories, so a user override replaces the system entry.
fn desktop_dirs() -> Vec<String> {
    let home = system::home_dir();
    let mut dirs: Vec<String> = Vec::new();
    // XDG_DATA_DIRS (system, lowest priority first) then XDG_DATA_HOME.
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    for base in data_dirs.split(':').filter(|d| d.starts_with('/')) {
        dirs.push(format!("{base}/applications"));
    }
    for d in [
        "/usr/share/applications",
        "/usr/local/share/applications",
        "/var/lib/flatpak/exports/share/applications",
    ] {
        if !dirs.iter().any(|x| x == d) { dirs.push(d.to_string()); }
    }
    let data_home = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|d| d.starts_with('/'))
        .unwrap_or_else(|| format!("{home}/.local/share"));
    dirs.push(format!("{data_home}/applications"));
    dirs.push(format!("{home}/.local/share/flatpak/exports/share/applications"));
    dirs
}

fn collect_desktop_files(dir: &std::path::Path, depth: usize, out: &mut Vec<std::path::PathBuf>) {
    if depth > 3 { return; }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_desktop_files(&path, depth + 1, out);
        } else if path.extension().map(|e| e == "desktop").unwrap_or(false) {
            out.push(path);
        }
    }
}

/// Split an `Exec=` line into argv the way the desktop entry spec does:
/// single and double quotes group words, a backslash escapes the next char.
fn split_exec(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    in_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                        in_token = true;
                    }
                }
                c if c.is_whitespace() => {
                    if in_token {
                        tokens.push(std::mem::take(&mut cur));
                        in_token = false;
                    }
                }
                _ => {
                    cur.push(c);
                    in_token = true;
                }
            },
        }
    }
    if in_token {
        tokens.push(cur);
    }
    tokens
}

/// Remove desktop field codes (`%u`, `%U`, `%f`, `%F`, `%i`, ...) from one
/// argument. `%%` becomes a literal `%`. Empty results are dropped later.
fn strip_field_codes(token: &str) -> String {
    let mut out = String::new();
    let mut chars = token.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('u' | 'U' | 'f' | 'F' | 'd' | 'D' | 'n' | 'N' | 'i' | 'c' | 'k' | 'v' | 'm') => {}
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

/// Parse a `.desktop` file. Returns None for non-app entries, hidden entries
/// and entries with `NoDisplay=true` or `Hidden=true`.
fn parse_desktop_file(id: &str, text: &str) -> Option<DesktopApp> {
    let mut in_entry = false;
    let mut name = String::new();
    let mut comment = String::new();
    let mut icon = String::new();
    let mut exec = String::new();
    let mut terminal = false;
    let mut startup_wm_class = String::new();
    let mut type_app = false;
    let mut hidden = false;
    let mut only_show_in: Vec<String> = Vec::new();
    let mut not_show_in: Vec<String> = Vec::new();
    let mut try_exec = String::new();
    let mut dbus_activatable = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            if in_entry {
                break;
            }
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key.contains('[') {
            // Localized values such as Name[de]=... are not used.
            continue;
        }
        match key {
            "Type" => type_app = value == "Application",
            "Name" => name = value.to_string(),
            "Comment" => comment = value.to_string(),
            "Icon" => icon = value.to_string(),
            "Exec" => exec = value.to_string(),
            "Terminal" => terminal = value.eq_ignore_ascii_case("true"),
            "StartupWMClass" => startup_wm_class = value.to_string(),
            "OnlyShowIn" => only_show_in = value.split(';').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect(),
            "NotShowIn" => not_show_in = value.split(';').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect(),
            "TryExec" => try_exec = value.to_string(),
            "DBusActivatable" => dbus_activatable = value.eq_ignore_ascii_case("true"),
            "NoDisplay" | "Hidden" => {
                if value.eq_ignore_ascii_case("true") {
                    hidden = true;
                }
            }
            _ => {}
        }
    }
    if !type_app || hidden || name.is_empty() {
        return None;
    }
    // Respect OnlyShowIn/NotShowIn against the current desktop names.
    let current: Vec<String> = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_else(|_| "Infinity:labwc".to_string())
        .split(':').map(|s| s.to_string()).collect();
    if !only_show_in.is_empty() && !only_show_in.iter().any(|d| current.contains(d)) {
        return None;
    }
    if not_show_in.iter().any(|d| current.contains(d)) {
        return None;
    }
    if !try_exec.is_empty() && command_in_path(&try_exec).is_none() {
        return None;
    }
    if exec.is_empty() && !dbus_activatable {
        return None;
    }
    let argv: Vec<String> = if exec.is_empty() {
        // DBusActivatable with no Exec: launch via gio by desktop id.
        vec!["gio".to_string(), "launch".to_string(), format!("{id}.desktop")]
    } else {
        split_exec(&exec)
        .iter()
        .map(|t| strip_field_codes(t))
        .filter(|t| !t.is_empty())
        .collect()
    };
    if argv.is_empty() {
        return None;
    }
    Some(DesktopApp {
        id: id.to_string(),
        name,
        comment,
        icon,
        exec: argv,
        terminal,
        startup_wm_class,
    })
}

/// Executable base names that belong to the built-in Infinity OS apps. Desktop
/// entries that launch these are not listed twice.
const BUILTIN_BINARIES: &[&str] = &[
    "brave-browser",
    "brave",
    "infinity-file-manager",
    "infinity-notepad",
    "infinity-terminal",
    "infinity-settings",
    "infinity-task-manager",
    "gnome-software",
];

/// Scan the system, user and Flatpak application directories for installed
/// apps. New APT and Flatpak installs show up on the next scan.
pub fn scan_desktop_apps() -> Vec<DesktopApp> {
    let mut found: BTreeMap<String, DesktopApp> = BTreeMap::new();
    for dir in desktop_dirs() {
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        collect_desktop_files(std::path::Path::new(&dir), 0, &mut files);
        files.sort();
        for path in files {
            // Desktop-file id: path relative to the applications dir with
            // '/' replaced by '-' (spec), e.g. kde/org.kde.foo.desktop.
            let rel = path.strip_prefix(&dir).unwrap_or(&path);
            let id = rel.with_extension("").to_string_lossy().replace('/', "-");
            if id.is_empty() { continue; }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Some(app) = parse_desktop_file(&id, &text) else {
                // A user override with NoDisplay/Hidden also hides the
                // system entry with the same id.
                found.remove(&id);
                continue;
            };
            let exe = app
                .exec
                .first()
                .map(|e| e.rsplit('/').next().unwrap_or(e).to_string())
                .unwrap_or_default();
            if BUILTIN_BINARIES.contains(&exe.as_str()) {
                continue;
            }
            found.insert(id, app);
        }
    }
    let mut apps: Vec<DesktopApp> = found.into_values().collect();
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn command_in_path(name: &str) -> Option<String> {
    if name.contains('/') {
        return Path::new(name).is_file().then(|| name.to_string());
    }
    let path = std::env::var("PATH").unwrap_or_default();
    for dir in path.split(':').filter(|d| !d.is_empty()) {
        let full = format!("{dir}/{name}");
        if Path::new(&full).is_file() {
            return Some(full);
        }
    }
    None
}

/// Launch an installed application from its parsed `Exec=` argv. Never uses a
/// shell: the argv array is passed straight to the process.
pub fn launch_desktop_app(app: &DesktopApp) -> bool {
    let Some(program) = app.exec.first() else {
        return false;
    };
    let mut c = if app.terminal {
        // Apps that need a terminal (htop, nano, ...) open in a terminal
        // emulator when one is installed. The command is still argv, not a
        // shell string.
        let term = ["foot", "xterm", "kgx", "gnome-terminal"]
            .iter()
            .find_map(|t| command_in_path(t).map(|p| (*t, p)));
        match term {
            Some((kind, path)) => {
                let mut c = Command::new(path);
                match kind {
                    "foot" | "kgx" | "gnome-terminal" => {
                        c.arg("--");
                    }
                    _ => {
                        c.arg("-e");
                    }
                }
                c.args(&app.exec);
                c
            }
            None => {
                let mut c = Command::new(program);
                c.args(&app.exec[1..]);
                c
            }
        }
    } else {
        let mut c = Command::new(program);
        c.args(&app.exec[1..]);
        c
    };
    spawn_detached(&mut c, &app.name)
}

// ---------------------------------------------------------------------------
// Taskbar pins: `~/.config/infinity-desktop/pinned.conf`
// ---------------------------------------------------------------------------

/// One line per taskbar icon: a built-in slug (`files`, `brave`, ...) or
/// `desktop:<desktop-id>` for an installed application.
pub fn pinned_file() -> String {
    format!("{}/.config/infinity-desktop/pinned.conf", system::home_dir())
}

fn default_pin_keys() -> Vec<String> {
    TASKBAR_APPS.iter().map(|id| app_slug(*id).to_string()).collect()
}

fn valid_pin_key(key: &str) -> bool {
    app_from_slug_any(key).is_some()
        || key
            .strip_prefix("desktop:")
            .map(|id| !id.is_empty())
            .unwrap_or(false)
}

/// Pinned taskbar keys. A missing file gives the default pins; an existing
/// file (even an empty one) is used as is, so the user can unpin everything.
pub fn load_pin_keys() -> Vec<String> {
    let Ok(text) = fs::read_to_string(pinned_file()) else {
        return default_pin_keys();
    };
    let mut keys: Vec<String> = Vec::new();
    for line in text.lines() {
        let key = line.trim();
        if key.is_empty() || key.starts_with('#') || !valid_pin_key(key) {
            continue;
        }
        if !keys.iter().any(|k| k == key) {
            keys.push(key.to_string());
        }
    }
    keys
}

pub fn save_pin_keys(keys: &[String]) {
    let file = pinned_file();
    if let Some(parent) = Path::new(&file).parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut text = String::new();
    for key in keys {
        text.push_str(key);
        text.push('\n');
    }
    let _ = fs::write(file, text);
}

/// Pin or unpin a taskbar key and save. Returns true when it is now pinned.
pub fn toggle_pin_key(key: &str) -> bool {
    if !valid_pin_key(key) {
        return false;
    }
    let mut keys = load_pin_keys();
    if let Some(pos) = keys.iter().position(|k| k == key) {
        keys.remove(pos);
        save_pin_keys(&keys);
        false
    } else {
        keys.push(key.to_string());
        save_pin_keys(&keys);
        true
    }
}

fn norm_app_id(app_id: &str) -> String {
    let id = app_id.trim().to_lowercase();
    id.strip_suffix(".desktop").unwrap_or(&id).to_string()
}

/// Does an open window belong to this installed application?
pub fn desktop_app_matches(app: &DesktopApp, w: &WindowInfo) -> bool {
    let app_id = norm_app_id(&w.app_id);
    if app_id.is_empty() {
        return false;
    }
    if app_id == norm_app_id(&app.id) {
        return true;
    }
    let wm = norm_app_id(&app.startup_wm_class);
    if !wm.is_empty() && app_id == wm {
        return true;
    }
    if let Some(exe) = app.exec.first() {
        let exe = exe.rsplit('/').next().unwrap_or(exe).to_lowercase();
        if !exe.is_empty() && app_id == exe {
            return true;
        }
    }
    false
}

/// Taskbar key of an open window: a built-in slug, `desktop:<id>` for an
/// installed application, or `win:<app_id>` for anything else.
pub fn window_pin_key(w: &WindowInfo, desktops: &[DesktopApp]) -> String {
    if let Some(id) = app_id_for_window(w) {
        return app_slug(id).to_string();
    }
    if let Some(app) = desktops.iter().find(|d| desktop_app_matches(d, w)) {
        return format!("desktop:{}", app.id);
    }
    let id = norm_app_id(&w.app_id);
    if id.is_empty() {
        format!("win:title:{}", w.title.to_lowercase())
    } else {
        format!("win:{id}")
    }
}

/// Does an open window belong to this taskbar key?
pub fn key_matches_window(key: &str, w: &WindowInfo, desktops: &[DesktopApp]) -> bool {
    if let Some(id) = key.strip_prefix("desktop:") {
        return desktops
            .iter()
            .find(|d| d.id == id)
            .map(|d| desktop_app_matches(d, w))
            .unwrap_or(false);
    }
    if let Some(rest) = key.strip_prefix("win:") {
        if let Some(title) = rest.strip_prefix("title:") {
            return norm_app_id(&w.app_id).is_empty() && w.title.to_lowercase() == title;
        }
        return norm_app_id(&w.app_id) == rest;
    }
    match app_from_slug_any(key) {
        Some(id) => app_window_matches(id, w),
        None => false,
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
