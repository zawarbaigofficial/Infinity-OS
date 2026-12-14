use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

fn main() -> wry::Result<()> {
    let start_url = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "https://www.rust-lang.org".to_string());

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Horizon Browser — Infinity OS")
        .build(&event_loop)
        .expect("Failed to create Horizon Browser window");

    let _webview = WebViewBuilder::new()
        .with_url(&start_url)
        .with_initialization_script(
            "console.info('Horizon Browser sandbox active on Infinity OS');",
        )
        .build(&window)?;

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
