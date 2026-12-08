use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use relaypoint_irc::{
    format_ctcp_action, parse_ctcp, parse_user_input, strip_formatting, BatchOutcome,
    BatchTracker, CapAction, CapPhase, CapState, IrcMessage, IsupportState, LabelTracker,
    SaslCredentials, SaslSession, SaslStep, StandardReply, UserCommand,
};
use relaypoint_storage::StoredMessage;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

use crate::mock_server::spawn_mock_irc_server;
use crate::models::{
    BufferKind, BufferSnapshot, ChatMessage, ConnectionPhase, EngineEvent, LatencyStats,
    MemberInfo, MessageKind, MockAction, RawDirection, RawIrcEntry, ReactionSummary,
    ReconnectInfo, ServerConfig, ServerInspectorSnapshot, ServerSnapshot, TlsInspectorInfo,
};
use crate::tls::build_tls_connector;

pub const STATUS_BUFFER: &str = "*status";
const MAX_MESSAGES_PER_BUFFER: usize = 2000;
const MAX_RAW_LOG_ENTRIES: usize = 4000;

/// Control signals sent from `RelaypointEngine` into an active server connection task.
#[derive(Debug)]
pub enum ConnectionControl {
    SendMessage(IrcMessage),
    SendRawLine(String),
    UserInput {
        buffer_name: String,
        input: String,
    },
    SetAutoAway(Option<String>),
    Disconnect(Option<String>),
}

/// Sink for persistence writes executed off the socket hot path.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum DbWriteOp {
    Message(StoredMessage),
    Redact {
        server_id: String,
        msgid: String,
        reason: Option<String>,
    },
    Reaction {
        server_id: String,
        target_msgid: String,
        sender_nick: String,
        emoji: String,
        timestamp_ms: i64,
    },
    MarkRead {
        server_id: String,
        buffer_name: String,
        last_read_ts: i64,
    },
    EnsureUnreadBaseline {
        server_id: String,
        buffer_name: String,
    },
    Flush(std::sync::mpsc::SyncSender<()>),
}

/// Shared runtime callbacks provided by `engine.rs` to connection tasks.
#[derive(Debug, Clone, Default)]
pub struct ResolvedSecrets {
    pub sasl_password: Option<String>,
    pub server_password: Option<String>,
    pub backend_name: String,
}

pub trait EngineSink: Send + Sync + 'static {
    fn emit(&self, event: EngineEvent);
    fn write_db(&self, op: DbWriteOp);
    fn lookup_reply_preview(&self, server_id: &str, msgid: &str) -> Option<(String, String)>;
    fn resolve_secrets(&self, config: &ServerConfig) -> ResolvedSecrets;
    fn highlight_keywords(&self) -> Vec<String>;
}

/// In-memory buffer state for `*status`, channels, or DMs.
#[derive(Debug, Clone)]
pub struct BufferState {
    pub server_id: String,
    pub name: String,
    pub kind: BufferKind,
    pub topic: Option<String>,
    pub topic_set_by: Option<String>,
    pub unread_count: u32,
    pub mention_count: u32,
    pub members: BTreeMap<String, MemberInfo>,
    pub messages: VecDeque<ChatMessage>,
    pub joined: bool,
    pub active_buffer: bool,
    pub channel_modes: BTreeSet<char>,
    pub has_more_history: bool,
}

impl BufferState {
    pub fn new(server_id: &str, name: &str, kind: BufferKind) -> Self {
        Self {
            server_id: server_id.to_string(),
            name: name.to_string(),
            kind,
            topic: None,
            topic_set_by: None,
            unread_count: 0,
            mention_count: 0,
            members: BTreeMap::new(),
            messages: VecDeque::new(),
            joined: kind == BufferKind::ServerConsole || kind == BufferKind::DirectMessage,
            active_buffer: false,
            channel_modes: BTreeSet::new(),
            has_more_history: false,
        }
    }

    pub fn push_message(&mut self, msg: ChatMessage) {
        if self.messages.len() >= MAX_MESSAGES_PER_BUFFER {
            self.messages.pop_front();
            self.has_more_history = true;
        }
        self.messages.push_back(msg);
    }

    pub fn sorted_members(&self, isupport: &IsupportState) -> Vec<MemberInfo> {
        let mut list: Vec<MemberInfo> = self.members.values().cloned().collect();
        list.sort_by(|a, b| {
            let rank_a = a
                .prefixes
                .chars()
                .next()
                .and_then(|c| isupport.prefix_rank(c))
                .unwrap_or(usize::MAX);
            let rank_b = b
                .prefixes
                .chars()
                .next()
                .and_then(|c| isupport.prefix_rank(c))
                .unwrap_or(usize::MAX);
            rank_a
                .cmp(&rank_b)
                .then_with(|| a.nick.to_ascii_lowercase().cmp(&b.nick.to_ascii_lowercase()))
        });
        list
    }

    pub fn to_snapshot(&self, isupport: &IsupportState) -> BufferSnapshot {
        self.to_snapshot_bounded(isupport, usize::MAX)
    }

    pub fn to_snapshot_bounded(
        &self,
        isupport: &IsupportState,
        max_messages: usize,
    ) -> BufferSnapshot {
        let total = self.messages.len();
        let skip = total.saturating_sub(max_messages);
        BufferSnapshot {
            server_id: self.server_id.clone(),
            name: self.name.clone(),
            kind: self.kind,
            topic: self.topic.clone(),
            topic_set_by: self.topic_set_by.clone(),
            unread_count: self.unread_count,
            mention_count: self.mention_count,
            members: self.sorted_members(isupport),
            messages: self.messages.iter().skip(skip).cloned().collect(),
            joined: self.joined,
            channel_modes: if self.channel_modes.is_empty() {
                String::new()
            } else {
                format!("+{}", self.channel_modes.iter().collect::<String>())
            },
            has_more_history: self.has_more_history || skip > 0,
        }
    }
}

/// Complete mutable runtime state for a single configured IRC server.
pub struct ServerRuntime {
    pub config: ServerConfig,
    pub phase: ConnectionPhase,
    pub current_nick: String,
    pub is_away: bool,
    pub auto_away_active: bool,
    pub buffers: BTreeMap<String, BufferState>,
    pub raw_log: VecDeque<RawIrcEntry>,
    pub cap: CapState,
    pub isupport: IsupportState,
    pub batches: BatchTracker,
    pub labels: LabelTracker,
    pub latency: LatencyStats,
    pub reconnect: ReconnectInfo,
    pub tls: Arc<Mutex<TlsInspectorInfo>>,
    pub auth_status: String,
    pub authenticated_account: Option<String>,
    pub secret_backend: String,
    pub sasl_succeeded: bool,
    pub nickserv_sent: bool,
    pub rx_lines: u64,
    pub tx_lines: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub recent_msg_timestamps: VecDeque<i64>,
    pub pending_pings: HashMap<String, i64>,
    pub msgid_lookup: HashMap<String, (String, String)>,
    pub conn_tx: Option<mpsc::UnboundedSender<ConnectionControl>>,
    pub mock_tx: Option<mpsc::UnboundedSender<MockAction>>,
    pub user_disconnected: bool,
    pub connection_gen: u64,
    pub next_seq: u64,
}

impl ServerRuntime {
    pub fn new(config: ServerConfig, secret_backend: String) -> Self {
        let mut buffers = BTreeMap::new();
        buffers.insert(
            STATUS_BUFFER.to_string(),
            BufferState::new(&config.id, STATUS_BUFFER, BufferKind::ServerConsole),
        );
        let current_nick = config.nick.clone();
        let initial_auth_status = if config.auth_method == relaypoint_irc::AuthMethod::None {
            "Disabled".to_string()
        } else if config.has_sasl_password
            || config
                .client_cert_path
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
        {
            "Configured (not connected)".to_string()
        } else {
            "Not configured".to_string()
        };
        Self {
            tls: Arc::new(Mutex::new(TlsInspectorInfo {
                enabled: config.use_tls && !config.is_mock,
                verified: false,
                pinned_fingerprint: config.cert_fingerprint_sha256.clone(),
                observed_fingerprint: None,
                fingerprint_matched: None,
                client_cert_loaded: config
                    .client_cert_path
                    .as_deref()
                    .is_some_and(|s| !s.is_empty()),
                note: if config.is_mock {
                    Some("In-process Loopback DuplexStream".to_string())
                } else {
                    None
                },
            })),
            config,
            phase: ConnectionPhase::Disconnected,
            current_nick,
            is_away: false,
            auto_away_active: false,
            buffers,
            raw_log: VecDeque::new(),
            cap: CapState::new(),
            isupport: IsupportState::new(),
            batches: BatchTracker::new(),
            labels: LabelTracker::new(),
            latency: LatencyStats::default(),
            reconnect: ReconnectInfo {
                auto_reconnect: true,
                ..Default::default()
            },
            auth_status: initial_auth_status,
            authenticated_account: None,
            secret_backend,
            sasl_succeeded: false,
            nickserv_sent: false,
            rx_lines: 0,
            tx_lines: 0,
            rx_bytes: 0,
            tx_bytes: 0,
            recent_msg_timestamps: VecDeque::new(),
            pending_pings: HashMap::new(),
            msgid_lookup: HashMap::new(),
            conn_tx: None,
            mock_tx: None,
            user_disconnected: false,
            connection_gen: 0,
            next_seq: 1,
        }
    }

    pub fn ensure_buffer(&mut self, name: &str, kind: BufferKind) -> (&mut BufferState, bool) {
        let existing_key = self
            .buffers
            .keys()
            .find(|k| k.eq_ignore_ascii_case(name))
            .cloned();
        if let Some(key) = existing_key {
            let buf = self.buffers.get_mut(&key).unwrap();
            return (buf, false);
        }
        let key = name.to_string();
        self.buffers
            .insert(key.clone(), BufferState::new(&self.config.id, name, kind));
        (self.buffers.get_mut(&key).unwrap(), true)
    }

    pub fn find_buffer_mut(&mut self, name: &str) -> Option<&mut BufferState> {
        let key = self
            .buffers
            .keys()
            .find(|k| k.eq_ignore_ascii_case(name))
            .cloned()?;
        self.buffers.get_mut(&key)
    }

    pub fn remove_buffer(&mut self, name: &str) -> Option<BufferState> {
        let key = self
            .buffers
            .keys()
            .find(|k| k.eq_ignore_ascii_case(name))
            .cloned()?;
        self.buffers.remove(&key)
    }

    pub fn mark_channels_unjoined(&mut self) {
        for buf in self.buffers.values_mut() {
            if buf.kind == BufferKind::Channel {
                buf.joined = false;
                buf.members.clear();
            }
        }
    }

    pub fn push_raw_entry(
        &mut self,
        direction: RawDirection,
        raw_line: String,
        command: String,
        tags: BTreeMap<String, Option<String>>,
    ) -> RawIrcEntry {
        let is_cap = command.eq_ignore_ascii_case("CAP");
        let is_sasl = command.eq_ignore_ascii_case("AUTHENTICATE")
            || matches!(
                command.as_str(),
                "900" | "901" | "902" | "903" | "904" | "905" | "906" | "907" | "908"
            );
        let is_batch = command.eq_ignore_ascii_case("BATCH") || tags.contains_key("batch");
        let sanitized_line = if direction == RawDirection::Outgoing {
            redact_outgoing_raw_line(&raw_line, &command, &self.config.nickserv_service)
        } else {
            raw_line
        };
        let entry = RawIrcEntry {
            seq: self.next_seq,
            server_id: self.config.id.clone(),
            timestamp_ms: Utc::now().timestamp_millis(),
            direction,
            raw_line: sanitized_line,
            command,
            tags,
            is_cap,
            is_sasl,
            is_batch,
        };
        self.next_seq += 1;
        if self.raw_log.len() >= MAX_RAW_LOG_ENTRIES {
            self.raw_log.pop_front();
        }
        self.raw_log.push_back(entry.clone());
        entry
    }

    pub fn record_throughput(&mut self, now_ms: i64) {
        self.recent_msg_timestamps.push_back(now_ms);
        let cutoff = now_ms - 5_000;
        while self
            .recent_msg_timestamps
            .front()
            .is_some_and(|&t| t < cutoff)
        {
            self.recent_msg_timestamps.pop_front();
        }
    }

