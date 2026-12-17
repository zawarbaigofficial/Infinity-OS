//! Infinity Store — native APT software store for Infinity OS (Ubuntu 26.04 LTS).
#![allow(float_literal_f32_fallback)]

use std::collections::HashSet;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use eframe::egui::{self, Color32, Margin, RichText, Rounding, Stroke, Widget};

use infinity_control::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Home,
    Search,
    Updates,
    Installed,
}

struct Featured {
    package: &'static str,
    category: &'static str,
    description: &'static str,
    color: Color32,
}

const FEATURED: &[Featured] = &[
    Featured {
        package: "brave-browser",
        category: "Internet",
        description: "Fast, private web browser. Already installed as the default browser.",
        color: Color32::from_rgb(0xFB, 0x54, 0x2B),
    },
    Featured {
        package: "wine",
        category: "Compatibility",
        description: "Run Windows applications on Wayland with XWayland.",
        color: Color32::from_rgb(0x8B, 0x2E, 0x5A),
    },
    Featured {
        package: "vlc",
        category: "Media",
        description: "Play music, videos, discs and streams.",
        color: Color32::from_rgb(0xF5, 0x8A, 0x1B),
    },
    Featured {
        package: "gimp",
        category: "Graphics",
        description: "Image editor for photos, icons and artwork.",
        color: Color32::from_rgb(0x5C, 0x8A, 0x3C),
    },
    Featured {
        package: "libreoffice",
        category: "Office",
        description: "Writer, Calc and Impress office suite.",
        color: Color32::from_rgb(0x2B, 0x7A, 0xB8),
    },
    Featured {
        package: "thunderbird",
        category: "Internet",
        description: "Email, calendar and news client.",
        color: Color32::from_rgb(0x2A, 0x5C, 0xA8),
    },
    Featured {
        package: "git",
        category: "Developer",
        description: "Distributed version control for source code.",
        color: Color32::from_rgb(0xE2, 0x4A, 0x2A),
    },
    Featured {
        package: "htop",
        category: "System",
        description: "Interactive process viewer for the terminal.",
        color: Color32::from_rgb(0x2E, 0x8B, 0x57),
    },
    Featured {
        package: "vim",
        category: "Developer",
        description: "Powerful text editor available in every terminal.",
        color: Color32::from_rgb(0x3D, 0x8B, 0x4A),
    },
    Featured {
        package: "transmission-gtk",
        category: "Internet",
        description: "Lightweight BitTorrent client.",
        color: Color32::from_rgb(0xC7, 0x3E, 0x3E),
    },
    Featured {
        package: "python3-pip",
        category: "Developer",
        description: "Install Python packages with pip.",
        color: Color32::from_rgb(0xF2, 0xC9, 0x4C),
    },
    Featured {
        package: "wireshark",
        category: "Network",
        description: "Network protocol analyzer.",
        color: Color32::from_rgb(0x1E, 0x7A, 0xA8),
    },
];

struct StoreApp {
    tab: Tab,
    query: String,
    results: Vec<(String, String)>,
    installed: HashSet<String>,
    log: String,
    job_rx: Option<Receiver<String>>,
    search_rx: Option<Receiver<Vec<(String, String)>>>,
    busy: bool,
    busy_label: String,
    status: String,
    search_note: String,
}

