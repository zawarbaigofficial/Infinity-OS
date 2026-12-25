// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! infinity-lock — Wayland session lock screen for Infinity OS.
//!
//! Uses the `ext-session-lock-v1` protocol (labwc 0.9 implements it) so the
//! lock surface is drawn above every window and normal clients get no input
//! while locked. The screen shows the current wallpaper with a dark overlay,
//! a live clock and date, the account name of the real uid, and a masked
//! password field.
//!
//! Authentication goes through PAM (service `login`) loaded at run time with
//! `dlopen("libpam.so.0")`. It fails closed: an empty password, a PAM error,
//! or a missing PAM library never unlocks the screen. The password is never
//! logged or printed. Accounts without a usable password (the live image
//! user has none) are told about it and the lock is not started, so the user
//! is never trapped on a lock screen they cannot open.

use std::collections::HashMap;
use std::fs;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::os::raw::{c_char, c_int, c_void};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use tiny_skia::{Paint, Pixmap, Rect as SkRect, Transform};

use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm,
    wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1::ExtSessionLockManagerV1,
    ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
    ext_session_lock_v1::{self, ExtSessionLockV1},
};

use infinity_desktop::icons;
use infinity_desktop::system::{self, DesktopPrefs};

// ---------------------------------------------------------------------------
// PAM (loaded at run time, no build-time libpam headers needed)
// ---------------------------------------------------------------------------

mod pam {
    use super::{c_char, c_int, c_void};
    use std::ffi::CString;

    #[repr(C)]
    struct PamMessage {
        msg_style: c_int,
        msg: *const c_char,
    }

    #[repr(C)]
    struct PamResponse {
        resp: *mut c_char,
        resp_retcode: c_int,
    }

    #[repr(C)]
    struct PamConv {
        conv: Option<
            extern "C" fn(
                c_int,
                *mut *const PamMessage,
                *mut *mut PamResponse,
                *mut c_void,
            ) -> c_int,
        >,
        appdata_ptr: *mut c_void,
    }

    type StartFn =
        extern "C" fn(*const c_char, *const c_char, *const PamConv, *mut *mut c_void) -> c_int;
    type AuthFn = extern "C" fn(*mut c_void, c_int) -> c_int;
    type EndFn = extern "C" fn(*mut c_void, c_int) -> c_int;

    const PAM_SUCCESS: c_int = 0;
    const PAM_PROMPT_ECHO_OFF: c_int = 1;
    const PAM_PERM_DENIED: c_int = 6;
    const PAM_AUTH_ERR: c_int = 7;
    const PAM_CRED_INSUFFICIENT: c_int = 8;
    const PAM_AUTHINFO_UNAVAIL: c_int = 9;
    const PAM_USER_UNKNOWN: c_int = 10;
    const PAM_MAXTRIES: c_int = 11;
    const PAM_CONV_ERR: c_int = 19;

    /// PAM conversation: answer password prompts with the password from
    /// `appdata_ptr`; return empty replies for info/error messages.
    extern "C" fn converse(
        num_msg: c_int,
        msg: *mut *const PamMessage,
        resp: *mut *mut PamResponse,
        appdata: *mut c_void,
    ) -> c_int {
        if num_msg <= 0 || msg.is_null() || resp.is_null() || appdata.is_null() {
            return PAM_CONV_ERR;
        }
        let n = num_msg as usize;
        if n > 64 {
            return PAM_CONV_ERR;
        }
        unsafe {
            let ptr = libc::calloc(n, std::mem::size_of::<PamResponse>()) as *mut PamResponse;
            if ptr.is_null() {
                return PAM_CONV_ERR;
            }
            let password = *(appdata as *const *const c_char);
            for i in 0..n {
                let m = *msg.add(i);
                let style = if m.is_null() { 0 } else { (*m).msg_style };
                let reply = if style == PAM_PROMPT_ECHO_OFF {
                    password
                } else {
                    std::ptr::null()
                };
                let copy = if reply.is_null() {
                    std::ptr::null_mut()
                } else {
                    libc::strdup(reply)
                };
                if !reply.is_null() && copy.is_null() {
                    return PAM_CONV_ERR;
                }
                (*ptr.add(i)).resp = copy;
                (*ptr.add(i)).resp_retcode = 0;
            }
            *resp = ptr;
            PAM_SUCCESS
        }
    }

