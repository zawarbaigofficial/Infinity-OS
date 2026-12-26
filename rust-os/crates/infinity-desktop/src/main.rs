// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! infinity-desktop — the Infinity OS desktop background.
//!
//! This window draws the wallpaper, the desktop shortcuts and the desktop
//! context menu. It is a fullscreen, borderless window that labwc keeps in the
//! **always-on-bottom** layer (window rule `infinity-desktop`), so application
//! windows always show above it and clicking the desktop never raises it over
//! an app. The taskbar, Start menu and panels live in separate always-on-top
//! windows (`infinity-panel`), and labwc reserves the bottom strip with a
//! margin so maximized windows never cover the taskbar.
#![allow(float_literal_f32_fallback)]

use infinity_desktop::apps::{
    app_entry, app_from_slug, app_slug, icon_px, launch_external, launch_settings_page,
    paint_icon, paint_label_shadow, AppEntry, AppId, DESKTOP_APPS, TASKBAR_H,
};
use infinity_desktop::icons::{self, IconSet};
use infinity_desktop::system::{self, DesktopPrefs};
use infinity_desktop::theme;
use infinity_desktop::log as app_log;

use std::fs;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Color32, FontId, Pos2, Rect, RichText, Rounding, Stroke, Vec2,
};

/// Log to stdout and the serial console so QEMU/CI can see desktop state.
fn log(msg: &str) {
    let line = format!("infinity-desktop: {msg}");
    println!("{line}");
    if let Ok(mut tty) = fs::OpenOptions::new().append(true).open("/dev/ttyS0") {
        use std::io::Write;
        let _ = writeln!(tty, "{line}");
    }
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

/// Desktop icon grid: column-major, always above the taskbar strip.
struct Grid {
    left: f32,
    top: f32,
    rows: usize,
    cols: usize,
    cell_w: f32,
    cell_h: f32,
}

impl Grid {
    fn new(screen: Rect, count: usize) -> Self {
        // Leave a margin on every side and keep the last icon row (including
        // a two-line label) clear of the taskbar strip.
        let left = screen.left() + 20.0;
        let top = screen.top() + 24.0;
        let cell_w = 116.0;
        let cell_h = 120.0;
        let avail_h = (screen.height() - TASKBAR_H - 24.0 - 20.0).max(cell_h);
        let rows = ((avail_h / cell_h).floor() as usize).max(1);
        let cols = ((count + rows - 1) / rows).max(1);
        Self {
            left,
            top,
            rows,
            cols,
            cell_w,
            cell_h,
        }
    }

    fn rect(&self, slot: usize) -> Rect {
        let col = slot / self.rows;
        let row = slot % self.rows;
        Rect::from_min_size(
            Pos2::new(
                self.left + col as f32 * self.cell_w,
                self.top + row as f32 * self.cell_h,
            ),
            Vec2::new(100.0, 104.0),
        )
    }

    fn slot_at(&self, p: Pos2) -> usize {
        let col = ((p.x - self.left) / self.cell_w).floor() as i32;
        let row = ((p.y - self.top) / self.cell_h).floor() as i32;
        let col = col.clamp(0, self.cols as i32 - 1) as usize;
        let row = row.clamp(0, self.rows as i32 - 1) as usize;
        col * self.rows + row
    }
}

struct DesktopApp {
    prefs: DesktopPrefs,
    selected_icon: Option<AppId>,
    select_all: bool,
    context_menu: Option<(Pos2, Option<AppId>)>,
    last_tick: u64,
    applied_scale: f32,
    toast: Option<(String, Instant)>,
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
        Self {
            icon_order: load_icon_order(),
            drag_icon: None,
            icons: IconSet::new(),
            prefs,
            selected_icon: None,
            select_all: false,
            context_menu: None,
            last_tick: 0,
            applied_scale,
            toast: None,
        }
    }

    fn show_toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_string(), Instant::now()));
    }

    fn open_app(&mut self, ctx: &egui::Context, id: AppId) {
        if id == AppId::Screenshot {
            launch_external(id);
            self.show_toast("Screenshot saved in Pictures");
            return;
        }
        if launch_external(id) {
            app_log(&format!("Opening {}", app_entry(id).name));
        } else if id != AppId::Network {
            self.show_toast(&format!("Could not open {}", app_entry(id).name));
        }
        let _ = ctx;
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
        bloom(painter, Pos2::new(rect.left() + w * 0.66, rect.top() + h * 0.50), h * 0.56, c1, 14);
        bloom(painter, Pos2::new(rect.left() + w * 0.80, rect.top() + h * 0.72), h * 0.36, c2, 10);
        bloom(painter, Pos2::new(rect.left() + w * 0.20, rect.top() + h * 0.94), h * 0.42, c3, 10);
        bloom(painter, Pos2::new(rect.left() + w * 0.30, rect.top() + h * 0.20), h * 0.28, c1, 8);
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
            Pos2::new(rect.center().x, rect.top() + 30.0),
            Vec2::splat(54.0),
        );
        let tex = self
            .icons
            .texture(ui.ctx(), app.icon, icon_px(ui.ctx(), icon_rect));
        paint_icon(ui, icon_rect, tex.as_ref(), app.icon);
        // Soft dark pill + shadow so white labels stay readable on bright
        // wallpapers (for example Sunset). Long names wrap to a second line
        // inside the cell instead of being clipped.
        let label_font = FontId::proportional(11.5);
        let galley = painter.layout(
            app.name.to_string(),
            label_font,
            Color32::WHITE,
            rect.width() - 10.0,
        );
        let label_pos = Pos2::new(
            rect.center().x,
            rect.bottom() - 8.0 - galley.size().y * 0.5,
        );
        let pill = Rect::from_center_size(
            label_pos,
            Vec2::new(
                (galley.size().x + 12.0).min(rect.width() + 4.0),
                galley.size().y + 4.0,
            ),
        );
        painter.rect_filled(pill, Rounding::same(5.0), Color32::from_black_alpha(130));
        let text_top_left = label_pos - galley.size() * 0.5;
        painter.galley(
            text_top_left + Vec2::new(0.0, 1.0),
            galley.clone(),
            Color32::from_black_alpha(190),
        );
        painter.galley(text_top_left, galley, Color32::from_rgb(0xF4, 0xF7, 0xFD));
        if resp.clicked() {
            self.context_menu = None;
            self.selected_icon = Some(app.id);
            self.select_all = false;
            self.open_app(ctx, app.id);
        }
        if resp.secondary_clicked() {
            let pos = ui.ctx().input(|i| i.pointer.interact_pos()).unwrap_or(rect.center());
            self.context_menu = Some((pos, Some(app.id)));
            self.selected_icon = Some(app.id);
            self.select_all = false;
        }
        if hovered {
            resp.on_hover_text(app.subtitle);
        }
    }

    fn draw_desktop_icons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, screen: Rect) {
        let order = self.icon_order.clone();
        let grid = Grid::new(screen, order.len());
        let dragging = self.drag_icon;
        for (slot, id) in order.iter().enumerate() {
            let app = app_entry(*id);
            let rect = grid.rect(slot);
            // Hide the source icon while it is dragged; a floating copy
            // follows the pointer below.
            if dragging != Some(*id) {
                self.desktop_icon(ui, ctx, app, rect);
            }
        }

        // Drag-and-drop reorder: drag a desktop icon onto another grid slot.
        if let Some(drag_id) = self.drag_icon {
            let pointer = ctx.input(|i| i.pointer.latest_pos());
            if let Some(p) = pointer {
                let app = app_entry(drag_id);
                let ghost = Rect::from_center_size(p, Vec2::new(96.0, 96.0));
                ui.painter()
                    .rect_filled(ghost, Rounding::same(10.0), Color32::from_black_alpha(120));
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
            let released = ctx.input(|i| i.pointer.any_released());
            if released {
                if let Some(p) = pointer {
                    let len = self.icon_order.len();
                    if len > 0 {
                        let slot = grid.slot_at(p).min(len - 1);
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
                }
                self.drag_icon = None;
            }
        }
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
                            item(ui, "Change wallpaper", "wallpaper");
                            item(ui, "Display settings", "settings");
                            item(ui, "Take screenshot", "screenshot");
                            item(ui, "This PC (disks)", "drives");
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
                    launch_external(AppId::Terminal);
                }
                "wallpaper" => {
                    if launch_settings_page("--personalization") {
                        self.show_toast("Opening wallpaper settings…");
                    }
                }
                "settings" => {
                    launch_external(AppId::Settings);
                }
                "screenshot" => {
                    launch_external(AppId::Screenshot);
                    self.show_toast("Screenshot saved in Pictures");
                }
                "drives" => {
                    launch_external(AppId::ThisPc);
                }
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
        if now != self.last_tick {
            self.last_tick = now;
            self.prefs = system::load_prefs();
            let scale = (self.prefs.ui_scale as f32 / 100.0).clamp(0.75, 2.0);
            if (self.applied_scale - scale).abs() > 0.001 {
                ctx.set_zoom_factor(scale);
                self.applied_scale = scale;
            }
        }
        if let Some((_, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }
        // Repaint once a second to pick up wallpaper, accent and scale changes
        // from Infinity Settings. When idle, CPU use stays low.
        ctx.request_repaint_after(Duration::from_secs(1));

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                self.paint_wallpaper(ctx, ui.painter(), screen);

                // Clicking the desktop closes the context menu and clears the
                // selection. Right-clicking opens the desktop menu.
                let bg = ui.interact(screen, egui::Id::new("desktop-bg"), egui::Sense::click());
                if bg.clicked() {
                    self.context_menu = None;
                    self.selected_icon = None;
                    self.select_all = false;
                }
                if bg.secondary_clicked() {
                    let pos = ctx
                        .input(|i| i.pointer.interact_pos())
                        .unwrap_or_else(|| Pos2::new(screen.center().x, screen.center().y));
                    self.context_menu = Some((pos, None));
                    self.selected_icon = None;
                    self.select_all = false;
                }

                self.draw_desktop_icons(ui, ctx, screen);
            });

        // Context menu floats above the desktop icons.
        self.draw_context_menu(ctx, ctx.screen_rect());

        // Small desktop toast (for example after moving an icon).
        if let Some((msg, _)) = &self.toast {
            let msg = msg.clone();
            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("desktop-toast"))
                .order(egui::Order::Tooltip)
                .fixed_pos(Pos2::new(
                    screen.right() - 330.0,
                    screen.bottom() - TASKBAR_H - 74.0,
                ))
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

fn main() -> eframe::Result<()> {
    // Make sure every shell spawned in a terminal tab sees a color-capable TERM.
    if std::env::var("TERM").map(|t| t.is_empty() || t == "dumb").unwrap_or(true) {
        std::env::set_var("TERM", "xterm-256color");
    }
    if std::env::var("SHELL").map(|s| s.is_empty()).unwrap_or(true) {
        std::env::set_var("SHELL", "/bin/bash");
    }
    // Borderless background window sized to the output by labwc's
    // `infinity-desktop` window rule (MoveTo/ResizeTo), which also puts it
    // in the always-on-bottom layer so every app window (and the taskbar)
    // is always above it. It is deliberately NOT a fullscreen window: a
    // fullscreen surface can cover the taskbar strip if the always-on-top
    // toggle ever flips. The bottom strip is reserved for the taskbar via
    // the labwc `<margin>` setting.
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Infinity OS Desktop")
            .with_app_id("infinity-desktop")
            .with_decorations(false)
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
