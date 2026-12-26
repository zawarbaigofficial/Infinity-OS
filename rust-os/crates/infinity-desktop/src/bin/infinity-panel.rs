// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! infinity-panel — always-on-top taskbar and its popup windows.
//!
//! The taskbar is its own window (`infinity-taskbar`) that labwc pins to the
//! bottom strip with `<margin>` reserving that strip for normal/maximized
//! windows. It is always on top of app windows and never covered by them.
//!
//! Popup windows run as separate short-lived processes so each one is an
//! always-on-top window that labwc can position:
//!   --start       Start menu (pinned app grid, search, power)
//!   --quick       Quick settings (Wi-Fi, battery, display, power)
//!   --network     Network & Wi-Fi panel (scan, connect, disconnect)
//!   --windowmenu  Per-window menu (switch, minimize, maximize, close)
//!   --toast       Small notification window (also fed by `infinity-notify`)
//!   --drives      "This PC": disks and partitions with mount/unmount/open
#![allow(float_literal_f32_fallback)]

use std::fs;
use std::process::Command;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align2, Color32, FontId, Margin, Pos2, Rect, RichText, Rounding, Stroke, Vec2,
};

use infinity_desktop::apps::{
    self, app_entry, draw_wifi_bars, draw_wifi_glyph, icon_px, launch_desktop_app,
    launch_external, paint_icon, AppId, DesktopApp, APPS, TASKBAR_H,
};
use infinity_desktop::icons::{IconKind, IconSet};
use infinity_desktop::network::{self, NetworkSnapshot, WifiNetwork};
use infinity_desktop::notify::{self, NotificationRecord};
use infinity_desktop::system::{self, DesktopPrefs};
use infinity_desktop::theme;
use infinity_desktop::windows::{WindowCmd, WindowList, WindowInfo};

/// Current taskbar/popup palette, following `theme_mode` in settings.conf.
/// Cached for one second so drawing code can call it freely; the taskbar
/// reloads prefs every second, so a Light/Dark switch shows up promptly.
fn pal() -> theme::Palette {
    thread_local! {
        static CACHE: std::cell::Cell<(u64, bool)> = const { std::cell::Cell::new((0, false)) };
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    CACHE.with(|c| {
        let (at, light) = c.get();
        if at != now {
            let light = system::load_prefs().light();
            c.set((now, light));
            theme::palette(light)
        } else {
            theme::palette(light)
        }
    })
}

fn init_env() {
    if std::env::var("TERM")
        .map(|t| t.is_empty() || t == "dumb")
        .unwrap_or(true)
    {
        std::env::set_var("TERM", "xterm-256color");
    }
    if std::env::var("SHELL").map(|s| s.is_empty()).unwrap_or(true) {
        std::env::set_var("SHELL", "/bin/bash");
    }
}

/// Open one eframe window. When `popup` is set, the process writes/removes the
/// popup pid file used by the taskbar (open/close/toggle).
fn run_window<A, F>(
    title: &str,
    app_id: &str,
    size: [f32; 2],
    popup: Option<&str>,
    build: F,
) -> eframe::Result<()>
where
    A: eframe::App + 'static,
    F: FnOnce(&eframe::CreationContext<'_>) -> A + 'static,
{
    if let Some(mode) = popup {
        let _ = fs::write(
            apps::popup_pid_file(mode),
            format!("{}\n", std::process::id()),
        );
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_app_id(app_id)
            .with_decorations(false)
            .with_inner_size(size)
            .with_resizable(false),
        ..Default::default()
    };
    let res = eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            theme::apply_mode(&cc.egui_ctx, system::load_prefs().light());
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(build(cc)) as Box<dyn eframe::App>)
        }),
    );
    if let Some(mode) = popup {
        let _ = fs::remove_file(apps::popup_pid_file(mode));
    }
    res
}

/// Auto-close a popup window when it loses focus (or on Escape).
struct PopupClose {
    armed: bool,
    lost_at: Option<Instant>,
}

impl PopupClose {
    fn new() -> Self {
        Self {
            armed: false,
            lost_at: None,
        }
    }

    /// Returns true when the popup should close.
    fn check(&mut self, ctx: &egui::Context) -> bool {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return true;
        }
        let focused = ctx.input(|i| i.viewport().focused);
        if focused == Some(true) {
            self.armed = true;
            self.lost_at = None;
            return false;
        }
        if self.armed && focused == Some(false) {
            let at = *self.lost_at.get_or_insert_with(Instant::now);
            if at.elapsed() > Duration::from_millis(350) {
                return true;
            }
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        false
    }
}

fn close_self(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

fn popup_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(pal().popup)
        .inner_margin(Margin::same(14.0))
        .stroke(Stroke::new(1.0, pal().border_strong))
}

// ---------------------------------------------------------------------------
// Taskbar
// ---------------------------------------------------------------------------

/// One taskbar icon: a pinned app or a running app that is not pinned.
#[derive(Clone)]
struct TaskEntry {
    /// Stable key: built-in slug, `desktop:<id>` or `win:<app_id>`.
    key: String,
    /// Key for pin/unpin, empty when the app cannot be pinned.
    pin_key: String,
    name: String,
    builtin: Option<AppId>,
    desktop: Option<DesktopApp>,
    app_id: String,
    windows: Vec<WindowInfo>,
    open: bool,
}

struct TaskbarApp {
    window_list: Option<WindowList>,
    windows: Vec<WindowInfo>,
    net: NetworkSnapshot,
    net_rx: Option<Receiver<NetworkSnapshot>>,
    net_last_scan: Option<Instant>,
    clock: String,
    date: String,
    battery: Option<u32>,
    battery_status: String,
    battery_detail: String,
    prefs: DesktopPrefs,
    last_tick: u64,
    icons: IconSet,
    pinned: Vec<String>,
    desktops: Vec<DesktopApp>,
    desktop_scan: Instant,
    applied_light: bool,
}

