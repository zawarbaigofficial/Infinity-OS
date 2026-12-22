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
    fn glyph(self) -> &'static str {
        match self {
            Section::System => "▣",
            Section::Personalization => "◈",
            Section::Network => "◎",
            Section::Devices => "⌘",
            Section::Apps => "▦",
            Section::Accounts => "♙",
            Section::TimeLanguage => "◷",
            Section::Keyboard => "⌨",
            Section::Mouse => "◉",
            Section::Privacy => "◈",
            Section::Firewall => "▤",
            Section::About => "∞",
        }
    }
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
    net_text: String,
    devices_text: String,
    firewall_text: String,
    firewall_on: bool,
    apps_text: String,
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
            net_text: String::new(),
            devices_text: String::new(),
            firewall_text: String::new(),
            firewall_on: false,
            apps_text: String::new(),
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
        let list = shell(
            "for f in /usr/share/applications/*.desktop; do [ -r \"$f\" ] || continue; n=$(sed -n 's/^Name=//p' \"$f\" | head -n1); [ -n \"$n\" ] && printf '%s\\n' \"$n\"; done | sort -u",
        );
        let count = list.lines().filter(|l| !l.trim().is_empty()).count();
        let preview: Vec<&str> = list.lines().take(40).collect();
        self.apps_text = format!(
            "{count} applications installed.\n\n{}\n\nDefault browser: Brave Browser\nUbuntu package base: {}",
            preview.join("\n"),
            os_pretty_name()
        );
    }

    /// Push the selected GTK theme, icon pack, cursor, colour mode, accent and
    /// window theme to every layer at once: GTK 3/4 apps, GVfs settings,
    /// labwc window decorations/menus and the Infinity shell (through
    /// settings.conf). No restart or manual reload is needed.
    fn apply_theme_system(&mut self) {
        let accent = accent_hex(&self.accent);
        let light = self.theme_mode == "light";
        let dark_flag = if light { "0" } else { "1" };
        let gtk_ini = format!(
            "[Settings]\ngtk-theme-name={}\ngtk-icon-theme-name={}\ngtk-cursor-theme-name={}\ngtk-cursor-theme-size={}\ngtk-application-prefer-dark-theme={}\ngtk-font-name=DejaVu Sans 10\n",
            self.gtk_theme, self.icon_theme, self.cursor_theme, self.cursor_size, dark_flag
        );
        for de in ["gtk-3.0", "gtk-4.0"] {
            let _ = write_file(
                &format!("{}/.config/{de}/settings.ini", home_dir().display()),
                &gtk_ini,
            );
        }
        let env_path = format!("{}/.config/labwc/environment", home_dir().display());
        let _ = write_file(
            &env_path,
            &format!(
                "XKB_DEFAULT_LAYOUT={}\nXCURSOR_SIZE={}\nXCURSOR_THEME={}\n",
                self.layout, self.cursor_size, self.cursor_theme
            ),
        );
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
        let cursor_theme = self.cursor_theme.clone();
        let scheme = if light { "default" } else { "prefer-dark" };
        let size = self.cursor_size.to_string();
        // Run gsettings with argv, never through a shell: theme names come
        // from settings.conf, so interpolating them into `sh -c` would let a
        // crafted config file execute commands when Apply is clicked.
        for (key, value) in [
            ("gtk-theme", gtk_theme.as_str()),
            ("icon-theme", icon_theme.as_str()),
            ("cursor-theme", cursor_theme.as_str()),
            ("color-scheme", scheme),
        ] {
            let _ = Command::new("gsettings")
                .args(["set", "org.gnome.desktop.interface", key, value])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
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
        let _ = Command::new("labwc").arg("--reconfigure").status();
        self.save_config();
        self.status = format!(
            "Theme '{}', icons '{}', cursor '{}' and {} mode applied to the desktop and apps",
            self.gtk_theme, self.icon_theme, self.cursor_theme, self.theme_mode
        );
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
        let labwc_dir = format!("{}/.config/labwc", home_dir().display());
        let env_path = format!("{labwc_dir}/environment");
        let content = format!(
            "XKB_DEFAULT_LAYOUT={}\nXCURSOR_SIZE={}\nXCURSOR_THEME=Adwaita\n",
            self.layout, self.cursor_size
        );
        let _ = write_file(&env_path, &content);
        let _ = write_system_file(
            "/etc/default/keyboard",
            &format!(
                "XKBMODEL=\"pc105\"\nXKBLAYOUT=\"{}\"\nXKBVARIANT=\"\"\nXKBOPTIONS=\"\"\n",
                self.layout
            ),
        );
        let rc_path = format!("{labwc_dir}/rc.xml");
        if let Ok(rc_text) = fs::read_to_string(&rc_path) {
            if rc_text.contains("</openbox_config>") {
                let _ = write_file(
                    &rc_path,
                    &update_libinput(&rc_text, self.natural_scroll, self.tap_click),
                );
            }
        }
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
            ui.label(RichText::new("⚙").size(24.0).color(ACCENT));
            if !compact {
                ui.label(RichText::new("Settings").size(20.0).strong());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tip = if compact {
                    "Expand sidebar"
                } else {
                    "Collapse sidebar"
                };
                if ui
                    .add(egui::Button::new(RichText::new(if compact { "»" } else { "«" }).size(15.0)))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.sidebar_compact = !self.sidebar_compact;
                    let _ = set_config(
                        "settings_sidebar_compact",
                        if self.sidebar_compact { "true" } else { "false" },
                    );
                }
            });
        });
        ui.add_space(14.0);
        for section in Section::ALL {
            let selected = self.section == *section;
            let text = if compact {
                section.glyph().to_string()
            } else {
                format!("{}   {}", section.glyph(), section.label())
            };
            let resp = ui.add_sized(
                [ui.available_width(), 38.0],
                egui::Button::new(
                    RichText::new(text)
                        .size(if compact { 17.0 } else { 13.5 })
                        .color(if selected { Color32::WHITE } else { TEXT }),
                )
                .fill(if selected {
                    Color32::from_rgb(0x2A, 0x36, 0x52)
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(7.0)),
            )
            .on_hover_text(section.label());
            if resp.clicked() {
                self.section = *section;
                self.status.clear();
            }
        }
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
        let mem = read_trim("/proc/meminfo");
        let total = mem
            .lines()
            .find_map(|l| l.strip_prefix("MemTotal:"))
            .map(|v| v.trim().split_whitespace().next().unwrap_or("0").to_string())
            .unwrap_or_else(|| "0".into());
        let total_gb = total.parse::<f64>().unwrap_or(0.0) / 1024.0 / 1024.0;
        let disk = shell("df -h / | tail -n1 | awk '{print $2\" total, \"$3\" used, \"$4\" free\"}'");
        let cpu = shell("grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | sed 's/^ //'");
        card(ui, "Device information", |ui| {
            ui.label("Operating system: Infinity OS 1.5");
            ui.label(format!("Base system: {}", os_pretty_name()));
            ui.label(format!("Kernel: {}", read_trim("/proc/sys/kernel/osrelease")));
            ui.label(format!("Processor: {}", cpu.trim()));
            ui.label(format!("Memory: {:.1} GB", total_gb));
            ui.label(format!("Disk (/): {}", disk.trim()));
            ui.label(format!(
                "Session: Wayland (labwc) · XWayland for Windows apps"
            ));
        });
        card(ui, "Power", |ui| {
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
                            "Could not power off (infinity-power helper unavailable)".to_string();
                    }
                }
                if button(ui, "Task Manager") {
                    let _ = Command::new("infinity-task-manager").spawn();
                }
            });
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
                        if selected {
                            format!("● {name}")
                        } else {
                            name.to_string()
                        },
                        egui::FontId::proportional(11.0),
                        Color32::WHITE,
                    );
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
                            RichText::new(if selected {
                                format!("● {name}")
                            } else {
                                format!("○ {name}")
                            })
                            .color(Color32::BLACK)
                            .strong(),
                        )
                        .fill(*color)
                        .rounding(Rounding::same(8.0)),
                    );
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
            ui.add_space(6.0);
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
            ui.add_space(6.0);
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
                ui.add_space(10.0);
                if primary_button(ui, "Apply theme system-wide", true) {
                    self.apply_theme_system();
                }
                if button(ui, "Reset Infinity defaults") {
                    self.gtk_theme = "ZorinBlue-Dark".into();
                    self.icon_theme = "Zorin".into();
                    self.cursor_theme = "Adwaita".into();
                    self.theme_mode = "dark".into();
                    self.accent = "cyan".into();
                    self.taskbar_align = "center".into();
                    self.apply_theme_system();
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("Apply writes GTK 3/4 settings, GVfs settings, labwc window decorations and Infinity shell settings, then reloads labwc.")
                    .size(11.0)
                    .color(TEXT_DIM),
            );
        });
        card(ui, "Desktop icons and taskbar", |ui| {
            ui.label("The desktop uses a Windows 11 layout: centered or left taskbar, rounded windows, Start menu, quick settings, window buttons and desktop context menu.");
            ui.label("Drag desktop icons to reorder them. Right-click the desktop for New folder, New document, Open terminal, Select all, Change wallpaper and Take screenshot.");
        });
    }

    fn draw_network(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Network & internet", "Real NetworkManager status and Wi-Fi control");
        card(ui, "Wi-Fi", |ui| {
            ui.horizontal(|ui| {
                if primary_button(ui, "Turn Wi-Fi on", !self.busy) {
                    self.start_job("Enabling Wi-Fi...", || {
                        let out = cmd_output("rfkill", &["unblock", "wifi"]);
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
            monospace(ui, &self.net_text);
        });
        if self.busy {
            ui.label(RichText::new("Working...").color(ACCENT));
        }
        if !self.job_log.is_empty() && self.job_rx.is_none() {
            ui.label(RichText::new(&self.job_log).size(11.5).color(TEXT_DIM));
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
            monospace(ui, &self.devices_text);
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
            monospace(ui, &self.apps_text);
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
        if !self.job_log.is_empty() && self.job_rx.is_none() {
            ui.label(RichText::new(&self.job_log).color(TEXT_DIM).size(11.5));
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
        section_title(ui, "Mouse & touchpad", "Pointer size, scrolling and tap-to-click");
        card(ui, "Mouse and touchpad", |ui| {
            ui.horizontal(|ui| {
                ui.label("Pointer size");
                ui.add(egui::Slider::new(&mut self.cursor_size, 16..=64).suffix(" px"));
            });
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
                self.apply_keyboard();
                self.status = "Pointer settings applied".to_string();
            }
            ui.label(
                RichText::new("Settings are written to labwc (environment + rc.xml) and reloaded with labwc --reconfigure.")
                    .size(11.5)
                    .color(TEXT_DIM),
            );
        });
    }

    fn draw_privacy(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Privacy & security", "Device permissions and local data");
        card(ui, "Permissions", |ui| {
            let changed = ui.checkbox(&mut self.camera, "Allow applications to use the camera").changed()
                | ui.checkbox(&mut self.microphone, "Allow applications to use the microphone").changed()
                | ui.checkbox(&mut self.location, "Allow applications to use location").changed();
            if changed {
                self.save_config();
            }
            ui.label(
                RichText::new(format!("The policy is saved to /etc/infinity/privacy.conf and {}/.config/infinity-desktop/settings.conf.", home_dir().display()))
                    .size(11.5)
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
            ui.label(if self.firewall_on {
                "Firewall (ufw): active"
            } else {
                "Firewall (ufw): inactive"
            });
            if button(ui, "Open firewall settings") {
                self.section = Section::Firewall;
            }
        });
    }

    fn draw_firewall(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Firewall & updates", "UFW firewall and Ubuntu 26.04 LTS package updates");
        card(ui, "Firewall (UFW)", |ui| {
            ui.horizontal(|ui| {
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
            ui.add_space(6.0);
            monospace(ui, &self.firewall_text);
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
            if !self.job_log.is_empty() {
                ui.add_space(6.0);
                monospace(ui, &self.job_log);
            }
        });
    }

    fn draw_about(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "About Infinity OS", "A real Linux desktop built on Ubuntu 26.04 LTS");
        card(ui, "Infinity OS 1.0 Beta", |ui| {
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
            monospace(ui, &sources);
        });
    }
}

fn monospace(ui: &mut egui::Ui, text: &str) {
    egui::Frame::none()
        .fill(Color32::from_rgb(0x0B, 0x0E, 0x15))
        .rounding(Rounding::same(7.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(text).monospace().size(11.5).color(TEXT),
                )
                .wrap(),
            );
        });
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
    if let Some(pos) = rc.rfind("</openbox_config>") {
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
        ctx.request_repaint_after(Duration::from_millis(250));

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
                    .auto_shrink([false, false])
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
