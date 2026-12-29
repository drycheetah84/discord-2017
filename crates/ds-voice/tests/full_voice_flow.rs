//! End-to-end test of the full voice stack:
//! spawns the Go emulator binary -> REST login -> Gateway v6 connect + IDENTIFY ->
//! op 4 VOICE_STATE_UPDATE -> VOICE_SERVER_UPDATE -> two Rust `ds-voice` engines
//! handshake with the Go voice server and exchange RTP audio packets over UDP.

use std::process::{Child, Command};
use std::time::Duration;

use ds_client::{GatewaySession, RestClient, SessionConfig};
use ds_core::gateway::{opcode, GatewayPayload};
use ds_voice::{VoiceConfig, VoiceEvent, VoiceHandle};

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn full_voice_flow_over_gateway_and_udp() {
    let exe = concat!(env!("CARGO_MANIFEST_DIR"), "/../../services/bin/discord2017-server.exe");
    let child = Command::new(exe)
        .args(["-http", ":18080", "-gateway", ":18081", "-gateway-url", "ws://localhost:18081", "-voice", ":18082", "-voice-udp", "18083", "-data", ""])
        .env("DISCORD2017_VOICE_ENDPOINT", "localhost:18082")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn Go emulator server");
    let _guard = ChildGuard(child);
    std::thread::sleep(Duration::from_millis(1200));

    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let endpoint_and_token = rt.block_on(async {
        let mut rest = RestClient::new("http://localhost:18080/api/v6");
        let login = rest.login("retro@discord2017.local", "hunter2").expect("login");
        let cfg = SessionConfig::new("ws://localhost:18081", login.token);
        let mut sess = GatewaySession::connect(cfg).await.expect("gateway connect");

        // Attach command channel so we can send op 4 through the session.
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<GatewayPayload>();
        sess.set_command_receiver(std::sync::Arc::new(std::sync::Mutex::new(cmd_rx)));

        // Drain until READY
        let start = std::time::Instant::now();
        loop {
            let ev = tokio::time::timeout(Duration::from_secs(5), sess.next_event()).await.expect("READY timeout").expect("event");
            if ev.is_event("READY") {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "READY not received");
        }

        // Send op 4 VOICE_STATE_UPDATE via session command channel.
        let voice_payload = GatewayPayload::new(
            4,
            serde_json::json!({
                "guild_id": "160000000000000001",
                "channel_id": "170000000000000003",
                "self_mute": false,
                "self_deaf": false
            }),
        );
        cmd_tx.send(voice_payload).unwrap();

        // Wait for VOICE_SERVER_UPDATE
        let start = std::time::Instant::now();
        loop {
            let ev = tokio::time::timeout(Duration::from_secs(5), sess.next_event()).await.expect("VSU timeout").expect("VSU event");
            assert!(start.elapsed() < Duration::from_secs(10));
            if ev.is_event("VOICE_SERVER_UPDATE") {
                let d = ev.d.unwrap_or_default();
                assert_eq!(d["guild_id"], "160000000000000001");
                let ep = d["endpoint"].as_str().unwrap().to_string();
                let tok = d["token"].as_str().unwrap().to_string();
                assert_eq!(ep, "localhost:18082");
                assert!(!tok.is_empty());
                let _ = opcode::DISPATCH;
                break (ep, tok);
            }
        }
    });

    // Two voice engine instances in the same voice channel (test tone, no mic needed).
    let mk = || {
        VoiceHandle::start(VoiceConfig {
            endpoint: endpoint_and_token.0.clone(),
            token: endpoint_and_token.1.clone(),
            guild_id: "160000000000000001".into(),
            user_id: "150000000000000001".into(),
            session_id: "voice-test".into(),
            test_tone: true,
        })
    };
    let a = mk();
    let b = mk();

    // Wait for both voice WS handshakes to complete.
    let start = std::time::Instant::now();
    let mut a_conn = false;
    let mut b_conn = false;
    while start.elapsed() < Duration::from_secs(10) && !(a_conn && b_conn) {
        std::thread::sleep(Duration::from_millis(100));
        for ev in a.poll_events() {
            if let VoiceEvent::Connected { .. } = ev {
                a_conn = true;
            }
        }
        for ev in b.poll_events() {
            if let VoiceEvent::Connected { .. } = ev {
                b_conn = true;
            }
        }
    }
    assert!(a_conn && b_conn, "voice engines failed to connect: a={a_conn} b={b_conn}");

    // Let RTP tone packets flow between them over the Go UDP relay.
    std::thread::sleep(Duration::from_millis(1500));
    let ca = a.received_packet_count();
    let cb = b.received_packet_count();
    a.stop();
    b.stop();
    assert!(ca > 0, "A received 0 peer packets");
    assert!(cb > 0, "B received 0 peer packets");
    eprintln!("voice flow verified: A received {ca} packets, B received {cb} packets");
}
