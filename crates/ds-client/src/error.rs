use std::fmt;

#[derive(Debug)]
pub enum ClientError {
    Http { status: u16, body: String },
    Transport(String),
    Json(serde_json::Error),
    Etf(ds_core::etf::EtfError),
    Decompress(String),
    Protocol(String),
    Closed { code: Option<u16>, reason: String },
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClientError::Http { status, body } => write!(f, "http {status}: {body}"),
            ClientError::Transport(e) => write!(f, "transport error: {e}"),
            ClientError::Json(e) => write!(f, "json error: {e}"),
            ClientError::Etf(e) => write!(f, "etf error: {e}"),
            ClientError::Decompress(e) => write!(f, "zlib-stream error: {e}"),
            ClientError::Protocol(e) => write!(f, "protocol error: {e}"),
            ClientError::Closed { code, reason } => write!(f, "gateway closed ({code:?}): {reason}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<serde_json::Error> for ClientError {
    fn from(e: serde_json::Error) -> Self {
        ClientError::Json(e)
    }
}

impl From<ds_core::etf::EtfError> for ClientError {
    fn from(e: ds_core::etf::EtfError) -> Self {
        ClientError::Etf(e)
    }
}
