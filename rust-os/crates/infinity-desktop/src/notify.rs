// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
//! Notification history store shared by `infinity-notify` (the D-Bus
//! `org.freedesktop.Notifications` daemon) and the `infinity-panel` quick
//! settings popup. One tab-separated line per notification in the private
//! runtime directory: `id<TAB>unix_time<TAB>app_name<TAB>summary<TAB>body`.

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

/// Maximum number of notifications kept in the history.
const MAX_RECORDS: usize = 50;

#[derive(Clone, Debug)]
pub struct NotificationRecord {
    pub id: u32,
    pub time: u64,
    pub app_name: String,
    pub summary: String,
    pub body: String,
}

fn runtime_dir() -> String {
    std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/tmp".to_string())
}

/// Path of the notification history file.
pub fn store_path() -> String {
    format!("{}/infinity-notifications.tsv", runtime_dir())
}

/// Replace tabs and newlines so one record stays on one line.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\t' | '\n' | '\r' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Shorten a text to `max` characters, adding an ellipsis when cut.
pub fn truncate(text: &str, max: usize) -> String {
    let one_line = clean(text);
    if one_line.chars().count() <= max {
        return one_line;
    }
    let mut out: String = one_line.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Text shown in the toast popup for an incoming notification.
pub fn toast_text(app_name: &str, summary: &str, body: &str) -> String {
    let app = clean(app_name);
    let summary = clean(summary);
    let body = clean(body);
    let mut text = if app.is_empty() {
        summary.clone()
    } else if summary.is_empty() {
        app.clone()
    } else {
        format!("{app}: {summary}")
    };
    if !body.is_empty() {
        if text.is_empty() {
            text = truncate(&body, 80);
        } else {
            text = truncate(&format!("{text} — {body}"), 80);
        }
    }
    if text.is_empty() {
        text = "Notification".to_string();
    }
    text
}

fn read_records() -> Vec<NotificationRecord> {
    let Ok(text) = fs::read_to_string(store_path()) else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(5, '\t');
        let id = parts.next().and_then(|v| v.parse::<u32>().ok());
        let time = parts.next().and_then(|v| v.parse::<u64>().ok());
        let app = parts.next();
        let summary = parts.next();
        let body = parts.next();
        if let (Some(id), Some(time), Some(app), Some(summary), Some(body)) =
            (id, time, app, summary, body)
        {
            records.push(NotificationRecord {
                id,
                time,
                app_name: app.to_string(),
                summary: summary.to_string(),
                body: body.to_string(),
            });
        }
    }
    records
}

fn write_records(records: &[NotificationRecord]) {
    let mut out = String::new();
    for r in records {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            r.id,
            r.time,
            clean(&r.app_name),
            clean(&r.summary),
            clean(&r.body)
        ));
    }
    let path = store_path();
    let tmp = format!("{path}.tmp");
    if fs::write(&tmp, out).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

fn next_id(records: &[NotificationRecord]) -> u32 {
    records
        .iter()
        .map(|r| r.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(1)
}

/// Store a new notification (or replace the one with `replaces_id`) and return
/// its id. Keeps only the newest `MAX_RECORDS` records.
pub fn record(replaces_id: u32, app_name: &str, summary: &str, body: &str) -> u32 {
    let mut records = read_records();
    let id = if replaces_id != 0 {
        replaces_id
    } else {
        next_id(&records)
    };
    records.retain(|r| r.id != id);
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    records.push(NotificationRecord {
        id,
        time,
        app_name: clean(app_name),
        summary: clean(summary),
        body: clean(body),
    });
    if records.len() > MAX_RECORDS {
        let drop = records.len() - MAX_RECORDS;
        records.drain(0..drop);
    }
    write_records(&records);
    id
}

/// Newest notifications first, up to `limit`.
pub fn recent(limit: usize) -> Vec<NotificationRecord> {
    let mut records = read_records();
    records.reverse();
    records.truncate(limit);
    records
}

/// Remove all stored notifications.
pub fn clear() {
    let _ = fs::remove_file(store_path());
}
