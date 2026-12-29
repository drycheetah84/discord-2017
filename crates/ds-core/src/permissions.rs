//! Permission bitfield and 2017 enum constants, extracted from the
//! archived 2017-11-11 bundle (`t.Permissions`, `t.MessageTypes`, ...).

use serde::{Deserialize, Serialize};
use std::ops::{BitAnd, BitOr, BitOrAssign};

/// Bitfield of Discord permissions (2017 layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Permissions(pub u64);

impl Permissions {
    pub const CREATE_INSTANT_INVITE: Permissions = Permissions(1);
    pub const KICK_MEMBERS: Permissions = Permissions(1 << 1);
    pub const BAN_MEMBERS: Permissions = Permissions(1 << 2);
    pub const ADMINISTRATOR: Permissions = Permissions(1 << 3);
    pub const MANAGE_CHANNELS: Permissions = Permissions(1 << 4);
    pub const MANAGE_GUILD: Permissions = Permissions(1 << 5);
    pub const ADD_REACTIONS: Permissions = Permissions(1 << 6);
    pub const VIEW_AUDIT_LOG: Permissions = Permissions(1 << 7);
    pub const VIEW_CHANNEL: Permissions = Permissions(1 << 10);
    pub const SEND_MESSAGES: Permissions = Permissions(1 << 11);
    /// Extracted name: `SEND_TSS_MESSAGES` (typo in the 2017 client).
    pub const SEND_TSS_MESSAGES: Permissions = Permissions(1 << 12);
    pub const SEND_TTS_MESSAGES: Permissions = Permissions(1 << 12);
    pub const MANAGE_MESSAGES: Permissions = Permissions(1 << 13);
    pub const EMBED_LINKS: Permissions = Permissions(1 << 14);
    pub const ATTACH_FILES: Permissions = Permissions(1 << 15);
    pub const READ_MESSAGE_HISTORY: Permissions = Permissions(1 << 16);
    pub const MENTION_EVERYONE: Permissions = Permissions(1 << 17);
    pub const USE_EXTERNAL_EMOJIS: Permissions = Permissions(1 << 18);
    pub const CONNECT: Permissions = Permissions(1 << 20);
    pub const SPEAK: Permissions = Permissions(1 << 21);
    pub const MUTE_MEMBERS: Permissions = Permissions(1 << 22);
    pub const DEAFEN_MEMBERS: Permissions = Permissions(1 << 23);
    pub const MOVE_MEMBERS: Permissions = Permissions(1 << 24);
    pub const USE_VAD: Permissions = Permissions(1 << 25);
    pub const CHANGE_NICKNAME: Permissions = Permissions(1 << 26);
    pub const MANAGE_NICKNAMES: Permissions = Permissions(1 << 27);
    pub const MANAGE_ROLES: Permissions = Permissions(1 << 28);
    pub const MANAGE_WEBHOOKS: Permissions = Permissions(1 << 29);
    pub const MANAGE_EMOJIS: Permissions = Permissions(1 << 30);

    /// Default `@everyone` permissions for a 2017 guild (104324673).
    pub const EVERYONE_2017: Permissions = Permissions(104_324_673);

    pub const fn bits(self) -> u64 {
        self.0
    }

    pub const fn from_bits(bits: u64) -> Permissions {
        Permissions(bits)
    }

    pub const fn contains(self, other: Permissions) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn intersects(self, other: Permissions) -> bool {
        (self.0 & other.0) != 0
    }

    pub const fn insert(self, other: Permissions) -> Permissions {
        Permissions(self.0 | other.0)
    }

    pub const fn remove(self, other: Permissions) -> Permissions {
        Permissions(self.0 & !other.0)
    }
}

impl BitOr for Permissions {
    type Output = Permissions;
    fn bitor(self, rhs: Permissions) -> Permissions {
        Permissions(self.0 | rhs.0)
    }
}

impl BitOrAssign for Permissions {
    fn bitor_assign(&mut self, rhs: Permissions) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for Permissions {
    type Output = Permissions;
    fn bitand(self, rhs: Permissions) -> Permissions {
        Permissions(self.0 & rhs.0)
    }
}

/// Channel types (2017).
pub mod channel_type {
    pub const GUILD_TEXT: u8 = 0;
    pub const DM: u8 = 1;
    pub const GUILD_VOICE: u8 = 2;
    pub const GROUP_DM: u8 = 3;
    pub const GUILD_CATEGORY: u8 = 4;
}

/// Message types (2017).
pub mod message_type {
    pub const DEFAULT: u8 = 0;
    pub const RECIPIENT_ADD: u8 = 1;
    pub const RECIPIENT_REMOVE: u8 = 2;
    pub const CALL: u8 = 3;
    pub const CHANNEL_NAME_CHANGE: u8 = 4;
    pub const CHANNEL_ICON_CHANGE: u8 = 5;
    pub const CHANNEL_PINNED_MESSAGE: u8 = 6;
    pub const GUILD_MEMBER_JOIN: u8 = 7;
}

/// Relationship types (2017).
pub mod relationship_type {
    pub const NONE: u8 = 0;
    pub const FRIEND: u8 = 1;
    pub const BLOCKED: u8 = 2;
    pub const PENDING_INCOMING: u8 = 3;
    pub const PENDING_OUTGOING: u8 = 4;
}

/// Status types (2017).
pub mod status {
    pub const ONLINE: &str = "online";
    pub const OFFLINE: &str = "offline";
    pub const IDLE: &str = "idle";
    pub const DND: &str = "dnd";
    pub const INVISIBLE: &str = "invisible";
}

/// Voice encryption modes observed in `discord_voice.node` (Dec 2017).
pub mod voice_encryption {
    pub const XSALSA20_POLY1305: &str = "xsalsa20_poly1305";
    pub const XSALSA20_POLY1305_SUFFIX: &str = "xsalsa20_poly1305_suffix";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_implies_bits() {
        let p = Permissions::ADMINISTRATOR | Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES;
        assert!(p.contains(Permissions::SEND_MESSAGES));
        assert!(!p.contains(Permissions::BAN_MEMBERS));
        assert_eq!(Permissions::SEND_TSS_MESSAGES.bits(), 4096);
        assert_eq!(Permissions::USE_VAD.bits(), 1 << 25);
        assert_eq!(Permissions::MANAGE_EMOJIS.bits(), 1 << 30);
        assert_eq!(Permissions::SEND_MESSAGES.bits(), 2048);
        assert_eq!(Permissions::EVERYONE_2017.bits(), 104_324_673);
    }
}
