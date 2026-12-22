// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::Duration;

fn collect_maliases(sys_root: &str, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(sys_root) else {
        return;
    };
    for entry in entries.flatten() {
        let modalias_path = entry.path().join("modalias");
        if let Ok(modalias) = fs::read_to_string(&modalias_path) {
            let trimmed = modalias.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
        }
    }
}

fn modprobe_alias(modalias: &str) -> bool {
    matches!(
        Command::new("/sbin/modprobe")
            .args(["-q", "-b", modalias])
            .status(),
        Ok(s) if s.success()
    )
}

fn probe_modalias_tree(sys_root: &str) -> usize {
    let mut aliases = Vec::new();
    collect_maliases(sys_root, &mut aliases);
    aliases.iter().filter(|m| modprobe_alias(m)).count()
}

/// Coldplug: probe every PCI, USB, I2C and ACPI modalias. The probes are
/// independent, so they run on several threads at once; boot time no longer
/// depends on a long serial chain of modprobe calls.
fn coldplug() {
    let mut aliases = Vec::new();
    for root in [
        "/sys/bus/pci/devices",
        "/sys/bus/usb/devices",
        "/sys/bus/i2c/devices",
        "/sys/bus/acpi/devices",
    ] {
        collect_maliases(root, &mut aliases);
    }
    let total = aliases.len();
    let workers = 8usize;
    let bound: usize = thread::scope(|scope| {
        let mut handles = Vec::new();
        for worker in 0..workers {
            let part: Vec<String> = aliases
                .iter()
                .skip(worker)
                .step_by(workers)
                .cloned()
                .collect();
            if part.is_empty() {
                continue;
            }
            handles.push(scope.spawn(move || {
                part.iter().filter(|m| modprobe_alias(m)).count()
            }));
        }
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .sum()
    });
    println!(
        "udev-rs: coldplug probed {} modalias entries, bound {} interfaces",
        total, bound
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--coldplug") {
        coldplug();
        return;
    }

    // Simple sysfs hotplug watcher loop for USB / Type-C devices
    let mut last_usb_count = fs::read_dir("/sys/bus/usb/devices")
        .map(|d| d.count())
        .unwrap_or(0);

    loop {
        thread::sleep(Duration::from_millis(750));
        if Path::new("/sys/bus/usb/devices").exists() {
            let current = fs::read_dir("/sys/bus/usb/devices")
                .map(|d| d.count())
                .unwrap_or(last_usb_count);
            if current != last_usb_count {
                let bound = probe_modalias_tree("/sys/bus/usb/devices");
                println!(
                    "udev-rs: USB hotplug event detected, probed {} interfaces",
                    bound
                );
                last_usb_count = current;
            }
        }
    }
}