    pub fn msgs_per_sec(&self) -> f64 {
        let now_ms = Utc::now().timestamp_millis();
        let cutoff = now_ms - 5_000;
        let count = self
            .recent_msg_timestamps
            .iter()
            .filter(|&&t| t >= cutoff)
            .count();
        (count as f64) / 5.0
    }

    pub fn inspector_snapshot(&self) -> ServerInspectorSnapshot {
        let tls = self.tls.lock().map(|g| g.clone()).unwrap_or_default();
        let prefix_map = self
            .isupport
            .prefixes()
            .into_iter()
            .map(|(m, s)| format!("{m}:{s}"))
            .collect::<Vec<_>>()
            .join(" ");

        ServerInspectorSnapshot {
            server_id: self.config.id.clone(),
            server_name: self.config.name.clone(),
            phase: self.phase,
            transport: if self.config.is_mock {
                "Loopback Duplex".to_string()
            } else if self.config.use_tls {
                "TLS 1.2/1.3 (rustls)".to_string()
            } else {
                "Plain TCP".to_string()
            },
            current_nick: self.current_nick.clone(),
            remote_address: if self.config.is_mock {
                "loopback.relaypoint.local:in-proc".to_string()
            } else {
                format!("{}:{}", self.config.host, self.config.port)
            },
            tls,
            cap_phase: self.cap.phase,
            caps_available: self.cap.available.clone(),
            caps_enabled: self.cap.enabled.iter().cloned().collect(),
            caps_rejected: self.cap.rejected.iter().cloned().collect(),
            isupport: self.isupport.tokens.clone(),
            network_name: self.isupport.network().map(str::to_string),
            casemapping: self.isupport.casemapping().to_string(),
            chantypes: self.isupport.chantypes().to_string(),
            prefix_map,
            active_batches: self.batches.active_summaries(),
            completed_batches: self.batches.completed_count,
            pending_labels: self.labels.pending_count(),
            latency: self.latency.clone(),
            reconnect: self.reconnect.clone(),
            rx_lines: self.rx_lines,
            tx_lines: self.tx_lines,
            rx_bytes: self.rx_bytes,
            tx_bytes: self.tx_bytes,
            msgs_per_sec: self.msgs_per_sec(),
            auth_status: self.auth_status.clone(),
            authenticated_account: self.authenticated_account.clone(),
            secret_backend: self.secret_backend.clone(),
        }
    }

    pub fn to_snapshot(&self) -> ServerSnapshot {
        self.to_snapshot_bounded(usize::MAX)
    }

    pub fn to_snapshot_bounded(&self, max_messages_per_buffer: usize) -> ServerSnapshot {
        let mut buffers: Vec<BufferSnapshot> = self
            .buffers
            .values()
            .map(|b| b.to_snapshot_bounded(&self.isupport, max_messages_per_buffer))
            .collect();
        buffers.sort_by(|a, b| {
            let order = |k: BufferKind| match k {
                BufferKind::ServerConsole => 0,
                BufferKind::Channel => 1,
                BufferKind::DirectMessage => 2,
            };
            order(a.kind)
                .cmp(&order(b.kind))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        ServerSnapshot {
            config: self.config.redacted(),
            phase: self.phase,
            current_nick: self.current_nick.clone(),
            is_away: self.is_away,
            buffers,
            inspector: self.inspector_snapshot(),
        }
    }
}

pub fn mark_channels_unjoined(rt: &mut ServerRuntime) {
    rt.mark_channels_unjoined();
}

async fn wait_for_disconnect_or_close(
    ctrl_rx: &mut mpsc::UnboundedReceiver<ConnectionControl>,
) {
    loop {
        match ctrl_rx.recv().await {
            Some(ConnectionControl::Disconnect(_)) | None => return,
            Some(_) => {}
        }
    }
}

/// Spawns the async connection loop (with reconnect backoff) for a server.
pub fn spawn_server_connection(
    runtime: Arc<Mutex<ServerRuntime>>,
    sink: Arc<dyn EngineSink>,
    mut ctrl_rx: mpsc::UnboundedReceiver<ConnectionControl>,
    generation: u64,
) {
    tokio::spawn(async move {
        let mut backoff_secs = 2u64;

        loop {
            let (config, tls_arc, server_id) = {
                let mut rt = runtime.lock().unwrap();
                if rt.connection_gen != generation || rt.user_disconnected {
                    return;
                }
                rt.phase = ConnectionPhase::Connecting;
                rt.is_away = false;
                rt.auto_away_active = false;
                rt.cap = CapState::new();
                rt.isupport = IsupportState::new();
                rt.batches = BatchTracker::new();
                rt.labels = LabelTracker::new();
                rt.pending_pings.clear();
                rt.reconnect.last_error = None;
                rt.reconnect.next_retry_at_ms = None;
                rt.authenticated_account = None;
                rt.sasl_succeeded = false;
                rt.nickserv_sent = false;
                (rt.config.clone(), rt.tls.clone(), rt.config.id.clone())
            };

            if let Ok(mut tls) = tls_arc.lock() {
                tls.enabled = config.use_tls && !config.is_mock;
                tls.verified = false;
                tls.pinned_fingerprint = config.cert_fingerprint_sha256.clone();
                tls.observed_fingerprint = None;
                tls.fingerprint_matched = None;
                tls.client_cert_loaded = config
                    .client_cert_path
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                tls.note = if config.is_mock {
                    Some("In-process Loopback DuplexStream".to_string())
                } else {
                    None
                };
            }

            let secrets = sink.resolve_secrets(&config);
            {
                let mut rt = runtime.lock().unwrap();
                if rt.connection_gen != generation || rt.user_disconnected {
                    return;
                }
                rt.secret_backend = secrets.backend_name.clone();
                rt.auth_status = if config.auth_method == relaypoint_irc::AuthMethod::None {
                    "Disabled".to_string()
                } else if secrets.sasl_password.is_some()
                    || secrets.server_password.is_some()
                    || config
                        .client_cert_path
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty())
                {
                    "Authenticating...".to_string()
                } else {
                    "Not configured".to_string()
                };
                let conn_msg = if config.is_mock {
                    "Connecting to loopback harness...".to_string()
                } else {
                    let proto = if config.use_tls { "TLS" } else { "plain" };
                    format!("Connecting to {}:{} ({proto})...", config.host, config.port)
                };
                append_status_message_locked(&mut rt, &sink, MessageKind::System, conn_msg);
                emit_phase_locked(&rt, &sink);
            }

            let connect_res = tokio::select! {
                res = establish_transport(&config, &secrets, &tls_arc, &runtime, generation) => Some(res),
                _ = wait_for_disconnect_or_close(&mut ctrl_rx) => None,
            };

            let Some(connect_res) = connect_res else {
                return;
            };

            let (should_reconnect, should_append_reconnect_msg) = match connect_res {
                Ok(stream) => {
                    {
                        let rt = runtime.lock().unwrap();
                        if rt.connection_gen != generation || rt.user_disconnected {
                            return;
                        }
                    }
                    backoff_secs = 2;
                    let connected_ok = match stream {
                        TransportStream::Plain(s) => {
                            run_io_loop(
                                s,
                                &runtime,
                                &sink,
                                &mut ctrl_rx,
                                generation,
                                &config,
                                &secrets,
                            )
                            .await
                        }
                        TransportStream::Tls(s) => {
                            run_io_loop(
                                *s,
                                &runtime,
                                &sink,
                                &mut ctrl_rx,
                                generation,
                                &config,
                                &secrets,
                            )
                            .await
                        }
                        TransportStream::Mock(s) => {
                            run_io_loop(
                                s,
                                &runtime,
                                &sink,
                                &mut ctrl_rx,
                                generation,
                                &config,
                                &secrets,
                            )
                            .await
                        }
                    };

                    let mut rt = runtime.lock().unwrap();
                    if rt.connection_gen != generation {
                        return;
                    }
                    rt.mock_tx = None;
                    rt.mark_channels_unjoined();
                    if rt.user_disconnected || !rt.reconnect.auto_reconnect {
                        rt.phase = ConnectionPhase::Disconnected;
                        rt.conn_tx = None;
                        emit_phase_locked(&rt, &sink);
                        (false, false)
                    } else {
                        if !connected_ok {
                            rt.reconnect.attempt += 1;
                        } else {
                            rt.reconnect.attempt = 1;
                        }
                        let next_ms = Utc::now().timestamp_millis() + (backoff_secs as i64) * 1000;
                        rt.reconnect.next_retry_at_ms = Some(next_ms);
                        rt.phase = ConnectionPhase::Reconnecting;
                        emit_phase_locked(&rt, &sink);
                        (true, true)
                    }
                }
                Err(err) => {
                    let (emit_banner, reconnect_now) = {
                        let mut rt = runtime.lock().unwrap();
                        if rt.connection_gen != generation || rt.user_disconnected {
                            return;
                        }
                        append_status_message_locked(
                            &mut rt,
                            &sink,
                            MessageKind::System,
                            format!("Connection error: {err}"),
                        );
                        rt.mock_tx = None;
                        rt.mark_channels_unjoined();
                        rt.reconnect.last_error = Some(err.clone());
                        let emit_banner =
                            !rt.reconnect.auto_reconnect || rt.reconnect.attempt == 0;
                        if rt.reconnect.auto_reconnect {
                            rt.reconnect.attempt += 1;
                            let next_ms =
                                Utc::now().timestamp_millis() + (backoff_secs as i64) * 1000;
                            rt.reconnect.next_retry_at_ms = Some(next_ms);
                            rt.phase = ConnectionPhase::Reconnecting;
                            emit_phase_locked(&rt, &sink);
                            (emit_banner, true)
                        } else {
                            rt.phase = ConnectionPhase::Error;
                            rt.conn_tx = None;
                            emit_phase_locked(&rt, &sink);
                            (emit_banner, false)
                        }
                    };
                    if emit_banner {
                        sink.emit(EngineEvent::ErrorBanner {
                            server_id: Some(server_id.clone()),
                            message: err,
                        });
                    }
                    (reconnect_now, reconnect_now)
                }
            };

            if !should_reconnect {
                return;
            }

            if should_append_reconnect_msg {
                let mut rt = runtime.lock().unwrap();
                if rt.connection_gen != generation || rt.user_disconnected {
                    return;
                }
                append_status_message_locked(
                    &mut rt,
                    &sink,
                    MessageKind::System,
                    format!("Reconnecting in {backoff_secs}s..."),
                );
            }

            // Wait backoff while listening for explicit Disconnect
            let sleep = tokio::time::sleep(Duration::from_secs(backoff_secs));
            tokio::pin!(sleep);
            loop {
                tokio::select! {
                    _ = &mut sleep => break,
                    ctrl = ctrl_rx.recv() => {
                        match ctrl {
                            Some(ConnectionControl::Disconnect(_)) | None => {
                                let mut rt = runtime.lock().unwrap();
                                if rt.connection_gen != generation {
                                    return;
                                }
                                rt.user_disconnected = true;
                                rt.phase = ConnectionPhase::Disconnected;
                                rt.reconnect.next_retry_at_ms = None;
                                rt.conn_tx = None;
                                emit_phase_locked(&rt, &sink);
                                return;
                            }
                            _ => {}
                        }
                    }
                }
            }
            backoff_secs = (backoff_secs * 2).min(30);
        }
    });
}

enum TransportStream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
    Mock(tokio::io::DuplexStream),
}

async fn establish_transport(
    config: &ServerConfig,
    secrets: &ResolvedSecrets,
    tls_arc: &Arc<Mutex<TlsInspectorInfo>>,
    runtime: &Arc<Mutex<ServerRuntime>>,
    generation: u64,
) -> Result<TransportStream, String> {
    if config.is_mock {
        let (client_stream, server_stream) = tokio::io::duplex(256 * 1024);
        let (mock_tx, mock_rx) = mpsc::unbounded_channel();
        {
            let mut rt = runtime.lock().unwrap();
            if rt.connection_gen != generation || rt.user_disconnected {
                return Err("Connection cancelled".to_string());
            }
            rt.mock_tx = Some(mock_tx);
        }
        spawn_mock_irc_server(
            server_stream,
            mock_rx,
            config.clone(),
            secrets.sasl_password.clone(),
        );
        return Ok(TransportStream::Mock(client_stream));
    }

    let addr = format!("{}:{}", config.host, config.port);
    let tcp = tokio::time::timeout(Duration::from_secs(15), TcpStream::connect(&addr))
        .await
        .map_err(|_| format!("Timed out connecting to {addr}"))?
        .map_err(|e| format!("TCP connect to {addr} failed: {e}"))?;

    let _ = tcp.set_nodelay(true);

    if !config.use_tls {
        return Ok(TransportStream::Plain(tcp));
    }

    let connector = build_tls_connector(config, tls_arc.clone())?;
    let server_name = rustls::pki_types::ServerName::try_from(config.host.clone())
        .map_err(|_| format!("Invalid TLS server hostname '{}'", config.host))?;

    let tls_stream = tokio::time::timeout(Duration::from_secs(15), connector.connect(server_name, tcp))
        .await
        .map_err(|_| format!("TLS handshake timed out for {}", config.host))?
        .map_err(|e| format!("TLS handshake failed: {e}"))?;

    Ok(TransportStream::Tls(Box::new(tls_stream)))
}

