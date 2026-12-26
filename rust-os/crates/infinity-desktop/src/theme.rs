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

/// Taskbar/popup colours for one colour mode. Dark is the original shell
/// look; light is a Windows 11 style pale taskbar with dark text.
#[derive(Clone, Copy)]
pub struct Palette {
    pub light: bool,
    pub panel: Color32,
    pub popup: Color32,
    pub surface: Color32,
    pub elevated: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub border: Color32,
    pub border_strong: Color32,
}

pub fn palette(light: bool) -> Palette {
    if light {
        Palette {
            light: true,
            panel: Color32::from_rgb(0xF3, 0xF5, 0xFA),
            popup: Color32::from_rgb(0xFA, 0xFB, 0xFE),
            surface: Color32::from_rgb(0xED, 0xF0, 0xF7),
            elevated: Color32::from_rgb(0xE1, 0xE7, 0xF2),
            hover: Color32::from_rgb(0xD5, 0xDE, 0xEE),
            text: Color32::from_rgb(0x1B, 0x22, 0x30),
            text_dim: Color32::from_rgb(0x5A, 0x65, 0x78),
            border: Color32::from_rgba_premultiplied(24, 28, 40, 24),
            border_strong: Color32::from_rgba_premultiplied(40, 48, 68, 40),
        }
    } else {
        Palette {
            light: false,
            panel: Color32::from_rgb(15, 18, 28),
            popup: Color32::from_rgb(18, 22, 34),
            surface: SURFACE,
            elevated: ELEVATED,
            hover: HOVER,
            text: TEXT,
            text_dim: TEXT_DIM,
            border: BORDER,
            border_strong: BORDER_STRONG,
        }
    }
}

pub fn apply(ctx: &egui::Context) {
    apply_mode(ctx, false);
}

pub fn apply_mode(ctx: &egui::Context, light: bool) {
    let pal = palette(light);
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

    let mut visuals = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    visuals.dark_mode = !light;
    visuals.override_text_color = Some(pal.text);
    visuals.panel_fill = pal.panel;
    visuals.window_fill = pal.popup;
    visuals.window_stroke = Stroke::new(1.0, pal.border);
    visuals.window_rounding = Rounding::same(10.0);
    visuals.window_shadow = window_shadow();
    visuals.menu_rounding = Rounding::same(10.0);
    visuals.popup_shadow = popup_shadow();
    visuals.extreme_bg_color = if light { Color32::from_rgb(0xFF,0xFF,0xFF) } else { Color32::from_rgb(0x0C, 0x0E, 0x14) };
    visuals.faint_bg_color = pal.surface;
    visuals.code_bg_color = pal.elevated;
    visuals.hyperlink_color = ACCENT_CYAN;
    visuals.selection = egui::style::Selection {
        bg_fill: Color32::from_rgba_unmultiplied(0x63, 0xE2, 0xFF, 70),
        stroke: Stroke::new(1.0, ACCENT_CYAN),
    };

    let noninteractive = egui::style::WidgetVisuals {
        bg_fill: pal.surface,
        weak_bg_fill: pal.surface,
        bg_stroke: Stroke::new(1.0, pal.border),
        rounding: Rounding::same(6.0),
        fg_stroke: Stroke::new(1.0, pal.text),
        expansion: 0.0,
    };
    let inactive = egui::style::WidgetVisuals {
        bg_fill: pal.elevated,
        weak_bg_fill: pal.elevated,
        bg_stroke: Stroke::new(1.0, pal.border),
        rounding: Rounding::same(6.0),
        fg_stroke: Stroke::new(1.0, pal.text),
        expansion: 0.0,
    };
    let hovered = egui::style::WidgetVisuals {
        bg_fill: pal.hover,
        weak_bg_fill: pal.hover,
        bg_stroke: Stroke::new(1.0, pal.border_strong),
        rounding: Rounding::same(6.0),
        fg_stroke: Stroke::new(1.0, pal.text),
        expansion: 0.0,
    };
    let active = egui::style::WidgetVisuals {
        bg_fill: if light { pal.hover } else { ACTIVE },
        weak_bg_fill: if light { pal.hover } else { ACTIVE },
        bg_stroke: Stroke::new(1.0, pal.border_strong),
        rounding: Rounding::same(6.0),
        fg_stroke: Stroke::new(1.0, pal.text),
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
