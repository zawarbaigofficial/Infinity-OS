// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! infinity-powerd — power, battery and idle management daemon for Infinity OS.
//!
//! Runs as the desktop user on the session bus and watches:
//!   * Battery / power state via UPower over D-Bus, with a fallback to
//!     `/sys/class/power_supply` when UPower is not running.
//!   * Low-battery warnings through `org.freedesktop.Notifications`
//!     (`infinity-notify`), with a direct `infinity-panel --toast` fallback.
//!   * Lid close through UPower `LidIsClosed` or `/proc/acpi/button/lid`.
//!     The policy is `lid_close_action` (`ignore`, `lock` or `suspend`).
//!     A live USB session never suspends: a `suspend` policy falls back to
//!     locking instead.
//!   * Idle time through the Wayland `ext-idle-notify-v1` protocol. Timeouts
//!     come from `settings.conf` (`idle_dim_min`, `idle_lock_min`,
//!     `idle_suspend_min`, all clamped to safe ranges; 0 disables an action).
//!     Screen blanking uses `wlopm`; locking starts `infinity-lock`.
//!
//! If the compositor does not advertise `ext-idle-notify-v1`, idle actions
//! are disabled with a log message; battery and lid monitoring keep working.

use std::collections::HashMap;
use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

use infinity_control::{config_value, read_config};

const TAG: &str = "infinity-powerd";

fn log(msg: &str) {
    let line = format!("{TAG}: {msg}");
    println!("{line}");
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/infinity-powerd.log")
    {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
}

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum LidAction {
    Ignore,
    Lock,
    Suspend,
}

#[derive(Clone, PartialEq, Eq)]
struct Config {
    idle_enabled: bool,
    idle_dim_min: u32,
    idle_lock_min: u32,
    idle_suspend_min: u32,
    lid_action: LidAction,
}

fn parse_clamped(map: &std::collections::BTreeMap<String, String>, key: &str, default: u32, min: u32, max: u32) -> u32 {
    config_value(map, key, &default.to_string())
        .parse::<u32>()
        .unwrap_or(default)
        .clamp(min, max)
}

fn load_config() -> Config {
    let map = read_config();
    Config {
        idle_enabled: config_value(&map, "idle_enabled", "true") != "false",
        idle_dim_min: parse_clamped(&map, "idle_dim_min", 5, 0, 120),
        idle_lock_min: parse_clamped(&map, "idle_lock_min", 10, 0, 240),
        idle_suspend_min: parse_clamped(&map, "idle_suspend_min", 0, 0, 240),
        lid_action: match config_value(&map, "lid_close_action", "lock").as_str() {
            "ignore" => LidAction::Ignore,
            "suspend" => LidAction::Suspend,
            _ => LidAction::Lock,
        },
    }
}

// ---------------------------------------------------------------------------
// Notifications
// ---------------------------------------------------------------------------

fn notify(summary: &str, body: &str) {
    log(&format!("notification: {summary}: {body}"));
    let mut sent = false;
    if let Ok(conn) = zbus::blocking::Connection::session() {
        let hints: HashMap<String, zbus::zvariant::Value<'_>> = HashMap::new();
        let args = (
            "Infinity Power",
            0u32,
            "battery-caution",
            summary,
            body,
            Vec::<String>::new(),
            hints,
            8000i32,
        );
        sent = conn
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &args,
            )
            .is_ok();
    }
    if !sent {
        // Fallback: the notification daemon is not on the session bus; ask the
        // panel for a toast window directly.
        let text = format!("{summary} — {body}");
        match Command::new("infinity-panel")
            .arg("--toast")
            .arg(&text)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => {}
            Err(err) => log(&format!("toast fallback failed: {err}")),
        }
    }
}

// ---------------------------------------------------------------------------
// UPower (system bus) with /sys/class/power_supply fallback
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChargeState {
    Charging,
    Discharging,
    Full,
    Unknown,
}

