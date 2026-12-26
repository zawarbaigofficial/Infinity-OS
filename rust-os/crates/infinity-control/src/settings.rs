// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! Infinity Settings — native Rust settings app for Infinity OS.
//!
//! Real system integration: themes/icons/cursors, wallpaper and accent, Ubuntu APT sources and
//! updates, NetworkManager Wi-Fi, firewall (ufw), timezone and time sync,
//! keyboard layout, mouse/touchpad, hostname, account password, devices.
#![allow(float_literal_f32_fallback)]

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use eframe::egui::{self, Color32, Margin, RichText, Rounding, Stroke};

use infinity_control::*;

extern "C" {
    fn tzset();
}

/// Name of the user that owns this desktop session (live or installed).
/// Resolved from the real uid via /etc/passwd, never from the USER/LOGNAME
/// environment: apply_password feeds this name to a privileged chpasswd, so a
/// spoofed environment must not be able to aim it at root or another account.
fn current_user() -> String {
    let uid = unsafe { libc::getuid() };
    if let Ok(passwd) = fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let mut fields = line.split(':');
            if let (Some(name), Some(_), Some(id)) = (fields.next(), fields.next(), fields.next()) {
                if id.parse::<u32>().ok() == Some(uid) && !name.is_empty() {
                    return name.to_string();
                }
            }
        }
    }
    "live".to_string()
}

/// Run a power action through the setuid helper (the desktop user cannot
/// call reboot(2) directly). Returns true when the helper accepted it.
fn run_power(mode: &str) -> bool {
    let direct = Command::new("/usr/bin/infinity-power")
        .arg(mode)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if direct.map(|st| st.success()).unwrap_or(false) {
        return true;
    }
    Command::new("/usr/bin/sudo")
        .args(["-n", "/usr/bin/infinity-power", mode])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|st| st.success())
        .unwrap_or(false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    System,
    Personalization,
    Network,
    Devices,
    Apps,
    Accounts,
    TimeLanguage,
    Keyboard,
    Mouse,
    Privacy,
    Firewall,
    About,
}

impl Section {
    const ALL: &'static [Section] = &[
        Section::System,
        Section::Personalization,
        Section::Network,
        Section::Devices,
        Section::Apps,
        Section::Accounts,
        Section::TimeLanguage,
        Section::Keyboard,
        Section::Mouse,
        Section::Privacy,
        Section::Firewall,
        Section::About,
    ];
    fn label(self) -> &'static str {
        match self {
            Section::System => "System",
            Section::Personalization => "Personalization",
            Section::Network => "Network & internet",
            Section::Devices => "Bluetooth & devices",
            Section::Apps => "Apps",
            Section::Accounts => "Accounts",
            Section::TimeLanguage => "Time & language",
            Section::Keyboard => "Keyboard",
            Section::Mouse => "Mouse & touchpad",
            Section::Privacy => "Privacy & security",
            Section::Firewall => "Firewall & updates",
            Section::About => "About",
        }
    }
    fn badge(self) -> BadgeIcon {
        match self {
            Section::System => BadgeIcon::System,
            Section::Personalization => BadgeIcon::Personalization,
            Section::Network => BadgeIcon::Network,
            Section::Devices => BadgeIcon::Devices,
            Section::Apps => BadgeIcon::Apps,
            Section::Accounts => BadgeIcon::Accounts,
            Section::TimeLanguage => BadgeIcon::Time,
            Section::Keyboard => BadgeIcon::Keyboard,
            Section::Mouse => BadgeIcon::Mouse,
            Section::Privacy => BadgeIcon::Privacy,
            Section::Firewall => BadgeIcon::Firewall,
            Section::About => BadgeIcon::About,
        }
    }
}

#[derive(Clone)]
struct AppRow {
    name: String,
    exec: String,
    source: String,
}

/// Launch a .desktop entry's Exec line with argv (never through a shell).
fn open_desktop_app(app: &AppRow) {
    let mut parts = app.exec.split_whitespace();
    let Some(program) = parts.next() else { return };
    let program = program.trim_matches('"');
    if program.is_empty() {
        return;
    }
    let args: Vec<&str> = parts
        .map(|arg| arg.trim_matches('"'))
        .filter(|arg| !arg.is_empty() && !arg.starts_with('%'))
        .collect();
    let _ = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

const WALLPAPERS: &[(&str, &str, Color32)] = &[
    ("bloom", "Bloom (default)", Color32::from_rgb(0x25, 0x63, 0xEB)),
    ("ocean", "Ocean", Color32::from_rgb(0x0B, 0x8F, 0xA6)),
    ("sunset", "Sunset", Color32::from_rgb(0xE0, 0x6A, 0x3B)),
    ("aurora", "Aurora", Color32::from_rgb(0x3A, 0xB8, 0x7A)),
    ("lilac", "Lilac", Color32::from_rgb(0x8B, 0x5C, 0xF6)),
    ("graphite", "Graphite", Color32::from_rgb(0x3A, 0x44, 0x55)),
];

const ACCENTS: &[(&str, &str, Color32)] = &[
    ("cyan", "Cyan", Color32::from_rgb(0x63, 0xE2, 0xFF)),
    ("blue", "Blue", Color32::from_rgb(0x3B, 0x82, 0xF6)),
    ("purple", "Purple", Color32::from_rgb(0xA7, 0x7B, 0xFF)),
    ("green", "Green", Color32::from_rgb(0x4A, 0xDE, 0x80)),
    ("orange", "Orange", Color32::from_rgb(0xFB, 0x92, 0x3C)),
    ("pink", "Pink", Color32::from_rgb(0xF4, 0x72, 0xB6)),
];

const GTK_THEMES: &[(&str, &str)] = &[
    ("ZorinBlue-Dark", "Zorin Blue Dark (default)"),
    ("ZorinBlue-Light", "Zorin Blue Light"),
    ("ZorinGrey-Dark", "Zorin Grey Dark"),
    ("ZorinGrey-Light", "Zorin Grey Light"),
    ("ZorinPurple-Dark", "Zorin Purple Dark"),
    ("ZorinPurple-Light", "Zorin Purple Light"),
    ("ZorinGreen-Dark", "Zorin Green Dark"),
    ("ZorinOrange-Dark", "Zorin Orange Dark"),
    ("ZorinRed-Dark", "Zorin Red Dark"),
    ("Adwaita", "Adwaita"),
];

const ICON_THEMES: &[&str] = &[
    "Zorin",
    "ZorinBlue-Dark",
    "ZorinBlue-Light",
    "ZorinGrey-Dark",
    "ZorinGrey-Light",
    "ZorinPurple-Dark",
    "ZorinGreen-Dark",
    "ZorinOrange-Dark",
    "ZorinRed-Dark",
    "Adwaita",
];

const CURSOR_THEMES: &[&str] = &["Adwaita", "Zorin", "ZorinBlue-Dark", "ZorinGrey-Dark"];

const CURSOR_COLORS: &[(&str, &str, Color32)] = &[
    ("default", "Default", Color32::from_rgb(0xE6, 0xEC, 0xF5)),
    ("white", "White", Color32::from_rgb(0xFF, 0xFF, 0xFF)),
    ("black", "Black", Color32::from_rgb(0x18, 0x1B, 0x24)),
    ("blue", "Blue", Color32::from_rgb(0x3B, 0x82, 0xF6)),
    ("cyan", "Cyan", Color32::from_rgb(0x63, 0xE2, 0xFF)),
    ("green", "Green", Color32::from_rgb(0x4A, 0xDE, 0x80)),
    ("orange", "Orange", Color32::from_rgb(0xFB, 0x92, 0x3C)),
    ("pink", "Pink", Color32::from_rgb(0xF4, 0x72, 0xB6)),
];

const TASKBAR_LAYOUTS: &[(&str, &str)] = &[("center", "Centered (Windows 11)"), ("left", "Left aligned")];

fn accent_hex(id: &str) -> &'static str {
    match id {
        "blue" => "#3B82F6",
        "purple" => "#A77BFF",
        "green" => "#4ADE80",
        "orange" => "#FB923C",
        "pink" => "#F472B6",
        _ => "#63E2FF",
    }
}

const TIMEZONES: &[&str] = &[
    "Etc/UTC",
    "Asia/Dhaka",
    "Asia/Kolkata",
    "Asia/Karachi",
    "Asia/Dubai",
    "Asia/Singapore",
    "Asia/Tokyo",
    "Europe/London",
    "Europe/Berlin",
    "Europe/Paris",
    "America/New_York",
    "America/Chicago",
    "America/Los_Angeles",
    "Australia/Sydney",
];