impl StoreApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let installed = installed_packages();
        Self {
            tab: Tab::Home,
            query: String::new(),
            results: Vec::new(),
            installed,
            log: String::new(),
            job_rx: None,
            search_rx: None,
            busy: false,
            busy_label: String::new(),
            status: String::new(),
            search_note: String::new(),
        }
    }

    fn start_job<F>(&mut self, label: &str, job: F)
    where
        F: FnOnce() -> String + Send + 'static,
    {
        if self.busy {
            return;
        }
        self.busy = true;
        self.busy_label = label.to_string();
        self.log = label.to_string();
        self.status.clear();
        self.job_rx = Some(run_background(job));
    }

    fn install(&mut self, package: &str) {
        if self.busy {
            return;
        }
        let pkg = package.to_string();
        self.start_job(&format!("Installing {pkg}..."), move || {
            let out = apt_command(&["install", "-y", &pkg]);
            format!("{out}\n\nFinished: {pkg}")
        });
    }

    fn remove(&mut self, package: &str) {
        if self.busy {
            return;
        }
        let pkg = package.to_string();
        self.start_job(&format!("Removing {pkg}..."), move || {
            let out = apt_command(&["remove", "-y", &pkg]);
            format!("{out}\n\nRemoved: {pkg}")
        });
    }

    fn search(&mut self) {
        let raw = self.query.trim().to_lowercase();
        let query: String = raw
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '+' || *c == '.')
            .take(40)
            .collect();
        if query.is_empty() {
            self.results.clear();
            self.search_note = "Type a package name or keyword.".to_string();
            return;
        }
        self.search_note = "Searching Ubuntu repositories...".to_string();
        self.results.clear();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let out = cmd_output("apt-cache", &["search", "--names-only", &query]);
            let mut list: Vec<(String, String)> = Vec::new();
            for line in out.lines() {
                if let Some((name, desc)) = line.split_once(" - ") {
                    if !name.contains(' ') {
                        list.push((name.trim().to_string(), desc.trim().to_string()));
                    }
                }
            }
            if list.len() < 12 {
                let broad = cmd_output("apt-cache", &["search", &query]);
                for line in broad.lines() {
                    if let Some((name, desc)) = line.split_once(" - ") {
                        if !name.contains(' ') && !list.iter().any(|(n, _)| n == name.trim()) {
                            list.push((name.trim().to_string(), desc.trim().to_string()));
                        }
                    }
                }
            }
            list.truncate(90);
            let _ = tx.send(list);
        });
        self.search_rx = Some(rx);
    }

    fn check_updates(&mut self) {
        self.start_job("Refreshing Ubuntu 26.04 LTS package lists...", || {
            let mut log = apt_command(&["update"]);
            log.push_str("\n\nUpgradable packages:\n");
            let list = cmd_output("apt", &["list", "--upgradable"]);
            if list.trim().is_empty() {
                log.push_str("Your system is up to date.");
            } else {
                log.push_str(&list);
            }
            log
        });
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.job_rx {
            if let Ok(result) = rx.try_recv() {
                self.log = result;
                self.job_rx = None;
                self.busy = false;
                self.status = "Done. Package state refreshed.".to_string();
                self.installed = installed_packages();
            }
        }
        if let Some(rx) = &self.search_rx {
            if let Ok(list) = rx.try_recv() {
                self.search_rx = None;
                self.search_note = if list.is_empty() {
                    "No packages found. Run Check for updates first, or try another name.".to_string()
                } else {
                    format!("{} packages found", list.len())
                };
                self.results = list;
            }
        }
    }

    fn package_row(&mut self, ui: &mut egui::Ui, name: &str, desc: &str, color: Color32) {
        egui::Frame::none()
            .fill(SURFACE)
            .rounding(Rounding::same(9.0))
            .stroke(Stroke::new(1.0, BORDER))
            .inner_margin(Margin::symmetric(14.0, 10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let initial = name
                        .chars()
                        .find(|c| c.is_ascii_alphanumeric())
                        .map(|c| c.to_ascii_uppercase().to_string())
                        .unwrap_or_else(|| "?".to_string());
                    let (icon_rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(38.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(icon_rect, Rounding::same(9.0), color);
                    ui.painter().text(
                        icon_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        initial,
                        egui::FontId::proportional(19.0),
                        Color32::WHITE,
                    );
                    ui.vertical(|ui| {
                        ui.label(RichText::new(name).size(14.0).strong());
                        ui.label(RichText::new(desc).size(11.5).color(TEXT_DIM));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.installed.contains(name) {
                            if ui
                                .add_enabled(
                                    !self.busy,
                                    egui::Button::new("Remove").fill(ELEVATED),
                                )
                                .clicked()
                            {
                                self.remove(name);
                            }
                            ui.label(RichText::new("Installed").color(Color32::from_rgb(0x7D, 0xE8, 0xA8)));
                        } else if ui
                            .add_enabled(
                                !self.busy,
                                egui::Button::new(RichText::new("Install").strong())
                                    .fill(ACCENT_BLUE),
                            )
                            .clicked()
                        {
                            self.install(name);
                        }
                    });
                });
            });
        ui.add_space(8.0);
    }

    fn draw_home(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Featured applications").size(20.0).strong());
        ui.label(
            RichText::new(format!(
                "Installed from Ubuntu 26.04 LTS (resolute) repositories · {}",
                os_pretty_name()
            ))
            .color(TEXT_DIM)
            .size(12.0),
        );
        ui.add_space(10.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for app in FEATURED {
                    self.package_row(ui, app.package, &format!("{} · {}", app.category, app.description), app.color);
                }
            });
    }

    fn draw_search(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Search Ubuntu packages").size(20.0).strong());
        ui.label(
            RichText::new("Search thousands of applications from the Ubuntu 26.04 LTS archive.")
                .color(TEXT_DIM)
                .size(12.0),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("App name or keyword, for example: music, editor, game")
                    .desired_width(460.0),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.search();
            }
            if primary_button(ui, "Search", !self.query.trim().is_empty()) {
                self.search();
            }
        });
        if !self.search_note.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(&self.search_note).size(11.5).color(TEXT_DIM));
        }
        ui.add_space(8.0);
        let results = self.results.clone();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, (name, desc)) in results.iter().enumerate() {
                    let color = palette_color(i);
                    self.package_row(ui, name, desc, color);
                }
            });
    }

    fn draw_updates(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Ubuntu updates").size(20.0).strong());
        ui.label(
            RichText::new("Updates come from Ubuntu 26.04 LTS (resolute), updates and security repositories.")
                .color(TEXT_DIM)
                .size(12.0),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if primary_button(ui, "Check for updates", !self.busy) {
                self.check_updates();
            }
            if button(ui, "Install all updates") {
                self.start_job("Installing all available updates...", || {
                    let mut log = apt_command(&["update"]);
                    log.push_str("\n\n");
                    log.push_str(&apt_command(&["-y", "upgrade"]));
                    log
                });
            }
        });
        ui.add_space(10.0);
        let log = self.log.clone();
        egui::Frame::none()
            .fill(Color32::from_rgb(0x0B, 0x0E, 0x15))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(log).monospace().size(11.5).color(TEXT))
                            .wrap(),
                    );
                });
            });
    }

    fn draw_installed(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Installed packages").size(20.0).strong());
        ui.label(
            RichText::new(format!("{} packages installed with APT/dpkg.", self.installed.len()))
                .color(TEXT_DIM)
                .size(12.0),
        );
        ui.add_space(10.0);
        let installed = self.installed.clone();
        let mut names: Vec<&String> = installed.iter().collect();
        names.sort();
        let mut to_remove: Option<String> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for name in names {
                egui::Frame::none()
                    .fill(SURFACE)
                    .rounding(Rounding::same(7.0))
                    .inner_margin(Margin::symmetric(12.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(name).monospace().size(12.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add_enabled(!self.busy, egui::Button::new("Remove").fill(ELEVATED)).clicked() {
                                    to_remove = Some(name.clone());
                                }
                            });
                        });
                    });
                ui.add_space(4.0);
            }
        });
        if let Some(pkg) = to_remove {
            self.remove(&pkg);
        }
    }
}

