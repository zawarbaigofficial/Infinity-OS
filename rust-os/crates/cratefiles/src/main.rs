//! CrateFiles — the Infinity OS file manager.
//!
//! Layout and behaviour follow the rustyfiles model (tabs, two panes, a quick
//! preview, places, filter and sorting), rebuilt on egui so it runs on Linux.
//! The upstream rustyfiles interface is Windows/macOS only (Win32/COM + GPUI).

use eframe::egui;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortMode {
    Name,
    Size,
    Modified,
}

impl SortMode {
    fn label(self) -> &'static str {
        match self {
            SortMode::Name => "Name",
            SortMode::Size => "Size",
            SortMode::Modified => "Modified",
        }
    }
    fn next(self) -> Self {
        match self {
            SortMode::Name => SortMode::Size,
            SortMode::Size => SortMode::Modified,
            SortMode::Modified => SortMode::Name,
        }
    }
}

struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: u64,
    modified: Option<SystemTime>,
}

fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[0])
    } else {
        format!("{:.1} {}", value, UNITS[unit])
    }
}

fn format_time(time: Option<SystemTime>) -> String {
    let Some(time) = time else {
        return String::from("-");
    };
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    // Civil-from-days conversion (Howard Hinnant), no chrono dependency.
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (hours, minutes) = (rem / 3600, (rem % 3600) / 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", year, m, d, hours, minutes)
}

fn read_entries(dir: &Path, show_hidden: bool, sort: SortMode, filter: &str) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let needle = filter.trim().to_lowercase();
    let mut entries: Vec<Entry> = read
        .flatten()
        .filter_map(|item| {
            let name = item.file_name().to_string_lossy().into_owned();
            if !show_hidden && name.starts_with('.') {
                return None;
            }
            if !needle.is_empty() && !name.to_lowercase().contains(&needle) {
                return None;
            }
            let meta = fs::symlink_metadata(item.path()).ok();
            let is_dir = meta
                .as_ref()
                .map(|m| m.is_dir() || (m.file_type().is_symlink() && item.path().is_dir()))
                .unwrap_or(false);
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified = meta.as_ref().and_then(|m| m.modified().ok());
            Some(Entry {
                name,
                path: item.path(),
                is_dir,
                size,
                modified,
            })
        })
        .collect();

    match sort {
        SortMode::Name => entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        SortMode::Size => entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| b.size.cmp(&a.size))
                .then_with(|| a.name.cmp(&b.name))
        }),
        SortMode::Modified => entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| b.modified.cmp(&a.modified))
                .then_with(|| a.name.cmp(&b.name))
        }),
    }
    entries
}

struct Pane {
    dir: PathBuf,
    entries: Vec<Entry>,
    selected: Option<usize>,
    filter: String,
    sort: SortMode,
    history: Vec<PathBuf>,
    hist_pos: usize,
}

impl Pane {
    fn new(dir: PathBuf) -> Self {
        let mut pane = Self {
            dir,
            entries: Vec::new(),
            selected: None,
            filter: String::new(),
            sort: SortMode::Name,
            history: Vec::new(),
            hist_pos: 0,
        };
        pane.history.push(pane.dir.clone());
        pane.refresh(true);
        pane
    }

    fn refresh(&mut self, show_hidden: bool) {
        self.entries = read_entries(&self.dir, show_hidden, self.sort, &self.filter);
        if let Some(index) = self.selected {
            if index >= self.entries.len() {
                self.selected = None;
            }
        }
    }

    fn navigate(&mut self, dir: PathBuf, show_hidden: bool) {
        if !dir.is_dir() {
            return;
        }
        self.dir = dir;
        self.selected = None;
        self.filter.clear();
        self.history.truncate(self.hist_pos + 1);
        self.history.push(self.dir.clone());
        self.hist_pos = self.history.len() - 1;
        self.refresh(show_hidden);
    }

    fn back(&mut self, show_hidden: bool) {
        if self.hist_pos > 0 {
            self.hist_pos -= 1;
            self.dir = self.history[self.hist_pos].clone();
            self.selected = None;
            self.refresh(show_hidden);
        }
    }

