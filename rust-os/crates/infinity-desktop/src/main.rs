//! infinity-desktop — the Infinity OS live desktop shell.
//!
//! Serves the bundled Infinity OS web desktop (the index.html + src UI built
//! with Vite) from a local HTTP server and shows it in a fullscreen kiosk
//! window on the Wayland session. This gives the live ISO the full desktop:
//! wallpaper, top bar, launcher, dock and all windows.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Fullscreen, WindowBuilder};
use wry::WebViewBuilder;

const PORT: u16 = 17800;

/// Log to stdout and to the serial console so CI boot logs show the state.
fn log(msg: &str) {
    let line = format!("infinity-desktop: {msg}");
    println!("{line}");
    if let Ok(mut tty) = fs::OpenOptions::new().append(true).open("/dev/ttyS0") {
        let _ = writeln!(tty, "{line}");
    }
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn handle_client(mut stream: TcpStream, root: &Path) {
    let mut buf = [0u8; 4096];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let request = String::from_utf8_lossy(&buf[..n]);
    let raw_path = request
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("/");
    // Drop query string and fragment.
    let raw_path = raw_path.split(['?', '#']).next().unwrap_or("/");
    let decoded = raw_path.replace("%20", " ");
    // No parent directory traversal: only normal path components.
    let mut rel = PathBuf::new();
    for part in decoded.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            continue;
        }
        rel.push(part);
    }
    let mut file = root.join(&rel);
    if file.is_dir() || rel.as_os_str().is_empty() {
        file = file.join("index.html");
    }
    // Single page app: unknown paths without an extension go to index.html.
    if !file.is_file() && !decoded.rsplit('/').next().unwrap_or("").contains('.') {
        file = root.join("index.html");
    }

    let (status, ctype, body): (&str, &str, Vec<u8>) = match fs::read(&file) {
        Ok(data) => ("200 OK", content_type(&file), data),
        Err(_) => (
            "404 Not Found",
            "text/plain; charset=utf-8",
            b"not found".to_vec(),
        ),
    };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(&body);
    let _ = stream.flush();
}

fn serve(root: PathBuf) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", PORT))?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let root = root.clone();
            std::thread::spawn(move || handle_client(stream, &root));
        }
    });
    Ok(())
}

fn main() {
    let www = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/opt/infinity-desktop/www"));
    if !www.join("index.html").is_file() {
        log(&format!("missing web desktop in {} (install dist)", www.display()));
        eprintln!("infinity-desktop: missing {}", www.join("index.html").display());
        process::exit(1);
    }

    // Wayland + software rendering: WebKit must not need EGL or a sandbox.
    std::env::set_var("GDK_BACKEND", "wayland");
    std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
    std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    std::env::set_var("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1");
    std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");

    if let Err(err) = serve(www.clone()) {
        log(&format!("cannot start local server: {err}"));
        process::exit(1);
    }
    let url = format!("http://127.0.0.1:{PORT}/");
    log(&format!("serving {} at {url}", www.display()));

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Infinity OS")
        .with_decorations(false)
        .with_fullscreen(Some(Fullscreen::Borderless(None)))
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .build(&event_loop)
        .expect("Failed to create the Infinity OS desktop window");

    let webview = WebViewBuilder::new()
        .with_url(&url)
        .build(&window);

    if webview.is_err() {
        log("failed to create the webview");
        process::exit(1);
    }
    let _webview = webview.unwrap();
    log("kiosk window ready");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}
