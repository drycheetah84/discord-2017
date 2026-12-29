//! Typed 2017 (API v6) objects as sent by the emulator and the original API.

use crate::ids::Snowflake;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct User {
    pub id: Snowflake,
    pub username: String,
    pub discriminator: String,
    pub avatar: Option<String>,
    #[serde(default)]
    pub bot: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mfa_enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Overwrite {
    pub id: Snowflake,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(deserialize_with = "de_u64")]
    pub allow: u64,
    #[serde(deserialize_with = "de_u64")]
    pub deny: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Channel {
    pub id: Snowflake,
    #[serde(rename = "type")]
    pub kind: u8,
    #[serde(default)]
    pub guild_id: Option<Snowflake>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub nsfw: Option<bool>,
    #[serde(default)]
    pub last_message_id: Option<Snowflake>,
    #[serde(default)]
    pub permission_overwrites: Option<Vec<Overwrite>>,
    #[serde(default)]
    pub recipients: Option<Vec<User>>,
    #[serde(default)]
    pub owner_id: Option<Snowflake>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Role {
    pub id: Snowflake,
    pub name: String,
    #[serde(default)]
    pub color: i64,
    #[serde(default)]
    pub hoist: bool,
    #[serde(default)]
    pub position: i64,
    #[serde(default, deserialize_with = "de_u64")]
    pub permissions: u64,
    #[serde(default)]
    pub managed: bool,
    #[serde(default)]
    pub mentionable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Member {
    #[serde(default)]
    pub user: Option<User>,
    #[serde(default)]
    pub nick: Option<String>,
    #[serde(default)]
    pub roles: Vec<Snowflake>,
    #[serde(default)]
    pub joined_at: String,
    #[serde(default)]
    pub deaf: bool,
    #[serde(default)]
    pub mute: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Guild {
    pub id: Snowflake,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub splash: Option<String>,
    #[serde(default)]
    pub owner_id: Option<Snowflake>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub afk_channel_id: Option<Snowflake>,
    #[serde(default)]
    pub afk_timeout: Option<i64>,
    #[serde(default)]
    pub embed_channel_id: Option<Snowflake>,
    #[serde(default)]
    pub verification_level: Option<i64>,
    #[serde(default)]
    pub default_message_notifications: Option<i64>,
    #[serde(default)]
    pub explicit_content_filter: Option<i64>,
    #[serde(default)]
    pub roles: Vec<Role>,
    #[serde(default)]
    pub emojis: Vec<serde_json::Value>,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub mfa_level: Option<i64>,
    #[serde(default)]
    pub joined_at: Option<String>,
    #[serde(default)]
    pub large: Option<bool>,
    #[serde(default)]
    pub unavailable: Option<bool>,
    #[serde(default)]
    pub member_count: Option<i64>,
    #[serde(default)]
    pub voice_states: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    pub members: Option<Vec<Member>>,
    #[serde(default)]
    pub channels: Option<Vec<Channel>>,
    #[serde(default)]
    pub presences: Option<Vec<serde_json::Value>>,
}

impl Guild {
    pub fn channel(&self, id: Snowflake) -> Option<&Channel> {
        self.channels.as_ref()?.iter().find(|c| c.id == id)
    }

    pub fn member(&self, id: Snowflake) -> Option<&Member> {
        self.members.as_ref()?.iter().find(|m| m.user.as_ref().is_some_and(|u| u.id == id))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GuildSummary {
    pub id: Snowflake,
    pub name: String,
    pub icon: Option<String>,
    #[serde(default)]
    pub owner: bool,
    #[serde(default, deserialize_with = "de_u64")]
    pub permissions: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Emoji {
    pub id: Option<Snowflake>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reaction {
    pub count: i64,
    #[serde(default)]
    pub me: bool,
    pub emoji: Emoji,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub id: Snowflake,
    pub channel_id: Snowflake,
    pub author: User,
    #[serde(default)]
    pub content: String,
    pub timestamp: String,
    #[serde(default)]
    pub edited_timestamp: Option<String>,
    #[serde(default)]
    pub tts: bool,
    #[serde(default)]
    pub mention_everyone: bool,
    #[serde(default)]
    pub mentions: Vec<User>,
    #[serde(default)]
    pub mention_roles: Vec<Snowflake>,
    #[serde(default)]
    pub attachments: Vec<serde_json::Value>,
    #[serde(default)]
    pub embeds: Vec<serde_json::Value>,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    #[serde(default)]
    pub nonce: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(rename = "type", default)]
    pub kind: u8,
}

/// Deserialize a u64 from either a JSON number or a numeric string.
fn de_u64<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum V {
        N(u64),
        S(String),
    }
    match Option::<V>::deserialize(d)? {
        None => Ok(0),
        Some(V::N(n)) => Ok(n),
        Some(V::S(s)) => s.parse::<u64>().map_err(serde::de::Error::custom),
    }
}

/// Login response: `POST /auth/login`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: User,
}

/// `GET /gateway` response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayInfo {
    pub url: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_guild_json() {
        let j = r#"{
            "id":"160000000000000001","name":"Discord 2017","owner_id":"150000000000000001",
            "roles":[{"id":"160000000000000001","name":"@everyone","permissions":104324673}],
            "channels":[{"id":"170000000000000001","type":0,"guild_id":"160000000000000001","name":"general","position":0}],
            "members":[{"user":{"id":"150000000000000001","username":"retro","discriminator":"0001","avatar":null},"roles":[],"joined_at":"2017-11-11T00:00:00.000000+00:00"}],
            "features":[],"emojis":[]
        }"#;
        let g: Guild = serde_json::from_str(j).unwrap();
        assert_eq!(g.name, "Discord 2017");
        assert_eq!(g.roles[0].permissions, 104_324_673);
        assert_eq!(g.channels.as_ref().unwrap()[0].kind, 0);
        assert_eq!(g.member(Snowflake(150_000_000_000_000_001)).unwrap().user.as_ref().unwrap().username, "retro");
    }

    #[test]
    fn permissions_accept_strings() {
        let r: Role = serde_json::from_str(r#"{"id":"1","name":"x","permissions":"2048"}"#).unwrap();
        assert_eq!(r.permissions, 2048);
    }
}
