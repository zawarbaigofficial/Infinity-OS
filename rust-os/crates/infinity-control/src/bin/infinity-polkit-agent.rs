// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! infinity-polkit-agent — PolicyKit authentication agent for Infinity OS.
//!
//! Runs as the desktop user. It connects to the system bus, serves
//! `org.freedesktop.PolicyKit1.AuthenticationAgent` at
//! `/org/freedesktop/PolicyKit1/AuthenticationAgent` and registers with
//! `org.freedesktop.PolicyKit1.Authority` on the system bus.
//!
//! Session tracking: Infinity OS has no systemd-logind or ConsoleKit, so
//! polkitd cannot map another process to a login session for agent lookup.
//! Therefore the daemon also registers a `unix-process` subject for every
//! process of the desktop user. A polkit challenge from such a process (or
//! from its system bus name, which polkitd resolves to the process) then finds
//! this agent. The agent never registers for another user.
//!
//! New-process race: a freshly started app can call polkit before its pid is
//! registered. The scanner therefore polls `/proc/loadavg` (one tiny read)
//! every 30 ms and rescans immediately when the kernel's last-created pid
//! changes, with a 1 s full rescan for recycled pids. A new process is thus
//! registered within tens of milliseconds of its creation instead of waiting
//! for the old 2 s poll.
//!
//! When polkitd calls `BeginAuthentication`, the daemon starts this same
//! binary with `--prompt` and passes the request over a private pipe (the
//! cookie never appears in argv or the environment). The `--prompt` child
//! shows a dark, Windows 11 styled egui dialog with the action description,
//! the requesting process details, an account selector (defaulting to the
//! real uid) and a masked password field. Authentication itself is done by
//! polkitd's setuid helper `/usr/lib/polkit-1/polkit-agent-helper-1` (PAM
//! service `polkit-1`), the same helper every polkit agent uses. The password
//! is sent only to that helper's stdin; it is never logged or saved.
//!
//! Fails closed: an empty password is refused before the helper is written,
//! a missing helper, a PAM failure, a closed dialog, a D-Bus error or a
//! cancellation never report success. Cancelling the dialog returns an error
//! from `BeginAuthentication`; polkitd then denies the request.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use zbus::zvariant::{OwnedValue, Value};

use infinity_control::{apply_theme, button, card, primary_button, CANVAS, TEXT, TEXT_DIM};

const AGENT_PATH: &str = "/org/freedesktop/PolicyKit1/AuthenticationAgent";
const AUTHORITY_DEST: &str = "org.freedesktop.PolicyKit1";
const AUTHORITY_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTHORITY_IFACE: &str = "org.freedesktop.PolicyKit1.Authority";
const AGENT_IFACE: &str = "org.freedesktop.PolicyKit1.AuthenticationAgent";
const LOG_FILE: &str = "/tmp/infinity-polkit-agent.log";

static STOP: AtomicBool = AtomicBool::new(false);
/// Set in the `--prompt` child: stdout is the result pipe then, so log lines
/// must not be printed there.
static PROMPT_MODE: AtomicBool = AtomicBool::new(false);

fn log(msg: &str) {
    let line = format!("infinity-polkit-agent: {msg}");
    if !PROMPT_MODE.load(Ordering::Relaxed) {
        println!("{line}");
    }
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(LOG_FILE)
    {
        let _ = writeln!(file, "{line}");
    }
}

fn real_uid() -> u32 {
    unsafe { libc::getuid() }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Account name from `/etc/passwd` for a uid (never from `$USER`).
fn account_name(uid: u32) -> Option<String> {
    let text = fs::read_to_string("/etc/passwd").ok()?;
    for line in text.lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() >= 7 && parts[2].parse::<u32>().ok() == Some(uid) && !parts[0].is_empty() {
            return Some(parts[0].to_string());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Process subjects (unix-process) for polkitd
// ---------------------------------------------------------------------------

/// Field 22 of `/proc/<pid>/stat`: start time in clock ticks since boot.
/// polkit compares pid and start time so a recycled pid never matches.
fn proc_start_time(pid: u32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let end = stat.rfind(')')?;
    let rest = &stat[end + 1..];
    rest.split_whitespace().nth(19)?.parse::<u64>().ok()
}

/// Last pid created by the kernel (5th field of `/proc/loadavg`). Changes on
/// every fork/clone, so it is a cheap trigger for an immediate rescan.
fn proc_last_pid() -> u64 {
    fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|text| text.split_whitespace().last()?.parse::<u64>().ok())
        .unwrap_or(0)
}

/// Real uid of a process from `/proc/<pid>/status`.
fn proc_uid(pid: u32) -> Option<u32> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in status.lines() {
        if let Some(value) = line.strip_prefix("Uid:") {
            return value.split_whitespace().next()?.parse::<u32>().ok();
        }
    }
    None
}

fn subject(pid: u32, uid: u32, start_time: u64) -> (&'static str, HashMap<String, Value<'static>>) {
    let mut details: HashMap<String, Value<'static>> = HashMap::new();
    details.insert("pid".to_string(), Value::U32(pid));
    details.insert("start-time".to_string(), Value::U64(start_time));
    details.insert("uid".to_string(), Value::I32(uid as i32));
    ("unix-process", details)
}

fn locale_string() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim().to_string();
            if !value.is_empty()
                && value.len() <= 64
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '@'))
            {
                return value;
            }
        }
    }
    "en_US.UTF-8".to_string()
}

