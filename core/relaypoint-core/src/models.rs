use std::collections::BTreeMap;

use relaypoint_irc::{ActiveBatchSummary, AuthMethod, CapPhase, SaslMechanism, StandardReplyLevel};
use relaypoint_storage::{
    sasl_secret_account, server_pass_secret_account, StoredServerConfig,
};
use serde::{Deserialize, Serialize};

/// Optional remote daemon connection settings passed inside `EngineConfig`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteConfig {
    pub url: String,
    #[serde(default)]
    pub auth_token: String,
    #[serde(default = "default_true")]
    pub verify_tls: bool,
    #[serde(default)]
    pub cert_fingerprint_sha256: Option<String>,
    #[serde(default)]
    pub allow_insecure_ws: bool,
    #[serde(default)]
    pub client_name: Option<String>,
}

fn default_true() -> bool {
    true
}

/// Engine startup configuration passed as JSON to `rp_engine_create`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineConfig {
    pub db_path: String,
    #[serde(default = "default_nick_fallback")]
    pub default_nick: String,
    #[serde(default)]
    pub skip_default_seed: bool,
    #[serde(default)]
    pub disable_os_vault: bool,
    #[serde(default)]
    pub remote: Option<RemoteConfig>,
}

fn default_nick_fallback() -> String {
    "relayuser".to_string()
}

/// Persistent server configuration exposed to platform UIs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub verify_tls: bool,
    pub cert_fingerprint_sha256: Option<String>,
    pub client_cert_path: Option<String>,
    pub client_key_path: Option<String>,
    pub nick: String,
    pub alt_nick: String,
    pub username: String,
    pub realname: String,
    #[serde(default)]
    pub auth_method: AuthMethod,
    pub sasl_mechanism: SaslMechanism,
    pub sasl_username: String,
    #[serde(default)]
    pub sasl_password: String,
    #[serde(default)]
    pub clear_sasl_password: bool,
    #[serde(default)]
    pub has_sasl_password: bool,
    #[serde(default)]
    pub server_password: String,
    #[serde(default)]
    pub clear_server_password: bool,
    #[serde(default)]
    pub has_server_password: bool,
    #[serde(default = "default_nickserv_service")]
    pub nickserv_service: String,
    pub auto_connect: bool,
    pub auto_join: Vec<String>,
    pub is_mock: bool,
}

fn default_nickserv_service() -> String {
    "NickServ".to_string()
}

impl ServerConfig {
    /// Returns a redacted copy safe for serialization in snapshots and UI events.
    pub fn redacted(&self) -> Self {
        let mut copy = self.clone();
        copy.sasl_password.clear();
        copy.server_password.clear();
        copy.clear_sasl_password = false;
        copy.clear_server_password = false;
        copy
    }
}

impl From<StoredServerConfig> for ServerConfig {
    fn from(s: StoredServerConfig) -> Self {
        let has_sasl = s.sasl_password_ref.is_some() || !s.sasl_password.is_empty();
        let has_pass = s.server_password_ref.is_some();
        Self {
            id: s.id,
            name: s.name,
            host: s.host,
            port: s.port,
            use_tls: s.use_tls,
            verify_tls: s.verify_tls,
            cert_fingerprint_sha256: s.cert_fingerprint_sha256,
            client_cert_path: s.client_cert_path,
            client_key_path: s.client_key_path,
            nick: s.nick,
            alt_nick: s.alt_nick,
            username: s.username,
            realname: s.realname,
            auth_method: s.auth_method,
            sasl_mechanism: s.sasl_mechanism,
            sasl_username: s.sasl_username,
            sasl_password: String::new(),
            clear_sasl_password: false,
            has_sasl_password: has_sasl,
            server_password: String::new(),
            clear_server_password: false,
            has_server_password: has_pass,
            nickserv_service: s.nickserv_service,
            auto_connect: s.auto_connect,
            auto_join: s.auto_join,
            is_mock: s.is_mock,
        }
    }
}

