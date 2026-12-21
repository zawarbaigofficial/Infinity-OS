//! infinity-desktop — the native Infinity OS desktop environment.
//!
//! A real Rust desktop (egui/eframe 0.29 on Wayland under labwc) with a modern
//! Windows 11 inspired look: bloom wallpaper, desktop shortcuts, centered
//! taskbar, Start menu, Wi-Fi panel (NetworkManager) and the integrated
//! **Infinity Terminal** with tabs and a real Linux shell.
#![allow(float_literal_f32_fallback)]

use infinity_desktop::icons::{self, IconKind, IconSet};
use infinity_desktop::network::{self, NetworkSnapshot, WifiNetwork};
use infinity_desktop::system::{self, DesktopPrefs};
use infinity_desktop::theme;
use infinity_desktop::windows::{WindowCmd, WindowList, WindowInfo};

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Stroke, TextureHandle, Vec2,
};

const TASKBAR_H: f32 = 56.0;

/// Log to stdout and to the serial console so QEMU/CI can see desktop state.
pub(crate) fn log(msg: &str) {
    let line = format!("infinity-desktop: {msg}");
    println!("{line}");
    if let Ok(mut tty) = fs::OpenOptions::new().append(true).open("/dev/ttyS0") {
        let _ = writeln!(tty, "{line}");
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppId {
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

struct AppEntry {
    id: AppId,
    name: &'static str,
    subtitle: &'static str,
    icon: IconKind,
}

const APPS: &[AppEntry] = &[
    AppEntry {
        id: AppId::ThisPc,
        name: "This PC",
        subtitle: "Infinity OS files and home folder",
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

const DESKTOP_APPS: &[AppId] = &[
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

const TASKBAR_APPS: &[AppId] = &[
    AppId::Files,
    AppId::Notepad,
    AppId::Brave,
    AppId::Terminal,
    AppId::Software,
    AppId::Settings,
    AppId::Monitor,
    AppId::Network,
];

fn app_slug(id: AppId) -> &'static str {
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

fn app_from_slug(slug: &str) -> Option<AppId> {
    DESKTOP_APPS.iter().copied().find(|id| app_slug(*id) == slug)
}

// Desktop icon order file lives in the desktop user's home folder.
fn icon_order_file() -> String {
    format!(
        "{}/.config/infinity-desktop/desktop_order.conf",
        system::home_dir()
    )
}

fn load_icon_order() -> Vec<AppId> {
    let mut order = Vec::new();
    if let Ok(text) = fs::read_to_string(icon_order_file()) {
        for line in text.lines() {
            if let Some(id) = app_from_slug(line.trim()) {
                if !order.contains(&id) {
                    order.push(id);
                }
            }
        }
    }
    for id in DESKTOP_APPS {
        if !order.contains(id) {
            order.push(*id);
        }
    }
    order
}

fn save_icon_order(order: &[AppId]) {
    let text: String = order
        .iter()
        .map(|id| format!("{}\n", app_slug(*id)))
        .collect();
    if let Some(parent) = std::path::Path::new(&icon_order_file()).parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(icon_order_file(), text);
}

fn app_entry(id: AppId) -> &'static AppEntry {
    APPS.iter().find(|app| app.id == id).unwrap_or(&APPS[0])
}

fn launch_external(id: AppId) -> bool {
    let cmd = match id {
        AppId::ThisPc | AppId::Files => {
            let mut c = Command::new("infinity-file-manager");
            c.arg(system::home_dir());
            c
        }
        AppId::Trash => {
            let mut c = Command::new("infinity-file-manager");
            let trash = format!("{}/.local/share/Trash", system::home_dir());
            if std::path::Path::new(&trash).is_dir() {
                c.arg(trash);
            } else {
                c.arg(system::home_dir());
            }
            c
        }
        AppId::Brave => Command::new("brave-browser"),
        AppId::Monitor => Command::new("infinity-task-manager"),
        AppId::Software => Command::new("gnome-software"),
        AppId::Notepad => Command::new("infinity-notepad"),
        AppId::Settings => Command::new("infinity-settings"),
        AppId::Installer => {
            let mut c = Command::new("infinity-terminal");
            c.env("INFINITY_TERMINAL_SHELL", "/usr/bin/infinity-install");
            c
        }
        AppId::Screenshot => Command::new("infinity-screenshot"),
        AppId::Terminal => Command::new("infinity-terminal"),
        AppId::Network => return false,
    };
    let name = app_entry(id).name;
    let mut cmd = cmd;
    match cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(_) => {
            log(&format!("launched {name}"));
            true
        }
        Err(err) => {
            log(&format!("launch failed for {name}: {err}"));
            false
        }
    }
}

/// Open Infinity Settings on a given page (for example "--personalization").
fn launch_settings_page(page: &str) -> bool {
    match Command::new("infinity-settings")
        .arg(page)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(_) => {
            log(&format!("launched Settings ({page})"));
            true
        }
        Err(err) => {
            log(&format!("launch failed for Settings: {err}"));
            false
        }
    }
}

/// Pixel size that gives a sharp texture for a logical icon rectangle.
fn icon_px(ctx: &egui::Context, rect: Rect) -> u32 {
    let px = rect.width().max(rect.height()) * ctx.pixels_per_point();
    (px.round() as u32).clamp(16, 512)
}

fn power_off() {
    log("power off requested");
    unsafe {
        libc::sync();
        libc::reboot(libc::RB_POWER_OFF);
    }
}

fn restart() {
    log("restart requested");
    unsafe {
        libc::sync();
        libc::reboot(libc::RB_AUTOBOOT);
    }
}

struct DesktopApp {
    launcher_open: bool,
    start_search: String,
    focus_search: bool,
    network_open: bool,
    quick_open: bool,
    net: NetworkSnapshot,
    net_rx: Option<Receiver<NetworkSnapshot>>,
    net_action_rx: Option<Receiver<Result<String, String>>>,
    net_last_scan: Option<Instant>,
    net_rescanned_at: Instant,
    net_selected: Option<String>,
    net_password: String,
    net_message: Option<String>,
    net_busy: bool,
    clock: String,
    date: String,
    battery: Option<u32>,
    battery_status: String,
    battery_detail: String,
    prefs: DesktopPrefs,
    selected_icon: Option<AppId>,
    select_all: bool,
    context_menu: Option<(Pos2, Option<AppId>)>,
    last_tick: u64,
    applied_scale: f32,
    toast: Option<(String, Instant)>,
    notify_log: Vec<(String, Instant)>,
    window_list: Option<WindowList>,
    windows: Vec<WindowInfo>,
    window_menu: Option<(Pos2, u64)>,
    icon_order: Vec<AppId>,
    drag_icon: Option<AppId>,
    icons: IconSet,
}

impl DesktopApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let prefs = system::load_prefs();
        let applied_scale = (prefs.ui_scale as f32 / 100.0).clamp(0.75, 2.0);
        cc.egui_ctx.set_zoom_factor(applied_scale);
        let (clock, date) = system::clock_strings(&prefs);
        let battery = system::battery_info().and_then(|b| b.percent);
        let battery_detail = system::battery_info()
            .map(|b| b.detail)
            .unwrap_or_else(|| "Running on AC power".to_string());
        let battery_status = system::battery_info()
            .map(|b| b.status)
            .unwrap_or_else(|| "AC".to_string());
        Self {
            window_list: WindowList::start(),
            windows: Vec::new(),
            window_menu: None,
            icon_order: load_icon_order(),
            drag_icon: None,
            icons: IconSet::new(),
            launcher_open: false,
            start_search: String::new(),
            focus_search: false,
            network_open: false,
            quick_open: false,
            net: NetworkSnapshot::default(),
            net_rx: Some(network::spawn_scan(true)),
            net_action_rx: None,
            net_last_scan: Some(Instant::now()),
            net_rescanned_at: Instant::now(),
            net_selected: None,
            net_password: String::new(),
            net_message: None,
            net_busy: false,
            clock,
            date,
            battery,
            battery_status,
            battery_detail,
            prefs,
            selected_icon: None,
            select_all: false,
            context_menu: None,
            last_tick: 0,
            applied_scale,
            toast: None,
            notify_log: Vec::new(),
        }
    }

    fn open_app(&mut self, _ctx: &egui::Context, id: AppId) {
        self.launcher_open = false;
        match id {
            AppId::Network => {
                self.launcher_open = false;
                self.quick_open = false;
                self.network_open = !self.network_open;
                if self.network_open {
                    self.start_scan(true);
                }
            }
            AppId::Screenshot => {
                self.screenshot_feedback();
            }
            other => {
                if launch_external(other) {
                    self.show_toast(&format!("Opening {}…", app_entry(other).name));
                } else {
                    self.show_toast(&format!("Could not open {}", app_entry(other).name));
                }
            }
        }
    }

    /// Start a background scan. `force` asks NetworkManager for a fresh radio
    /// scan; otherwise the cached list is read (fast, safe for periodic polls).
    fn start_scan(&mut self, force: bool) {
        if self.net_busy || self.net_rx.is_some() {
            return;
        }
        self.net_last_scan = Some(Instant::now());
        if force {
            self.net_rescanned_at = Instant::now();
            self.net_message = None;
        }
        self.net_rx = Some(network::spawn_scan(force));
    }

    fn poll_network(&mut self) {
        if let Some(rx) = &self.net_rx {
            if let Ok(snapshot) = rx.try_recv() {
                self.net = snapshot;
                self.net_rx = None;
            }
        }
        if let Some(rx) = &self.net_action_rx {
            if let Ok(result) = rx.try_recv() {
                self.net_action_rx = None;
                self.net_busy = false;
                match result {
                    Ok(msg) => {
                        self.show_toast(&msg);
                        self.net_message = Some(msg);
                        self.net_selected = None;
                        self.net_password.clear();
                    }
                    Err(err) => {
                        self.net_message = Some(err);
                    }
                }
                self.net_last_scan = None;
                // Force the next poll to refresh the radio list so a newly
                // enabled/connected Wi-Fi adapter shows networks immediately.
                self.net_rescanned_at = Instant::now() - Duration::from_secs(30);
            }
        }
        let interval = if self.network_open { 8 } else { 20 };
        if self.net_rx.is_none()
            && !self.net_busy
            && self
                .net_last_scan
                .map(|t| t.elapsed() > Duration::from_secs(interval))
                .unwrap_or(true)
        {
            let force = self.network_open
                && self.net_rescanned_at.elapsed() > Duration::from_secs(25);
            self.start_scan(force);
        }
    }

    fn show_toast(&mut self, msg: &str) {
        let entry = (msg.to_string(), Instant::now());
        self.toast = Some(entry.clone());
        self.notify_log.insert(0, entry);
        self.notify_log.truncate(6);
    }

    /// Enable Wi-Fi in the background (shared by the network and quick panels).
    fn begin_enable_wifi(&mut self) {
        if self.net_action_rx.is_some() {
            return;
        }
        self.net_busy = true;
        self.net_message = Some("Turning Wi-Fi on…".to_string());
        let (tx_res, rx_res) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx_res.send(network::enable_wifi());
        });
        self.net_action_rx = Some(rx_res);
    }

    fn paint_wallpaper(&mut self, ctx: &egui::Context, painter: &egui::Painter, rect: Rect) {
        fn bloom(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32, layers: u32) {
            for i in 0..layers {
                let t = i as f32 / layers as f32;
                let r = radius * (1.0 - t * 0.72);
                let alpha = ((t * 0.9 + 0.1) * color.a() as f32) as u8;
                painter.circle_filled(
                    center + Vec2::new(t * 26.0, -t * 20.0),
                    r,
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
                );
            }
        }
        // Real picture first: a custom image or one of the built-in presets
        // installed in /usr/share/backgrounds/infinity (or the user's home).
        let ppp = ctx.pixels_per_point();
        let w_px = (rect.width() * ppp).round().max(1.0) as u32;
        let h_px = (rect.height() * ppp).round().max(1.0) as u32;
        let image_path = match self.prefs.wallpaper.strip_prefix("image:") {
            Some(path) => Some(path.to_string()),
            None => {
                let preset = self.prefs.wallpaper.as_str();
                let user_file = format!(
                    "{}/.local/share/backgrounds/infinity/{preset}.png",
                    system::home_dir()
                );
                if std::path::Path::new(&user_file).is_file() {
                    Some(user_file)
                } else {
                    icons::wallpaper_file(preset)
                }
            }
        };
        if let Some(path) = image_path {
            if let Some(tex) = self.icons.wallpaper(ctx, &path, w_px, h_px) {
                painter.image(
                    tex.id(),
                    rect,
                    Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                return;
            }
        }
        // Fallback (no picture file): procedural gradient wallpaper.
        let id = match self.prefs.wallpaper.as_str() {
            "ocean" => "ocean",
            "sunset" => "sunset",
            "aurora" => "aurora",
            "lilac" => "lilac",
            "graphite" => "graphite",
            _ => "bloom",
        };
        let (bg, c1, c2, c3) = match id {
            "ocean" => (
                Color32::from_rgb(0x04, 0x12, 0x20),
                Color32::from_rgb(0x0B, 0x8F, 0xA6),
                Color32::from_rgb(0x1D, 0x5F, 0xD8),
                Color32::from_rgb(0x10, 0xB9, 0x8A),
            ),
            "sunset" => (
                Color32::from_rgb(0x16, 0x08, 0x14),
                Color32::from_rgb(0xF0, 0x6A, 0x3B),
                Color32::from_rgb(0xC0, 0x3A, 0x8E),
                Color32::from_rgb(0x5B, 0x2A, 0xA8),
            ),
            "aurora" => (
                Color32::from_rgb(0x04, 0x13, 0x12),
                Color32::from_rgb(0x1F, 0xC8, 0x8A),
                Color32::from_rgb(0x2B, 0x8A, 0xE0),
                Color32::from_rgb(0x7A, 0x4A, 0xE0),
            ),
            "lilac" => (
                Color32::from_rgb(0x0F, 0x0A, 0x20),
                Color32::from_rgb(0x8B, 0x5C, 0xF6),
                Color32::from_rgb(0xE0, 0x6A, 0xC8),
                Color32::from_rgb(0x4A, 0x5A, 0xE8),
            ),
            "graphite" => (
                Color32::from_rgb(0x0C, 0x0F, 0x14),
                Color32::from_rgb(0x3A, 0x44, 0x55),
                Color32::from_rgb(0x26, 0x30, 0x40),
                Color32::from_rgb(0x1B, 0x22, 0x2E),
            ),
            _ => (
                Color32::from_rgb(0x06, 0x09, 0x12),
                Color32::from_rgb(0x25, 0x63, 0xEB),
                Color32::from_rgb(0x7C, 0x3A, 0xED),
                Color32::from_rgb(0x0E, 0x74, 0x90),
            ),
        };
        painter.rect_filled(rect, Rounding::ZERO, bg);
        let w = rect.width();
        let h = rect.height();
        bloom(
            painter,
            Pos2::new(rect.left() + w * 0.66, rect.top() + h * 0.50),
            h * 0.56,
            c1,
            14,
        );
        bloom(
            painter,
            Pos2::new(rect.left() + w * 0.80, rect.top() + h * 0.72),
            h * 0.36,
            c2,
            10,
        );
        bloom(
            painter,
            Pos2::new(rect.left() + w * 0.20, rect.top() + h * 0.94),
            h * 0.42,
            c3,
            10,
        );
        bloom(
            painter,
            Pos2::new(rect.left() + w * 0.30, rect.top() + h * 0.20),
            h * 0.28,
            c1,
            8,
        );
        // Thin light ribbon accent.
        let p1 = Pos2::new(rect.left() + w * 0.42, rect.top() + h * 0.08);
        let p2 = Pos2::new(rect.left() + w * 0.92, rect.top() + h * 0.36);
        painter.line_segment([p1, p2], Stroke::new(1.0, Color32::from_white_alpha(10)));
        painter.line_segment(
            [p1 + Vec2::new(0.0, 14.0), p2 + Vec2::new(0.0, 14.0)],
            Stroke::new(1.0, Color32::from_white_alpha(8)),
        );
    }

    fn desktop_icon(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, app: &AppEntry, rect: Rect) {
        let resp = ui.interact(
            rect,
            egui::Id::new(("desktop-icon", app.name)),
            egui::Sense::click_and_drag(),
        );
        let hovered = resp.hovered();
        if resp.drag_started() {
            self.drag_icon = Some(app.id);
            self.context_menu = None;
            self.selected_icon = Some(app.id);
            self.select_all = false;
        }
        let selected = self.select_all || self.selected_icon == Some(app.id);
        let painter = ui.painter().clone();
        if hovered || selected {
            painter.rect_filled(rect, Rounding::same(8.0), Color32::from_white_alpha(22));
            painter.rect_stroke(
                rect,
                Rounding::same(8.0),
                Stroke::new(
                    1.0,
                    if selected {
                        self.prefs.accent
                    } else {
                        theme::BORDER
                    },
                ),
            );
        }
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + 32.0),
            Vec2::splat(54.0),
        );
        let tex = self
            .icons
            .texture(ui.ctx(), app.icon, icon_px(ui.ctx(), icon_rect));
        paint_icon(ui, icon_rect, tex.as_ref(), app.icon);
        paint_label_shadow(
            &painter,
            Pos2::new(rect.center().x, rect.bottom() - 15.0),
            app.name,
            FontId::proportional(11.5),
            Color32::from_rgb(0xF4, 0xF7, 0xFD),
        );
        if resp.clicked() {
            self.context_menu = None;
            self.selected_icon = Some(app.id);
            self.select_all = false;
            self.open_app(ctx, app.id);
        }
        if resp.secondary_clicked() {
            let pos = ui.ctx().input(|i| i.pointer.interact_pos()).unwrap_or(rect.center());
            self.context_menu = Some((pos, Some(app.id)));
            self.network_open = false;
            self.launcher_open = false;
            self.selected_icon = Some(app.id);
            self.select_all = false;
        }
        if hovered {
            resp.on_hover_text(app.subtitle);
        }
    }

    fn draw_desktop_icons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, screen: Rect) {
        let mut y = 22.0;
        let order = self.icon_order.clone();
        let dragging = self.drag_icon;
        for id in &order {
            let app = app_entry(*id);
            let rect = Rect::from_min_size(
                Pos2::new(screen.left() + 14.0, screen.top() + y),
                Vec2::new(96.0, 96.0),
            );
            // Hide the source icon while it is dragged; a floating copy
            // follows the pointer below.
            if dragging != Some(*id) {
                self.desktop_icon(ui, ctx, app, rect);
            }
            y += 102.0;
        }

        // Drag-and-drop reorder: drag a desktop icon onto another slot.
        if let Some(drag_id) = self.drag_icon {
            let pointer = ctx.input(|i| i.pointer.latest_pos());
            if let Some(p) = pointer {
                let app = app_entry(drag_id);
                let ghost = Rect::from_center_size(p, Vec2::new(96.0, 96.0));
                ui.painter().rect_filled(
                    ghost,
                    Rounding::same(10.0),
                    Color32::from_black_alpha(120),
                );
                let ghost_icon =
                    Rect::from_center_size(Pos2::new(p.x, p.y - 8.0), Vec2::splat(54.0));
                let tex = self.icons.texture(ctx, app.icon, icon_px(ctx, ghost_icon));
                paint_icon(ui, ghost_icon, tex.as_ref(), app.icon);
                let painter = ui.painter().clone();
                paint_label_shadow(
                    &painter,
                    Pos2::new(p.x, p.y + 34.0),
                    app.name,
                    FontId::proportional(11.5),
                    Color32::WHITE,
                );
            }
            if ctx.input(|i| i.pointer.any_released()) {
                if let Some(p) = pointer {
                    let slot = ((p.y - screen.top() - 65.0) / 102.0).round() as i32;
                    let slot = slot.clamp(0, order.len() as i32 - 1) as usize;
                    if let Some(from) = self.icon_order.iter().position(|id| *id == drag_id) {
                        if from != slot {
                            let item = self.icon_order.remove(from);
                            self.icon_order.insert(slot, item);
                            save_icon_order(&self.icon_order);
                            self.show_toast(&format!(
                                "Moved {} on the desktop",
                                app_entry(drag_id).name
                            ));
                        }
                    }
                }
                self.drag_icon = None;
            }
        }
    }

    fn draw_taskbar(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context, screen: Rect) {
        let bar = Rect::from_min_size(
            Pos2::new(screen.left(), screen.bottom() - TASKBAR_H),
            Vec2::new(screen.width(), TASKBAR_H),
        );
        let p = ui.painter().clone();
        // Glass taskbar: a translucent dark fill lets the wallpaper glow through.
        p.rect_filled(bar, Rounding::ZERO, Color32::from_rgba_unmultiplied(10, 13, 22, 212));
        p.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(bar.width(), 16.0)),
            Rounding::ZERO,
            Color32::from_white_alpha(7),
        );
        p.hline(bar.x_range(), bar.top(), Stroke::new(1.0, Color32::from_white_alpha(24)));

        let center_y = bar.center().y;
        let anchor_x = if self.prefs.taskbar_align == "left" {
            bar.left() + 38.0
        } else {
            bar.center().x - 250.0
        };
        let start_rect = Rect::from_center_size(Pos2::new(anchor_x, center_y), Vec2::splat(40.0));
        let search_rect = Rect::from_min_size(
            Pos2::new(start_rect.right() + 6.0, center_y - 17.0),
            Vec2::new(214.0, 34.0),
        );
        let apps_left = search_rect.right() + 14.0;

        // Start button: four modern panes in cyan / purple gradient tones.
        let start_resp = ui.interact(start_rect, egui::Id::new("tb-start"), egui::Sense::click());
        if start_resp.hovered() || self.launcher_open {
            p.rect_filled(start_rect, Rounding::same(8.0), theme::ELEVATED);
        }
        let s = start_rect.center();
        let sq = 6.0;
        let gap = 2.0;
        let panes = [
            (Vec2::new(-(sq + gap), -(sq + gap)), Color32::from_rgb(0x63, 0xE2, 0xFF)),
            (Vec2::new(gap, -(sq + gap)), Color32::from_rgb(0x7D, 0xC8, 0xFF)),
            (Vec2::new(-(sq + gap), gap), Color32::from_rgb(0x7A, 0x9C, 0xFF)),
            (Vec2::new(gap, gap), Color32::from_rgb(0xB4, 0x7E, 0xFF)),
        ];
        for (off, color) in panes {
            let r = Rect::from_min_size(s + off, Vec2::splat(sq));
            p.rect_filled(r, Rounding::same(1.5), color);
        }
        if start_resp.clicked() {
            self.launcher_open = !self.launcher_open;
            self.network_open = false;
            self.quick_open = false;
            if self.launcher_open {
                self.focus_search = true;
            }
        }

        // Search pill.
        let search_resp = ui.interact(search_rect, egui::Id::new("tb-search"), egui::Sense::click());
        let search_fill = if search_resp.hovered() {
            theme::HOVER
        } else {
            Color32::from_rgb(0x18, 0x1C, 0x28)
        };
        p.rect_filled(search_rect, Rounding::same(17.0), search_fill);
        p.rect_stroke(search_rect, Rounding::same(17.0), Stroke::new(1.0, theme::BORDER));
        let mag = Pos2::new(search_rect.left() + 16.0, search_rect.center().y);
        p.circle_stroke(mag, 4.5, Stroke::new(1.4, theme::TEXT_DIM));
        p.line_segment(
            [mag + Vec2::new(3.4, 3.4), mag + Vec2::new(7.0, 7.0)],
            Stroke::new(1.4, theme::TEXT_DIM),
        );
        p.text(
            Pos2::new(search_rect.left() + 32.0, search_rect.center().y),
            Align2::LEFT_CENTER,
            "Search",
            FontId::proportional(12.5),
            theme::TEXT_DIM,
        );
        if search_resp.clicked() {
            self.launcher_open = !self.launcher_open;
            self.network_open = false;
            self.quick_open = false;
            self.focus_search = self.launcher_open;
        }

        // Pinned / running apps.
        let mut x = apps_left;
        for id in TASKBAR_APPS {
            let app = app_entry(*id);
            let r = Rect::from_center_size(Pos2::new(x + 20.0, center_y), Vec2::splat(40.0));
            x += 46.0;
            let resp = ui.interact(r, egui::Id::new(("tb-app", app.name)), egui::Sense::click());
            let running = self.windows.iter().any(|w| app_window_matches(*id, w));
            if resp.hovered() || resp.is_pointer_button_down_on() {
                p.rect_filled(r, Rounding::same(8.0), theme::ELEVATED);
            }
            let tile = Rect::from_center_size(r.center(), Vec2::splat(30.0));
            let tex = self.icons.texture(ui.ctx(), app.icon, icon_px(ui.ctx(), tile));
            paint_icon(ui, tile, tex.as_ref(), app.icon);
            if running {
                p.rect_filled(
                    Rect::from_center_size(
                        Pos2::new(r.center().x, r.bottom() - 1.0),
                        Vec2::new(14.0, 3.0),
                    ),
                    Rounding::same(1.5),
                    self.prefs.accent,
                );
            }
            if resp.clicked() {
                if *id == AppId::Network {
                    self.network_open = !self.network_open;
                    self.launcher_open = false;
                    if self.network_open {
                        self.start_scan(true);
                    }
                } else if launch_external(*id) {
                    self.show_toast(&format!("Opening {}…", app.name));
                } else {
                    self.show_toast(&format!("Could not open {}", app.name));
                }
            }
            if resp.hovered() {
                resp.on_hover_text(app.name);
            }
        }

        // Open windows (wlr-foreign-toplevel-management): real taskbar buttons
        // with focus, minimize, maximize and close.
        let wins = self.windows.clone();
        if !wins.is_empty() {
            let mut wx = bar.left() + 10.0;
            let limit = start_rect.left() - 14.0;
            let avail = (limit - wx).max(0.0);
            if avail > 80.0 {
                let count = wins.len().min(14) as f32;
                let bw = (avail / count).clamp(76.0, 180.0);
                for w in wins.iter().take(14) {
                    if wx + bw > limit {
                        break;
                    }
                    let r = Rect::from_min_size(
                        Pos2::new(wx, center_y - 20.0),
                        Vec2::new(bw - 4.0, 40.0),
                    );
                    let id = egui::Id::new(("tb-win", w.id));
                    let resp = ui.interact(r, id, egui::Sense::click());
                    if w.activated {
                        p.rect_filled(r, Rounding::same(8.0), theme::ELEVATED);
                        p.rect_stroke(r, Rounding::same(8.0), Stroke::new(1.0, theme::BORDER_STRONG));
                    } else if resp.hovered() {
                        p.rect_filled(r, Rounding::same(8.0), theme::HOVER);
                    }
                    if w.activated {
                        p.rect_filled(
                            Rect::from_center_size(
                                Pos2::new(r.center().x, r.bottom() - 1.0),
                                Vec2::new(18.0, 3.0),
                            ),
                            Rounding::same(1.5),
                            self.prefs.accent,
                        );
                    }
                    let title = if w.title.chars().count() > 3 {
                        w.title.clone()
                    } else {
                        w.app_id.clone()
                    };
                    let max_chars = (((r.width() - 36.0) / 6.5).floor() as usize).max(4);
                    let shown: String = if title.chars().count() > max_chars {
                        let mut t: String = title.chars().take(max_chars.saturating_sub(1)).collect();
                        t.push('…');
                        t
                    } else {
                        title
                    };
                    // Real app icon for the window (never a blank or letter tile).
                    let icon_rect = Rect::from_center_size(
                        Pos2::new(r.left() + 17.0, r.center().y),
                        Vec2::splat(20.0),
                    );
                    let px = icon_px(ui.ctx(), icon_rect);
                    let tex = match app_id_for_window(w) {
                        Some(aid) => self.icons.texture(ui.ctx(), app_entry(aid).icon, px),
                        None => self
                            .icons
                            .texture_for_window(ui.ctx(), &w.app_id, &w.title, px),
                    };
                    paint_icon(ui, icon_rect, tex.as_ref(), IconKind::Generic);
                    p.text(
                        Pos2::new(r.left() + 30.0, r.center().y),
                        Align2::LEFT_CENTER,
                        &shown,
                        FontId::proportional(11.5),
                        if w.minimized { theme::TEXT_DIM } else { theme::TEXT },
                    );
                    if resp.clicked() {
                        if let Some(list) = &self.window_list {
                            list.send(w.id, WindowCmd::Activate);
                        }
                    }
                    if resp.middle_clicked() {
                        if let Some(list) = &self.window_list {
                            list.send(w.id, WindowCmd::Close);
                        }
                    }
                    if resp.secondary_clicked() {
                        let pos = ui
                            .ctx()
                            .input(|i| i.pointer.interact_pos())
                            .unwrap_or_else(|| Pos2::new(r.left(), r.top()));
                        self.window_menu = Some((pos, w.id));
                        self.context_menu = None;
                        self.launcher_open = false;
                        self.quick_open = false;
                        self.network_open = false;
                    }
                    if resp.hovered() {
                        resp.on_hover_text(format!("{}  ({})", w.title, w.app_id));
                    }
                    wx += bw;
                }
            }
        }

        // System tray on the right.
        let mut right = bar.right() - 14.0;
        // Clock and date.
        let clock_rect = Rect::from_min_size(
            Pos2::new(right - 96.0, bar.top() + 9.0),
            Vec2::new(96.0, 38.0),
        );
        let clock_resp = ui.interact(clock_rect, egui::Id::new("tb-clock"), egui::Sense::click());
        if clock_resp.hovered() || self.quick_open {
            p.rect_filled(clock_rect, Rounding::same(6.0), theme::ELEVATED);
        }
        p.text(
            Pos2::new(clock_rect.right(), clock_rect.top() + 9.0),
            Align2::RIGHT_CENTER,
            &self.clock,
            FontId::proportional(13.0),
            theme::TEXT,
        );
        p.text(
            Pos2::new(clock_rect.right(), clock_rect.top() + 26.0),
            Align2::RIGHT_CENTER,
            &self.date,
            FontId::proportional(11.0),
            theme::TEXT_DIM,
        );
        if clock_resp.clicked() {
            self.quick_open = !self.quick_open;
            self.launcher_open = false;
            self.network_open = false;
        }
        right = clock_rect.left() - 10.0;

        // Battery / AC.
        let battery_text = match self.battery {
            Some(pct) => format!("{pct}%"),
            None => "AC".to_string(),
        };
        let battery_rect = Rect::from_min_size(
            Pos2::new(right - 68.0, center_y - 16.0),
            Vec2::new(68.0, 32.0),
        );
        let battery_resp = ui.interact(
            battery_rect,
            egui::Id::new("tb-battery"),
            egui::Sense::click(),
        );
        let bx = battery_rect.left() + 15.0;
        p.rect_stroke(
            Rect::from_center_size(Pos2::new(bx, center_y), Vec2::new(20.0, 11.0)),
            Rounding::same(2.5),
            Stroke::new(1.2, theme::TEXT_DIM),
        );
        p.rect_filled(
            Rect::from_center_size(Pos2::new(bx + 12.0, center_y), Vec2::new(2.0, 5.0)),
            Rounding::same(1.0),
            theme::TEXT_DIM,
        );
        let fill_w = 12.0 * (self.battery.unwrap_or(100).min(100) as f32 / 100.0).max(0.15);
        let battery_color = if self.battery.map(|p| p <= 20).unwrap_or(false) {
            Color32::from_rgb(0xF8, 0x71, 0x71)
        } else if self.battery_status.eq_ignore_ascii_case("Charging") {
            self.prefs.accent
        } else {
            Color32::from_rgb(0x86, 0xEF, 0xAC)
        };
        p.rect_filled(
            Rect::from_min_size(Pos2::new(bx - 8.0, center_y - 3.5), Vec2::new(fill_w, 7.0)),
            Rounding::same(1.5),
            battery_color,
        );
        p.text(
            Pos2::new(battery_rect.left() + 34.0, center_y),
            Align2::LEFT_CENTER,
            battery_text,
            FontId::proportional(11.5),
            theme::TEXT,
        );
        if battery_resp.clicked() {
            self.quick_open = !self.quick_open;
            self.launcher_open = false;
            self.network_open = false;
        }
        if battery_resp.hovered() {
            battery_resp.on_hover_text(&self.battery_detail);
        }
        right = battery_rect.left() - 6.0;

        // Volume glyph.
        let vol_rect = Rect::from_center_size(Pos2::new(right - 16.0, center_y), Vec2::splat(32.0));
        let vol_resp = ui.interact(vol_rect, egui::Id::new("tb-volume"), egui::Sense::click());
        if vol_resp.hovered() || self.quick_open {
            p.rect_filled(vol_rect, Rounding::same(6.0), theme::ELEVATED);
        }
        let vc = vol_rect.center();
        p.line_segment([vc + Vec2::new(-9.0, -2.0), vc + Vec2::new(-5.0, -2.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-5.0, -2.0), vc + Vec2::new(-1.0, -6.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-1.0, -6.0), vc + Vec2::new(-1.0, 6.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-1.0, 6.0), vc + Vec2::new(-5.0, 2.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-5.0, 2.0), vc + Vec2::new(-9.0, 2.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-9.0, 2.0), vc + Vec2::new(-9.0, -2.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.circle_stroke(vc + Vec2::new(1.0, 0.0), 6.0, Stroke::new(1.2, theme::TEXT_DIM));
        if vol_resp.clicked() {
            self.quick_open = !self.quick_open;
            self.launcher_open = false;
            self.network_open = false;
        }
        right = vol_rect.left() - 4.0;

        // Wi-Fi button + connected SSID.
        let wifi_label = self
            .net
            .connected_ssid
            .as_deref()
            .map(|s| s.chars().take(16).collect::<String>());
        let wifi_w = 40.0 + wifi_label.as_ref().map(|s| s.len() as f32 * 6.6 + 8.0).unwrap_or(0.0);
        let wifi_rect = Rect::from_min_size(
            Pos2::new(right - wifi_w, center_y - 17.0),
            Vec2::new(wifi_w, 34.0),
        );
        let wifi_resp = ui.interact(wifi_rect, egui::Id::new("tb-wifi"), egui::Sense::click());
        if wifi_resp.hovered() || self.network_open {
            p.rect_filled(wifi_rect, Rounding::same(6.0), theme::ELEVATED);
        }
        draw_wifi_glyph(
            &p,
            Pos2::new(wifi_rect.left() + 18.0, wifi_rect.center().y + 2.0),
            if self.net.connected_ssid.is_some() || self.net.connected_wired.is_some() {
                self.prefs.accent
            } else {
                theme::TEXT_DIM
            },
        );
        if let Some(label) = &wifi_label {
            p.text(
                Pos2::new(wifi_rect.left() + 34.0, wifi_rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(11.5),
                theme::TEXT,
            );
        }
        if wifi_resp.clicked() {
            self.network_open = !self.network_open;
            self.launcher_open = false;
            self.quick_open = false;
            if self.network_open {
                self.start_scan(true);
            }
        }
        if wifi_resp.hovered() {
            wifi_resp.on_hover_text("Network & Wi-Fi");
        }
    }

    fn draw_start_menu(&mut self, ctx: &egui::Context, screen: Rect) {
        if !self.launcher_open {
            return;
        }
        let width = 536.0;
        let height = 486.0;
        let pos = Pos2::new(
            (screen.center().x - width / 2.0).clamp(20.0, screen.right() - width - 20.0),
            screen.bottom() - TASKBAR_H - 12.0 - height,
        );
        let menu_rect = Rect::from_min_size(pos, Vec2::new(width, height));

        let mut launch: Option<AppId> = None;
        let mut do_power_off = false;
        let mut do_restart = false;
        let query = self.start_search.to_lowercase();
        let mut search = self.start_search.clone();
        let focus = self.focus_search;
        self.focus_search = false;
        let start_px = (40.0 * ctx.pixels_per_point()).round().max(16.0) as u32;
        let start_icons: Vec<(AppId, Option<TextureHandle>)> = APPS
            .iter()
            .map(|app| (app.id, self.icons.texture(ctx, app.icon, start_px)))
            .collect();

        egui::Area::new(egui::Id::new("start-menu"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(18, 22, 34, 246))
                    .rounding(Rounding::same(12.0))
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .shadow(theme::popup_shadow())
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.set_width(width - 32.0);
                        let search_resp = ui.add(
                            egui::TextEdit::singleline(&mut search)
                                .hint_text("Search apps and files")
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(12.0, 8.0)),
                        );
                        if focus {
                            search_resp.request_focus();
                        }
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Pinned")
                                .color(theme::TEXT_DIM)
                                .size(11.0)
                                .strong(),
                        );
                        ui.add_space(2.0);

                        let list_h = height - 32.0 - 40.0 - 24.0 - 56.0;
                        egui::ScrollArea::vertical()
                            .max_height(list_h.max(120.0))
                            .show(ui, |ui| {
                                // Pinned app grid (Windows 11 style): large,
                                // sharp app icons with the app name below.
                                egui::Grid::new("start-pinned-grid")
                                    .num_columns(4)
                                    .spacing([6.0, 6.0])
                                    .show(ui, |ui| {
                                        let mut col = 0;
                                        for app in APPS {
                                            if !query.is_empty()
                                                && !app.name.to_lowercase().contains(&query)
                                                && !app.subtitle.to_lowercase().contains(&query)
                                            {
                                                continue;
                                            }
                                            let (tile, resp) = ui.allocate_exact_size(
                                                Vec2::new(108.0, 96.0),
                                                egui::Sense::click(),
                                            );
                                            if resp.hovered() {
                                                ui.painter().rect_filled(
                                                    tile,
                                                    Rounding::same(9.0),
                                                    theme::ELEVATED,
                                                );
                                                ui.painter().rect_stroke(
                                                    tile,
                                                    Rounding::same(9.0),
                                                    Stroke::new(1.0, theme::BORDER_STRONG),
                                                );
                                            }
                                            let icon_rect = Rect::from_center_size(
                                                Pos2::new(tile.center().x, tile.top() + 35.0),
                                                Vec2::splat(44.0),
                                            );
                                            let tex = start_icons
                                                .iter()
                                                .find(|(id, _)| *id == app.id)
                                                .and_then(|(_, t)| t.as_ref());
                                            paint_icon(ui, icon_rect, tex, app.icon);
                                            ui.painter().text(
                                                Pos2::new(tile.center().x, tile.bottom() - 15.0),
                                                Align2::CENTER_CENTER,
                                                app.name,
                                                FontId::proportional(11.5),
                                                theme::TEXT,
                                            );
                                            if resp.clicked() {
                                                launch = Some(app.id);
                                            }
                                            if resp.hovered() {
                                                resp.on_hover_text(app.subtitle);
                                            }
                                            col += 1;
                                            if col == 4 {
                                                col = 0;
                                                ui.end_row();
                                            }
                                        }
                                        if col != 0 {
                                            ui.end_row();
                                        }
                                    });
                            });

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("⏻  Power off").size(12.5))
                                        .fill(theme::ELEVATED),
                                )
                                .clicked()
                            {
                                do_power_off = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("↻  Restart").size(12.5))
                                        .fill(theme::ELEVATED),
                                )
                                .clicked()
                            {
                                do_restart = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new("∞ Infinity OS").color(theme::TEXT_DIM).size(11.0));
                            });
                        });
                    });
            });

        self.start_search = search;
        if let Some(id) = launch {
            self.open_app(ctx, id);
        }
        if do_power_off {
            power_off();
        }
        if do_restart {
            restart();
        }
        // Make sure the popover reacts to typing immediately.
        if self.launcher_open {
            ctx.request_repaint();
        }
        let _ = menu_rect;
    }

    fn draw_quick_panel(&mut self, ctx: &egui::Context, screen: Rect) {
        if !self.quick_open {
            return;
        }
        let width = 344.0;
        let height = 448.0;
        let pos = Pos2::new(
            (screen.right() - width - 14.0).max(12.0),
            screen.bottom() - TASKBAR_H - 12.0 - height,
        );
        let snapshot = self.net.clone();
        let battery_detail = self.battery_detail.clone();
        let battery_text = match self.battery {
            Some(p) => format!("{p}% · {}", self.battery_status),
            None => "AC power".to_string(),
        };
        let clock = self.clock.clone();
        let date = self.date.clone();
        let accent = self.prefs.accent;
        let display = format!("{} × {}", screen.width().round(), screen.height().round());
        let notes: Vec<String> = self
            .notify_log
            .iter()
            .take(4)
            .map(|(m, _)| m.clone())
            .collect();
        let message = self.net_message.clone();
        let busy = self.net_busy;

        let mut close = false;
        let mut open_network = false;
        let mut enable_wifi = false;
        let mut open_settings = false;
        let mut open_task_manager = false;
        let mut take_screenshot = false;
        let mut do_power_off = false;
        let mut do_restart = false;

        egui::Area::new(egui::Id::new("quick-panel"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(18, 22, 34, 246))
                    .rounding(Rounding::same(12.0))
                    .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                    .shadow(theme::popup_shadow())
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.set_width(width - 32.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Quick settings").size(15.0).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("✕").clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(6.0);

                        // Wi-Fi and network summary tile.
                        let wifi_status = if let Some(ssid) = &snapshot.connected_ssid {
                            format!("Connected to {ssid}")
                        } else if let Some(wired) = &snapshot.connected_wired {
                            format!("Ethernet: {wired}")
                        } else if !snapshot.available {
                            "NetworkManager is starting…".to_string()
                        } else if !snapshot.has_wifi {
                            "No Wi-Fi adapter found".to_string()
                        } else if !snapshot.wifi_enabled {
                            "Wi-Fi is turned off".to_string()
                        } else {
                            "Not connected".to_string()
                        };
                        if ui
                            .add_sized(
                                [ui.available_width(), 46.0],
                                egui::Button::new(
                                    RichText::new(format!("  Wi-Fi  ·  {wifi_status}")).size(12.5),
                                )
                                .fill(theme::ELEVATED)
                                .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            open_network = true;
                        }
                        if snapshot.available && snapshot.has_wifi && !snapshot.wifi_enabled {
                            if ui
                                .add_enabled(
                                    !busy,
                                    egui::Button::new(RichText::new("Turn Wi-Fi on").strong())
                                        .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                enable_wifi = true;
                            }
                        }
                        if let Some(msg) = &message {
                            ui.label(RichText::new(msg).size(11.5).color(theme::TEXT_DIM));
                        }
                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Power").size(11.0).color(theme::TEXT_DIM).strong());
                                ui.label(RichText::new(&battery_text).size(13.0));
                                ui.label(RichText::new(&battery_detail).size(11.0).color(theme::TEXT_DIM));
                            });
                        });
                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Display").size(11.0).color(theme::TEXT_DIM).strong());
                                ui.label(RichText::new(&display).size(13.0));
                            });
                            ui.add_space(20.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Date & time").size(11.0).color(theme::TEXT_DIM).strong());
                                ui.label(RichText::new(format!("{clock} · {date}")).size(13.0));
                            });
                        });
                        ui.add_space(8.0);
                        ui.separator();

                        ui.label(RichText::new("Notifications").size(11.0).color(theme::TEXT_DIM).strong());
                        if notes.is_empty() {
                            ui.label(
                                RichText::new("No new notifications")
                                    .size(11.5)
                                    .color(theme::TEXT_DIM),
                            );
                        } else {
                            for note in &notes {
                                ui.label(RichText::new(format!("•  {note}")).size(11.5));
                            }
                        }
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);

                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Network & Wi-Fi").clicked() {
                                open_network = true;
                            }
                            if ui.button("All settings").clicked() {
                                open_settings = true;
                            }
                            if ui.button("Task Manager").clicked() {
                                open_task_manager = true;
                            }
                            if ui.button("Screenshot").clicked() {
                                take_screenshot = true;
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("⏻  Power off").size(12.0))
                                        .fill(theme::ELEVATED),
                                )
                                .clicked()
                            {
                                do_power_off = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("↻  Restart").size(12.0))
                                        .fill(theme::ELEVATED),
                                )
                                .clicked()
                            {
                                do_restart = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new("Infinity OS").color(accent).size(11.0));
                            });
                        });
                    });
            });

        if close {
            self.quick_open = false;
        }
        if open_network {
            self.quick_open = false;
            self.network_open = true;
            self.start_scan(true);
        }
        if enable_wifi {
            self.begin_enable_wifi();
        }
        if open_settings {
            self.quick_open = false;
            launch_external(AppId::Settings);
        }
        if open_task_manager {
            self.quick_open = false;
            launch_external(AppId::Monitor);
        }
        if take_screenshot {
            self.quick_open = false;
            self.screenshot_feedback();
        }
        if do_power_off {
            power_off();
        }
        if do_restart {
            restart();
        }
    }

    fn draw_network_panel(&mut self, ctx: &egui::Context, screen: Rect) {
        if !self.network_open {
            return;
        }
        self.quick_open = false;
        let width = 356.0;
        let height = 438.0;
        let pos = Pos2::new(
            (screen.right() - width - 14.0).max(12.0),
            screen.bottom() - TASKBAR_H - 12.0 - height,
        );

        let mut refresh = false;
        let mut enable_wifi = false;
        let mut select: Option<WifiNetwork> = None;
        let mut connect: Option<(String, Option<String>)> = None;
        let mut disconnect: Option<String> = None;
        let mut password = self.net_password.clone();
        let mut close = false;
        let snapshot = self.net.clone();
        let selected_ssid = self.net_selected.clone();
        let message = self.net_message.clone();
        let busy = self.net_busy;

        egui::Area::new(egui::Id::new("network-panel"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(18, 22, 34, 246))
                    .rounding(Rounding::same(12.0))
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .shadow(theme::popup_shadow())
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.set_width(width - 32.0);
                        ui.horizontal(|ui| {
                            draw_wifi_glyph_static(ui, 20.0, self.prefs.accent);
                            ui.label(RichText::new("Network & Wi-Fi").size(15.0).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("✕").clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(4.0);

                        let status = if let Some(ssid) = &snapshot.connected_ssid {
                            format!("Connected to {ssid}")
                        } else if let Some(wired) = &snapshot.connected_wired {
                            format!("Ethernet connected: {wired}")
                        } else if snapshot.available {
                            if snapshot.wifi_enabled {
                                "Not connected to Wi-Fi".to_string()
                            } else {
                                "Wi-Fi is turned off".to_string()
                            }
                        } else {
                            "NetworkManager is starting…".to_string()
                        };
                        let connected = snapshot.connected_ssid.is_some()
                            || snapshot.connected_wired.is_some();
                        ui.label(
                            RichText::new(status).color(if connected {
                                self.prefs.accent
                            } else {
                                theme::TEXT_DIM
                            }),
                        );
                        if let Some(err) = &snapshot.error {
                            if snapshot.networks.is_empty() && !snapshot.available {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(err)
                                        .color(theme::TEXT_DIM)
                                        .size(11.0),
                                );
                            }
                        }
                        if snapshot.available && !snapshot.has_wifi {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("No Wi-Fi adapter was detected. Check the adapter and restart.")
                                    .color(theme::TEXT_DIM)
                                    .size(11.0),
                            );
                        }
                        if snapshot.available && snapshot.has_wifi && !snapshot.wifi_enabled {
                            ui.add_space(4.0);
                            if ui
                                .add_enabled(
                                    !busy,
                                    egui::Button::new(RichText::new("Turn Wi-Fi on").strong())
                                        .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                enable_wifi = true;
                            }
                        }
                        ui.add_space(6.0);

                        let mut disconnect_device: Option<String> = None;
                        if snapshot.connected_ssid.is_some() {
                            ui.horizontal(|ui| {
                                if let Some(device) = &snapshot.connected_device {
                                    if ui.button("Disconnect").clicked() {
                                        disconnect_device = Some(device.clone());
                                    }
                                }
                                if ui.button("Refresh").clicked() {
                                    refresh = true;
                                }
                            });
                            disconnect = disconnect_device;
                        } else {
                            ui.horizontal(|ui| {
                                if ui.button("Refresh networks").clicked() {
                                    refresh = true;
                                }
                            });
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(4.0);

                        ui.label(
                            RichText::new("Available networks")
                                .size(11.0)
                                .color(theme::TEXT_DIM)
                                .strong(),
                        );
                        ui.add_space(2.0);
                        egui::ScrollArea::vertical()
                            .max_height(210.0)
                            .show(ui, |ui| {
                                if snapshot.networks.is_empty() {
                                    ui.add_space(12.0);
                                    let empty = if !snapshot.available {
                                        "NetworkManager is starting…"
                                    } else if !snapshot.has_wifi {
                                        "No Wi-Fi hardware found. Ethernet works automatically."
                                    } else if !snapshot.wifi_enabled {
                                        "Wi-Fi is turned off. Use Turn Wi-Fi on above."
                                    } else {
                                        "No Wi-Fi networks found. Move closer and click Refresh."
                                    };
                                    ui.label(
                                        RichText::new(empty)
                                            .color(theme::TEXT_DIM)
                                            .size(12.0),
                                    );
                                }
                                for net in &snapshot.networks {
                                    let row = Rect::from_min_size(
                                        Pos2::new(ui.cursor().min.x, ui.cursor().min.y),
                                        Vec2::new(ui.available_width(), 38.0),
                                    );
                                    let resp = ui.interact(
                                        row,
                                        egui::Id::new(("wifi-row", net.ssid.as_str())),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            row,
                                            Rounding::same(6.0),
                                            theme::ELEVATED,
                                        );
                                    }
                                    if selected_ssid.as_deref() == Some(net.ssid.as_str()) {
                                        ui.painter().rect_stroke(
                                            row,
                                            Rounding::same(6.0),
                                            Stroke::new(1.0, theme::ACCENT_CYAN),
                                        );
                                    }
                                    draw_wifi_bars(
                                        ui.painter(),
                                        Pos2::new(row.left() + 14.0, row.center().y + 6.0),
                                        net.signal,
                                    );
                                    let label = if snapshot.connected_ssid.as_deref()
                                        == Some(net.ssid.as_str())
                                    {
                                        format!("{}  (connected)", net.ssid)
                                    } else {
                                        net.ssid.clone()
                                    };
                                    ui.painter().text(
                                        Pos2::new(row.left() + 36.0, row.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        FontId::proportional(12.5),
                                        theme::TEXT,
                                    );
                                    if net.secured() {
                                        ui.painter().text(
                                            Pos2::new(row.right() - 12.0, row.center().y),
                                            Align2::RIGHT_CENTER,
                                            "🔒",
                                            FontId::proportional(11.0),
                                            theme::TEXT_DIM,
                                        );
                                    }
                                    if resp.clicked() {
                                        select = Some(net.clone());
                                    }
                                    ui.allocate_space(Vec2::new(row.width(), 38.0));
                                }
                            });

                        if let Some(ssid) = &selected_ssid {
                            ui.add_space(6.0);
                            let selected_net = snapshot.networks.iter().find(|n| &n.ssid == ssid);
                            let already_connected =
                                snapshot.connected_ssid.as_deref() == Some(ssid.as_str());
                            if already_connected {
                                ui.label(
                                    RichText::new(format!("Connected to {ssid}"))
                                        .color(theme::ACCENT_CYAN)
                                        .size(12.0),
                                );
                            } else if let Some(net) = selected_net {
                                if net.secured() {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut password)
                                            .password(true)
                                            .hint_text("Password")
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.add_space(2.0);
                                }
                                if ui
                                    .add_enabled(
                                        !busy,
                                        egui::Button::new(
                                            RichText::new(if busy {
                                                "Connecting…"
                                            } else {
                                                "Connect"
                                            })
                                            .strong(),
                                        )
                                        .fill(theme::ACCENT_BLUE)
                                        .min_size(Vec2::new(ui.available_width(), 30.0)),
                                    )
                                    .clicked()
                                {
                                    let pw = if net.secured() && !password.is_empty() {
                                        Some(password.clone())
                                    } else {
                                        None
                                    };
                                    connect = Some((ssid.clone(), pw));
                                }
                            }
                        }
                        if let Some(msg) = &message {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(msg)
                                    .color(theme::TEXT_DIM)
                                    .size(11.5),
                            );
                        }
                    });
            });

        self.net_password = password;
        if close {
            self.network_open = false;
        }
        if refresh {
            self.net_last_scan = None;
            self.start_scan(true);
        }
        if enable_wifi {
            self.begin_enable_wifi();
        }
        if let Some(net) = select {
            if self.net_selected.as_deref() == Some(net.ssid.as_str()) {
                self.net_selected = None;
            } else {
                self.net_selected = Some(net.ssid);
                self.net_password.clear();
            }
        }
        if let Some((ssid, pw)) = connect {
            if self.net_action_rx.is_none() {
                self.net_busy = true;
                self.net_message = Some(format!("Connecting to {ssid}…"));
                let (tx_res, rx_res) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx_res.send(network::connect(&ssid, pw.as_deref()));
                });
                self.net_action_rx = Some(rx_res);
            }
        }
        if let Some(device) = disconnect {
            if self.net_action_rx.is_none() {
                self.net_busy = true;
                self.net_message = Some("Disconnecting…".to_string());
                let (tx_res, rx_res) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let result = network::disconnect(&device)
                        .map(|_| "Disconnected".to_string());
                    let _ = tx_res.send(result);
                });
                self.net_action_rx = Some(rx_res);
            }
        }
    }

    fn screenshot_feedback(&mut self) {
        launch_external(AppId::Screenshot);
        let stamp = system::clock_strings(&self.prefs).0.replace(':', "-");
        self.show_toast(&format!("Screenshot saved in Pictures (around {stamp})"));
    }

    fn create_new_item(&mut self, directory: bool) {
        let desktop = format!("{}/Desktop", system::home_dir());
        let _ = fs::create_dir_all(&desktop);
        let base = if directory { "New Folder" } else { "New Document" };
        let ext = if directory { "" } else { ".txt" };
        let mut index = 1;
        let path = loop {
            let candidate = if index == 1 {
                format!("{desktop}/{base}{ext}")
            } else {
                format!("{desktop}/{base} {index}{ext}")
            };
            if !std::path::Path::new(&candidate).exists() {
                break candidate;
            }
            index += 1;
        };
        let result = if directory {
            fs::create_dir_all(&path)
        } else {
            fs::write(&path, b"")
        };
        match result {
            Ok(_) => {
                if let Some(name) = std::path::Path::new(&path).file_name() {
                    self.show_toast(&format!("Created {}", name.to_string_lossy()));
                }
            }
            Err(err) => self.show_toast(&format!("Could not create item: {err}")),
        }
    }

    fn draw_window_menu(&mut self, ctx: &egui::Context, screen: Rect) {
        let Some((raw_pos, id)) = self.window_menu else {
            return;
        };
        let Some(win) = self.windows.iter().find(|w| w.id == id).cloned() else {
            self.window_menu = None;
            return;
        };
        let width = 210.0;
        let height = 158.0;
        let pos = Pos2::new(
            raw_pos.x.clamp(8.0, (screen.right() - width - 8.0).max(8.0)),
            raw_pos.y.clamp(8.0, (screen.bottom() - TASKBAR_H - height - 8.0).max(8.0)),
        );
        let mut cmd: Option<WindowCmd> = None;
        let title: String = win.title.chars().take(28).collect();
        egui::Area::new(egui::Id::new("window-menu"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(18, 22, 34, 246))
                    .rounding(Rounding::same(10.0))
                    .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                    .shadow(theme::popup_shadow())
                    .inner_margin(egui::Margin::symmetric(6.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_width(width - 12.0);
                        ui.label(
                            RichText::new(title)
                                .size(11.0)
                                .color(theme::TEXT_DIM)
                                .strong(),
                        );
                        ui.add_space(2.0);
                        let mut item = |ui: &mut egui::Ui, label: &str, c: WindowCmd| {
                            let resp = ui.add_sized(
                                [ui.available_width(), 30.0],
                                egui::Button::new(RichText::new(label).size(12.5))
                                    .fill(Color32::TRANSPARENT)
                                    .rounding(Rounding::same(6.0)),
                            );
                            if resp.clicked() {
                                cmd = Some(c);
                            }
                        };
                        item(
                            ui,
                            if win.minimized { "Restore window" } else { "Switch to window" },
                            WindowCmd::Activate,
                        );
                        item(ui, "Minimize", WindowCmd::Minimize);
                        item(ui, if win.maximized { "Restore size" } else { "Maximize" }, WindowCmd::Maximize);
                        item(ui, "Close", WindowCmd::Close);
                    });
            });
        if let Some(c) = cmd {
            if let Some(list) = &self.window_list {
                list.send(id, c);
            }
            self.window_menu = None;
        }
    }

    fn draw_context_menu(&mut self, ctx: &egui::Context, screen: Rect) {
        let Some((raw_pos, target)) = self.context_menu.clone() else {
            return;
        };
        let width = 232.0;
        let height = if target.is_some() { 104.0 } else { 314.0 };
        let pos = Pos2::new(
            raw_pos.x.clamp(8.0, (screen.right() - width - 8.0).max(8.0)),
            raw_pos.y.clamp(8.0, (screen.bottom() - TASKBAR_H - height - 8.0).max(8.0)),
        );
        let mut action: Option<&'static str> = None;
        egui::Area::new(egui::Id::new("desktop-context-menu"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(18, 22, 34, 246))
                    .rounding(Rounding::same(10.0))
                    .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                    .shadow(theme::popup_shadow())
                    .inner_margin(egui::Margin::symmetric(6.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_width(width - 12.0);
                        let mut item = |ui: &mut egui::Ui, label: &str, key: &'static str| {
                            let resp = ui.add_sized(
                                [ui.available_width(), 32.0],
                                egui::Button::new(RichText::new(label).size(12.5))
                                    .fill(Color32::TRANSPARENT)
                                    .rounding(Rounding::same(6.0)),
                            );
                            if resp.clicked() {
                                action = Some(key);
                            }
                        };
                        if let Some(id) = target {
                            let name = app_entry(id).name;
                            item(ui, &format!("Open {name}"), "open");
                            item(ui, "Select", "select");
                        } else {
                            item(ui, "New folder", "new_folder");
                            item(ui, "New document", "new_doc");
                            item(ui, "Open Terminal", "terminal");
                            item(ui, "Select all", "select_all");
                            item(ui, "Change wallpaper", "wallpaper");
                            item(ui, "Display settings", "settings");
                            item(ui, "Take screenshot", "screenshot");
                            item(ui, "Refresh desktop", "refresh");
                        }
                    });
            });
        if let Some(key) = action {
            self.context_menu = None;
            match key {
                "open" => {
                    if let Some(id) = target {
                        self.open_app(ctx, id);
                    }
                }
                "select" => {
                    self.selected_icon = target;
                    self.select_all = false;
                }
                "new_folder" => self.create_new_item(true),
                "new_doc" => self.create_new_item(false),
                "terminal" => {
                    self.launcher_open = false;
                    self.network_open = false;
                    launch_external(AppId::Terminal);
                }
                "select_all" => {
                    self.select_all = true;
                }
                "wallpaper" => {
                    if launch_settings_page("--personalization") {
                        self.show_toast("Opening wallpaper settings…");
                    }
                }
                "settings" => {
                    launch_external(AppId::Settings);
                }
                "screenshot" => self.screenshot_feedback(),
                "refresh" => {
                    self.select_all = false;
                    self.selected_icon = None;
                    self.show_toast("Desktop refreshed");
                }
                _ => {}
            }
        }
    }
}