/// Register this connection as authentication agent for one process subject.
/// "An authentication agent already exists for the given subject" is not an
/// error: polkitd also returns it for our own repeated scans.
fn register_subject(
    conn: &zbus::blocking::Connection,
    pid: u32,
    uid: u32,
    start_time: u64,
) -> Result<(), String> {
    let body = (subject(pid, uid, start_time), locale_string(), AGENT_PATH.to_string());
    match conn.call_method(
        Some(AUTHORITY_DEST),
        AUTHORITY_PATH,
        Some(AUTHORITY_IFACE),
        "RegisterAuthenticationAgent",
        &body,
    ) {
        Ok(_) => Ok(()),
        Err(err) => {
            let text = err.to_string();
            if text.contains("already exists") {
                Ok(())
            } else {
                Err(text)
            }
        }
    }
}

fn unregister_subject(conn: &zbus::blocking::Connection, pid: u32, uid: u32, start_time: u64) {
    let body = (subject(pid, uid, start_time), AGENT_PATH.to_string());
    let _ = conn.call_method(
        Some(AUTHORITY_DEST),
        AUTHORITY_PATH,
        Some(AUTHORITY_IFACE),
        "UnregisterAuthenticationAgent",
        &body,
    );
}

fn scan_and_register(
    conn: &zbus::blocking::Connection,
    uid: u32,
    tracked: &mut HashSet<(u32, u64)>,
    warned: &mut HashSet<(u32, u64)>,
) {
    use std::os::unix::fs::MetadataExt;
    let mut alive: HashSet<(u32, u64)> = HashSet::new();
    if let Ok(entries) = fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(pid) = name.to_str().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            // /proc/<pid> is owned by the process effective uid. Use it as a
            // cheap filter and read the real uid only for our own (or setuid)
            // processes, so the frequent rescan stays light.
            let owner = entry.metadata().ok().map(|meta| meta.uid());
            if owner != Some(uid) && owner != Some(0) {
                continue;
            }
            if proc_uid(pid) != Some(uid) {
                continue;
            }
            let Some(start) = proc_start_time(pid) else {
                continue;
            };
            alive.insert((pid, start));
            if tracked.contains(&(pid, start)) {
                continue;
            }
            match register_subject(conn, pid, uid, start) {
                Ok(()) => {
                    tracked.insert((pid, start));
                    warned.remove(&(pid, start));
                }
                Err(err) => {
                    if warned.insert((pid, start)) {
                        log(&format!("cannot register agent scope for pid {pid}: {err}"));
                    }
                }
            }
        }
    }
    tracked.retain(|key| alive.contains(key));
    warned.retain(|key| alive.contains(key));
}

// ---------------------------------------------------------------------------
// D-Bus agent object
// ---------------------------------------------------------------------------

#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
enum PolkitError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Failed(String),
    Cancelled(String),
}

#[derive(Clone, Debug)]
enum Outcome {
    Success,
    Failed(String),
    Cancelled,
}

/// One-shot result slot that can be awaited from the async D-Bus handler and
/// completed from a worker thread.
struct Waiter {
    state: Mutex<WaiterState>,
}

struct WaiterState {
    outcome: Option<Outcome>,
    waker: Option<std::task::Waker>,
}

