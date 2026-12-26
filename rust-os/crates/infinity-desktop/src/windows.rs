// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! Live window list for the Infinity taskbar.
//!
//! Uses the standard `wlr-foreign-toplevel-management` Wayland protocol that
//! labwc implements. A background thread keeps the list of open windows in
//! sync and forwards focus, minimize, maximize and close requests from the
//! taskbar. No polling of external tools is needed.

use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::delegate_noop;
use wayland_client::{ConnectError, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub app_id: String,
    pub activated: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum WindowCmd {
    Activate,
    Minimize,
    Unminimize,
    Maximize,
    Unmaximize,
    Close,
}

pub struct WindowList {
    pub list: Arc<Mutex<Vec<WindowInfo>>>,
    tx: Sender<(u64, WindowCmd)>,
}

impl WindowList {
    /// Connect to the current Wayland display and start watching windows.
    /// Returns None when no compositor is reachable (for example in a test).
    pub fn start() -> Option<Self> {
        let list = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = channel::<(u64, WindowCmd)>();
        let thread_list = Arc::clone(&list);
        std::thread::Builder::new()
            .name("infinity-window-list".into())
            .spawn(move || {
                if let Err(err) = run(thread_list, rx) {
                    eprintln!("infinity-desktop: window list stopped: {err}");
                }
            })
            .ok()?;
        Some(Self { list, tx })
    }

    pub fn send(&self, id: u64, cmd: WindowCmd) {
        let _ = self.tx.send((id, cmd));
    }
}

struct State {
    windows: HashMap<u64, WindowInfo>,
    handles: HashMap<u64, ZwlrForeignToplevelHandleV1>,
    shared: Arc<Mutex<Vec<WindowInfo>>>,
    manager: Option<ZwlrForeignToplevelManagerV1>,
    seat: Option<wl_seat::WlSeat>,
}

impl State {
    fn publish(&self) {
        let mut out: Vec<WindowInfo> = self.windows.values().cloned().collect();
        // Stable order (by protocol id) so taskbar groups do not jump
        // around when focus changes.
        out.sort_by_key(|w| w.id);
        if let Ok(mut guard) = self.shared.lock() {
            *guard = out;
        }
    }

    fn entry(&mut self, id: u64) -> &mut WindowInfo {
        self.windows.entry(id).or_insert_with(|| WindowInfo {
            id,
            title: "Window".to_string(),
            app_id: String::new(),
            activated: false,
            minimized: false,
            maximized: false,
            fullscreen: false,
        })
    }
}

fn run(
    shared: Arc<Mutex<Vec<WindowInfo>>>,
    rx: Receiver<(u64, WindowCmd)>,
) -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env().map_err(|e: ConnectError| e)?;
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());

    let mut state = State {
        windows: HashMap::new(),
        handles: HashMap::new(),
        shared,
        manager: None,
        seat: None,
    };
    queue.roundtrip(&mut state)?;
    // A second roundtrip makes sure the manager's initial events are handled.
    queue.roundtrip(&mut state)?;
    state.publish();

    loop {
        while let Ok((id, cmd)) = rx.try_recv() {
            // Minimal roundtrip to pick up new toplevels before sending.
            let _ = queue.roundtrip(&mut state);
            if let Some(handle) = state.handles.get(&id) {
                match cmd {
                    WindowCmd::Activate => {
                        if let Some(seat) = &state.seat {
                            handle.activate(seat);
                        }
                    }
                    WindowCmd::Minimize => handle.set_minimized(),
                    WindowCmd::Unminimize => handle.unset_minimized(),
                    WindowCmd::Maximize => handle.set_maximized(),
                    WindowCmd::Unmaximize => handle.unset_maximized(),
                    WindowCmd::Close => handle.close(),
                }
            }
        }
        queue.flush()?;
        if let Some(guard) = queue.prepare_read() {
            let fd = guard.connection_fd().as_raw_fd();
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let rc = unsafe { libc::poll(&mut pfd, 1, 150) };
            if rc > 0 && (pfd.revents & libc::POLLIN) != 0 {
                let _ = guard.read();
            }
        }
        queue.dispatch_pending(&mut state)?;
        state.publish();
        std::thread::sleep(Duration::from_millis(10));
    }
}

delegate_noop!(State: ignore wl_seat::WlSeat);

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => {
                if interface == "zwlr_foreign_toplevel_manager_v1" && state.manager.is_none() {
                    let manager = registry.bind::<ZwlrForeignToplevelManagerV1, _, _>(
                        name,
                        version.min(3),
                        qh,
                        (),
                    );
                    state.manager = Some(manager);
                }
                if interface == "wl_seat" && state.seat.is_none() {
                    let seat = registry.bind::<wl_seat::WlSeat, _, _>(
                        name,
                        version.min(7),
                        qh,
                        (),
                    );
                    state.seat = Some(seat);
                }
            }
            wl_registry::Event::GlobalRemove { .. } => {}
            _ => {}
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } => {
                let id = toplevel.id().protocol_id() as u64;
                state.entry(id);
                state.handles.insert(id, toplevel);
            }
            zwlr_foreign_toplevel_manager_v1::Event::Finished => {}
            _ => {}
        }
    }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = handle.id().protocol_id() as u64;
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::Title { title } => {
                state.entry(id).title = if title.trim().is_empty() {
                    "Window".to_string()
                } else {
                    title
                };
            }
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                state.entry(id).app_id = app_id;
            }
            zwlr_foreign_toplevel_handle_v1::Event::State { state: raw } => {
                // The state event is an array of native-endian u32 enum
                // values, NOT a bitmask: 0 maximized, 1 minimized,
                // 2 activated, 3 fullscreen. A state is active only when
                // its value is present in the array.
                let (mut maximized, mut minimized, mut activated, mut fullscreen) =
                    (false, false, false, false);
                for chunk in raw.chunks_exact(4) {
                    match u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) {
                        0 => maximized = true,
                        1 => minimized = true,
                        2 => activated = true,
                        3 => fullscreen = true,
                        _ => {}
                    }
                }
                let entry = state.entry(id);
                entry.activated = activated;
                entry.minimized = minimized;
                entry.maximized = maximized;
                entry.fullscreen = fullscreen;
            }
            zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                state.windows.remove(&id);
                state.handles.remove(&id);
            }
            _ => {}
        }
    }
}