impl eframe::App for DesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Some(list) = &self.window_list {
            if let Ok(guard) = list.list.lock() {
                if *guard != self.windows {
                    self.windows = guard.clone();
                }
            }
        }
        if now != self.last_tick {
            self.last_tick = now;
            self.prefs = system::load_prefs();
            let scale = (self.prefs.ui_scale as f32 / 100.0).clamp(0.75, 2.0);
            if (self.applied_scale - scale).abs() > 0.001 {
                ctx.set_zoom_factor(scale);
                self.applied_scale = scale;
            }
            let (clock, date) = system::clock_strings(&self.prefs);
            self.clock = clock;
            self.date = date;
            if let Some(info) = system::battery_info() {
                self.battery = info.percent;
                self.battery_status = info.status;
                self.battery_detail = info.detail;
            } else {
                self.battery = None;
                self.battery_status = "AC".to_string();
                self.battery_detail = "Running on AC power".to_string();
            }
        }
        // Ctrl+Shift+Esc opens Infinity Task Manager (like Windows).
        let task_manager_hotkey = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::Escape)
        });
        if task_manager_hotkey {
            launch_external(AppId::Monitor);
        }
        self.poll_network();
        if let Some((_, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }
        // Repaint once a second for the clock; the terminal requests its own
        // repaints when PTY output arrives. When idle, CPU use stays low.
        ctx.request_repaint_after(Duration::from_secs(1));

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                self.paint_wallpaper(ctx, ui.painter(), screen);

                // Clicking the desktop closes the Start menu and Wi-Fi panel.
                let bg = ui.interact(
                    screen,
                    egui::Id::new("desktop-bg"),
                    egui::Sense::click(),
                );
                if bg.clicked() {
                    self.launcher_open = false;
                    self.network_open = false;
                    self.quick_open = false;
                    self.context_menu = None;
                    self.selected_icon = None;
                    self.select_all = false;
                }
                if bg.secondary_clicked() {
                    let pos = ctx
                        .input(|i| i.pointer.interact_pos())
                        .unwrap_or_else(|| Pos2::new(screen.center().x, screen.center().y));
                    self.context_menu = Some((pos, None));
                    self.launcher_open = false;
                    self.network_open = false;
                    self.quick_open = false;
                    self.selected_icon = None;
                    self.select_all = false;
                }

                self.draw_desktop_icons(ui, ctx, screen);
                self.draw_taskbar(ui, ctx, screen);
            });

        // Start menu, Wi-Fi panel and context menu float above everything else.
        self.draw_start_menu(ctx, ctx.screen_rect());
        self.draw_network_panel(ctx, ctx.screen_rect());
        self.draw_quick_panel(ctx, ctx.screen_rect());
        self.draw_context_menu(ctx, ctx.screen_rect());
        self.draw_window_menu(ctx, ctx.screen_rect());

        // Toast notification (e.g. Wi-Fi connected).
        if let Some((msg, _)) = &self.toast {
            let msg = msg.clone();
            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("toast"))
                .order(egui::Order::Tooltip)
                .fixed_pos(Pos2::new(screen.right() - 330.0, screen.bottom() - TASKBAR_H - 76.0))
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(theme::ELEVATED)
                        .rounding(Rounding::same(8.0))
                        .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                        .show(ui, |ui| {
                            ui.set_width(300.0);
                            ui.label(RichText::new(msg).size(12.5).color(theme::TEXT));
                        });
                });
        }
    }

}