impl TaskbarApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let prefs = system::load_prefs();
        let applied_light = prefs.light();
        let (clock, date) = system::clock_strings(&prefs);
        let battery = system::battery_info();
        Self {
            window_list: WindowList::start(),
            windows: Vec::new(),
            net: NetworkSnapshot::default(),
            net_rx: Some(network::spawn_scan(false)),
            net_last_scan: Some(Instant::now()),
            clock,
            date,
            battery: battery.as_ref().and_then(|b| b.percent),
            battery_status: battery
                .as_ref()
                .map(|b| b.status.clone())
                .unwrap_or_else(|| "AC".to_string()),
            battery_detail: battery
                .map(|b| b.detail)
                .unwrap_or_else(|| "Running on AC power".to_string()),
            prefs,
            last_tick: 0,
            icons: IconSet::new(),
            pinned: apps::load_pin_keys(),
            desktops: apps::scan_desktop_apps(),
            desktop_scan: Instant::now(),
            applied_light,
        }
    }

    /// Refresh the pinned keys and the installed-app list (new APT/Flatpak
    /// installs appear within a few seconds).
    fn refresh_apps(&mut self) {
        self.pinned = apps::load_pin_keys();
        if self.desktop_scan.elapsed() > Duration::from_secs(5) {
            self.desktop_scan = Instant::now();
            self.desktops = apps::scan_desktop_apps();
        }
    }

    /// Build the taskbar icons: pinned apps first, then running windows that
    /// are grouped by application under their own icon.
    fn task_entries(&self) -> Vec<TaskEntry> {
        let mut out: Vec<TaskEntry> = Vec::new();
        for key in &self.pinned {
            if let Some(id) = apps::app_from_slug_any(key) {
                let app = app_entry(id);
                let wins: Vec<WindowInfo> = self
                    .windows
                    .iter()
                    .filter(|w| apps::app_window_matches(id, w))
                    .cloned()
                    .collect();
                out.push(TaskEntry {
                    key: key.clone(),
                    pin_key: key.clone(),
                    name: app.name.to_string(),
                    builtin: Some(id),
                    desktop: None,
                    app_id: String::new(),
                    windows: wins,
                    open: id == AppId::Network && apps::popup_pid("network").is_some(),
                });
            } else if let Some(id) = key.strip_prefix("desktop:") {
                if let Some(d) = self.desktops.iter().find(|d| d.id == id) {
                    let wins: Vec<WindowInfo> = self
                        .windows
                        .iter()
                        .filter(|w| apps::desktop_app_matches(d, w))
                        .cloned()
                        .collect();
                    out.push(TaskEntry {
                        key: key.clone(),
                        pin_key: key.clone(),
                        name: d.name.clone(),
                        builtin: None,
                        desktop: Some(d.clone()),
                        app_id: d.id.clone(),
                        windows: wins,
                        open: false,
                    });
                }
            }
        }
        for w in &self.windows {
            if out.iter().any(|e| e.windows.iter().any(|ew| ew.id == w.id)) {
                continue;
            }
            let key = apps::window_pin_key(w, &self.desktops);
            if let Some(entry) = out.iter_mut().find(|e| e.key == key) {
                entry.windows.push(w.clone());
                continue;
            }
            let (pin_key, name, builtin, desktop) = if let Some(id) = apps::app_from_slug_any(&key) {
                (key.clone(), app_entry(id).name.to_string(), Some(id), None)
            } else if let Some(d) = self
                .desktops
                .iter()
                .find(|d| apps::desktop_app_matches(d, w))
            {
                (key.clone(), d.name.clone(), None, Some(d.clone()))
            } else {
                let name = if !w.app_id.is_empty() {
                    w.app_id.clone()
                } else {
                    w.title.clone()
                };
                (String::new(), name, None, None)
            };
            out.push(TaskEntry {
                key,
                pin_key,
                name,
                builtin,
                desktop,
                app_id: w.app_id.clone(),
                windows: vec![w.clone()],
                open: false,
            });
        }
        out
    }

    fn tick(&mut self) {
        if let Some(rx) = &self.net_rx {
            if let Ok(snapshot) = rx.try_recv() {
                self.net = snapshot;
                self.net_rx = None;
            }
        }
        if self.net_rx.is_none()
            && self
                .net_last_scan
                .map(|t| t.elapsed() > Duration::from_secs(20))
                .unwrap_or(true)
        {
            self.net_last_scan = Some(Instant::now());
            self.net_rx = Some(network::spawn_scan(false));
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let bar = ui.max_rect();
        let p = ui.painter().clone();
        // One solid fill only. (A 14px white-alpha band plus a bright
        // hairline used to sit across the top of the bar: the lined,
        // double-paned look from the screenshots.)
        p.rect_filled(bar, Rounding::ZERO, pal().panel);
        p.hline(bar.x_range(), bar.top(), Stroke::new(1.0, pal().border));
        let center_y = bar.center().y;

        // Group layout: [Start] [Search] [pinned apps].
        let search_w = if bar.width() < 1100.0 {
            0.0
        } else if bar.width() < 1300.0 {
            140.0
        } else {
            214.0
        };
        let entries = self.task_entries();
        // Shrink icon slots when many apps are pinned/running so the group
        // never grows into the tray on the right.
        let fixed_w = 40.0 + if search_w > 0.0 { 6.0 + search_w + 12.0 } else { 10.0 };
        let avail_w = (bar.width() - 360.0 - fixed_w).max(120.0);
        let app_slot = if entries.is_empty() {
            42.0
        } else {
            (avail_w / entries.len() as f32).clamp(30.0, 42.0)
        };
        let group_w = 40.0
            + if search_w > 0.0 { 6.0 + search_w + 12.0 } else { 10.0 }
            + entries.len() as f32 * app_slot;
        let left_mode = self.prefs.taskbar_align == "left";
        let group_x = if left_mode {
            bar.left() + 10.0
        } else {
            (bar.center().x - group_w / 2.0).max(bar.left() + 24.0)
        };

        // Start button: four modern panes in cyan / purple gradient tones.
        let start_rect = Rect::from_center_size(Pos2::new(group_x + 20.0, center_y), Vec2::splat(40.0));
        let start_resp = ui.interact(start_rect, egui::Id::new("tb-start"), egui::Sense::click());
        if start_resp.hovered() || apps::popup_pid("start").is_some() {
            p.rect_filled(start_rect, Rounding::same(8.0), pal().elevated);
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
            apps::toggle_popup("start", &["--start"]);
        }
        if start_resp.hovered() {
            start_resp.on_hover_text("Start");
        }
        let mut x = start_rect.right() + 6.0;

        // Search pill.
        if search_w > 0.0 {
            let search_rect = Rect::from_min_size(
                Pos2::new(x, center_y - 17.0),
                Vec2::new(search_w, 34.0),
            );
            let search_resp =
                ui.interact(search_rect, egui::Id::new("tb-search"), egui::Sense::click());
            let search_fill = if search_resp.hovered() {
                pal().hover
            } else {
                pal().surface
            };
            p.rect_filled(search_rect, Rounding::same(17.0), search_fill);
            p.rect_stroke(search_rect, Rounding::same(17.0), Stroke::new(1.0, pal().border));
            let mag = Pos2::new(search_rect.left() + 16.0, search_rect.center().y);
            p.circle_stroke(mag, 4.5, Stroke::new(1.4, pal().text_dim));
            p.line_segment(
                [mag + Vec2::new(3.4, 3.4), mag + Vec2::new(7.0, 7.0)],
                Stroke::new(1.4, pal().text_dim),
            );
            p.text(
                Pos2::new(search_rect.left() + 32.0, search_rect.center().y),
                Align2::LEFT_CENTER,
                "Search",
                FontId::proportional(12.5),
                pal().text_dim,
            );
            if search_resp.clicked() {
                apps::toggle_popup("start", &["--start"]);
            }
            x += search_w + 12.0;
        } else {
            x += 4.0;
        }

        // Pinned and running apps, grouped under one icon per application.
        // Click: launch, focus/minimize, or open the window picker for a
        // group. Middle-click: close. Right-click: app menu (pin/unpin,
        // switch, minimize, maximize, close).
        for entry in &entries {
            let r = Rect::from_center_size(Pos2::new(x + app_slot / 2.0, center_y), Vec2::splat(40.0));
            x += app_slot;
            let resp = ui.interact(r, egui::Id::new(("tb-app", &entry.key)), egui::Sense::click());
            let running = !entry.windows.is_empty();
            let active = entry.windows.iter().any(|w| w.activated && !w.minimized);
            let open = entry.open;
            if resp.hovered() || resp.is_pointer_button_down_on() || open || active {
                p.rect_filled(r, Rounding::same(8.0), pal().elevated);
            }
            if active {
                p.rect_stroke(r, Rounding::same(8.0), Stroke::new(1.0, pal().border_strong));
            }
            let tile = Rect::from_center_size(r.center(), Vec2::splat(30.0));
            let px = icon_px(ui.ctx(), tile);
            let tex = if let Some(id) = entry.builtin {
                self.icons.texture(ui.ctx(), app_entry(id).icon, px)
            } else if let Some(d) = &entry.desktop {
                self.icons
                    .texture_for_name(ui.ctx(), &d.icon, px)
                    .or_else(|| self.icons.texture_for_window(ui.ctx(), &d.id, &d.name, px))
            } else {
                self.icons
                    .texture_for_window(ui.ctx(), &entry.app_id, &entry.name, px)
            };
            let kind = entry
                .builtin
                .map(|id| app_entry(id).icon)
                .unwrap_or(IconKind::Generic);
            paint_icon(ui, tile, tex.as_ref(), kind);
            // Active window: wide accent pill. Running only: short accent pill.
            if active {
                p.rect_filled(
                    Rect::from_center_size(
                        Pos2::new(r.center().x, r.bottom() - 1.0),
                        Vec2::new(18.0, 3.0),
                    ),
                    Rounding::same(1.5),
                    self.prefs.accent,
                );
            } else if running || open {
                p.rect_filled(
                    Rect::from_center_size(
                        Pos2::new(r.center().x, r.bottom() - 1.0),
                        Vec2::new(8.0, 3.0),
                    ),
                    Rounding::same(1.5),
                    self.prefs.accent.gamma_multiply(0.6),
                );
            }
            if resp.clicked() {
                if entry.builtin == Some(AppId::Network) {
                    apps::toggle_popup("network", &["--network"]);
                } else if entry.windows.is_empty() {
                    let ok = if let Some(id) = entry.builtin {
                        launch_external(id)
                    } else if let Some(d) = &entry.desktop {
                        launch_desktop_app(d)
                    } else {
                        false
                    };
                    if !ok {
                        apps::open_popup(
                            "toast",
                            &["--toast", &format!("Could not open {}", entry.name)],
                        );
                    }
                } else if entry.windows.len() == 1 {
                    if let Some(list) = &self.window_list {
                        let w = &entry.windows[0];
                        if w.activated && !w.minimized {
                            list.send(w.id, WindowCmd::Minimize);
                        } else {
                            if w.minimized {
                                list.send(w.id, WindowCmd::Unminimize);
                            }
                            list.send(w.id, WindowCmd::Activate);
                        }
                    }
                } else {
                    apps::open_popup("windowpick", &["--windowpick", &entry.key]);
                }
            }
            if resp.middle_clicked() {
                if let Some(list) = &self.window_list {
                    for w in &entry.windows {
                        list.send(w.id, WindowCmd::Close);
                    }
                }
            }
            if resp.secondary_clicked() {
                apps::open_popup(
                    "windowmenu",
                    &[
                        "--windowmenu",
                        &entry.app_id,
                        "",
                        &entry.pin_key,
                        &entry.name,
                    ],
                );
            }
            if resp.hovered() {
                let tip = if entry.windows.len() > 1 {
                    format!("{} — {} windows", entry.name, entry.windows.len())
                } else {
                    entry.name.clone()
                };
                resp.on_hover_text(tip);
            }
        }

        // System tray on the right.
        let mut right = bar.right() - 14.0;
        let clock_rect = Rect::from_min_size(
            Pos2::new(right - 92.0, bar.top() + 8.0),
            Vec2::new(92.0, 40.0),
        );
        let clock_resp = ui.interact(clock_rect, egui::Id::new("tb-clock"), egui::Sense::click());
        if clock_resp.hovered() || apps::popup_pid("quick").is_some() {
            p.rect_filled(clock_rect, Rounding::same(6.0), pal().elevated);
        }
        p.text(
            Pos2::new(clock_rect.right(), clock_rect.top() + 10.0),
            Align2::RIGHT_CENTER,
            &self.clock,
            FontId::proportional(13.0),
            pal().text,
        );
        p.text(
            Pos2::new(clock_rect.right(), clock_rect.top() + 27.0),
            Align2::RIGHT_CENTER,
            &self.date,
            FontId::proportional(11.0),
            pal().text_dim,
        );
        if clock_resp.clicked() {
            apps::toggle_popup("quick", &["--quick"]);
        }
        right = clock_rect.left() - 8.0;

        // Battery / AC.
        let battery_text = match self.battery {
            Some(pct) => format!("{pct}%"),
            None => "AC".to_string(),
        };
        let battery_rect =
            Rect::from_min_size(Pos2::new(right - 64.0, center_y - 16.0), Vec2::new(64.0, 32.0));
        let battery_resp =
            ui.interact(battery_rect, egui::Id::new("tb-battery"), egui::Sense::click());
        let bx = battery_rect.left() + 15.0;
        p.rect_stroke(
            Rect::from_center_size(Pos2::new(bx, center_y), Vec2::new(20.0, 11.0)),
            Rounding::same(2.5),
            Stroke::new(1.2, pal().text_dim),
        );
        p.rect_filled(
            Rect::from_center_size(Pos2::new(bx + 12.0, center_y), Vec2::new(2.0, 5.0)),
            Rounding::same(1.0),
            pal().text_dim,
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
            Pos2::new(battery_rect.left() + 33.0, center_y),
            Align2::LEFT_CENTER,
            battery_text,
            FontId::proportional(11.5),
            pal().text,
        );
        if battery_resp.clicked() {
            apps::toggle_popup("quick", &["--quick"]);
        }
        if battery_resp.hovered() {
            battery_resp.on_hover_text(&self.battery_detail);
        }
        right = battery_rect.left() - 4.0;

        // Volume glyph.
        let vol_rect = Rect::from_center_size(Pos2::new(right - 16.0, center_y), Vec2::splat(32.0));
        let vol_resp = ui.interact(vol_rect, egui::Id::new("tb-volume"), egui::Sense::click());
        if vol_resp.hovered() || apps::popup_pid("quick").is_some() {
            p.rect_filled(vol_rect, Rounding::same(6.0), pal().elevated);
        }
        let vc = vol_rect.center();
        for seg in [
            (Vec2::new(-9.0, -2.0), Vec2::new(-5.0, -2.0)),
            (Vec2::new(-5.0, -2.0), Vec2::new(-1.0, -6.0)),
            (Vec2::new(-1.0, -6.0), Vec2::new(-1.0, 6.0)),
            (Vec2::new(-1.0, 6.0), Vec2::new(-5.0, 2.0)),
            (Vec2::new(-5.0, 2.0), Vec2::new(-9.0, 2.0)),
            (Vec2::new(-9.0, 2.0), Vec2::new(-9.0, -2.0)),
        ] {
            p.line_segment([vc + seg.0, vc + seg.1], Stroke::new(1.3, pal().text_dim));
        }
        p.circle_stroke(vc + Vec2::new(1.0, 0.0), 6.0, Stroke::new(1.2, pal().text_dim));
        if vol_resp.clicked() {
            apps::toggle_popup("quick", &["--quick"]);
        }
        right = vol_rect.left() - 4.0;

        // Wi-Fi button + connected SSID.
        let wifi_label = if bar.width() >= 1280.0 {
            self.net
                .connected_ssid
                .as_deref()
                .map(|s| s.chars().take(16).collect::<String>())
        } else {
            None
        };
        let wifi_w =
            36.0 + wifi_label.as_ref().map(|s| s.len() as f32 * 6.4 + 6.0).unwrap_or(0.0);
        let wifi_rect =
            Rect::from_min_size(Pos2::new(right - wifi_w, center_y - 17.0), Vec2::new(wifi_w, 34.0));
        let wifi_resp = ui.interact(wifi_rect, egui::Id::new("tb-wifi"), egui::Sense::click());
        if wifi_resp.hovered() || apps::popup_pid("network").is_some() {
            p.rect_filled(wifi_rect, Rounding::same(6.0), pal().elevated);
        }
        draw_wifi_glyph(
            &p,
            Pos2::new(wifi_rect.left() + 18.0, wifi_rect.center().y + 2.0),
            if self.net.connected_ssid.is_some() || self.net.connected_wired.is_some() {
                self.prefs.accent
            } else {
                pal().text_dim
            },
        );
        if let Some(label) = &wifi_label {
            p.text(
                Pos2::new(wifi_rect.left() + 33.0, wifi_rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(11.5),
                pal().text,
            );
        }
        if wifi_resp.clicked() {
            apps::toggle_popup("network", &["--network"]);
        }
        if wifi_resp.hovered() {
            wifi_resp.on_hover_text("Network & Wi-Fi");
        }
        // Right-click on empty taskbar (not an app icon, Start/Search or
        // the tray) opens the taskbar options menu: Light/Dark theme,
        // centred/left alignment, pin/unpin and taskbar settings.
        let secondary = ctx.input(|i| {
            i.pointer
                .button_pressed(egui::PointerButton::Secondary)
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let Some(pos) = secondary {
            let in_group = pos.x >= group_x && pos.x <= x;
            let in_tray = pos.x >= wifi_rect.left();
            if bar.contains(pos) && !in_group && !in_tray {
                apps::open_popup("windowmenu", &["--taskbarmenu"]);
            }
        }
        let _ = ctx;
    }
}

impl eframe::App for TaskbarApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // The taskbar is a permanent shell window: never close it because a
        // maximized/fullscreen app took focus or a close request arrived.
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if let Some(list) = &self.window_list {
            if let Ok(guard) = list.list.lock() {
                if *guard != self.windows {
                    self.windows = guard.clone();
                }
            }
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now != self.last_tick {
            self.last_tick = now;
            // Heartbeat for the session watchdog: a hung taskbar stops
            // touching this file and gets restarted (a zombie/hung panel
            // used to look alive to the watchdog forever).
            let _ = fs::write(
                format!("{}/infinity-panel.heartbeat", apps::runtime_dir()),
                format!("{now}\n"),
            );
            self.prefs = system::load_prefs();
            if self.prefs.light() != self.applied_light {
                self.applied_light = self.prefs.light();
                theme::apply_mode(ctx, self.applied_light);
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
        self.tick();
        self.refresh_apps();
        // Repaint once a second for the clock and to react to window changes.
        ctx.request_repaint_after(Duration::from_secs(1));
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(pal().panel))
            .show(ctx, |ui| {
                self.draw(ui, ctx);
            });
    }
}

// ---------------------------------------------------------------------------
// Start menu
// ---------------------------------------------------------------------------

struct StartApp {
    search: String,
    focus_search: bool,
    icons: IconSet,
    close: PopupClose,
    prefs: DesktopPrefs,
    /// Installed `.desktop` apps scanned when the Start menu opens.
    desktops: Vec<DesktopApp>,
    pinned: Vec<String>,
}

impl StartApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            search: String::new(),
            focus_search: true,
            icons: IconSet::new(),
            close: PopupClose::new(),
            prefs: system::load_prefs(),
            desktops: apps::scan_desktop_apps(),
            pinned: apps::load_pin_keys(),
        }
    }
}

