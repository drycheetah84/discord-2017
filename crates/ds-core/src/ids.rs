//! Discord snowflake IDs (64-bit, epoch 2015-01-01T00:00:00Z).

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// Discord epoch: 2015-01-01T00:00:00.000Z in Unix milliseconds.
pub const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Snowflake(pub u64);

impl Snowflake {
    pub const fn new(raw: u64) -> Self {
        Snowflake(raw)
    }

    pub fn parse(s: &str) -> Option<Self> {
        s.parse::<u64>().ok().map(Snowflake)
    }

    pub fn raw(self) -> u64 {
        self.0
    }

    /// Milliseconds since the Unix epoch.
    pub fn timestamp_ms(self) -> u64 {
        (self.0 >> 22) + DISCORD_EPOCH_MS
    }

    pub fn worker_id(self) -> u64 {
        (self.0 >> 17) & 0x1F
    }

    pub fn process_id(self) -> u64 {
        (self.0 >> 12) & 0x1F
    }

    pub fn increment(self) -> u64 {
        self.0 & 0xFFF
    }

    /// Build a snowflake from its parts.
    pub fn from_parts(timestamp_ms: u64, worker_id: u64, process_id: u64, increment: u64) -> Self {
        let delta = timestamp_ms.saturating_sub(DISCORD_EPOCH_MS);
        Snowflake(((delta & ((1 << 42) - 1)) << 22) | ((worker_id & 0x1F) << 17) | ((process_id & 0x1F) << 12) | (increment & 0xFFF))
    }
}

impl fmt::Display for Snowflake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for Snowflake {
    type Err = std::num::ParseIntError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse::<u64>().map(Snowflake)
    }
}

impl Serialize for Snowflake {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.to_string())
    }
}

impl<'de> Deserialize<'de> for Snowflake {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Snowflake;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a snowflake string or number")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Snowflake, E> {
                Snowflake::parse(v).ok_or_else(|| E::custom("invalid snowflake"))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Snowflake, E> {
                Ok(Snowflake(v))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Snowflake, E> {
                if v < 0 {
                    return Err(E::custom("negative snowflake"));
                }
                Ok(Snowflake(v as u64))
            }
        }
        deserializer.deserialize_any(V)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_roundtrip() {
        let ts = DISCORD_EPOCH_MS + 123_456_789;
        let s = Snowflake::from_parts(ts, 1, 0, 7);
        assert_eq!(s.timestamp_ms(), ts);
        assert_eq!(s.worker_id(), 1);
        assert_eq!(s.process_id(), 0);
        assert_eq!(s.increment(), 7);
        assert_eq!(Snowflake::parse(&s.to_string()), Some(s));
    }

    #[test]
    fn serde_is_string() {
        let s = Snowflake(150_000_000_000_000_001);
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(j, "\"150000000000000001\"");
        let back: Snowflake = serde_json::from_str(&j).unwrap();
        assert_eq!(back, s);
        let from_num: Snowflake = serde_json::from_str("150000000000000001").unwrap();
        assert_eq!(from_num, s);
    }
}
