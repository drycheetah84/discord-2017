//! Erlang External Term Format subset compatible with Discord's
//! `discord_erlpack` (2017 gateway, `encoding=etf`).
//!
//! Values are `serde_json::Value`: object keys are encoded as atoms (UTF-8),
//! strings as binaries, numbers as small/int/big integers or IEEE-754 floats,
//! booleans/null as the atoms `true`/`false`/`nil`.

use serde_json::{Map, Number, Value};

pub const ETF_VERSION: u8 = 131;

const TAG_NEW_FLOAT: u8 = 70;
const TAG_BIT_BINARY: u8 = 77;
const TAG_SMALL_INTEGER: u8 = 97;
const TAG_INTEGER: u8 = 98;
const TAG_OLD_FLOAT: u8 = 99;
const TAG_ATOM: u8 = 100;
const TAG_SMALL_TUPLE: u8 = 104;
const TAG_LARGE_TUPLE: u8 = 105;
const TAG_NIL: u8 = 106;
const TAG_STRING: u8 = 107;
const TAG_LIST: u8 = 108;
const TAG_BINARY: u8 = 109;
const TAG_SMALL_BIG: u8 = 110;
const TAG_SMALL_ATOM: u8 = 115;
const TAG_MAP: u8 = 116;
const TAG_ATOM_UTF8: u8 = 118;
const TAG_SMALL_ATOM_UTF8: u8 = 119;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EtfError {
    BadVersion(u8),
    Truncated,
    UnexpectedTag(u8),
    Invalid(&'static str),
}

impl std::fmt::Display for EtfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EtfError::BadVersion(v) => write!(f, "etf: bad version {v}"),
            EtfError::Truncated => write!(f, "etf: unexpected end of buffer"),
            EtfError::UnexpectedTag(t) => write!(f, "etf: unsupported tag {t}"),
            EtfError::Invalid(m) => write!(f, "etf: {m}"),
        }
    }
}

impl std::error::Error for EtfError {}

/// Encode a JSON value as an ETF term with the 131 version byte.
pub fn encode(value: &Value) -> Result<Vec<u8>, EtfError> {
    let mut out = Vec::with_capacity(64);
    out.push(ETF_VERSION);
    encode_term(&mut out, value)?;
    Ok(out)
}

fn encode_term(out: &mut Vec<u8>, v: &Value) -> Result<(), EtfError> {
    match v {
        Value::Null => out.push(TAG_NIL),
        Value::Bool(true) => write_atom(out, "true"),
        Value::Bool(false) => write_atom(out, "false"),
        Value::String(s) => write_binary(out, s.as_bytes()),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                encode_i64(out, i)?;
            } else if let Some(u) = n.as_u64() {
                encode_u64(out, u)?;
            } else if let Some(f) = n.as_f64() {
                out.push(TAG_NEW_FLOAT);
                out.extend_from_slice(&f.to_bits().to_be_bytes());
            } else {
                return Err(EtfError::Invalid("unsupported number"));
            }
        }
        Value::Array(items) => {
            out.push(TAG_LIST);
            out.extend_from_slice(&(items.len() as u32).to_be_bytes());
            for item in items {
                encode_term(out, item)?;
            }
            out.push(TAG_NIL);
        }
        Value::Object(map) => {
            out.push(TAG_MAP);
            out.extend_from_slice(&(map.len() as u32).to_be_bytes());
            for (k, val) in map {
                write_atom(out, k);
                encode_term(out, val)?;
            }
        }
    }
    Ok(())
}

fn write_atom(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    if b.len() <= 255 {
        out.push(TAG_SMALL_ATOM_UTF8);
        out.push(b.len() as u8);
    } else {
        out.push(TAG_ATOM_UTF8);
        out.extend_from_slice(&(b.len() as u16).to_be_bytes());
    }
    out.extend_from_slice(b);
}

fn write_binary(out: &mut Vec<u8>, b: &[u8]) {
    out.push(TAG_BINARY);
    out.extend_from_slice(&(b.len() as u32).to_be_bytes());
    out.extend_from_slice(b);
}

