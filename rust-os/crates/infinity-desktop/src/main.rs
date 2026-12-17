//! infinity-desktop — the native Infinity OS desktop environment.
//!
//! A real Rust desktop (egui/eframe 0.29 on Wayland under labwc) with a modern
//! Windows 11 inspired look: bloom wallpaper, desktop shortcuts, centered
//! taskbar, Start menu, Wi-Fi panel (NetworkManager) and the integrated
//! **Infinity Terminal** with tabs and a real Linux shell.
#![allow(float_literal_f32_fallback)]

mod network;
mod terminal;
mod theme;

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Stroke, Vec2,
};
use network::{NetworkSnapshot, WifiNetwork};
use terminal::InfinityTerminal;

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
    Terminal,
    Brave,
    Network,
    Monitor,
    Trash,
}

#[derive(Clone, Copy)]
enum IconKind {
    Terminal,
    Files,
    Brave,
    ThisPc,
    Network,
    Monitor,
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
        id: AppId::Trash,
        name: "Recycle Bin",
        subtitle: "Deleted files",
        icon: IconKind::Trash,
    },
];

const DESKTOP_APPS: &[AppId] = &[
    AppId::ThisPc,
    AppId::Files,
    AppId::Terminal,
    AppId::Brave,
    AppId::Network,
    AppId::Trash,
];

const TASKBAR_APPS: &[AppId] = &[
    AppId::Files,
    AppId::Brave,
    AppId::Terminal,
    AppId::Monitor,
    AppId::Network,
];

fn app_entry(id: AppId) -> &'static AppEntry {
    APPS.iter().find(|app| app.id == id).unwrap_or(&APPS[0])
}

fn launch_external(id: AppId) {
    let cmd = match id {
        AppId::ThisPc | AppId::Files => {
            let mut c = Command::new("infinity-file-manager");
            c.arg("/home/live");
            c
        }
        AppId::Trash => {
            let mut c = Command::new("infinity-file-manager");
            if std::path::Path::new("/home/live/.local/share/Trash").is_dir() {
                c.arg("/home/live/.local/share/Trash");
            } else {
                c.arg("/home/live");
            }
            c
        }
        AppId::Brave => Command::new("brave-browser"),
        AppId::Monitor => Command::new("infinity-task-manager"),
        AppId::Terminal | AppId::Network => return,
    };
    let name = app_entry(id).name;
    let mut cmd = cmd;
    match cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(_) => log(&format!("launched {name}")),
        Err(err) => log(&format!("launch failed for {name}: {err}")),
    }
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

fn battery_percent() -> Option<u32> {
    let entries = fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("BAT") {
            continue;
        }
        if let Ok(text) = fs::read_to_string(entry.path().join("capacity")) {
            if let Ok(value) = text.trim().parse::<u32>() {
                return Some(value);
            }
        }
    }
    None
}

fn clock_strings() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = months.get(tm.tm_mon as usize).copied().unwrap_or("Jan");
    (
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min),
        format!("{month} {:02}", tm.tm_mday),
    )
}

struct DesktopApp {
    launcher_open: bool,
    start_search: String,
    focus_search: bool,
    network_open: bool,
    net: NetworkSnapshot,
    net_rx: Option<Receiver<NetworkSnapshot>>,
    net_action_rx: Option<Receiver<Result<String, String>>>,
    net_last_scan: Option<Instant>,
    net_selected: Option<String>,
    net_password: String,
    net_message: Option<String>,
    net_busy: bool,
    clock: String,
    date: String,
    battery: Option<u32>,
    last_tick: u64,
    terminal: InfinityTerminal,
    toast: Option<(String, Instant)>,
}

