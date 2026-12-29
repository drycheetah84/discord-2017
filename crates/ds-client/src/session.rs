//! Managed gateway session mirroring the verified 2017 `GatewaySocket` behaviour:
//! - waits for HELLO (20 s timeout), heartbeats on the server interval with
//!   initial jitter, tracks ACKs, reconnects on ACK timeout
//! - IDENTIFY with `presence`, `large_threshold: 100`, `synced_guilds: []`
//! - RESUME when a session + recent ACK (< 180 s) exist, else fresh IDENTIFY
//! - handles RECONNECT (op 7), INVALID_SESSION (op 9), server-requested
//!   HEARTBEAT (op 1), HEARTBEAT_ACK (op 11)

use crate::error::ClientError;
use crate::gateway::{GatewayClient, GatewayEncoding, GatewayOptions};
use ds_core::gateway::{self, opcode, GatewayPayload};
use serde_json::json;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct Presence {
    pub status: String,
    pub since: Option<i64>,
    pub game: Option<serde_json::Value>,
    pub afk: bool,
}

impl Default for Presence {
    fn default() -> Self {
        Presence { status: "online".into(), since: None, game: None, afk: false }
    }
}

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub gateway_base: String,
    pub token: String,
    pub encoding: GatewayEncoding,
    pub compress: bool,
    pub presence: Presence,
    /// OS reported in `properties.$os` etc. Defaults to "Windows" / "Discord Client" / "desktop".
    pub os: String,
    pub browser: String,
    pub device: String,
}

impl SessionConfig {
    pub fn new(gateway_base: impl Into<String>, token: impl Into<String>) -> Self {
        SessionConfig {
            gateway_base: gateway_base.into(),
            token: token.into(),
            encoding: GatewayEncoding::Json,
            compress: false,
            presence: Presence::default(),
            os: "Windows".into(),
            browser: "Discord Client".into(),
            device: "desktop".into(),
        }
    }
}

const ACK_TIMEOUT_RESUME_WINDOW: Duration = Duration::from_secs(180);
const HELLO_TIMEOUT: Duration = Duration::from_secs(20);

pub struct GatewaySession {
    client: GatewayClient,
    cfg: SessionConfig,
    session_id: Option<String>,
    seq: i64,
    last_ack: Option<Instant>,
    heartbeat_interval: Option<Duration>,
    next_due: Option<Instant>,
    acked: bool,
    established: bool,
    cmd_rx: Option<std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<GatewayPayload>>>>,
}