impl Waiter {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(WaiterState {
                outcome: None,
                waker: None,
            }),
        })
    }

    fn complete(&self, outcome: Outcome) {
        let mut state = lock(&self.state);
        state.outcome = Some(outcome);
        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
    }

    fn wait(self: Arc<Self>) -> impl std::future::Future<Output = Outcome> {
        std::future::poll_fn(move |cx| {
            let mut state = lock(&self.state);
            if let Some(outcome) = state.outcome.take() {
                std::task::Poll::Ready(outcome)
            } else {
                state.waker = Some(cx.waker().clone());
                std::task::Poll::Pending
            }
        })
    }
}

struct ActiveRequest {
    cookie: String,
    pid: u32,
    waiter: Arc<Waiter>,
    cancel: Arc<AtomicBool>,
}

struct AgentInner {
    current: Mutex<Option<ActiveRequest>>,
}

struct Agent {
    inner: Arc<AgentInner>,
}

fn kill_pid(pid: u32) {
    if pid > 0 {
        unsafe {
            libc::kill(pid as i32, libc::SIGTERM);
        }
    }
}

fn wait_child(child: &mut Child, cancel: &Arc<AtomicBool>) -> Outcome {
    let mut result = String::new();
    if let Some(out) = child.stdout.take() {
        let mut buf = Vec::new();
        let _ = out.take(64).read_to_end(&mut buf);
        result = String::from_utf8_lossy(&buf).trim().to_string();
    }
    let ok = child.wait().map(|status| status.success()).unwrap_or(false);
    if result == "OK" && ok {
        Outcome::Success
    } else if cancel.load(Ordering::SeqCst) || result == "CANCEL" {
        Outcome::Cancelled
    } else {
        Outcome::Failed("Authentication was not completed".to_string())
    }
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    #[allow(clippy::too_many_arguments)]
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        _icon_name: String,
        details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> Result<(), PolkitError> {
        log(&format!("authentication requested for action {action_id}"));

        let mut accounts: Vec<Account> = Vec::new();
        for (kind, map) in &identities {
            if kind != "unix-user" {
                continue;
            }
            let Some(uid) = map.get("uid").and_then(|v| u32::try_from(v).ok()) else {
                continue;
            };
            // An identity without a local account cannot be authenticated by
            // the PAM helper: leave it out instead of offering a dead entry.
            let Some(name) = account_name(uid) else {
                continue;
            };
            if !accounts.iter().any(|a: &Account| a.uid == uid) {
                accounts.push(Account { uid, name });
            }
        }
        if accounts.is_empty() {
            log("authentication request has no usable unix-user identity");
            return Err(PolkitError::Failed(
                "No supported authentication identity".to_string(),
            ));
        }

        let payload = PromptPayload {
            action_id,
            message,
            cookie: cookie.clone(),
            details: details.into_iter().collect(),
            accounts,
        };
        let mut child = match spawn_dialog(&payload) {
            Ok(child) => child,
            Err(err) => {
                log(&format!("cannot start the authentication dialog: {err}"));
                return Err(PolkitError::Failed(
                    "Cannot show the authentication dialog".to_string(),
                ));
            }
        };
        let pid = child.id();
        let waiter = Waiter::new();
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut current = lock(&self.inner.current);
            if let Some(old) = current.take() {
                old.cancel.store(true, Ordering::SeqCst);
                kill_pid(old.pid);
                old.waiter.complete(Outcome::Cancelled);
            }
            *current = Some(ActiveRequest {
                cookie: cookie.clone(),
                pid,
                waiter: waiter.clone(),
                cancel: cancel.clone(),
            });
        }

        // Wait for the dialog child off the executor thread so other calls
        // (CancelAuthentication, a new request) are still handled.
        let wait_waiter = waiter.clone();
        let inner = self.inner.clone();
        let wait_cookie = cookie.clone();
        std::thread::spawn(move || {
            let outcome = wait_child(&mut child, &cancel);
            {
                let mut current = lock(&inner.current);
                if current
                    .as_ref()
                    .map(|req| req.cookie == wait_cookie)
                    .unwrap_or(false)
                {
                    *current = None;
                }
            }
            wait_waiter.complete(outcome);
        });

        match waiter.wait().await {
            Outcome::Success => {
                log("authentication succeeded");
                Ok(())
            }
            Outcome::Cancelled => {
                log("authentication cancelled");
                Err(PolkitError::Cancelled("Authentication cancelled".to_string()))
            }
            Outcome::Failed(reason) => {
                log(&format!("authentication failed: {reason}"));
                Err(PolkitError::Failed(reason))
            }
        }
    }

    fn cancel_authentication(&self, cookie: String) {
        let current = lock(&self.inner.current);
        if let Some(request) = current.as_ref() {
            if request.cookie == cookie {
                request.cancel.store(true, Ordering::SeqCst);
                kill_pid(request.pid);
                log("authentication cancelled by polkitd");
            }
        }
    }
}

