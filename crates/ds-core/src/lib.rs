//! Core types and wire codecs for the 2017 Discord protocol (API v6 / Gateway v6).
//!
//! Pure, synchronous, dependency-light; shared by the Rust client crates
//! (`ds-client`, `ds-ui`, `ds-app`).

pub mod etf;
pub mod gateway;
pub mod ids;
pub mod model;
pub mod permissions;
pub mod rest;
pub mod zlib_stream;