const LAYOUTS: &[(&str, &str)] = &[
    ("us", "English (US)"),
    ("gb", "English (UK)"),
    ("bd", "Bangla"),
    ("in", "English (India)"),
    ("de", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("se", "Swedish"),
    ("ru", "Russian"),
    ("jp", "Japanese"),
    ("arabic", "Arabic"),
];

const LANGUAGES: &[(&str, &str)] = &[
    ("en_US.UTF-8", "English (United States)"),
    ("en_GB.UTF-8", "English (United Kingdom)"),
    ("bn_BD.UTF-8", "বাংলা (Bangladesh)"),
    ("hi_IN.UTF-8", "हिन्दी (India)"),
    ("de_DE.UTF-8", "Deutsch"),
    ("fr_FR.UTF-8", "Français"),
    ("es_ES.UTF-8", "Español"),
];

struct SettingsApp {
    section: Section,
    config: BTreeMap<String, String>,
    wallpaper: String,
    accent: String,
    gtk_theme: String,
    icon_theme: String,
    cursor_theme: String,
    cursor_color: String,
    theme_mode: String,
    taskbar_align: String,
    sidebar_compact: bool,
    timezone: String,
    language: String,
    layout: String,
    cursor_size: u32,
    ui_scale: u32,
    pending_scale: Option<f32>,
    natural_scroll: bool,
    tap_click: bool,
    hostname: String,
    image_path: String,
    password: String,
    camera: bool,
    microphone: bool,
    location: bool,
    idle_enabled: bool,
    idle_dim_min: u32,
    idle_lock_min: u32,
    idle_suspend_min: u32,
    lid_action: String,
    net_text: String,
    devices_text: String,
    firewall_text: String,
    firewall_on: bool,
    apps: Vec<AppRow>,
    app_count: usize,
    job_log: String,
    job_rx: Option<Receiver<String>>,
    busy: bool,
    status: String,
}

impl SettingsApp {
    fn new(cc: &eframe::CreationContext<'_>, section: Section) -> Self {
        apply_theme(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let config = read_config();
        let wallpaper = config_value(&config, "wallpaper", "bloom");
        let image_path = wallpaper
            .strip_prefix("image:")
            .unwrap_or("")
            .to_string();
        let hostname = read_trim("/etc/hostname");
        let mut app = Self {
            section,
            accent: config_value(&config, "accent", "cyan"),
            gtk_theme: config_value(&config, "gtk_theme", "ZorinBlue-Dark"),
            icon_theme: config_value(&config, "icon_theme", "Zorin"),
            cursor_theme: config_value(&config, "cursor_theme", "Adwaita"),
            cursor_color: {
                let c = config_value(&config, "cursor_color", "default");
                if c == "default" || cursor_rgb(&c).is_some() {
                    c
                } else {
                    "default".to_string()
                }
            },
            theme_mode: config_value(&config, "theme_mode", "dark"),
            taskbar_align: config_value(&config, "taskbar_align", "center"),
            sidebar_compact: config_value(&config, "settings_sidebar_compact", "false") == "true",
            timezone: config_value(&config, "timezone", "Etc/UTC"),
            language: config_value(&config, "language", "en_US.UTF-8"),
            layout: config_value(&config, "keyboard_layout", "us"),
            cursor_size: config_value(&config, "cursor_size", "24")
                .parse::<u32>()
                .unwrap_or(24)
                .clamp(16, 64),
            ui_scale: config_value(&config, "ui_scale", "100")
                .parse::<u32>()
                .unwrap_or(100)
                .clamp(75, 200),
            pending_scale: None,
            natural_scroll: config_value(&config, "natural_scroll", "false") == "true",
            tap_click: config_value(&config, "tap_click", "true") == "true",
            hostname: if hostname.is_empty() {
                "infinity-os".to_string()
            } else {
                hostname
            },
            image_path,
            password: String::new(),
            camera: config_value(&config, "camera", "true") == "true",
            microphone: config_value(&config, "microphone", "true") == "true",
            location: config_value(&config, "location", "false") == "true",
            idle_enabled: config_value(&config, "idle_enabled", "true") != "false",
            idle_dim_min: config_value(&config, "idle_dim_min", "5")
                .parse::<u32>()
                .unwrap_or(5)
                .clamp(0, 120),
            idle_lock_min: config_value(&config, "idle_lock_min", "10")
                .parse::<u32>()
                .unwrap_or(10)
                .clamp(0, 240),
            idle_suspend_min: config_value(&config, "idle_suspend_min", "0")
                .parse::<u32>()
                .unwrap_or(0)
                .clamp(0, 240),
            lid_action: match config_value(&config, "lid_close_action", "lock").as_str() {
                "ignore" => "ignore".to_string(),
                "suspend" => "suspend".to_string(),
                _ => "lock".to_string(),
            },
            net_text: String::new(),
            devices_text: String::new(),
            firewall_text: String::new(),
            firewall_on: false,
            apps: Vec::new(),
            app_count: 0,
            job_log: String::new(),
            job_rx: None,
            busy: false,
            status: String::new(),
            wallpaper,
            config,
        };
        app.refresh_network();
        app.refresh_devices();
        app.refresh_firewall();
        app.refresh_apps();
        app
    }

    fn save_config(&mut self) {
        let mut cfg = self.config.clone();
        cfg.insert("wallpaper".into(), self.wallpaper.clone());
        cfg.insert("accent".into(), self.accent.clone());
        cfg.insert("gtk_theme".into(), self.gtk_theme.clone());
        cfg.insert("icon_theme".into(), self.icon_theme.clone());
        cfg.insert("cursor_theme".into(), self.cursor_theme.clone());
        cfg.insert("cursor_color".into(), self.cursor_color.clone());
        cfg.insert("theme_mode".into(), self.theme_mode.clone());
        cfg.insert("taskbar_align".into(), self.taskbar_align.clone());
        cfg.insert(
            "settings_sidebar_compact".into(),
            self.sidebar_compact.to_string(),
        );
        cfg.insert("timezone".into(), self.timezone.clone());
        cfg.insert("language".into(), self.language.clone());
        cfg.insert("keyboard_layout".into(), self.layout.clone());
        cfg.insert("cursor_size".into(), self.cursor_size.to_string());
        cfg.insert("ui_scale".into(), self.ui_scale.to_string());
        cfg.insert("natural_scroll".into(), self.natural_scroll.to_string());
        cfg.insert("tap_click".into(), self.tap_click.to_string());
        cfg.insert("camera".into(), self.camera.to_string());
        cfg.insert("microphone".into(), self.microphone.to_string());
        cfg.insert("location".into(), self.location.to_string());
        match write_config(&cfg) {
            Ok(_) => {
                self.config = cfg;
                self.status = "Settings saved".to_string();
                let _ = write_system_file(
                    "/etc/infinity/privacy.conf",
                    &format!(
                        "camera={}\nmicrophone={}\nlocation={}\n",
                        self.camera, self.microphone, self.location
                    ),
                );
            }
            Err(e) => self.status = format!("Could not save settings: {e}"),
        }
    }

    /// True when the idle/lid controls differ from the values saved in
    /// settings.conf, so a slider release without a value change does not
    /// rewrite the file or show the save message again.
    fn power_idle_dirty(&self) -> bool {
        let saved = |key: &str, default: &str| config_value(&self.config, key, default);
        saved("idle_enabled", "true") != self.idle_enabled.to_string()
            || saved("idle_dim_min", "5") != self.idle_dim_min.to_string()
            || saved("idle_lock_min", "10") != self.idle_lock_min.to_string()
            || saved("idle_suspend_min", "0") != self.idle_suspend_min.to_string()
            || saved("lid_close_action", "lock") != self.lid_action
    }

    /// Save the power/idle settings read by `infinity-powerd` from settings.conf.
    /// Called on a slider release or a discrete control change, never while a
    /// slider is being dragged.
    fn save_power_idle(&mut self) {
        self.idle_dim_min = self.idle_dim_min.clamp(0, 120);
        self.idle_lock_min = self.idle_lock_min.clamp(0, 240);
        self.idle_suspend_min = self.idle_suspend_min.clamp(0, 240);
        if !matches!(self.lid_action.as_str(), "ignore" | "lock" | "suspend") {
            self.lid_action = "lock".to_string();
        }
        if !self.power_idle_dirty() {
            return;
        }
        let pairs = [
            ("idle_enabled", self.idle_enabled.to_string()),
            ("idle_dim_min", self.idle_dim_min.to_string()),
            ("idle_lock_min", self.idle_lock_min.to_string()),
            ("idle_suspend_min", self.idle_suspend_min.to_string()),
            ("lid_close_action", self.lid_action.clone()),
        ];
        let mut cfg = read_config();
        for (key, value) in pairs {
            cfg.insert(key.to_string(), value.clone());
            self.config.insert(key.to_string(), value);
        }
        match write_config(&cfg) {
            Ok(()) => self.status = "Power and idle settings saved".to_string(),
            Err(e) => self.status = format!("Could not save power settings: {e}"),
        }
    }

    fn refresh_network(&mut self) {
        let status = cmd_output("nmcli", &["-t", "general", "status"]);
        let devices = cmd_output("nmcli", &["-t", "device", "status"]);
        let wifi = cmd_output("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"]);
        let radio = cmd_output("nmcli", &["radio", "wifi"]);
        let dns = read_trim("/etc/resolv.conf");
        self.net_text = format!(
            "NetworkManager: {status}\n\nDevices:\n{devices}\n\nWi-Fi radio: {radio}\n\nConnection details:\n{wifi}\n\nDNS resolver:\n{dns}"
        );
    }

    fn refresh_devices(&mut self) {
        self.devices_text = shell(
            "printf 'USB devices:\\n'; for f in /sys/bus/usb/devices/*/product; do [ -r \"$f\" ] && printf '  - %s\\n' \"$(cat \"$f\")\"; done; \
             printf '\\nPCI network / display:\\n'; for d in /sys/bus/pci/devices/*; do c=$(cat \"$d/class\" 2>/dev/null); case \"$c\" in 0x02*|0x03*) printf '  - %s  %s\\n' \"$(cat \"$d/vendor\" 2>/dev/null)\" \"$(cat \"$d/device\" 2>/dev/null)\";; esac; done; \
             printf '\\nAudio:\\n'; cat /proc/asound/cards 2>/dev/null || true; \
             printf '\\nBluetooth controllers:\\n'; ls /sys/class/bluetooth 2>/dev/null || echo '  none detected'; \
             printf '\\nInput devices:\\n'; cat /sys/class/input/input*/name 2>/dev/null | sed 's/^/  - /' || true",
        );
    }

    fn refresh_firewall(&mut self) {
        let status = cmd_output("ufw", &["status", "verbose"]);
        self.firewall_on = status.contains("Status: active");
        self.firewall_text = status;
    }

    fn refresh_apps(&mut self) {
        let mut rows: Vec<AppRow> = Vec::new();
        let user_flatpak = format!(
            "{}/.local/share/flatpak/exports/share/applications",
            home_dir().display()
        );
        let dirs = [
            "/usr/share/applications".to_string(),
            "/var/lib/flatpak/exports/share/applications".to_string(),
            user_flatpak,
        ];
        for dir in dirs {
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&path) else { continue };
                let mut name = String::new();
                let mut exec = String::new();
                let mut hidden = false;
                for line in text.lines() {
                    if let Some(v) = line.strip_prefix("Name=") {
                        if name.is_empty() {
                            name = v.trim().to_string();
                        }
                    } else if let Some(v) = line.strip_prefix("Exec=") {
                        if exec.is_empty() {
                            exec = v.trim().to_string();
                        }
                    } else if line.trim() == "NoDisplay=true" {
                        hidden = true;
                    }
                }
                if hidden || name.is_empty() || exec.is_empty() {
                    continue;
                }
                if rows.iter().any(|r| r.name == name) {
                    continue;
                }
                let source = if dir.contains("flatpak") || exec.contains("flatpak") {
                    "Flatpak"
                } else {
                    "APT / desktop"
                };
                rows.push(AppRow {
                    name,
                    exec,
                    source: source.to_string(),
                });
            }
        }
        rows.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.app_count = rows.len();
        self.apps = rows;
    }

    /// Effective XCursor theme name: the selected theme, or a generated
    /// recolored copy when a cursor colour other than "default" is selected.
    fn effective_cursor_theme(&self) -> String {
        ensure_cursor_theme(&self.cursor_theme, &self.cursor_color)
    }

    fn write_gtk_settings(&self, cursor_theme: &str) {
        let dark_flag = if self.theme_mode == "light" { "0" } else { "1" };
        let gtk_ini = format!(
            "[Settings]\ngtk-theme-name={}\ngtk-icon-theme-name={}\ngtk-cursor-theme-name={}\ngtk-cursor-theme-size={}\ngtk-application-prefer-dark-theme={}\ngtk-font-name=DejaVu Sans 10\n",
            self.gtk_theme, self.icon_theme, cursor_theme, self.cursor_size, dark_flag
        );
        for de in ["gtk-3.0", "gtk-4.0"] {
            let _ = write_file(
                &format!("{}/.config/{de}/settings.ini", home_dir().display()),
                &gtk_ini,
            );
        }
    }

    fn write_labwc_env(&self, cursor_theme: &str) {
        // Preserve unrelated variables already in the file; only replace the
        // keys Infinity manages (incl. GTK_THEME coupled to the GTK theme).
        let env_path = format!("{}/.config/labwc/environment", home_dir().display());
        let managed = ["XKB_DEFAULT_LAYOUT", "XCURSOR_SIZE", "XCURSOR_THEME", "GTK_THEME"];
        let mut lines: Vec<String> = fs::read_to_string(&env_path)
            .unwrap_or_default()
            .lines()
            .filter(|l| !managed.iter().any(|k| l.starts_with(&format!("{k}="))))
            .map(|l| l.to_string())
            .collect();
        lines.push(format!("XKB_DEFAULT_LAYOUT={}", self.layout));
        lines.push(format!("XCURSOR_SIZE={}", self.cursor_size));
        lines.push(format!("XCURSOR_THEME={cursor_theme}"));
        lines.push(format!("GTK_THEME={}", self.gtk_theme));
        let _ = write_file(&env_path, &format!("{}\n", lines.join("\n")));
    }

    /// Replace the <libinput> block in the generated labwc rc.xml (root
    /// element <labwc_config>), so natural scroll and tap-to-click apply live.
    fn apply_libinput_settings(&self) {
        let rc_path = format!("{}/.config/labwc/rc.xml", home_dir().display());
        if let Ok(rc_text) = fs::read_to_string(&rc_path) {
            if rc_text.contains("</labwc_config>") || rc_text.contains("</openbox_config>") {
                let _ = write_file(
                    &rc_path,
                    &update_libinput(&rc_text, self.natural_scroll, self.tap_click),
                );
            }
        }
    }

    /// Apply cursor theme, size, colour, natural scrolling and tap-to-click to
    /// labwc/XCursor (environment + rc.xml), GTK 3/4 settings and gsettings.
    fn apply_pointer_settings(&mut self) {
        if !CURSOR_THEMES.contains(&self.cursor_theme.as_str()) {
            self.cursor_theme = "Adwaita".to_string();
        }
        if self.cursor_color != "default" && cursor_rgb(&self.cursor_color).is_none() {
            self.cursor_color = "default".to_string();
        }
        self.cursor_size = self.cursor_size.clamp(16, 64);
        let cursor_theme = self.effective_cursor_theme();
        self.write_gtk_settings(&cursor_theme);
        self.write_labwc_env(&cursor_theme);
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.interface",
                "cursor-theme",
                cursor_theme.as_str(),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let size = self.cursor_size.to_string();
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.interface",
                "cursor-size",
                &size,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        self.apply_libinput_settings();
        let _ = Command::new("labwc").arg("--reconfigure").status();
        self.save_config();
        self.status = format!(
            "Pointer theme '{}', {} px, {} colour applied",
            self.cursor_theme, self.cursor_size, self.cursor_color
        );
    }

    /// Push the selected GTK theme, icon pack, cursor, colour mode, accent and
    /// window theme to every layer at once: GTK 3/4 apps, GVfs settings,
    /// labwc window decorations/menus and the Infinity shell (through
    /// settings.conf). No restart or manual reload is needed.
    fn apply_theme_system(&mut self) {
        let accent = accent_hex(&self.accent);
        let light = self.theme_mode == "light";
        // A custom cursor colour uses a generated Xcursor theme name;
        // "default" returns the plain selected theme name.
        let cursor_theme = self.effective_cursor_theme();
        self.write_gtk_settings(&cursor_theme);
        self.write_labwc_env(&cursor_theme);
        // Window decorations, menus and window switcher follow the accent and
        // dark/light mode. labwc reads themerc-override before the system theme.
        let (title_bg, inactive_bg, text, dim, hover, border) = if light {
            ("#F7F8FC", "#E7EAF2", "#1B2230", "#5A6578", "#DCE3F0", "#C5CEDD")
        } else {
            ("#181B24", "#11141C", "#E6ECF5", "#8A94A8", "#2A3044", "#242A3A")
        };
        let themerc = format!(
            "border.width: 1\nwindow.active.border.color: {accent}\nwindow.inactive.border.color: {border}\nwindow.active.indicator.toggled-keybind.color: {accent}\nwindow.*.title.bg: Solid\nwindow.active.title.bg.color: {title_bg}\nwindow.inactive.title.bg.color: {inactive_bg}\nwindow.active.label.text.color: {text}\nwindow.inactive.label.text.color: {dim}\nwindow.label.text.justify: center\nwindow.button.width: 28\nwindow.button.height: 28\nwindow.button.spacing: 2\nwindow.button.hover.bg.color: {hover}\nwindow.button.hover.bg.corner-radius: 6\nwindow.active.button.unpressed.image.color: {text}\nwindow.inactive.button.unpressed.image.color: {dim}\nmenu.border.width: 1\nmenu.border.color: {border}\nmenu.items.bg.color: {title_bg}\nmenu.items.text.color: {text}\nmenu.items.active.bg.color: {hover}\nmenu.items.active.text.color: {text}\nmenu.title.bg.color: {title_bg}\nmenu.title.text.color: {text}\nmenu.separator.color: {border}\nosd.bg.color: {title_bg}\nosd.border.color: {accent}\nosd.border.width: 1\nosd.label.text.color: {text}\nosd.window-switcher.style-classic.width: 520\nosd.window-switcher.style-classic.item.active.bg.color: {hover}\nosd.window-switcher.style-classic.item.active.border.color: {accent}\nsnapping.overlay.region.border.width: 2\nsnapping.overlay.edge.border.width: 2\nsnapping.overlay.region.border.color: {accent}\nsnapping.overlay.edge.border.color: {accent}\nsnapping.overlay.region.bg.color: {accent}33\nsnapping.overlay.edge.bg.color: {accent}33\n"
        );
        let cfg_dir = format!("{}/.config/labwc", home_dir().display());
        let _ = write_file(&format!("{cfg_dir}/themerc-override"), &themerc);
        let theme_dir = format!(
            "{}/.local/share/themes/Infinity/labwc",
            home_dir().display()
        );
        let _ = write_file(&format!("{theme_dir}/themerc"), &themerc);
        // GTK-based apps (GNOME Software, File Manager, Notepad, Brave) read
        // these live through the XSettings/GVfs settings daemon when present.
        let gtk_theme = self.gtk_theme.clone();
        let icon_theme = self.icon_theme.clone();
        // libadwaita apps (GNOME Software) follow org.gnome.desktop.interface
        // color-scheme, not the GTK settings.ini dark flag.
        let scheme = if light { "default" } else { "prefer-dark" };
        let size = self.cursor_size.to_string();
        // Run gsettings with argv, never through a shell: theme names come
        // from settings.conf, so interpolating them into `sh -c` would let a
        // crafted config file execute commands when Apply is clicked.
        let mut gsettings_failures: Vec<String> = Vec::new();
        for (key, value) in [
            ("gtk-theme", gtk_theme.as_str()),
            ("icon-theme", icon_theme.as_str()),
            ("cursor-theme", cursor_theme.as_str()),
            ("color-scheme", scheme),
            ("cursor-size", size.as_str()),
        ] {
            match Command::new("gsettings")
                .args(["set", "org.gnome.desktop.interface", key, value])
                .output()
            {
                Ok(out) if out.status.success() => {}
                Ok(out) => {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    eprintln!("infinity-settings: gsettings set {key} failed: {err}");
                    gsettings_failures.push(key.to_string());
                }
                Err(e) => {
                    eprintln!("infinity-settings: cannot run gsettings for {key}: {e}");
                    gsettings_failures.push(key.to_string());
                }
            }
        }
        let _ = Command::new("labwc").arg("--reconfigure").status();
        self.save_config();
        self.status = if gsettings_failures.is_empty() {
            format!(
                "Theme '{}', icons '{}', cursor '{}' and {} mode applied to the desktop and apps",
                self.gtk_theme, self.icon_theme, self.cursor_theme, self.theme_mode
            )
        } else {
            format!(
                "Theme applied locally, but gsettings failed for {} (GTK apps may not follow); see log",
                gsettings_failures.join(", ")
            )
        };
    }

    fn apply_timezone(&mut self) {
        // The combo box only offers TIMEZONES, but the value can also come
        // from settings.conf; never let it walk out of /usr/share/zoneinfo
        // into a privileged symlink onto /etc/localtime.
        if !TIMEZONES.contains(&self.timezone.as_str()) {
            self.status = format!("Unknown timezone: {}", self.timezone);
            return;
        }
        let zone = format!("/usr/share/zoneinfo/{}", self.timezone);
        if !std::path::Path::new(&zone).is_file() {
            self.status = format!("Timezone file not found: {zone}");
            return;
        }
        let _ = fs::remove_file("/etc/localtime");
        let mut linked = std::os::unix::fs::symlink(&zone, "/etc/localtime").is_ok();
        if !linked {
            linked = Command::new("/usr/bin/sudo")
                .args(["-n", "ln", "-sf", zone.as_str(), "/etc/localtime"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }
        if linked {
            let _ = write_system_file("/etc/timezone", &format!("{}\n", self.timezone));
            if let Ok(tz) = std::ffi::CString::new(self.timezone.as_str()) {
                unsafe {
                    libc::setenv(b"TZ\0".as_ptr() as *const i8, tz.as_ptr(), 1);
                    tzset();
                }
            }
            self.save_config();
            self.status = format!("Timezone set to {}", self.timezone);
        } else {
            self.status = "Could not set timezone (needs root or passwordless sudo)".to_string();
        }
    }

    fn apply_keyboard(&mut self) {
        let cursor_theme = self.effective_cursor_theme();
        self.write_labwc_env(&cursor_theme);
        let _ = write_system_file(
            "/etc/default/keyboard",
            &format!(
                "XKBMODEL=\"pc105\"\nXKBLAYOUT=\"{}\"\nXKBVARIANT=\"\"\nXKBOPTIONS=\"\"\n",
                self.layout
            ),
        );
        // rc.xml is generated from the labwc template, so its root element is
        // <labwc_config> (the old </openbox_config> check never matched).
        self.apply_libinput_settings();
        let _ = Command::new("labwc").arg("--reconfigure").status();
        self.save_config();
        self.status = format!(
            "Keyboard layout '{}' saved. New windows use it now; restart the session for all windows.",
            self.layout
        );
    }

    fn apply_hostname(&mut self) {
        let name: String = self
            .hostname
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        if name.is_empty() {
            self.status = "Hostname cannot be empty".to_string();
            return;
        }
        self.hostname = name.clone();
        let _ = write_system_file("/etc/hostname", &format!("{name}\n"));
        let _ = write_system_file("/proc/sys/kernel/hostname", &format!("{name}\n"));
        let _ = Command::new("/usr/bin/sudo").args(["-n", "hostname", name.as_str()]).status();
        let hosts = format!("127.0.0.1 localhost\n127.0.1.1 {name}\n::1 localhost ip6-localhost ip6-loopback\n");
        let _ = write_system_file("/etc/hosts", &hosts);
        self.status = format!("Computer name set to {name}");
    }

    fn apply_password(&mut self) {
        if self.password.len() < 8 {
            self.status = "Use at least 8 characters".to_string();
            return;
        }
        let user = current_user();
        let input = format!("{user}:{}\n", self.password);
        let ok = Command::new("/usr/bin/sudo")
            .args(["-n", "chpasswd"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .and_then(|mut child| {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(input.as_bytes());
                }
                child.wait()
            })
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            self.password.clear();
            self.status = format!("Password for '{user}' changed");
        } else {
            self.status =
                "Could not change password here; run `passwd` in Infinity Terminal".to_string();
        }
    }

    fn start_job<F>(&mut self, message: &str, job: F)
    where
        F: FnOnce() -> String + Send + 'static,
    {
        if self.busy {
            return;
        }
        self.busy = true;
        self.job_log = message.to_string();
        self.job_rx = Some(run_background(job));
    }

    fn poll_job(&mut self) {
        if let Some(rx) = &self.job_rx {
            if let Ok(result) = rx.try_recv() {
                self.job_log = result;
                self.job_rx = None;
                self.busy = false;
                self.refresh_network();
                self.refresh_firewall();
                self.refresh_devices();
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        let compact = self.sidebar_compact;
        ui.horizontal(|ui| {
            let (logo_rect, _) =
                ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
            paint_badge(ui.painter(), logo_rect, BadgeIcon::System);
            if !compact {
                ui.label(RichText::new("Settings").size(20.0).strong());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (btn, resp) =
                    ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
                let p = ui.painter();
                if resp.hovered() {
                    p.rect_filled(btn, Rounding::same(6.0), HOVER);
                }
                let c = btn.center();
                let color = if resp.hovered() { Color32::WHITE } else { TEXT };
                // Vector chevron: no font glyph needed.
                let dir = if compact { 1.0 } else { -1.0 };
                let st = Stroke::new(1.6, color);
                p.line_segment(
                    [
                        c + egui::vec2(-2.5 * dir, -4.5),
                        c + egui::vec2(2.5 * dir, 0.0),
                    ],
                    st,
                );
                p.line_segment(
                    [
                        c + egui::vec2(2.5 * dir, 0.0),
                        c + egui::vec2(-2.5 * dir, 4.5),
                    ],
                    st,
                );
                let tip = if compact {
                    "Expand sidebar"
                } else {
                    "Collapse sidebar"
                };
                if resp.on_hover_text(tip).clicked() {
                    self.sidebar_compact = !self.sidebar_compact;
                    let _ = set_config(
                        "settings_sidebar_compact",
                        if self.sidebar_compact { "true" } else { "false" },
                    );
                }
            });
        });
        ui.add_space(14.0);
        let list_h = (ui.available_height() - 30.0).max(80.0);
        egui::ScrollArea::vertical()
            .id_salt("settings-sidebar-scroll")
            .max_height(list_h)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
        for section in Section::ALL {
            let selected = self.section == *section;
            let width = ui.available_width();
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(width, 40.0), egui::Sense::click());
            let p = ui.painter();
            if selected {
                p.rect_filled(rect, Rounding::same(8.0), Color32::from_rgb(0x2A, 0x36, 0x52));
                p.rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(rect.left(), rect.top() + 8.0),
                        egui::vec2(3.0, rect.height() - 16.0),
                    ),
                    Rounding::same(1.5),
                    ACCENT,
                );
            } else if resp.hovered() {
                p.rect_filled(rect, Rounding::same(8.0), Color32::from_white_alpha(10));
            }
            let badge_rect = if compact {
                egui::Rect::from_center_size(rect.center(), egui::vec2(26.0, 26.0))
            } else {
                egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 25.0, rect.center().y),
                    egui::vec2(26.0, 26.0),
                )
            };
            paint_badge(p, badge_rect, section.badge());
            if !compact {
                p.text(
                    egui::pos2(rect.left() + 46.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    section.label(),
                    egui::FontId::proportional(13.5),
                    if selected { Color32::WHITE } else { TEXT },
                );
            }
            if resp.on_hover_text(section.label()).clicked() {
                self.section = *section;
                self.status.clear();
            }
        }
            });
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.add_space(8.0);
            if !compact {
                ui.label(
                    RichText::new("Infinity OS · Ubuntu 26.04 LTS base")
                        .size(10.5)
                        .color(TEXT_DIM),
                );
            }
        });
    }

    fn draw_system(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "System", "Computer name, hardware and power");
        card(ui, "Computer name", |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.hostname)
                        .desired_width(260.0)
                        .hint_text("infinity-os"),
                );
                if primary_button(ui, "Rename", true) {
                    self.apply_hostname();
                }
            });
        });
        // Real memory usage from /proc/meminfo (kB).
        let meminfo = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let mem_kb = |key: &str| -> f64 {
            meminfo
                .lines()
                .find_map(|l| l.strip_prefix(key))
                .and_then(|v| v.split_whitespace().next())
                .and_then(|n| n.parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        let total_kb = mem_kb("MemTotal:");
        let avail_kb = mem_kb("MemAvailable:");
        let used_kb = (total_kb - avail_kb).max(0.0);
        let mem_ratio = if total_kb > 0.0 {
            (used_kb / total_kb) as f32
        } else {
            0.0
        };
        let mem_text = format!(
            "{:.1} GB used of {:.1} GB",
            used_kb / 1048576.0,
            total_kb / 1048576.0
        );
        // Real CPU name from /proc/cpuinfo.
        let cpu = fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|text| {
                text.lines().find_map(|line| {
                    line.strip_prefix("model name")
                        .map(|v| v.trim_start_matches([':', ' ', '\t']).to_string())
                })
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown processor".to_string());
        // Real root filesystem usage from `df -kP /` (parsed, no shell).
        let df = cmd_output("df", &["-kP", "/"]);
        let df_cols: Vec<&str> = df
            .lines()
            .nth(1)
            .map(|l| l.split_whitespace().collect())
            .unwrap_or_default();
        let (disk_text, disk_ratio) = if df_cols.len() >= 5 {
            let total: f64 = df_cols[1].parse().unwrap_or(0.0);
            let used: f64 = df_cols[2].parse().unwrap_or(0.0);
            let avail: f64 = df_cols[3].parse().unwrap_or(0.0);
            let ratio = if used + avail > 0.0 {
                (used / (used + avail)) as f32
            } else {
                0.0
            };
            (
                format!(
                    "{:.1} GB used of {:.1} GB",
                    used / 1048576.0,
                    total / 1048576.0
                ),
                ratio,
            )
        } else {
            ("Usage unavailable".to_string(), 0.0)
        };
        card(ui, "Device information", |ui| {
            ui.columns(2, |cols| {
                stat_tile(
                    &mut cols[0],
                    BadgeIcon::System,
                    "Operating system",
                    &format!("{OS_VERSION_NAME} ({OS_VERSION_NUMBER})"),
                    None,
                );
                cols[0].add_space(8.0);
                stat_tile(
                    &mut cols[0],
                    BadgeIcon::System,
                    "Kernel",
                    &read_trim("/proc/sys/kernel/osrelease"),
                    None,
                );
                cols[0].add_space(8.0);
                stat_tile(
                    &mut cols[0],
                    BadgeIcon::System,
                    "Memory (RAM)",
                    &mem_text,
                    Some((
                        mem_ratio,
                        if mem_ratio > 0.9 {
                            ACCENT_RED
                        } else {
                            ACCENT_BLUE
                        },
                    )),
                );
                cols[0].add_space(8.0);
                stat_tile(
                    &mut cols[0],
                    BadgeIcon::About,
                    "Session type",
                    "Wayland / labwc + XWayland",
                    None,
                );

                stat_tile(
                    &mut cols[1],
                    BadgeIcon::System,
                    "Base system",
                    &os_pretty_name(),
                    None,
                );
                cols[1].add_space(8.0);
                stat_tile(
                    &mut cols[1],
                    BadgeIcon::System,
                    "Processor (CPU)",
                    &cpu,
                    None,
                );
                cols[1].add_space(8.0);
                stat_tile(
                    &mut cols[1],
                    BadgeIcon::Package,
                    "Disk (/)",
                    &disk_text,
                    Some((
                        disk_ratio,
                        if disk_ratio > 0.9 {
                            ACCENT_RED
                        } else {
                            ACCENT_GREEN
                        },
                    )),
                );
            });
        });
        egui::Frame::none()
            .fill(SURFACE)
            .rounding(Rounding::same(10.0))
            .stroke(Stroke::new(1.0, BORDER))
            .inner_margin(Margin {
                left: 16.0,
                right: 16.0,
                top: 14.0,
                bottom: 16.0,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Power").size(15.5).strong());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if button(ui, "Restart") {
                        if !run_power("reboot") {
                            self.status =
                                "Could not restart (infinity-power helper unavailable)".to_string();
                        }
                    }
                    if button(ui, "Power off") {
                        if !run_power("poweroff") {
                            self.status =
                                "Could not power off (infinity-power helper unavailable)"
                                    .to_string();
                        }
                    }
                    ui.add_space(4.0);
                    // Thin split between the power actions and Task Manager.
                    let (divider, _) =
                        ui.allocate_exact_size(egui::vec2(1.0, 22.0), egui::Sense::hover());
                    ui.painter().rect_filled(divider, Rounding::same(0.0), BORDER);
                    ui.add_space(4.0);
                    if button(ui, "Task Manager") {
                        let _ = Command::new("infinity-task-manager").spawn();
                    }
                });
                ui.add_space(2.0);
            });
        ui.add_space(10.0);
        card(ui, "Battery & idle", |ui| {
            let mut changed = ui
                .checkbox(&mut self.idle_enabled, "Enable idle actions (dim, lock, suspend)")
                .changed();
            ui.horizontal(|ui| {
                ui.label("Dim / blank screen after");
                changed |= slider_save_on_release(ui, &mut self.idle_dim_min, 0..=120, " min");
            });
            ui.horizontal(|ui| {
                ui.label("Lock screen after");
                changed |= slider_save_on_release(ui, &mut self.idle_lock_min, 0..=240, " min");
            });
            ui.horizontal(|ui| {
                ui.label("Suspend after (0 = off)");
                changed |=
                    slider_save_on_release(ui, &mut self.idle_suspend_min, 0..=240, " min");
            });
            ui.horizontal(|ui| {
                ui.label("On lid close");
                let mut lid = self.lid_action.clone();
                egui::ComboBox::from_id_salt("lid-action")
                    .selected_text(match lid.as_str() {
                        "ignore" => "Do nothing",
                        "suspend" => "Suspend (installed system)",
                        _ => "Lock the screen",
                    })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut lid, "lock".into(), "Lock the screen");
                        ui.selectable_value(&mut lid, "ignore".into(), "Do nothing");
                        ui.selectable_value(
                            &mut lid,
                            "suspend".into(),
                            "Suspend (installed system)",
                        );
                    });
                if lid != self.lid_action {
                    self.lid_action = lid;
                    changed = true;
                }
            });
            if changed {
                self.save_power_idle();
            }
            ui.label(
                RichText::new("0 minutes turns an idle action off. Applied by infinity-powerd; on the live USB session suspend falls back to locking.")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
        });
    }

    fn draw_personalization(&mut self, ui: &mut egui::Ui) {
        section_title(
            ui,
            "Personalization",
            "Wallpaper and accent colour are applied to the desktop immediately",
        );
        card(ui, "Background", |ui| {
            ui.label(RichText::new("Choose a wallpaper preset").color(TEXT_DIM));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (id, name, color) in WALLPAPERS {
                    let selected = self.wallpaper == *id;
                    let (tile, resp) = ui
                        .allocate_exact_size(egui::vec2(140.0, 80.0), egui::Sense::click());
                    // Thumbnail of the real wallpaper picture, with the colour
                    // as fallback when the file is not installed.
                    ui.painter().rect_filled(tile, Rounding::same(8.0), *color);
                    let preview = format!("/usr/share/backgrounds/infinity/{id}.png");
                    if std::path::Path::new(&preview).is_file() {
                        egui::Image::new(format!("file://{preview}"))
                            .fit_to_exact_size(tile.size())
                            .paint_at(ui, tile);
                    }
                    if resp.hovered() {
                        ui.painter().rect_filled(
                            tile,
                            Rounding::same(8.0),
                            Color32::from_white_alpha(18),
                        );
                    }
                    ui.painter().rect_stroke(
                        tile,
                        Rounding::same(8.0),
                        Stroke::new(
                            if selected { 2.5 } else { 1.0 },
                            if selected {
                                ACCENT
                            } else {
                                Color32::from_white_alpha(45)
                            },
                        ),
                    );
                    // Dark name strip so the label stays readable on every picture.
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            egui::Pos2::new(tile.left() + 5.0, tile.bottom() - 24.0),
                            egui::vec2(tile.width() - 10.0, 19.0),
                        ),
                        Rounding::same(4.0),
                        Color32::from_black_alpha(130),
                    );
                    ui.painter().text(
                        egui::Pos2::new(tile.center().x, tile.bottom() - 14.5),
                        egui::Align2::CENTER_CENTER,
                        *name,
                        egui::FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                    if selected {
                        // Crisp vector check badge (no font glyph).
                        let check_rect = egui::Rect::from_min_size(
                            egui::Pos2::new(tile.right() - 24.0, tile.top() + 6.0),
                            egui::vec2(18.0, 18.0),
                        );
                        paint_badge(ui.painter(), check_rect, BadgeIcon::Check);
                    }
                    if resp.clicked() {
                        self.wallpaper = (*id).to_string();
                        self.save_config();
                    }
                }
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new("Built-in wallpapers: /usr/share/backgrounds/infinity. The desktop and this preview update immediately.")
                    .size(11.0)
                    .color(TEXT_DIM),
            );
            ui.add_space(4.0);
            ui.label(RichText::new("Or use an image from this computer").color(TEXT_DIM));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.image_path)
                        .desired_width(420.0)
                        .hint_text("Pictures/wallpaper.png"),
                );
                if primary_button(ui, "Use image", true) {
                    let path = self.image_path.trim().to_string();
                    if std::path::Path::new(&path).is_file() {
                        self.wallpaper = format!("image:{path}");
                        self.save_config();
                    } else {
                        self.status = format!("Image not found: {path}");
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("Active background: {}", self.wallpaper))
                    .size(11.5)
                    .color(TEXT_DIM),
            );
        });
        card(ui, "Accent colour", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (id, name, color) in ACCENTS {
                    let selected = self.accent == *id;
                    let resp = ui.add_sized(
                        [104.0, 44.0],
                        egui::Button::new(
                            RichText::new(*name).color(Color32::BLACK).strong(),
                        )
                        .fill(*color)
                        .rounding(Rounding::same(8.0))
                        .stroke(if selected {
                            Stroke::new(2.5, Color32::WHITE)
                        } else {
                            Stroke::NONE
                        }),
                    );
                    if selected {
                        let check_rect = egui::Rect::from_min_size(
                            egui::Pos2::new(resp.rect.right() - 18.0, resp.rect.top() + 4.0),
                            egui::vec2(14.0, 14.0),
                        );
                        paint_badge(ui.painter(), check_rect, BadgeIcon::Check);
                    }
                    if resp.clicked() {
                        self.accent = (*id).to_string();
                        self.apply_theme_system();
                    }
                }
            });
        });
        card(ui, "Themes, icons & cursors", |ui| {
            ui.label(
                RichText::new("Themes and icon packs come from the Zorin OS GitHub organization (zorin-desktop-themes and zorin-icon-themes). Free desktop themes may be swapped at run time.")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
            ui.add_space(4.0);
            let prev_mode = self.theme_mode.clone();
            let prev_align = self.taskbar_align.clone();
            ui.horizontal(|ui| {
                ui.label("Mode");
                egui::ComboBox::from_id_salt("theme-mode")
                    .selected_text(if self.theme_mode == "light" { "Light" } else { "Dark" })
                    .width(130.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.theme_mode, "dark".into(), "Dark");
                        ui.selectable_value(&mut self.theme_mode, "light".into(), "Light");
                    });
                ui.add_space(12.0);
                ui.label("Taskbar");
                egui::ComboBox::from_id_salt("taskbar-layout")
                    .selected_text(
                        TASKBAR_LAYOUTS
                            .iter()
                            .find(|(id, _)| *id == self.taskbar_align)
                            .map(|(_, name)| *name)
                            .unwrap_or("Centered (Windows 11)"),
                    )
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for (id, name) in TASKBAR_LAYOUTS {
                            ui.selectable_value(&mut self.taskbar_align, (*id).to_string(), *name);
                        }
                    });
            });
            if self.theme_mode != prev_mode {
                // Couple color-scheme with the GTK theme variant so GTK3 and
                // libadwaita apps do not end up in opposite modes.
                let light = self.theme_mode == "light";
                let swapped = if light {
                    self.gtk_theme.strip_suffix("-Dark").map(|b| format!("{b}-Light"))
                } else {
                    self.gtk_theme.strip_suffix("-Light").map(|b| format!("{b}-Dark"))
                };
                if let Some(candidate) = swapped {
                    if GTK_THEMES.iter().any(|(id, _)| *id == candidate) {
                        self.gtk_theme = candidate;
                    }
                }
            }
            if self.theme_mode != prev_mode || self.taskbar_align != prev_align {
                self.apply_theme_system();
            }
            ui.add_space(6.0);
            let prev_gtk = self.gtk_theme.clone();
            let prev_icon = self.icon_theme.clone();
            ui.horizontal(|ui| {
                ui.label("GTK theme");
                egui::ComboBox::from_id_salt("gtk-theme")
                    .selected_text(&self.gtk_theme)
                    .width(230.0)
                    .show_ui(ui, |ui| {
                        for (id, name) in GTK_THEMES {
                            ui.selectable_value(&mut self.gtk_theme, (*id).to_string(), *name);
                        }
                    });
                ui.add_space(10.0);
                ui.label("Icon pack");
                egui::ComboBox::from_id_salt("icon-theme")
                    .selected_text(&self.icon_theme)
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for id in ICON_THEMES {
                            ui.selectable_value(&mut self.icon_theme, (*id).to_string(), *id);
                        }
                    });
            });
            if self.gtk_theme != prev_gtk || self.icon_theme != prev_icon {
                self.apply_theme_system();
            }
            ui.add_space(6.0);
            let prev_cursor = self.cursor_theme.clone();
            let prev_color = self.cursor_color.clone();
            ui.horizontal(|ui| {
                ui.label("Cursor");
                egui::ComboBox::from_id_salt("cursor-theme")
                    .selected_text(&self.cursor_theme)
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for id in CURSOR_THEMES {
                            ui.selectable_value(&mut self.cursor_theme, (*id).to_string(), *id);
                        }
                    });
                ui.add_space(8.0);
                ui.label("Colour");
                egui::ComboBox::from_id_salt("cursor-color")
                    .selected_text(
                        CURSOR_COLORS
                            .iter()
                            .find(|(id, _, _)| *id == self.cursor_color)
                            .map(|(_, name, _)| *name)
                            .unwrap_or("Default"),
                    )
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for (id, name, _) in CURSOR_COLORS {
                            ui.selectable_value(&mut self.cursor_color, (*id).to_string(), *name);
                        }
                    });
                ui.add_space(10.0);
                if primary_button(ui, "Apply theme system-wide", true) {
                    self.apply_theme_system();
                }
            });
            if self.cursor_theme != prev_cursor || self.cursor_color != prev_color {
                self.apply_theme_system();
            }
            if button(ui, "Reset Infinity defaults") {
                self.gtk_theme = "ZorinBlue-Dark".into();
                self.icon_theme = "Zorin".into();
                self.cursor_theme = "Adwaita".into();
                self.cursor_color = "default".into();
                self.theme_mode = "dark".into();
                self.accent = "cyan".into();
                self.taskbar_align = "center".into();
                self.apply_theme_system();
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new("Apply writes GTK 3/4 settings, GVfs settings, labwc window decorations and Infinity shell settings, then reloads labwc.")
                    .size(11.0)
                    .color(TEXT_DIM),
            );
        });
        card(ui, "Desktop icons and taskbar", |ui| {
            ui.label("The desktop uses a Windows 11 layout: centered or left taskbar, rounded windows, Start menu, quick settings, window buttons and desktop context menu. Right-click empty taskbar space for Light/Dark theme, alignment and pin/unpin options; Mode and Taskbar above do the same from Settings.");
            ui.label("Drag desktop icons to reorder them. Right-click the desktop for New folder, New document, Open terminal, Select all, Change wallpaper and Take screenshot.");
        });
    }

    fn draw_network(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Network & internet", "Real NetworkManager status and Wi-Fi control");
        card(ui, "Wi-Fi", |ui| {
            ui.horizontal(|ui| {
                if primary_button(ui, "Turn Wi-Fi on", !self.busy) {
                    self.start_job("Enabling Wi-Fi...", || {
                        let out = cmd_output("rfkill", &["unblock", "all"]);
                        let radio = cmd_output("nmcli", &["radio", "wifi", "on"]);
                        std::thread::sleep(Duration::from_millis(1200));
                        let scan = cmd_output(
                            "timeout",
                            &["20", "nmcli", "device", "wifi", "rescan"],
                        );
                        format!("{out}\n{radio}\n{scan}")
                    });
                }
                if button(ui, "Turn off") {
                    self.start_job("Disabling Wi-Fi...", || {
                        cmd_output("nmcli", &["radio", "wifi", "off"])
                    });
                }
                if button(ui, "Refresh") {
                    self.refresh_network();
                }
                if button(ui, "Save Wi-Fi report") {
                    self.start_job("Collecting Wi-Fi diagnostics...", || {
                        let report = format!("{}/wifi-report.txt", home_dir().display());
                        cmd_output("infinity-wifi-report", &[report.as_str()])
                    });
                }
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new("Use the Wi-Fi button in the taskbar to scan and connect to a network. Wired Ethernet connects automatically.")
                    .color(TEXT_DIM)
                    .size(12.0),
            );
            ui.label(
                RichText::new(format!("If Wi-Fi fails, Save Wi-Fi report writes driver, firmware, rfkill and NetworkManager logs to {}/wifi-report.txt.", home_dir().display()))
                    .color(TEXT_DIM)
                    .size(11.5),
            );
        });
        card(ui, "NetworkManager state", |ui| {
            collapsible_output(ui, "nm-state", "Show NetworkManager details", &self.net_text);
        });
        if self.busy {
            ui.label(RichText::new("Working...").color(ACCENT));
        }
        if self.job_rx.is_none() && !self.job_log.is_empty() {
            collapsible_output(ui, "network-job", "Show command output", &self.job_log);
        }
    }

    fn draw_devices(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Bluetooth & devices", "Hardware detected on this computer");
        card(ui, "Detected hardware", |ui| {
            ui.horizontal(|ui| {
                if button(ui, "Refresh") {
                    self.refresh_devices();
                }
                if button(ui, "Keyboard settings") {
                    self.section = Section::Keyboard;
                }
                if button(ui, "Mouse settings") {
                    self.section = Section::Mouse;
                }
            });
            ui.add_space(6.0);
            collapsible_output(ui, "device-list", "Show detected hardware list", &self.devices_text);
        });
    }

    fn draw_apps(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Apps", "Installed applications and the Software center");
        card(ui, "Software", |ui| {
            ui.label("Software is Ubuntu's GNOME Software center. It installs .deb packages through PackageKit/APT and Flatpak apps from Flathub. Snap packages are not supported in Infinity OS.");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Open Software", true) {
                    let _ = Command::new("gnome-software").spawn();
                }
                if button(ui, "Update package lists") {
                    self.start_job("Updating Ubuntu package lists...", || apt_command(&["update"]));
                }
                if button(ui, "Refresh") {
                    self.refresh_apps();
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Flatpak: {} · Ubuntu packages: apt / dpkg", cmd_output("flatpak", &["--version"]).lines().next().unwrap_or("not available"))).size(11.5).color(TEXT_DIM));
        });
        card(ui, "Installed applications", |ui| {
            let apt_count = installed_packages().len();
            ui.label(
                RichText::new(format!(
                    "{} desktop applications · {} Ubuntu APT packages installed",
                    self.app_count, apt_count
                ))
                .size(11.5)
                .color(TEXT_DIM),
            );
            ui.add_space(6.0);
            let mut launch: Option<usize> = None;
            egui::ScrollArea::vertical()
                .id_salt("installed-apps-list")
                .max_height(300.0)
                .show(ui, |ui| {
                    for (index, app) in self.apps.iter().enumerate() {
                        egui::Frame::none()
                            .fill(ELEVATED)
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::symmetric(12.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (badge_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(30.0, 30.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_badge(ui.painter(), badge_rect, BadgeIcon::App);
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(&app.name).size(13.0).strong());
                                        let executable = app
                                            .exec
                                            .split_whitespace()
                                            .next()
                                            .unwrap_or("")
                                            .trim_matches('"');
                                        ui.label(
                                            RichText::new(format!("{} · {}", app.source, executable))
                                                .size(10.5)
                                                .color(TEXT_DIM),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if button(ui, "Open") {
                                                launch = Some(index);
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(4.0);
                    }
                });
            if let Some(index) = launch {
                if let Some(app) = self.apps.get(index) {
                    open_desktop_app(app);
                    self.status = format!("Opening {}", app.name);
                }
            }
        });
        card(ui, "Default apps", |ui| {
            ui.label("Web browser: Brave Browser");
            ui.label("File manager: Infinity Files");
            ui.label("Text editor: Infinity Notepad (default for text files, auto-updates from GitHub releases)");
            ui.label("Terminal: Infinity Terminal (sudo apt install works inside it)");
        });
    }

    fn draw_accounts(&mut self, ui: &mut egui::Ui) {
        let user = current_user();
        section_title(ui, "Accounts", "Local user account");
        card(ui, &user, |ui| {
            let groups = cmd_output("id", &[user.as_str()]);
            ui.label(format!("Account name: {user}"));
            ui.label(format!("Groups: {}", groups));
            ui.label(format!("Home folder: {}", home_dir().display()));
            ui.label("On the live image files and settings are in RAM. After installing to a disk they are saved on the disk.");
        });
        card(ui, "Change password", |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.password)
                        .password(true)
                        .hint_text("New password")
                        .desired_width(260.0),
                );
                if primary_button(ui, "Change", true) {
                    self.apply_password();
                }
            });
        });
    }

    fn draw_time_language(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Time & language", "Real clock, timezone, NTP sync and locale");
        card(ui, "Date and time", |ui| {
            let now = cmd_output("date", &["+%A, %d %B %Y  %H:%M:%S %Z"]);
            ui.label(RichText::new(now).size(17.0).strong());
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("timezone")
                    .selected_text(&self.timezone)
                    .width(230.0)
                    .show_ui(ui, |ui| {
                        for tz in TIMEZONES {
                            ui.selectable_value(&mut self.timezone, (*tz).to_string(), *tz);
                        }
                    });
                if primary_button(ui, "Apply timezone", true) {
                    self.apply_timezone();
                }
                if button(ui, "Sync time now") {
                    self.start_job("Syncing clock with the internet...", sync_time_now);
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("The clock syncs from an internet time server at boot. Use Sync time now after connecting to Wi-Fi.")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
        });
        card(ui, "Language & region", |ui| {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("language")
                    .selected_text(&self.language)
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for (code, name) in LANGUAGES {
                            ui.selectable_value(
                                &mut self.language,
                                (*code).to_string(),
                                format!("{name} ({code})"),
                            );
                        }
                    });
                if primary_button(ui, "Apply", true) {
                    // language can come from settings.conf; only allowlisted
                    // values may reach the root-owned locale file.
                    if LANGUAGES.iter().any(|(code, _)| *code == self.language) {
                        let _ = write_system_file(
                            "/etc/default/locale",
                            &format!("LANG={}\n", self.language),
                        );
                        self.save_config();
                        self.status = format!("Language set to {}", self.language);
                    } else {
                        self.status = format!("Unknown language: {}", self.language);
                    }
                }
            });
        });
        if self.job_rx.is_none() && !self.job_log.is_empty() {
            collapsible_output(ui, "time-job", "Show time sync output", &self.job_log);
        }
    }

    fn draw_keyboard(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Keyboard", "Layout and typing options for the Wayland session");
        card(ui, "Keyboard layout", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (code, name) in LAYOUTS {
                    let selected = self.layout == *code;
                    if ui
                        .selectable_label(selected, format!("{name} ({code})"))
                        .clicked()
                    {
                        self.layout = (*code).to_string();
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Apply layout", true) {
                    self.apply_keyboard();
                }
            });
            ui.label(
                RichText::new("Shortcuts: Super opens the desktop menu, Super+F Files, Super+B Brave, Super+M Task Manager, Ctrl+Shift+Esc Task Manager, Print takes a screenshot.")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
        });
        card(ui, "Typing", |ui| {
            ui.label("Keyboard repeat and layout are stored in the labwc Wayland compositor configuration.");
            ui.label("Layout applies to new windows immediately and to every window after a session restart.");
        });
    }

    fn draw_mouse(&mut self, ui: &mut egui::Ui) {
        section_title(
            ui,
            "Mouse & touchpad",
            "Pointer theme, size, colour, scrolling and tap-to-click",
        );
        card(ui, "Pointer and touchpad", |ui| {
            ui.horizontal(|ui| {
                ui.label("Pointer theme");
                egui::ComboBox::from_id_salt("mouse-cursor-theme")
                    .selected_text(&self.cursor_theme)
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for id in CURSOR_THEMES {
                            ui.selectable_value(&mut self.cursor_theme, (*id).to_string(), *id);
                        }
                    });
                ui.add_space(8.0);
                ui.label("Pointer size");
                ui.add(egui::Slider::new(&mut self.cursor_size, 16..=64).suffix(" px"));
            });
            ui.add_space(2.0);
            ui.label("Pointer colour");
            ui.horizontal_wrapped(|ui| {
                for (id, name, color) in CURSOR_COLORS {
                    let selected = self.cursor_color == *id;
                    let text_color = if matches!(*id, "default" | "white") {
                        Color32::BLACK
                    } else {
                        Color32::WHITE
                    };
                    let resp = ui.add_sized(
                        [84.0, 34.0],
                        egui::Button::new(
                            RichText::new(*name).color(text_color).strong(),
                        )
                        .fill(*color)
                        .rounding(Rounding::same(7.0))
                        .stroke(if selected {
                            Stroke::new(2.5, Color32::WHITE)
                        } else {
                            Stroke::NONE
                        }),
                    );
                    if resp.clicked() {
                        self.cursor_color = (*id).to_string();
                    }
                }
            });
            ui.label(
                RichText::new("A colour other than Default writes an Infinity Xcursor theme into ~/.local/share/icons, so labwc, XWayland and GTK apps all use the same pointer.")
                    .size(11.0)
                    .color(TEXT_DIM),
            );
            ui.add_space(4.0);
            ui.checkbox(&mut self.natural_scroll, "Natural scrolling (touchpad)");
            ui.checkbox(&mut self.tap_click, "Tap to click");
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new("Display scaling").strong());
            ui.label(
                RichText::new("Scales the Infinity desktop, Settings and Terminal for high-DPI screens.")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
            ui.horizontal(|ui| {
                ui.add(
                    egui::Slider::new(&mut self.ui_scale, 75..=200)
                        .step_by(5.0)
                        .suffix("%"),
                );
                if primary_button(ui, "Apply display scaling", true) {
                    self.save_config();
                    self.pending_scale = Some(self.ui_scale as f32 / 100.0);
                    self.status = format!("Display scaling set to {}%", self.ui_scale);
                }
            });
            ui.add_space(8.0);
            if primary_button(ui, "Apply pointer settings", true) {
                self.apply_pointer_settings();
            }
            ui.label(
                RichText::new("Pointer theme, size and colour are written to ~/.config/labwc/environment, GTK 3/4 settings and gsettings (XCURSOR_THEME / XCURSOR_SIZE / cursor-theme / cursor-size). Natural scrolling and tap-to-click update the <libinput> block in ~/.config/labwc/rc.xml. Everything reloads with labwc --reconfigure.")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
        });
    }

    fn draw_privacy(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Privacy & security", "Device permissions and local data");
        card(ui, "Permissions", |ui| {
            let changed = toggle_row(
                ui,
                &mut self.camera,
                "Camera",
                "Allow applications to use the camera device.",
            ) | toggle_row(
                ui,
                &mut self.microphone,
                "Microphone",
                "Allow applications to record audio from the microphone.",
            ) | toggle_row(
                ui,
                &mut self.location,
                "Location",
                "Allow applications to read the approximate location.",
            );
            if changed {
                self.save_config();
            }
            ui.label(
                RichText::new(format!("Saved to /etc/infinity/privacy.conf and {}/.config/infinity-desktop/settings.conf.", home_dir().display()))
                    .size(11.0)
                    .color(TEXT_DIM),
            );
        });
        card(ui, "Recent activity", |ui| {
            ui.label("Clear recent files, clipboard helper data and temporary files.");
            ui.add_space(4.0);
            if button(ui, "Clear recent files") {
                let recent = format!("{}/.local/share/recently-used.xbel", home_dir().display());
                let _ = fs::remove_file(&recent);
                let _ = fs::remove_dir_all(format!("{}/.cache/thumbnails", home_dir().display()));
                self.status = "Recent files cleared".to_string();
            }
        });
        card(ui, "Firewall", |ui| {
            ui.horizontal(|ui| {
                status_pill(ui, "UFW firewall", self.firewall_on);
                if button(ui, "Open firewall settings") {
                    self.section = Section::Firewall;
                }
            });
        });
    }

    fn draw_firewall(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Firewall & updates", "UFW firewall and Ubuntu 26.04 LTS package updates");
        card(ui, "Firewall (UFW)", |ui| {
            ui.horizontal(|ui| {
                status_pill(ui, "UFW firewall", self.firewall_on);
                ui.add_space(6.0);
                if primary_button(ui, "Enable firewall", !self.busy && !self.firewall_on) {
                    self.start_job("Enabling firewall...", || {
                        cmd_output("/usr/bin/sudo", &["-n", "ufw", "--force", "enable"])
                    });
                }
                if button(ui, "Disable") {
                    self.start_job("Disabling firewall...", || {
                        cmd_output("/usr/bin/sudo", &["-n", "ufw", "disable"])
                    });
                }
                if button(ui, "Refresh") {
                    self.refresh_firewall();
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("UFW blocks unsolicited incoming connections. Rules and status come from the real ufw command.")
                    .size(11.0)
                    .color(TEXT_DIM),
            );
            collapsible_output(ui, "ufw-status", "Show firewall status output", &self.firewall_text);
        });
        card(ui, "Software updates", |ui| {
            ui.label(format!("APT sources are linked to {} (resolute).", os_pretty_name()));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Check for updates", !self.busy) {
                    self.start_job("Checking Ubuntu repositories...", || {
                        let mut log = apt_command(&["update"]);
                        log.push_str("\n\nUpgradable packages:\n");
                        log.push_str(&cmd_output("apt", &["list", "--upgradable"]));
                        log
                    });
                }
                if button(ui, "Install updates") {
                    self.start_job("Installing updates (this can take a few minutes)...", || {
                        let mut log = apt_command(&["update"]);
                        log.push_str("\n\n");
                        log.push_str(&apt_command(&["-y", "upgrade"]));
                        log
                    });
                }
            });
            if self.busy {
                ui.add_space(4.0);
                ui.label(RichText::new("Working...").color(ACCENT));
            }
            if self.job_rx.is_none() && !self.job_log.is_empty() {
                ui.add_space(4.0);
                collapsible_output(ui, "apt-output", "Show update command output", &self.job_log);
            }
        });
    }

    fn draw_about(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "About Infinity OS", "A real Linux desktop built on Ubuntu 26.04 LTS");
        card(ui, OS_VERSION_NAME, |ui| {
            ui.label("Desktop: Infinity Desktop background + Infinity Panel taskbar (native Rust + egui on Wayland/labwc 0.9)");
            ui.label(format!("Base: {}", os_pretty_name()));
            ui.label(format!("Kernel: {}", read_trim("/proc/sys/kernel/osrelease")));
            ui.label("Browser: Brave (default)");
            ui.label("Task Manager: Infinity Task Manager");
            ui.label("Software: GNOME Software (Ubuntu APT packages and Flatpak/Flathub; no Snap)");
            ui.label("Text editor: Infinity Notepad (auto-updates from GitHub releases)");
            ui.label("Themes and icons: Zorin OS (github.com/ZorinOS)");
            ui.label("Package manager: apt / dpkg from the Ubuntu 26.04 LTS archive");
            ui.label("Windows apps: XWayland is enabled for Wine; install Wine from Software.");
            ui.label("Android apps: Waydroid needs a binder-enabled kernel and is not installed by default.");
        });
        card(ui, "Ubuntu repositories", |ui| {
            let sources = fs::read_to_string("/etc/apt/sources.list.d/ubuntu.sources")
                .unwrap_or_else(|_| "(sources file missing)".to_string());
            collapsible_output(ui, "apt-sources", "Show APT sources", &sources);
        });
    }
}

