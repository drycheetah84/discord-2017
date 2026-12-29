//! `ds2017` — smoke/demo CLI for the 2017 protocol emulator.
//!
//! Logs in via REST v6, connects to the Gateway v6 (json or etf, optional
//! zlib-stream), identifies, prints READY/GUILD_CREATE, sends a message and
//! waits for its MESSAGE_CREATE dispatch.

use ds_client::{GatewayClient, GatewayEncoding, GatewayOptions, RestClient};
use ds_core::gateway::{self, opcode};
use ds_core::model::{Guild, Message, User};
use ds_core::permissions::channel_type;
use std::time::Duration;

struct Args {
    api: String,
    encoding: GatewayEncoding,
    compress: bool,
    email: String,
    password: String,
    message: Option<String>,
    quiet: bool,
}

fn parse_args() -> Args {
    let mut a = Args {
        api: ds_core::rest::LOCAL_API_BASE.to_string(),
        encoding: GatewayEncoding::Json,
        compress: false,
        email: "retro@discord2017.local".to_string(),
        password: "hunter2".to_string(),
        message: Some("hello from the Rust client (ds2017)".to_string()),
        quiet: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--api" => a.api = it.next().unwrap_or_default(),
            "--encoding" => {
                a.encoding = match it.next().as_deref() {
                    Some("etf") => GatewayEncoding::Etf,
                    _ => GatewayEncoding::Json,
                }
            }
            "--compress" => a.compress = true,
            "--email" => a.email = it.next().unwrap_or_default(),
            "--password" => a.password = it.next().unwrap_or_default(),
            "--message" => a.message = it.next(),
            "--no-message" => a.message = None,
            "--quiet" => a.quiet = true,
            "--help" | "-h" => {
                println!("usage: ds2017 [--api URL] [--encoding json|etf] [--compress] [--email E] [--password P] [--message TEXT|--no-message] [--quiet]");
                std::process::exit(0);
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }
    a
}

async fn run(a: Args) -> Result<(), Box<dyn std::error::Error>> {
    let mut rest = RestClient::new(a.api.clone());
    let login = rest.login(&a.email, &a.password)?;
    println!("login ok: {}#{} (id {})", login.user.username, login.user.discriminator, login.user.id);

    let gw_info = rest.gateway()?;
    let opts = GatewayOptions { encoding: a.encoding, compress: a.compress };
    let mut client = GatewayClient::connect(&gw_info.url, opts).await?;
    println!(
        "gateway connected: {} (encoding={:?}, compress={})",
        gw_info.url,
        a.encoding,
        a.compress
    );

    let mut last_seq: Option<i64> = None;
    let mut sent = a.message.is_none();
    let mut expects: Option<(String, String)> = None; // (channel_id, content)
    let mut saw_ack = false;

    loop {
        let payload = match tokio::time::timeout(Duration::from_secs(15), client.recv()).await {
            Ok(p) => p?,
            Err(_) => {
                eprintln!("timeout waiting for gateway payload");
                break;
            }
        };
        if let Some(s) = payload.s {
            last_seq = Some(s);
        }
        match payload.op {
            opcode::HELLO => {
                let hello: gateway::Hello = serde_json::from_value(payload.d.unwrap_or_default())?;
                if !a.quiet {
                    println!("HELLO heartbeat_interval={}ms", hello.heartbeat_interval);
                }
                let identify = gateway::identify(
                    &login.token,
                    "Windows",
                    "Discord Client",
                    "desktop",
                    a.compress,
                    gateway::LARGE_THRESHOLD,
                );
                client.send(&identify).await?;
                if !a.quiet {
                    println!("-> IDENTIFY");
                }
                // Send an immediate heartbeat once identified (demo; the full client loops this).
            }
            opcode::HEARTBEAT_ACK => {
                saw_ack = true;
                if !a.quiet {
                    println!("<- HEARTBEAT_ACK");
                }
            }
            opcode::RECONNECT => {
                println!("<- RECONNECT");
                break;
            }
            opcode::INVALID_SESSION => {
                println!("<- INVALID_SESSION {:?}", payload.d);
                break;
            }
            opcode::DISPATCH => {
                let event = payload.t.as_deref().unwrap_or("");
                match event {
                    "READY" => {
                        let d = payload.d.unwrap_or_default();
                        let user: User = serde_json::from_value(d["user"].clone())?;
                        let session_id = d["session_id"].as_str().unwrap_or("").to_string();
                        let guild_stubs = d["guilds"].as_array().map(|v| v.len()).unwrap_or(0);
                        let private_channels = d["private_channels"].as_array().map(|v| v.len()).unwrap_or(0);
                        println!(
                            "READY v={} as {}#{} session={} guilds={} private_channels={}",
                            d["v"], user.username, user.discriminator, session_id, guild_stubs, private_channels
                        );
                        println!("-> HEARTBEAT seq={:?}", last_seq);
                        client.send(&gateway::heartbeat(last_seq)).await?;
                    }
                    "RESUMED" => println!("RESUMED"),
                    "GUILD_CREATE" => {
                        let guild: Guild = serde_json::from_value(payload.d.unwrap_or_default())?;
                        let channels = guild.channels.clone().unwrap_or_default();
                        let members = guild.members.as_ref().map(|m| m.len()).unwrap_or(0);
                        let names: Vec<String> = channels
                            .iter()
                            .map(|c| format!("#{}", c.name.clone().unwrap_or_default()))
                            .collect();
                        println!(
                            "GUILD_CREATE {} (id {}) members={} channels={:?}",
                            guild.name, guild.id, members, names
                        );
                        if let (false, Some(content)) = (sent, a.message.as_ref()) {
                            if let Some(ch) = channels.iter().find(|c| c.kind == channel_type::GUILD_TEXT) {
                                let channel_id = ch.id.to_string();
                                let msg = rest.send_message(&channel_id, content)?;
                                println!("-> REST POST message id={} channel={}", msg.id, ch.name.clone().unwrap_or_default());
                                expects = Some((channel_id, content.clone()));
                                sent = true;
                            }
                        }
                    }
                    "MESSAGE_CREATE" => {
                        let msg: Message = serde_json::from_value(payload.d.unwrap_or_default())?;
                        println!(
                            "MESSAGE_CREATE #{} {}#{}: {}",
                            msg.channel_id, msg.author.username, msg.author.discriminator, msg.content
                        );
                        if let Some((cid, content)) = &expects {
                            if msg.channel_id.to_string() == *cid && msg.content == *content {
                                println!("echoed MESSAGE_CREATE received in order (seq {:?})", last_seq);
                                break;
                            }
                        }
                    }
                    "TYPING_START" => {
                        if !a.quiet {
                            println!("TYPING_START");
                        }
                    }
                    other => {
                        if !a.quiet {
                            println!("DISPATCH {} seq={:?}", other, last_seq);
                        }
                    }
                }
            }
            other => {
                if !a.quiet {
                    println!("<- op {} {:?}", other, payload.d);
                }
            }
        }
    }
    if a.message.is_some() && !saw_ack {
        eprintln!("warning: no HEARTBEAT_ACK observed");
    }
    let _ = client.close().await;
    Ok(())
}

fn main() {
    let args = parse_args();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    if let Err(e) = rt.block_on(run(args)) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
