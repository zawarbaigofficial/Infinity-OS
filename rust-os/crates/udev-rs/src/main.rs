use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::Duration;

fn probe_modalias_tree(sys_root: &str) -> usize {
    let mut bound = 0usize;
    let Ok(entries) = fs::read_dir(sys_root) else {
        return 0;
    };

    for entry in entries.flatten() {
        let modalias_path = entry.path().join("modalias");
        if modalias_path.exists() {
            if let Ok(modalias) = fs::read_to_string(&modalias_path) {
                let trimmed = modalias.trim();
                if !trimmed.is_empty() {
                    let status = Command::new("/sbin/modprobe")
                        .args(["-q", "-b", trimmed])
                        .status();
                    if matches!(status, Ok(s) if s.success()) {
                        bound += 1;
                    }
                }
            }
        }
    }
    bound
}

fn coldplug() {
    let pci_count = probe_modalias_tree("/sys/bus/pci/devices");
    let usb_count = probe_modalias_tree("/sys/bus/usb/devices");
    let i2c_count = probe_modalias_tree("/sys/bus/i2c/devices");
    let acpi_count = probe_modalias_tree("/sys/bus/acpi/devices");

    println!(
        "udev-rs: coldplug bound pci={} usb={} i2c={} acpi={}",
        pci_count, usb_count, i2c_count, acpi_count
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
                println!("udev-rs: USB hotplug event detected, probed {} interfaces", bound);
                last_usb_count = current;
            }
        }
    }
}
