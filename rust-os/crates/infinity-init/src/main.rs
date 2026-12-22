// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Infinity OS Contributors
use nix::mount::{mount, MsFlags};
use nix::sys::wait::{waitpid, WaitPidFlag};
use nix::unistd::Pid;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, Instant};

/// Print to the console and also to the serial port (ttyS0), so QEMU and
/// CI can see the userspace boot log.
fn log_line(msg: &str) {
    println!("{}", msg);
    let _ = std::io::stdout().flush();
    if let Ok(mut serial) = fs::OpenOptions::new().append(true).open("/dev/ttyS0") {
        let _ = writeln!(serial, "{}", msg);
    }
}

fn ensure_dir(path: &str) {
    if !Path::new(path).exists() {
        let _ = fs::create_dir_all(path);
    }
}

fn mount_pseudo_filesystems() {
    let mounts: &[(&str, &str, &str, MsFlags)] = &[
        ("proc", "/proc", "proc", MsFlags::MS_NOSUID | MsFlags::MS_NODEV | MsFlags::MS_NOEXEC),
        ("sysfs", "/sys", "sysfs", MsFlags::MS_NOSUID | MsFlags::MS_NODEV | MsFlags::MS_NOEXEC),
        ("devtmpfs", "/dev", "devtmpfs", MsFlags::MS_NOSUID),
        ("devpts", "/dev/pts", "devpts", MsFlags::MS_NOSUID | MsFlags::MS_NOEXEC),
        ("tmpfs", "/dev/shm", "tmpfs", MsFlags::MS_NOSUID | MsFlags::MS_NODEV),
        ("tmpfs", "/run", "tmpfs", MsFlags::MS_NOSUID | MsFlags::MS_NODEV),
        ("tmpfs", "/tmp", "tmpfs", MsFlags::MS_NOSUID | MsFlags::MS_NODEV),
    ];

    for (src, target, fstype, flags) in mounts {
        ensure_dir(target);
        if let Err(err) = mount(Some(*src), *target, Some(*fstype), *flags, None::<&str>) {
            log_line(&format!("infinity-init: mount {} -> {} skipped/err: {}", src, target, err));
        }
    }
}

fn configure_zram_overlay() {
    // Configure 1.8 GB LZ4 compressed RAM block for live USB copy-on-write storage
    let _ = fs::write("/sys/block/zram0/comp_algorithm", "lz4\n");
    let _ = fs::write("/sys/block/zram0/disksize", "1932735283\n");
}

fn spawn_service(bin: &str, args: &[&str]) -> Option<Child> {
    if !Path::new(bin).exists() {
        log_line(&format!("infinity-init: binary not found: {}", bin));
        return None;
    }
    match Command::new(bin).args(args).spawn() {
        Ok(child) => Some(child),
        Err(err) => {
            log_line(&format!("infinity-init: failed to spawn {}: {}", bin, err));
            None
        }
    }
}

fn reap_zombies() {
    loop {
        match waitpid(Pid::from_raw(-1), Some(WaitPidFlag::WNOHANG)) {
            Ok(nix::sys::wait::WaitStatus::StillAlive) | Err(_) => break,
            Ok(_) => continue,
        }
    }
}

fn main() {
    let t0 = Instant::now();
    log_line("infinity-init 1.0.0-beta: starting x86_64 live environment");

    mount_pseudo_filesystems();
    configure_zram_overlay();

    // Coldplug driver probe (modprobe by modalias for every PCI/USB/I2C/ACPI
    // device) runs in the background, in parallel inside udev-rs. The session
    // and udevd load the devices they need (DRM, input, Wi-Fi), so the desktop
    // does not wait for the full probe.
    let _coldplug = spawn_service("/sbin/udev-rs", &["--coldplug"]);

    // Start hotplug monitor in background
    let _hotplug = spawn_service("/sbin/udev-rs", &["--daemon"]);

    // Launch Wayland desktop compositor (e.g. labwc / cage / smithay shell)
    let _compositor = spawn_service("/usr/bin/infinity-session", &[]);

    log_line(&format!(
        "infinity-init: userspace ready in {} ms",
        t0.elapsed().as_millis()
    ));

    // PID 1 zombie-reaping loop
    loop {
        reap_zombies();
        thread::sleep(Duration::from_millis(250));
    }
}