    /// Authenticate `user` with `password` through PAM service `login`.
    /// `Ok(true)` only when PAM accepted both the password and the account.
    pub fn authenticate(user: &str, password: &str) -> Result<bool, String> {
        if password.is_empty() {
            return Ok(false);
        }
        let Ok(pass_c) = CString::new(password) else {
            return Ok(false);
        };
        let Ok(user_c) = CString::new(user) else {
            return Ok(false);
        };
        unsafe {
            let lib = libc::dlopen(
                b"libpam.so.0\0".as_ptr() as *const c_char,
                libc::RTLD_NOW | libc::RTLD_LOCAL,
            );
            if lib.is_null() {
                return Err("PAM (libpam.so.0) is not installed".to_string());
            }
            let sym = |name: &[u8]| -> *mut c_void {
                libc::dlsym(lib, name.as_ptr() as *const c_char)
            };
            let start_p = sym(b"pam_start\0");
            let auth_p = sym(b"pam_authenticate\0");
            let acct_p = sym(b"pam_acct_mgmt\0");
            let end_p = sym(b"pam_end\0");
            if start_p.is_null() || auth_p.is_null() || acct_p.is_null() || end_p.is_null() {
                libc::dlclose(lib);
                return Err("PAM library is incomplete".to_string());
            }
            let start: StartFn = std::mem::transmute(start_p);
            let auth: AuthFn = std::mem::transmute(auth_p);
            let acct: AuthFn = std::mem::transmute(acct_p);
            let end: EndFn = std::mem::transmute(end_p);

            let mut appdata = pass_c.as_ptr() as *mut c_void;
            let conv = PamConv {
                conv: Some(converse),
                appdata_ptr: &mut appdata as *mut *mut c_void as *mut c_void,
            };
            let mut handle: *mut c_void = std::ptr::null_mut();
            let service = b"login\0".as_ptr() as *const c_char;
            let rc = start(service, user_c.as_ptr(), &conv, &mut handle);
            if rc != PAM_SUCCESS || handle.is_null() {
                libc::dlclose(lib);
                return Err(format!("PAM could not start (code {rc})"));
            }
            let auth_rc = auth(handle, 0);
            let result = if auth_rc == PAM_SUCCESS {
                let acct_rc = acct(handle, 0);
                Ok(acct_rc == PAM_SUCCESS)
            } else if matches!(
                auth_rc,
                PAM_AUTH_ERR
                    | PAM_CRED_INSUFFICIENT
                    | PAM_AUTHINFO_UNAVAIL
                    | PAM_USER_UNKNOWN
                    | PAM_MAXTRIES
                    | PAM_PERM_DENIED
            ) {
                Ok(false)
            } else {
                Err(format!("PAM authentication error (code {auth_rc})"))
            };
            end(handle, auth_rc);
            libc::dlclose(lib);
            result
        }
    }
}

// ---------------------------------------------------------------------------
// Account lookup
// ---------------------------------------------------------------------------

/// Resolve the real uid (not `$USER`) to its account name and home folder.
fn account_for_uid(uid: u32) -> Option<(String, String)> {
    let text = fs::read_to_string("/etc/passwd").ok()?;
    for line in text.lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() >= 7 && parts[2].parse::<u32>().ok() == Some(uid) {
            return Some((parts[0].to_string(), parts[5].to_string()));
        }
    }
    None
}

/// `passwd -S` status field of the account: "P" (usable password), "NP" (no
/// password), "L"/"LK" (locked). Returns None when it cannot be read.
fn password_status(user: &str) -> Option<String> {
    let out = Command::new("passwd")
        .args(["-S", user])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.split_whitespace().nth(1).map(|s| s.to_string())
}

fn toast(msg: &str) {
    let _ = Command::new("infinity-panel")
        .arg("--toast")
        .arg(msg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn log(msg: &str) {
    infinity_desktop::log(&format!("infinity-lock: {msg}"));
}

/// True only for the live ISO session: initramfs-init.sh mounts the squashfs
/// lower layer at /mnt/live-ro and runs an overlay root. The disk installer
/// excludes /mnt from its copy, so an installed system has a normal root
/// filesystem and no /mnt/live-ro.
fn is_live_boot() -> bool {
    let root_is_overlay = fs::read_to_string("/proc/mounts")
        .map(|text| {
            text.lines().any(|line| {
                let mut parts = line.split_whitespace();
                let _dev = parts.next();
                parts.next() == Some("/") && parts.next() == Some("overlay")
            })
        })
        .unwrap_or(false);
    root_is_overlay
        && std::path::Path::new("/mnt/live-ro/usr/bin/infinity-session").exists()
}

/// Shared rectangle of the "Enter Desktop" button on the live gate.
fn enter_button_rect(w: u32, h: u32) -> (f32, f32, f32, f32) {
    let wf = w as f32;
    let hf = h as f32;
    let bw = (wf * 0.22).clamp(180.0, 260.0);
    let bh = (hf * 0.064).clamp(40.0, 52.0);
    (((wf - bw) / 2.0).round(), (hf * 0.55).round(), bw, bh)
}

// ---------------------------------------------------------------------------
// Drawing (tiny-skia shapes + ab_glyph text)
// ---------------------------------------------------------------------------

fn load_font(paths: &[&str]) -> Option<FontArc> {
    for path in paths {
        if let Ok(bytes) = fs::read(path) {
            if let Ok(font) = FontArc::try_from_vec(bytes) {
                return Some(font);
            }
        }
    }
    None
}

fn measure_text(font: &FontArc, text: &str, size: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    text.chars()
        .map(|c| scaled.h_advance(scaled.glyph_id(c)))
        .sum()
}

/// Draw one line of text with its baseline at `baseline`, starting at `x`.
fn draw_text(
    pixmap: &mut Pixmap,
    font: &FontArc,
    text: &str,
    size: f32,
    x: f32,
    baseline: f32,
    color: [u8; 3],
    alpha: f32,
) -> f32 {
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let stride = pixmap.width();
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let mut pen = x;
    let mut prev = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            pen += scaled.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(scale, ab_glyph::point(pen, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let px = b.min.x as i32 + gx as i32;
                let py = b.min.y as i32 + gy as i32;
                if px < 0 || py < 0 || px >= pw || py >= ph {
                    return;
                }
                let a = (cov.clamp(0.0, 1.0) * alpha).clamp(0.0, 1.0);
                if a <= 0.0 {
                    return;
                }
                let data = pixmap.data_mut();
                let idx = ((py as u32 * stride + px as u32) * 4) as usize;
                for i in 0..3 {
                    let old = data[idx + i] as f32;
                    data[idx + i] = (old * (1.0 - a) + color[i] as f32 * a).round() as u8;
                }
                data[idx + 3] = 255;
            });
        }
        pen += scaled.h_advance(gid);
        prev = Some(gid);
    }
    pen - x
}