    fn forward(&mut self, show_hidden: bool) {
        if self.hist_pos + 1 < self.history.len() {
            self.hist_pos += 1;
            self.dir = self.history[self.hist_pos].clone();
            self.selected = None;
            self.refresh(show_hidden);
        }
    }

    fn up(&mut self, show_hidden: bool) {
        if let Some(parent) = self.dir.parent() {
            let parent = parent.to_path_buf();
            self.navigate(parent, show_hidden);
        }
    }
}

struct Tab {
    left: Pane,
    right: Pane,
    dual: bool,
}

impl Tab {
    fn new(dir: PathBuf) -> Self {
        Self {
            left: Pane::new(dir.clone()),
            right: Pane::new(dir),
            dual: false,
        }
    }
}

struct Preview {
    path: PathBuf,
    text: String,
    editable: bool,
}

enum PaneAction {
    None,
    Enter(PathBuf),
    Preview(PathBuf),
    Delete(PathBuf),
}

struct CrateFilesApp {
    tabs: Vec<Tab>,
    active: usize,
    show_hidden: bool,
    status: String,
    preview: Option<Preview>,
    new_name: String,
    pending_delete: Option<PathBuf>,
}

fn places() -> Vec<(&'static str, PathBuf)> {
    let home = std::env::var("HOME").unwrap_or_else(|_| String::from("/"));
    vec![
        ("Home", PathBuf::from(&home)),
        ("Documents", PathBuf::from(&home).join("Documents")),
        ("Downloads", PathBuf::from(&home).join("Downloads")),
        ("Pictures", PathBuf::from(&home).join("Pictures")),
        ("Filesystem", PathBuf::from("/")),
        ("Removable", PathBuf::from("/media")),
        ("Mounts", PathBuf::from("/mnt")),
    ]
}

impl CrateFilesApp {
    fn new() -> Self {
        let start = std::env::args()
            .nth(1)
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(|| std::env::var("HOME").ok().map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/"));
        Self {
            tabs: vec![Tab::new(start)],
            active: 0,
            show_hidden: false,
            status: String::from("Ready"),
            preview: None,
            new_name: String::new(),
            pending_delete: None,
        }
    }

    fn tab(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    fn open_preview(&mut self, path: PathBuf) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match fs::read_to_string(&path) {
            Ok(text) => {
                let clipped: String = text.chars().take(200_000).collect();
                self.preview = Some(Preview {
                    path,
                    text: clipped,
                    editable: true,
                });
                self.status = format!("Preview: {}", name);
            }
            Err(_) => {
                self.preview = Some(Preview {
                    path,
                    text: String::from("[not a text file]"),
                    editable: false,
                });
                self.status = format!("Binary file: {}", name);
            }
        }
    }

    fn new_tab(&mut self) {
        let dir = self.tab().left.dir.clone();
        self.tabs.push(Tab::new(dir));
        self.active = self.tabs.len() - 1;
        self.status = String::from("New tab");
    }

    fn close_tab(&mut self) {
        if self.tabs.len() > 1 {
            self.tabs.remove(self.active);
            self.active = self.active.min(self.tabs.len() - 1);
            self.status = String::from("Tab closed");
        }
    }

    fn apply(&mut self, action: PaneAction, right_pane: bool) {
        let show_hidden = self.show_hidden;
        let tab = &mut self.tabs[self.active];
        let pane = if right_pane {
            &mut tab.right
        } else {
            &mut tab.left
        };
        match action {
            PaneAction::None => {}
            PaneAction::Enter(dir) => pane.navigate(dir, show_hidden),
            PaneAction::Preview(path) => self.open_preview(path),
            PaneAction::Delete(path) => self.pending_delete = Some(path),
        }
    }
}

fn pane_ui(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    id: &str,
    show_hidden: bool,
    status: &mut String,
) -> PaneAction {
    let mut action = PaneAction::None;

    ui.horizontal(|ui| {
        if ui.small_button("◀").on_hover_text("Back").clicked() {
            pane.back(show_hidden);
        }
        if ui.small_button("▶").on_hover_text("Forward").clicked() {
            pane.forward(show_hidden);
        }
        if ui.small_button("▲").on_hover_text("Up one level").clicked() {
            pane.up(show_hidden);
        }
        if ui.small_button("⟳").on_hover_text("Refresh").clicked() {
            pane.refresh(show_hidden);
        }
        ui.label(pane.dir.display().to_string());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button(pane.sort.label())
                .on_hover_text("Change sort order")
                .clicked()
            {
                pane.sort = pane.sort.next();
                pane.refresh(show_hidden);
            }
        });
    });

    ui.horizontal(|ui| {
        ui.label("Filter");
        if ui
            .add(
                egui::TextEdit::singleline(&mut pane.filter)
                    .hint_text("type to filter this folder")
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            pane.selected = None;
            pane.refresh(show_hidden);
        }
    });

    ui.separator();

    egui::ScrollArea::vertical()
        .id_salt(format!("{}_list", id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for index in 0..pane.entries.len() {
                let entry = &pane.entries[index];
                let icon = if entry.is_dir { "📁" } else { "📄" };
                let label = format!("{} {}", icon, entry.name);
                let selected = pane.selected == Some(index);
                let response = ui.selectable_label(selected, label);
                let clicked = response.clicked();
                let double = response.double_clicked();
                if clicked {
                    pane.selected = Some(index);
                }
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "{}   {}",
                            format_size(entry.size),
                            format_time(entry.modified)
                        ))
                        .small(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Delete").clicked() {
                            action = PaneAction::Delete(entry.path.clone());
                        }
                    });
                });

                let target_is_dir = entry.is_dir;
                let path = entry.path.clone();
                if double {
                    if target_is_dir {
                        action = PaneAction::Enter(path);
                    } else {
                        action = PaneAction::Preview(path);
                    }
                }
                let _ = status;
            }
        });

    action
}