impl eframe::App for StartApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.close.check(ctx) {
            close_self(ctx);
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(200));
        let query = self.search.to_lowercase();
        let mut launch: Option<AppId> = None;
        let mut launch_desktop: Option<DesktopApp> = None;
        let mut pin_toggle: Option<String> = None;
        let mut do_power_off = false;
        let mut do_restart = false;
        let mut do_lock = false;
        let start_px = (44.0 * ctx.pixels_per_point()).round().max(16.0) as u32;
        let icons_tex: Vec<(AppId, Option<egui::TextureHandle>)> = APPS
            .iter()
            .map(|app| (app.id, self.icons.texture(ctx, app.icon, start_px)))
            .collect();
        let accent = self.prefs.accent;
        let desktops = self.desktops.clone();
        let pinned = self.pinned.clone();
        let matches = |name: &str, subtitle: &str| {
            query.is_empty()
                || name.to_lowercase().contains(&query)
                || subtitle.to_lowercase().contains(&query)
        };

        egui::CentralPanel::default()
            .frame(popup_frame())
            .show(ctx, |ui| {
                let search_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search apps and files")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(12.0, 8.0)),
                );
                if self.focus_search {
                    search_resp.request_focus();
                    self.focus_search = false;
                }
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .id_salt("start-scroll")
                    .max_height(336.0)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Pinned")
                                .color(pal().text_dim)
                                .size(11.0)
                                .strong(),
                        );
                        ui.add_space(2.0);
                        egui::Grid::new("start-pinned-grid")
                            .num_columns(4)
                            .spacing([6.0, 6.0])
                            .show(ui, |ui| {
                                let mut col = 0;
                                for app in APPS {
                                    if !matches(app.name, app.subtitle) {
                                        continue;
                                    }
                                    let (tile, resp) = ui.allocate_exact_size(
                                        Vec2::new(110.0, 96.0),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            tile,
                                            Rounding::same(9.0),
                                            pal().elevated,
                                        );
                                        ui.painter().rect_stroke(
                                            tile,
                                            Rounding::same(9.0),
                                            Stroke::new(1.0, pal().border_strong),
                                        );
                                    }
                                    let icon_rect = Rect::from_center_size(
                                        Pos2::new(tile.center().x, tile.top() + 35.0),
                                        Vec2::splat(44.0),
                                    );
                                    let tex = icons_tex
                                        .iter()
                                        .find(|(id, _)| *id == app.id)
                                        .and_then(|(_, t)| t.as_ref());
                                    paint_icon(ui, icon_rect, tex, app.icon);
                                    ui.painter().text(
                                        Pos2::new(tile.center().x, tile.bottom() - 15.0),
                                        Align2::CENTER_CENTER,
                                        app.name,
                                        FontId::proportional(11.5),
                                        pal().text,
                                    );
                                    if resp.clicked() {
                                        launch = Some(app.id);
                                    }
                                    let key = apps::app_slug(app.id).to_string();
                                    resp.context_menu(|ui| {
                                        let is_pinned = pinned.iter().any(|k| k == &key);
                                        if ui
                                            .button(if is_pinned {
                                                "Unpin from taskbar"
                                            } else {
                                                "Pin to taskbar"
                                            })
                                            .clicked()
                                        {
                                            pin_toggle = Some(key.clone());
                                            ui.close_menu();
                                        }
                                    });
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
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Installed apps")
                                .color(pal().text_dim)
                                .size(11.0)
                                .strong(),
                        );
                        ui.add_space(2.0);
                        // Applications discovered from `.desktop` files in
                        // /usr/share/applications, ~/.local/share/applications
                        // and the Flatpak export directories.
                        egui::Grid::new("start-installed-grid")
                            .num_columns(4)
                            .spacing([6.0, 6.0])
                            .show(ui, |ui| {
                                let mut col = 0;
                                let mut any = false;
                                for app in &desktops {
                                    if !matches(&app.name, &app.comment) {
                                        continue;
                                    }
                                    any = true;
                                    let (tile, resp) = ui.allocate_exact_size(
                                        Vec2::new(110.0, 96.0),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            tile,
                                            Rounding::same(9.0),
                                            pal().elevated,
                                        );
                                        ui.painter().rect_stroke(
                                            tile,
                                            Rounding::same(9.0),
                                            Stroke::new(1.0, pal().border_strong),
                                        );
                                    }
                                    let icon_rect = Rect::from_center_size(
                                        Pos2::new(tile.center().x, tile.top() + 35.0),
                                        Vec2::splat(44.0),
                                    );
                                    let tex = self
                                        .icons
                                        .texture_for_name(ui.ctx(), &app.icon, start_px)
                                        .or_else(|| {
                                            self.icons.texture_for_window(
                                                ui.ctx(),
                                                &app.id,
                                                &app.name,
                                                start_px,
                                            )
                                        });
                                    paint_icon(ui, icon_rect, tex.as_ref(), IconKind::Generic);
                                    let shown: String = if app.name.chars().count() > 16 {
                                        let mut t: String =
                                            app.name.chars().take(15).collect();
                                        t.push('…');
                                        t
                                    } else {
                                        app.name.clone()
                                    };
                                    ui.painter().text(
                                        Pos2::new(tile.center().x, tile.bottom() - 15.0),
                                        Align2::CENTER_CENTER,
                                        shown,
                                        FontId::proportional(11.5),
                                        pal().text,
                                    );
                                    if resp.clicked() {
                                        launch_desktop = Some(app.clone());
                                    }
                                    let key = format!("desktop:{}", app.id);
                                    resp.context_menu(|ui| {
                                        let is_pinned = pinned.iter().any(|k| k == &key);
                                        if ui
                                            .button(if is_pinned {
                                                "Unpin from taskbar"
                                            } else {
                                                "Pin to taskbar"
                                            })
                                            .clicked()
                                        {
                                            pin_toggle = Some(key.clone());
                                            ui.close_menu();
                                        }
                                    });
                                    if resp.hovered() {
                                        resp.on_hover_text(if app.comment.is_empty() {
                                            app.name.clone()
                                        } else {
                                            app.comment.clone()
                                        });
                                    }
                                    col += 1;
                                    if col == 4 {
                                        col = 0;
                                        ui.end_row();
                                    }
                                }
                                if !any {
                                    ui.label(
                                        RichText::new(if query.is_empty() {
                                            "No installed applications found"
                                        } else {
                                            "No matching installed apps"
                                        })
                                        .color(pal().text_dim)
                                        .size(11.5),
                                    );
                                }
                                if col != 0 {
                                    ui.end_row();
                                }
                            });
                    });
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("⏻  Power off").size(12.5))
                                .fill(pal().elevated),
                        )
                        .clicked()
                    {
                        do_power_off = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("↻  Restart").size(12.5))
                                .fill(pal().elevated),
                        )
                        .clicked()
                    {
                        do_restart = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Lock").size(12.5))
                                .fill(pal().elevated),
                        )
                        .clicked()
                    {
                        do_lock = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new("∞ Infinity OS 1.0 Beta")
                                .color(accent)
                                .size(11.0),
                        );
                    });
                });
            });

        if let Some(key) = pin_toggle {
            apps::toggle_pin_key(&key);
            self.pinned = apps::load_pin_keys();
        }
        if let Some(app) = launch_desktop {
            if !launch_desktop_app(&app) {
                apps::open_popup(
                    "toast",
                    &["--toast", &format!("Could not open {}", app.name)],
                );
            }
            close_self(ctx);
        }
        if let Some(id) = launch {
            if id == AppId::Network {
                apps::open_popup("network", &["--network"]);
            } else {
                launch_external(id);
            }
            close_self(ctx);
        }
        if do_power_off {
            apps::power_off();
        }
        if do_restart {
            apps::restart();
        }
        if do_lock {
            apps::lock_screen();
            close_self(ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// Quick settings
// ---------------------------------------------------------------------------

struct QuickApp {
    net: NetworkSnapshot,
    net_rx: Option<Receiver<NetworkSnapshot>>,
    net_action_rx: Option<Receiver<Result<String, String>>>,
    net_last_scan: Option<Instant>,
    net_message: Option<String>,
    net_busy: bool,
    clock: String,
    date: String,
    battery: Option<u32>,
    battery_status: String,
    battery_detail: String,
    notifications: Vec<NotificationRecord>,
    prefs: DesktopPrefs,
    last_tick: u64,
    close: PopupClose,
}

impl QuickApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let prefs = system::load_prefs();
        let (clock, date) = system::clock_strings(&prefs);
        let battery = system::battery_info();
        Self {
            net: NetworkSnapshot::default(),
            net_rx: Some(network::spawn_scan(false)),
            net_action_rx: None,
            net_last_scan: Some(Instant::now()),
            net_message: None,
            net_busy: false,
            clock,
            date,
            battery: battery.as_ref().and_then(|b| b.percent),
            battery_status: battery
                .as_ref()
                .map(|b| b.status.clone())
                .unwrap_or_else(|| "AC".to_string()),
            battery_detail: battery
                .map(|b| b.detail)
                .unwrap_or_else(|| "Running on AC power".to_string()),
            notifications: notify::recent(3),
            prefs,
            last_tick: 0,
            close: PopupClose::new(),
        }
    }

    fn poll(&mut self) {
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
                    Ok(msg) => self.net_message = Some(msg),
                    Err(err) => self.net_message = Some(err),
                }
                self.net_last_scan = None;
            }
        }
        if self.net_rx.is_none()
            && !self.net_busy
            && self
                .net_last_scan
                .map(|t| t.elapsed() > Duration::from_secs(20))
                .unwrap_or(true)
        {
            self.net_last_scan = Some(Instant::now());
            self.net_rx = Some(network::spawn_scan(false));
        }
    }
}