async fn run_io_loop<S>(
    stream: S,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    ctrl_rx: &mut mpsc::UnboundedReceiver<ConnectionControl>,
    generation: u64,
    config: &ServerConfig,
    secrets: &ResolvedSecrets,
) -> bool
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(read_half);
    let mut line_buf = Vec::with_capacity(1024);

    {
        let mut rt = runtime.lock().unwrap();
        if rt.connection_gen != generation || rt.user_disconnected {
            return false;
        }
        rt.phase = ConnectionPhase::Registering;
        rt.current_nick = config.nick.clone();
        let reg_msg = if config.is_mock {
            format!(
                "Connected to loopback harness; registering as {}...",
                config.nick
            )
        } else {
            format!(
                "Connected to {}:{}; registering as {}...",
                config.host, config.port, config.nick
            )
        };
        append_status_message_locked(&mut rt, sink, MessageKind::System, reg_msg);
        emit_phase_locked(&rt, sink);
    }

    let has_client_cert = config
        .client_cert_path
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let effective_sasl_username = if config.sasl_username.trim().is_empty() {
        config.nick.clone()
    } else {
        config.sasl_username.trim().to_string()
    };
    let sasl_password = secrets.sasl_password.clone().unwrap_or_default();
    let sasl_creds = SaslCredentials {
        mechanism: config.sasl_mechanism,
        username: effective_sasl_username,
        password: sasl_password,
        authzid: None,
    };
    let has_sasl = config.auth_method.uses_sasl() && sasl_creds.is_configured(has_client_cert);
    let mut sasl_session: Option<SaslSession> = None;

    // Kick off registration: CAP LS 302, optional PASS, NICK, USER
    let cap_ls = {
        let mut rt = runtime.lock().unwrap();
        rt.cap.start_ls()
    };
    let mut init_msgs = Vec::with_capacity(4);
    init_msgs.push(cap_ls);
    if let Some(server_pass) = secrets.server_password.as_deref().filter(|s| !s.is_empty()) {
        init_msgs.push(IrcMessage::pass(server_pass));
    }
    init_msgs.push(IrcMessage::nick(&config.nick));
    init_msgs.push(IrcMessage::user(&config.username, &config.realname));
    for msg in &init_msgs {
        if send_irc_message(&mut write_half, runtime, sink, msg, false)
            .await
            .is_err()
        {
            return false;
        }
    }

    let mut ping_interval = tokio::time::interval(Duration::from_secs(30));
    ping_interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ping_interval.tick().await; // skip immediate first tick

    let mut inspector_interval = tokio::time::interval(Duration::from_millis(900));
    inspector_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut inspector_dirty = true;

    let mut registered_at_least_once = false;

    loop {
        line_buf.clear();
        tokio::select! {
            read_res = reader.read_until(b'\n', &mut line_buf) => {
                match read_res {
                    Ok(0) => {
                        append_status_message(runtime, sink, MessageKind::System, "Server closed connection".to_string());
                        return registered_at_least_once;
                    }
                    Ok(n) => {
                        let Ok(msg) = IrcMessage::parse_bytes(&line_buf) else {
                            continue;
                        };
                        let raw_str = String::from_utf8_lossy(&line_buf)
                            .trim_end_matches(['\r', '\n'])
                            .to_string();

                        {
                            let mut rt = runtime.lock().unwrap();
                            rt.rx_lines += 1;
                            rt.rx_bytes += n as u64;
                            let raw_entry = rt.push_raw_entry(
                                RawDirection::Incoming,
                                raw_str,
                                msg.command.clone(),
                                msg.tags.as_map().clone(),
                            );
                            sink.emit(EngineEvent::RawLine { entry: raw_entry });
                        }
                        inspector_dirty = true;

                        let replies = process_incoming_message(
                            &msg,
                            runtime,
                            sink,
                            &sasl_creds,
                            has_sasl,
                            has_client_cert,
                            &mut sasl_session,
                            &mut registered_at_least_once,
                        );
                        for reply in replies {
                            let mask_secret = reply.command == "AUTHENTICATE"
                                && sasl_session
                                    .as_ref()
                                    .is_some_and(|s| s.mechanism_name() == "PLAIN")
                                && reply.param(0) != Some("PLAIN")
                                && reply.param(0) != Some("+");
                            if send_irc_message(&mut write_half, runtime, sink, &reply, mask_secret)
                                .await
                                .is_err()
                            {
                                return registered_at_least_once;
                            }
                        }
                    }
                    Err(err) => {
                        append_status_message(runtime, sink, MessageKind::System, format!("Socket read error: {err}"));
                        return registered_at_least_once;
                    }
                }
            }
            ctrl = ctrl_rx.recv() => {
                match ctrl {
                    Some(ConnectionControl::SendMessage(msg)) => {
                        if send_irc_message(&mut write_half, runtime, sink, &msg, false)
                            .await
                            .is_err()
                        {
                            return registered_at_least_once;
                        }
                        inspector_dirty = true;
                    }
                    Some(ConnectionControl::SendRawLine(raw)) => {
                        if send_raw_wire(&mut write_half, runtime, sink, &raw)
                            .await
                            .is_err()
                        {
                            return registered_at_least_once;
                        }
                        inspector_dirty = true;
                    }
                    Some(ConnectionControl::UserInput { buffer_name, input }) => {
                        if let Err(err) = handle_user_input(
                            &mut write_half,
                            runtime,
                            sink,
                            &buffer_name,
                            &input,
                        ).await {
                            append_status_message(runtime, sink, MessageKind::System, err);
                        }
                        inspector_dirty = true;
                    }
                    Some(ConnectionControl::SetAutoAway(maybe_msg)) => {
                        let maybe_irc = {
                            let mut rt = runtime.lock().unwrap();
                            if rt.phase != ConnectionPhase::Connected {
                                None
                            } else {
                                match maybe_msg {
                                    Some(reason) => {
                                        if !rt.is_away {
                                            rt.auto_away_active = true;
                                            Some(IrcMessage::new("AWAY", vec![reason]))
                                        } else {
                                            None
                                        }
                                    }
                                    None => {
                                        if rt.auto_away_active {
                                            rt.auto_away_active = false;
                                            Some(IrcMessage::new("AWAY", vec![]))
                                        } else {
                                            None
                                        }
                                    }
                                }
                            }
                        };
                        if let Some(msg) = maybe_irc {
                            if send_irc_message(&mut write_half, runtime, sink, &msg, false)
                                .await
                                .is_err()
                            {
                                return registered_at_least_once;
                            }
                            inspector_dirty = true;
                        }
                    }
                    Some(ConnectionControl::Disconnect(reason)) => {
                        let quit = IrcMessage::quit(reason);
                        let _ = send_irc_message(&mut write_half, runtime, sink, &quit, false).await;
                        return false;
                    }
                    None => return false,
                }
            }
            _ = ping_interval.tick() => {
                let token = format!("rp-{}", Utc::now().timestamp_millis());
                let now_ms = Utc::now().timestamp_millis();
                {
                    let mut rt = runtime.lock().unwrap();
                    if rt.phase == ConnectionPhase::Connected {
                        rt.pending_pings.insert(token.clone(), now_ms);
                        rt.latency.pings_sent += 1;
                    } else {
                        continue;
                    }
                }
                let ping = IrcMessage::ping(token);
                if send_irc_message(&mut write_half, runtime, sink, &ping, false)
                    .await
                    .is_err()
                {
                    return registered_at_least_once;
                }
                inspector_dirty = true;
            }
            _ = inspector_interval.tick() => {
                if inspector_dirty {
                    inspector_dirty = false;
                    let snapshot = {
                        let rt = runtime.lock().unwrap();
                        rt.inspector_snapshot()
                    };
                    sink.emit(EngineEvent::InspectorUpdated { inspector: snapshot });
                }
            }
        }
    }
}

async fn send_irc_message<W: AsyncWrite + Unpin>(
    writer: &mut W,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    msg: &IrcMessage,
    mask_auth_payload: bool,
) -> Result<(), String> {
    let wire = msg.to_wire_crlf();
    let display_line = if mask_auth_payload {
        "AUTHENTICATE [redacted SASL PLAIN payload]".to_string()
    } else {
        msg.to_wire()
    };

    writer
        .write_all(wire.as_bytes())
        .await
        .map_err(|e| format!("Write failed: {e}"))?;
    writer
        .flush()
        .await
        .map_err(|e| format!("Flush failed: {e}"))?;

    let mut rt = runtime.lock().unwrap();
    rt.tx_lines += 1;
    rt.tx_bytes += wire.len() as u64;
    let raw_entry = rt.push_raw_entry(
        RawDirection::Outgoing,
        display_line,
        msg.command.clone(),
        msg.tags.as_map().clone(),
    );
    sink.emit(EngineEvent::RawLine { entry: raw_entry });
    Ok(())
}

async fn send_raw_wire<W: AsyncWrite + Unpin>(
    writer: &mut W,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    raw: &str,
) -> Result<(), String> {
    let cleaned = raw.trim_end_matches(['\r', '\n']);
    let wire = format!("{cleaned}\r\n");
    writer
        .write_all(wire.as_bytes())
        .await
        .map_err(|e| format!("Write failed: {e}"))?;
    writer
        .flush()
        .await
        .map_err(|e| format!("Flush failed: {e}"))?;

    let parsed = IrcMessage::parse(cleaned).ok();
    let command = parsed
        .as_ref()
        .map(|m| m.command.clone())
        .unwrap_or_else(|| "RAW".to_string());
    let tags = parsed
        .as_ref()
        .map(|m| m.tags.as_map().clone())
        .unwrap_or_default();

    let mut rt = runtime.lock().unwrap();
    if command.eq_ignore_ascii_case("AWAY") {
        rt.auto_away_active = false;
    }
    rt.tx_lines += 1;
    rt.tx_bytes += wire.len() as u64;
    let raw_entry = rt.push_raw_entry(
        RawDirection::Outgoing,
        cleaned.to_string(),
        command,
        tags,
    );
    sink.emit(EngineEvent::RawLine { entry: raw_entry });
    Ok(())
}

