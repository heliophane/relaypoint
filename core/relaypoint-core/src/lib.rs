//! Core multi-server IRC/IRCv3 engine, TLS certificate & fingerprint verification,
//! built-in loopback test server, and event stream for native platform UIs.

pub mod connection;
pub mod engine;
pub mod mock_server;
pub mod models;
pub mod tls;

pub use engine::{RelaypointEngine, WakeCallbackFn};
pub use models::*;
pub use tls::{
    build_custom_tls_connector, build_tls_connector, normalize_fingerprint,
    sha256_fingerprint_colon, FingerprintAwareVerifier,
};