fn palette_color(i: usize) -> Color32 {
    let colors = [
        Color32::from_rgb(0x2B, 0x7A, 0xB8),
        Color32::from_rgb(0x8B, 0x5C, 0xF6),
        Color32::from_rgb(0x2E, 0x8B, 0x57),
        Color32::from_rgb(0xC7, 0x5A, 0x3E),
        Color32::from_rgb(0x1E, 0x8F, 0xA6),
        Color32::from_rgb(0xA8, 0x4E, 0x8A),
    ];
    colors[i % colors.len()]
}

impl eframe::App for StoreApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        ctx.request_repaint_after(Duration::from_millis(250));

        egui::TopBottomPanel::top("store-header")
            .exact_height(68.0)
            .frame(
                egui::Frame::none()
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(18.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    egui::Image::new(egui::include_image!(
                        "../assets/store.png"
                    ))
                    .fit_to_exact_size(egui::Vec2::splat(38.0))
                    .rounding(Rounding::same(9.0))
                    .ui(ui);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Infinity Store").size(19.0).strong());
                        ui.label(
                            RichText::new("Ubuntu 26.04 LTS apps and updates")
                                .size(11.0)
                                .color(TEXT_DIM),
                        );
                    });
                    ui.add_space(18.0);
                    for (tab, label) in [
                        (Tab::Home, "Home"),
                        (Tab::Search, "Search"),
                        (Tab::Updates, "Updates"),
                        (Tab::Installed, "Installed"),
                    ] {
                        let selected = self.tab == tab;
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).size(13.5))
                                    .fill(if selected {
                                        Color32::from_rgb(0x2A, 0x36, 0x52)
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .rounding(Rounding::same(7.0)),
                            )
                            .clicked()
                        {
                            self.tab = tab;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.busy {
                            ui.label(RichText::new(&self.busy_label).size(11.5).color(ACCENT));
                        } else if !self.status.is_empty() {
                            ui.label(RichText::new(&self.status).size(11.5).color(TEXT_DIM));
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(CANVAS)
                    .inner_margin(Margin::symmetric(22.0, 18.0)),
            )
            .show(ctx, |ui| {
                if self.busy && self.tab != Tab::Updates {
                    egui::Frame::none()
                        .fill(Color32::from_rgb(0x1D, 0x2B, 0x40))
                        .rounding(Rounding::same(7.0))
                        .inner_margin(Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&self.busy_label).color(ACCENT));
                        });
                    ui.add_space(8.0);
                }
                match self.tab {
                    Tab::Home => self.draw_home(ui),
                    Tab::Search => self.draw_search(ui),
                    Tab::Updates => self.draw_updates(ui),
                    Tab::Installed => self.draw_installed(ui),
                }
            });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Infinity Store")
            .with_app_id("infinity-store")
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Infinity Store",
        options,
        Box::new(|cc| Ok(Box::new(StoreApp::new(cc)))),
    )
}
