//! Discord's `compress=zlib-stream` transport: one continuous zlib stream
//! where each gateway payload is followed by a sync flush ending in the
//! 4-byte footer `00 00 ff ff` (ZLIB_SUFFIX).

use flate2::{Decompress, FlushDecompress, Status};

/// The suffix Discord appends after each flushed payload in the zlib stream.
pub const ZLIB_SUFFIX: [u8; 4] = [0x00, 0x00, 0xff, 0xff];

pub fn has_zlib_suffix(chunk: &[u8]) -> bool {
    chunk.len() >= 4 && chunk[chunk.len() - 4..] == ZLIB_SUFFIX
}

/// Incremental decoder for a shared zlib-stream connection.
pub struct ZlibStreamDecoder {
    decompress: Decompress,
}

impl Default for ZlibStreamDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl ZlibStreamDecoder {
    /// Create a decoder for a zlib (RFC 1950) stream.
    pub fn new() -> Self {
        ZlibStreamDecoder { decompress: Decompress::new(true) }
    }

    /// Feed one raw WebSocket frame; returns the decompressed bytes produced
    /// by this chunk (empty if the frame only completed a partial block).
    pub fn decode_chunk(&mut self, input: &[u8]) -> Result<Vec<u8>, flate2::DecompressError> {
        let mut out: Vec<u8> = Vec::with_capacity(input.len().saturating_mul(4).max(4096));
        let mut remaining = input;
        loop {
            if out.len() == out.capacity() {
                let grow = out.capacity().max(16 * 1024);
                out.reserve(grow);
            }
            let in_before = self.decompress.total_in();
            let out_before = self.decompress.total_out();
            let status = self.decompress.decompress_vec(remaining, &mut out, FlushDecompress::Sync)?;
            let consumed = (self.decompress.total_in() - in_before) as usize;
            let produced = self.decompress.total_out() - out_before;
            remaining = &remaining[consumed..];
            if status == Status::StreamEnd {
                break;
            }
            if remaining.is_empty() && produced == 0 {
                break;
            }
        }
        Ok(out)
    }

    /// Convenience: decode a frame and return its message only if the frame
    /// ends with the ZLIB_SUFFIX footer (i.e. a complete gateway payload).
    pub fn decode_message(&mut self, chunk: &[u8]) -> Result<Option<Vec<u8>>, flate2::DecompressError> {
        let out = self.decode_chunk(chunk)?;
        if has_zlib_suffix(chunk) {
            Ok(Some(out))
        } else {
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn decodes_two_flushed_messages_from_one_stream() {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        let mut chunks: Vec<Vec<u8>> = Vec::new();
        let mut sent = 0usize;

        for msg in [r#"{"op":10,"d":{"heartbeat_interval":41250}}"#, r#"{"op":0,"t":"READY","s":1,"d":{"v":6}}"#] {
            enc.write_all(msg.as_bytes()).unwrap();
            enc.flush().unwrap();
            let inner = enc.get_mut();
            let chunk = inner[sent..].to_vec();
            assert!(has_zlib_suffix(&chunk), "sync flush must end with 00 00 ff ff, got {:02x?}", chunk);
            sent = inner.len();
            chunks.push(chunk);
        }

        let mut dec = ZlibStreamDecoder::new();
        let first = dec.decode_message(&chunks[0]).unwrap().unwrap();
        assert_eq!(first, br#"{"op":10,"d":{"heartbeat_interval":41250}}"#);
        let second = dec.decode_message(&chunks[1]).unwrap().unwrap();
        assert_eq!(second, br#"{"op":0,"t":"READY","s":1,"d":{"v":6}}"#);
    }

    #[test]
    fn detects_suffix() {
        assert!(has_zlib_suffix(&[1, 2, 0, 0, 0xff, 0xff]));
        assert!(!has_zlib_suffix(&[0, 0, 0xff]));
        assert!(!has_zlib_suffix(&[0, 0, 0xff, 0xfe]));
    }
}
