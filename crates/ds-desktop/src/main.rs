//! `discord2017-desktop` — native Rust desktop shell (`tao` window + `wry` WebView2)
//! hosting the genuine 2017 Discord web UI (DiscordCX snapshot) backed by our Go
//! REST v6 / Gateway v6 / Voice services.
//!
//! No Electron — pure Rust process hosting the OS WebView2 runtime. On launch it
//! starts the Go emulator backend and the local DiscordCX bundle viewer if they
//! are not already running, and shuts down what it started when the window closes.

use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, Instant};

use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::Icon;
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct ManagedChildren(Vec<Child>);

impl ManagedChildren {
    fn kill_all(&mut self) {
        for c in self.0.iter_mut() {
            let _ = c.kill();
        }
        self.0.clear();
    }
}

fn port_open(port: u16) -> bool {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

fn wait_port(port: u16, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if port_open(port) {
            return true;
        }
        thread::sleep(Duration::from_millis(200));
    }
    false
}

fn spawn_hidden(cmd: &mut Command) -> Option<Child> {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    match cmd.spawn() {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("failed to spawn {:?}: {e}", cmd.get_program());
            None
        }
    }
}

/// Generate a 32x32 blurple rounded-square icon (2017 #7289da) with a white dot-mark.
fn discord_icon() -> Option<Icon> {
    const S: usize = 32;
    let mut rgba = vec![0u8; S * S * 4];
    for y in 0..S {
        for x in 0..S {
            let dx = (x as f32 + 0.5 - 16.0).abs();
            let dy = (y as f32 + 0.5 - 16.0).abs();
            let inside = dx < 14.0 && dy < 14.0 && !(dx > 10.0 && dy > 10.0);
            let i = (y * S + x) * 4;
            if inside {
                // simple "ears + body" silhouette: white round body in middle
                let bx = (x as f32 + 0.5 - 16.0) / 10.0;
                let by = (y as f32 + 0.5 - 17.0) / 8.0;
                let body = bx * bx + by * by < 1.0;
                let ear_l = ((x as f32 + 0.5 - 11.0).powi(2) + (y as f32 + 0.5 - 11.0).powi(2)) < 18.0;
                let ear_r = ((x as f32 + 0.5 - 21.0).powi(2) + (y as f32 + 0.5 - 11.0).powi(2)) < 18.0;
                let eye_l = ((x as f32 + 0.5 - 13.0).powi(2) + (y as f32 + 0.5 - 17.0).powi(2)) < 3.0;
                let eye_r = ((x as f32 + 0.5 - 19.0).powi(2) + (y as f32 + 0.5 - 17.0).powi(2)) < 3.0;
                if (body || ear_l || ear_r) && !(eye_l || eye_r) {
                    rgba[i] = 255;
                    rgba[i + 1] = 255;
                    rgba[i + 2] = 255;
                    rgba[i + 3] = 255;
                } else {
                    rgba[i] = 0x72;
                    rgba[i + 1] = 0x89;
                    rgba[i + 2] = 0xda;
                    rgba[i + 3] = 255;
                }
            }
        }
    }
    Icon::from_rgba(rgba, S as u32, S as u32).ok()
}

fn main() -> wry::Result<()> {
    let mut url = String::from("http://127.0.0.1:24100/channels/@me");
    let mut devtools = false;
    let mut no_spawn = false;

    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--url" => url = it.next().unwrap_or(url),
            "--devtools" => devtools = true,
            "--no-spawn" => no_spawn = true,
            _ => {}
        }
    }

    let project_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project_root = project_root.canonicalize().unwrap_or(project_root);
    let mut children = ManagedChildren(Vec::new());

    if !no_spawn {
        // 1. Go emulator backend (REST :8080, Gateway :8081, Voice :8082/:8083)
        if !port_open(8080) {
            let srv_exe = project_root.join("services/bin/discord2017-server.exe");
            if srv_exe.exists() {
                let mut cmd = Command::new(&srv_exe);
                cmd.current_dir(&project_root)
                    .args(["-data", "data/messages.json", "-gateway-url", "ws://127.0.0.1:8081"]);
                if let Some(c) = spawn_hidden(&mut cmd) {
                    children.0.push(c);
                }
            } else {
                eprintln!("warning: {} not found; run `go build -o bin/discord2017-server.exe ./cmd/server` in services/", srv_exe.display());
            }
        }

        // 2. DiscordCX bundle viewer (:24100)
        if !port_open(24100) {
            let script = project_root.join("tools/oracle/serve_dcx.mjs");
            if script.exists() {
                let mut cmd = Command::new("node");
                cmd.current_dir(&project_root)
                    .arg(&script)
                    .args(["--port", "24100", "--version", "20170330"]);
                if let Some(c) = spawn_hidden(&mut cmd) {
                    children.0.push(c);
                }
            } else {
                eprintln!("warning: {} not found", script.display());
            }
        }

        // 3. Wait for servers
        if !port_open(8080) {
            let _ = wait_port(8080, Duration::from_secs(10));
        }
        if !port_open(24100) {
            let _ = wait_port(24100, Duration::from_secs(10));
        }
    }

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Discord 2017")
        .with_inner_size(tao::dpi::LogicalSize::new(1280.0, 720.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(940.0, 500.0))
        .with_window_icon(discord_icon())
        .build(&event_loop)
        .unwrap();

    // Fallback token/gateway seed so even direct loads boot against our backend.
    let init_js = r#"
try {
  if (!localStorage.getItem('token')) localStorage.setItem('token', JSON.stringify('fixture-token'));
  var g = localStorage.getItem('gatewayURL');
  if (!g || g.indexOf('127.0.0.1:8081') === -1) localStorage.setItem('gatewayURL', JSON.stringify('ws://127.0.0.1:8081'));
} catch (e) {}
"#;

    let _webview = WebViewBuilder::new()
        .with_url(&url)
        .with_devtools(devtools)
        .with_background_color((32, 35, 39, 255))
        .with_initialization_script(init_js)
        .with_new_window_req_handler(|url, _features| {
            // Open external links (OAuth, support) in the system browser, keep localhost internal.
            if url.starts_with("http://127.0.0.1:24100") || url.starts_with("http://localhost:24100") {
                wry::NewWindowResponse::Allow
            } else {
                open_external(&url);
                wry::NewWindowResponse::Deny
            }
        })
        .with_navigation_handler(|url| {
            if url.starts_with("http://127.0.0.1:24100") || url.starts_with("http://localhost:24100") || url.starts_with("about:") {
                true
            } else if url.starts_with("http://") || url.starts_with("https://") {
                open_external(&url);
                false
            } else {
                true
            }
        })
        .build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            children.kill_all();
            *control_flow = ControlFlow::Exit;
        }
    });
}

fn open_external(url: &str) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("rundll32");
        cmd.args(["url.dll,FileProtocolHandler", url]);
        let _ = spawn_hidden(&mut cmd);
    }
}