/// A slider that reports a completed change only when the handle is released
/// (or changed without dragging, for example with the keyboard or a click on
/// the track). While the handle is dragged no save is requested, so
/// settings.conf is not rewritten on every drag step.
fn slider_save_on_release(
    ui: &mut egui::Ui,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
) -> bool {
    let response = ui.add(egui::Slider::new(value, range).suffix(suffix));
    response.drag_stopped() || (response.changed() && !response.dragged())
}

/// Target colour for a generated Xcursor theme. "default" keeps the base
/// theme unchanged.
fn cursor_rgb(id: &str) -> Option<(u8, u8, u8)> {
    match id {
        "white" => Some((0xFF, 0xFF, 0xFF)),
        "black" => Some((0x10, 0x12, 0x16)),
        "blue" => Some((0x3B, 0x82, 0xF6)),
        "cyan" => Some((0x63, 0xE2, 0xFF)),
        "green" => Some((0x4A, 0xDE, 0x80)),
        "orange" => Some((0xFB, 0x92, 0x3C)),
        "pink" => Some((0xF4, 0x72, 0xB6)),
        _ => None,
    }
}

fn safe_theme_name(theme: &str) -> String {
    let name: String = theme
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if name.is_empty() {
        "Adwaita".to_string()
    } else {
        name
    }
}