impl ChargeState {
    fn label(self) -> &'static str {
        match self {
            ChargeState::Charging => "Charging",
            ChargeState::Discharging => "Discharging",
            ChargeState::Full => "Full",
            ChargeState::Unknown => "Unknown",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Battery {
    percent: u32,
    state: ChargeState,
}

struct Upower {
    conn: zbus::blocking::Connection,
}

impl Upower {
    fn connect() -> Option<Self> {
        zbus::blocking::Connection::system()
            .ok()
            .map(|conn| Self { conn })
    }

    fn battery(&self) -> Option<Battery> {
        let proxy = zbus::blocking::Proxy::new(
            &self.conn,
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower/devices/DisplayDevice",
            "org.freedesktop.UPower.Device",
        )
        .ok()?;
        let present = proxy.get_property::<bool>("IsPresent").unwrap_or(false);
        if !present {
            return None;
        }
        let percent = proxy.get_property::<f64>("Percentage").ok()?;
        let state = proxy.get_property::<u32>("State").unwrap_or(0);
        let state = match state {
            1 | 5 => ChargeState::Charging,
            2 | 3 | 6 => ChargeState::Discharging,
            4 => ChargeState::Full,
            _ => ChargeState::Unknown,
        };
        Some(Battery {
            percent: percent.round().clamp(0.0, 100.0) as u32,
            state,
        })
    }

    fn lid_closed(&self) -> Option<bool> {
        let proxy = zbus::blocking::Proxy::new(
            &self.conn,
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower",
            "org.freedesktop.UPower",
        )
        .ok()?;
        proxy.get_property::<bool>("LidIsClosed").ok()
    }

    fn suspend(&self) -> Result<(), String> {
        let proxy = zbus::blocking::Proxy::new(
            &self.conn,
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower",
            "org.freedesktop.UPower",
        )
        .map_err(|e| e.to_string())?;
        proxy
            .call_method("Suspend", &())
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

fn read_number(path: &std::path::Path) -> Option<f64> {
    fs::read_to_string(path).ok()?.trim().parse::<f64>().ok()
}

fn battery_sysfs() -> Option<Battery> {
    let entries = fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let dir = entry.path();
        let kind = fs::read_to_string(dir.join("type")).unwrap_or_default();
        if !name.starts_with("BAT") && kind.trim() != "Battery" {
            continue;
        }
        let mut percent = read_number(&dir.join("capacity")).map(|v| v.round() as u32);
        if percent.is_none() {
            let now = read_number(&dir.join("energy_now"))
                .or_else(|| read_number(&dir.join("charge_now")));
            let full = read_number(&dir.join("energy_full"))
                .or_else(|| read_number(&dir.join("charge_full")));
            if let (Some(now), Some(full)) = (now, full) {
                if full > 0.0 {
                    percent = Some(((now / full) * 100.0).round().clamp(0.0, 100.0) as u32);
                }
            }
        }
        let Some(percent) = percent else {
            continue;
        };
        let status = fs::read_to_string(dir.join("status")).unwrap_or_default();
        let state = match status.trim().to_ascii_lowercase().as_str() {
            "charging" | "pending-charge" => ChargeState::Charging,
            "discharging" | "not charging" => ChargeState::Discharging,
            "full" => ChargeState::Full,
            _ => ChargeState::Unknown,
        };
        return Some(Battery {
            percent: percent.min(100),
            state,
        });
    }
    None
}

fn read_battery(upower: &mut Option<Upower>) -> Option<Battery> {
    if upower.is_none() {
        *upower = Upower::connect();
    }
    if let Some(u) = upower.as_ref() {
        if let Some(b) = u.battery() {
            return Some(b);
        }
    }
    battery_sysfs()
}

fn read_lid(upower: &mut Option<Upower>) -> Option<bool> {
    // sysfs/procfs first: it works without UPower.
    if let Ok(entries) = fs::read_dir("/proc/acpi/button/lid") {
        for entry in entries.flatten() {
            if let Ok(state) = fs::read_to_string(entry.path().join("state")) {
                match state.trim() {
                    "closed" => return Some(true),
                    "open" => return Some(false),
                    _ => {}
                }
            }
        }
    }
    if upower.is_none() {
        *upower = Upower::connect();
    }
    upower.as_ref().and_then(|u| u.lid_closed())
}

/// True when the root file system is the RAM overlay of the live image.
fn is_live() -> bool {
    let Ok(mounts) = fs::read_to_string("/proc/mounts") else {
        return false;
    };
    for line in mounts.lines() {
        let mut fields = line.split_whitespace();
        let _dev = fields.next();
        let mount = fields.next();
        let fstype = fields.next();
        if mount == Some("/") {
            return matches!(fstype, Some("overlay") | Some("squashfs") | Some("tmpfs"));
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Power actions
// ---------------------------------------------------------------------------

fn connected_outputs() -> Vec<String> {
    let mut outputs = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some((card, output)) = name.split_once('-') else {
                continue;
            };
            if !card.starts_with("card") || output.is_empty() {
                continue;
            }
            let status = fs::read_to_string(entry.path().join("status")).unwrap_or_default();
            if status.trim() == "connected" {
                outputs.push(output.to_string());
            }
        }
    }
    outputs.sort();
    outputs.dedup();
    outputs
}

/// Turn the connected outputs on or off with `wlopm` (wlr-output-power-
/// management). Returns true when every output accepted the request.
fn set_screen_power(on: bool) -> bool {
    let outputs = connected_outputs();
    if outputs.is_empty() {
        log("screen power: no connected outputs");
        return false;
    }
    let flag = if on { "--on" } else { "--off" };
    let mut ok = true;
    for output in outputs {
        match Command::new("wlopm")
            .arg(flag)
            .arg(&output)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => {
                log(&format!("screen power: wlopm {flag} {output} exited {status}"));
                ok = false;
            }
            Err(err) => {
                log(&format!("screen power: cannot run wlopm: {err}"));
                return false;
            }
        }
    }
    ok
}

fn spawn_lock(lock_child: &mut Option<Child>) -> bool {
    if let Some(child) = lock_child.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            log("lock screen already running");
            return false;
        }
    }
    match Command::new("infinity-lock")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => {
            *lock_child = Some(child);
            log("lock screen requested (infinity-lock)");
            true
        }
        Err(err) => {
            log(&format!("cannot start infinity-lock: {err}"));
            false
        }
    }
}