impl eframe::App for QuickApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.close.check(ctx) {
            close_self(ctx);
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now != self.last_tick {
            self.last_tick = now;
            self.prefs = system::load_prefs();
            let (clock, date) = system::clock_strings(&self.prefs);
            self.clock = clock;
            self.date = date;
            self.notifications = notify::recent(3);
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
        self.poll();
        ctx.request_repaint_after(Duration::from_millis(300));

        let mut open_network = false;
        let mut enable_wifi = false;
        let mut open_settings = false;
        let mut open_task_manager = false;
        let mut take_screenshot = false;
        let mut do_power_off = false;
        let mut do_restart = false;
        let mut do_lock = false;
        let mut clear_notifications = false;
        let notifications = self.notifications.clone();
        let snapshot = self.net.clone();
        let battery_text = match self.battery {
            Some(p) => format!("{p}% · {}", self.battery_status),
            None => "AC power".to_string(),
        };
        let display = system::screen_mode();
        let clock = self.clock.clone();
        let date = self.date.clone();
        let accent = self.prefs.accent;
        let message = self.net_message.clone();
        let busy = self.net_busy;
        let battery_detail = self.battery_detail.clone();

        egui::CentralPanel::default()
            .frame(popup_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Quick settings").size(15.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            close_self(ctx);
                        }
                    });
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("quick-scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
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
                        [ui.available_width(), 44.0],
                        egui::Button::new(RichText::new(format!("  Wi-Fi  ·  {wifi_status}")).size(12.5))
                            .fill(pal().elevated)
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
                    ui.label(RichText::new(msg).size(11.5).color(pal().text_dim));
                }
                ui.add_space(8.0);

                ui.label(RichText::new("Power").size(11.0).color(pal().text_dim).strong());
                ui.label(RichText::new(&battery_text).size(13.0));
                ui.label(RichText::new(&battery_detail).size(11.0).color(pal().text_dim));
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Display").size(11.0).color(pal().text_dim).strong());
                        ui.label(RichText::new(&display).size(13.0));
                    });
                    ui.add_space(18.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Date & time").size(11.0).color(pal().text_dim).strong());
                        ui.label(RichText::new(format!("{clock} · {date}")).size(13.0));
                    });
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Notifications").size(11.0).color(pal().text_dim).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !notifications.is_empty() && ui.small_button("Clear").clicked() {
                            clear_notifications = true;
                        }
                    });
                });
                if notifications.is_empty() {
                    ui.label(RichText::new("No notifications").size(11.0).color(pal().text_dim));
                } else {
                    for n in &notifications {
                        let title = if n.app_name.is_empty() {
                            n.summary.clone()
                        } else if n.summary.is_empty() {
                            n.app_name.clone()
                        } else {
                            format!("{} · {}", n.app_name, n.summary)
                        };
                        ui.label(RichText::new(notify::truncate(&title, 42)).size(12.0));
                        if !n.body.is_empty() {
                            ui.label(
                                RichText::new(notify::truncate(&n.body, 64))
                                    .size(10.5)
                                    .color(pal().text_dim),
                            );
                        }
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
                                .fill(pal().elevated),
                        )
                        .clicked()
                    {
                        do_power_off = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("↻  Restart").size(12.0))
                                .fill(pal().elevated),
                        )
                        .clicked()
                    {
                        do_restart = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Lock").size(12.0))
                                .fill(pal().elevated),
                        )
                        .clicked()
                    {
                        do_lock = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("Infinity OS").color(accent).size(11.0));
                    });
                });
                    });
            });

        if clear_notifications {
            notify::clear();
            self.notifications.clear();
        }
        if open_network {
            apps::open_popup("network", &["--network"]);
            close_self(ctx);
        }
        if enable_wifi {
            if self.net_action_rx.is_none() {
                self.net_busy = true;
                self.net_message = Some("Turning Wi-Fi on…".to_string());
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(network::enable_wifi());
                });
                self.net_action_rx = Some(rx);
            }
        }
        if open_settings {
            launch_external(AppId::Settings);
            close_self(ctx);
        }
        if open_task_manager {
            launch_external(AppId::Monitor);
            close_self(ctx);
        }
        if take_screenshot {
            launch_external(AppId::Screenshot);
            close_self(ctx);
        }
        if do_power_off {
            apps::power_off();
        }
        if do_restart {
            apps::restart();
        }
        if do_lock {
            apps::lock_screen();
            close_self(ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// Network & Wi-Fi panel
// ---------------------------------------------------------------------------

struct NetworkApp {
    net: NetworkSnapshot,
    net_rx: Option<Receiver<NetworkSnapshot>>,
    net_action_rx: Option<Receiver<Result<String, String>>>,
    net_last_scan: Option<Instant>,
    net_rescanned_at: Instant,
    net_selected: Option<String>,
    net_password: String,
    net_message: Option<String>,
    net_busy: bool,
    prefs: DesktopPrefs,
    close: PopupClose,
}

impl NetworkApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            net: NetworkSnapshot::default(),
            net_rx: Some(network::spawn_scan(true)),
            net_action_rx: None,
            net_last_scan: Some(Instant::now()),
            net_rescanned_at: Instant::now(),
            net_selected: None,
            net_password: String::new(),
            net_message: None,
            net_busy: false,
            prefs: system::load_prefs(),
            close: PopupClose::new(),
        }
    }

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

    fn poll(&mut self) {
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
                        self.net_message = Some(msg);
                        self.net_selected = None;
                        self.net_password.clear();
                    }
                    Err(err) => self.net_message = Some(err),
                }
                self.net_last_scan = None;
                self.net_rescanned_at = Instant::now() - Duration::from_secs(30);
            }
        }
        if self.net_rx.is_none()
            && !self.net_busy
            && self
                .net_last_scan
                .map(|t| t.elapsed() > Duration::from_secs(8))
                .unwrap_or(true)
        {
            let force = self.net_rescanned_at.elapsed() > Duration::from_secs(25);
            self.start_scan(force);
        }
    }
}

