//! Blocking REST v6 client.

use crate::error::ClientError;
use ds_core::model::{GatewayInfo, Guild, GuildSummary, LoginResponse, Message, User};
use ds_core::rest::endpoints;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::json;

#[derive(Clone)]
pub struct RestClient {
    base: String,
    pub(crate) token: Option<String>,
    pub(crate) agent: ureq::Agent,
}

impl RestClient {
    /// `base` should include the version, e.g. `http://localhost:8080/api/v6`.
    pub fn new(base: impl Into<String>) -> Self {
        RestClient { base: base.into().trim_end_matches('/').to_string(), token: None, agent: ureq::Agent::new() }
    }

    pub fn with_token(base: impl Into<String>, token: impl Into<String>) -> Self {
        RestClient { token: Some(token.into()), ..Self::new(base) }
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn map_ureq(&self, err: ureq::Error) -> ClientError {
        match err {
            ureq::Error::Status(status, resp) => {
                let body = resp.into_string().unwrap_or_default();
                ClientError::Http { status, body }
            }
            other => ClientError::Transport(other.to_string()),
        }
    }

    pub(crate) fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, ClientError> {
        let mut req = self.agent.get(&self.url(path));
        if let Some(tok) = &self.token {
            req = req.set("Authorization", tok);
        }
        let resp = req.call().map_err(|e| self.map_ureq(e))?;
        serde_json::from_reader(resp.into_reader()).map_err(ClientError::Json)
    }

    pub(crate) fn send_json<B: Serialize, T: DeserializeOwned>(&self, method: &str, path: &str, body: &B) -> Result<T, ClientError> {
        let mut req = self.agent.request(method, &self.url(path));
        if let Some(tok) = &self.token {
            req = req.set("Authorization", tok);
        }
        let resp = req.send_json(body).map_err(|e| self.map_ureq(e))?;
        serde_json::from_reader(resp.into_reader()).map_err(ClientError::Json)
    }

    pub(crate) fn send_empty(&self, method: &str, path: &str) -> Result<(), ClientError> {
        let mut req = self.agent.request(method, &self.url(path));
        if let Some(tok) = &self.token {
            req = req.set("Authorization", tok);
        }
        match req.call() {
            Ok(_) => Ok(()),
            Err(e) => Err(self.map_ureq(e)),
        }
    }

    // --- auth ---
    pub fn login(&mut self, email: &str, password: &str) -> Result<LoginResponse, ClientError> {
        let body = json!({ "email": email, "password": password });
        let resp: LoginResponse = self.send_json("POST", endpoints::login(), &body)?;
        self.token = Some(resp.token.clone());
        Ok(resp)
    }

    pub fn logout(&self) -> Result<(), ClientError> {
        self.send_empty("POST", endpoints::logout())
    }

    // --- gateway ---
    pub fn gateway(&self) -> Result<GatewayInfo, ClientError> {
        self.get_json(endpoints::gateway())
    }

    // --- users / guilds ---
    pub fn me(&self) -> Result<User, ClientError> {
        self.get_json(endpoints::me())
    }

    pub fn my_guilds(&self) -> Result<Vec<GuildSummary>, ClientError> {
        self.get_json(endpoints::user_guilds())
    }

    pub fn guild(&self, guild_id: &str) -> Result<Guild, ClientError> {
        self.get_json(&endpoints::guild(guild_id))
    }

    pub fn guild_channels(&self, guild_id: &str) -> Result<Vec<ds_core::model::Channel>, ClientError> {
        self.get_json(&endpoints::guild_channels(guild_id))
    }

    pub fn guild_members(&self, guild_id: &str) -> Result<Vec<ds_core::model::Member>, ClientError> {
        self.get_json(&endpoints::guild_members(guild_id))
    }

    // --- messages ---
    pub fn messages(&self, channel_id: &str, limit: u32) -> Result<Vec<Message>, ClientError> {
        self.get_json(&format!("{}?limit={}", endpoints::messages(channel_id), limit))
    }

    pub fn send_message(&self, channel_id: &str, content: &str) -> Result<Message, ClientError> {
        let body = json!({ "content": content, "tts": false });
        self.send_json("POST", &endpoints::messages(channel_id), &body)
    }

    pub fn edit_message(&self, channel_id: &str, message_id: &str, content: &str) -> Result<Message, ClientError> {
        let body = json!({ "content": content });
        self.send_json("PATCH", &format!("{}/{}", endpoints::messages(channel_id), message_id), &body)
    }

    pub fn delete_message(&self, channel_id: &str, message_id: &str) -> Result<(), ClientError> {
        self.send_empty("DELETE", &format!("{}/{}", endpoints::messages(channel_id), message_id))
    }

    pub fn typing(&self, channel_id: &str) -> Result<(), ClientError> {
        self.send_empty("POST", &endpoints::typing(channel_id))
    }

    pub fn add_reaction(&self, channel_id: &str, message_id: &str, emoji: &str) -> Result<(), ClientError> {
        let encoded: String = emoji
            .bytes()
            .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect();
        let req = self
            .agent
            .put(&self.url(&endpoints::reaction_user(channel_id, message_id, &encoded)))
            .set("Authorization", self.token.as_deref().unwrap_or(""));
        match req.call() {
            Ok(_) => Ok(()),
            Err(e) => Err(self.map_ureq(e)),
        }
    }

    pub fn voice_regions(&self) -> Result<serde_json::Value, ClientError> {
        self.get_json(endpoints::voice_regions())
    }

    pub fn dm_channels(&self) -> Result<Vec<ds_core::model::Channel>, ClientError> {
        self.get_json(endpoints::user_dm_channels())
    }
}
