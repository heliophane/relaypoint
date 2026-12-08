use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::num::NonZeroU32;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use pbkdf2::pbkdf2_hmac;
use rand::rngs::OsRng;
use rand::RngCore;
use relaypoint_core::{
    BufferHistoryPage, BufferHistoryQuery, DispatchResult, EngineCommand, EngineEvent,
    EngineSnapshot, RawIrcEntry, ServerInspectorSnapshot,
};
use relaypoint_storage::{HistoryQuery, HistorySearchHit};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

pub const PROTOCOL_VERSION: u32 = 1;
const PBKDF2_ITERS: u32 = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonInfo {
    pub version: String,
    pub protocol_version: u32,
    pub connected_clients: u32,
    pub server_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RemoteQuery {
    Snapshot {
        messages_per_buffer: usize,
    },
    ServerInspector {
        server_id: String,
    },
    RawLog {
        server_id: String,
        limit: usize,
    },
    SearchHistory {
        query: HistoryQuery,
    },
    BufferHistory {
        query: BufferHistoryQuery,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[allow(clippy::large_enum_variant)]
pub enum RemoteQueryResult {
    Snapshot {
        snapshot: EngineSnapshot,
    },
    ServerInspector {
        inspector: Option<ServerInspectorSnapshot>,
    },
    RawLog {
        entries: Vec<RawIrcEntry>,
    },
    SearchHistory {
        hits: Vec<HistorySearchHit>,
    },
    BufferHistory {
        page: BufferHistoryPage,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[allow(clippy::large_enum_variant)]
pub enum ClientFrame {
    Hello {
        protocol_version: u32,
        client_name: String,
        #[serde(default)]
        resume_session_id: Option<String>,
        #[serde(default)]
        resume_seq: Option<u64>,
        #[serde(default)]
        subscribe_raw_log: bool,
        #[serde(default)]
        snapshot_messages_per_buffer: Option<usize>,
    },
    Command {
        req_id: u64,
        command: EngineCommand,
    },
    Query {
        req_id: u64,
        query: RemoteQuery,
    },
    SetActiveBuffer {
        server_id: Option<String>,
        buffer_name: Option<String>,
    },
    SetRawLogSubscription {
        enabled: bool,
    },
    Ping {
        ts_ms: i64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[allow(clippy::large_enum_variant)]
pub enum ServerFrame {
    HelloOk {
        protocol_version: u32,
        session_id: String,
        current_seq: u64,
        resumed: bool,
        snapshot: Option<EngineSnapshot>,
        daemon_info: DaemonInfo,
    },
    HelloErr {
        code: String,
        message: String,
    },
    Event {
        seq: u64,
        event: EngineEvent,
    },
    CommandResult {
        req_id: u64,
        result: DispatchResult,
    },
    QueryResult {
        req_id: u64,
        result: RemoteQueryResult,
    },
    Pong {
        ts_ms: i64,
        server_time_ms: i64,
        connected_clients: u32,
    },
}

/// Generates a cryptographically random bearer token (`rp_<43 base64url chars>`).
pub fn generate_auth_token() -> String {
    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    format!("rp_{}", URL_SAFE_NO_PAD.encode(raw))
}

/// Hashes a bearer token using salted PBKDF2-HMAC-SHA256.
pub fn hash_auth_token(token: &str) -> String {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let mut dk = [0u8; 32];
    pbkdf2_hmac::<Sha256>(
        token.as_bytes(),
        &salt,
        PBKDF2_ITERS,
        &mut dk,
    );
    format!(
        "pbkdf2-sha256${PBKDF2_ITERS}${}${}",
        hex::encode(salt),
        hex::encode(dk)
    )
}

/// Verifies a bearer token in constant time against a stored `pbkdf2-sha256$...` hash.
pub fn verify_auth_token(token: &str, stored_hash: &str) -> bool {
    let mut parts = stored_hash.split('$');
    let Some(algo) = parts.next() else {
        return false;
    };
    let Some(iters_str) = parts.next() else {
        return false;
    };
    let Some(salt_hex) = parts.next() else {
        return false;
    };
    let Some(dk_hex) = parts.next() else {
        return false;
    };
    if parts.next().is_some() || algo != "pbkdf2-sha256" {
        return false;
    }
    let Ok(iters) = iters_str.parse::<u32>().and_then(|v| NonZeroU32::try_from(v).map_err(|_| unreachable!())) else {
        return false;
    };
    let Ok(salt) = hex::decode(salt_hex) else {
        return false;
    };
    let Ok(expected) = hex::decode(dk_hex) else {
        return false;
    };
    if expected.is_empty() {
        return false;
    }
    let mut actual = vec![0u8; expected.len()];
    pbkdf2_hmac::<Sha256>(token.as_bytes(), &salt, iters.get(), &mut actual);
    let mut diff = 0u8;
    for (a, b) in actual.iter().zip(expected.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Returns true if `host` is a loopback address, a Tailscale CGNAT/ULA IP, or a `*.ts.net` hostname.
pub fn is_tailscale_or_loopback_host(host: &str) -> bool {
    let trimmed = host.trim().trim_start_matches('[').trim_end_matches(']');
    if trimmed.eq_ignore_ascii_case("localhost")
        || trimmed.to_ascii_lowercase().ends_with(".ts.net")
    {
        return true;
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => is_loopback_v4(v4) || is_tailscale_v4(v4),
            IpAddr::V6(v6) => v6.is_loopback() || is_tailscale_v6(v6),
        };
    }
    false
}

fn is_loopback_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback()
}

fn is_tailscale_v4(ip: Ipv4Addr) -> bool {
    // 100.64.0.0/10 -> octets[0] == 100 && (octets[1] & 0b1100_0000) == 64 (64..=127)
    let o = ip.octets();
    o[0] == 100 && (64..=127).contains(&o[1])
}

fn is_tailscale_v6(ip: Ipv6Addr) -> bool {
    // fd7a:115c:a1e0::/48
    let s = ip.segments();
    s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0
}