fn encode_i64(out: &mut Vec<u8>, n: i64) -> Result<(), EtfError> {
    if (0..=255).contains(&n) {
        out.push(TAG_SMALL_INTEGER);
        out.push(n as u8);
    } else if (i32::MIN as i64..=i32::MAX as i64).contains(&n) {
        out.push(TAG_INTEGER);
        out.extend_from_slice(&(n as i32).to_be_bytes());
    } else {
        encode_big(out, n < 0, n.unsigned_abs())?;
    }
    Ok(())
}

fn encode_u64(out: &mut Vec<u8>, n: u64) -> Result<(), EtfError> {
    if n <= i64::MAX as u64 {
        encode_i64(out, n as i64)
    } else {
        encode_big(out, false, n)
    }
}

/// SMALL_BIG_EXT: length byte, sign byte, little-endian magnitude bytes.
fn encode_big(out: &mut Vec<u8>, negative: bool, magnitude: u64) -> Result<(), EtfError> {
    let bytes = magnitude.to_be_bytes();
    let first = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len() - 1);
    let sig = &bytes[first..];
    if sig.len() > 255 {
        return Err(EtfError::Invalid("integer too large"));
    }
    out.push(TAG_SMALL_BIG);
    out.push(sig.len() as u8);
    out.push(if negative { 1 } else { 0 });
    out.extend(sig.iter().rev());
    Ok(())
}

