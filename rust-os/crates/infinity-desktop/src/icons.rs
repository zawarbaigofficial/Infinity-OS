// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! App icon and wallpaper loading for the Infinity desktop shell.
//!
//! Icons come from the original PNG artwork installed on the system (Brave,
//! GNOME Software, Infinity File Manager, Infinity Task Manager, ...) and fall
//! back to the icons bundled in this crate. Every icon is resized with Lanczos3
//! to the exact pixel size it is drawn at before it becomes a texture. A plain
//! bilinear downscale of a 256-512 px texture looks blurred on the software
//! renderer; pre-sized textures stay sharp on the desktop, taskbar and menus.

use std::collections::HashMap;
use std::path::Path;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconKind {
    Terminal,
    Files,
    Notepad,
    Brave,
    ThisPc,
    Network,
    Monitor,
    Software,
    Settings,
    Installer,
    Screenshot,
    Trash,
    Generic,
}

const ICON_ROOTS: &[&str] = &[
    "/usr/share/icons/hicolor",
    "/usr/share/icons/Zorin",
    "/usr/share/icons/ZorinBlue-Dark",
    "/usr/share/icons/Adwaita",
    "/usr/share/icons/gnome",
];

const ICON_SIZES: &[&str] = &[
    "512x512", "256x256", "192x192", "128x128", "96x96", "64x64", "48x48", "32x32",
];

impl IconKind {
    pub fn slug(self) -> &'static str {
        match self {
            IconKind::Terminal => "terminal",
            IconKind::Files => "files",
            IconKind::Notepad => "notepad",
            IconKind::Brave => "brave",
            IconKind::ThisPc => "thispc",
            IconKind::Network => "network",
            IconKind::Monitor => "monitor",
            IconKind::Software => "software",
            IconKind::Settings => "settings",
            IconKind::Installer => "installer",
            IconKind::Screenshot => "screenshot",
            IconKind::Trash => "trash",
            IconKind::Generic => "generic",
        }
    }

    /// Icon names used by the system icon themes and `.desktop` entries.
    fn names(self) -> &'static [&'static str] {
        match self {
            IconKind::Terminal => &["infinity-terminal", "utilities-terminal"],
            IconKind::Files => &["infinity-file-manager", "system-file-manager", "org.gnome.Nautilus"],
            IconKind::Notepad => &["infinity-notepad"],
            IconKind::Brave => &["brave-browser", "brave"],
            IconKind::ThisPc => &["infinity-thispc", "computer"],
            IconKind::Network => &["infinity-network", "network-wireless"],
            IconKind::Monitor => &["infinity-task-manager", "utilities-system-monitor"],
            IconKind::Software => &["org.gnome.Software", "gnome-software", "software-store"],
            IconKind::Settings => &["infinity-settings", "org.gnome.Settings", "preferences-system"],
            IconKind::Screenshot => &["infinity-screenshot", "applets-screenshots"],
            IconKind::Trash => &["infinity-trash", "user-trash"],
            IconKind::Installer | IconKind::Generic => &[],
        }
    }

    /// Icons compiled into the binary (used when no system icon exists).
    fn bundled(self) -> Option<&'static [u8]> {
        match self {
            IconKind::Terminal => Some(include_bytes!("../assets/infinity-terminal.png")),
            IconKind::Files => Some(include_bytes!("../assets/files.png")),
            IconKind::Notepad => Some(include_bytes!("../assets/notepad.png")),
            IconKind::Brave => Some(include_bytes!("../assets/brave.png")),
            IconKind::ThisPc => Some(include_bytes!("../assets/thispc.png")),
            IconKind::Network => Some(include_bytes!("../assets/network.png")),
            IconKind::Monitor => Some(include_bytes!("../assets/monitor.png")),
            IconKind::Software => Some(include_bytes!("../assets/software.png")),
            IconKind::Settings => Some(include_bytes!("../assets/settings.png")),
            IconKind::Screenshot => Some(include_bytes!("../assets/screenshot.png")),
            IconKind::Trash => Some(include_bytes!("../assets/trash.png")),
            IconKind::Installer | IconKind::Generic => None,
        }
    }

    /// Keep our own bundled artwork for these instead of a system icon.
    fn prefers_bundled(self) -> bool {
        matches!(
            self,
            IconKind::Notepad
                | IconKind::ThisPc
                | IconKind::Network
                | IconKind::Screenshot
                | IconKind::Trash
        )
    }
}