fn run_daemon() {
    extern "C" fn on_signal(_: libc::c_int) {
        STOP.store(true, Ordering::SeqCst);
    }
    unsafe {
        let handler: extern "C" fn(libc::c_int) = on_signal;
        libc::signal(libc::SIGTERM, handler as libc::sighandler_t);
        libc::signal(libc::SIGINT, handler as libc::sighandler_t);
    }

    let inner = Arc::new(AgentInner {
        current: Mutex::new(None),
    });
    let agent = Agent {
        inner: inner.clone(),
    };
    let conn = match zbus::blocking::connection::Builder::system()
        .and_then(|builder| builder.serve_at(AGENT_PATH, agent))
        .and_then(|builder| builder.build())
    {
        Ok(conn) => conn,
        Err(err) => {
            log(&format!(
                "cannot serve {AGENT_IFACE} on the system bus: {err}"
            ));
            std::process::exit(1);
        }
    };

    let uid = real_uid();
    let own_pid = std::process::id();
    let own_start = proc_start_time(own_pid).unwrap_or(0);
    match register_subject(&conn, own_pid, uid, own_start) {
        Ok(()) => log(&format!(
            "registered authentication agent for pid {own_pid} (uid {uid}) at {AGENT_PATH}"
        )),
        Err(err) => log(&format!("cannot register authentication agent: {err}")),
    }

    let scan_conn = conn.clone();
    let tracked = Arc::new(Mutex::new(HashSet::<(u32, u64)>::new()));
    let scan_tracked = tracked.clone();
    let scanner = std::thread::spawn(move || {
        let mut local: HashSet<(u32, u64)> = HashSet::new();
        let mut warned: HashSet<(u32, u64)> = HashSet::new();
        let mut first = true;
        let mut last_pid = proc_last_pid();
        let mut last_full = Instant::now();
        while !STOP.load(Ordering::SeqCst) {
            let now_pid = proc_last_pid();
            let due = now_pid != last_pid
                || last_full.elapsed() >= Duration::from_millis(1000);
            if due {
                last_pid = now_pid;
                last_full = Instant::now();
                scan_and_register(&scan_conn, uid, &mut local, &mut warned);
                if first {
                    log(&format!(
                        "registered agent scope for {} desktop process(es)",
                        local.len()
                    ));
                    first = false;
                }
                if let Ok(mut guard) = scan_tracked.lock() {
                    *guard = local.clone();
                }
            }
            // Short sleep: a new pid is seen within ~30 ms after it appears.
            for _ in 0..3 {
                if STOP.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        local
    });

    log(&format!("serving {AGENT_IFACE} at {AGENT_PATH} (uid {uid})"));
    while !STOP.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(200));
    }

    // Clean shutdown: fail any open dialog and unregister every subject.
    if let Some(request) = lock(&inner.current).take() {
        request.cancel.store(true, Ordering::SeqCst);
        kill_pid(request.pid);
        request.waiter.complete(Outcome::Cancelled);
    }
    let subjects = scanner.join().unwrap_or_default();
    for (pid, start) in subjects {
        unregister_subject(&conn, pid, uid, start);
    }
    log("stopped");
    std::process::exit(0);
}

// ---------------------------------------------------------------------------
// Request pipe between the daemon and the `--prompt` dialog process
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Account {
    uid: u32,
    name: String,
}

struct PromptPayload {
    action_id: String,
    message: String,
    cookie: String,
    details: Vec<(String, String)>,
    accounts: Vec<Account>,
}

const MAX_FIELD: u32 = 64 * 1024;

fn write_string(out: &mut impl Write, text: &str) -> std::io::Result<()> {
    let bytes = text.as_bytes();
    if bytes.len() as u64 > MAX_FIELD as u64 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "field too large",
        ));
    }
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    out.write_all(bytes)
}

fn read_string(input: &mut impl Read) -> std::io::Result<String> {
    let mut len_buf = [0u8; 4];
    input.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf);
    if len > MAX_FIELD {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "field too large",
        ));
    }
    let mut bytes = vec![0u8; len as usize];
    input.read_exact(&mut bytes)?;
    String::from_utf8(bytes)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid text"))
}