impl eframe::App for CrateFilesApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut new_tab = false;
        let mut close_tab = false;

        ctx.input(|i| {
            if i.modifiers.command && i.key_pressed(egui::Key::T) {
                new_tab = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::W) {
                close_tab = true;
            }
        });
        if new_tab {
            self.new_tab();
        }
        if close_tab {
            self.close_tab();
        }

        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let mut switch_to = None;
                for index in 0..self.tabs.len() {
                    let title = self.tabs[index]
                        .left
                        .dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| String::from("/"));
                    if ui
                        .selectable_label(self.active == index, format!(" {} ", title))
                        .clicked()
                    {
                        switch_to = Some(index);
                    }
                }
                if let Some(index) = switch_to {
                    self.active = index;
                }
                if ui.small_button("+").on_hover_text("New tab (Ctrl+T)").clicked() {
                    self.new_tab();
                }
                if ui
                    .small_button("x")
                    .on_hover_text("Close tab (Ctrl+W)")
                    .clicked()
                {
                    self.close_tab();
                }
            });
        });

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button("New folder")
                    .on_hover_text("Create a folder in the active pane")
                    .clicked()
                {
                    let name = self.new_name.trim().to_string();
                    let target = self.tab().left.dir.join(&name);
                    if !name.is_empty() && fs::create_dir_all(&target).is_ok() {
                        self.status = format!("Created folder {}", name);
                        self.new_name.clear();
                        let show_hidden = self.show_hidden;
                        self.tab().left.refresh(show_hidden);
                    }
                }
                if ui.button("New file").clicked() {
                    let name = self.new_name.trim().to_string();
                    let target = self.tab().left.dir.join(&name);
                    if !name.is_empty() {
                        if fs::write(&target, b"").is_ok() {
                            self.status = format!("Created file {}", name);
                            self.new_name.clear();
                            let show_hidden = self.show_hidden;
                            self.tab().left.refresh(show_hidden);
                        }
                    }
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_name)
                        .hint_text("new item name")
                        .desired_width(160.0),
                );
                ui.separator();
                ui.checkbox(&mut self.show_hidden, "Hidden");
                ui.separator();
                let dual = &mut self.tabs[self.active].dual;
                if ui.checkbox(dual, "Two panes").changed() {
                    let show_hidden = self.show_hidden;
                    self.tab().right.refresh(show_hidden);
                }
            });
        });

        egui::SidePanel::left("places")
            .default_width(170.0)
            .show(ctx, |ui| {
                ui.heading("CrateFiles");
                ui.separator();
                let mut goto = None;
                for (name, path) in places() {
                    if path.is_dir() && ui.button(name).clicked() {
                        goto = Some(path);
                    }
                }
                if let Some(path) = goto {
                    let show_hidden = self.show_hidden;
                    self.tab().left.navigate(path, show_hidden);
                }
                ui.separator();
                ui.label(egui::RichText::new("Double-click a folder to open it.").small());
                ui.label(egui::RichText::new("Double-click a file to preview it.").small());
            });

        if self.preview.is_some() {
            let mut close = false;
            let mut save = false;
            egui::SidePanel::right("preview_pane")
                .default_width(400.0)
                .show(ctx, |ui| {
                    if let Some(preview) = &mut self.preview {
                        ui.horizontal(|ui| {
                            ui.heading(
                                preview
                                    .path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default(),
                            );
                            if ui.button("Close").clicked() {
                                close = true;
                            }
                            if preview.editable && ui.button("Save").clicked() {
                                save = true;
                            }
                        });
                        ui.separator();
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if preview.editable {
                                ui.add(
                                    egui::TextEdit::multiline(&mut preview.text)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(30),
                                );
                            } else {
                                ui.monospace(preview.text.clone());
                            }
                        });
                    }
                });
            if save {
                if let Some(preview) = &self.preview {
                    if fs::write(&preview.path, preview.text.as_bytes()).is_ok() {
                        self.status = String::from("Saved");
                    }
                }
            }
            if close {
                self.preview = None;
            }
        }

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.separator();
                let pane = &self.tabs[self.active].left;
                let files = pane.entries.iter().filter(|e| !e.is_dir).count();
                let dirs = pane.entries.len() - files;
                ui.label(format!("{} folders, {} files", dirs, files));
                ui.separator();
                ui.label(pane.dir.display().to_string());
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let dual = self.tabs[self.active].dual;
            let show_hidden = self.show_hidden;
            if dual {
                let mut left_action = PaneAction::None;
                let mut right_action = PaneAction::None;
                let split = ui.available_width() * 0.5;
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(split - 8.0, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            let status = &mut self.status;
                            let tab = &mut self.tabs[self.active];
                            left_action =
                                pane_ui(ui, &mut tab.left, "left", show_hidden, status);
                        },
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            let status = &mut self.status;
                            let tab = &mut self.tabs[self.active];
                            right_action =
                                pane_ui(ui, &mut tab.right, "right", show_hidden, status);
                        },
                    );
                });
                self.apply(left_action, false);
                self.apply(right_action, true);
            } else {
                let status = &mut self.status;
                let tab = &mut self.tabs[self.active];
                let action = pane_ui(ui, &mut tab.left, "left", show_hidden, status);
                self.apply(action, false);
            }
        });

        let mut confirm_delete = false;
        let mut cancel_delete = false;
        if let Some(path) = &self.pending_delete {
            egui::Window::new("Delete item")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Delete {}?",
                        path.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Delete").clicked() {
                            confirm_delete = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel_delete = true;
                        }
                    });
                });
        }
        if confirm_delete {
            if let Some(path) = self.pending_delete.take() {
                let result = if path.is_dir() {
                    fs::remove_dir_all(&path)
                } else {
                    fs::remove_file(&path)
                };
                self.status = match result {
                    Ok(()) => String::from("Deleted"),
                    Err(err) => format!("Delete failed: {}", err),
                };
                let show_hidden = self.show_hidden;
                self.tab().left.refresh(show_hidden);
                self.tab().right.refresh(show_hidden);
            }
        }
        if cancel_delete {
            self.pending_delete = None;
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CrateFiles — Infinity OS")
            .with_inner_size([1180.0, 720.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "CrateFiles — Infinity OS",
        options,
        Box::new(|_cc| Ok(Box::new(CrateFilesApp::new()))),
    )
}