async fn handle_user_input<W: AsyncWrite + Unpin>(
    writer: &mut W,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    buffer_name: &str,
    input: &str,
) -> Result<(), String> {
    let parsed = parse_user_input(input, Some(buffer_name))?;
    let mut outgoing: Vec<IrcMessage> = Vec::new();
    let mut local_echo: Option<(String, MessageKind, String)> = None;
    let mut raw_to_send: Option<String> = None;
    let mut early_return = false;
    let mut help_text: Option<String> = None;

    {
        let mut rt = runtime.lock().unwrap();
        let has_echo = rt.cap.enabled.contains("echo-message");
        let has_label = rt.cap.enabled.contains("labeled-response");
        let isupport = rt.isupport.clone();
        let server_id = rt.config.id.clone();

        match parsed {
            UserCommand::Say { target, text } => {
                let msg = attach_label(&mut rt.labels, has_label, IrcMessage::privmsg(&target, &text), "PRIVMSG");
                outgoing.push(msg);
                if !has_echo {
                    local_echo = Some((target, MessageKind::Privmsg, text));
                }
            }
            UserCommand::Action { target, text } => {
                let payload = format_ctcp_action(&text);
                let msg = attach_label(&mut rt.labels, has_label, IrcMessage::privmsg(&target, payload), "ACTION");
                outgoing.push(msg);
                if !has_echo {
                    local_echo = Some((target, MessageKind::Action, text));
                }
            }
            UserCommand::Notice { target, text } => {
                let msg = attach_label(&mut rt.labels, has_label, IrcMessage::notice(&target, &text), "NOTICE");
                outgoing.push(msg);
                if !has_echo {
                    local_echo = Some((target, MessageKind::Notice, text));
                }
            }
            UserCommand::Msg { target, text } => {
                let kind = if isupport.is_channel(&target) {
                    BufferKind::Channel
                } else {
                    BufferKind::DirectMessage
                };
                let (buf, created) = rt.ensure_buffer(&target, kind);
                if created {
                    let snap = buf.to_snapshot(&isupport);
                    sink.emit(EngineEvent::BufferUpdated {
                        server_id: server_id.clone(),
                        buffer: snap,
                    });
                }
                let msg = attach_label(&mut rt.labels, has_label, IrcMessage::privmsg(&target, &text), "MSG");
                outgoing.push(msg);
                if !has_echo {
                    local_echo = Some((target, MessageKind::Privmsg, text));
                }
            }
            UserCommand::Join { channel, key } => {
                outgoing.push(attach_label(&mut rt.labels, has_label, IrcMessage::join(channel, key), "JOIN"));
            }
            UserCommand::Part { channel, reason } => {
                outgoing.push(attach_label(&mut rt.labels, has_label, IrcMessage::part(channel, reason), "PART"));
            }
            UserCommand::Nick { new_nick } => {
                outgoing.push(attach_label(&mut rt.labels, has_label, IrcMessage::nick(new_nick), "NICK"));
            }
            UserCommand::Away { message } => {
                rt.auto_away_active = false;
                let m = match message {
                    Some(text) => IrcMessage::new("AWAY", vec![text]),
                    None => IrcMessage::new("AWAY", vec![]),
                };
                outgoing.push(attach_label(&mut rt.labels, has_label, m, "AWAY"));
            }
            UserCommand::Topic { channel, topic } => {
                let m = match topic {
                    Some(t) => IrcMessage::new("TOPIC", vec![channel, t]),
                    None => IrcMessage::new("TOPIC", vec![channel]),
                };
                outgoing.push(attach_label(&mut rt.labels, has_label, m, "TOPIC"));
            }
            UserCommand::Quit { reason } => {
                rt.user_disconnected = true;
                outgoing.push(IrcMessage::quit(reason));
            }
            UserCommand::Whois { target } => {
                outgoing.push(attach_label(&mut rt.labels, has_label, IrcMessage::new("WHOIS", vec![target]), "WHOIS"));
            }
            UserCommand::Mode { target, args } => {
                let mut params = vec![target];
                params.extend(args);
                outgoing.push(attach_label(&mut rt.labels, has_label, IrcMessage::new("MODE", params), "MODE"));
            }
            UserCommand::Kick {
                channel,
                nick,
                reason,
            } => {
                let mut params = vec![channel, nick];
                if let Some(r) = reason {
                    params.push(r);
                }
                outgoing.push(attach_label(&mut rt.labels, has_label, IrcMessage::new("KICK", params), "KICK"));
            }
            UserCommand::Invite { nick, channel } => {
                outgoing.push(attach_label(
                    &mut rt.labels,
                    has_label,
                    IrcMessage::new("INVITE", vec![nick, channel]),
                    "INVITE",
                ));
            }
            UserCommand::Reply {
                target,
                msgid,
                text,
            } => {
                let m = IrcMessage::privmsg(&target, &text)
                    .with_tag("+reply", Some(msgid));
                outgoing.push(attach_label(&mut rt.labels, has_label, m, "REPLY"));
                if !has_echo {
                    local_echo = Some((target, MessageKind::Privmsg, text));
                }
            }
            UserCommand::React {
                target,
                msgid,
                emoji,
            } => {
                let m = IrcMessage::tagmsg(target)
                    .with_tag("+draft/react", Some(emoji))
                    .with_tag("+reply", Some(msgid));
                outgoing.push(attach_label(&mut rt.labels, has_label, m, "REACT"));
            }
            UserCommand::Redact {
                target,
                msgid,
                reason,
            } => {
                outgoing.push(attach_label(&mut rt.labels, has_label, IrcMessage::redact(target, msgid, reason), "REDACT"));
            }
            UserCommand::Raw { line } => {
                raw_to_send = Some(line);
            }
            UserCommand::ClearBuffer => {
                let snap = if let Some(buf) = rt.find_buffer_mut(buffer_name) {
                    buf.messages.clear();
                    buf.unread_count = 0;
                    buf.mention_count = 0;
                    Some(buf.to_snapshot(&isupport))
                } else {
                    None
                };
                if let Some(buffer) = snap {
                    sink.emit(EngineEvent::BufferUpdated { server_id, buffer });
                }
                early_return = true;
            }
            UserCommand::Help => {
                help_text = Some("Commands: /join <#ch> [key], /part [#ch] [reason], /msg <nick> <text>, /nick <n>, /away [msg], /topic [#ch] [topic], /me <action>, /whois <nick>, /reply <msgid> <text>, /react <msgid> <emoji>, /redact <msgid> [reason], /mode <target> [flags], /kick <nick>, /invite <nick> <#ch>, /raw <line>, /quit [reason], /clear".to_string());
                early_return = true;
            }
        }
    }

    if let Some(line) = raw_to_send {
        return send_raw_wire(writer, runtime, sink, &line).await;
    }
    if let Some(help) = help_text {
        append_status_message(runtime, sink, MessageKind::System, help);
    }
    if early_return {
        return Ok(());
    }

    for msg in &outgoing {
        send_irc_message(writer, runtime, sink, msg, false).await?;
    }

    if let Some((target, kind, text)) = local_echo {
        let mut rt = runtime.lock().unwrap();
        let nick = rt.current_nick.clone();
        let server_id = rt.config.id.clone();
        let now_ms = Utc::now().timestamp_millis();
        let buffer_kind = if rt.isupport.is_channel(&target) {
            BufferKind::Channel
        } else {
            BufferKind::DirectMessage
        };
        let (buf, _) = rt.ensure_buffer(&target, buffer_kind);
        let chat_msg = ChatMessage {
            id: Uuid::new_v4().to_string(),
            server_id: server_id.clone(),
            buffer_name: buf.name.clone(),
            msgid: None,
            reply_to_msgid: None,
            reply_preview_nick: None,
            reply_preview_text: None,
            timestamp_ms: now_ms,
            kind,
            sender_nick: nick,
            sender_prefixes: String::new(),
            sender_account: None,
            content: text,
            tags: BTreeMap::new(),
            is_highlight: false,
            is_self: true,
            redacted: false,
            redacted_reason: None,
            reactions: Vec::new(),
            standard_reply_level: None,
        };
        buf.push_message(chat_msg.clone());
        let buf_name = buf.name.clone();
        sink.write_db(DbWriteOp::Message(to_stored_message(&chat_msg, true)));
        sink.emit(EngineEvent::MessageReceived {
            server_id,
            buffer_name: buf_name,
            message: chat_msg,
        });
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_incoming_message(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    sasl_creds: &SaslCredentials,
    has_sasl: bool,
    has_client_cert: bool,
    sasl_session: &mut Option<SaslSession>,
    registered_at_least_once: &mut bool,
) -> Vec<IrcMessage> {
    let mut replies = Vec::new();
    let now_ms = msg
        .tags
        .server_time_ms()
        .unwrap_or_else(|| Utc::now().timestamp_millis());

    // Resolve labeled-response label if present
    if let Some(label) = msg.tags.label() {
        let mut rt = runtime.lock().unwrap();
        rt.labels.resolve(label);
    }

    // Immediate PING -> PONG
    if msg.command == "PING" {
        let token = msg.trailing().unwrap_or("relaypoint");
        replies.push(IrcMessage::pong(token));
        return replies;
    }

    if msg.command == "PONG" {
        let token = msg.trailing().unwrap_or("");
        let mut rt = runtime.lock().unwrap();
        if let Some(sent_ms) = rt.pending_pings.remove(token) {
            let rtt = (Utc::now().timestamp_millis() - sent_ms).max(0) as u64;
            let lat = &mut rt.latency;
            lat.pongs_received += 1;
            lat.last_rtt_ms = Some(rtt);
            lat.last_pong_at_ms = Some(Utc::now().timestamp_millis());
            lat.min_rtt_ms = Some(lat.min_rtt_ms.map_or(rtt, |m| m.min(rtt)));
            lat.max_rtt_ms = Some(lat.max_rtt_ms.map_or(rtt, |m| m.max(rtt)));
            lat.avg_rtt_ms = Some(match lat.avg_rtt_ms {
                Some(prev) => ((prev * (lat.pongs_received - 1)) + rtt) / lat.pongs_received,
                None => rtt,
            });
        }
        return replies;
    }

    // CAP 302 negotiation
    if msg.command == "CAP" {
        let action = {
            let mut rt = runtime.lock().unwrap();
            rt.cap.handle_cap_message(msg, has_sasl)
        };
        match action {
            CapAction::None => {}
            CapAction::SendMessages(msgs) => replies.extend(msgs),
            CapAction::EndNegotiation(end_msg) => replies.push(end_msg),
            CapAction::StartSasl { available_mechs } => {
                match SaslSession::start(sasl_creds.clone(), &available_mechs, has_client_cert) {
                    Ok((sess, auth_msg)) => {
                        let status = format!("SASL {}...", sess.mechanism_name());
                        let insp = {
                            let mut rt = runtime.lock().unwrap();
                            rt.auth_status = status;
                            rt.inspector_snapshot()
                        };
                        sink.emit(EngineEvent::InspectorUpdated { inspector: insp });
                        *sasl_session = Some(sess);
                        replies.push(auth_msg);
                    }
                    Err(err) => {
                        let (end, insp, server_id, should_err) = {
                            let mut rt = runtime.lock().unwrap();
                            let will_fallback = rt.config.auth_method.allows_nickserv()
                                && rt.config.has_sasl_password;
                            rt.auth_status = if will_fallback {
                                format!(
                                    "SASL unavailable ({err}); will try {} on 001",
                                    rt.config.nickserv_service
                                )
                            } else {
                                format!("SASL skipped: {err}")
                            };
                            let end = rt.cap.finish_negotiation();
                            let insp = rt.inspector_snapshot();
                            (
                                end,
                                insp,
                                rt.config.id.clone(),
                                has_sasl && !will_fallback,
                            )
                        };
                        append_status_message(
                            runtime,
                            sink,
                            MessageKind::System,
                            format!("SASL skipped: {err}"),
                        );
                        sink.emit(EngineEvent::InspectorUpdated { inspector: insp });
                        if should_err {
                            sink.emit(EngineEvent::ErrorBanner {
                                server_id: Some(server_id),
                                message: format!("SASL skipped: {err}"),
                            });
                        }
                        if let Some(end_msg) = end {
                            replies.push(end_msg);
                        }
                    }
                }
            }
            CapAction::CapsUpdated { added, removed } => {
                append_status_message(
                    runtime,
                    sink,
                    MessageKind::System,
                    format!("CAP update: +{added:?} -{removed:?}"),
                );
            }
        }
        return replies;
    }

    // SASL exchange
    if msg.command == "AUTHENTICATE"
        || matches!(
            msg.command.as_str(),
            "900" | "901" | "902" | "903" | "904" | "905" | "906" | "907" | "908"
        )
    {
        if msg.command == "900" {
            if let Some(account) = msg.param(2) {
                let insp = {
                    let mut rt = runtime.lock().unwrap();
                    rt.authenticated_account = Some(account.to_string());
                    rt.inspector_snapshot()
                };
                sink.emit(EngineEvent::InspectorUpdated { inspector: insp });
                append_status_message(
                    runtime,
                    sink,
                    MessageKind::System,
                    format!("Logged in as account '{account}'"),
                );
            }
        }
        if let Some(sess) = sasl_session.as_mut() {
            let prev_mech = sess.mechanism_name();
            match sess.handle_message(msg) {
                SaslStep::None => {}
                SaslStep::Send(msgs) => {
                    let next_mech = sess.mechanism_name();
                    if next_mech != prev_mech {
                        let insp = {
                            let mut rt = runtime.lock().unwrap();
                            rt.auth_status = format!("SASL {next_mech}...");
                            rt.inspector_snapshot()
                        };
                        sink.emit(EngineEvent::InspectorUpdated { inspector: insp });
                    }
                    replies.extend(msgs);
                }
                SaslStep::Succeeded(info) => {
                    append_status_message(runtime, sink, MessageKind::System, info.clone());
                    let (end, insp) = {
                        let mut rt = runtime.lock().unwrap();
                        rt.sasl_succeeded = true;
                        rt.auth_status = info;
                        let end = rt.cap.finish_negotiation();
                        let insp = rt.inspector_snapshot();
                        (end, insp)
                    };
                    sink.emit(EngineEvent::InspectorUpdated { inspector: insp });
                    if let Some(end_msg) = end {
                        replies.push(end_msg);
                    }
                }
                SaslStep::Failed(err) => {
                    append_status_message(
                        runtime,
                        sink,
                        MessageKind::System,
                        format!("SASL authentication failed: {err}"),
                    );
                    let (end, insp, server_id, emit_banner) = {
                        let mut rt = runtime.lock().unwrap();
                        let will_fallback = rt.config.auth_method.allows_nickserv()
                            && rt.config.has_sasl_password;
                        rt.sasl_succeeded = false;
                        rt.auth_status = if will_fallback {
                            format!(
                                "SASL failed ({err}); will try {} on 001",
                                rt.config.nickserv_service
                            )
                        } else {
                            format!("SASL failed: {err}")
                        };
                        let end = rt.cap.finish_negotiation();
                        let insp = rt.inspector_snapshot();
                        (end, insp, rt.config.id.clone(), !will_fallback)
                    };
                    sink.emit(EngineEvent::InspectorUpdated { inspector: insp });
                    if emit_banner {
                        sink.emit(EngineEvent::ErrorBanner {
                            server_id: Some(server_id),
                            message: format!("SASL authentication failed: {err}"),
                        });
                    }
                    if let Some(end_msg) = end {
                        replies.push(end_msg);
                    }
                }
            }
        }
        return replies;
    }

    // IRCv3 BATCH tracking
    if msg.command == "BATCH" {
        let completed_batch = {
            let mut rt = runtime.lock().unwrap();
            rt.batches.handle_batch_command(msg, now_ms)
        };
        if let Some(BatchOutcome::Completed(batch)) = completed_batch {
            let summary = format!(
                "Batch {} ({}) completed with {} messages",
                batch.reference,
                batch.batch_type,
                batch.messages.len()
            );
            if batch.batch_type == "chathistory" || batch.batch_type == "labeled-response" {
                for inner in batch.messages {
                    dispatch_standard_message(&inner, runtime, sink, now_ms, true);
                }
            } else {
                for inner in batch.messages {
                    dispatch_standard_message(&inner, runtime, sink, now_ms, false);
                }
                append_status_message(runtime, sink, MessageKind::System, summary);
            }
        }
        return replies;
    }

    // If message belongs to an open batch, queue it inside BatchTracker
    {
        let mut rt = runtime.lock().unwrap();
        if rt.batches.push_if_batched(msg.clone()) {
            return replies;
        }
    }

    // Registration & server numerics
    match msg.command.as_str() {
        "001" => {
            *registered_at_least_once = true;
            let (auto_join_channels, nickserv_cfg) = {
                let mut rt = runtime.lock().unwrap();
                if let Some(nick) = msg.param(0) {
                    rt.current_nick = nick.to_string();
                }
                rt.phase = ConnectionPhase::Connected;
                rt.cap.phase = CapPhase::Finished;
                rt.reconnect.attempt = 0;
                rt.reconnect.next_retry_at_ms = None;
                rt.reconnect.connected_since_ms = Some(Utc::now().timestamp_millis());
                emit_phase_locked(&rt, sink);
                let should_nickserv = !rt.sasl_succeeded
                    && !rt.nickserv_sent
                    && rt.config.auth_method.allows_nickserv()
                    && rt.config.has_sasl_password;
                let nickserv_cfg = if should_nickserv {
                    rt.nickserv_sent = true;
                    let target = if rt.config.nickserv_service.trim().is_empty() {
                        "NickServ".to_string()
                    } else {
                        rt.config.nickserv_service.trim().to_string()
                    };
                    let ident_user = if rt.config.sasl_username.trim().is_empty() {
                        rt.current_nick.clone()
                    } else {
                        rt.config.sasl_username.trim().to_string()
                    };
                    Some((rt.config.clone(), target, ident_user))
                } else {
                    None
                };
                (rt.config.auto_join.clone(), nickserv_cfg)
            };

            if let Some(welcome) = msg.trailing() {
                append_status_message(runtime, sink, MessageKind::System, welcome.to_string());
            }

            if let Some((cfg_for_secrets, target, ident_user)) = nickserv_cfg {
                let resolved = sink.resolve_secrets(&cfg_for_secrets);
                if let Some(pw) = resolved.sasl_password.filter(|p| !p.is_empty()) {
                    replies.push(IrcMessage::privmsg(
                        &target,
                        format!("IDENTIFY {ident_user} {pw}"),
                    ));
                    let insp = {
                        let mut rt = runtime.lock().unwrap();
                        rt.auth_status = format!("Sent {target} IDENTIFY");
                        rt.inspector_snapshot()
                    };
                    sink.emit(EngineEvent::InspectorUpdated { inspector: insp });
                    append_status_message(
                        runtime,
                        sink,
                        MessageKind::System,
                        format!("Sent {target} IDENTIFY for '{ident_user}'"),
                    );
                }
            }

            for chan in auto_join_channels {
                let trimmed = chan.trim();
                if !trimmed.is_empty() {
                    replies.push(IrcMessage::join(trimmed, None));
                }
            }
        }
        "005" => {
            let mut rt = runtime.lock().unwrap();
            rt.isupport.apply_005(&msg.params);
        }
        "433" => {
            // ERR_NICKNAMEINUSE
            let alt = {
                let mut rt = runtime.lock().unwrap();
                if rt.phase != ConnectionPhase::Connected {
                    let alt_cfg = rt.config.alt_nick.trim();
                    let next_nick = if rt.current_nick.eq_ignore_ascii_case(&rt.config.nick)
                        && !alt_cfg.is_empty()
                        && !alt_cfg.eq_ignore_ascii_case(&rt.config.nick)
                    {
                        alt_cfg.to_string()
                    } else if rt.current_nick.len() < 16 {
                        format!("{}_", rt.current_nick)
                    } else {
                        let trimmed = rt
                            .current_nick
                            .trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
                        let base = if trimmed.is_empty() { "rp" } else { trimmed };
                        let suffix_num = rt
                            .current_nick
                            .chars()
                            .rev()
                            .take_while(|c| c.is_ascii_digit())
                            .collect::<String>()
                            .chars()
                            .rev()
                            .collect::<String>()
                            .parse::<u32>()
                            .unwrap_or(0)
                            .wrapping_add(1);
                        let suffix = suffix_num.to_string();
                        let max_base = 16usize.saturating_sub(suffix.len());
                        let prefix: String = base.chars().take(max_base).collect();
                        format!("{prefix}{suffix}")
                    };
                    rt.current_nick = next_nick.clone();
                    Some(next_nick)
                } else {
                    None
                }
            };
            if let Some(new_nick) = alt {
                replies.push(IrcMessage::nick(new_nick));
            }
            if let Some(text) = msg.trailing() {
                append_status_message(runtime, sink, MessageKind::System, text.to_string());
            }
        }
        "305" => {
            let mut rt = runtime.lock().unwrap();
            rt.is_away = false;
            rt.auto_away_active = false;
            emit_phase_locked(&rt, sink);
            if let Some(text) = msg.trailing() {
                drop(rt);
                append_status_message(runtime, sink, MessageKind::System, text.to_string());
            }
        }
        "306" => {
            let mut rt = runtime.lock().unwrap();
            rt.is_away = true;
            emit_phase_locked(&rt, sink);
            if let Some(text) = msg.trailing() {
                drop(rt);
                append_status_message(runtime, sink, MessageKind::System, text.to_string());
            }
        }
        "324" => {
            // RPL_CHANNELMODEIS: 324 <nick> <channel> <modes> [args...]
            if let (Some(chan), Some(mode_str)) = (msg.param(1), msg.param(2)) {
                let mut rt = runtime.lock().unwrap();
                let server_id = rt.config.id.clone();
                let isupport = rt.isupport.clone();
                let (buf, _) = rt.ensure_buffer(chan, BufferKind::Channel);
                buf.channel_modes.clear();
                let mut adding = true;
                for ch in mode_str.chars() {
                    match ch {
                        '+' => adding = true,
                        '-' => adding = false,
                        m if isupport.mode_to_sigil(m).is_none() => {
                            if adding {
                                buf.channel_modes.insert(m);
                            } else {
                                buf.channel_modes.remove(&m);
                            }
                        }
                        _ => {}
                    }
                }
                let snap = buf.to_snapshot(&isupport);
                sink.emit(EngineEvent::BufferUpdated {
                    server_id,
                    buffer: snap,
                });
            }
        }
        "332" => {
            // RPL_TOPIC: 332 <nick> <channel> :<topic>
            if let (Some(chan), Some(topic)) = (msg.param(1), msg.param(2)) {
                let mut rt = runtime.lock().unwrap();
                let server_id = rt.config.id.clone();
                let isupport = rt.isupport.clone();
                let (buf, _) = rt.ensure_buffer(chan, BufferKind::Channel);
                buf.topic = Some(topic.to_string());
                let snap = buf.to_snapshot(&isupport);
                sink.emit(EngineEvent::BufferUpdated {
                    server_id,
                    buffer: snap,
                });
            }
        }
        "333" => {
            // RPL_TOPICWHOTIME: 333 <nick> <channel> <setter> <ts>
            if let (Some(chan), Some(setter)) = (msg.param(1), msg.param(2)) {
                let mut rt = runtime.lock().unwrap();
                let server_id = rt.config.id.clone();
                let isupport = rt.isupport.clone();
                let setter_nick = setter.split('!').next().unwrap_or(setter).to_string();
                let (buf, _) = rt.ensure_buffer(chan, BufferKind::Channel);
                buf.topic_set_by = Some(setter_nick);
                let snap = buf.to_snapshot(&isupport);
                sink.emit(EngineEvent::BufferUpdated {
                    server_id,
                    buffer: snap,
                });
            }
        }
        "353" => {
            // RPL_NAMREPLY: 353 <nick> <sym> <channel> :<names>
            if let (Some(chan), Some(names)) = (msg.param(2), msg.param(3)) {
                let mut rt = runtime.lock().unwrap();
                let isupport = rt.isupport.clone();
                let (buf, _) = rt.ensure_buffer(chan, BufferKind::Channel);
                for entry in names.split_whitespace() {
                    let (prefixes, raw_nick) = isupport.split_nick_prefixes(entry);
                    if raw_nick.is_empty() {
                        continue;
                    }
                    // Support userhost-in-names if present (`nick!user@host`)
                    let (nick, user, host) = parse_userhost_nick(raw_nick);
                    let key = nick.to_ascii_lowercase();
                    let member = buf.members.entry(key).or_insert_with(|| MemberInfo {
                        nick: nick.clone(),
                        prefixes: String::new(),
                        user: None,
                        host: None,
                        account: None,
                        realname: None,
                        is_away: false,
                        away_message: None,
                    });
                    member.nick = nick;
                    member.prefixes = prefixes;
                    if user.is_some() {
                        member.user = user;
                    }
                    if host.is_some() {
                        member.host = host;
                    }
                }
            }
        }
        "366" => {
            // RPL_ENDOFNAMES
            if let Some(chan) = msg.param(1) {
                let mut rt = runtime.lock().unwrap();
                let server_id = rt.config.id.clone();
                let isupport = rt.isupport.clone();
                if let Some(buf) = rt.find_buffer_mut(chan) {
                    let members = buf.sorted_members(&isupport);
                    let buf_name = buf.name.clone();
                    sink.emit(EngineEvent::MembersUpdated {
                        server_id,
                        buffer_name: buf_name,
                        members,
                    });
                }
            }
        }
        "311" | "312" | "313" | "317" | "318" | "319" | "330" => {
            let line = format!(
                "[WHOIS] {}",
                msg.params[1..].join(" ")
            );
            append_status_message(runtime, sink, MessageKind::System, line);
        }
        "ERROR" => {
            let err = msg.trailing().unwrap_or("Server error").to_string();
            append_status_message(runtime, sink, MessageKind::System, format!("ERROR: {err}"));
        }
        _ => dispatch_standard_message(msg, runtime, sink, now_ms, false),
    }

    replies
}

fn dispatch_standard_message(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    now_ms: i64,
    suppress_notifications: bool,
) {
    // Check IRCv3 standard-replies (`FAIL`, `WARN`, `NOTE`)
    if let Some(std_reply) = StandardReply::parse(msg) {
        let target_buf = std_reply
            .context
            .iter()
            .find(|c| c.starts_with(['#', '&']))
            .cloned()
            .unwrap_or_else(|| STATUS_BUFFER.to_string());
        let text = format!(
            "[{} {}] {}",
            std_reply.target_command, std_reply.code, std_reply.description
        );
        let mut rt = runtime.lock().unwrap();
        let server_id = rt.config.id.clone();
        let (buf, _) = rt.ensure_buffer(
            &target_buf,
            if target_buf == STATUS_BUFFER {
                BufferKind::ServerConsole
            } else {
                BufferKind::Channel
            },
        );
        let chat = ChatMessage {
            id: Uuid::new_v4().to_string(),
            server_id: server_id.clone(),
            buffer_name: buf.name.clone(),
            msgid: msg.tags.msgid().map(str::to_string),
            reply_to_msgid: None,
            reply_preview_nick: None,
            reply_preview_text: None,
            timestamp_ms: now_ms,
            kind: MessageKind::StandardReply,
            sender_nick: msg
                .prefix
                .as_ref()
                .map(|p| p.display_name().to_string())
                .unwrap_or_else(|| "server".to_string()),
            sender_prefixes: String::new(),
            sender_account: None,
            content: text,
            tags: msg.tags.as_map().clone(),
            is_highlight: false,
            is_self: false,
            redacted: false,
            redacted_reason: None,
            reactions: Vec::new(),
            standard_reply_level: Some(std_reply.level),
        };
        buf.push_message(chat.clone());
        let bname = buf.name.clone();
        sink.write_db(DbWriteOp::Message(to_stored_message(&chat, false)));
        sink.emit(EngineEvent::MessageReceived {
            server_id,
            buffer_name: bname,
            message: chat,
        });
        return;
    }

    match msg.command.as_str() {
        "PRIVMSG" | "NOTICE" => {
            handle_privmsg_or_notice(msg, runtime, sink, now_ms, suppress_notifications);
        }
        "TAGMSG" => {
            handle_tagmsg(msg, runtime, sink, now_ms);
        }
        "REDACT" => {
            if let (Some(target), Some(msgid)) = (msg.param(0), msg.param(1)) {
                let reason = msg.param(2).map(str::to_string);
                let mut rt = runtime.lock().unwrap();
                let server_id = rt.config.id.clone();
                if let Some(buf) = rt.find_buffer_mut(target) {
                    for m in &mut buf.messages {
                        if m.msgid.as_deref() == Some(msgid) {
                            m.redacted = true;
                            m.redacted_reason = reason.clone();
                            m.content = "[message redacted]".to_string();
                        }
                    }
                    let bname = buf.name.clone();
                    sink.write_db(DbWriteOp::Redact {
                        server_id: server_id.clone(),
                        msgid: msgid.to_string(),
                        reason: reason.clone(),
                    });
                    sink.emit(EngineEvent::MessageRedacted {
                        server_id,
                        buffer_name: bname,
                        msgid: msgid.to_string(),
                        reason,
                    });
                }
            }
        }
        "JOIN" => {
            handle_join(msg, runtime, sink, now_ms);
        }
        "PART" => {
            handle_part(msg, runtime, sink, now_ms);
        }
        "QUIT" => {
            handle_quit(msg, runtime, sink, now_ms);
        }
        "KICK" => {
            handle_kick(msg, runtime, sink, now_ms);
        }
        "NICK" => {
            handle_nick_change(msg, runtime, sink, now_ms);
        }
        "TOPIC" => {
            if let (Some(chan), Some(topic)) = (msg.param(0), msg.param(1)) {
                let setter = msg
                    .prefix
                    .as_ref()
                    .and_then(|p| p.nick())
                    .unwrap_or("server")
                    .to_string();
                let mut rt = runtime.lock().unwrap();
                let server_id = rt.config.id.clone();
                let isupport = rt.isupport.clone();
                let (buf, _) = rt.ensure_buffer(chan, BufferKind::Channel);
                buf.topic = Some(topic.to_string());
                buf.topic_set_by = Some(setter.clone());
                let chat = system_chat_msg(
                    &server_id,
                    &buf.name,
                    now_ms,
                    MessageKind::Topic,
                    &setter,
                    format!("{setter} changed topic to: {topic}"),
                );
                buf.push_message(chat.clone());
                let snap = buf.to_snapshot(&isupport);
                sink.write_db(DbWriteOp::Message(to_stored_message(&chat, false)));
                sink.emit(EngineEvent::BufferUpdated {
                    server_id,
                    buffer: snap,
                });
            }
        }
        "MODE" => {
            handle_mode(msg, runtime, sink, now_ms);
        }
        "CHGHOST" => {
            if let (Some(new_user), Some(new_host)) = (msg.param(0), msg.param(1)) {
                if let Some(nick) = msg.prefix.as_ref().and_then(|p| p.nick()) {
                    let mut rt = runtime.lock().unwrap();
                    let server_id = rt.config.id.clone();
                    let isupport = rt.isupport.clone();
                    let key = nick.to_ascii_lowercase();
                    let mut updated = Vec::new();
                    for buf in rt.buffers.values_mut() {
                        if let Some(m) = buf.members.get_mut(&key) {
                            m.user = Some(new_user.to_string());
                            m.host = Some(new_host.to_string());
                            updated.push((buf.name.clone(), buf.sorted_members(&isupport)));
                        }
                    }
                    for (bname, members) in updated {
                        sink.emit(EngineEvent::MembersUpdated {
                            server_id: server_id.clone(),
                            buffer_name: bname,
                            members,
                        });
                    }
                }
            }
        }
        "SETNAME" => {
            if let Some(realname) = msg.param(0) {
                if let Some(nick) = msg.prefix.as_ref().and_then(|p| p.nick()) {
                    let mut rt = runtime.lock().unwrap();
                    let server_id = rt.config.id.clone();
                    let isupport = rt.isupport.clone();
                    let key = nick.to_ascii_lowercase();
                    let mut updated = Vec::new();
                    for buf in rt.buffers.values_mut() {
                        if let Some(m) = buf.members.get_mut(&key) {
                            m.realname = Some(realname.to_string());
                            updated.push((buf.name.clone(), buf.sorted_members(&isupport)));
                        }
                    }
                    for (bname, members) in updated {
                        sink.emit(EngineEvent::MembersUpdated {
                            server_id: server_id.clone(),
                            buffer_name: bname,
                            members,
                        });
                    }
                }
            }
        }
        "AWAY" => {
            if let Some(nick) = msg.prefix.as_ref().and_then(|p| p.nick()) {
                let away_msg = msg
                    .param(0)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let mut rt = runtime.lock().unwrap();
                let server_id = rt.config.id.clone();
                let isupport = rt.isupport.clone();
                if nick.eq_ignore_ascii_case(&rt.current_nick) {
                    rt.is_away = away_msg.is_some();
                    if away_msg.is_none() {
                        rt.auto_away_active = false;
                    }
                    emit_phase_locked(&rt, sink);
                }
                let key = nick.to_ascii_lowercase();
                let mut updated = Vec::new();
                for buf in rt.buffers.values_mut() {
                    if let Some(m) = buf.members.get_mut(&key) {
                        m.is_away = away_msg.is_some();
                        m.away_message = away_msg.clone();
                        updated.push((buf.name.clone(), buf.sorted_members(&isupport)));
                    }
                }
                for (bname, members) in updated {
                    sink.emit(EngineEvent::MembersUpdated {
                        server_id: server_id.clone(),
                        buffer_name: bname,
                        members,
                    });
                }
            }
        }
        "ACCOUNT" => {
            if let Some(nick) = msg.prefix.as_ref().and_then(|p| p.nick()) {
                let acc = msg
                    .param(0)
                    .filter(|&a| a != "*")
                    .map(str::to_string);
                let mut rt = runtime.lock().unwrap();
                let server_id = rt.config.id.clone();
                let isupport = rt.isupport.clone();
                let key = nick.to_ascii_lowercase();
                let mut updated = Vec::new();
                for buf in rt.buffers.values_mut() {
                    if let Some(m) = buf.members.get_mut(&key) {
                        m.account = acc.clone();
                        updated.push((buf.name.clone(), buf.sorted_members(&isupport)));
                    }
                }
                for (bname, members) in updated {
                    sink.emit(EngineEvent::MembersUpdated {
                        server_id: server_id.clone(),
                        buffer_name: bname,
                        members,
                    });
                }
            }
        }
        _ => {
            // Numeric or informational server message -> *status
            if msg.command.chars().all(|c| c.is_ascii_digit())
                && !matches!(msg.command.as_str(), "002" | "003" | "004" | "375" | "376")
            {
                let body = if msg.params.len() > 1 {
                    msg.params[1..].join(" ")
                } else {
                    msg.params.join(" ")
                };
                if !body.is_empty() {
                    append_status_message(runtime, sink, MessageKind::System, body);
                }
            }
        }
    }
}

fn handle_privmsg_or_notice(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    now_ms: i64,
    suppress_notifications: bool,
) {
    let Some(target) = msg.param(0) else {
        return;
    };
    let raw_text = msg.param(1).unwrap_or("");
    let sender_nick = msg
        .prefix
        .as_ref()
        .map(|p| p.display_name().to_string())
        .unwrap_or_else(|| "server".to_string());
    let sender_user = msg.prefix.as_ref().and_then(|p| p.user()).map(str::to_string);
    let sender_host = msg.prefix.as_ref().and_then(|p| p.host()).map(str::to_string);
    let sender_account = msg.tags.account().map(str::to_string);

    let (kind, content) = if msg.command == "NOTICE" {
        (MessageKind::Notice, strip_formatting(raw_text))
    } else if let Some(ctcp) = parse_ctcp(raw_text) {
        if ctcp.command.eq_ignore_ascii_case("ACTION") {
            (
                MessageKind::Action,
                strip_formatting(ctcp.body.unwrap_or("")),
            )
        } else {
            (
                MessageKind::Notice,
                format!("[CTCP {}] {}", ctcp.command, ctcp.body.unwrap_or("")),
            )
        }
    } else {
        (MessageKind::Privmsg, strip_formatting(raw_text))
    };

    let mut rt = runtime.lock().unwrap();
    let server_id = rt.config.id.clone();
    let server_name = rt.config.name.clone();
    let nickserv_service = rt.config.nickserv_service.clone();
    let my_nick = rt.current_nick.clone();
    let is_self = sender_nick.eq_ignore_ascii_case(&my_nick);

    let mut auth_inspector_update: Option<ServerInspectorSnapshot> = None;
    let mut auth_error_banner: Option<String> = None;
    if msg.command == "NOTICE" && sender_nick.eq_ignore_ascii_case(&nickserv_service) {
        let lower = content.to_ascii_lowercase();
        if lower.contains("now identified")
            || lower.contains("logged in")
            || lower.contains("password accepted")
            || lower.contains("already identified")
        {
            rt.auth_status = format!("Authenticated via {nickserv_service}");
            if rt.authenticated_account.is_none() {
                let acct = if rt.config.sasl_username.trim().is_empty() {
                    my_nick.clone()
                } else {
                    rt.config.sasl_username.trim().to_string()
                };
                rt.authenticated_account = Some(acct);
            }
            auth_inspector_update = Some(rt.inspector_snapshot());
        } else if lower.contains("invalid password")
            || lower.contains("password incorrect")
            || lower.contains("authentication failed")
            || lower.contains("isn't registered")
            || lower.contains("not registered")
        {
            rt.auth_status = format!("{nickserv_service} rejected credentials");
            auth_error_banner = Some(format!("{nickserv_service}: {content}"));
            auth_inspector_update = Some(rt.inspector_snapshot());
        }
    }

    let (buffer_name, buffer_kind) = if msg.command == "NOTICE" && msg.prefix.as_ref().and_then(|p| p.nick()).is_none() {
        (STATUS_BUFFER.to_string(), BufferKind::ServerConsole)
    } else if rt.isupport.is_channel(target) {
        (target.to_string(), BufferKind::Channel)
    } else if is_self {
        (target.to_string(), BufferKind::DirectMessage)
    } else {
        (sender_nick.clone(), BufferKind::DirectMessage)
    };

    let reply_to_msgid = msg.tags.reply_to().map(str::to_string);
    let reply_preview = reply_to_msgid.as_deref().and_then(|mid| {
        rt.msgid_lookup
            .get(mid)
            .cloned()
            .or_else(|| sink.lookup_reply_preview(&server_id, mid))
    });

    let sender_prefixes = rt
        .find_buffer_mut(&buffer_name)
        .and_then(|b| b.members.get(&sender_nick.to_ascii_lowercase()))
        .map(|m| m.prefixes.clone())
        .unwrap_or_default();

    let highlight_keywords = sink.highlight_keywords();
    let is_dm = buffer_kind == BufferKind::DirectMessage;
    let is_service_notice =
        msg.command == "NOTICE" && sender_nick.eq_ignore_ascii_case(&nickserv_service);
    let is_highlight = !is_self
        && !suppress_notifications
        && !is_service_notice
        && (is_dm || matches_highlight(&content, &my_nick, &highlight_keywords));

    let msgid = msg.tags.msgid().map(str::to_string);
    if let Some(mid) = &msgid {
        rt.msgid_lookup
            .insert(mid.clone(), (sender_nick.clone(), content.clone()));
    }

    let chat = ChatMessage {
        id: Uuid::new_v4().to_string(),
        server_id: server_id.clone(),
        buffer_name: buffer_name.clone(),
        msgid: msgid.clone(),
        reply_to_msgid: reply_to_msgid.clone(),
        reply_preview_nick: reply_preview.as_ref().map(|p| p.0.clone()),
        reply_preview_text: reply_preview.map(|p| p.1),
        timestamp_ms: now_ms,
        kind,
        sender_nick: sender_nick.clone(),
        sender_prefixes,
        sender_account: sender_account.clone(),
        content: content.clone(),
        tags: msg.tags.as_map().clone(),
        is_highlight,
        is_self,
        redacted: false,
        redacted_reason: None,
        reactions: Vec::new(),
        standard_reply_level: None,
    };

    rt.record_throughput(now_ms);
    let isupport = rt.isupport.clone();
    let (buf, created) = rt.ensure_buffer(&buffer_name, buffer_kind);
    let canonical_buf_name = buf.name.clone();
    buf.push_message(chat.clone());
    let should_mark_unread_baseline = !is_self && !buf.active_buffer && !suppress_notifications;
    if should_mark_unread_baseline {
        buf.unread_count += 1;
        if is_highlight {
            buf.mention_count += 1;
        }
    }
    let unread = buf.unread_count;
    let mentions = buf.mention_count;
    let buf_snap = if created {
        Some(buf.to_snapshot(&isupport))
    } else {
        None
    };

    if let Some(buffer) = buf_snap {
        sink.emit(EngineEvent::BufferUpdated {
            server_id: server_id.clone(),
            buffer,
        });
    }

    if should_mark_unread_baseline {
        sink.write_db(DbWriteOp::EnsureUnreadBaseline {
            server_id: server_id.clone(),
            buffer_name: canonical_buf_name.clone(),
        });
    }

    sink.write_db(DbWriteOp::Message(StoredMessage {
        id: chat.id.clone(),
        server_id: server_id.clone(),
        buffer_name: canonical_buf_name.clone(),
        msgid,
        reply_to_msgid,
        timestamp_ms: now_ms,
        kind: kind.as_str().to_string(),
        sender_nick: sender_nick.clone(),
        sender_user,
        sender_host,
        sender_account,
        sender_prefixes: chat.sender_prefixes.clone(),
        content: content.clone(),
        tags: chat.tags.clone(),
        is_highlight,
        is_echo: is_self,
        redacted: false,
        redacted_reason: None,
    }));

    sink.emit(EngineEvent::MessageReceived {
        server_id: server_id.clone(),
        buffer_name: canonical_buf_name.clone(),
        message: chat,
    });

    if !is_self && !suppress_notifications {
        sink.emit(EngineEvent::UnreadUpdated {
            server_id: server_id.clone(),
            buffer_name: canonical_buf_name.clone(),
            unread_count: unread,
            mention_count: mentions,
        });
        if is_highlight {
            sink.emit(EngineEvent::NotificationTriggered {
                server_id: server_id.clone(),
                server_name,
                buffer_name: canonical_buf_name,
                sender_nick,
                preview: content,
                is_direct_message: is_dm,
            });
        }
    }
    if let Some(inspector) = auth_inspector_update {
        sink.emit(EngineEvent::InspectorUpdated { inspector });
    }
    if let Some(err_msg) = auth_error_banner {
        sink.emit(EngineEvent::ErrorBanner {
            server_id: Some(server_id),
            message: err_msg,
        });
    }
}

fn handle_tagmsg(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    now_ms: i64,
) {
    let Some(target) = msg.param(0) else {
        return;
    };
    let sender_nick = msg
        .prefix
        .as_ref()
        .and_then(|p| p.nick())
        .unwrap_or("unknown")
        .to_string();

    if let (Some(emoji), Some(target_msgid)) = (msg.tags.reaction(), msg.tags.reply_to()) {
        let mut rt = runtime.lock().unwrap();
        let server_id = rt.config.id.clone();
        let buf_name = if rt.isupport.is_channel(target) {
            target.to_string()
        } else {
            sender_nick.clone()
        };

        if let Some(buf) = rt.find_buffer_mut(&buf_name) {
            for m in &mut buf.messages {
                if m.msgid.as_deref() == Some(target_msgid) {
                    if let Some(existing) = m.reactions.iter_mut().find(|r| r.emoji == emoji) {
                        if !existing.nicks.iter().any(|n| n.eq_ignore_ascii_case(&sender_nick)) {
                            existing.nicks.push(sender_nick.clone());
                        }
                    } else {
                        m.reactions.push(ReactionSummary {
                            emoji: emoji.to_string(),
                            nicks: vec![sender_nick.clone()],
                        });
                    }
                }
            }
            let canonical = buf.name.clone();
            sink.write_db(DbWriteOp::Reaction {
                server_id: server_id.clone(),
                target_msgid: target_msgid.to_string(),
                sender_nick: sender_nick.clone(),
                emoji: emoji.to_string(),
                timestamp_ms: now_ms,
            });
            sink.emit(EngineEvent::ReactionAdded {
                server_id,
                buffer_name: canonical,
                target_msgid: target_msgid.to_string(),
                sender_nick,
                emoji: emoji.to_string(),
            });
        }
    }
}

fn handle_join(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    now_ms: i64,
) {
    let Some(chan) = msg.param(0) else {
        return;
    };
    let Some(nick) = msg.prefix.as_ref().and_then(|p| p.nick()) else {
        return;
    };
    let user = msg.prefix.as_ref().and_then(|p| p.user()).map(str::to_string);
    let host = msg.prefix.as_ref().and_then(|p| p.host()).map(str::to_string);
    // extended-join: JOIN #chan account :realname
    let account = msg.param(1).filter(|&a| a != "*").map(str::to_string);
    let realname = msg.param(2).map(str::to_string);

    let mut rt = runtime.lock().unwrap();
    let server_id = rt.config.id.clone();
    let is_me = nick.eq_ignore_ascii_case(&rt.current_nick);
    let isupport = rt.isupport.clone();

    let (buf, created) = rt.ensure_buffer(chan, BufferKind::Channel);
    if is_me {
        buf.joined = true;
    }
    let key = nick.to_ascii_lowercase();
    buf.members.entry(key).or_insert_with(|| MemberInfo {
        nick: nick.to_string(),
        prefixes: String::new(),
        user,
        host,
        account,
        realname,
        is_away: false,
        away_message: None,
    });

    let chat = system_chat_msg(
        &server_id,
        &buf.name,
        now_ms,
        MessageKind::Join,
        nick,
        format!("{nick} joined {}", buf.name),
    );
    buf.push_message(chat.clone());
    let snap = if created || is_me {
        Some(buf.to_snapshot(&isupport))
    } else {
        None
    };
    let members = buf.sorted_members(&isupport);
    let bname = buf.name.clone();

    sink.write_db(DbWriteOp::Message(to_stored_message(&chat, is_me)));
    if let Some(buffer) = snap {
        sink.emit(EngineEvent::BufferUpdated {
            server_id: server_id.clone(),
            buffer,
        });
    } else {
        sink.emit(EngineEvent::MembersUpdated {
            server_id: server_id.clone(),
            buffer_name: bname.clone(),
            members,
        });
    }
    sink.emit(EngineEvent::MessageReceived {
        server_id,
        buffer_name: bname,
        message: chat,
    });
}

fn handle_part(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    now_ms: i64,
) {
    let Some(chan) = msg.param(0) else {
        return;
    };
    let Some(nick) = msg.prefix.as_ref().and_then(|p| p.nick()) else {
        return;
    };
    let reason = msg.param(1);
    let mut rt = runtime.lock().unwrap();
    let server_id = rt.config.id.clone();
    let is_me = nick.eq_ignore_ascii_case(&rt.current_nick);
    let isupport = rt.isupport.clone();

    if let Some(buf) = rt.find_buffer_mut(chan) {
        buf.members.remove(&nick.to_ascii_lowercase());
        if is_me {
            buf.joined = false;
        }
        let text = match reason {
            Some(r) if !r.is_empty() => format!("{nick} left {} ({r})", buf.name),
            _ => format!("{nick} left {}", buf.name),
        };
        let chat = system_chat_msg(&server_id, &buf.name, now_ms, MessageKind::Part, nick, text);
        buf.push_message(chat.clone());
        let bname = buf.name.clone();
        let members = buf.sorted_members(&isupport);
        let snap = if is_me {
            Some(buf.to_snapshot(&isupport))
        } else {
            None
        };
        sink.write_db(DbWriteOp::Message(to_stored_message(&chat, is_me)));
        if let Some(buffer) = snap {
            sink.emit(EngineEvent::BufferUpdated {
                server_id: server_id.clone(),
                buffer,
            });
        } else {
            sink.emit(EngineEvent::MembersUpdated {
                server_id: server_id.clone(),
                buffer_name: bname.clone(),
                members,
            });
        }
        sink.emit(EngineEvent::MessageReceived {
            server_id,
            buffer_name: bname,
            message: chat,
        });
    }
}

fn handle_quit(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    now_ms: i64,
) {
    let Some(nick) = msg.prefix.as_ref().and_then(|p| p.nick()) else {
        return;
    };
    let reason = msg.param(0);
    let mut rt = runtime.lock().unwrap();
    let server_id = rt.config.id.clone();
    let isupport = rt.isupport.clone();
    let key = nick.to_ascii_lowercase();
    let text = match reason {
        Some(r) if !r.is_empty() => format!("{nick} quit ({r})"),
        _ => format!("{nick} quit"),
    };

    let mut events = Vec::new();
    for buf in rt.buffers.values_mut() {
        if buf.members.remove(&key).is_some() {
            let chat = system_chat_msg(&server_id, &buf.name, now_ms, MessageKind::Quit, nick, text.clone());
            buf.push_message(chat.clone());
            let members = buf.sorted_members(&isupport);
            events.push((buf.name.clone(), members, chat));
        }
    }
    for (bname, members, chat) in events {
        sink.write_db(DbWriteOp::Message(to_stored_message(&chat, false)));
        sink.emit(EngineEvent::MembersUpdated {
            server_id: server_id.clone(),
            buffer_name: bname.clone(),
            members,
        });
        sink.emit(EngineEvent::MessageReceived {
            server_id: server_id.clone(),
            buffer_name: bname,
            message: chat,
        });
    }
}

fn handle_kick(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    now_ms: i64,
) {
    let (Some(chan), Some(kicked)) = (msg.param(0), msg.param(1)) else {
        return;
    };
    let kicker = msg
        .prefix
        .as_ref()
        .and_then(|p| p.nick())
        .unwrap_or("server");
    let reason = msg.param(2);
    let mut rt = runtime.lock().unwrap();
    let server_id = rt.config.id.clone();
    let is_me = kicked.eq_ignore_ascii_case(&rt.current_nick);
    let isupport = rt.isupport.clone();

    if let Some(buf) = rt.find_buffer_mut(chan) {
        buf.members.remove(&kicked.to_ascii_lowercase());
        if is_me {
            buf.joined = false;
        }
        let text = match reason {
            Some(r) if !r.is_empty() => format!("{kicked} was kicked by {kicker} ({r})"),
            _ => format!("{kicked} was kicked by {kicker}"),
        };
        let chat = system_chat_msg(&server_id, &buf.name, now_ms, MessageKind::Part, kicker, text);
        buf.push_message(chat.clone());
        let bname = buf.name.clone();
        let members = buf.sorted_members(&isupport);
        sink.write_db(DbWriteOp::Message(to_stored_message(&chat, false)));
        sink.emit(EngineEvent::MembersUpdated {
            server_id: server_id.clone(),
            buffer_name: bname.clone(),
            members,
        });
        sink.emit(EngineEvent::MessageReceived {
            server_id,
            buffer_name: bname,
            message: chat,
        });
    }
}

fn handle_nick_change(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    now_ms: i64,
) {
    let Some(new_nick) = msg.param(0) else {
        return;
    };
    let Some(old_nick) = msg.prefix.as_ref().and_then(|p| p.nick()) else {
        return;
    };

    let mut rt = runtime.lock().unwrap();
    let server_id = rt.config.id.clone();
    let isupport = rt.isupport.clone();
    if old_nick.eq_ignore_ascii_case(&rt.current_nick) {
        rt.current_nick = new_nick.to_string();
        emit_phase_locked(&rt, sink);
    }

    let old_key = old_nick.to_ascii_lowercase();
    let new_key = new_nick.to_ascii_lowercase();
    let mut updates = Vec::new();
    for buf in rt.buffers.values_mut() {
        if let Some(mut member) = buf.members.remove(&old_key) {
            member.nick = new_nick.to_string();
            buf.members.insert(new_key.clone(), member);
            let chat = system_chat_msg(
                &server_id,
                &buf.name,
                now_ms,
                MessageKind::Nick,
                old_nick,
                format!("{old_nick} is now known as {new_nick}"),
            );
            buf.push_message(chat.clone());
            let members = buf.sorted_members(&isupport);
            updates.push((buf.name.clone(), members, chat));
        }
    }
    for (bname, members, chat) in updates {
        sink.write_db(DbWriteOp::Message(to_stored_message(&chat, false)));
        sink.emit(EngineEvent::MembersUpdated {
            server_id: server_id.clone(),
            buffer_name: bname.clone(),
            members,
        });
        sink.emit(EngineEvent::MessageReceived {
            server_id: server_id.clone(),
            buffer_name: bname,
            message: chat,
        });
    }
}

fn handle_mode(
    msg: &IrcMessage,
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    now_ms: i64,
) {
    let Some(target) = msg.param(0) else {
        return;
    };
    let mode_str = msg.param(1).unwrap_or("");
    let setter = msg
        .prefix
        .as_ref()
        .map(|p| p.display_name().to_string())
        .unwrap_or_else(|| "server".to_string());

    let mut rt = runtime.lock().unwrap();
    let server_id = rt.config.id.clone();
    let isupport = rt.isupport.clone();
    if !isupport.is_channel(target) {
        return;
    }

    let mut arg_idx = 2usize;
    let mut adding = true;
    let mut changed_members = false;
    let chanmodes: Vec<&str> = isupport
        .chanmodes()
        .unwrap_or("b,k,l,imnpst")
        .split(',')
        .collect();
    let type_a = chanmodes.first().copied().unwrap_or("");
    let type_b = chanmodes.get(1).copied().unwrap_or("");
    let type_c = chanmodes.get(2).copied().unwrap_or("");

    let mut ops: Vec<(bool, char, Option<String>)> = Vec::new();
    for ch in mode_str.chars() {
        match ch {
            '+' => adding = true,
            '-' => adding = false,
            mode_char => {
                let takes_arg = if isupport.mode_to_sigil(mode_char).is_some()
                    || type_a.contains(mode_char)
                    || type_b.contains(mode_char)
                {
                    true
                } else {
                    adding && type_c.contains(mode_char)
                };
                let arg = if takes_arg {
                    let a = msg.param(arg_idx).map(str::to_string);
                    arg_idx += 1;
                    a
                } else {
                    None
                };
                ops.push((adding, mode_char, arg));
            }
        }
    }

    if let Some(buf) = rt.find_buffer_mut(target) {
        let mut changed_channel_modes = false;
        for (add, mode_char, arg) in ops {
            if let (Some(sigil), Some(nick)) = (isupport.mode_to_sigil(mode_char), arg) {
                if let Some(member) = buf.members.get_mut(&nick.to_ascii_lowercase()) {
                    let mut p = member.prefixes.clone();
                    if add {
                        if !p.contains(sigil) {
                            p.push(sigil);
                        }
                    } else {
                        p.retain(|c| c != sigil);
                    }
                    member.prefixes = isupport.sort_prefixes(&p);
                    changed_members = true;
                }
            } else if isupport.mode_to_sigil(mode_char).is_none() {
                if add {
                    if buf.channel_modes.insert(mode_char) {
                        changed_channel_modes = true;
                    }
                } else if buf.channel_modes.remove(&mode_char) {
                    changed_channel_modes = true;
                }
            }
        }
        let summary = msg.params[1..].join(" ");
        let chat = system_chat_msg(
            &server_id,
            &buf.name,
            now_ms,
            MessageKind::Mode,
            &setter,
            format!("{setter} sets mode {summary} on {}", buf.name),
        );
        buf.push_message(chat.clone());
        let bname = buf.name.clone();
        let members = buf.sorted_members(&isupport);
        let buf_snap = if changed_channel_modes {
            Some(buf.to_snapshot(&isupport))
        } else {
            None
        };
        sink.write_db(DbWriteOp::Message(to_stored_message(&chat, false)));
        if let Some(buffer) = buf_snap {
            sink.emit(EngineEvent::BufferUpdated {
                server_id: server_id.clone(),
                buffer,
            });
        }
        if changed_members {
            sink.emit(EngineEvent::MembersUpdated {
                server_id: server_id.clone(),
                buffer_name: bname.clone(),
                members,
            });
        }
        sink.emit(EngineEvent::MessageReceived {
            server_id,
            buffer_name: bname,
            message: chat,
        });
    }
}

pub fn append_status_message_locked(
    rt: &mut ServerRuntime,
    sink: &Arc<dyn EngineSink>,
    kind: MessageKind,
    text: String,
) {
    let server_id = rt.config.id.clone();
    let now_ms = Utc::now().timestamp_millis();
    let (buf, _) = rt.ensure_buffer(STATUS_BUFFER, BufferKind::ServerConsole);
    let chat = system_chat_msg(&server_id, STATUS_BUFFER, now_ms, kind, "system", text);
    buf.push_message(chat.clone());
    sink.write_db(DbWriteOp::Message(to_stored_message(&chat, false)));
    sink.emit(EngineEvent::MessageReceived {
        server_id,
        buffer_name: STATUS_BUFFER.to_string(),
        message: chat,
    });
}

pub fn append_status_message(
    runtime: &Arc<Mutex<ServerRuntime>>,
    sink: &Arc<dyn EngineSink>,
    kind: MessageKind,
    text: String,
) {
    let mut rt = runtime.lock().unwrap();
    append_status_message_locked(&mut rt, sink, kind, text);
}

fn system_chat_msg(
    server_id: &str,
    buffer_name: &str,
    timestamp_ms: i64,
    kind: MessageKind,
    sender_nick: &str,
    content: String,
) -> ChatMessage {
    ChatMessage {
        id: Uuid::new_v4().to_string(),
        server_id: server_id.to_string(),
        buffer_name: buffer_name.to_string(),
        msgid: None,
        reply_to_msgid: None,
        reply_preview_nick: None,
        reply_preview_text: None,
        timestamp_ms,
        kind,
        sender_nick: sender_nick.to_string(),
        sender_prefixes: String::new(),
        sender_account: None,
        content,
        tags: BTreeMap::new(),
        is_highlight: false,
        is_self: false,
        redacted: false,
        redacted_reason: None,
        reactions: Vec::new(),
        standard_reply_level: None,
    }
}

fn to_stored_message(msg: &ChatMessage, is_echo: bool) -> StoredMessage {
    StoredMessage {
        id: msg.id.clone(),
        server_id: msg.server_id.clone(),
        buffer_name: msg.buffer_name.clone(),
        msgid: msg.msgid.clone(),
        reply_to_msgid: msg.reply_to_msgid.clone(),
        timestamp_ms: msg.timestamp_ms,
        kind: msg.kind.as_str().to_string(),
        sender_nick: msg.sender_nick.clone(),
        sender_user: None,
        sender_host: None,
        sender_account: msg.sender_account.clone(),
        sender_prefixes: msg.sender_prefixes.clone(),
        content: msg.content.clone(),
        tags: msg.tags.clone(),
        is_highlight: msg.is_highlight,
        is_echo,
        redacted: msg.redacted,
        redacted_reason: msg.redacted_reason.clone(),
    }
}

pub fn emit_phase_locked(rt: &ServerRuntime, sink: &Arc<dyn EngineSink>) {
    sink.emit(EngineEvent::ServerPhaseChanged {
        server_id: rt.config.id.clone(),
        phase: rt.phase,
        current_nick: rt.current_nick.clone(),
        is_away: rt.is_away,
        error: rt.reconnect.last_error.clone(),
    });
}

fn parse_userhost_nick(raw: &str) -> (String, Option<String>, Option<String>) {
    if let Some((nick, rest)) = raw.split_once('!') {
        if let Some((user, host)) = rest.split_once('@') {
            return (nick.to_string(), Some(user.to_string()), Some(host.to_string()));
        }
        return (nick.to_string(), Some(rest.to_string()), None);
    }
    (raw.to_string(), None, None)
}

fn matches_highlight(content: &str, nick: &str, keywords: &[String]) -> bool {
    contains_nick_mention(content, nick)
        || keywords
            .iter()
            .filter(|k| !k.trim().is_empty())
            .any(|k| contains_nick_mention(content, k.trim()))
}

fn redact_outgoing_raw_line(raw_line: &str, command: &str, nickserv_service: &str) -> String {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

    if command.eq_ignore_ascii_case("PASS") {
        return "PASS [redacted]".to_string();
    }
    if command.eq_ignore_ascii_case("AUTHENTICATE") {
        if let Some(arg) = raw_line
            .split_once(' ')
            .map(|(_, r)| r.trim())
            .filter(|a| !a.is_empty())
        {
            if arg != "+"
                && !arg.eq_ignore_ascii_case("PLAIN")
                && !arg.eq_ignore_ascii_case("EXTERNAL")
                && !arg.eq_ignore_ascii_case("SCRAM-SHA-256")
                && !arg.starts_with('[')
            {
                if let Ok(decoded) = B64.decode(arg) {
                    if decoded.contains(&0) {
                        return "AUTHENTICATE [redacted SASL PLAIN payload]".to_string();
                    }
                }
            }
        }
    }
    if command.eq_ignore_ascii_case("PRIVMSG") {
        if let Ok(parsed) = IrcMessage::parse(raw_line) {
            if let (Some(target), Some(text)) = (parsed.param(0), parsed.param(1)) {
                let is_service = target.eq_ignore_ascii_case(nickserv_service)
                    || target.eq_ignore_ascii_case("NickServ");
                let trimmed = text.trim_start();
                if is_service
                    && trimmed
                        .get(..8)
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("IDENTIFY"))
                    && trimmed
                        .as_bytes()
                        .get(8)
                        .is_some_and(|b| b.is_ascii_whitespace())
                {
                    return format!("PRIVMSG {target} :IDENTIFY [redacted]");
                }
            }
        }
    }
    raw_line.to_string()
}

fn contains_nick_mention(content: &str, nick: &str) -> bool {
    if nick.is_empty() {
        return false;
    }
    let hay = content.to_ascii_lowercase();
    let needle = nick.to_ascii_lowercase();
    let mut start = 0usize;
    while let Some(pos) = hay[start..].find(&needle) {
        let abs = start + pos;
        let before_ok = abs == 0
            || !hay[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let after_idx = abs + needle.len();
        let after_ok = after_idx == hay.len()
            || !hay[after_idx..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        if before_ok && after_ok {
            return true;
        }
        start = abs + needle.len();
    }
    false
}

fn attach_label(
    labels: &mut LabelTracker,
    enabled: bool,
    mut msg: IrcMessage,
    desc: &str,
) -> IrcMessage {
    if enabled {
        let lbl = labels.allocate(desc);
        msg.tags.insert("label", Some(lbl));
    }
    msg
}