fn write_payload(out: &mut impl Write, payload: &PromptPayload) -> std::io::Result<()> {
    write_string(out, &payload.action_id)?;
    write_string(out, &payload.message)?;
    write_string(out, &payload.cookie)?;
    out.write_all(&(payload.details.len() as u32).to_le_bytes())?;
    for (key, value) in &payload.details {
        write_string(out, key)?;
        write_string(out, value)?;
    }
    out.write_all(&(payload.accounts.len() as u32).to_le_bytes())?;
    for account in &payload.accounts {
        out.write_all(&account.uid.to_le_bytes())?;
        write_string(out, &account.name)?;
    }
    Ok(())
}

fn read_payload(input: &mut impl Read) -> std::io::Result<PromptPayload> {
    let action_id = read_string(input)?;
    let message = read_string(input)?;
    let cookie = read_string(input)?;
    let mut len_buf = [0u8; 4];
    input.read_exact(&mut len_buf)?;
    let detail_count = u32::from_le_bytes(len_buf);
    if detail_count > 256 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "too many details",
        ));
    }
    let mut details = Vec::with_capacity(detail_count as usize);
    for _ in 0..detail_count {
        details.push((read_string(input)?, read_string(input)?));
    }
    input.read_exact(&mut len_buf)?;
    let account_count = u32::from_le_bytes(len_buf);
    if account_count == 0 || account_count > 64 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid account list",
        ));
    }
    let mut accounts = Vec::with_capacity(account_count as usize);
    for _ in 0..account_count {
        let mut uid_buf = [0u8; 4];
        input.read_exact(&mut uid_buf)?;
        let uid = u32::from_le_bytes(uid_buf);
        let name = read_string(input)?;
        if name.is_empty() || name.contains(':') || name.contains('\n') {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "invalid account name",
            ));
        }
        accounts.push(Account { uid, name });
    }
    Ok(PromptPayload {
        action_id,
        message,
        cookie,
        details,
        accounts,
    })
}

/// The real uid's Wayland socket when the daemon (started before labwc) has
/// no `WAYLAND_DISPLAY` in its environment. Set only on the dialog child.
fn wayland_display_for_child() -> Option<String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return None;
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/user/1000"));
    for i in 0..4 {
        let name = format!("wayland-{i}");
        if dir.join(&name).exists() {
            return Some(name);
        }
    }
    None
}

fn spawn_dialog(payload: &PromptPayload) -> std::io::Result<Child> {
    let exe = std::env::current_exe()?;
    let mut command = Command::new(exe);
    command
        .arg("--prompt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(display) = wayland_display_for_child() {
        command.env("WAYLAND_DISPLAY", display);
    }
    let mut child = command.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let result = write_payload(&mut stdin, payload).and_then(|_| stdin.flush());
        if let Err(err) = result {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
    }
    Ok(child)
}

// ---------------------------------------------------------------------------
// Dialog (`--prompt`): egui window + polkit-agent-helper-1
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum PromptResult {
    Success,
    Cancel,
}

enum HelperEvent {
    Prompt(String),
    ErrorMsg(String),
    InfoMsg(String),
    Success,
    Failure,
    Closed,
}

struct Helper {
    child: Child,
    stdin: ChildStdin,
}

/// polkitd 127+ can use a systemd socket for the PAM helper; this session has
/// no systemd, so the setuid helper binary is used (the ISO build sets the
/// setuid bit on it).
fn helper_path() -> Option<PathBuf> {
    const CANDIDATES: &[&str] = &[
        "/usr/lib/polkit-1/polkit-agent-helper-1",
        "/usr/lib/policykit-1/polkit-agent-helper-1",
        "/usr/libexec/polkit-agent-helper-1",
    ];
    for candidate in CANDIDATES {
        let path = PathBuf::from(candidate);
        let ok = fs::metadata(&path)
            .map(|meta| meta.is_file() && (meta.permissions().mode() & 0o111 != 0))
            .unwrap_or(false);
        if ok {
            return Some(path);
        }
    }
    None
}

fn scrub(text: &mut String) {
    unsafe {
        for byte in text.as_bytes_mut() {
            *byte = 0;
        }
    }
    text.clear();
}

/// Unescape the backslash escapes the helper applies with g_strescape().
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

struct PromptApp {
    action_id: String,
    message: String,
    cookie: String,
    details: Vec<(String, String)>,
    accounts: Vec<Account>,
    selected: usize,
    password: String,
    prompt_text: String,
    error: Option<String>,
    info: Option<String>,
    busy: bool,
    submitted: bool,
    prompts_seen: u32,
    focus_password: bool,
    helper: Option<Helper>,
    events_rx: Receiver<HelperEvent>,
    result: Arc<Mutex<Option<PromptResult>>>,
    done: bool,
}

