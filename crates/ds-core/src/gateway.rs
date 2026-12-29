//! Gateway v6 framing: opcodes, close codes, payload helpers.
//!
//! Confirmed from the 2017-11-11 login page inline script: the client connects
//! to `GET /gateway`'s URL as `/?encoding=json|etf&v=6[&compress=zlib-stream]`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const GATEWAY_VERSION: u8 = 6;
/// `LARGE_THRESHOLD` from the 2017 client constants (`_.LARGE_THRESHOLD = 100`).
pub const LARGE_THRESHOLD: u16 = 100;

/// Gateway opcodes (v6, 2017).
pub mod opcode {
    pub const DISPATCH: u8 = 0;
    pub const HEARTBEAT: u8 = 1;
    pub const IDENTIFY: u8 = 2;
    pub const PRESENCE_UPDATE: u8 = 3;
    pub const VOICE_STATE_UPDATE: u8 = 4;
    pub const VOICE_SERVER_PING: u8 = 5;
    pub const RESUME: u8 = 6;
    pub const RECONNECT: u8 = 7;
    pub const REQUEST_GUILD_MEMBERS: u8 = 8;
    pub const INVALID_SESSION: u8 = 9;
    pub const HELLO: u8 = 10;
    pub const HEARTBEAT_ACK: u8 = 11;
}

/// Gateway close codes (2017).
pub mod close_code {
    pub const UNKNOWN_ERROR: u16 = 4000;
    pub const UNKNOWN_OPCODE: u16 = 4001;
    pub const DECODE_ERROR: u16 = 4002;
    pub const NOT_AUTHENTICATED: u16 = 4003;
    pub const AUTHENTICATION_FAILED: u16 = 4004;
    pub const ALREADY_AUTHENTICATED: u16 = 4005;
    pub const INVALID_SEQ: u16 = 4007;
    pub const RATE_LIMITED: u16 = 4008;
    pub const SESSION_TIMED_OUT: u16 = 4009;
    pub const INVALID_SHARD: u16 = 4010;
    pub const SHARDING_REQUIRED: u16 = 4011;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayPayload {
    pub op: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s: Option<i64>,
    #[serde(default, rename = "t", skip_serializing_if = "Option::is_none")]
    pub t: Option<String>,
}

impl GatewayPayload {
    pub fn new(op: u8, d: impl Into<Value>) -> Self {
        GatewayPayload { op, d: Some(d.into()), s: None, t: None }
    }

    pub fn dispatch(t: impl Into<String>, s: i64, d: impl Into<Value>) -> Self {
        GatewayPayload { op: opcode::DISPATCH, d: Some(d.into()), s: Some(s), t: Some(t.into()) }
    }

    /// Is this a DISPATCH event with the given name?
    pub fn is_event(&self, name: &str) -> bool {
        self.op == opcode::DISPATCH && self.t.as_deref() == Some(name)
    }

    pub fn to_json_string(&self) -> String {
        serde_json::to_string(self).expect("gateway payload serializes")
    }
}

/// HELLO payload (`op 10`).
#[derive(Debug, Clone, Deserialize)]
pub struct Hello {
    pub heartbeat_interval: u64,
    #[serde(default)]
    pub _trace: Vec<String>,
}

/// Build an IDENTIFY payload (`op 2`). No `intents` field in 2017.
pub fn identify(token: &str, os: &str, browser: &str, device: &str, compress: bool, large_threshold: u16) -> GatewayPayload {
    GatewayPayload::new(
        opcode::IDENTIFY,
        json!({
            "token": token,
            "properties": {
                "$os": os,
                "$browser": browser,
                "$device": device,
                "$referrer": "",
                "$referring_domain": ""
            },
            "large_threshold": large_threshold,
            "synced_guilds": [],
            "presence": {
                "status": "online",
                "since": null,
                "game": null,
                "afk": false
            },
            "compress": compress
        }),
    )
}

/// Build a RESUME payload (`op 6`).
pub fn resume(token: &str, session_id: &str, seq: i64) -> GatewayPayload {
    GatewayPayload::new(opcode::RESUME, json!({
        "token": token,
        "session_id": session_id,
        "seq": seq
    }))
}

/// Build a HEARTBEAT payload (`op 1`).
pub fn heartbeat(last_seq: Option<i64>) -> GatewayPayload {
    GatewayPayload { op: opcode::HEARTBEAT, d: Some(match last_seq { Some(s) => json!(s), None => Value::Null }), s: None, t: None }
}

/// Build a gateway URL with 2017 query parameters.
/// Ensures a `/` path exists before the query (some HTTP servers reject
/// request targets like `GET ?encoding=...`).
pub fn gateway_url(base: &str, encoding: &str, compress_zlib_stream: bool) -> String {
    let mut base = base.to_string();
    if !base.contains('?') {
        let has_path = match base.split_once("://") {
            Some((_, rest)) => rest.contains('/'),
            None => base.contains('/'),
        };
        if !has_path {
            base.push('/');
        }
    }
    let sep = if base.contains('?') { '&' } else { '?' };
    let mut url = format!("{base}{sep}encoding={encoding}&v={GATEWAY_VERSION}");
    if compress_zlib_stream {
        url.push_str("&compress=zlib-stream");
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identify_has_no_intents() {
        let p = identify("tok", "Windows", "Discord Client", "desktop", true, 250);
        assert_eq!(p.op, 2);
        let d = p.d.unwrap();
        assert!(d.get("intents").is_none());
        assert_eq!(d["token"], "tok");
        assert_eq!(d["properties"]["$os"], "Windows");
        assert_eq!(d["compress"], true);
    }

    #[test]
    fn gateway_url_matches_inline_script() {
        assert_eq!(
            gateway_url("wss://gateway.discord.gg", "etf", true),
            "wss://gateway.discord.gg/?encoding=etf&v=6&compress=zlib-stream"
        );
        assert_eq!(
            gateway_url("ws://localhost:8081/", "json", false),
            "ws://localhost:8081/?encoding=json&v=6"
        );
        let hb = heartbeat(Some(5));
        assert_eq!(hb.to_json_string(), r#"{"op":1,"d":5}"#);
    }
}