impl eframe::App for NetworkApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.close.check(ctx) {
            close_self(ctx);
            return;
        }
        self.poll();
        ctx.request_repaint_after(Duration::from_millis(250));

        let mut refresh = false;
        let mut enable_wifi = false;
        let mut select: Option<WifiNetwork> = None;
        let mut connect: Option<(String, Option<String>)> = None;
        let mut disconnect: Option<String> = None;
        let mut close = false;
        let snapshot = self.net.clone();
        let selected_ssid = self.net_selected.clone();
        let message = self.net_message.clone();
        let busy = self.net_busy;
        let accent = self.prefs.accent;
        let mut password = self.net_password.clone();

        egui::CentralPanel::default()
            .frame(popup_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Network & Wi-Fi").size(15.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("network-scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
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
                let connected =
                    snapshot.connected_ssid.is_some() || snapshot.connected_wired.is_some();
                ui.label(
                    RichText::new(status).color(if connected {
                        accent
                    } else {
                        pal().text_dim
                    }),
                );
                if snapshot.available && !snapshot.has_wifi {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("No Wi-Fi adapter was detected. Check the adapter and restart.")
                            .color(pal().text_dim)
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
                ui.horizontal(|ui| {
                    if snapshot.connected_ssid.is_some() {
                        if let Some(device) = &snapshot.connected_device {
                            if ui.button("Disconnect").clicked() {
                                disconnect = Some(device.clone());
                            }
                        }
                    }
                    if ui.button("Refresh networks").clicked() {
                        refresh = true;
                    }
                });
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Available networks")
                        .size(11.0)
                        .color(pal().text_dim)
                        .strong(),
                );
                ui.add_space(2.0);
                egui::ScrollArea::vertical()
                    .id_salt("network-list-scroll")
                    .max_height(190.0)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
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
                            ui.label(RichText::new(empty).color(pal().text_dim).size(12.0));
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
                                ui.painter().rect_filled(row, Rounding::same(6.0), pal().elevated);
                            }
                            if selected_ssid.as_deref() == Some(net.ssid.as_str()) {
                                ui.painter().rect_stroke(
                                    row,
                                    Rounding::same(6.0),
                                    Stroke::new(1.0, accent),
                                );
                            }
                            draw_wifi_bars(
                                ui.painter(),
                                Pos2::new(row.left() + 14.0, row.center().y + 6.0),
                                net.signal,
                                accent,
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
                                pal().text,
                            );
                            if net.secured() {
                                ui.painter().text(
                                    Pos2::new(row.right() - 12.0, row.center().y),
                                    Align2::RIGHT_CENTER,
                                    "🔒",
                                    FontId::proportional(11.0),
                                    pal().text_dim,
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
                                .color(accent)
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
                                    RichText::new(if busy { "Connecting…" } else { "Connect" })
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
                    ui.label(RichText::new(msg).color(pal().text_dim).size(11.5));
                }
                    });
            });

        self.net_password = password;
        if close {
            close_self(ctx);
        }
        if refresh {
            self.net_last_scan = None;
            self.start_scan(true);
        }
        if enable_wifi {
            if self.net_action_rx.is_none() {
                self.net_busy = true;
                self.net_message = Some("Turning Wi-Fi on…".to_string());
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(network::enable_wifi());
                });
                self.net_action_rx = Some(rx);
            }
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
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(network::connect(&ssid, pw.as_deref()));
                });
                self.net_action_rx = Some(rx);
            }
        }
        if let Some(device) = disconnect {
            if self.net_action_rx.is_none() {
                self.net_busy = true;
                self.net_message = Some("Disconnecting…".to_string());
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let result = network::disconnect(&device).map(|_| "Disconnected".to_string());
                    let _ = tx.send(result);
                });
                self.net_action_rx = Some(rx);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Window menu
// ---------------------------------------------------------------------------

struct WindowMenuApp {
    list: Option<WindowList>,
    target_app: String,
    target_title: String,
    /// Taskbar pin key of the app (built-in slug or `desktop:<id>`), or empty
    /// when the app cannot be pinned.
    pin_key: String,
    app_name: String,
    desktops: Vec<DesktopApp>,
    found: Option<WindowInfo>,
    deadline: Instant,
    prefs: DesktopPrefs,
    close: PopupClose,
}

impl WindowMenuApp {
    fn new(
        _cc: &eframe::CreationContext<'_>,
        app_id: String,
        title: String,
        pin_key: String,
        app_name: String,
    ) -> Self {
        Self {
            list: WindowList::start(),
            target_app: app_id,
            target_title: title,
            pin_key,
            app_name,
            desktops: apps::scan_desktop_apps(),
            found: None,
            deadline: Instant::now() + Duration::from_millis(1500),
            prefs: system::load_prefs(),
            close: PopupClose::new(),
        }
    }
}