/// Match an open window (from the Wayland protocol) to a pinned taskbar app.
fn app_window_matches(id: AppId, w: &WindowInfo) -> bool {
    let app_id = w.app_id.to_lowercase();
    let title = w.title.to_lowercase();
    match id {
        AppId::Files => app_id.contains("file") || app_id.contains("slint") || title.contains("file manager"),
        AppId::Notepad => app_id.contains("notepad") || title.contains("notepad"),
        AppId::Brave => app_id.contains("brave") || app_id.contains("chrom") || title.contains("brave"),
        AppId::Terminal => app_id.contains("terminal") || app_id.contains("foot") || title.contains("terminal"),
        AppId::Software => app_id.contains("gnome-software") || title.contains("software"),
        AppId::Settings => app_id.contains("settings") || title == "settings",
        AppId::Monitor => app_id.contains("task-manager") || title.contains("task manager"),
        AppId::ThisPc | AppId::Network | AppId::Screenshot | AppId::Trash | AppId::Installer => false,
    }
}

/// Pinned taskbar / shell app that belongs to an open window.
fn app_id_for_window(w: &WindowInfo) -> Option<AppId> {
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
fn paint_label_shadow(p: &egui::Painter, pos: Pos2, text: &str, font: FontId, color: Color32) {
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
fn paint_icon(ui: &egui::Ui, rect: Rect, tex: Option<&TextureHandle>, kind: IconKind) {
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
        p.rect_filled(rect, Rounding::same(rect.width() * 0.22), Color32::from_rgb(0x08, 0x33, 0x1B));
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
        p.line_segment(
            [c + Vec2::new(-7.0 * s, -2.0 * s), c + Vec2::new(0.0, 5.0 * s)],
            Stroke::new(3.0 * s, green),
        );
        p.line_segment(
            [c + Vec2::new(7.0 * s, -2.0 * s), c + Vec2::new(0.0, 5.0 * s)],
            Stroke::new(3.0 * s, green),
        );
        for seg in [
            [Vec2::new(-12.0, 10.0), Vec2::new(12.0, 10.0)],
            [Vec2::new(-12.0, 10.0), Vec2::new(-12.0, 14.0)],
            [Vec2::new(12.0, 10.0), Vec2::new(12.0, 14.0)],
            [Vec2::new(-12.0, 14.0), Vec2::new(12.0, 14.0)],
        ] {
            p.line_segment(
                [c + Vec2::new(seg[0].x * s, seg[0].y * s), c + Vec2::new(seg[1].x * s, seg[1].y * s)],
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

fn draw_wifi_glyph(p: &egui::Painter, base: Pos2, color: Color32) {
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

fn draw_wifi_glyph_static(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    draw_wifi_glyph(ui.painter(), Pos2::new(rect.center().x, rect.center().y + 3.0), color);
}

fn draw_wifi_bars(p: &egui::Painter, base: Pos2, signal: u8) {
    let active = ((signal as f32 / 100.0) * 4.0).ceil().clamp(1.0, 4.0) as i32;
    for i in 0..4 {
        let height = 4.5 + i as f32 * 3.0;
        let bar = Rect::from_min_size(
            Pos2::new(base.x - 10.0 + i as f32 * 6.0, base.y - height),
            Vec2::new(4.0, height),
        );
        let color = if (i as i32) < active {
            theme::ACCENT_CYAN
        } else {
            Color32::from_white_alpha(55)
        };
        p.rect_filled(bar, Rounding::same(1.0), color);
    }
}

fn main() -> eframe::Result<()> {
    // Make sure every shell spawned in a terminal tab sees a color-capable TERM.
    if std::env::var("TERM").map(|t| t.is_empty() || t == "dumb").unwrap_or(true) {
        std::env::set_var("TERM", "xterm-256color");
    }
    if std::env::var("SHELL").map(|s| s.is_empty()).unwrap_or(true) {
        std::env::set_var("SHELL", "/bin/bash");
    }
    // Borderless maximized window instead of a fullscreen toplevel: the desktop
    // stays on the normal window layer, so application windows opened from the
    // desktop, Start menu or taskbar appear above it at once instead of hiding
    // behind a fullscreen shell.
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Infinity OS Desktop")
            .with_app_id("infinity-desktop")
            .with_decorations(false)
            .with_maximized(true)
            .with_inner_size([1366.0, 768.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Infinity OS Desktop",
        options,
        Box::new(|cc| {
            log("native desktop ready");
            Ok(Box::new(DesktopApp::new(cc)))
        }),
    )
}
