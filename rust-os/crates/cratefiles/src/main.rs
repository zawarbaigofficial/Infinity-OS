use eframe::egui;
use std::fs;
use std::path::PathBuf;

struct FileEntry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: u64,
}

struct CrateFilesApp {
    current_dir: PathBuf,
    entries: Vec<FileEntry>,
    selected_file: Option<PathBuf>,
    editor_text: String,
    new_name: String,
    status_msg: String,
}

impl CrateFilesApp {
    fn new() -> Self {
        let start = std::env::var("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/"));
        let mut app = Self {
            current_dir: start,
            entries: Vec::new(),
            selected_file: None,
            editor_text: String::new(),
            new_name: String::new(),
            status_msg: String::from("Ready"),
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        self.entries.clear();
        if let Ok(read) = fs::read_dir(&self.current_dir) {
            for item in read.flatten() {
                let path = item.path();
                let meta = item.metadata();
                let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let name = item.file_name().to_string_lossy().into_owned();
                self.entries.push(FileEntry {
                    name,
                    path,
                    is_dir,
                    size,
                });
            }
        }
        self.entries
            .sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    }

    fn open_file(&mut self, path: PathBuf) {
        match fs::read_to_string(&path) {
            Ok(text) => {
                self.selected_file = Some(path);
                self.editor_text = text;
                self.status_msg = String::from("Opened file");
            }
            Err(_) => {
                self.selected_file = Some(path);
                self.editor_text = String::from("[Binary or unreadable file]");
                self.status_msg = String::from("Binary preview unavailable");
            }
        }
    }
}

impl eframe::App for CrateFilesApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Up").clicked() {
                    if let Some(parent) = self.current_dir.parent() {
                        self.current_dir = parent.to_path_buf();
                        self.refresh();
                    }
                }
                if ui.button("Refresh").clicked() {
                    self.refresh();
                }
                ui.label(self.current_dir.display().to_string());
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status_msg);
                ui.separator();
                ui.label(format!("{} items", self.entries.len()));
            });
        });

        egui::SidePanel::left("places")
            .default_width(160.0)
            .show(ctx, |ui| {
                ui.heading("CrateFiles");
                ui.separator();
                if let Ok(home) = std::env::var("HOME") {
                    if ui.button("Home").clicked() {
                        self.current_dir = PathBuf::from(home);
                        self.refresh();
                    }
                }
                if ui.button("Root /").clicked() {
                    self.current_dir = PathBuf::from("/");
                    self.refresh();
                }
                if ui.button("/mnt").clicked() {
                    self.current_dir = PathBuf::from("/mnt");
                    self.refresh();
                }
                ui.separator();
                ui.text_edit_singleline(&mut self.new_name);
                ui.horizontal(|ui| {
                    if ui.button("New File").clicked() && !self.new_name.trim().is_empty() {
                        let target = self.current_dir.join(self.new_name.trim());
                        if fs::write(&target, "").is_ok() {
                            self.new_name.clear();
                            self.refresh();
                        }
                    }
                    if ui.button("New Dir").clicked() && !self.new_name.trim().is_empty() {
                        let target = self.current_dir.join(self.new_name.trim());
                        if fs::create_dir_all(&target).is_ok() {
                            self.new_name.clear();
                            self.refresh();
                        }
                    }
                });
            });

        if self.selected_file.is_some() {
            egui::SidePanel::right("preview")
                .default_width(340.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(p) = &self.selected_file {
                            ui.label(p.file_name().unwrap_or_default().to_string_lossy());
                        }
                        if ui.button("Save").clicked() {
                            if let Some(p) = &self.selected_file {
                                if fs::write(p, &self.editor_text).is_ok() {
                                    self.status_msg = String::from("Saved");
                                    self.refresh();
                                }
                            }
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.editor_text)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    });
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let mut nav_target: Option<PathBuf> = None;
                let mut open_target: Option<PathBuf> = None;
                let mut delete_target: Option<PathBuf> = None;

                for entry in &self.entries {
                    ui.horizontal(|ui| {
                        let prefix = if entry.is_dir { "[DIR]" } else { "     " };
                        if ui
                            .selectable_label(false, format!("{}  {}", prefix, entry.name))
                            .clicked()
                        {
                            if entry.is_dir {
                                nav_target = Some(entry.path.clone());
                            } else {
                                open_target = Some(entry.path.clone());
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Delete").clicked() {
                                delete_target = Some(entry.path.clone());
                            }
                            if !entry.is_dir {
                                ui.label(format!("{} B", entry.size));
                            }
                        });
                    });
                }

                if let Some(dir) = nav_target {
                    self.current_dir = dir;
                    self.refresh();
                }
                if let Some(file) = open_target {
                    self.open_file(file);
                }
                if let Some(del) = delete_target {
                    let _ = if del.is_dir() {
                        fs::remove_dir_all(&del)
                    } else {
                        fs::remove_file(&del)
                    };
                    self.refresh();
                }
            });
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "CrateFiles — Infinity OS",
        options,
        Box::new(|_cc| Ok(Box::new(CrateFilesApp::new()))),
    )
}