impl eframe::App for WindowMenuApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.close.check(ctx) {
            close_self(ctx);
            return;
        }
        // No window title = app menu for a taskbar icon (pin/unpin and
        // commands that apply to all windows of the app).
        let app_menu = self.target_title.is_empty();
        let mut group: Vec<WindowInfo> = Vec::new();
        if app_menu {
            if let Some(list) = &self.list {
                if let Ok(guard) = list.list.lock() {
                    group = guard
                        .iter()
                        .filter(|w| {
                            apps::key_matches_window(&self.pin_key, w, &self.desktops)
                        })
                        .cloned()
                        .collect();
                }
            }
        } else if self.found.is_none() {
            if let Some(list) = &self.list {
                if let Ok(guard) = list.list.lock() {
                    let exact = guard.iter().find(|w| {
                        w.title == self.target_title
                            && (self.target_app.is_empty()
                                || w.app_id.eq_ignore_ascii_case(&self.target_app))
                    });
                    let loose = guard
                        .iter()
                        .find(|w| w.title == self.target_title)
                        .or_else(|| {
                            guard
                                .iter()
                                .find(|w| !self.target_app.is_empty()
                                    && w.app_id.eq_ignore_ascii_case(&self.target_app))
                        });
                    if let Some(w) = exact.or(loose) {
                        self.found = Some(w.clone());
                    }
                }
            }
            if self.found.is_none() {
                if Instant::now() > self.deadline {
                    close_self(ctx);
                    return;
                }
                ctx.request_repaint_after(Duration::from_millis(80));
            }
        }
        // (command, window id; None = every window in the group)
        let mut cmd: Option<(WindowCmd, Option<u64>)> = None;
        let mut toggle_pin = false;
        let accent = self.prefs.accent;
        let pinnable = !self.pin_key.is_empty()
            && (apps::app_from_slug_any(&self.pin_key).is_some()
                || self.pin_key.starts_with("desktop:"));
        let pinned = apps::load_pin_keys().iter().any(|k| k == &self.pin_key);
        let heading = if app_menu {
            self.app_name.clone()
        } else {
            self.found
                .as_ref()
                .map(|w| w.title.chars().take(28).collect::<String>())
                .unwrap_or_default()
        };
        egui::CentralPanel::default()
            .frame(popup_frame())
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("windowmenu-scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        if !heading.is_empty() {
                            ui.label(
                                RichText::new(&heading)
                                    .size(11.0)
                                    .color(accent)
                                    .strong(),
                            );
                            ui.add_space(2.0);
                        }
                        let item = |ui: &mut egui::Ui, label: &str| -> bool {
                            ui.add_sized(
                                [ui.available_width(), 28.0],
                                egui::Button::new(RichText::new(label).size(12.5))
                                    .fill(Color32::TRANSPARENT)
                                    .rounding(Rounding::same(6.0)),
                            )
                            .clicked()
                        };
                        if app_menu {
                            if group.is_empty() {
                                ui.label(
                                    RichText::new("No open windows")
                                        .size(11.5)
                                        .color(pal().text_dim),
                                );
                            } else {
                                let next = group
                                    .iter()
                                    .find(|w| !w.activated || w.minimized)
                                    .unwrap_or(&group[0])
                                    .id;
                                let switch_label = if group.len() > 1 {
                                    "Switch to next window"
                                } else if group[0].minimized {
                                    "Restore window"
                                } else {
                                    "Switch to window"
                                };
                                if item(ui, switch_label) {
                                    let minimized =
                                        group.iter().any(|w| w.id == next && w.minimized);
                                    cmd = Some((
                                        if minimized {
                                            WindowCmd::Unminimize
                                        } else {
                                            WindowCmd::Activate
                                        },
                                        Some(next),
                                    ));
                                }
                                if item(ui, "Minimize") {
                                    cmd = Some((WindowCmd::Minimize, None));
                                }
                                let max_label = if group.iter().all(|w| w.maximized) {
                                    "Restore size"
                                } else {
                                    "Maximize"
                                };
                                if item(ui, max_label) {
                                    cmd = Some((
                                        if group.iter().all(|w| w.maximized) {
                                            WindowCmd::Unmaximize
                                        } else {
                                            WindowCmd::Maximize
                                        },
                                        None,
                                    ));
                                }
                                if item(ui, "Close") {
                                    cmd = Some((WindowCmd::Close, None));
                                }
                            }
                        } else if let Some(win) = &self.found {
                            if item(
                                ui,
                                if win.minimized { "Restore window" } else { "Switch to window" },
                            ) {
                                cmd = Some((
                                    if win.minimized {
                                        WindowCmd::Unminimize
                                    } else {
                                        WindowCmd::Activate
                                    },
                                    Some(win.id),
                                ));
                            }
                            if item(ui, "Minimize") {
                                cmd = Some((WindowCmd::Minimize, Some(win.id)));
                            }
                            if item(
                                ui,
                                if win.maximized { "Restore size" } else { "Maximize" },
                            ) {
                                cmd = Some((
                                    if win.maximized {
                                        WindowCmd::Unmaximize
                                    } else {
                                        WindowCmd::Maximize
                                    },
                                    Some(win.id),
                                ));
                            }
                            if item(ui, "Close") {
                                cmd = Some((WindowCmd::Close, Some(win.id)));
                            }
                        } else {
                            ui.label(RichText::new("…").color(pal().text_dim));
                        }
                        if pinnable {
                            ui.separator();
                            if item(
                                ui,
                                if pinned {
                                    "Unpin from taskbar"
                                } else {
                                    "Pin to taskbar"
                                },
                            ) {
                                toggle_pin = true;
                            }
                        }
                    });
            });
        if toggle_pin {
            apps::toggle_pin_key(&self.pin_key);
            close_self(ctx);
            return;
        }
        if let Some((c, id)) = cmd {
            if let Some(list) = &self.list {
                match id {
                    Some(id) => {
                        list.send(id, c);
                        if matches!(c, WindowCmd::Unminimize) {
                            list.send(id, WindowCmd::Activate);
                        }
                    }
                    None => {
                        for w in &group {
                            list.send(w.id, c);
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            close_self(ctx);
        }
    }
}


// ---------------------------------------------------------------------------
// Taskbar options menu (right-click on empty taskbar)
// ---------------------------------------------------------------------------

struct TaskbarMenuApp {
    prefs: DesktopPrefs,
    close: PopupClose,
}

impl eframe::App for TaskbarMenuApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.close.check(ctx) {
            close_self(ctx);
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(200));
        let light = self.prefs.light();
        let left = self.prefs.taskbar_align == "left";
        let pinned = apps::load_pin_keys();
        let mut action: Option<String> = None;
        egui::CentralPanel::default()
            .frame(popup_frame())
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("taskbarmenu-scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Taskbar")
                                .size(11.0)
                                .color(self.prefs.accent)
                                .strong(),
                        );
                        ui.add_space(2.0);
                        let mut item = |ui: &mut egui::Ui, label: String, key: &str| {
                            if ui
                                .add_sized(
                                    [ui.available_width(), 28.0],
                                    egui::Button::new(RichText::new(label).size(12.5))
                                        .fill(Color32::TRANSPARENT)
                                        .rounding(Rounding::same(6.0)),
                                )
                                .clicked()
                            {
                                action = Some(key.to_string());
                            }
                        };
                        let mark = |on: bool| if on { "✓ " } else { "    " };
                        item(ui, format!("{}Light theme", mark(light)), "light");
                        item(ui, format!("{}Dark theme", mark(!light)), "dark");
                        ui.separator();
                        item(ui, format!("{}Centered alignment", mark(!left)), "center");
                        item(ui, format!("{}Left alignment", mark(left)), "left");
                        ui.separator();
                        ui.label(
                            RichText::new("Pin / unpin apps")
                                .size(11.0)
                                .color(pal().text_dim),
                        );
                        for app in APPS {
                            let slug = apps::app_slug(app.id);
                            let is_pinned = pinned.iter().any(|k| k == slug);
                            item(
                                ui,
                                format!("{}{}", mark(is_pinned), app.name),
                                &format!("pin:{slug}"),
                            );
                        }
                        ui.separator();
                        item(ui, "Taskbar settings…".to_string(), "settings");
                    });
            });
        if let Some(action) = action {
            match action.as_str() {
                "light" | "dark" => {
                    let mode = action.as_str();
                    system::set_setting("theme_mode", mode);
                    // Keep libadwaita apps (GNOME Software, Task Manager)
                    // in step right away; Settings does the full sync.
                    let scheme = if mode == "light" { "default" } else { "prefer-dark" };
                    match Command::new("gsettings")
                        .args(["set", "org.gnome.desktop.interface", "color-scheme", scheme])
                        .status()
                    {
                        Ok(st) if st.success() => {}
                        Ok(st) => eprintln!("infinity-panel: gsettings color-scheme failed: {st}"),
                        Err(e) => eprintln!("infinity-panel: cannot run gsettings: {e}"),
                    }
                }
                "center" | "left" => {
                    system::set_setting("taskbar_align", &action);
                }
                "settings" => {
                    apps::launch_settings_page("--personalization");
                }
                other => {
                    if let Some(slug) = other.strip_prefix("pin:") {
                        apps::toggle_pin_key(slug);
                    }
                }
            }
            close_self(ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// Window picker: all windows of one taskbar group
// ---------------------------------------------------------------------------

struct WindowPickApp {
    list: Option<WindowList>,
    key: String,
    title: String,
    desktops: Vec<DesktopApp>,
    prefs: DesktopPrefs,
    close: PopupClose,
}

impl WindowPickApp {
    fn new(_cc: &eframe::CreationContext<'_>, key: String) -> Self {
        let desktops = apps::scan_desktop_apps();
        let title = if let Some(id) = apps::app_from_slug_any(&key) {
            app_entry(id).name.to_string()
        } else if let Some(id) = key.strip_prefix("desktop:") {
            desktops
                .iter()
                .find(|d| d.id == id)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| id.to_string())
        } else if let Some(rest) = key.strip_prefix("win:") {
            rest.strip_prefix("title:").unwrap_or(rest).to_string()
        } else {
            "Windows".to_string()
        };
        Self {
            list: WindowList::start(),
            key,
            title,
            desktops,
            prefs: system::load_prefs(),
            close: PopupClose::new(),
        }
    }
}

impl eframe::App for WindowPickApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.close.check(ctx) {
            close_self(ctx);
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(150));
        let mut wins: Vec<WindowInfo> = Vec::new();
        if let Some(list) = &self.list {
            if let Ok(guard) = list.list.lock() {
                wins = guard
                    .iter()
                    .filter(|w| apps::key_matches_window(&self.key, w, &self.desktops))
                    .cloned()
                    .collect();
            }
        }
        let mut cmd: Option<(u64, WindowCmd)> = None;
        let mut close_popup = false;
        let accent = self.prefs.accent;
        let title = self.title.clone();
        egui::CentralPanel::default()
            .frame(popup_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&title).size(15.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            close_popup = true;
                        }
                    });
                });
                ui.label(
                    RichText::new(format!(
                        "{} open windows · click to switch",
                        wins.len()
                    ))
                    .size(11.0)
                    .color(pal().text_dim),
                );
                ui.add_space(4.0);
                let list_h = (ui.available_height() - 4.0).max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("windowpick-scroll")
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        if wins.is_empty() {
                            ui.label(
                                RichText::new("No open windows")
                                    .size(12.0)
                                    .color(pal().text_dim),
                            );
                        }
                        for w in &wins {
                            egui::Frame::none()
                                .fill(if w.activated {
                                    pal().elevated
                                } else {
                                    pal().surface
                                })
                                .rounding(Rounding::same(8.0))
                                .inner_margin(Margin::same(6.0))
                                .stroke(Stroke::new(
                                    1.0,
                                    if w.activated { accent } else { pal().border },
                                ))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let label: String = if w.title.chars().count() > 30 {
                                            let mut t: String =
                                                w.title.chars().take(29).collect();
                                            t.push('…');
                                            t
                                        } else {
                                            w.title.clone()
                                        };
                                        let btn = ui.add_sized(
                                            [ui.available_width() - 32.0, 26.0],
                                            egui::Button::new(
                                                RichText::new(label).size(12.5),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .rounding(Rounding::same(6.0)),
                                        );
                                        if btn.clicked() {
                                            cmd = Some((w.id, WindowCmd::Activate));
                                        }
                                        if btn.hovered() {
                                            btn.clone().on_hover_text(format!(
                                                "{}  ({})",
                                                w.title, w.app_id
                                            ));
                                        }
                                        btn.context_menu(|ui| {
                                            if ui.button("Switch to window").clicked() {
                                                cmd = Some((w.id, WindowCmd::Activate));
                                                ui.close_menu();
                                            }
                                            if ui.button("Minimize").clicked() {
                                                cmd = Some((w.id, WindowCmd::Minimize));
                                                ui.close_menu();
                                            }
                                            if ui
                                                .button(if w.maximized {
                                                    "Restore size"
                                                } else {
                                                    "Maximize"
                                                })
                                                .clicked()
                                            {
                                                cmd = Some((
                                                    w.id,
                                                    if w.maximized {
                                                        WindowCmd::Unmaximize
                                                    } else {
                                                        WindowCmd::Maximize
                                                    },
                                                ));
                                                ui.close_menu();
                                            }
                                            if ui.button("Close").clicked() {
                                                cmd = Some((w.id, WindowCmd::Close));
                                                ui.close_menu();
                                            }
                                        });
                                        if ui.small_button("✕").on_hover_text("Close window").clicked() {
                                            cmd = Some((w.id, WindowCmd::Close));
                                        }
                                    });
                                });
                            ui.add_space(5.0);
                        }
                    });
            });
        if let Some((id, c)) = cmd {
            if let Some(list) = &self.list {
                list.send(id, c);
                std::thread::sleep(Duration::from_millis(80));
            }
            // Closing one window keeps the picker open; switching closes it.
            if !matches!(c, WindowCmd::Close) {
                close_self(ctx);
            }
        }
        if close_popup {
            close_self(ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// Toast
// ---------------------------------------------------------------------------

struct ToastApp {
    msg: String,
    born: Instant,
    accent: Color32,
}

impl eframe::App for ToastApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.born.elapsed() > Duration::from_secs(4)
            || ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            close_self(ctx);
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(120));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(pal().elevated)
                    .inner_margin(Margin::symmetric(14.0, 8.0))
                    .stroke(Stroke::new(1.0, self.accent)),
            )
            .show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(&self.msg).size(12.5).color(pal().text));
                });
            });
    }
}