impl GatewaySession {
    /// Connect, complete HELLO and send the initial IDENTIFY.
    pub async fn connect(cfg: SessionConfig) -> Result<Self, ClientError> {
        let opts = GatewayOptions { encoding: cfg.encoding, compress: cfg.compress };
        let mut client = GatewayClient::connect(&cfg.gateway_base, opts).await?;
        let hello = wait_for_hello(&mut client).await?;
        let mut s = GatewaySession {
            client,
            cfg,
            session_id: None,
            seq: 0,
            last_ack: None,
            heartbeat_interval: None,
            next_due: None,
            acked: true,
            established: false,
            cmd_rx: None,
        };
        s.apply_hello(&hello)?;
        s.send_identify().await?;
        Ok(s)
    }

    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }

    pub fn seq(&self) -> i64 {
        self.seq
    }

    pub fn is_established(&self) -> bool {
        self.established
    }

    /// Wait for the next DISPATCH event, driving heartbeats / reconnects internally.
    /// Attach an outbound command channel (voice state updates, presence, etc.).
    pub fn set_command_receiver(
        &mut self,
        rx: std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<GatewayPayload>>>,
    ) {
        self.cmd_rx = Some(rx);
    }

    async fn flush_commands(&mut self) -> Result<(), ClientError> {
        let mut pending = Vec::new();
        if let Some(rx) = &self.cmd_rx {
            if let Ok(g) = rx.lock() {
                while let Ok(p) = g.try_recv() {
                    pending.push(p);
                }
            }
        }
        for p in pending {
            self.client.send(&p).await?;
        }
        Ok(())
    }

    pub async fn next_event(&mut self) -> Result<GatewayPayload, ClientError> {
        loop {
            self.flush_commands().await?;
            let cmd_poll = self.cmd_rx.is_some();
            let payload = match self.next_due {
                Some(due) => {
                    let now = Instant::now();
                    if now >= due {
                        self.on_tick().await?;
                        continue;
                    }
                    let mut wait = due - now;
                    if cmd_poll && wait > Duration::from_millis(50) {
                        wait = Duration::from_millis(50);
                    }
                    match tokio::time::timeout(wait, self.client.recv()).await {
                        Err(_) => {
                            self.flush_commands().await?;
                            if self.next_due.map_or(false, |d| Instant::now() >= d) {
                                self.on_tick().await?;
                            }
                            continue;
                        }
                        Ok(res) => res?,
                    }
                }
                None if cmd_poll => {
                    match tokio::time::timeout(Duration::from_millis(50), self.client.recv()).await {
                        Err(_) => continue,
                        Ok(res) => res?,
                    }
                }
                None => self.client.recv().await?,
            };
            if let Some(ev) = self.on_payload(payload).await? {
                return Ok(ev);
            }
        }
    }

    pub async fn close(&mut self) -> Result<(), ClientError> {
        self.client.close().await
    }

    fn apply_hello(&mut self, payload: &GatewayPayload) -> Result<(), ClientError> {
        let hello: gateway::Hello = serde_json::from_value(payload.d.clone().unwrap_or_default())?;
        let interval = Duration::from_millis(hello.heartbeat_interval.max(1));
        self.heartbeat_interval = Some(interval);
        // initial heartbeat after random(0..interval), as in the 2017 client
        let jitter_ns = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) as u64;
        let jitter_ms = jitter_ns % interval.as_millis().max(1) as u64;
        self.next_due = Some(Instant::now() + Duration::from_millis(jitter_ms));
        self.acked = true;
        Ok(())
    }

    async fn send_identify(&mut self) -> Result<(), ClientError> {
        self.seq = 0;
        self.session_id = None;
        let p = &self.cfg.presence;
        let payload = GatewayPayload::new(
            opcode::IDENTIFY,
            json!({
                "token": self.cfg.token,
                "properties": {
                    "$os": self.cfg.os,
                    "$browser": self.cfg.browser,
                    "$device": self.cfg.device,
                    "$referrer": "",
                    "$referring_domain": ""
                },
                "large_threshold": gateway::LARGE_THRESHOLD,
                "synced_guilds": [],
                "presence": {
                    "status": p.status,
                    "since": p.since,
                    "game": p.game,
                    "afk": p.afk
                },
                // only legacy per-message compression sets this; never zlib-stream
                "compress": false
            }),
        );
        self.client.send(&payload).await
    }

    async fn send_resume(&mut self) -> Result<(), ClientError> {
        let sid = self.session_id.clone().unwrap_or_default();
        let payload = gateway::resume(&self.cfg.token, &sid, self.seq);
        self.client.send(&payload).await
    }

    async fn send_identify_or_resume(&mut self) -> Result<(), ClientError> {
        let can_resume = self.session_id.is_some()
            && self.last_ack.map_or(true, |t| t.elapsed() <= ACK_TIMEOUT_RESUME_WINDOW);
        if can_resume {
            self.send_resume().await
        } else {
            self.send_identify().await
        }
    }

    async fn reconnect(&mut self) -> Result<(), ClientError> {
        let _ = self.client.close().await;
        let opts = GatewayOptions { encoding: self.cfg.encoding, compress: self.cfg.compress };
        let mut client = GatewayClient::connect(&self.cfg.gateway_base, opts).await?;
        let hello = wait_for_hello(&mut client).await?;
        self.client = client;
        self.apply_hello(&hello)?;
        self.send_identify_or_resume().await
    }

    async fn on_tick(&mut self) -> Result<(), ClientError> {
        let Some(interval) = self.heartbeat_interval else {
            self.next_due = None;
            return Ok(());
        };
        if self.acked {
            self.acked = false;
            let payload = gateway::heartbeat(Some(self.seq));
            self.client.send(&payload).await?;
            self.next_due = Some(Instant::now() + interval);
        } else {
            // ACK timeout: close(4000) and reconnect/resume
            self.reconnect().await?;
        }
        Ok(())
    }

    async fn on_payload(&mut self, payload: GatewayPayload) -> Result<Option<GatewayPayload>, ClientError> {
        if let Some(s) = payload.s {
            self.seq = s;
        }
        match payload.op {
            opcode::HELLO => {
                self.apply_hello(&payload)?;
            }
            opcode::HEARTBEAT => {
                // server requested an immediate heartbeat
                self.acked = false;
                let payload = gateway::heartbeat(Some(self.seq));
                self.client.send(&payload).await?;
                if let Some(interval) = self.heartbeat_interval {
                    self.next_due = Some(Instant::now() + interval);
                }
            }
            opcode::HEARTBEAT_ACK => {
                self.acked = true;
                self.last_ack = Some(Instant::now());
            }
            opcode::RECONNECT => {
                self.reconnect().await?;
            }
            opcode::INVALID_SESSION => {
                let resumable = payload.d.as_ref().and_then(|d| d.as_bool()).unwrap_or(false);
                if resumable && self.session_id.is_some() {
                    self.send_resume().await?;
                } else {
                    self.send_identify().await?;
                }
            }
            opcode::DISPATCH => {
                match payload.t.as_deref() {
                    Some("READY") => {
                        self.session_id = payload
                            .d
                            .as_ref()
                            .and_then(|d| d.get("session_id"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        self.last_ack = Some(Instant::now());
                        self.established = true;
                    }
                    Some("RESUMED") => {
                        self.last_ack = Some(Instant::now());
                        self.established = true;
                    }
                    _ => {}
                }
                return Ok(Some(payload));
            }
            _ => {}
        }
        Ok(None)
    }
}

async fn wait_for_hello(client: &mut GatewayClient) -> Result<GatewayPayload, ClientError> {
    let fut = async {
        loop {
            let p = client.recv().await?;
            if p.op == opcode::HELLO {
                return Ok::<GatewayPayload, ClientError>(p);
            }
        }
    };
    match tokio::time::timeout(HELLO_TIMEOUT, fut).await {
        Ok(res) => res,
        Err(_) => Err(ClientError::Protocol("timed out waiting for OP_HELLO".into())),
    }
}
