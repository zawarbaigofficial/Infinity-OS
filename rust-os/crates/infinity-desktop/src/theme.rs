// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
#![allow(float_literal_f32_fallback)]
//! Modern Windows 11 inspired theme for the Infinity OS desktop shell.
//!
//! All surfaces use solid or alpha-tinted `Color32` fills and thin vector
//! strokes, so the Pixman software renderer stays fast on real laptops.

use eframe::egui::{
    self, Color32, FontFamily, FontId, Margin, Rounding, Shadow, Stroke, TextStyle, Vec2,
};

pub const CANVAS: Color32 = Color32::from_rgb(0x0F, 0x11, 0x17);
pub const SURFACE: Color32 = Color32::from_rgb(0x18, 0x1B, 0x24);
pub const ELEVATED: Color32 = Color32::from_rgb(0x22, 0x26, 0x34);
pub const HOVER: Color32 = Color32::from_rgb(0x2A, 0x30, 0x44);
pub const ACTIVE: Color32 = Color32::from_rgb(0x34, 0x3C, 0x54);
pub const TERMINAL_BG: Color32 = Color32::from_rgb(0x0D, 0x10, 0x17);
pub const BORDER: Color32 = Color32::from_rgba_premultiplied(22, 22, 22, 22);
pub const BORDER_STRONG: Color32 = Color32::from_rgba_premultiplied(38, 38, 38, 38);
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xEC, 0xF5);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x9A, 0xA4, 0xB8);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0x63, 0xE2, 0xFF);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);

pub fn window_shadow() -> Shadow {
    Shadow {
        offset: Vec2::new(0.0, 10.0),
        blur: 28.0,
        spread: 0.0,
        color: Color32::from_black_alpha(120),
    }
}

pub fn popup_shadow() -> Shadow {
    Shadow {
        offset: Vec2::new(0.0, 8.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(110),
    }
}

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(18.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(14.0, FontFamily::Monospace)),
    ]
    .into();

    // Generous spacing and padding: nothing feels cramped.
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.window_margin = Margin::same(14.0);
    style.spacing.menu_margin = Margin::same(10.0);
    style.spacing.menu_spacing = 4.0;
    style.spacing.interact_size = Vec2::new(38.0, 28.0);
    style.spacing.text_edit_width = 260.0;
    style.spacing.combo_width = 140.0;

    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = CANVAS;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_rounding = Rounding::same(10.0);
    visuals.window_shadow = window_shadow();
    visuals.menu_rounding = Rounding::same(10.0);
    visuals.popup_shadow = popup_shadow();
    visuals.extreme_bg_color = Color32::from_rgb(0x0C, 0x0E, 0x14);
    visuals.faint_bg_color = Color32::from_rgb(0x14, 0x17, 0x20);
    visuals.code_bg_color = ELEVATED;
    visuals.hyperlink_color = ACCENT_CYAN;
    visuals.selection = egui::style::Selection {
        bg_fill: Color32::from_rgba_unmultiplied(0x63, 0xE2, 0xFF, 70),
        stroke: Stroke::new(1.0, ACCENT_CYAN),
    };

    let noninteractive = egui::style::WidgetVisuals {
        bg_fill: SURFACE,
        weak_bg_fill: SURFACE,
        bg_stroke: Stroke::new(1.0, BORDER),
        rounding: Rounding::same(6.0),
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    let inactive = egui::style::WidgetVisuals {
        bg_fill: ELEVATED,
        weak_bg_fill: ELEVATED,
        bg_stroke: Stroke::new(1.0, BORDER),
        rounding: Rounding::same(6.0),
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    let hovered = egui::style::WidgetVisuals {
        bg_fill: HOVER,
        weak_bg_fill: HOVER,
        bg_stroke: Stroke::new(1.0, BORDER_STRONG),
        rounding: Rounding::same(6.0),
        fg_stroke: Stroke::new(1.0, Color32::WHITE),
        expansion: 0.0,
    };
    let active = egui::style::WidgetVisuals {
        bg_fill: ACTIVE,
        weak_bg_fill: ACTIVE,
        bg_stroke: Stroke::new(1.0, Color32::from_white_alpha(54)),
        rounding: Rounding::same(6.0),
        fg_stroke: Stroke::new(1.0, Color32::WHITE),
        expansion: 0.0,
    };
    visuals.widgets.noninteractive = noninteractive;
    visuals.widgets.inactive = inactive;
    visuals.widgets.hovered = hovered;
    visuals.widgets.active = active;
    visuals.widgets.open = inactive;

    style.visuals = visuals;
    ctx.set_style(style);
}