fn draw_text_centered(
    pixmap: &mut Pixmap,
    font: &FontArc,
    text: &str,
    size: f32,
    cx: f32,
    baseline: f32,
    color: [u8; 3],
    alpha: f32,
) {
    let width = measure_text(font, text, size);
    draw_text(pixmap, font, text, size, cx - width / 2.0, baseline, color, alpha);
}

fn fill_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, rgba: [u8; 4]) {
    if let Some(rect) = SkRect::from_xywh(x, y, w, h) {
        let mut paint = Paint::default();
        paint.set_color_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]);
        pixmap.as_mut().fill_rect(
            rect,
            &paint,
            Transform::identity(),
            None,
        );
    }
}

fn stroke_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, t: f32, rgba: [u8; 4]) {
    fill_rect(pixmap, x, y, w, t, rgba);
    fill_rect(pixmap, x, y + h - t, w, t, rgba);
    fill_rect(pixmap, x, y + t, t, h - 2.0 * t, rgba);
    fill_rect(pixmap, x + w - t, y + t, t, h - 2.0 * t, rgba);
}

/// Build the full-screen background (RGBA, opaque): the current wallpaper
/// cover-cropped and darkened for text contrast, or a solid dark gradient
/// when no wallpaper picture is available.
fn make_background(w: u32, h: u32, wallpaper: Option<&str>) -> Vec<u8> {
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut painted = false;
    if let Some(path) = wallpaper {
        if let Ok(bytes) = fs::read(path) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                let (iw, ih) = image::GenericImageView::dimensions(&rgba);
                if iw > 0 && ih > 0 {
                    let scale = (w as f32 / iw as f32).max(h as f32 / ih as f32);
                    let nw = ((iw as f32 * scale).ceil() as u32).max(w);
                    let nh = ((ih as f32 * scale).ceil() as u32).max(h);
                    let resized = image::imageops::resize(
                        &rgba,
                        nw,
                        nh,
                        image::imageops::FilterType::Triangle,
                    );
                    let ox = (nw - w) / 2;
                    let oy = (nh - h) / 2;
                    for y in 0..h {
                        for x in 0..w {
                            let p = resized.get_pixel(x + ox, y + oy);
                            let idx = ((y * w + x) * 4) as usize;
                            // 40 % picture + 60 % dark Infinity base.
                            out[idx] = ((p[0] as u32 * 40 + 10 * 60) / 100) as u8;
                            out[idx + 1] = ((p[1] as u32 * 40 + 12 * 60) / 100) as u8;
                            out[idx + 2] = ((p[2] as u32 * 40 + 18 * 60) / 100) as u8;
                            out[idx + 3] = 255;
                        }
                    }
                    painted = true;
                }
            }
        }
    }
    if !painted {
        for y in 0..h {
            let t = y as f32 / h.max(1) as f32;
            let r = (16.0 * (1.0 - t) + 9.0 * t) as u8;
            let g = (19.0 * (1.0 - t) + 11.0 * t) as u8;
            let b = (29.0 * (1.0 - t) + 17.0 * t) as u8;
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                out[idx] = r;
                out[idx + 1] = g;
                out[idx + 2] = b;
                out[idx + 3] = 255;
            }
        }
    }
    out
}

struct Look {
    username: String,
    password_len: usize,
    error: Option<String>,
    busy: bool,
    clock: String,
    date: String,
    accent: [u8; 3],
    wallpaper: Option<String>,
    login_mode: bool,
    live_bypass: bool,
}