impl From<&ServerConfig> for StoredServerConfig {
    fn from(s: &ServerConfig) -> Self {
        Self {
            id: s.id.clone(),
            name: s.name.clone(),
            host: s.host.clone(),
            port: s.port,
            use_tls: s.use_tls,
            verify_tls: s.verify_tls,
            cert_fingerprint_sha256: s.cert_fingerprint_sha256.clone(),
            client_cert_path: s.client_cert_path.clone(),
            client_key_path: s.client_key_path.clone(),
            nick: s.nick.clone(),
            alt_nick: s.alt_nick.clone(),
            username: s.username.clone(),
            realname: s.realname.clone(),
            auth_method: s.auth_method,
            sasl_mechanism: s.sasl_mechanism,
            sasl_username: s.sasl_username.clone(),
            sasl_password: String::new(),
            sasl_password_ref: s
                .has_sasl_password
                .then(|| sasl_secret_account(&s.id)),
            server_password_ref: s
                .has_server_password
                .then(|| server_pass_secret_account(&s.id)),
            nickserv_service: if s.nickserv_service.trim().is_empty() {
                default_nickserv_service()
            } else {
                s.nickserv_service.trim().to_string()
            },
            auto_connect: s.auto_connect,
            auto_join: s.auto_join.clone(),
            is_mock: s.is_mock,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionPhase {
    Disconnected,
    Connecting,
    Registering,
    Connected,
    Reconnecting,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BufferKind {
    ServerConsole,
    Channel,
    DirectMessage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MessageKind {
    Privmsg,
    Action,
    Notice,
    System,
    Join,
    Part,
    Quit,
    Nick,
    Topic,
    Mode,
    StandardReply,
}

impl MessageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Privmsg => "privmsg",
            Self::Action => "action",
            Self::Notice => "notice",
            Self::System => "system",
            Self::Join => "join",
            Self::Part => "part",
            Self::Quit => "quit",
            Self::Nick => "nick",
            Self::Topic => "topic",
            Self::Mode => "mode",
            Self::StandardReply => "standardReply",
        }
    }

    pub fn from_storage(s: &str) -> Self {
        match s {
            "privmsg" => Self::Privmsg,
            "action" => Self::Action,
            "notice" => Self::Notice,
            "join" => Self::Join,
            "part" => Self::Part,
            "quit" => Self::Quit,
            "nick" => Self::Nick,
            "topic" => Self::Topic,
            "mode" => Self::Mode,
            "standardReply" => Self::StandardReply,
            _ => Self::System,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberInfo {
    pub nick: String,
    pub prefixes: String,
    pub user: Option<String>,
    pub host: Option<String>,
    pub account: Option<String>,
    pub realname: Option<String>,
    pub is_away: bool,
    pub away_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactionSummary {
    pub emoji: String,
    pub nicks: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub server_id: String,
    pub buffer_name: String,
    pub msgid: Option<String>,
    pub reply_to_msgid: Option<String>,
    pub reply_preview_nick: Option<String>,
    pub reply_preview_text: Option<String>,
    pub timestamp_ms: i64,
    pub kind: MessageKind,
    pub sender_nick: String,
    pub sender_prefixes: String,
    pub sender_account: Option<String>,
    pub content: String,
    pub tags: BTreeMap<String, Option<String>>,
    pub is_highlight: bool,
    pub is_self: bool,
    pub redacted: bool,
    pub redacted_reason: Option<String>,
    pub reactions: Vec<ReactionSummary>,
    pub standard_reply_level: Option<StandardReplyLevel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferSnapshot {
    pub server_id: String,
    pub name: String,
    pub kind: BufferKind,
    pub topic: Option<String>,
    pub topic_set_by: Option<String>,
    pub unread_count: u32,
    pub mention_count: u32,
    pub members: Vec<MemberInfo>,
    pub messages: Vec<ChatMessage>,
    pub joined: bool,
    #[serde(default)]
    pub channel_modes: String,
    #[serde(default)]
    pub has_more_history: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferHistoryQuery {
    pub server_id: String,
    pub buffer_name: String,
    #[serde(default)]
    pub before_ts_ms: Option<i64>,
    #[serde(default)]
    pub before_id: Option<String>,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferHistoryPage {
    pub server_id: String,
    pub buffer_name: String,
    pub messages: Vec<ChatMessage>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RemoteConnectionState {
    Disconnected,
    Connecting,
    Authenticating,
    Connected,
    Reconnecting,
    AuthFailed,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatusSnapshot {
    pub state: RemoteConnectionState,
    pub url: String,
    pub rtt_ms: Option<u64>,
    pub daemon_version: Option<String>,
    pub connected_clients: Option<u32>,
    pub last_error: Option<String>,
    pub tls_verified: Option<bool>,
    pub observed_fingerprint: Option<String>,
    pub last_sync_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTestResult {
    pub ok: bool,
    pub error: Option<String>,
    pub daemon_version: Option<String>,
    pub rtt_ms: Option<u64>,
    pub tls_verified: Option<bool>,
    pub observed_fingerprint: Option<String>,
    pub server_count: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RawDirection {
    Incoming,
    Outgoing,
    Synthetic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawIrcEntry {
    pub seq: u64,
    pub server_id: String,
    pub timestamp_ms: i64,
    pub direction: RawDirection,
    pub raw_line: String,
    pub command: String,
    pub tags: BTreeMap<String, Option<String>>,
    pub is_cap: bool,
    pub is_sasl: bool,
    pub is_batch: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TlsInspectorInfo {
    pub enabled: bool,
    pub verified: bool,
    pub pinned_fingerprint: Option<String>,
    pub observed_fingerprint: Option<String>,
    pub fingerprint_matched: Option<bool>,
    pub client_cert_loaded: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatencyStats {
    pub last_rtt_ms: Option<u64>,
    pub avg_rtt_ms: Option<u64>,
    pub min_rtt_ms: Option<u64>,
    pub max_rtt_ms: Option<u64>,
    pub pings_sent: u64,
    pub pongs_received: u64,
    pub last_pong_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconnectInfo {
    pub auto_reconnect: bool,
    pub attempt: u32,
    pub next_retry_at_ms: Option<i64>,
    pub last_error: Option<String>,
    pub connected_since_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInspectorSnapshot {
    pub server_id: String,
    pub server_name: String,
    pub phase: ConnectionPhase,
    pub transport: String,
    pub current_nick: String,
    pub remote_address: String,
    pub tls: TlsInspectorInfo,
    pub cap_phase: CapPhase,
    pub caps_available: BTreeMap<String, Option<String>>,
    pub caps_enabled: Vec<String>,
    pub caps_rejected: Vec<String>,
    pub isupport: BTreeMap<String, Option<String>>,
    pub network_name: Option<String>,
    pub casemapping: String,
    pub chantypes: String,
    pub prefix_map: String,
    pub active_batches: Vec<ActiveBatchSummary>,
    pub completed_batches: u64,
    pub pending_labels: usize,
    pub latency: LatencyStats,
    pub reconnect: ReconnectInfo,
    pub rx_lines: u64,
    pub tx_lines: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub msgs_per_sec: f64,
    pub auth_status: String,
    pub authenticated_account: Option<String>,
    pub secret_backend: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSnapshot {
    pub config: ServerConfig,
    pub phase: ConnectionPhase,
    pub current_nick: String,
    pub is_away: bool,
    pub buffers: Vec<BufferSnapshot>,
    pub inspector: ServerInspectorSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSnapshot {
    pub servers: Vec<ServerSnapshot>,
    pub version: String,
    #[serde(default)]
    pub preferences_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MockAction {
    BurstMessages { buffer: String, count: u32 },
    EmitIrcv3Showcase { buffer: String },
    EmitMention { buffer: String },
    EmitDirectMessage { from_nick: String, text: String },
    SimulateDisconnect,
    InjectRawServerLine { raw_line: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum EngineCommand {
    AddServer {
        config: ServerConfig,
    },
    UpdateServer {
        config: ServerConfig,
    },
    RemoveServer {
        server_id: String,
    },
    ConnectServer {
        server_id: String,
    },
    DisconnectServer {
        server_id: String,
        reason: Option<String>,
    },
    SendUserInput {
        server_id: String,
        buffer_name: String,
        input: String,
    },
    SendRawLine {
        server_id: String,
        raw_line: String,
    },
    SendReply {
        server_id: String,
        buffer_name: String,
        reply_to_msgid: String,
        text: String,
    },
    SendReaction {
        server_id: String,
        buffer_name: String,
        target_msgid: String,
        emoji: String,
    },
    SendRedact {
        server_id: String,
        buffer_name: String,
        target_msgid: String,
        reason: Option<String>,
    },
    MarkBufferRead {
        server_id: String,
        buffer_name: String,
    },
    JoinChannel {
        server_id: String,
        channel: String,
        key: Option<String>,
    },
    PartBuffer {
        server_id: String,
        buffer_name: String,
        reason: Option<String>,
    },
    OpenDirectMessage {
        server_id: String,
        nick: String,
    },
    TriggerMockAction {
        server_id: String,
        action: MockAction,
    },
    ClearRawLog {
        server_id: String,
    },
    SavePreferences {
        preferences_json: String,
    },
    SetHighlightKeywords {
        keywords: Vec<String>,
    },
    ReconnectRemote,
    SetRawLogSubscription {
        enabled: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[allow(clippy::large_enum_variant)]
pub enum EngineEvent {
    ServerPhaseChanged {
        server_id: String,
        phase: ConnectionPhase,
        current_nick: String,
        is_away: bool,
        error: Option<String>,
    },
    BufferUpdated {
        server_id: String,
        buffer: BufferSnapshot,
    },
    BufferRemoved {
        server_id: String,
        buffer_name: String,
    },
    MessageReceived {
        server_id: String,
        buffer_name: String,
        message: ChatMessage,
    },
    MessageRedacted {
        server_id: String,
        buffer_name: String,
        msgid: String,
        reason: Option<String>,
    },
    ReactionAdded {
        server_id: String,
        buffer_name: String,
        target_msgid: String,
        sender_nick: String,
        emoji: String,
    },
    MembersUpdated {
        server_id: String,
        buffer_name: String,
        members: Vec<MemberInfo>,
    },
    UnreadUpdated {
        server_id: String,
        buffer_name: String,
        unread_count: u32,
        mention_count: u32,
    },
    RawLine {
        entry: RawIrcEntry,
    },
    InspectorUpdated {
        inspector: ServerInspectorSnapshot,
    },
    NotificationTriggered {
        server_id: String,
        server_name: String,
        buffer_name: String,
        sender_nick: String,
        preview: String,
        is_direct_message: bool,
    },
    ServerAdded {
        server: ServerSnapshot,
    },
    ServerUpdated {
        server: ServerSnapshot,
    },
    ServerRemoved {
        server_id: String,
    },
    ErrorBanner {
        server_id: Option<String>,
        message: String,
    },
    SessionHydrated {
        snapshot: EngineSnapshot,
    },
    RemoteStatusChanged {
        status: RemoteStatusSnapshot,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatchResult {
    pub ok: bool,
    pub error: Option<String>,
    pub server_id: Option<String>,
}
