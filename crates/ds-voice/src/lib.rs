//! Rust voice engine for the emulator's 2017-style voice flow:
//! gateway `VOICE_SERVER_UPDATE` -> voice WS identify/ready/select_protocol/
//! session_description -> UDP RTP-style PCM packet streaming with `cpal` mic/speaker.
//!
//! Audio payload is raw little-endian i16 PCM at 20 ms frames (type 120 in the 12-byte
//! RTP header); the Go relay forwards datagrams by SSRC to peers in the same voice
//! channel. (Opus + xsalsa20_poly1305 matching the native 2017 server is a later codec swap.)

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{connect, Message, WebSocket};

pub type VoiceWs = WebSocket<MaybeTlsStream<std::net::TcpStream>>;

#[derive(Clone, Debug)]
pub struct VoiceConfig {
    /// `host:port` from VOICE_SERVER_UPDATE's endpoint (e.g. `localhost:8082`).
    pub endpoint: String,
    pub token: String,
    pub guild_id: String,
    pub user_id: String,
    pub session_id: String,
    /// When true, do not open microphone/speaker streams; send a synthetic tone instead
    /// (used for end-to-end network tests without audio hardware).
    pub test_tone: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VoiceEvent {
    Connected { ssrc: u32 },
    Disconnected(String),
    PeerSpeaking { user_id: String, speaking: bool },
}

pub struct VoiceHandle {
    running: Arc<AtomicBool>,
    mic_muted: Arc<AtomicBool>,
    deafened: Arc<AtomicBool>,
    events_rx: Receiver<VoiceEvent>,
    received_packets: Arc<AtomicUsize>,
}

impl VoiceHandle {
    pub fn start(cfg: VoiceConfig) -> Self {
        let (tx, rx) = channel::<VoiceEvent>();
        let running = Arc::new(AtomicBool::new(true));
        let mic_muted = Arc::new(AtomicBool::new(false));
        let deafened = Arc::new(AtomicBool::new(false));
        let received_packets = Arc::new(AtomicUsize::new(0));
        let (r2, mm2, df2, rp2) = (running.clone(), mic_muted.clone(), deafened.clone(), received_packets.clone());
        thread::spawn(move || {
            run(cfg, r2, mm2, df2, rp2, tx.clone());
        });
        VoiceHandle { running, mic_muted, deafened, events_rx: rx, received_packets }
    }

    pub fn poll_events(&self) -> Vec<VoiceEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.events_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn set_muted(&self, m: bool) {
        self.mic_muted.store(m, Ordering::Relaxed);
    }

    pub fn set_deafened(&self, d: bool) {
        self.deafened.store(d, Ordering::Relaxed);
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }

    /// Count of non-empty RTP audio packets received from peers (for tests / stats).
    pub fn received_packet_count(&self) -> usize {
        self.received_packets.load(Ordering::Relaxed)
    }
}

impl Drop for VoiceHandle {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

/// Build a 12-byte RTP header (V=2, PT=120, seq, timestamp, SSRC) + LE i16 PCM.
pub fn encode_rtp_packet(seq: u16, timestamp: u32, ssrc: u32, pcm: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + pcm.len() * 2);
    out.push(0x80);
    out.push(120);
    out.extend_from_slice(&seq.to_be_bytes());
    out.extend_from_slice(&timestamp.to_be_bytes());
    out.extend_from_slice(&ssrc.to_be_bytes());
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Returns `(ssrc, samples)` from an RTP packet if length is valid.
pub fn decode_rtp_packet(pkt: &[u8]) -> Option<(u32, Vec<i16>)> {
    if pkt.len() < 12 {
        return None;
    }
    let ssrc = u32::from_be_bytes([pkt[8], pkt[9], pkt[10], pkt[11]]);
    let mut out = Vec::with_capacity((pkt.len() - 12) / 2);
    for chunk in pkt[12..].chunks_exact(2) {
        out.push(i16::from_le_bytes([chunk[0], chunk[1]]));
    }
    Some((ssrc, out))
}

fn send_json(ws: &mut VoiceWs, v: &Value) -> Result<(), String> {
    let msg = Message::Text(v.to_string().into());
    for _ in 0..20 {
        match ws.send(msg.clone()) {
            Ok(()) => return Ok(()),
            Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(3));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("websocket send would block repeatedly".into())
}

fn read_json(ws: &mut VoiceWs) -> Option<Value> {
    match ws.read() {
        Ok(Message::Text(t)) => serde_json::from_str::<Value>(t.as_str()).ok(),
        Ok(Message::Binary(b)) => serde_json::from_slice::<Value>(&b).ok(),
        Ok(Message::Close(_)) => None,
        _ => None,
    }
}

fn is_would_block(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(ioe) if ioe.kind() == std::io::ErrorKind::WouldBlock)
}

struct AudioStreams {
    _input: cpal::Stream,
    _output: cpal::Stream,
}

fn push_buf(pm: &Arc<Mutex<Vec<i16>>>, m: Vec<i16>) {
    if let Ok(mut b) = pm.lock() {
        b.extend(m);
        if b.len() > 96000 {
            let n = b.len() - 96000;
            b.drain(0..n);
        }
    }
}

fn build_input(dev: &cpal::Device, cfg: &cpal::StreamConfig, ch: usize, fmt: SampleFormat, pm: Arc<Mutex<Vec<i16>>>) -> Option<cpal::Stream> {
    match fmt {
        SampleFormat::I16 => dev
            .build_input_stream(
                cfg,
                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    let mut m = Vec::with_capacity(data.len() / ch);
                    for f in data.chunks_exact(ch) {
                        let s: i32 = f.iter().map(|&x| x as i32).sum();
                        m.push((s / ch as i32) as i16);
                    }
                    push_buf(&pm, m);
                },
                |_e| {},
                None,
            )
            .ok(),
        SampleFormat::F32 => dev
            .build_input_stream(
                cfg,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    let mut m = Vec::with_capacity(data.len() / ch);
                    for f in data.chunks_exact(ch) {
                        let s: f32 = f.iter().map(|&x| x).sum();
                        m.push(((s / ch as f32).clamp(-1.0, 1.0) * 32767.0) as i16);
                    }
                    push_buf(&pm, m);
                },
                |_e| {},
                None,
            )
            .ok(),
        _ => None,
    }
}

