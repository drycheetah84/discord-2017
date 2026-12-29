//! Async gateway v6 client (json or etf, optional zlib-stream).

use crate::error::ClientError;
use ds_core::etf;
use ds_core::gateway::{self, GatewayPayload};
use ds_core::zlib_stream::{has_zlib_suffix, ZlibStreamDecoder};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayEncoding {
    Json,
    Etf,
}

#[derive(Debug, Clone, Copy)]
pub struct GatewayOptions {
    pub encoding: GatewayEncoding,
    pub compress: bool,
}

impl Default for GatewayOptions {
    fn default() -> Self {
        GatewayOptions { encoding: GatewayEncoding::Json, compress: false }
    }
}

pub struct GatewayClient {
    stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
    encoding: GatewayEncoding,
    compress: bool,
    zlib: Option<ZlibStreamDecoder>,
}

impl GatewayClient {
    /// Connect to `<gateway_base>/?encoding=..&v=6[&compress=zlib-stream]`.
    pub async fn connect(gateway_base: &str, opts: GatewayOptions) -> Result<Self, ClientError> {
        let enc = match opts.encoding {
            GatewayEncoding::Json => "json",
            GatewayEncoding::Etf => "etf",
        };
        let url = gateway::gateway_url(gateway_base, enc, opts.compress);
        let (stream, _resp) = connect_async(url.as_str()).await.map_err(|e| ClientError::Transport(e.to_string()))?;
        Ok(GatewayClient {
            stream,
            encoding: opts.encoding,
            compress: opts.compress,
            zlib: if opts.compress { Some(ZlibStreamDecoder::new()) } else { None },
        })
    }

    pub fn encoding(&self) -> GatewayEncoding {
        self.encoding
    }

    pub fn compressed(&self) -> bool {
        self.compress
    }

    /// Serialize and send a gateway payload using the negotiated encoding.
    pub async fn send(&mut self, payload: &GatewayPayload) -> Result<(), ClientError> {
        let msg = match self.encoding {
            GatewayEncoding::Json => Message::Text(payload.to_json_string().into()),
            GatewayEncoding::Etf => {
                let value = serde_json::to_value(payload)?;
                Message::Binary(etf::encode(&value)?.into())
            }
        };
        self.stream.send(msg).await.map_err(|e| ClientError::Transport(e.to_string()))
    }

    /// Receive the next gateway payload (control frames are handled internally).
    pub async fn recv(&mut self) -> Result<GatewayPayload, ClientError> {
        loop {
            let msg = self
                .stream
                .next()
                .await
                .ok_or_else(|| ClientError::Protocol("gateway stream ended".into()))?
                .map_err(|e| ClientError::Transport(e.to_string()))?;
            match msg {
                Message::Text(text) => {
                    return serde_json::from_str::<GatewayPayload>(text.as_str()).map_err(ClientError::Json);
                }
                Message::Binary(bytes) => {
                    if let Some(dec) = self.zlib.as_mut() {
                        if !has_zlib_suffix(&bytes) {
                            let _ = dec.decode_chunk(&bytes).map_err(|e| ClientError::Decompress(e.to_string()))?;
                            continue;
                        }
                        let out = dec.decode_message(&bytes).map_err(|e| ClientError::Decompress(e.to_string()))?.unwrap_or_default();
                        return match self.encoding {
                            GatewayEncoding::Json => serde_json::from_slice::<GatewayPayload>(&out).map_err(ClientError::Json),
                            GatewayEncoding::Etf => {
                                let value = etf::decode(&out)?;
                                serde_json::from_value::<GatewayPayload>(value).map_err(ClientError::Json)
                            }
                        };
                    }
                    if self.encoding == GatewayEncoding::Etf {
                        let value = etf::decode(&bytes)?;
                        return serde_json::from_value::<GatewayPayload>(value).map_err(ClientError::Json);
                    }
                    return serde_json::from_slice::<GatewayPayload>(&bytes).map_err(ClientError::Json);
                }
                Message::Close(frame) => {
                    let (code, reason) = match frame {
                        Some(f) => (Some(u16::from(f.code)), f.reason.to_string()),
                        None => (None, String::new()),
                    };
                    return Err(ClientError::Closed { code, reason });
                }
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            }
        }
    }

    pub async fn close(&mut self) -> Result<(), ClientError> {
        self.stream.close(None).await.map_err(|e| ClientError::Transport(e.to_string()))
    }
}
