// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! Infinity Terminal — a real compositor-managed Wayland window.
//!
//! labwc decorates, moves, resizes, maximizes, snaps and Alt+Tabs this window.
//! The window content is the tabbed terminal (header tab bar + toolbar + PTY).

use std::time::Duration;

use eframe::egui;
use infinity_desktop::terminal::InfinityTerminal;
use infinity_desktop::{log, theme};

struct TerminalApp {
    terminal: InfinityTerminal,
}

impl TerminalApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        // Use the same display scale as the desktop and Settings apps.
        let prefs = infinity_desktop::system::load_prefs();
        cc.egui_ctx
            .set_zoom_factor((prefs.ui_scale as f32 / 100.0).clamp(0.75, 2.0));
        let mut terminal = InfinityTerminal::new_native();
        terminal.open_window(&cc.egui_ctx);
        Self { terminal }
    }
}

impl eframe::App for TerminalApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.terminal.poll();
        self.terminal.handle_hotkeys(ctx);
        self.terminal.draw(ctx, ctx.screen_rect(), true);
        // PTY output requests an immediate repaint; this timer only polls tab
        // events, so it is slow when the terminal is idle.
        ctx.request_repaint_after(Duration::from_millis(120));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.terminal.shutdown();
    }
}

fn main() -> eframe::Result<()> {
    if std::env::var("TERM")
        .map(|t| t.is_empty() || t == "dumb")
        .unwrap_or(true)
    {
        std::env::set_var("TERM", "xterm-256color");
    }
    if std::env::var("SHELL").map(|s| s.is_empty()).unwrap_or(true) {
        std::env::set_var("SHELL", "/bin/bash");
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Infinity Terminal")
            .with_app_id("infinity-terminal")
            .with_inner_size([960.0, 620.0])
            .with_min_inner_size([520.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Infinity Terminal",
        options,
        Box::new(|cc| {
            log("terminal window ready");
            Ok(Box::new(TerminalApp::new(cc)))
        }),
    )
}