fn build_output(dev: &cpal::Device, cfg: &cpal::StreamConfig, ch: usize, fmt: SampleFormat, pb: Arc<Mutex<VecDeque<i16>>>) -> Option<cpal::Stream> {
    match fmt {
        SampleFormat::I16 => dev
            .build_output_stream(
                cfg,
                move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                    if let Ok(mut q) = pb.lock() {
                        for frame in data.chunks_exact_mut(ch) {
                            let s = q.pop_front().unwrap_or(0);
                            for x in frame.iter_mut() {
                                *x = s;
                            }
                        }
                    } else {
                        for x in data.iter_mut() {
                            *x = 0;
                        }
                    }
                },
                |_e| {},
                None,
            )
            .ok(),
        SampleFormat::F32 => dev
            .build_output_stream(
                cfg,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    if let Ok(mut q) = pb.lock() {
                        for frame in data.chunks_exact_mut(ch) {
                            let s = q.pop_front().unwrap_or(0);
                            for x in frame.iter_mut() {
                                *x = (s as f32) / 32768.0;
                            }
                        }
                    } else {
                        for x in data.iter_mut() {
                            *x = 0.0;
                        }
                    }
                },
                |_e| {},
                None,
            )
            .ok(),
        _ => None,
    }
}

fn setup_audio(
    pending_mic: Arc<Mutex<Vec<i16>>>,
    playback: Arc<Mutex<VecDeque<i16>>>,
) -> Option<AudioStreams> {
    let host = cpal::default_host();
    let in_dev = host.default_input_device()?;
    let out_dev = host.default_output_device()?;
    let in_cfg = in_dev.default_input_config().ok()?;
    let out_cfg = out_dev.default_output_config().ok()?;
    let in_scfg = in_cfg.config();
    let out_scfg = out_cfg.config();
    let input_stream = build_input(&in_dev, &in_scfg, (in_scfg.channels as usize).max(1), in_cfg.sample_format(), pending_mic)?;
    let output_stream = build_output(&out_dev, &out_scfg, (out_scfg.channels as usize).max(1), out_cfg.sample_format(), playback)?;
    input_stream.play().ok()?;
    output_stream.play().ok()?;
    Some(AudioStreams { _input: input_stream, _output: output_stream })
}

fn sample_rate_of(cfg: &cpal::StreamConfig) -> u32 {
    cfg.sample_rate.0
}

