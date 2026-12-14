use nix::mount::{mount, MsFlags};
use nix::sys::wait::{waitpid, WaitPidFlag};
use nix::unistd::Pid;
use std::fs;
use std::path::Path;
use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, Instant};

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
            eprintln!("infinity-init: mount {} -> {} skipped/err: {}", src, target, err);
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
        eprintln!("infinity-init: binary not found: {}", bin);
        return None;
    }
    match Command::new(bin).args(args).spawn() {
        Ok(child) => Some(child),
        Err(err) => {
            eprintln!("infinity-init: failed to spawn {}: {}", bin, err);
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
    println!("infinity-init 1.4.0: starting x86_64 live environment");

    mount_pseudo_filesystems();
    configure_zram_overlay();

    // Run parallel coldplug PnP driver probe before starting compositor
    if let Some(mut coldplug) = spawn_service("/sbin/udev-rs", &["--coldplug"]) {
        let _ = coldplug.wait();
    }

    // Start hotplug monitor in background
    let _hotplug = spawn_service("/sbin/udev-rs", &["--daemon"]);

    // Launch Wayland desktop compositor (e.g. labwc / cage / smithay shell)
    let _compositor = spawn_service("/usr/bin/infinity-session", &[]);

    println!(
        "infinity-init: userspace ready in {} ms",
        t0.elapsed().as_millis()
    );

    // PID 1 zombie-reaping loop
    loop {
        reap_zombies();
        thread::sleep(Duration::from_millis(250));
    }
}