impl DesktopApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let (clock, date) = clock_strings();
        Self {
            launcher_open: false,
            start_search: String::new(),
            focus_search: false,
            network_open: false,
            net: NetworkSnapshot::default(),
            net_rx: None,
            net_action_rx: None,
            net_last_scan: None,
            net_selected: None,
            net_password: String::new(),
            net_message: None,
            net_busy: false,
            clock,
            date,
            battery: battery_percent(),
            last_tick: 0,
            terminal: InfinityTerminal::new(),
            toast: None,
        }
    }

    fn open_app(&mut self, ctx: &egui::Context, id: AppId) {
        self.launcher_open = false;
        match id {
            AppId::Terminal => self.terminal.open_window(ctx),
            AppId::Network => {
                self.launcher_open = false;
                self.network_open = !self.network_open;
                if self.network_open {
                    self.start_scan();
                }
            }
            other => launch_external(other),
        }
    }

    fn start_scan(&mut self) {
        if self.net_busy || self.net_rx.is_some() {
            return;
        }
        self.net_last_scan = Some(Instant::now());
        self.net_message = None;
        self.net_rx = Some(network::spawn_scan());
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
            }
        }
        if self.network_open
            && self.net_rx.is_none()
            && !self.net_busy
            && self
                .net_last_scan
                .map(|t| t.elapsed() > Duration::from_secs(10))
                .unwrap_or(true)
        {
            self.start_scan();
        }
    }

    fn show_toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_string(), Instant::now()));
    }

    fn paint_wallpaper(&self, painter: &egui::Painter, rect: Rect) {
        painter.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(0x06, 0x09, 0x12));
        // Soft blue-purple bloom shapes, Windows 11 style, drawn as layered solid
        // translucent circles so the Pixman CPU renderer stays fast.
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
        let w = rect.width();
        let h = rect.height();
        bloom(
            painter,
            Pos2::new(rect.left() + w * 0.66, rect.top() + h * 0.50),
            h * 0.56,
            Color32::from_rgb(0x25, 0x63, 0xEB),
            14,
        );
        bloom(
            painter,
            Pos2::new(rect.left() + w * 0.80, rect.top() + h * 0.72),
            h * 0.36,
            Color32::from_rgb(0x7C, 0x3A, 0xED),
            10,
        );
        bloom(
            painter,
            Pos2::new(rect.left() + w * 0.20, rect.top() + h * 0.94),
            h * 0.42,
            Color32::from_rgb(0x0E, 0x74, 0x90),
            10,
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
        let resp = ui.interact(rect, egui::Id::new(("desktop-icon", app.name)), egui::Sense::click());
        let hovered = resp.hovered();
        let painter = ui.painter().clone();
        if hovered {
            painter.rect_filled(rect, Rounding::same(8.0), Color32::from_white_alpha(18));
            painter.rect_stroke(rect, Rounding::same(8.0), Stroke::new(1.0, theme::BORDER));
        }
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + 30.0),
            Vec2::splat(48.0),
        );
        paint_app_icon(ui, icon_rect, app.icon);
        painter.text(
            Pos2::new(rect.center().x, rect.bottom() - 16.0),
            Align2::CENTER_CENTER,
            app.name,
            FontId::proportional(11.5),
            Color32::from_rgb(0xEA, 0xEF, 0xF8),
        );
        if resp.clicked() {
            self.open_app(ctx, app.id);
        }
        if hovered {
            resp.on_hover_text(app.subtitle);
        }
    }

    fn draw_desktop_icons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, screen: Rect) {
        let mut y = 22.0;
        for id in DESKTOP_APPS {
            let app = app_entry(*id);
            let rect = Rect::from_min_size(
                Pos2::new(screen.left() + 16.0, screen.top() + y),
                Vec2::new(88.0, 86.0),
            );
            self.desktop_icon(ui, ctx, app, rect);
            y += 92.0;
        }
    }

    fn draw_taskbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, screen: Rect) {
        let bar = Rect::from_min_size(
            Pos2::new(screen.left(), screen.bottom() - TASKBAR_H),
            Vec2::new(screen.width(), TASKBAR_H),
        );
        let p = ui.painter().clone();
        p.rect_filled(bar, Rounding::ZERO, Color32::from_rgb(0x10, 0x13, 0x1C));
        p.hline(bar.x_range(), bar.top(), Stroke::new(1.0, theme::BORDER));

        let center_y = bar.center().y;
        let start_rect = Rect::from_center_size(Pos2::new(bar.center().x - 250.0, center_y), Vec2::splat(40.0));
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
            self.focus_search = self.launcher_open;
        }

        // Pinned / running apps.
        let mut x = apps_left;
        for id in TASKBAR_APPS {
            let app = app_entry(*id);
            let r = Rect::from_center_size(Pos2::new(x + 20.0, center_y), Vec2::splat(40.0));
            x += 46.0;
            let resp = ui.interact(r, egui::Id::new(("tb-app", app.name)), egui::Sense::click());
            let running = *id == AppId::Terminal && self.terminal.is_open();
            if resp.hovered() || resp.is_pointer_button_down_on() {
                p.rect_filled(r, Rounding::same(8.0), theme::ELEVATED);
            }
            let tile = Rect::from_center_size(r.center(), Vec2::splat(28.0));
            paint_app_icon(ui, tile, app.icon);
            if running {
                p.rect_filled(
                    Rect::from_center_size(
                        Pos2::new(r.center().x, r.bottom() - 1.0),
                        Vec2::new(14.0, 3.0),
                    ),
                    Rounding::same(1.5),
                    theme::ACCENT_CYAN,
                );
            }
            if resp.clicked() {
                if *id == AppId::Terminal {
                    self.terminal.taskbar_click(ctx);
                } else if *id == AppId::Network {
                    self.network_open = !self.network_open;
                    self.launcher_open = false;
                    if self.network_open {
                        self.start_scan();
                    }
                } else {
                    launch_external(*id);
                }
            }
            if resp.hovered() {
                resp.on_hover_text(app.name);
            }
        }

        // System tray on the right.
        let mut right = bar.right() - 14.0;
        // Clock and date.
        let clock_rect = Rect::from_min_size(
            Pos2::new(right - 66.0, bar.top() + 9.0),
            Vec2::new(66.0, 38.0),
        );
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
        right = clock_rect.left() - 10.0;

        // Battery / AC.
        let battery_text = match self.battery {
            Some(pct) => format!("{pct}%"),
            None => "AC".to_string(),
        };
        let battery_rect = Rect::from_min_size(
            Pos2::new(right - 64.0, center_y - 16.0),
            Vec2::new(64.0, 32.0),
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
        p.rect_filled(
            Rect::from_min_size(Pos2::new(bx - 8.0, center_y - 3.5), Vec2::new(fill_w, 7.0)),
            Rounding::same(1.5),
            Color32::from_rgb(0x86, 0xEF, 0xAC),
        );
        p.text(
            Pos2::new(battery_rect.left() + 34.0, center_y),
            Align2::LEFT_CENTER,
            battery_text,
            FontId::proportional(11.5),
            theme::TEXT,
        );
        right = battery_rect.left() - 6.0;

        // Volume glyph.
        let vol_rect = Rect::from_center_size(Pos2::new(right - 16.0, center_y), Vec2::splat(32.0));
        let vc = vol_rect.center();
        p.line_segment([vc + Vec2::new(-9.0, -2.0), vc + Vec2::new(-5.0, -2.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-5.0, -2.0), vc + Vec2::new(-1.0, -6.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-1.0, -6.0), vc + Vec2::new(-1.0, 6.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-1.0, 6.0), vc + Vec2::new(-5.0, 2.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-5.0, 2.0), vc + Vec2::new(-9.0, 2.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.line_segment([vc + Vec2::new(-9.0, 2.0), vc + Vec2::new(-9.0, -2.0)], Stroke::new(1.3, theme::TEXT_DIM));
        p.circle_stroke(vc + Vec2::new(1.0, 0.0), 6.0, Stroke::new(1.2, theme::TEXT_DIM));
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
            if self.net.connected_ssid.is_some() {
                theme::ACCENT_CYAN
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
            if self.network_open {
                self.start_scan();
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
        let width = 520.0;
        let height = 460.0;
        let pos = Pos2::new(
            (screen.center().x - 250.0 - width / 2.0).clamp(20.0, screen.right() - width - 20.0),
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

        egui::Area::new(egui::Id::new("start-menu"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgb(0x14, 0x18, 0x23))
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
                                for app in APPS {
                                    if !query.is_empty()
                                        && !app.name.to_lowercase().contains(&query)
                                        && !app.subtitle.to_lowercase().contains(&query)
                                    {
                                        continue;
                                    }
                                    let (row_rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 48.0),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            row_rect,
                                            Rounding::same(6.0),
                                            theme::ELEVATED,
                                        );
                                    }
                                    let icon_rect = Rect::from_min_size(
                                        Pos2::new(row_rect.left() + 4.0, row_rect.top() + 7.0),
                                        Vec2::splat(34.0),
                                    );
                                    paint_app_icon(ui, icon_rect, app.icon);
                                    ui.painter().text(
                                        Pos2::new(row_rect.left() + 50.0, row_rect.top() + 16.0),
                                        Align2::LEFT_CENTER,
                                        app.name,
                                        FontId::proportional(13.5),
                                        theme::TEXT,
                                    );
                                    ui.painter().text(
                                        Pos2::new(row_rect.left() + 50.0, row_rect.top() + 33.0),
                                        Align2::LEFT_CENTER,
                                        app.subtitle,
                                        FontId::proportional(11.0),
                                        theme::TEXT_DIM,
                                    );
                                    if resp.clicked() {
                                        launch = Some(app.id);
                                    }
                                    ui.add_space(2.0);
                                }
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

    fn draw_network_panel(&mut self, ctx: &egui::Context, screen: Rect) {
        if !self.network_open {
            return;
        }
        let width = 356.0;
        let height = 438.0;
        let pos = Pos2::new(
            (screen.right() - width - 14.0).max(12.0),
            screen.bottom() - TASKBAR_H - 12.0 - height,
        );

        let mut refresh = false;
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
                    .fill(Color32::from_rgb(0x14, 0x18, 0x23))
                    .rounding(Rounding::same(12.0))
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .shadow(theme::popup_shadow())
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.set_width(width - 32.0);
                        ui.horizontal(|ui| {
                            draw_wifi_glyph_static(ui, 20.0, theme::ACCENT_CYAN);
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
                        } else if snapshot.available {
                            "Not connected to Wi-Fi".to_string()
                        } else {
                            "NetworkManager is starting…".to_string()
                        };
                        ui.label(
                            RichText::new(status).color(if snapshot.connected_ssid.is_some() {
                                theme::ACCENT_CYAN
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
                                    ui.label(
                                        RichText::new("No Wi-Fi networks found. Click Refresh.")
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
            self.start_scan();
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
}

impl eframe::App for DesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now != self.last_tick {
            self.last_tick = now;
            let (clock, date) = clock_strings();
            self.clock = clock;
            self.date = date;
            self.battery = battery_percent();
        }
        // Ctrl+Shift+Esc opens Infinity Task Manager (like Windows).
        let task_manager_hotkey = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::Escape)
        });
        if task_manager_hotkey {
            launch_external(AppId::Monitor);
        }
        self.terminal.poll();
        self.terminal.handle_hotkeys(ctx);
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
                self.paint_wallpaper(ui.painter(), screen);

                // Clicking the desktop closes the Start menu and Wi-Fi panel.
                let bg = ui.interact(screen, egui::Id::new("desktop-bg"), egui::Sense::click());
                if bg.clicked() {
                    self.launcher_open = false;
                    self.network_open = false;
                }

                self.draw_desktop_icons(ui, ctx, screen);
                self.draw_taskbar(ui, ctx, screen);
            });

        // The integrated terminal floats above the desktop. Do not steal
        // keyboard focus while the Start menu or Wi-Fi panel is open.
        let terminal_focus = !self.launcher_open && !self.network_open;
        self.terminal.draw(ctx, ctx.screen_rect(), terminal_focus);

        // Start menu and Wi-Fi panel float above everything else.
        self.draw_start_menu(ctx, ctx.screen_rect());
        self.draw_network_panel(ctx, ctx.screen_rect());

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

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.terminal.shutdown();
    }
}

fn paint_app_icon(ui: &egui::Ui, rect: Rect, icon: IconKind) {
    match icon {
        IconKind::Terminal => {
            egui::Image::new(egui::include_image!("../assets/infinity-terminal.png"))
                .rounding((rect.width() * 0.2).min(9.0))
                .paint_at(ui, rect);
        }
        other => {
            let p = ui.painter();
            let (fill, glyph) = match other {
                IconKind::Files => (Color32::from_rgb(0xE8, 0x9B, 0x1C), "▰"),
                IconKind::Brave => (Color32::from_rgb(0xFB, 0x54, 0x2B), "B"),
                IconKind::ThisPc => (Color32::from_rgb(0x1F, 0x6F, 0xEB), "▣"),
                IconKind::Network => (Color32::from_rgb(0x0E, 0x8F, 0xC9), "◎"),
                IconKind::Monitor => (Color32::from_rgb(0xDD, 0x5B, 0x20), "▥"),
                IconKind::Trash => (Color32::from_rgb(0x47, 0x55, 0x69), "▤"),
                IconKind::Terminal => unreachable!(),
            };
            let rounding = (rect.width() * 0.22).min(10.0);
            p.rect_filled(rect, Rounding::same(rounding), fill);
            p.rect_stroke(
                rect,
                Rounding::same(rounding),
                Stroke::new(1.0, Color32::from_white_alpha(42)),
            );
            // Simple clean symbolic drawing on the tile.
            let c = rect.center();
            let s = rect.width();
            match other {
                IconKind::Files => {
                    // Folder.
                    let body = Rect::from_center_size(c + Vec2::new(0.0, s * 0.05), Vec2::new(s * 0.52, s * 0.34));
                    let tab = Rect::from_min_size(
                        Pos2::new(body.left(), body.top() - s * 0.10),
                        Vec2::new(s * 0.24, s * 0.10),
                    );
                    p.rect_filled(tab, Rounding::same(s * 0.03), Color32::from_rgb(0xFD, 0xE6, 0x8A));
                    p.rect_filled(body, Rounding::same(s * 0.05), Color32::from_rgb(0xFD, 0xE6, 0x8A));
                }
                IconKind::Brave => {
                    p.text(
                        c,
                        Align2::CENTER_CENTER,
                        "B",
                        FontId::proportional(s * 0.52),
                        Color32::WHITE,
                    );
                }
                IconKind::ThisPc => {
                    let screen_r = Rect::from_center_size(c - Vec2::new(0.0, s * 0.06), Vec2::new(s * 0.56, s * 0.38));
                    p.rect_stroke(screen_r, Rounding::same(s * 0.05), Stroke::new(s * 0.055, Color32::WHITE));
                    p.rect_filled(
                        Rect::from_center_size(c + Vec2::new(0.0, s * 0.18), Vec2::new(s * 0.34, s * 0.045)),
                        Rounding::same(1.0),
                        Color32::WHITE,
                    );
                }
                IconKind::Network => {
                    // Globe.
                    p.circle_stroke(c, s * 0.26, Stroke::new(s * 0.05, Color32::WHITE));
                    p.circle_stroke(c, s * 0.13, Stroke::new(s * 0.04, Color32::WHITE));
                    p.line_segment(
                        [c + Vec2::new(-s * 0.26, 0.0), c + Vec2::new(s * 0.26, 0.0)],
                        Stroke::new(s * 0.04, Color32::WHITE),
                    );
                }
                IconKind::Monitor => {
                    for (i, h) in [0.18_f32, 0.30, 0.24].iter().enumerate() {
                        let bar = Rect::from_min_size(
                            Pos2::new(c.x - s * 0.20 + i as f32 * s * 0.15, c.y + s * 0.18 - s * h),
                            Vec2::new(s * 0.09, s * h),
                        );
                        p.rect_filled(bar, Rounding::same(s * 0.02), Color32::WHITE);
                    }
                }
                IconKind::Trash => {
                    let body = Rect::from_center_size(c + Vec2::new(0.0, s * 0.07), Vec2::new(s * 0.36, s * 0.42));
                    p.rect_filled(body, Rounding::same(s * 0.05), Color32::from_white_alpha(235));
                    p.rect_filled(
                        Rect::from_center_size(c - Vec2::new(0.0, s * 0.19), Vec2::new(s * 0.44, s * 0.07)),
                        Rounding::same(s * 0.03),
                        Color32::from_white_alpha(235),
                    );
                    for dx in [-s * 0.08, s * 0.0, s * 0.08] {
                        p.line_segment(
                            [
                                c + Vec2::new(dx, -s * 0.02),
                                c + Vec2::new(dx, s * 0.18),
                            ],
                            Stroke::new(s * 0.035, Color32::from_rgb(0x47, 0x55, 0x69)),
                        );
                    }
                }
                IconKind::Terminal => unreachable!(),
            }
            let _ = glyph;
        }
    }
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Infinity OS Desktop")
            .with_decorations(false)
            .with_fullscreen(true)
            .with_inner_size([1280.0, 800.0]),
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