fn run(cfg: VoiceConfig, running: Arc<AtomicBool>, mic_muted: Arc<AtomicBool>, deafened: Arc<AtomicBool>, received_packets: Arc<AtomicUsize>, events_tx: Sender<VoiceEvent>) {
    let url = format!("ws://{}/?v=4", cfg.endpoint);
    let (mut ws, _) = match connect(url.as_str()) {
        Ok(v) => v,
        Err(e) => {
            let _ = events_tx.send(VoiceEvent::Disconnected(format!("connect: {e}")));
            return;
        }
    };
    if let MaybeTlsStream::Plain(s) = ws.get_mut() {
        let _ = s.set_nonblocking(true);
    }

    // --- Phase A: HELLO -> IDENTIFY -> READY -> SELECT_PROTOCOL -> SESSION_DESCRIPTION ---
    let _ = send_json(&mut ws, &json!({ "op": 0, "d": {
        "server_id": cfg.guild_id,
        "user_id": cfg.user_id,
        "session_id": cfg.session_id,
        "token": cfg.token
    }}));
    let start = Instant::now();
    let mut ssrc: u32 = 0;
    let mut server_udp: Option<(String, u16)> = None;
    let mut udp_socket: Option<UdpSocket> = None;
    let mut local_addr = (String::new(), 0u16);

    while running.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(10) {
        match ws.read() {
            Ok(Message::Text(t)) => {
                if let Ok(v) = serde_json::from_str::<Value>(&t) {
                    match v.get("op").and_then(|o| o.as_u64()) {
                        Some(8) => {}
                        Some(2) => {
                            let d = &v["d"];
                            ssrc = d.get("ssrc").and_then(|s| s.as_u64()).unwrap_or(0) as u32;
                            let ip = d.get("ip").and_then(|s| s.as_str()).unwrap_or("127.0.0.1").to_string();
                            let port = d.get("port").and_then(|p| p.as_u64()).unwrap_or(8083) as u16;
                            server_udp = Some((ip, port));
                            if let Ok(s) = UdpSocket::bind("0.0.0.0:0") {
                                let _ = s.set_nonblocking(true);
                                if let Ok(la) = s.local_addr() {
                                    local_addr = ("127.0.0.1".to_string(), la.port());
                                }
                                udp_socket = Some(s);
                            }
                            let _ = send_json(&mut ws, &json!({ "op": 1, "d": {
                                "protocol": "udp",
                                "data": { "address": local_addr.0, "port": local_addr.1, "mode": "plain" }
                            }}));
                        }
                        Some(4) => break,
                        _ => {}
                    }
                }
            }
            Ok(_) => {}
            Err(e) if is_would_block(&e) => thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                let _ = events_tx.send(VoiceEvent::Disconnected(format!("ws: {e}")));
                return;
            }
        }
    }

    if ssrc == 0 || udp_socket.is_none() || server_udp.is_none() || !running.load(Ordering::SeqCst) {
        let _ = events_tx.send(VoiceEvent::Disconnected("voice handshake failed or timed out".into()));
        return;
    }

    let socket = udp_socket.unwrap();
    let server_addr = match server_udp.clone().unwrap() {
        (ip, port) => format!("{ip}:{port}"),
    };
    let _ = events_tx.send(VoiceEvent::Connected { ssrc });

    // --- Audio setup ---
    let pending_mic = Arc::new(Mutex::new(Vec::<i16>::new()));
    let playback = Arc::new(Mutex::new(VecDeque::<i16>::new()));

    // Probe default input sample rate
    let probe_sr = cpal::default_host()
        .default_input_device()
        .and_then(|d| d.default_input_config().ok())
        .map(|c| sample_rate_of(&c.config()))
        .unwrap_or(48000);
    let frame_samples = (probe_sr as usize / 50).max(1);

    let test_tone = cfg.test_tone;
    let _streams = if test_tone {
        None
    } else {
        match setup_audio(pending_mic.clone(), playback.clone()) {
            Some(s) => Some(s),
            None => {
                let _ = events_tx.send(VoiceEvent::Disconnected("no usable audio input/output devices".into()));
                return;
            }
        }
    };

    let (speaking_tx, speaking_rx) = channel::<bool>();

    // --- UDP sender thread (also sends keepalives so server learns our UDP endpoint) ---
    {
        let running = running.clone();
        let mic_muted = mic_muted.clone();
        let pending_mic = pending_mic.clone();
        let sock = match socket.try_clone() {
            Ok(s) => s,
            Err(_) => return,
        };
        let server_addr = server_addr.clone();
        let tx = speaking_tx.clone();
        thread::spawn(move || {
            let mut seq: u16 = 1;
            let mut ts: u32 = 0;
            let mut last_keepalive = Instant::now();
            let mut last_voice = Instant::now() - Duration::from_secs(2);
            let mut speaking = false;
            while running.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(10));
                let mut frame = Vec::with_capacity(frame_samples);
                if let Ok(mut buf) = pending_mic.lock() {
                    let take = buf.len().min(frame_samples);
                    if take == frame_samples {
                        frame.extend(buf.drain(0..take));
                    }
                }
                if test_tone && frame.len() != frame_samples {
                    let t = ts as usize;
                    frame = (0..frame_samples)
                        .map(|i| (((t + i) as f32 * 0.057).sin() * 8000.0) as i16)
                        .collect();
                }
                if test_tone || (!mic_muted.load(Ordering::Relaxed) && frame.len() == frame_samples) {
                    let rms: f32 = (frame.iter().map(|&s| (s as f32) * (s as f32)).sum::<f32>() / frame.len() as f32).sqrt();
                    if rms > 400.0 {
                        last_voice = Instant::now();
                        if !speaking {
                            speaking = true;
                            let _ = tx.send(true);
                        }
                    }
                    let pkt = encode_rtp_packet(seq, ts, ssrc, &frame);
                    let _ = sock.send_to(&pkt, &server_addr);
                    seq = seq.wrapping_add(1);
                    ts = ts.wrapping_add(frame.len() as u32);
                    last_keepalive = Instant::now();
                }
                if speaking && last_voice.elapsed() > Duration::from_millis(300) {
                    speaking = false;
                    let _ = tx.send(false);
                }
                if last_keepalive.elapsed() > Duration::from_millis(200) {
                    let keep = encode_rtp_packet(seq, ts, ssrc, &[]);
                    let _ = sock.send_to(&keep, &server_addr);
                    seq = seq.wrapping_add(1);
                    last_keepalive = Instant::now();
                }
            }
        });
    }

    // --- UDP receiver thread ---
    {
        let running = running.clone();
        let deafened = deafened.clone();
        let playback = playback.clone();
        let received_packets = received_packets.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while running.load(Ordering::SeqCst) {
                match socket.recv_from(&mut buf) {
                    Ok((n, _)) => {
                        if let Some((_ss, samples)) = decode_rtp_packet(&buf[..n]) {
                            if !samples.is_empty() {
                                received_packets.fetch_add(1, Ordering::Relaxed);
                            }
                            if !deafened.load(Ordering::Relaxed) && !samples.is_empty() {
                                if let Ok(mut q) = playback.lock() {
                                    q.extend(samples);
                                    while q.len() > 96000 {
                                        q.pop_front();
                                    }
                                }
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(3));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(10));
                    }
                }
            }
        });
    }

    // --- Session keepalive + WS events loop ---
    let mut last_hb = Instant::now();
    while running.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(25));
        while let Ok(sp) = speaking_rx.try_recv() {
            let _ = send_json(&mut ws, &json!({ "op": 5, "d": { "speaking": sp, "ssrc": ssrc } }));
        }
        if last_hb.elapsed() >= Duration::from_millis(10000) {
            let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            if send_json(&mut ws, &json!({ "op": 3, "d": now_ms })).is_err() {
                break;
            }
            last_hb = Instant::now();
        }
        loop {
            match ws.read() {
                Ok(msg) => {
                    if let Message::Text(t) = msg {
                        if let Ok(v) = serde_json::from_str::<Value>(&t) {
                            match v.get("op").and_then(|o| o.as_u64()) {
                                Some(5) => {
                                    let uid = v["d"]["user_id"].as_str().unwrap_or("").to_string();
                                    let sp = v["d"]["speaking"].as_bool().unwrap_or(false);
                                    let _ = events_tx.send(VoiceEvent::PeerSpeaking { user_id: uid, speaking: sp });
                                }
                                Some(8) => {
                                    // Reconnect/hello from server: ignore here
                                }
                                _ => {}
                            }
                        }
                    } else if matches!(msg, Message::Close(_)) {
                        let _ = events_tx.send(VoiceEvent::Disconnected("voice ws closed".into()));
                        return;
                    }
                }
                Err(e) if is_would_block(&e) => break,
                Err(e) => {
                    let _ = events_tx.send(VoiceEvent::Disconnected(format!("ws: {e}")));
                    return;
                }
            }
        }
    }
    let _ = events_tx.send(VoiceEvent::Disconnected("voice session stopped".into()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtp_roundtrip() {
        let pcm = vec![0i16, 1, -1, 32767, -32768, 1234];
        let pkt = encode_rtp_packet(42, 999, 0xdeadbeef, &pcm);
        assert_eq!(pkt.len(), 12 + pcm.len() * 2);
        let (ssrc, out) = decode_rtp_packet(&pkt).unwrap();
        assert_eq!(ssrc, 0xdeadbeef);
        assert_eq!(out, pcm);
    }

    #[test]
    fn rejects_short_packet() {
        assert!(decode_rtp_packet(&[0u8; 5]).is_none());
    }
}