fn cursor_source_dir(theme: &str) -> Option<std::path::PathBuf> {
    let home = home_dir();
    let candidates = [
        home.join(".local/share/icons").join(theme).join("cursors"),
        home.join(".icons").join(theme).join("cursors"),
        std::path::PathBuf::from("/usr/share/icons")
            .join(theme)
            .join("cursors"),
        std::path::PathBuf::from("/usr/share/pixmaps")
            .join(theme)
            .join("cursors"),
        std::path::PathBuf::from("/usr/share/cursors/xorg-x11")
            .join(theme)
            .join("cursors"),
    ];
    candidates.into_iter().find(|p| p.is_dir())
}

fn read_le_u32(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Recolour every Xcursor image chunk while keeping the alpha channel. The
/// shading (dark outline, bright edge) is preserved: each pixel keeps its
/// luminance and takes the target hue. Unknown chunks are copied unchanged.
fn recolor_xcursor(data: &[u8], rgb: (u8, u8, u8)) -> Vec<u8> {
    let mut out = data.to_vec();
    if data.len() < 16 || read_le_u32(data, 0) != Some(0x7275_6358) {
        return out;
    }
    let ntoc = read_le_u32(data, 12).unwrap_or(0) as usize;
    for i in 0..ntoc {
        let toc = 16 + i * 12;
        let ctype = match read_le_u32(data, toc) {
            Some(v) => v,
            None => break,
        };
        if ctype != 0xfffd_0002 {
            continue;
        }
        let pos = match read_le_u32(data, toc + 8) {
            Some(v) => v as usize,
            None => continue,
        };
        let width = match read_le_u32(data, pos + 16) {
            Some(v) => v as usize,
            None => continue,
        };
        let height = match read_le_u32(data, pos + 20) {
            Some(v) => v as usize,
            None => continue,
        };
        let pix_off = pos + 36;
        let count = width.saturating_mul(height);
        if count == 0 {
            continue;
        }
        let Some(end) = pix_off.checked_add(count.saturating_mul(4)) else {
            continue;
        };
        if end > data.len() {
            continue;
        }
        for j in 0..count {
            let o = pix_off + j * 4;
            let px = u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]);
            let a = px >> 24;
            if a == 0 {
                continue;
            }
            let ur = ((px >> 16) & 0xff) * 255 / a;
            let ug = ((px >> 8) & 0xff) * 255 / a;
            let ub = (px & 0xff) * 255 / a;
            let lum = (0.2126 * ur as f32 + 0.7152 * ug as f32 + 0.0722 * ub as f32) / 255.0;
            let shade = 0.25 + 0.75 * lum.clamp(0.0, 1.0);
            let nr = (rgb.0 as f32 * shade).round().clamp(0.0, 255.0) as u32;
            let ng = (rgb.1 as f32 * shade).round().clamp(0.0, 255.0) as u32;
            let nb = (rgb.2 as f32 * shade).round().clamp(0.0, 255.0) as u32;
            let npx = (a << 24) | ((nr * a / 255) << 16) | ((ng * a / 255) << 8) | (nb * a / 255);
            out[o..o + 4].copy_from_slice(&npx.to_le_bytes());
        }
    }
    out
}