impl PromptApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        payload: PromptPayload,
        selected: usize,
        result: Arc<Mutex<Option<PromptResult>>>,
    ) -> Self {
        apply_theme(&cc.egui_ctx);
        let (_tx, rx) = std::sync::mpsc::channel();
        let mut app = Self {
            action_id: payload.action_id,
            message: payload.message,
            cookie: payload.cookie,
            details: payload.details,
            accounts: payload.accounts,
            selected,
            password: String::new(),
            prompt_text: "Password:".to_string(),
            error: None,
            info: None,
            busy: false,
            submitted: false,
            prompts_seen: 0,
            focus_password: true,
            helper: None,
            events_rx: rx,
            result,
            done: false,
        };
        app.start_helper();
        app
    }

    fn subject_text(&self) -> String {
        let detail = |key: &str| {
            self.details
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str())
        };
        if let Some(pid) = detail("polkit.subject-pid") {
            format!("Requested by process PID {pid}")
        } else if let Some(pid) = detail("polkit.caller-pid") {
            format!("Requested by process PID {pid}")
        } else {
            "Requested by a desktop application".to_string()
        }
    }

    fn stop_helper(&mut self) {
        if let Some(mut helper) = self.helper.take() {
            drop(helper.stdin);
            let _ = helper.child.kill();
            let _ = helper.child.wait();
        }
        // Drop the old event sender so stale events cannot reach the UI.
        let (_tx, rx) = std::sync::mpsc::channel();
        self.events_rx = rx;
    }

    fn start_helper(&mut self) -> bool {
        self.stop_helper();
        self.prompts_seen = 0;
        let Some(path) = helper_path() else {
            self.error = Some(
                "Authentication helper (polkit-agent-helper-1) is not installed".to_string(),
            );
            return false;
        };
        let Some(account) = self.accounts.get(self.selected) else {
            self.error = Some("No account available to authenticate".to_string());
            return false;
        };
        let mut child = match Command::new(&path)
            .arg(&account.name)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(err) => {
                self.error = Some(format!("Cannot start the authentication helper: {err}"));
                return false;
            }
        };
        let Some(mut stdin) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            self.error = Some("Cannot talk to the authentication helper".to_string());
            return false;
        };
        // The helper reads the cookie from stdin (never from argv), then
        // starts the PAM conversation.
        let cookie_sent = stdin
            .write_all(self.cookie.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| stdin.flush());
        if let Err(err) = cookie_sent {
            let _ = child.kill();
            let _ = child.wait();
            self.error = Some(format!("Cannot talk to the authentication helper: {err}"));
            return false;
        }
        let (tx, rx): (Sender<HelperEvent>, Receiver<HelperEvent>) = std::sync::mpsc::channel();
        self.events_rx = rx;
        let stdout = child.stdout.take();
        std::thread::spawn(move || {
            let Some(out) = stdout else {
                let _ = tx.send(HelperEvent::Closed);
                return;
            };
            let mut reader = std::io::BufReader::new(out);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => {
                        let _ = tx.send(HelperEvent::Closed);
                        break;
                    }
                    Ok(_) => {
                        let text = line.trim_end_matches(['\n', '\r']);
                        if let Some(rest) = text.strip_prefix("PAM_PROMPT_ECHO_OFF ") {
                            if tx.send(HelperEvent::Prompt(unescape(rest))).is_err() {
                                break;
                            }
                        } else if let Some(rest) = text.strip_prefix("PAM_PROMPT_ECHO_ON ") {
                            if tx.send(HelperEvent::Prompt(unescape(rest))).is_err() {
                                break;
                            }
                        } else if let Some(rest) = text.strip_prefix("PAM_ERROR_MSG ") {
                            let _ = tx.send(HelperEvent::ErrorMsg(unescape(rest)));
                        } else if let Some(rest) = text.strip_prefix("PAM_TEXT_INFO ") {
                            let _ = tx.send(HelperEvent::InfoMsg(unescape(rest)));
                        } else if text.starts_with("SUCCESS") {
                            let _ = tx.send(HelperEvent::Success);
                            break;
                        } else if text.starts_with("FAILURE") {
                            let _ = tx.send(HelperEvent::Failure);
                            break;
                        }
                    }
                }
            }
        });
        self.helper = Some(Helper { child, stdin });
        true
    }

    fn change_account(&mut self, index: usize) {
        self.stop_helper();
        self.selected = index;
        scrub(&mut self.password);
        self.error = None;
        self.info = None;
        self.busy = false;
        self.submitted = false;
        self.prompt_text = "Password:".to_string();
        self.focus_password = true;
        self.start_helper();
    }

    fn submit(&mut self) {
        if self.busy || self.submitted || self.done {
            return;
        }
        self.error = None;
        self.info = None;
        if self.password.is_empty() {
            self.error = Some("Enter your password".to_string());
            self.focus_password = true;
            return;
        }
        if self.helper.is_none() && !self.start_helper() {
            self.focus_password = true;
            return;
        }
        let Some(helper) = self.helper.as_mut() else {
            return;
        };
        let mut password = std::mem::take(&mut self.password);
        let written = helper
            .stdin
            .write_all(password.as_bytes())
            .and_then(|_| helper.stdin.write_all(b"\n"))
            .and_then(|_| helper.stdin.flush());
        scrub(&mut password);
        match written {
            Ok(()) => {
                self.busy = true;
                self.submitted = true;
            }
            Err(_) => {
                self.stop_helper();
                self.busy = false;
                self.submitted = false;
                self.error = Some("Authentication failed. Try again.".to_string());
                self.focus_password = true;
            }
        }
    }

    fn finish(&mut self, ctx: &egui::Context, result: PromptResult) {
        if self.done {
            return;
        }
        self.done = true;
        self.stop_helper();
        scrub(&mut self.password);
        if let Ok(mut guard) = self.result.lock() {
            *guard = Some(result);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn poll_helper(&mut self, ctx: &egui::Context) {
        loop {
            match self.events_rx.try_recv() {
                Ok(HelperEvent::Prompt(text)) => {
                    let was_submitted = self.submitted;
                    self.submitted = false;
                    self.busy = false;
                    if !text.is_empty() {
                        self.prompt_text = text;
                    }
                    if was_submitted && self.prompts_seen > 0 {
                        self.error = Some("Incorrect password. Try again.".to_string());
                    }
                    self.prompts_seen = self.prompts_seen.saturating_add(1);
                    self.focus_password = true;
                }
                Ok(HelperEvent::ErrorMsg(text)) => {
                    self.error = Some(text);
                }
                Ok(HelperEvent::InfoMsg(text)) => {
                    self.info = Some(text);
                }
                Ok(HelperEvent::Success) => {
                    self.finish(ctx, PromptResult::Success);
                    return;
                }
                Ok(HelperEvent::Failure) => {
                    self.stop_helper();
                    self.busy = false;
                    self.submitted = false;
                    self.error = Some("Authentication failed. Try again.".to_string());
                    self.focus_password = true;
                    return;
                }
                Ok(HelperEvent::Closed) => {
                    self.stop_helper();
                    if !self.done {
                        if self.busy || self.submitted {
                            self.error = Some("Authentication failed. Try again.".to_string());
                        }
                        self.busy = false;
                        self.submitted = false;
                    }
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty)
                | Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }
    }

    fn draw(&mut self, ctx: &egui::Context) {
        let mut submit_now = false;
        let mut cancel_now = false;
        let mut new_selected: Option<usize> = None;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(CANVAS)
                    .inner_margin(egui::Margin::same(22.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Authentication Required")
                        .size(21.0)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    egui::RichText::new("Infinity OS needs your permission to continue.")
                        .size(12.5)
                        .color(TEXT_DIM),
                );
                ui.add_space(10.0);
                // Keep Cancel / Authenticate pinned at the bottom. The request
                // and account content scrolls when a long message or PAM error
                // makes the dialog taller than its window.
                const FOOTER_H: f32 = 68.0;
                let scroll_h = (ui.available_height() - FOOTER_H).max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("polkit-scroll")
                    .auto_shrink([false, false])
                    .max_height(scroll_h)
                    .show(ui, |ui| {
                        card(ui, "Request", |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&self.message).size(14.0).strong(),
                                )
                                .wrap(),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new("Action").size(11.5).color(TEXT_DIM));
                                ui.label(
                                    egui::RichText::new(&self.action_id).monospace().size(11.5),
                                );
                            });
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(self.subject_text())
                                        .size(11.5)
                                        .color(TEXT_DIM),
                                )
                                .wrap(),
                            );
                        });
                        card(ui, "Account", |ui| {
                            ui.horizontal(|ui| {
                                ui.label("User");
                                egui::ComboBox::from_id_salt("polkit-account")
                                    .selected_text(self.accounts[self.selected].name.clone())
                                    .width(250.0)
                                    .show_ui(ui, |ui| {
                                        for (index, account) in self.accounts.iter().enumerate() {
                                            if ui
                                                .selectable_label(
                                                    index == self.selected,
                                                    format!("{} (uid {})", account.name, account.uid),
                                                )
                                                .clicked()
                                            {
                                                new_selected = Some(index);
                                            }
                                        }
                                    });
                            });
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(&self.prompt_text).size(12.5));
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut self.password)
                                    .password(true)
                                    .hint_text("Password")
                                    .desired_width(f32::INFINITY),
                            );
                            if self.focus_password {
                                response.request_focus();
                                self.focus_password = false;
                            }
                            if response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                submit_now = true;
                            }
                            if let Some(err) = &self.error {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(err)
                                            .size(12.0)
                                            .color(egui::Color32::from_rgb(0xFF, 0x8A, 0x80)),
                                    )
                                    .wrap(),
                                );
                            }
                            if let Some(info) = &self.info {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(info).size(11.5).color(TEXT_DIM),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    });
                ui.add_space(6.0);
                let busy = self.busy;
                ui.horizontal(|ui| {
                    if busy {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Authenticating...")
                                .size(12.0)
                                .color(TEXT_DIM),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, "Authenticate", !busy) {
                            submit_now = true;
                        }
                        if button(ui, "Cancel") {
                            cancel_now = true;
                        }
                    });
                });
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(
                        "Your password goes only to the system PolicyKit helper and is never saved or logged.",
                    )
                    .size(11.0)
                    .color(TEXT_DIM),
                );
            });

        if let Some(index) = new_selected {
            if index != self.selected && !self.busy {
                self.change_account(index);
            }
        }
        if cancel_now {
            self.finish(ctx, PromptResult::Cancel);
        } else if submit_now {
            self.submit();
        }
    }
}