/// Decode an ETF term (expects the 131 version byte) into `serde_json::Value`.
pub fn decode(data: &[u8]) -> Result<Value, EtfError> {
    if data.is_empty() {
        return Err(EtfError::Truncated);
    }
    if data[0] != ETF_VERSION {
        return Err(EtfError::BadVersion(data[0]));
    }
    let mut r = Reader { data, pos: 1 };
    r.term()
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Result<u8, EtfError> {
        let b = *self.data.get(self.pos).ok_or(EtfError::Truncated)?;
        self.pos += 1;
        Ok(b)
    }
    fn u16(&mut self) -> Result<u16, EtfError> {
        let s = self.bytes(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Result<u32, EtfError> {
        let s = self.bytes(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], EtfError> {
        let end = self.pos.checked_add(n).ok_or(EtfError::Truncated)?;
        if end > self.data.len() {
            return Err(EtfError::Truncated);
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn atom_text(&mut self, tag: u8) -> Result<String, EtfError> {
        let n = match tag {
            TAG_ATOM | TAG_ATOM_UTF8 => self.u16()? as usize,
            TAG_SMALL_ATOM | TAG_SMALL_ATOM_UTF8 => self.u8()? as usize,
            _ => return Err(EtfError::UnexpectedTag(tag)),
        };
        let b = self.bytes(n)?;
        Ok(String::from_utf8_lossy(b).into_owned())
    }

    fn term(&mut self) -> Result<Value, EtfError> {
        let tag = self.u8()?;
        match tag {
            TAG_NIL => Ok(Value::Null),
            TAG_SMALL_INTEGER => Ok(Value::from(self.u8()? as i64)),
            TAG_INTEGER => Ok(Value::from(self.u32()? as i32 as i64)),
            TAG_NEW_FLOAT => {
                let b = self.bytes(8)?;
                let mut arr = [0u8; 8];
                arr.copy_from_slice(b);
                Ok(Number::from_f64(f64::from_bits(u64::from_be_bytes(arr))).map(Value::Number).unwrap_or(Value::Null))
            }
            TAG_OLD_FLOAT => {
                let b = self.bytes(31)?;
                let trimmed: Vec<u8> = b.iter().copied().take_while(|&c| c != 0).collect();
                let s = String::from_utf8_lossy(&trimmed);
                Ok(s.parse::<f64>().ok().and_then(Number::from_f64).map(Value::Number).unwrap_or(Value::Null))
            }
            TAG_ATOM | TAG_ATOM_UTF8 | TAG_SMALL_ATOM | TAG_SMALL_ATOM_UTF8 => {
                let s = self.atom_text(tag)?;
                Ok(match s.as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    "nil" | "undefined" | "null" => Value::Null,
                    _ => Value::String(s),
                })
            }
            TAG_STRING => {
                let n = self.u16()? as usize;
                let b = self.bytes(n)?;
                Ok(Value::String(String::from_utf8_lossy(b).into_owned()))
            }
            TAG_BINARY => {
                let n = self.u32()? as usize;
                let b = self.bytes(n)?;
                Ok(Value::String(String::from_utf8_lossy(b).into_owned()))
            }
            TAG_BIT_BINARY => {
                let n = self.u32()? as usize;
                let _bits = self.u8()?;
                let b = self.bytes(n)?;
                Ok(Value::String(String::from_utf8_lossy(b).into_owned()))
            }
            TAG_LIST => {
                let n = self.u32()? as usize;
                if n > 1_000_000 {
                    return Err(EtfError::Invalid("list too long"));
                }
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.term()?);
                }
                let tail = self.term()?;
                if !tail.is_null() {
                    items.push(tail);
                }
                Ok(Value::Array(items))
            }
            TAG_SMALL_TUPLE => {
                let n = self.u8()? as usize;
                self.tuple(n)
            }
            TAG_LARGE_TUPLE => {
                let n = self.u32()? as usize;
                self.tuple(n)
            }
            TAG_MAP => {
                let n = self.u32()? as usize;
                if n > 1_000_000 {
                    return Err(EtfError::Invalid("map too large"));
                }
                let mut map = Map::with_capacity(n);
                for _ in 0..n {
                    let k = self.term()?;
                    let v = self.term()?;
                    let key = match k {
                        Value::String(s) => s,
                        other => other.to_string(),
                    };
                    map.insert(key, v);
                }
                Ok(Value::Object(map))
            }
            TAG_SMALL_BIG => {
                let n = self.u8()? as usize;
                let sign = self.u8()?;
                let bytes = self.bytes(n)?;
                let mut be = vec![0u8; n];
                for (i, b) in bytes.iter().rev().enumerate() {
                    be[i] = *b;
                }
                // Only integers up to 8 bytes fit i64/u64 exactly.
                let mut mag: u64 = 0;
                for b in be.iter().take(8) {
                    mag = (mag << 8) | *b as u64;
                }
                if n <= 8 {
                    if sign == 0 {
                        Ok(Value::from(mag))
                    } else if mag <= i64::MAX as u64 {
                        Ok(Value::from(-(mag as i64)))
                    } else {
                        Ok(Value::from(mag as i64))
                    }
                } else {
                    let mut f: f64 = 0.0;
                    for b in &be {
                        f = f * 256.0 + *b as f64;
                    }
                    if sign != 0 {
                        f = -f;
                    }
                    Ok(Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null))
                }
            }
            other => Err(EtfError::UnexpectedTag(other)),
        }
    }

    fn tuple(&mut self, n: usize) -> Result<Value, EtfError> {
        if n > 1_000_000 {
            return Err(EtfError::Invalid("tuple too large"));
        }
        let mut items = Vec::with_capacity(n);
        for _ in 0..n {
            items.push(self.term()?);
        }
        Ok(Value::Array(items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn known_bytes() {
        assert_eq!(encode(&json!(42)).unwrap(), vec![131, 97, 42]);
        assert_eq!(encode(&json!("ok")).unwrap(), vec![131, 109, 0, 0, 0, 2, b'o', b'k']);
        assert_eq!(encode(&json!({"a": 1})).unwrap(), vec![131, 116, 0, 0, 0, 1, 119, 1, b'a', 97, 1]);
    }

    #[test]
    fn roundtrip_gateway_like() {
        let v = json!({
            "op": 2,
            "d": {
                "token": "retro.abcdef",
                "properties": {"$os": "Windows", "$browser": "Discord Client", "$device": "desktop"},
                "compress": true,
                "large_threshold": 250,
                "nil_field": null,
                "list": ["a", 2, 3.5, false],
                "big": 1_099_511_627_776i64,
                "neg": -1234567
            }
        });
        let enc = encode(&v).unwrap();
        assert_eq!(enc[0], 131);
        let dec = decode(&enc).unwrap();
        assert_eq!(dec, v);
    }

    #[test]
    fn decodes_atom_and_binary_keys() {
        // hand-built map with ATOM_EXT key "t" (100, len 1) and binary value "READY"
        let bytes = [131u8, 116, 0, 0, 0, 1, 100, 0, 1, b't', 109, 0, 0, 0, 5, b'R', b'E', b'A', b'D', b'Y'];
        let v = decode(&bytes).unwrap();
        assert_eq!(v["t"], "READY");
    }

    #[test]
    fn rejects_bad_version() {
        assert_eq!(decode(&[130, 97, 1]), Err(EtfError::BadVersion(130)));
        assert_eq!(decode(&[]), Err(EtfError::Truncated));
    }
}
