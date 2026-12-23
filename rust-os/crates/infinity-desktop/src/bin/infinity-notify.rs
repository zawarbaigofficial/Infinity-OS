// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! infinity-notify — D-Bus notification daemon for Infinity OS.
//!
//! Serves `org.freedesktop.Notifications` on the session bus and forwards
//! incoming notifications to `infinity-panel --toast` and to the shared
//! notification history shown in the quick settings popup. If the session bus
//! is not available the daemon exits and the panel's internal notifications
//! keep working as before.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use zbus::blocking::connection;
use zbus::interface;
use zbus::object_server::SignalContext;
use zbus::zvariant::OwnedValue;

use infinity_desktop::{apps, log, notify};

/// Object path of the notification service.
const PATH: &str = "/org/freedesktop/Notifications";
/// Well-known bus name of the notification service.
const NAME: &str = "org.freedesktop.Notifications";

struct Notifications {
    /// Id of the notification shown in the current toast popup, if any.
    current: Mutex<Option<u32>>,
}

impl Notifications {
    fn emit_closed(ctxt: &SignalContext<'_>, id: u32, reason: u32) {
        let ctxt = ctxt.to_owned();
        std::thread::spawn(move || {
            let _ = futures_lite::future::block_on(Notifications::notification_closed(
                &ctxt, id, reason,
            ));
        });
    }
}

#[interface(name = "org.freedesktop.Notifications")]
impl Notifications {
    fn get_capabilities(&self) -> Vec<String> {
        vec!["body".to_string(), "persistence".to_string()]
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        _actions: Vec<String>,
        _hints: HashMap<String, OwnedValue>,
        _expire_timeout: i32,
        #[zbus(signal_context)] ctxt: SignalContext<'_>,
    ) -> u32 {
        let id = notify::record(replaces_id, &app_name, &summary, &body);
        let replaced = {
            match self.current.lock() {
                Ok(mut cur) => cur.replace(id),
                Err(_) => None,
            }
        };
        // One toast window exists: a newer notification replaces the old
        // toast, so tell clients the old notification was dismissed.
        if let Some(prev) = replaced {
            if prev != id {
                Self::emit_closed(&ctxt, prev, 2);
            }
        }
        let text = notify::toast_text(&app_name, &summary, &body);
        apps::open_popup("toast", &["--toast", &text]);
        log(&format!(
            "notification {id} from '{}': {}",
            app_name,
            notify::truncate(&summary, 60)
        ));
        id
    }

    fn close_notification(&self, id: u32, #[zbus(signal_context)] ctxt: SignalContext<'_>) {
        let was_current = match self.current.lock() {
            Ok(mut cur) => {
                if *cur == Some(id) {
                    *cur = None;
                    true
                } else {
                    false
                }
            }
            Err(_) => false,
        };
        if was_current {
            apps::close_popup("toast");
            Self::emit_closed(&ctxt, id, 3);
            log(&format!("notification {id} closed"));
        }
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        (
            "Infinity OS".to_string(),
            "infinity-notify".to_string(),
            env!("CARGO_PKG_VERSION").to_string(),
            "1.2".to_string(),
        )
    }

    #[zbus(signal)]
    async fn notification_closed(
        ctxt: &SignalContext<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(ctxt: &SignalContext<'_>, id: u32, action: String) -> zbus::Result<()>;
}

fn main() {
    let iface = Notifications {
        current: Mutex::new(None),
    };
    let result = connection::Builder::session()
        .and_then(|b| b.name(NAME))
        .and_then(|b| b.serve_at(PATH, iface))
        .and_then(|b| b.build());
    match result {
        Ok(_conn) => {
            log(&format!(
                "infinity-notify: serving {NAME} on {PATH} (pid {})",
                std::process::id()
            ));
            loop {
                std::thread::sleep(Duration::from_secs(3600));
            }
        }
        Err(err) => {
            log(&format!(
                "infinity-notify: cannot serve {NAME}: {err}; panel notifications only"
            ));
        }
    }
}
