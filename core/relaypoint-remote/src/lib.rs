//! Remote protocol, server, and client transport for Relaypoint daemon sessions.

pub mod client;
pub mod protocol;
pub mod server;
pub mod tls;

pub use client::{check_remote_health, test_remote_connection, RemoteEngineClient};
pub use protocol::{
    generate_auth_token, hash_auth_token, is_tailscale_or_loopback_host, verify_auth_token,
    ClientFrame, DaemonInfo, RemoteQuery, RemoteQueryResult, ServerFrame, PROTOCOL_VERSION,
};
pub use server::{spawn_remote_server, RemoteServerConfig, RemoteServerHandle};
pub use tls::{build_server_tls_acceptor, generate_self_signed_cert, normalize_remote_ws_url};
