//! infinity-desktop — the native Infinity OS desktop shell.
//!
//! A real Rust desktop (egui/eframe on Wayland): paints the wallpaper, the top
//! bar with clock and battery, the desktop shortcuts and the bottom dock, and
//! launches the native Infinity OS apps (CrateFiles, ForgeTerm, Horizon
//! Browser, Mission Center) and the wofi app launcher.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Stroke, Vec2};

const ACCENT: Color32 = Color32::from_rgb(96, 165, 250);
const BG_TOP: Color32 = Color32::from_rgb(15, 23, 42);
const BG_BOTTOM: Color32 = Color32::from_rgb(2, 6, 23);
const PANEL: Color32 = Color32::from_rgba_premultiplied(20, 26, 40, 235);
const TEXT: Color32 = Color32::from_rgb(241, 245, 249);
const MUTED: Color32 = Color32::from_rgb(148, 163, 184);

/// Log to stdout and to the serial console so QEMU/CI can see desktop state.
fn log(msg: &str) {
    let line = format!("infinity-desktop: {msg}");
    println!("{line}");
    if let Ok(mut tty) = fs::OpenOptions::new().append(true).open("/dev/ttyS0") {
        let _ = writeln!(tty, "{line}");
    }
}

enum AppId {
    Files,
    Terminal,
    Browser,
    Monitor,
    Launcher,
    Settings,
}

struct AppEntry {
    id: AppId,
    name: &'static str,
    badge: &'static str,
    color: Color32,
}

const APPS: &[AppEntry] = &[
    AppEntry { id: AppId::Files, name: "CrateFiles", badge: "CF", color: Color32::from_rgb(37, 99, 235) },
    AppEntry { id: AppId::Terminal, name: "ForgeTerm", badge: ">_", color: Color32::from_rgb(22, 163, 74) },
    AppEntry { id: AppId::Browser, name: "Horizon Browser", badge: "HB", color: Color32::from_rgb(217, 70, 239) },
    AppEntry { id: AppId::Monitor, name: "Mission Center", badge: "MC", color: Color32::from_rgb(234, 88, 12) },
    AppEntry { id: AppId::Launcher, name: "All Applications", badge: "::", color: Color32::from_rgb(71, 85, 105) },
    AppEntry { id: AppId::Settings, name: "System Settings", badge: "ST", color: Color32::from_rgb(8, 145, 178) },
];

fn launch(id: &AppId) {
    let mut cmd = match id {
        AppId::Files => {
            let mut c = Command::new("cratefiles");
            c.arg("/home/live");
            c
        }
        AppId::Terminal => Command::new("forgeterm"),
        AppId::Browser => Command::new("horizon-browser"),
        AppId::Monitor => Command::new("missioncenter"),
        AppId::Launcher => {
            let mut c = Command::new("wofi");
            c.args(["--show", "drun", "--style", "/home/live/.config/wofi/style.css", "--conf", "/home/live/.config/wofi/config"]);
            c
        }
        AppId::Settings => {
            let mut c = Command::new("sh");
            c.args([
                "-c",
                "wofi --show drun --style /home/live/.config/wofi/style.css --conf /home/live/.config/wofi/config 2>/dev/null || cratefiles /home/live",
            ]);
            c
        }
    };
    match cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(_) => log(&format!("launched {}", app_name(id))),
        Err(err) => log(&format!("launch failed for {}: {err}", app_name(id))),
    }
}

fn app_name(id: &AppId) -> &'static str {
    match id {
        AppId::Files => "cratefiles",
        AppId::Terminal => "forgeterm",
        AppId::Browser => "horizon-browser",
        AppId::Monitor => "missioncenter",
        AppId::Launcher => "wofi",
        AppId::Settings => "settings",
    }
}