fn suspend_now(upower: &mut Option<Upower>) -> bool {
    if is_live() {
        log("suspend skipped: live USB session");
        return false;
    }
    if upower.is_none() {
        *upower = Upower::connect();
    }
    if let Some(u) = upower.as_ref() {
        match u.suspend() {
            Ok(()) => {
                log("suspend requested through UPower");
                return true;
            }
            Err(err) => log(&format!("UPower Suspend failed: {err}")),
        }
    } else {
        log("suspend unavailable: no system bus / UPower");
    }
    false
}

fn handle_lid_close(cfg: &Config, lock_child: &mut Option<Child>, upower: &mut Option<Upower>) {
    log("lid closed");
    match cfg.lid_action {
        LidAction::Ignore => log("lid policy: ignore"),
        LidAction::Lock => {
            spawn_lock(lock_child);
        }
        LidAction::Suspend => {
            if is_live() {
                // The live image runs from a RAM overlay on a USB stick; a
                // suspend/resume cycle there can drop the session. Lock only.
                log("lid policy: suspend is disabled on the live USB session; locking instead");
                spawn_lock(lock_child);
            } else if !suspend_now(upower) {
                log("suspend failed; locking instead");
                spawn_lock(lock_child);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Wayland ext-idle-notify-v1
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum IdleKind {
    Dim,
    Lock,
    Suspend,
}

#[derive(Default)]
struct IdleState {
    seat: Option<wl_seat::WlSeat>,
    notifier: Option<ExtIdleNotifierV1>,
    notifications: Vec<ExtIdleNotificationV1>,
    pending: Vec<(IdleKind, bool)>,
}

delegate_noop!(IdleState: ignore wl_seat::WlSeat);
delegate_noop!(IdleState: ignore ExtIdleNotifierV1);

impl Dispatch<wl_registry::WlRegistry, ()> for IdleState {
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
            if interface == "wl_seat" && state.seat.is_none() {
                state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(
                    name,
                    version.min(7),
                    qh,
                    (),
                ));
            }
            if interface == "ext_idle_notifier_v1" && state.notifier.is_none() {
                state.notifier = Some(registry.bind::<ExtIdleNotifierV1, _, _>(
                    name,
                    version.min(2),
                    qh,
                    (),
                ));
            }
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, IdleKind> for IdleState {
    fn event(
        state: &mut Self,
        _notification: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        kind: &IdleKind,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let idled = matches!(event, ext_idle_notification_v1::Event::Idled);
        state.pending.push((*kind, idled));
    }
}

struct Wayland {
    // Kept alive for the event queue's lifetime.
    _conn: Connection,
    queue: wayland_client::EventQueue<IdleState>,
    state: IdleState,
}

/// Connect to a Wayland socket without touching the session environment.
/// `WAYLAND_DISPLAY` is not set in `infinity-session.sh` before labwc starts,
/// so fall back to the compositor's default socket names when it is missing.
fn connect_wayland() -> Result<Connection, String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return Connection::connect_to_env().map_err(|e| e.to_string());
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/user/1000"));
    for i in 0..4 {
        let path = dir.join(format!("wayland-{i}"));
        if !path.exists() {
            continue;
        }
        if let Ok(stream) = UnixStream::connect(&path) {
            return Connection::from_socket(stream).map_err(|e| e.to_string());
        }
    }
    Err(format!("no Wayland socket in {}", dir.display()))
}

fn apply_idle_config(wl: &mut Wayland, cfg: &Config) {
    for notification in wl.state.notifications.drain(..) {
        notification.destroy();
    }
    if !cfg.idle_enabled {
        return;
    }
    let Some(notifier) = wl.state.notifier.clone() else {
        return;
    };
    let Some(seat) = wl.state.seat.clone() else {
        return;
    };
    let qh = wl.queue.handle();
    for (kind, minutes) in [
        (IdleKind::Dim, cfg.idle_dim_min),
        (IdleKind::Lock, cfg.idle_lock_min),
        (IdleKind::Suspend, cfg.idle_suspend_min),
    ] {
        if minutes == 0 {
            continue;
        }
        let timeout = minutes.saturating_mul(60_000);
        let notification = notifier.get_idle_notification(timeout, &seat, &qh, kind);
        wl.state.notifications.push(notification);
    }
    log(&format!(
        "idle timers: dim={}m lock={}m suspend={}m (enabled={})",
        cfg.idle_dim_min, cfg.idle_lock_min, cfg.idle_suspend_min, cfg.idle_enabled
    ));
}

/// Try to open the Wayland connection and register the idle notifications.
/// Returns None (and an error text) when the compositor is not up yet or does
/// not advertise ext-idle-notify-v1.
fn connect_idle(cfg: &Config) -> Result<Wayland, (String, bool)> {
    let conn = connect_wayland().map_err(|e| (e, false))?;
    let mut queue = conn.new_event_queue::<IdleState>();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());
    let mut state = IdleState::default();
    queue
        .roundtrip(&mut state)
        .map_err(|e| (e.to_string(), false))?;
    if state.notifier.is_none() || state.seat.is_none() {
        return Err((
            "compositor does not advertise ext-idle-notify-v1 (or no wl_seat); idle actions disabled"
                .to_string(),
            true,
        ));
    }
    let mut wl = Wayland {
        _conn: conn,
        queue,
        state,
    };
    apply_idle_config(&mut wl, cfg);
    Ok(wl)
}

// ---------------------------------------------------------------------------
// Main loop
// ---------------------------------------------------------------------------

fn main() {
    log(&format!("started (pid {})", std::process::id()));
    let mut cfg = load_config();
    let mut applied_cfg = cfg.clone();

    let mut upower: Option<Upower> = None;
    let mut lock_child: Option<Child> = None;
    let mut wl: Option<Wayland> = None;
    let mut idle_unsupported = false;
    let mut last_wl_error = String::new();

    let mut blanked = false;
    let mut dim_fired = false;
    let mut last_battery: Option<Battery> = None;
    let mut low_warned = false;
    let mut crit_warned = false;
    let mut last_lid: Option<bool> = None;

    let mut next_config = Instant::now();
    let mut next_battery = Instant::now();
    let mut next_lid = Instant::now() + Duration::from_millis(500);
    let mut next_wl_attempt = Instant::now();

    loop {
        let now = Instant::now();

        // Config reload (settings.conf is rewritten by infinity-settings).
        if now >= next_config {
            next_config = now + Duration::from_secs(5);
            cfg = load_config();
            if cfg != applied_cfg {
                applied_cfg = cfg.clone();
                log("configuration changed");
                if let Some(w) = wl.as_mut() {
                    apply_idle_config(w, &cfg);
                }
            }
        }

        // Battery state and low-battery warnings.
        if now >= next_battery {
            next_battery = now + Duration::from_secs(5);
            if let Some(battery) = read_battery(&mut upower) {
                if last_battery != Some(battery) {
                    log(&format!(
                        "battery: {}% {}",
                        battery.percent,
                        battery.state.label()
                    ));
                    last_battery = Some(battery);
                }
                if battery.percent > 20
                    || matches!(battery.state, ChargeState::Charging | ChargeState::Full)
                {
                    low_warned = false;
                    crit_warned = false;
                }
                if battery.state == ChargeState::Discharging {
                    if battery.percent <= 5 {
                        if !crit_warned {
                            crit_warned = true;
                            low_warned = true;
                            notify(
                                "Battery critically low",
                                &format!(
                                    "{}% remaining. Save your work and connect the charger now.",
                                    battery.percent
                                ),
                            );
                        }
                    } else if battery.percent <= 15 && !low_warned {
                        low_warned = true;
                        notify(
                            "Battery low",
                            &format!(
                                "{}% remaining. Connect the charger soon.",
                                battery.percent
                            ),
                        );
                    }
                }
            }
        }

        // Lid state.
        if now >= next_lid {
            next_lid = now + Duration::from_secs(1);
            let closed = read_lid(&mut upower);
            if let Some(closed) = closed {
                match (last_lid, closed) {
                    (Some(false), true) => {
                        handle_lid_close(&cfg, &mut lock_child, &mut upower);
                    }
                    (Some(true), false) => log("lid opened"),
                    _ => {}
                }
                last_lid = Some(closed);
            }
        }

        // Reap the lock process.
        if let Some(child) = lock_child.as_mut() {
            if matches!(child.try_wait(), Ok(Some(_))) {
                lock_child = None;
            }
        }

        // Wayland idle connection and event dispatch.
        if wl.is_none() && !idle_unsupported && now >= next_wl_attempt {
            next_wl_attempt = now + Duration::from_secs(3);
            match connect_idle(&cfg) {
                Ok(w) => {
                    log("connected to Wayland; ext-idle-notify-v1 active");
                    last_wl_error.clear();
                    wl = Some(w);
                }
                Err((err, unsupported)) => {
                    if err != last_wl_error {
                        log(&format!("idle monitor: {err}"));
                        last_wl_error = err;
                    }
                    if unsupported {
                        idle_unsupported = true;
                    }
                }
            }
        }

        let mut events: Vec<(IdleKind, bool)> = Vec::new();
        let mut slept = false;
        if let Some(w) = wl.as_mut() {
            let mut failed = false;
            if let Err(err) = w.queue.flush() {
                log(&format!("Wayland flush failed: {err}"));
                failed = true;
            } else if let Some(guard) = w.queue.prepare_read() {
                let fd = guard.connection_fd().as_raw_fd();
                let mut pfd = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let rc = unsafe { libc::poll(&mut pfd, 1, 250) };
                if rc > 0 && (pfd.revents & libc::POLLIN) != 0 {
                    let _ = guard.read();
                }
                slept = true;
                if let Err(err) = w.queue.dispatch_pending(&mut w.state) {
                    log(&format!("Wayland dispatch failed: {err}"));
                    failed = true;
                }
            } else {
                std::thread::sleep(Duration::from_millis(250));
                slept = true;
            }
            if failed {
                // Compositor restarted or exited: reconnect later.
                wl = None;
                next_wl_attempt = Instant::now() + Duration::from_secs(2);
            } else {
                events = std::mem::take(&mut w.state.pending);
            }
        }
        if !slept && wl.is_none() {
            std::thread::sleep(Duration::from_millis(250));
        }

        for (kind, idled) in events {
            match (kind, idled) {
                (IdleKind::Dim, true) => {
                    if !dim_fired {
                        dim_fired = true;
                        if set_screen_power(false) {
                            blanked = true;
                            log("screen blanked after idle");
                        }
                    }
                }
                (IdleKind::Lock, true) => {
                    spawn_lock(&mut lock_child);
                }
                (IdleKind::Suspend, true) => {
                    if suspend_now(&mut upower) {
                        log("suspend requested after idle");
                    }
                }
                (_, false) => {
                    // User activity: restore the screen. The lock screen, if
                    // active, stays in control until it unlocks itself.
                    if kind == IdleKind::Dim {
                        dim_fired = false;
                    }
                    if blanked {
                        blanked = false;
                        set_screen_power(true);
                        log("screen restored on activity");
                    }
                }
            }
        }
    }
}