fn render_surface(
    width: u32,
    height: u32,
    bg: &mut Option<Vec<u8>>,
    look: &Look,
    fonts: &(Option<FontArc>, Option<FontArc>),
) -> Option<Vec<u8>> {
    let w = width;
    let h = height;
    if w < 16 || h < 16 {
        return None;
    }
    if bg.is_none() {
        *bg = Some(make_background(w, h, look.wallpaper.as_deref()));
    }
    let mut pixmap = Pixmap::new(w, h)?;
    pixmap.data_mut().copy_from_slice(bg.as_ref()?);

    let wf = w as f32;
    let hf = h as f32;
    let cx = wf / 2.0;
    let (font_reg, font_bold) = fonts;

    // Clock and date.
    let clock_size = (hf * 0.13).clamp(40.0, 110.0);
    let date_size = (hf * 0.032).clamp(13.0, 24.0);
    let clock_baseline = hf * 0.27;
    if let Some(font) = font_bold.as_ref().or(font_reg.as_ref()) {
        draw_text_centered(
            &mut pixmap,
            font,
            &look.clock,
            clock_size,
            cx,
            clock_baseline,
            [230, 236, 245],
            1.0,
        );
    }
    if let Some(font) = font_reg {
        draw_text_centered(
            &mut pixmap,
            font,
            &look.date,
            date_size,
            cx,
            clock_baseline + clock_size * 0.42,
            [186, 196, 214],
            1.0,
        );
    }

    let user_size = (hf * 0.030).clamp(14.0, 22.0);
    if look.login_mode && look.live_bypass {
        // Live welcome gate: no password field. Enter or the button enters
        // the desktop immediately.
        let title_size = (hf * 0.045).clamp(24.0, 40.0);
        let title_baseline = hf * 0.44;
        if let Some(font) = font_bold.as_ref().or(font_reg.as_ref()) {
            draw_text_centered(
                &mut pixmap,
                font,
                "Welcome to Infinity OS",
                title_size,
                cx,
                title_baseline,
                [230, 236, 245],
                1.0,
            );
        }
        if let Some(font) = font_reg {
            draw_text_centered(
                &mut pixmap,
                font,
                &format!("Live session — {}", look.username),
                user_size,
                cx,
                title_baseline + user_size * 1.9,
                [186, 196, 214],
                1.0,
            );
        }
        let (bx, by, bw, bh) = enter_button_rect(w, h);
        fill_rect(
            &mut pixmap,
            bx,
            by,
            bw,
            bh,
            [look.accent[0], look.accent[1], look.accent[2], 255],
        );
        let btn_size = (hf * 0.030).clamp(15.0, 21.0);
        if let Some(font) = font_bold.as_ref().or(font_reg.as_ref()) {
            draw_text_centered(
                &mut pixmap,
                font,
                "Enter Desktop",
                btn_size,
                cx,
                by + bh / 2.0 + btn_size * 0.35,
                [10, 12, 18],
                1.0,
            );
        }
        if let Some(font) = font_reg {
            draw_text_centered(
                &mut pixmap,
                font,
                "Live session — no password needed. Press Enter or click Enter Desktop.",
                12.0,
                cx,
                by + bh + 30.0,
                [154, 164, 184],
                1.0,
            );
        }
        if let (Some(font), Some(err)) = (font_reg, look.error.as_deref()) {
            draw_text_centered(
                &mut pixmap,
                font,
                err,
                13.0,
                cx,
                by + bh + 54.0,
                [248, 113, 113],
                1.0,
            );
        }
    } else {
        // Account name above the password field.
        let user_baseline = hf * 0.46;
        if let Some(font) = font_reg {
            draw_text_centered(
                &mut pixmap,
                font,
                &look.username,
                user_size,
                cx,
                user_baseline,
                [230, 236, 245],
                1.0,
            );
        }

        // Password field.
        let box_w = (wf * 0.36).clamp(260.0, 420.0);
        let box_h = (hf * 0.072).clamp(44.0, 58.0);
        let box_x = ((wf - box_w) / 2.0).round();
        let box_y = (user_baseline + 16.0).round();
        fill_rect(&mut pixmap, box_x, box_y, box_w, box_h, [18, 22, 34, 232]);
        let border = if look.busy {
            [90, 110, 135, 255]
        } else {
            [look.accent[0], look.accent[1], look.accent[2], 255]
        };
        stroke_rect(&mut pixmap, box_x, box_y, box_w, box_h, 1.5, border);

        let input_size = (hf * 0.028).clamp(14.0, 20.0);
        let input_baseline = box_y + box_h / 2.0 + input_size * 0.35;
        if let Some(font) = font_reg {
            if look.password_len == 0 {
                draw_text(
                    &mut pixmap,
                    font,
                    "Password",
                    input_size,
                    box_x + 16.0,
                    input_baseline,
                    [130, 138, 152],
                    1.0,
                );
            } else {
                let dots: String = "•".repeat(look.password_len.min(28));
                draw_text(
                    &mut pixmap,
                    font,
                    &dots,
                    input_size,
                    box_x + 16.0,
                    input_baseline,
                    [230, 236, 245],
                    1.0,
                );
            }
        }

        // Error feedback and hint.
        if let (Some(font), Some(err)) = (font_reg, look.error.as_deref()) {
            draw_text_centered(
                &mut pixmap,
                font,
                err,
                13.0,
                cx,
                box_y + box_h + 28.0,
                [248, 113, 113],
                1.0,
            );
        }
        if let Some(font) = font_reg {
            draw_text_centered(
                &mut pixmap,
                font,
                if look.busy {
                    "Checking password…"
                } else if look.login_mode {
                    "Press Enter to sign in"
                } else {
                    "Press Enter to unlock"
                },
                12.0,
                cx,
                hf * 0.90,
                [154, 164, 184],
                1.0,
            );
        }
    }

    // RGBA premultiplied (opaque) -> ARGB8888 little-endian bytes (B,G,R,A).
    let data = pixmap.data();
    let mut out = Vec::with_capacity(data.len());
    for px in data.chunks_exact(4) {
        out.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Wayland session lock client
// ---------------------------------------------------------------------------

struct LockSurface {
    surface: wl_surface::WlSurface,
    lock_surface: ExtSessionLockSurfaceV1,
    width: u32,
    height: u32,
    bg: Option<Vec<u8>>,
    buffer: Option<wl_buffer::WlBuffer>,
    pending: Option<(u32, u32, u32)>,
}

struct State {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    seat: Option<wl_seat::WlSeat>,
    lock_manager: Option<ExtSessionLockManagerV1>,
    outputs: HashMap<u32, wl_output::WlOutput>,
    output_order: Vec<u32>,
    lock: Option<ExtSessionLockV1>,
    surfaces: Vec<LockSurface>,
    locked: bool,
    finished: bool,
    unlocked: bool,
    shift: bool,
    password: String,
    error: Option<String>,
    busy: bool,
    auth_tx: Sender<Result<bool, String>>,
    auth_rx: Receiver<Result<bool, String>>,
    username: String,
    accent: [u8; 3],
    wallpaper: Option<String>,
    font_reg: Option<FontArc>,
    font_bold: Option<FontArc>,
    clock: String,
    date: String,
    dirty: bool,
    login_mode: bool,
    live_bypass: bool,
    pointer: (f64, f64),
    pointer_size: (u32, u32),
}

impl State {
    fn submit(&mut self) {
        if self.busy || self.unlocked {
            return;
        }
        self.error = None;
        if self.login_mode && self.live_bypass {
            // Enter-to-continue is allowed only on the live image.
            self.unlocked = true;
            self.dirty = true;
            return;
        }
        if self.password.is_empty() {
            self.error = Some("Enter your password".to_string());
            self.dirty = true;
            return;
        }
        self.busy = true;
        self.dirty = true;
        let user = self.username.clone();
        let mut pass = std::mem::take(&mut self.password);
        let tx = self.auth_tx.clone();
        std::thread::spawn(move || {
            let result = pam::authenticate(&user, &pass);
            // Scrub the password bytes before the buffer is reused or freed.
            unsafe {
                for b in pass.as_bytes_mut() {
                    *b = 0;
                }
            }
            let _ = tx.send(result);
        });
    }

    fn key_pressed(&mut self, raw_key: u32) {
        if self.unlocked {
            return;
        }
        let code = raw_key.saturating_sub(8);
        if self.login_mode && self.live_bypass {
            if code == 28 || code == 96 {
                self.submit();
            }
            return;
        }
        match code {
            28 | 96 => self.submit(),
            14 => {
                if !self.password.is_empty() {
                    self.password.pop();
                    self.error = None;
                    self.dirty = true;
                }
            }
            1 => {} // Escape does not dismiss the lock screen.
            _ => {
                if let Some(ch) = key_char(code, self.shift) {
                    if self.password.len() < 128 {
                        self.password.push(ch);
                        self.error = None;
                        self.dirty = true;
                    }
                }
            }
        }
    }
}

/// Evdev key code (key value minus 8) to a character for the US layout.
fn key_char(code: u32, shift: bool) -> Option<char> {
    let pair: (char, char) = match code {
        2 => ('1', '!'),
        3 => ('2', '@'),
        4 => ('3', '#'),
        5 => ('4', '$'),
        6 => ('5', '%'),
        7 => ('6', '^'),
        8 => ('7', '&'),
        9 => ('8', '*'),
        10 => ('9', '('),
        11 => ('0', ')'),
        12 => ('-', '_'),
        13 => ('=', '+'),
        16 => ('q', 'Q'),
        17 => ('w', 'W'),
        18 => ('e', 'E'),
        19 => ('r', 'R'),
        20 => ('t', 'T'),
        21 => ('y', 'Y'),
        22 => ('u', 'U'),
        23 => ('i', 'I'),
        24 => ('o', 'O'),
        25 => ('p', 'P'),
        26 => ('[', '{'),
        27 => (']', '}'),
        30 => ('a', 'A'),
        31 => ('s', 'S'),
        32 => ('d', 'D'),
        33 => ('f', 'F'),
        34 => ('g', 'G'),
        35 => ('h', 'H'),
        36 => ('j', 'J'),
        37 => ('k', 'K'),
        38 => ('l', 'L'),
        39 => (';', ':'),
        40 => ('\'', '"'),
        41 => ('`', '~'),
        43 => ('\\', '|'),
        44 => ('z', 'Z'),
        45 => ('x', 'X'),
        46 => ('c', 'C'),
        47 => ('v', 'V'),
        48 => ('b', 'B'),
        49 => ('n', 'N'),
        50 => ('m', 'M'),
        51 => (',', '<'),
        52 => ('.', '>'),
        53 => ('/', '?'),
        57 => (' ', ' '),
        71 => ('7', '7'),
        72 => ('8', '8'),
        73 => ('9', '9'),
        75 => ('4', '4'),
        76 => ('5', '5'),
        77 => ('6', '6'),
        79 => ('1', '1'),
        80 => ('2', '2'),
        81 => ('3', '3'),
        82 => ('0', '0'),
        _ => return None,
    };
    Some(if shift { pair.1 } else { pair.0 })
}

/// Create a shared-memory buffer with the given ARGB8888 pixels.
fn create_buffer(
    shm: &wl_shm::WlShm,
    qh: &QueueHandle<State>,
    bgra: &[u8],
    width: u32,
    height: u32,
) -> Option<wl_buffer::WlBuffer> {
    let size = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if bgra.len() < size {
        return None;
    }
    unsafe {
        let fd = libc::memfd_create(
            b"infinity-lock\0".as_ptr() as *const c_char,
            libc::MFD_CLOEXEC,
        );
        if fd < 0 {
            return None;
        }
        let owned = OwnedFd::from_raw_fd(fd);
        if libc::ftruncate(owned.as_raw_fd(), size as libc::off_t) != 0 {
            return None;
        }
        let ptr = libc::mmap(
            std::ptr::null_mut(),
            size,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            owned.as_raw_fd(),
            0,
        );
        if ptr == libc::MAP_FAILED {
            return None;
        }
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), ptr as *mut u8, size);
        libc::munmap(ptr, size);
        let pool = shm.create_pool(owned.as_fd(), size as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            width as i32,
            height as i32,
            (width * 4) as i32,
            wl_shm::Format::Argb8888,
            qh,
            (),
        );
        pool.destroy();
        Some(buffer)
    }
}

