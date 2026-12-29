use crate::error::ClientError;
use crate::rest::RestClient;
use ds_core::model::{Channel, Guild, Message};
use ds_core::rest::endpoints;
use serde_json::json;

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

impl RestClient {
    pub fn create_guild(&self, name: &str) -> Result<Guild, ClientError> {
        let v: serde_json::Value = self.send_json("POST", endpoints::guilds(), &json!({ "name": name }))?;
        Ok(serde_json::from_value(v)?)
    }

    pub fn create_channel(&self, guild: &str, name: &str, kind: u8) -> Result<Channel, ClientError> {
        let v: serde_json::Value = self.send_json(
            "POST",
            &endpoints::guild_channels(guild),
            &json!({ "name": name, "type": kind }),
        )?;
        Ok(serde_json::from_value(v)?)
    }

    pub fn rename_guild(&self, guild: &str, name: &str) -> Result<Guild, ClientError> {
        let v: serde_json::Value = self.send_json("PATCH", &endpoints::guild(guild), &json!({ "name": name }))?;
        Ok(serde_json::from_value(v)?)
    }

    pub fn open_dm(&self, recipient_id: &str) -> Result<Channel, ClientError> {
        let v: serde_json::Value = self.send_json("POST", endpoints::user_dm_channels(), &json!({ "recipient_id": recipient_id }))?;
        Ok(serde_json::from_value(v)?)
    }

    pub fn search_messages(&self, channel: &str, q: &str) -> Result<Vec<Message>, ClientError> {
        let path = format!("{}?content={}", endpoints::search_channel(channel), enc(q));
        let v: serde_json::Value = self.get_json(&path)?;
        Ok(serde_json::from_value(v["messages"].clone())?)
    }

    pub fn pin_message(&self, channel: &str, message: &str, pin: bool) -> Result<(), ClientError> {
        let url = format!("{}/{}", endpoints::pins(channel), message);
        let req = self.agent.request(if pin { "PUT" } else { "DELETE" }, &self.url(&url));
        let req = match &self.token {
            Some(t) => req.set("Authorization", t),
            None => req,
        };
        match req.call() {
            Ok(_) => Ok(()),
            Err(e) => Err(ClientError::Transport(e.to_string())),
        }
    }

    pub fn set_status(&self, status: &str) -> Result<(), ClientError> {
        let v: serde_json::Value =
            self.send_json("PATCH", endpoints::settings(), &json!({ "status": status }))?;
        let _ = v;
        Ok(())
    }

    pub fn voice_state(
        &self,
        guild: &str,
        channel: Option<&str>,
        self_mute: bool,
        self_deaf: bool,
    ) -> Result<(), ClientError> {
        let url = self.url("/voice/state");
        let ch = match channel {
            Some(c) => json!(c),
            None => json!(null),
        };
        let body = json!({ "guild_id": guild, "channel_id": ch, "self_mute": self_mute, "self_deaf": self_deaf });
        let _ = &self.token;
        let mut req = self.agent.request("POST", &url);
        if let Some(t) = &self.token {
            req = req.set("Authorization", t);
        }
        let req = req.send_json(body);
        match req {
            Ok(_) => Ok(()),
            Err(e) => Err(ClientError::Transport(e.to_string())),
        }
    }
}