fn find_icon_file(name: &str) -> Option<Vec<u8>> {
    let name = name.trim();
    if name.is_empty() || name.contains('/') {
        return None;
    }
    for root in ICON_ROOTS {
        for size in ICON_SIZES {
            for sub in ["apps", "places", "devices", "categories", "status", "mimetypes"] {
                let path = format!("{root}/{size}/{sub}/{name}.png");
                if let Ok(bytes) = std::fs::read(&path) {
                    if !bytes.is_empty() {
                        return Some(bytes);
                    }
                }
            }
        }
    }
    for path in [
        format!("/usr/share/pixmaps/{name}.png"),
        format!("/usr/share/icons/{name}.png"),
    ] {
        if let Ok(bytes) = std::fs::read(&path) {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

/// Find the `Icon=` name from the `.desktop` entry of an application id.
fn desktop_icon_name(app_id: &str) -> Option<String> {
    let id = app_id.trim().to_lowercase();
    if id.is_empty() {
        return None;
    }
    let home = crate::system::home_dir();
    let dirs = [
        "/usr/share/applications".to_string(),
        "/usr/local/share/applications".to_string(),
        "/var/lib/flatpak/exports/share/applications".to_string(),
        format!("{home}/.local/share/applications"),
        format!("{home}/.local/share/flatpak/exports/share/applications"),
    ];
    let dirs: Vec<&str> = dirs.iter().map(String::as_str).collect();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<std::path::PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map(|e| e == "desktop").unwrap_or(false))
            .collect();
        files.sort();
        let stem = |p: &std::path::Path| {
            p.file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        };
        let exact = files.iter().find(|p| stem(p) == id);
        let partial = files.iter().find(|p| {
            let s = stem(p);
            s.len() >= 4 && id.len() >= 4 && (s.contains(&id) || id.contains(&s))
        });
        if let Some(path) = exact.or(partial) {
            if let Ok(text) = std::fs::read_to_string(path) {
                for line in text.lines() {
                    if let Some(icon) = line.strip_prefix("Icon=") {
                        let icon = icon.trim();
                        if !icon.is_empty() {
                            return Some(icon.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

fn decode_resized(bytes: &[u8], w: u32, h: u32) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let resized = image.resize_exact(w, h, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}

/// Cached, pre-sized icon and wallpaper textures.
pub struct IconSet {
    cache: HashMap<(String, u32), TextureHandle>,
    desktop_names: HashMap<String, Vec<String>>,
    wallpaper: Option<(String, u32, u32, TextureHandle)>,
}

impl Default for IconSet {
    fn default() -> Self {
        Self::new()
    }
}

impl IconSet {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            desktop_names: HashMap::new(),
            wallpaper: None,
        }
    }

    fn make_texture(
        &mut self,
        ctx: &egui::Context,
        key: String,
        px: u32,
        bytes: &[u8],
    ) -> Option<TextureHandle> {
        let cache_key = (key, px);
        if let Some(tex) = self.cache.get(&cache_key) {
            return Some(tex.clone());
        }
        let image = decode_resized(bytes, px, px)?;
        let tex = ctx.load_texture(
            format!("icon-{}-{px}", cache_key.0),
            image,
            TextureOptions::LINEAR,
        );
        self.cache.insert(cache_key, tex.clone());
        Some(tex)
    }

    /// Texture for a shell app: the original system icon when one exists,
    /// otherwise the bundled artwork. `Installer` and `Generic` are drawn as
    /// vector glyphs by the caller and return None.
    pub fn texture(&mut self, ctx: &egui::Context, kind: IconKind, size_px: u32) -> Option<TextureHandle> {
        if kind.names().is_empty() && kind.bundled().is_none() {
            return None;
        }
        let px = size_px.clamp(16, 512);
        let key = kind.slug().to_string();
        if self.cache.contains_key(&(key.clone(), px)) {
            return self.make_texture(ctx, key, px, &[]);
        }
        let mut bytes: Option<Vec<u8>> = None;
        if !kind.prefers_bundled() {
            for name in kind.names() {
                if let Some(found) = find_icon_file(name) {
                    bytes = Some(found);
                    break;
                }
            }
        }
        let bytes = bytes.or_else(|| kind.bundled().map(|b| b.to_vec()))?;
        self.make_texture(ctx, key, px, &bytes)
    }

    /// Texture for an icon name or path from a `.desktop` entry (`Icon=`).
    /// Returns None when the file or theme icon does not exist.
    pub fn texture_for_name(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        size_px: u32,
    ) -> Option<TextureHandle> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let px = size_px.clamp(16, 512);
        let key = format!("name:{name}");
        if self.cache.contains_key(&(key.clone(), px)) {
            return self.make_texture(ctx, key, px, &[]);
        }
        let bytes = if name.starts_with('/') {
            std::fs::read(name).ok().filter(|b| !b.is_empty())
        } else {
            let base = name
                .strip_suffix(".png")
                .or_else(|| name.strip_suffix(".svg"))
                .or_else(|| name.strip_suffix(".xpm"))
                .unwrap_or(name);
            find_icon_file(name).or_else(|| find_icon_file(base))
        }?;
        self.make_texture(ctx, key, px, &bytes)
    }

    /// Texture for any open window: matches shell apps first, then resolves
    /// the `.desktop` icon of the window's app id. Returns None when no icon is
    /// found (the caller draws a generic window glyph).
    pub fn texture_for_window(
        &mut self,
        ctx: &egui::Context,
        app_id: &str,
        title: &str,
        size_px: u32,
    ) -> Option<TextureHandle> {
        let app = app_id.to_lowercase();
        let title = title.to_lowercase();
        let known = [
            (IconKind::Files, app.contains("file") || app.contains("slint") || title.contains("file manager")),
            (IconKind::Notepad, app.contains("notepad") || title.contains("notepad")),
            (IconKind::Brave, app.contains("brave") || app.contains("chrom") || title.contains("brave")),
            (IconKind::Terminal, app.contains("terminal") || app.contains("foot") || title.contains("terminal")),
            (IconKind::Software, app.contains("gnome-software") || title.contains("software")),
            (IconKind::Settings, app.contains("settings")),
            (IconKind::Monitor, app.contains("task-manager") || title.contains("task manager")),
        ];
        for (kind, hit) in known {
            if hit {
                return self.texture(ctx, kind, size_px);
            }
        }
        let px = size_px.clamp(16, 512);
        let key = format!("win:{app}");
        if self.cache.contains_key(&(key.clone(), px)) {
            return self.make_texture(ctx, key, px, &[]);
        }
        let lookup_key = key.clone();
        let names = self.desktop_names.get(&lookup_key).cloned().unwrap_or_else(|| {
            let mut names = Vec::new();
            if !app.is_empty() {
                if let Some(icon) = desktop_icon_name(&app) {
                    names.push(icon);
                }
                names.push(app.clone());
            }
            names
        });
        self.desktop_names.insert(lookup_key, names.clone());
        let mut bytes = None;
        for name in &names {
            if let Some(found) = find_icon_file(name) {
                bytes = Some(found);
                break;
            }
        }
        let bytes = bytes?;
        self.make_texture(ctx, key, px, &bytes)
    }

    /// Load a wallpaper image and cover-crop it to the screen size in pixels.
    /// The last wallpaper texture is cached so the wallpaper is decoded once.
    pub fn wallpaper(
        &mut self,
        ctx: &egui::Context,
        path: &str,
        w_px: u32,
        h_px: u32,
    ) -> Option<TextureHandle> {
        if !Path::new(path).is_file() {
            return None;
        }
        let w = w_px.clamp(1, 4096);
        let h = h_px.clamp(1, 4096);
        let key = format!("{path}:{w}x{h}");
        if let Some((cached, _, _, tex)) = &self.wallpaper {
            if *cached == key {
                return Some(tex.clone());
            }
        }
        let bytes = std::fs::read(path).ok()?;
        let image = image::load_from_memory(&bytes).ok()?;
        let scaled = image.resize_to_fill(w, h, image::imageops::FilterType::Lanczos3);
        let rgba = scaled.to_rgba8();
        let color = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
        let tex = ctx.load_texture(format!("wallpaper-{w}x{h}"), color, TextureOptions::LINEAR);
        self.wallpaper = Some((key, w, h, tex.clone()));
        Some(tex)
    }
}

/// File name of a built-in wallpaper preset on the installed system.
pub fn wallpaper_file(id: &str) -> Option<String> {
    let path = format!("/usr/share/backgrounds/infinity/{id}.png");
    if Path::new(&path).is_file() {
        Some(path)
    } else {
        None
    }
}