fn power_off() {
    log("power off requested");
    unsafe {
        libc::sync();
        libc::reboot(libc::RB_POWER_OFF);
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

fn clock_text() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Local time is UTC on the live image unless the RTC is set.
    let hh = (secs / 3600) % 24;
    let mm = (secs / 60) % 60;
    format!("{hh:02}:{mm:02}")
}

struct DesktopApp {
    launcher_open: bool,
    clock: String,
    battery: Option<u32>,
    last_tick: u64,
}

impl DesktopApp {
    fn new() -> Self {
        Self {
            launcher_open: false,
            clock: clock_text(),
            battery: battery_percent(),
            last_tick: 0,
        }
    }

    fn paint_wallpaper(&self, painter: &egui::Painter, rect: Rect) {
        let mut mesh = egui::Mesh::default();
        let top = rect.left_top();
        let bottom = rect.left_bottom();
        mesh.colored_vertex(top, BG_TOP);
        mesh.colored_vertex(rect.right_top(), Color32::from_rgb(30, 41, 59));
        mesh.colored_vertex(bottom, BG_BOTTOM);
        mesh.colored_vertex(rect.right_bottom(), Color32::from_rgb(15, 23, 42));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 3, 2);
        painter.add(egui::Shape::mesh(mesh));

        // Soft blue glow, like the "Alpine Obsidian" wallpaper in the design.
        let center = Pos2::new(rect.width() * 0.68, rect.height() * 0.42);
        painter.circle_filled(center, rect.height() * 0.42, Color32::from_rgba_unmultiplied(59, 130, 246, 28));
        painter.circle_filled(
            Pos2::new(rect.width() * 0.2, rect.height() * 0.78),
            rect.height() * 0.34,
            Color32::from_rgba_unmultiplied(139, 92, 246, 20),
        );
    }

    fn app_tile(ui: &mut egui::Ui, app: &AppEntry, size: f32) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
        let painter = ui.painter();
        let hovered = resp.hovered();
        painter.rect_filled(
            rect,
            Rounding::same(12),
            if hovered { Color32::from_rgba_unmultiplied(255, 255, 255, 30) } else { Color32::TRANSPARENT },
        );
        let inner = rect.shrink(size * 0.14);
        painter.rect_filled(inner, Rounding::same(14), app.color);
        painter.text(
            inner.center(),
            Align2::CENTER_CENTER,
            app.badge,
            FontId::proportional(size * 0.36),
            Color32::WHITE,
        );
        resp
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
            self.clock = clock_text();
            self.battery = battery_percent();
        }
        ctx.request_repaint_after(Duration::from_secs(1));

        let screen = ctx.screen_rect();
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let full = ui.max_rect();
                self.paint_wallpaper(ui.painter(), full);

                // Clicking the desktop closes the launcher.
                let bg = ui.interact(full, egui::Id::new("desktop-bg"), egui::Sense::click());
                if bg.clicked() {
                    self.launcher_open = false;
                }

                // ----- Top bar -----
                let bar_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), 40.0));
                ui.painter().rect_filled(bar_rect, Rounding::ZERO, PANEL);
                ui.painter().hline(
                    bar_rect.x_range(),
                    bar_rect.bottom(),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
                );
                let mut bar_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(bar_rect.shrink2(Vec2::new(12.0, 4.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                bar_ui.style_mut().visuals.button_frame = false;
                let start = bar_ui.add(
                    egui::Button::new(RichText::new("∞  Infinity OS").color(TEXT).size(14.0).strong()),
                );
                if start.clicked() {
                    self.launcher_open = !self.launcher_open;
                }
                bar_ui.add_space(12.0);
                bar_ui.label(RichText::new("Desktop").color(MUTED).size(12.0));

                bar_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let power = ui.add(egui::Button::new(RichText::new("⏻").color(TEXT).size(16.0)));
                    if power.clicked() {
                        power_off();
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new(self.clock.clone()).color(TEXT).size(14.0).strong());
                    ui.add_space(10.0);
                    let battery_text = match self.battery {
                        Some(p) => format!("Battery {p}%"),
                        None => "AC Power".to_string(),
                    };
                    ui.label(RichText::new(battery_text).color(MUTED).size(12.0));
                    ui.add_space(10.0);
                    ui.label(RichText::new("Wi-Fi  •  Sound").color(MUTED).size(12.0));
                });

                // ----- Desktop shortcuts (left column) -----
                let mut icons_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            Pos2::new(full.left() + 14.0, bar_rect.bottom() + 18.0),
                            Vec2::new(104.0, full.height() - 170.0),
                        ))
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                icons_ui.spacing_mut().item_spacing.y = 14.0;
                for app in APPS.iter().take(5) {
                    let resp = Self::app_tile(&mut icons_ui, app, 46.0);
                    if resp.clicked() {
                        self.launcher_open = false;
                        launch(&app.id);
                    }
                    icons_ui.label(RichText::new(app.name).color(TEXT).size(11.0));
                }

                // ----- Launcher popover -----
                if self.launcher_open {
                    let launcher_rect = Rect::from_min_size(
                        Pos2::new(full.left() + 14.0, bar_rect.bottom() + 10.0),
                        Vec2::new(260.0, 300.0),
                    );
                    ui.painter().rect_filled(
                        launcher_rect,
                        Rounding::same(12),
                        Color32::from_rgba_premultiplied(17, 24, 39, 248),
                    );
                    ui.painter().rect_stroke(
                        launcher_rect,
                        Rounding::same(12),
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26)),
                    );
                    let mut l_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(launcher_rect.shrink(10.0))
                            .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    );
                    l_ui.label(RichText::new("Applications · x86_64 Live Session").color(MUTED).size(11.0));
                    l_ui.add_space(6.0);
                    for app in APPS {
                        let resp = l_ui.add(
                            egui::Button::new(RichText::new(format!("{}   {}", app.badge, app.name)).color(TEXT).size(13.0))
                                .fill(Color32::TRANSPARENT),
                        );
                        if resp.clicked() {
                            self.launcher_open = false;
                            launch(&app.id);
                        }
                    }
                }

                // ----- Bottom dock -----
                let dock_w = (APPS.len() as f32) * 58.0 + 24.0;
                let dock_rect = Rect::from_min_size(
                    Pos2::new(full.center().x - dock_w / 2.0, full.bottom() - 76.0),
                    Vec2::new(dock_w, 62.0),
                );
                ui.painter().rect_filled(
                    dock_rect,
                    Rounding::same(18),
                    Color32::from_rgba_premultiplied(15, 23, 42, 225),
                );
                ui.painter().rect_stroke(
                    dock_rect,
                    Rounding::same(18),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30)),
                );
                let mut dock_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(dock_rect.shrink2(Vec2::new(12.0, 9.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                dock_ui.spacing_mut().item_spacing.x = 6.0;
                for app in APPS {
                    let resp = Self::app_tile(&mut dock_ui, app, 44.0);
                    if resp.clicked() {
                        self.launcher_open = false;
                        launch(&app.id);
                    }
                    if resp.hovered() {
                        resp.on_hover_text(app.name);
                    }
                }
            });
    }
}

fn main() -> eframe::Result<()> {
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
        Box::new(|_cc| {
            log("native desktop ready");
            Ok(Box::new(DesktopApp::new()))
        }),
    )
}