fn render_all(state: &mut State, shm: &wl_shm::WlShm, qh: &QueueHandle<State>) {
    let look_base = Look {
        username: state.username.clone(),
        password_len: state.password.chars().count(),
        error: state.error.clone(),
        busy: state.busy,
        clock: state.clock.clone(),
        date: state.date.clone(),
        accent: state.accent,
        wallpaper: state.wallpaper.clone(),
        login_mode: state.login_mode,
        live_bypass: state.live_bypass,
    };
    let fonts = (state.font_reg.clone(), state.font_bold.clone());
    let mut changed = false;
    for surf in state.surfaces.iter_mut() {
        if let Some((serial, cw, ch)) = surf.pending.take() {
            surf.lock_surface.ack_configure(serial);
            if cw != surf.width || ch != surf.height {
                surf.width = cw;
                surf.height = ch;
                surf.bg = None;
            }
        }
        if surf.width == 0 || surf.height == 0 {
            continue;
        }
        if let Some(bgra) =
            render_surface(surf.width, surf.height, &mut surf.bg, &look_base, &fonts)
        {
            if let Some(buffer) = create_buffer(shm, qh, &bgra, surf.width, surf.height) {
                surf.surface.attach(Some(&buffer), 0, 0);
                surf.surface
                    .damage(0, 0, surf.width as i32, surf.height as i32);
                surf.surface.commit();
                if let Some(old) = surf.buffer.replace(buffer) {
                    old.destroy();
                }
                changed = true;
            }
        }
    }
    let _ = changed;
}

