//! Rust client for the 2017 Discord protocol: blocking REST v6 client
//! (`ureq`) and async gateway v6 client (`tokio-tungstenite`) with
//! json/etf payloads and zlib-stream decompression.

pub mod error;
pub mod gateway;
pub mod rest;
mod rest_ext;
pub mod session;

pub use error::ClientError;
pub use gateway::{GatewayClient, GatewayEncoding, GatewayOptions};
pub use rest::RestClient;
pub use session::{GatewaySession, Presence, SessionConfig};
