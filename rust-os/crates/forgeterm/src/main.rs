use eframe::egui;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;

struct ForgeTermApp {
    output: Arc<Mutex<String>>,
    writer: Box<dyn Write + Send>,
    command_line: String,
}

impl ForgeTermApp {
    fn new() -> Self {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 30,
                cols: 100,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("Failed to allocate PTY");

        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
        let cmd = CommandBuilder::new(shell);
        let _child = pair
            .slave
            .spawn_command(cmd)
            .expect("Failed to spawn shell");
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().expect("PTY reader failed");
        let writer = pair.master.take_writer().expect("PTY writer failed");
        let output = Arc::new(Mutex::new(String::from(
            "ForgeTerm 1.4.0 (Infinity OS Rust PTY)\n",
        )));
        let output_clone = Arc::clone(&output);

        thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let text = String::from_utf8_lossy(&buf[..n]);
                if let Ok(mut guard) = output_clone.lock() {
                    guard.push_str(&text);
                    if guard.len() > 64_000 {
                        let drain_to = guard.len() - 32_000;
                        guard.drain(..drain_to);
                    }
                }
            }
        });

        Self {
            output,
            writer,
            command_line: String::new(),
        }
    }
}

impl eframe::App for ForgeTermApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));

        egui::TopBottomPanel::bottom("prompt").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.monospace("$");
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.command_line)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY),
                );
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let line = format!("{}\n", self.command_line);
                    let _ = self.writer.write_all(line.as_bytes());
                    let _ = self.writer.flush();
                    self.command_line.clear();
                    response.request_focus();
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    let text = self
                        .output
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(text).monospace(),
                        ),
                    );
                });
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "ForgeTerm — Infinity OS",
        options,
        Box::new(|_cc| Ok(Box::new(ForgeTermApp::new()))),
    )
}