// ---------------------------------------------------------------------------
// This PC: disks and partitions
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct DriveInfo {
    kname: String,
    name: String,
    size: String,
    fstype: String,
    label: String,
    mountpoint: String,
    model: String,
    used_bytes: u64,
    total_bytes: u64,
}

fn drive_usage(mountpoint: &str) -> (u64, u64) {
    if mountpoint.is_empty() { return (0, 0); }
    let Ok(out) = Command::new("df").args(["-P", "-B1", mountpoint]).output() else { return (0,0) };
    let text = String::from_utf8_lossy(&out.stdout);
    if let Some(line) = text.lines().nth(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() >= 3 {
            return (f[2].parse().unwrap_or(0), f[1].parse().unwrap_or(0));
        }
    }
    (0, 0)
}

fn fmt_bytes(n: u64) -> String {
    const U: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = n as f64; let mut i = 0;
    while v >= 1024.0 && i < 4 { v /= 1024.0; i += 1; }
    format!("{v:.1} {}", U[i])
}

fn parse_lsblk_line(line: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key = line[key_start..i].to_string();
        i += 1;
        if i >= bytes.len() || bytes[i] != b'"' {
            continue;
        }
        i += 1;
        let mut value_bytes: Vec<u8> = Vec::new();
        while i < bytes.len() && bytes[i] != b'"' {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 1;
                match bytes[i] {
                    b'n' => value_bytes.push(b'\n'),
                    b't' => value_bytes.push(b'\t'),
                    other => value_bytes.push(other),
                }
            } else {
                value_bytes.push(bytes[i]);
            }
            i += 1;
        }
        i += 1;
        map.insert(key, String::from_utf8_lossy(&value_bytes).into_owned());
    }
    map
}

fn load_drives() -> Vec<DriveInfo> {
    let output = Command::new("lsblk")
        .args([
            "-P",
            "-o",
            "KNAME,NAME,TYPE,SIZE,FSTYPE,LABEL,MOUNTPOINT,MODEL",
        ])
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut drives = Vec::new();
    for line in text.lines() {
        let map = parse_lsblk_line(line);
        let kname = map.get("KNAME").cloned().unwrap_or_default();
        let kind = map.get("TYPE").cloned().unwrap_or_default();
        let fstype = map.get("FSTYPE").cloned().unwrap_or_default();
        let mountpoint = map.get("MOUNTPOINT").cloned().unwrap_or_default();
        if kname.is_empty() || kname.starts_with("loop") || kname.starts_with("zram") {
            continue;
        }
        if kname.starts_with("sr") || kname.starts_with("ram") {
            continue;
        }
        // Partitions are listed even when the filesystem is not recognised yet
        // (lsblk/udev can report an empty FSTYPE for a fresh USB or NTFS/exFAT
        // partition), so the user gets a clear error from udisksctl instead of
        // a silent "not found". Whole disks need a filesystem (superfloppy).
        if !(kind == "part" || (kind == "disk" && !fstype.is_empty())) {
            continue;
        }
        if matches!(
            fstype.as_str(),
            "squashfs"
                | "iso9660"
                | "udf"
                | "crypto_LUKS"
                | "swap"
                | "LVM2_member"
                | "linux_raid_member"
        ) {
            continue;
        }
        // udisks2 mounts removable media at /run/media/$USER/<label>; only
        // drop non-media /run paths. Root is kept as the System drive.
        if mountpoint.starts_with("/mnt/live")
            || (mountpoint.starts_with("/run") && !mountpoint.starts_with("/run/media/"))
            || mountpoint.starts_with("/sys")
            || mountpoint.starts_with("/proc")
        {
            continue;
        }
        let (used_bytes, total_bytes) = drive_usage(&mountpoint);
        drives.push(DriveInfo {
            used_bytes,
            total_bytes,
            kname,
            name: map.get("NAME").cloned().unwrap_or_default(),
            size: map.get("SIZE").cloned().unwrap_or_default(),
            fstype,
            label: map.get("LABEL").cloned().unwrap_or_default(),
            mountpoint,
            model: map.get("MODEL").cloned().unwrap_or_default().trim().to_string(),
        });
    }
    drives
}

/// Turn `udisksctl` stderr into a short, clear message for common failures.
fn udisks_error_message(action: &str, stderr: &str, stdout: &str) -> String {
    let raw = if stderr.trim().is_empty() {
        stdout.trim()
    } else {
        stderr.trim()
    };
    let low = raw.to_lowercase();
    if low.contains("busy") {
        return "The drive is busy. Close files and windows that use it, then try again."
            .to_string();
    }
    if low.contains("not authorized")
        || low.contains("permission denied")
        || low.contains("authentication")
    {
        return "Permission denied. The disk needs authorization (polkit) to mount."
            .to_string();
    }
    if low.contains("hibernat") || low.contains("fast startup") || low.contains("unsafe state") || low.contains("windows is hibernated") {
        return "This NTFS volume is in a Windows hibernation/fast-startup state. Shut Windows down fully (not hibernate), then try again.".to_string();
    }
    if low.contains("unknown filesystem")
        || low.contains("unsupported")
        || low.contains("not supported")
        || (low.contains("exfat") && low.contains("not"))
        || (low.contains("ntfs") && low.contains("not"))
    {
        return "Unsupported filesystem. NTFS needs ntfs-3g and exFAT needs exfatprogs."
            .to_string();
    }
    if low.contains("no such device") || low.contains("not found") {
        return "The partition is no longer connected. Press Refresh and try again.".to_string();
    }
    let first = raw.lines().next().unwrap_or("").trim();
    if first.is_empty() {
        format!("udisksctl {action} failed")
    } else {
        first.to_string()
    }
}

struct DrivesApp {
    drives: Vec<DriveInfo>,
    rx: Option<Receiver<Vec<DriveInfo>>>,
    action_rx: Option<Receiver<Result<String, String>>>,
    pending_open: bool,
    last_action: &'static str,
    message: Option<String>,
    close: PopupClose,
}