// Wayland dispatch glue.

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: ignore wl_output::WlOutput);
delegate_noop!(State: ignore ExtSessionLockManagerV1);

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" if state.compositor.is_none() => {
                    state.compositor = Some(registry.bind::<wl_compositor::WlCompositor, _, _>(
                        name,
                        version.min(4),
                        qh,
                        (),
                    ));
                }
                "wl_shm" if state.shm.is_none() => {
                    state.shm = Some(registry.bind::<wl_shm::WlShm, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    ));
                }
                "wl_seat" if state.seat.is_none() => {
                    state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(
                        name,
                        version.min(7),
                        qh,
                        (),
                    ));
                }
                "wl_output" => {
                    let output = registry.bind::<wl_output::WlOutput, _, _>(
                        name,
                        version.min(4),
                        qh,
                        (),
                    );
                    let id = output.id().protocol_id();
                    if !state.outputs.contains_key(&id) {
                        state.output_order.push(id);
                        state.outputs.insert(id, output);
                    }
                }
                "ext_session_lock_manager_v1" if state.lock_manager.is_none() => {
                    state.lock_manager = Some(registry.bind::<ExtSessionLockManagerV1, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    ));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        {
            if capabilities.contains(wl_seat::Capability::Keyboard) {
                seat.get_keyboard(qh, ());
            }
            if capabilities.contains(wl_seat::Capability::Pointer) {
                seat.get_pointer(qh, ());
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _pointer: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface,
                surface_x,
                surface_y,
                ..
            } => {
                if let Some(surf) = state.surfaces.iter().find(|s| s.surface.id() == surface.id())
                {
                    state.pointer_size = (surf.width, surf.height);
                }
                state.pointer = (surface_x, surface_y);
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer = (surface_x, surface_y);
            }
            wl_pointer::Event::Button {
                button,
                state: WEnum::Value(button_state),
                ..
            } => {
                // Left click on the "Enter Desktop" button of the live gate.
                if button_state == wl_pointer::ButtonState::Pressed
                    && button == 0x110
                    && state.login_mode
                    && state.live_bypass
                {
                    let (w, h) = state.pointer_size;
                    if w > 0 && h > 0 {
                        let (bx, by, bw, bh) = enter_button_rect(w, h);
                        let (px, py) = state.pointer;
                        if px >= bx as f64
                            && px <= (bx + bw) as f64
                            && py >= by as f64
                            && py <= (by + bh) as f64
                        {
                            state.unlocked = true;
                            state.dirty = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _keyboard: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(key_state),
                ..
            } => {
                if key_state == wl_keyboard::KeyState::Pressed {
                    state.key_pressed(key);
                }
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed, ..
            } => {
                state.shift = (mods_depressed & 1) != 0;
            }
            // The keymap fd is closed when its OwnedFd is dropped here; the
            // lock screen uses a fixed US layout table.
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockV1, ()> for State {
    fn event(
        state: &mut Self,
        _lock: &ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_session_lock_v1::Event::Locked => {
                state.locked = true;
                log("session locked (ext-session-lock-v1)");
            }
            ext_session_lock_v1::Event::Finished => {
                state.finished = true;
                log("compositor refused or ended the session lock");
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        lock_surface: &ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            if let Some(surf) = state
                .surfaces
                .iter_mut()
                .find(|s| s.lock_surface.id() == lock_surface.id())
            {
                surf.pending = Some((serial, width, height));
                state.dirty = true;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

fn resolve_wallpaper(prefs: &DesktopPrefs, home: &str) -> Option<String> {
    if let Some(path) = prefs.wallpaper.strip_prefix("image:") {
        if !path.is_empty() && std::path::Path::new(path).is_file() {
            return Some(path.to_string());
        }
        return None;
    }
    let preset = prefs.wallpaper.as_str();
    let user_file = format!("{home}/.local/share/backgrounds/infinity/{preset}.png");
    if std::path::Path::new(&user_file).is_file() {
        return Some(user_file);
    }
    icons::wallpaper_file(preset)
}

fn main() {
    // `--login` is the session login gate started by infinity-session before
    // the taskbar: the live image gets Enter/click-to-enter with no password,
    // an installed system requires real PAM authentication.
    let login_mode = std::env::args().skip(1).any(|arg| arg == "--login");
    // Real uid, resolved through /etc/passwd (never $USER).
    let uid = unsafe { libc::getuid() };
    let Some((username, home)) = account_for_uid(uid) else {
        log(&format!("cannot resolve uid {uid} in /etc/passwd; not locking"));
        if login_mode {
            std::process::exit(2);
        }
        return;
    };

    let live_boot = is_live_boot();
    let live_bypass = login_mode && live_boot && username == "live";
    log(&format!(
        "mode: {} user={username} live_boot={live_boot} live_bypass={live_bypass}",
        if login_mode { "login-gate" } else { "lock" }
    ));

    // Fail safely for accounts without a usable password (the live image
    // user): explain it instead of locking the user out. On an installed
    // system the login gate never bypasses authentication: PAM stays in
    // charge and the status is only shown as a hint.
    let mut initial_error: Option<String> = None;
    if let Some(status) = password_status(&username) {
        if status != "P" {
            if !login_mode {
                let msg = format!(
                    "Lock not available: account '{username}' has no usable password (status {status}). Set a password in Settings first."
                );
                log(&msg);
                toast(&msg);
                return;
            }
            let msg = format!(
                "Account '{username}' has no usable password (status {status})."
            );
            log(&msg);
            initial_error = Some(msg);
        }
    }

    let prefs = system::load_prefs();
    let accent = [
        prefs.accent.r(),
        prefs.accent.g(),
        prefs.accent.b(),
    ];
    let wallpaper = resolve_wallpaper(&prefs, &home);
    let font_reg = load_font(&[
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf",
    ]);
    let font_bold = load_font(&[
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Bold.ttf",
    ]);
    if font_reg.is_none() {
        log("warning: no font file found; lock screen text will be empty");
    }

    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("Cannot lock the session: no Wayland display ({err})");
            log(&msg);
            toast(&msg);
            if login_mode {
                std::process::exit(2);
            }
            return;
        }
    };
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());

    let (clock, date) = system::clock_strings(&prefs);
    let (auth_tx, auth_rx) = channel::<Result<bool, String>>();
    let mut state = State {
        compositor: None,
        shm: None,
        seat: None,
        lock_manager: None,
        outputs: HashMap::new(),
        output_order: Vec::new(),
        lock: None,
        surfaces: Vec::new(),
        locked: false,
        finished: false,
        unlocked: false,
        shift: false,
        password: String::new(),
        error: if live_bypass { None } else { initial_error },
        busy: false,
        auth_tx,
        auth_rx,
        username,
        accent,
        wallpaper,
        font_reg,
        font_bold,
        clock,
        date,
        dirty: true,
        login_mode,
        live_bypass,
        pointer: (0.0, 0.0),
        pointer_size: (0, 0),
    };

    if let Err(err) = queue.roundtrip(&mut state) {
        log(&format!("Wayland roundtrip failed: {err}"));
        return;
    }
    if state.compositor.is_none() || state.shm.is_none() || state.lock_manager.is_none() {
        let msg = "Cannot lock the session: the compositor has no ext-session-lock-v1 support";
        log(msg);
        toast(msg);
        if login_mode {
            std::process::exit(2);
        }
        return;
    }
    let compositor = state.compositor.clone().unwrap();
    let manager = state.lock_manager.clone().unwrap();

    // Lock the session and create one lock surface for every output at once
    // (the protocol asks clients to do this right after ext_session_lock_v1).
    let lock = manager.lock(&qh, ());
    state.lock = Some(lock.clone());
    for id in state.output_order.clone() {
        let Some(output) = state.outputs.get(&id).cloned() else {
            continue;
        };
        let surface = compositor.create_surface(&qh, ());
        let lock_surface = lock.get_lock_surface(&surface, &output, &qh, ());
        state.surfaces.push(LockSurface {
            surface,
            lock_surface,
            width: 0,
            height: 0,
            bg: None,
            buffer: None,
            pending: None,
        });
    }
    if state.surfaces.is_empty() {
        log("no outputs reported by the compositor; cannot create a lock surface");
        let _ = lock.destroy();
        if login_mode {
            std::process::exit(2);
        }
        return;
    }
    let _ = queue.roundtrip(&mut state);

    // Main loop: Wayland events, PAM result, clock tick.
    loop {
        if state.unlocked || state.finished {
            break;
        }
        // Auth result from the worker thread.
        while let Ok(result) = state.auth_rx.try_recv() {
            state.busy = false;
            state.dirty = true;
            match result {
                Ok(true) => {
                    state.unlocked = true;
                }
                Ok(false) => {
                    state.error = Some("Incorrect password. Try again.".to_string());
                }
                Err(msg) => {
                    state.error = Some(format!("Cannot verify password: {msg}"));
                }
            }
        }
        // Live clock (and date) update.
        let (clock, date) = system::clock_strings(&prefs);
        if clock != state.clock || date != state.date {
            state.clock = clock;
            state.date = date;
            state.dirty = true;
        }
        if state.unlocked || state.finished {
            break;
        }
        if state.dirty {
            if let Some(shm) = state.shm.clone() {
                render_all(&mut state, &shm, &qh);
                state.dirty = false;
            }
        }
        if let Err(err) = queue.flush() {
            log(&format!("Wayland flush failed: {err}"));
            state.finished = true;
            break;
        }
        if let Some(guard) = queue.prepare_read() {
            let fd = guard.connection_fd().as_raw_fd();
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let rc = unsafe { libc::poll(&mut pfd, 1, 200) };
            if rc > 0 && (pfd.revents & libc::POLLIN) != 0 {
                let _ = guard.read();
            }
        }
        if let Err(err) = queue.dispatch_pending(&mut state) {
            log(&format!("Wayland dispatch failed: {err}"));
            state.finished = true;
            break;
        }
    }

    if state.unlocked {
        // Unlock first, then destroy the lock surfaces, then sync with the
        // compositor so the unlock request is processed before we exit.
        if let Some(lock) = state.lock.take() {
            lock.unlock_and_destroy();
        }
        for surf in state.surfaces.drain(..) {
            surf.lock_surface.destroy();
            surf.surface.destroy();
            if let Some(buffer) = surf.buffer {
                buffer.destroy();
            }
        }
        let _ = queue.roundtrip(&mut state);
        log(if login_mode {
            "login gate unlocked"
        } else {
            "session unlocked"
        });
        if login_mode {
            std::process::exit(0);
        }
    } else if login_mode {
        // The gate ended without authentication (compositor refused the lock
        // or the session ended): infinity-session decides whether a live
        // fallback is allowed; an installed system stays locked out.
        log("login gate ended without authentication");
        std::process::exit(2);
    } else {
        // Never exit while the session is still locked: if the lock was not
        // granted (finished) there is nothing to release; otherwise keep the
        // process alive so the session stays locked as the protocol requires.
        if !state.locked {
            if let Some(lock) = state.lock.take() {
                let _ = lock.destroy();
            }
            let msg = "Session lock was refused by the compositor (is another lock screen active?)";
            log(msg);
            toast(msg);
        } else {
            log("lock screen ended unexpectedly while locked; keeping the session locked");
            loop {
                std::thread::sleep(Duration::from_secs(3600));
            }
        }
    }
}