/// Return the theme name to give XCURSOR_THEME / GTK / gsettings. For a
/// colour other than "default" this creates ~/.local/share/icons/
/// Infinity-<theme>-<colour> from the base theme once; if the base theme is
/// missing or the copy fails, the plain theme name is used.
fn ensure_cursor_theme(theme: &str, color: &str) -> String {
    let base = safe_theme_name(theme);
    let Some(rgb) = cursor_rgb(color) else {
        return base;
    };
    let Some(src) = cursor_source_dir(theme).or_else(|| cursor_source_dir(&base)) else {
        return base;
    };
    let gen = format!("Infinity-{base}-{color}");
    let icons_dir = home_dir().join(".local/share/icons");
    let dest_root = icons_dir.join(&gen);
    if dest_root.join("cursors").is_dir() {
        return gen;
    }
    let tmp = icons_dir.join(format!(".{gen}.tmp"));
    let _ = fs::remove_dir_all(&tmp);
    let dest = tmp.join("cursors");
    if fs::create_dir_all(&dest).is_err() {
        return base;
    }
    if let Ok(entries) = fs::read_dir(&src) {
        for entry in entries.flatten() {
            let from = entry.path();
            let to = dest.join(entry.file_name());
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                if let Ok(target) = fs::read_link(&from) {
                    let _ = std::os::unix::fs::symlink(target, &to);
                }
            } else if ft.is_file() {
                if let Ok(bytes) = fs::read(&from) {
                    let colored = if bytes.starts_with(b"Xcur") {
                        recolor_xcursor(&bytes, rgb)
                    } else {
                        bytes
                    };
                    let _ = fs::write(&to, colored);
                }
            }
        }
    }
    if let Some(theme_dir) = src.parent() {
        if let Ok(index) = fs::read(theme_dir.join("index.theme")) {
            let _ = fs::write(tmp.join("index.theme"), index);
        }
    }
    let _ = fs::remove_dir_all(&dest_root);
    if fs::rename(&tmp, &dest_root).is_err() {
        let _ = fs::remove_dir_all(&tmp);
        return base;
    }
    gen
}