impl DrivesApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(load_drives());
        });
        Self {
            drives: Vec::new(),
            rx: Some(rx),
            action_rx: None,
            pending_open: false,
            last_action: "mount",
            message: None,
            close: PopupClose::new(),
        }
    }

    fn refresh(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(load_drives());
        });
        self.rx = Some(rx);
    }

    fn run_udisks(&mut self, action: &'static str, kname: &str, open_after: bool) {
        let device = if kname.starts_with("/dev/") {
            kname.to_string()
        } else {
            format!("/dev/{kname}")
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let output = Command::new("timeout")
                .args(["25", "udisksctl", action, "-b", &device])
                .env("LC_ALL", "C")
                .output();
            let result = match output {
                Ok(out) => {
                    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    if out.status.success() {
                        if action == "mount" {
                            let mountpoint = stdout
                                .rsplit(" at ")
                                .nth(1)
                                .map(|s| s.trim_end_matches('.').to_string())
                                .unwrap_or_default();
                            Ok(mountpoint)
                        } else {
                            Ok(String::new())
                        }
                    } else if out.status.code() == Some(124) {
                        Err("The drive did not respond in time. Try again.".to_string())
                    } else {
                        Err(udisks_error_message(action, &stderr, &stdout))
                    }
                }
                Err(e) => Err(format!("cannot run udisksctl: {e}")),
            };
            let _ = tx.send(result);
        });
        self.action_rx = Some(rx);
        self.pending_open = open_after;
        self.last_action = action;
        self.message = Some(if action == "mount" {
            "Mounting…".to_string()
        } else {
            "Unmounting…".to_string()
        });
    }
}

impl eframe::App for DrivesApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.close.check(ctx) {
            close_self(ctx);
            return;
        }
        if let Some(rx) = &self.rx {
            if let Ok(list) = rx.try_recv() {
                self.drives = list;
                self.rx = None;
            }
        }
        if let Some(rx) = &self.action_rx {
            if let Ok(result) = rx.try_recv() {
                self.action_rx = None;
                match result {
                    Ok(mountpoint) => {
                        if self.last_action == "mount" && self.pending_open && !mountpoint.is_empty() {
                            apps::launch_files(&mountpoint);
                            close_self(ctx);
                            return;
                        }
                        self.message = Some(match (self.last_action, mountpoint.is_empty()) {
                            ("mount", false) => format!("Mounted at {mountpoint}"),
                            ("mount", true) => "Mounted".to_string(),
                            _ => "Unmounted".to_string(),
                        });
                        self.refresh();
                    }
                    Err(err) => {
                        self.message = Some(err);
                        self.refresh();
                    }
                }
                self.pending_open = false;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(200));

        let mut mount: Option<(String, bool)> = None;
        let mut unmount: Option<String> = None;
        let mut open: Option<String> = None;
        let mut refresh = false;
        let mut close = false;

        egui::CentralPanel::default()
            .frame(popup_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("This PC").size(16.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            close = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("Disks and partitions on this computer")
                        .size(11.5)
                        .color(pal().text_dim),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Home folder").clicked() {
                        open = Some(system::home_dir());
                    }
                    if ui.button("Refresh").clicked() {
                        refresh = true;
                    }
                });
                if let Some(msg) = &self.message {
                    ui.label(RichText::new(msg).size(11.5).color(pal().text_dim));
                }
                ui.separator();
                let list_h = (ui.available_height() - 4.0).max(140.0);
                egui::ScrollArea::vertical()
                    .id_salt("drives-scroll")
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        if self.drives.is_empty() {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(if self.rx.is_some() {
                                    "Looking for disks…"
                                } else {
                                    "No other disks were found."
                                })
                                .color(pal().text_dim)
                                .size(12.0),
                            );
                        }
                        let busy = self.action_rx.is_some();
                        for d in &self.drives {
                            let title = if !d.label.is_empty() {
                                d.label.clone()
                            } else if !d.model.is_empty() {
                                d.model.clone()
                            } else {
                                d.name.clone()
                            };
                            egui::Frame::none()
                                .fill(pal().surface)
                                .rounding(Rounding::same(8.0))
                                .inner_margin(Margin::same(10.0))
                                .stroke(Stroke::new(1.0, pal().border))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&title).strong().size(13.0));
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(&d.size)
                                                        .size(11.5)
                                                        .color(pal().text_dim),
                                                );
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "/dev/{}  ·  {}",
                                            d.kname.trim_start_matches("/dev/"),
                                            if d.fstype.is_empty() {
                                                "unknown filesystem"
                                            } else {
                                                d.fstype.as_str()
                                            }
                                        ))
                                        .size(11.0)
                                        .color(pal().text_dim),
                                    );
                                    let mounted = !d.mountpoint.is_empty();
                                    ui.label(
                                        RichText::new(if mounted {
                                            format!("Mounted at {}", d.mountpoint)
                                        } else {
                                            "Not mounted".to_string()
                                        })
                                        .size(11.5)
                                        .color(if mounted {
                                            theme::ACCENT_CYAN
                                        } else {
                                            pal().text_dim
                                        }),
                                    );
                                    if d.total_bytes > 0 {
                                        let frac = d.used_bytes as f32 / d.total_bytes as f32;
                                        ui.add(egui::ProgressBar::new(frac.clamp(0.0, 1.0)).desired_height(8.0));
                                        ui.label(RichText::new(format!("{} free of {}", fmt_bytes(d.total_bytes.saturating_sub(d.used_bytes)), fmt_bytes(d.total_bytes))).size(11.0).color(pal().text_dim));
                                    }
                                    ui.horizontal(|ui| {
                                        if mounted {
                                            if ui.button("Open").clicked() {
                                                open = Some(d.mountpoint.clone());
                                            }
                                            if d.mountpoint != "/"
                                                && ui
                                                .add_enabled(!busy, egui::Button::new("Unmount"))
                                                .clicked()
                                            {
                                                unmount = Some(d.kname.clone());
                                            }
                                        } else {
                                            if ui
                                                .add_enabled(!busy, egui::Button::new("Mount"))
                                                .clicked()
                                            {
                                                mount = Some((d.kname.clone(), false));
                                            }
                                            if ui
                                                .add_enabled(
                                                    !busy,
                                                    egui::Button::new("Mount & Open"),
                                                )
                                                .clicked()
                                            {
                                                mount = Some((d.kname.clone(), true));
                                            }
                                        }
                                    });
                                });
                            ui.add_space(6.0);
                        }
                    });
            });

        if close {
            close_self(ctx);
        }
        if refresh {
            self.message = None;
            self.refresh();
        }
        if let Some(path) = open {
            apps::launch_files(&path);
            close_self(ctx);
        }
        if let Some(kname) = unmount {
            if self.action_rx.is_none() {
                self.run_udisks("unmount", &kname, false);
            }
        }
        if let Some((kname, open_after)) = mount {
            if self.action_rx.is_none() {
                self.run_udisks("mount", &kname, open_after);
            }
        }
    }
}

// ---------------------------------------------------------------------------

fn main() -> eframe::Result<()> {
    init_env();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("");
    match mode {
        "" => {
            let res = run_window(
                "Infinity Taskbar",
                "infinity-taskbar",
                [1366.0, TASKBAR_H],
                None,
                TaskbarApp::new,
            );
            eprintln!("infinity-panel: taskbar exited: {res:?}");
            res
        }
        "--start" => run_window(
            "Start",
            "infinity-start",
            [536.0, 486.0],
            Some("start"),
            StartApp::new,
        ),
        // Windows / Super key tap and W-space: open the Start menu, or close
        // it when it is already open.
        "--toggle-start" => {
            apps::toggle_popup("start", &["--start"]);
            Ok(())
        }
        "--quick" => run_window(
            "Quick settings",
            "infinity-quick",
            [344.0, 570.0],
            Some("quick"),
            QuickApp::new,
        ),
        "--network" => run_window(
            "Network & Wi-Fi",
            "infinity-network",
            [356.0, 438.0],
            Some("network"),
            NetworkApp::new,
        ),
        "--windowmenu" => {
            let app_id = args.get(1).cloned().unwrap_or_default();
            let title = args.get(2).cloned().unwrap_or_default();
            let pin_key = args.get(3).cloned().unwrap_or_default();
            let app_name = args.get(4).cloned().unwrap_or_default();
            run_window(
                "Window",
                "infinity-windowmenu",
                [232.0, 236.0],
                Some("windowmenu"),
                move |cc| WindowMenuApp::new(cc, app_id, title, pin_key, app_name),
            )
        }
        // Right-click on empty taskbar: theme/alignment/pin options. Shares
        // the windowmenu window rule and pid file.
        "--taskbarmenu" => run_window(
            "Taskbar",
            "infinity-windowmenu",
            [232.0, 236.0],
            Some("windowmenu"),
            |_cc| TaskbarMenuApp {
                prefs: system::load_prefs(),
                close: PopupClose::new(),
            },
        ),
        "--windowpick" => {
            let key = args.get(1).cloned().unwrap_or_default();
            run_window(
                "Windows",
                "infinity-windowpick",
                [360.0, 340.0],
                Some("windowpick"),
                move |cc| WindowPickApp::new(cc, key),
            )
        }
        "--toast" => {
            let msg = args.get(1..).map(|a| a.join(" ")).unwrap_or_default();
            let prefs = system::load_prefs();
            let accent = prefs.accent;
            run_window(
                "Infinity",
                "infinity-toast",
                [360.0, 54.0],
                None,
                move |_cc| ToastApp {
                    msg,
                    born: Instant::now(),
                    accent,
                },
            )
        }
        "--drives" => run_window(
            "This PC",
            "infinity-drives",
            [440.0, 460.0],
            Some("drives"),
            DrivesApp::new,
        ),
        other => {
            eprintln!("infinity-panel: unknown option {other}");
            Ok(())
        }
    }
}