impl Drop for PromptApp {
    fn drop(&mut self) {
        self.stop_helper();
        scrub(&mut self.password);
    }
}

impl eframe::App for PromptApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_helper(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && !self.done {
            // Closing the window with its titlebar button is a cancellation:
            // it must never authenticate.
            self.done = true;
            self.stop_helper();
            scrub(&mut self.password);
            if let Ok(mut guard) = self.result.lock() {
                *guard = Some(PromptResult::Cancel);
            }
        }
        if self.done {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(80));
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.finish(ctx, PromptResult::Cancel);
            return;
        }
        self.draw(ctx);
    }
}

fn run_prompt() -> i32 {
    PROMPT_MODE.store(true, Ordering::Relaxed);
    // Do not outlive the agent daemon: a dead parent closes the dialog.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
    }
    let payload = match read_payload(&mut std::io::stdin().lock()) {
        Ok(payload) => payload,
        Err(err) => {
            log(&format!("invalid prompt request: {err}"));
            println!("FAIL");
            return 1;
        }
    };
    let uid = real_uid();
    // Default to the real uid's account; otherwise the first identity polkitd
    // offered (for example an administrator account).
    let selected = payload
        .accounts
        .iter()
        .position(|account| account.uid == uid)
        .unwrap_or(0);
    let result: Arc<Mutex<Option<PromptResult>>> = Arc::new(Mutex::new(None));
    let app_result = result.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Authentication Required")
            .with_app_id("infinity-polkit-agent")
            .with_inner_size([480.0, 540.0])
            .with_min_inner_size([420.0, 380.0])
            .with_resizable(false),
        ..Default::default()
    };
    let run = eframe::run_native(
        "Authentication Required",
        options,
        Box::new(move |cc| {
            Ok(Box::new(PromptApp::new(cc, payload, selected, app_result)) as Box<dyn eframe::App>)
        }),
    );
    if let Err(err) = run {
        log(&format!("cannot open the authentication window: {err}"));
        println!("FAIL");
        return 1;
    }
    let outcome = lock(&result).take();
    match outcome {
        Some(PromptResult::Success) => {
            println!("OK");
            0
        }
        Some(PromptResult::Cancel) => {
            println!("CANCEL");
            1
        }
        None => {
            println!("CANCEL");
            1
        }
    }
}

fn main() {
    let prompt = std::env::args().skip(1).any(|arg| arg == "--prompt");
    if prompt {
        std::process::exit(run_prompt());
    }
    run_daemon();
}