/// Add or replace the <libinput> block in labwc rc.xml.
///
/// Categories follow labwc 0.9: `touchpad` matches laptop trackpads (this is
/// where tap-to-click applies), `non-touch` matches mice and `touch` would
/// only match touchscreens/drawing tablets.
fn update_libinput(rc: &str, natural: bool, tap: bool) -> String {
    let yn = |v: bool| if v { "yes" } else { "no" };
    let block = format!(
        "  <libinput>\n    <device>\n      <naturalScroll>{n}</naturalScroll>\n    </device>\n    <device category=\"touchpad\">\n      <naturalScroll>{n}</naturalScroll>\n      <tap>{t}</tap>\n      <tapAndDrag>yes</tapAndDrag>\n      <dragLock>no</dragLock>\n      <disableWhileTyping>yes</disableWhileTyping>\n    </device>\n    <device category=\"non-touch\">\n      <naturalScroll>{n}</naturalScroll>\n    </device>\n  </libinput>\n",
        n = yn(natural),
        t = yn(tap)
    );
    if let Some(start) = rc.find("<libinput>") {
        if let Some(rel_end) = rc[start..].find("</libinput>") {
            let end = start + rel_end + "</libinput>".len();
            let mut out = String::new();
            out.push_str(&rc[..start]);
            out.push_str(block.trim_end());
            out.push_str(&rc[end..]);
            return out;
        }
    }
    if let Some(pos) = rc
        .rfind("</labwc_config>")
        .or_else(|| rc.rfind("</openbox_config>"))
    {
        format!("{}{}{}", &rc[..pos], block, &rc[pos..])
    } else {
        rc.to_string()
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_job();
        if let Some(scale) = self.pending_scale.take() {
            ctx.set_zoom_factor(scale.clamp(0.75, 2.0));
        }
        ctx.request_repaint_after(Duration::from_millis(750));

        egui::SidePanel::left("settings-sidebar")
            .exact_width(if self.sidebar_compact { 68.0 } else { 236.0 })
            .frame(
                egui::Frame::none()
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(12.0, 8.0)),
            )
            .show(ctx, |ui| {
                self.sidebar(ui);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(CANVAS)
                    .inner_margin(Margin::symmetric(26.0, 22.0)),
            )
            .show(ctx, |ui| {
                if !self.status.is_empty() {
                    egui::Frame::none()
                        .fill(Color32::from_rgb(0x1D, 0x2B, 0x40))
                        .rounding(Rounding::same(7.0))
                        .inner_margin(Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&self.status).size(12.0).color(ACCENT));
                        });
                    ui.add_space(8.0);
                }
                egui::ScrollArea::vertical()
                    .id_salt("settings-content-scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        match self.section {
                            Section::System => self.draw_system(ui),
                            Section::Personalization => self.draw_personalization(ui),
                            Section::Network => self.draw_network(ui),
                            Section::Devices => self.draw_devices(ui),
                            Section::Apps => self.draw_apps(ui),
                            Section::Accounts => self.draw_accounts(ui),
                            Section::TimeLanguage => self.draw_time_language(ui),
                            Section::Keyboard => self.draw_keyboard(ui),
                            Section::Mouse => self.draw_mouse(ui),
                            Section::Privacy => self.draw_privacy(ui),
                            Section::Firewall => self.draw_firewall(ui),
                            Section::About => self.draw_about(ui),
                        }
                        ui.add_space(24.0);
                    });
            });
    }
}

fn main() -> eframe::Result<()> {
    // `infinity-settings --personalization` opens straight on the wallpaper and
    // theme page (used by the desktop "Change wallpaper" menu entry).
    let section = if std::env::args()
        .skip(1)
        .any(|a| a == "--personalization" || a == "personalization")
    {
        Section::Personalization
    } else {
        Section::System
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Settings")
            .with_app_id("infinity-settings")
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Settings",
        options,
        Box::new(move |cc| Ok(Box::new(SettingsApp::new(cc, section)))),
    )
}
