use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use chrono::Utc;
use relaypoint_irc::{AuthMethod, IrcMessage, SaslMechanism};
use relaypoint_storage::{
    open_secret_store_for_path, sasl_secret_account, server_pass_secret_account, HistoryQuery,
    HistorySearchHit, SecretStore, Storage, StoredMessage, StoredReaction, StoredServerConfig,
};
use tokio::sync::{broadcast, mpsc};
use uuid::Uuid;

use crate::connection::{
    emit_phase_locked, mark_channels_unjoined, spawn_server_connection, ConnectionControl,
    DbWriteOp, EngineSink, ResolvedSecrets, ServerRuntime, STATUS_BUFFER,
};
use crate::models::{
    BufferHistoryPage, BufferHistoryQuery, BufferKind, ChatMessage, ConnectionPhase,
    DispatchResult, EngineCommand, EngineConfig, EngineEvent, EngineSnapshot, MessageKind,
    RawIrcEntry, ReactionSummary, ServerConfig, ServerInspectorSnapshot,
};

pub type WakeCallbackFn = unsafe extern "C" fn(*mut std::ffi::c_void);

#[derive(Clone, Copy)]
struct WakeTarget {
    cb: Option<WakeCallbackFn>,
    user_data: usize,
}

impl WakeTarget {
    fn invoke(self) {
        if let Some(cb) = self.cb {
            // SAFETY: Caller guarantees `user_data` remains valid until `RelaypointEngine` is dropped.
            unsafe {
                cb(self.user_data as *mut std::ffi::c_void);
            }
        }
    }
}

const PREFS_KEY_USER: &str = "user_preferences";
const EVENT_RING_CAP: usize = 8_192;

struct SharedState {
    storage: Storage,
    os_secrets: Arc<dyn SecretStore>,
    mock_secrets: Arc<dyn SecretStore>,
    highlight_keywords: RwLock<Vec<String>>,
    db_tx: mpsc::UnboundedSender<DbWriteOp>,
    servers: RwLock<HashMap<String, Arc<Mutex<ServerRuntime>>>>,
    server_order: RwLock<Vec<String>>,
    outbox: Mutex<VecDeque<EngineEvent>>,
    next_event_seq: AtomicU64,
    event_ring: Mutex<VecDeque<(u64, EngineEvent)>>,
    event_tx: broadcast::Sender<(u64, EngineEvent)>,
    client_active_buffers: RwLock<HashMap<String, (String, String)>>,
    wake: WakeTarget,
}

impl SharedState {
    fn secret_store_for(&self, is_mock: bool) -> &Arc<dyn SecretStore> {
        if is_mock {
            &self.mock_secrets
        } else {
            &self.os_secrets
        }
    }

    fn recompute_active_buffers(&self) {
        let active: HashSet<(String, String)> = {
            let guard = self.client_active_buffers.read().unwrap();
            guard
                .values()
                .map(|(s, b)| (s.clone(), b.to_ascii_lowercase()))
                .collect()
        };
        let servers = self.servers.read().unwrap();
        for (srv_id, arc) in servers.iter() {
            let mut rt = arc.lock().unwrap();
            for buf in rt.buffers.values_mut() {
                buf.active_buffer = active.contains(&(srv_id.clone(), buf.name.to_ascii_lowercase()));
            }
        }
    }
}

impl EngineSink for SharedState {
    fn emit(&self, event: EngineEvent) {
        let is_replayable = !matches!(
            event,
            EngineEvent::RawLine { .. } | EngineEvent::NotificationTriggered { .. }
        );
        let _seq = {
            let mut ring = self.event_ring.lock().unwrap();
            let s = if is_replayable {
                let next = self.next_event_seq.fetch_add(1, Ordering::SeqCst) + 1;
                if ring.len() >= EVENT_RING_CAP {
                    ring.pop_front();
                }
                ring.push_back((next, event.clone()));
                next
            } else {
                0
            };
            let _ = self.event_tx.send((s, event.clone()));
            s
        };

        let should_wake = {
            let mut q = self.outbox.lock().unwrap();
            if q.len() >= 16_384 {
                q.pop_front();
            }
            let was_empty = q.is_empty();
            q.push_back(event);
            was_empty || q.len().is_multiple_of(256)
        };
        if should_wake {
            self.wake.invoke();
        }
    }

    fn write_db(&self, op: DbWriteOp) {
        let _ = self.db_tx.send(op);
    }

    fn lookup_reply_preview(&self, server_id: &str, msgid: &str) -> Option<(String, String)> {
        self.storage.find_by_msgid(server_id, msgid).ok().flatten()
    }

    fn resolve_secrets(&self, config: &ServerConfig) -> ResolvedSecrets {
        let store = self.secret_store_for(config.is_mock);
        let sasl_password = if config.has_sasl_password {
            store
                .get_secret(&sasl_secret_account(&config.id))
                .ok()
                .flatten()
        } else {
            None
        };
        let server_password = if config.has_server_password {
            store
                .get_secret(&server_pass_secret_account(&config.id))
                .ok()
                .flatten()
        } else {
            None
        };
        ResolvedSecrets {
            sasl_password,
            server_password,
            backend_name: store.backend_name().to_string(),
        }
    }

    fn highlight_keywords(&self) -> Vec<String> {
        self.highlight_keywords.read().unwrap().clone()
    }
}

/// Core multi-server IRC/IRCv3 engine shared across macOS and Windows UIs.
pub struct RelaypointEngine {
    shared: Arc<SharedState>,
    runtime: tokio::runtime::Runtime,
}

impl RelaypointEngine {
    /// Creates the Tokio runtime, opens SQLite, seeds default servers if empty, and starts auto-connect servers.
    pub fn new(
        config: EngineConfig,
        wake_cb: Option<WakeCallbackFn>,
        user_data: *mut std::ffi::c_void,
    ) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .map_err(|e| format!("Failed creating Tokio runtime: {e}"))?;

        let db_path = if config.db_path.trim().is_empty() {
            ":memory:".to_string()
        } else {
            config.db_path.clone()
        };
        let storage = Storage::open(&db_path).map_err(|e| format!("Storage init error: {e}"))?;
        let use_os_vault = db_path != ":memory:"
            && !config.disable_os_vault
            && std::env::var_os("RELAYPOINT_DISABLE_KEYCHAIN").is_none();
        let os_secrets = open_secret_store_for_path(use_os_vault, &db_path);
        let mock_secrets = open_secret_store_for_path(false, ":memory:");

        let (db_tx, mut db_rx) = mpsc::unbounded_channel::<DbWriteOp>();
        let (event_tx, _) = broadcast::channel::<(u64, EngineEvent)>(4_096);
        let shared = Arc::new(SharedState {
            storage,
            os_secrets,
            mock_secrets,
            highlight_keywords: RwLock::new(Vec::new()),
            db_tx,
            servers: RwLock::new(HashMap::new()),
            server_order: RwLock::new(Vec::new()),
            outbox: Mutex::new(VecDeque::new()),
            next_event_seq: AtomicU64::new(0),
            event_ring: Mutex::new(VecDeque::new()),
            event_tx,
            client_active_buffers: RwLock::new(HashMap::new()),
            wake: WakeTarget {
                cb: wake_cb,
                user_data: user_data as usize,
            },
        });

        // Spawn batched SQLite background writer so IRC sockets never stall on disk I/O
        let writer_shared = shared.clone();
        runtime.spawn(async move {
            let mut pending_msgs: Vec<StoredMessage> = Vec::new();
            let mut flush_tick = tokio::time::interval(Duration::from_millis(60));
            flush_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            loop {
                tokio::select! {
                    maybe_op = db_rx.recv() => {
                        match maybe_op {
                            Some(DbWriteOp::Message(m)) => {
                                pending_msgs.push(m);
                                if pending_msgs.len() >= 128 {
                                    let batch = std::mem::take(&mut pending_msgs);
                                    let _ = writer_shared.storage.insert_messages_batch(&batch);
                                }
                            }
                            Some(DbWriteOp::Redact { server_id, msgid, reason }) => {
                                if !pending_msgs.is_empty() {
                                    let batch = std::mem::take(&mut pending_msgs);
                                    let _ = writer_shared.storage.insert_messages_batch(&batch);
                                }
                                let _ = writer_shared.storage.redact_message(&server_id, &msgid, reason.as_deref());
                            }
                            Some(DbWriteOp::Reaction { server_id, target_msgid, sender_nick, emoji, timestamp_ms }) => {
                                let _ = writer_shared.storage.add_reaction(&server_id, &target_msgid, &sender_nick, &emoji, timestamp_ms);
                            }
                            Some(DbWriteOp::MarkRead { server_id, buffer_name, last_read_ts }) => {
                                let _ = writer_shared.storage.update_last_read_ts(&server_id, &buffer_name, last_read_ts);
                            }
                            Some(DbWriteOp::EnsureUnreadBaseline { server_id, buffer_name }) => {
                                let _ = writer_shared.storage.ensure_unread_baseline(&server_id, &buffer_name);
                            }
                            Some(DbWriteOp::Flush(tx)) => {
                                if !pending_msgs.is_empty() {
                                    let batch = std::mem::take(&mut pending_msgs);
                                    let _ = writer_shared.storage.insert_messages_batch(&batch);
                                }
                                let _ = tx.send(());
                            }
                            None => {
                                if !pending_msgs.is_empty() {
                                    let _ = writer_shared.storage.insert_messages_batch(&pending_msgs);
                                }
                                return;
                            }
                        }
                    }
                    _ = flush_tick.tick() => {
                        if !pending_msgs.is_empty() {
                            let batch = std::mem::take(&mut pending_msgs);
                            let _ = writer_shared.storage.insert_messages_batch(&batch);
                        }
                    }
                }
            }
        });

        let engine = Self { shared, runtime };
        engine.bootstrap_servers(&config)?;
        Ok(engine)
    }

    fn bootstrap_servers(&self, config: &EngineConfig) -> Result<(), String> {
        if let Ok(Some(prefs_json)) = self.shared.storage.get_preference(PREFS_KEY_USER) {
            let keywords = extract_highlight_keywords(&prefs_json);
            *self.shared.highlight_keywords.write().unwrap() = keywords;
        }

        let mut stored = self
            .shared
            .storage
            .list_servers()
            .map_err(|e| format!("Failed listing servers: {e}"))?;

        if stored.is_empty() && !config.skip_default_seed {
            let default_nick = sanitize_nick(&config.default_nick);
            let lab = ServerConfig {
                id: "loopback-lab".to_string(),
                name: "Relaypoint Loopback Lab".to_string(),
                host: "loopback.relaypoint.local".to_string(),
                port: 6697,
                use_tls: false,
                verify_tls: false,
                cert_fingerprint_sha256: None,
                client_cert_path: None,
                client_key_path: None,
                nick: default_nick.clone(),
                alt_nick: format!("{default_nick}_"),
                username: default_nick.clone(),
                realname: "Relaypoint Explorer".to_string(),
                auth_method: AuthMethod::SaslOrNickServ,
                sasl_mechanism: SaslMechanism::ScramSha256,
                sasl_username: "demo".to_string(),
                sasl_password: "relaypoint-demo".to_string(),
                clear_sasl_password: false,
                has_sasl_password: true,
                server_password: String::new(),
                clear_server_password: false,
                has_server_password: false,
                nickserv_service: "NickServ".to_string(),
                auto_connect: true,
                auto_join: vec!["#relaypoint".to_string(), "#ircv3-lab".to_string()],
                is_mock: true,
            };
            let libera = ServerConfig {
                id: "libera-chat".to_string(),
                name: "Libera.Chat".to_string(),
                host: "irc.libera.chat".to_string(),
                port: 6697,
                use_tls: true,
                verify_tls: true,
                cert_fingerprint_sha256: None,
                client_cert_path: None,
                client_key_path: None,
                nick: default_nick.clone(),
                alt_nick: format!("{default_nick}_"),
                username: default_nick,
                realname: "Relaypoint User".to_string(),
                auth_method: AuthMethod::SaslOrNickServ,
                sasl_mechanism: SaslMechanism::Auto,
                sasl_username: String::new(),
                sasl_password: String::new(),
                clear_sasl_password: false,
                has_sasl_password: false,
                server_password: String::new(),
                clear_server_password: false,
                has_server_password: false,
                nickserv_service: "NickServ".to_string(),
                auto_connect: false,
                auto_join: vec!["#libera".to_string()],
                is_mock: false,
            };
            let lab_norm = self.persist_server_and_secrets(lab, None)?;
            let libera_norm = self.persist_server_and_secrets(libera, None)?;
            let _ = (lab_norm, libera_norm);
            stored = self.shared.storage.list_servers().map_err(|e| e.to_string())?;
        }

        let mut to_autoconnect = Vec::new();
        for mut s in stored {
            if !s.sasl_password.is_empty() {
                let ref_key = s
                    .sasl_password_ref
                    .clone()
                    .unwrap_or_else(|| sasl_secret_account(&s.id));
                let _ = self
                    .shared
                    .secret_store_for(s.is_mock)
                    .set_secret(&ref_key, &s.sasl_password);
                let _ = self
                    .shared
                    .storage
                    .scrub_legacy_sasl_password(&s.id, &ref_key);
                s.sasl_password.clear();
                s.sasl_password_ref = Some(ref_key);
            }
            let cfg: ServerConfig = s.into();
            let id = cfg.id.clone();
            let auto = cfg.auto_connect;
            self.register_server_runtime(cfg);
            if auto {
                to_autoconnect.push(id);
            }
        }

        for id in to_autoconnect {
            let _ = self.connect_server(&id);
        }
        Ok(())
    }

    fn persist_server_and_secrets(
        &self,
        mut config: ServerConfig,
        existing: Option<&ServerConfig>,
    ) -> Result<ServerConfig, String> {
        let store = self.shared.secret_store_for(config.is_mock);
        let sasl_key = sasl_secret_account(&config.id);
        let pass_key = server_pass_secret_account(&config.id);

        let has_sasl = if config.clear_sasl_password {
            store.delete_secret(&sasl_key).map_err(|e| e.to_string())?;
            false
        } else if !config.sasl_password.is_empty() {
            store
                .set_secret(&sasl_key, &config.sasl_password)
                .map_err(|e| e.to_string())?;
            true
        } else if let Some(prev) = existing {
            prev.has_sasl_password
        } else {
            false
        };

        let has_server_pass = if config.clear_server_password {
            store.delete_secret(&pass_key).map_err(|e| e.to_string())?;
            false
        } else if !config.server_password.is_empty() {
            store
                .set_secret(&pass_key, &config.server_password)
                .map_err(|e| e.to_string())?;
            true
        } else if let Some(prev) = existing {
            prev.has_server_password
        } else {
            false
        };

        config.has_sasl_password = has_sasl;
        config.has_server_password = has_server_pass;
        if config.nickserv_service.trim().is_empty() {
            config.nickserv_service = "NickServ".to_string();
        } else {
            config.nickserv_service = config.nickserv_service.trim().to_string();
        }
        let redacted = config.redacted();
        let stored: StoredServerConfig = (&redacted).into();
        self.shared
            .storage
            .upsert_server(&stored)
            .map_err(|e| e.to_string())?;
        Ok(redacted)
    }

    fn register_server_runtime(&self, config: ServerConfig) -> Arc<Mutex<ServerRuntime>> {
        let config = config.redacted();
        let id = config.id.clone();
        let secret_backend = self
            .shared
            .secret_store_for(config.is_mock)
            .backend_name()
            .to_string();
        let mut rt = ServerRuntime::new(config.clone(), secret_backend);

        // Hydrate recent persisted buffers, reply previews, pagination markers & unread counts from SQLite
        let unread_counts = self
            .shared
            .storage
            .load_unread_counts(&id)
            .unwrap_or_default();
        if let Ok(buf_names) = self.shared.storage.list_server_buffers(&id) {
            for bname in buf_names {
                let kind = if bname == STATUS_BUFFER {
                    BufferKind::ServerConsole
                } else if rt.isupport.is_channel(&bname) {
                    BufferKind::Channel
                } else {
                    BufferKind::DirectMessage
                };
                if let Ok(msgs) = self
                    .shared
                    .storage
                    .load_recent_messages(&id, &bname, 200, None)
                {
                    let has_more = msgs
                        .first()
                        .and_then(|oldest| {
                            self.shared
                                .storage
                                .has_messages_before_cursor(
                                    &id,
                                    &bname,
                                    oldest.timestamp_ms,
                                    Some(&oldest.id),
                                )
                                .ok()
                        })
                        .unwrap_or(false);
                    let msgids: Vec<String> =
                        msgs.iter().filter_map(|m| m.msgid.clone()).collect();
                    let reactions_map = self
                        .shared
                        .storage
                        .load_reactions_for_msgids(&id, &msgids)
                        .unwrap_or_default();

                    let mut hydrated = Vec::with_capacity(msgs.len());
                    for sm in msgs {
                        let mut chat = hydrate_chat_message(sm, &reactions_map);
                        if let Some(reply_to) = chat.reply_to_msgid.as_deref() {
                            if let Some((rn, rc)) = rt
                                .msgid_lookup
                                .get(reply_to)
                                .cloned()
                                .or_else(|| {
                                    self.shared
                                        .storage
                                        .find_by_msgid(&id, reply_to)
                                        .ok()
                                        .flatten()
                                })
                            {
                                chat.reply_preview_nick = Some(rn);
                                chat.reply_preview_text = Some(rc);
                            }
                        }
                        if let Some(mid) = &chat.msgid {
                            rt.msgid_lookup.insert(
                                mid.clone(),
                                (chat.sender_nick.clone(), chat.content.clone()),
                            );
                        }
                        hydrated.push(chat);
                    }
                    let (buf, _) = rt.ensure_buffer(&bname, kind);
                    buf.has_more_history = has_more;
                    if let Some(&(unread, mentions)) =
                        unread_counts.get(&bname.to_ascii_lowercase())
                    {
                        buf.unread_count = unread;
                        buf.mention_count = mentions;
                    }
                    for chat in hydrated {
                        buf.push_message(chat);
                    }
                }
            }
        }

        let arc = Arc::new(Mutex::new(rt));
        self.shared.servers.write().unwrap().insert(id.clone(), arc.clone());
        let mut order = self.shared.server_order.write().unwrap();
        if !order.contains(&id) {
            order.push(id);
        }
        arc
    }

    pub fn dispatch(&self, cmd: EngineCommand) -> DispatchResult {
        self.dispatch_from_client("local", cmd)
    }

    pub fn dispatch_from_client(&self, client_id: &str, cmd: EngineCommand) -> DispatchResult {
        match cmd {
            EngineCommand::AddServer { mut config } => {
                if config.id.trim().is_empty() {
                    config.id = Uuid::new_v4().to_string();
                }
                let normalized = match self.persist_server_and_secrets(config, None) {
                    Ok(c) => c,
                    Err(err) => {
                        return DispatchResult {
                            ok: false,
                            error: Some(err),
                            server_id: None,
                        };
                    }
                };
                let id = normalized.id.clone();
                let auto = normalized.auto_connect;
                let arc = self.register_server_runtime(normalized);
                let snap = arc.lock().unwrap().to_snapshot();
                self.shared.emit(EngineEvent::ServerAdded { server: snap });
                if auto {
                    let _ = self.connect_server(&id);
                }
                DispatchResult {
                    ok: true,
                    error: None,
                    server_id: Some(id),
                }
            }
            EngineCommand::UpdateServer { config } => {
                let id = config.id.clone();
                let prev_config = self
                    .get_server(&id)
                    .map(|arc| arc.lock().unwrap().config.clone());
                let normalized = match self.persist_server_and_secrets(config, prev_config.as_ref()) {
                    Ok(c) => c,
                    Err(err) => {
                        return DispatchResult {
                            ok: false,
                            error: Some(err),
                            server_id: Some(id),
                        };
                    }
                };
                let backend = self
                    .shared
                    .secret_store_for(normalized.is_mock)
                    .backend_name()
                    .to_string();
                if let Some(arc) = self.get_server(&id) {
                    let snap = {
                        let mut rt = arc.lock().unwrap();
                        rt.config = normalized.clone();
                        rt.secret_backend = backend;
                        if let Ok(mut tls) = rt.tls.lock() {
                            tls.enabled = normalized.use_tls && !normalized.is_mock;
                            tls.pinned_fingerprint = normalized.cert_fingerprint_sha256.clone();
                            tls.client_cert_loaded = normalized
                                .client_cert_path
                                .as_deref()
                                .is_some_and(|s| !s.trim().is_empty());
                            if normalized.is_mock {
                                tls.note = Some("In-process Loopback DuplexStream".to_string());
                            }
                        }
                        rt.to_snapshot()
                    };
                    self.shared.emit(EngineEvent::ServerUpdated { server: snap });
                }
                DispatchResult {
                    ok: true,
                    error: None,
                    server_id: Some(id),
                }
            }
            EngineCommand::RemoveServer { server_id } => {
                let was_mock = self
                    .get_server(&server_id)
                    .map(|arc| arc.lock().unwrap().config.is_mock)
                    .unwrap_or(false);
                let _ = self.disconnect_server(&server_id, Some("Server removed".into()));
                let store = self.shared.secret_store_for(was_mock);
                let _ = store.delete_secret(&sasl_secret_account(&server_id));
                let _ = store.delete_secret(&server_pass_secret_account(&server_id));
                let _ = self.shared.storage.delete_server(&server_id);
                self.shared.servers.write().unwrap().remove(&server_id);
                self.shared
                    .server_order
                    .write()
                    .unwrap()
                    .retain(|s| s != &server_id);
                self.shared.emit(EngineEvent::ServerRemoved {
                    server_id: server_id.clone(),
                });
                DispatchResult {
                    ok: true,
                    error: None,
                    server_id: Some(server_id),
                }
            }
            EngineCommand::ConnectServer { server_id } => match self.connect_server(&server_id) {
                Ok(_) => DispatchResult {
                    ok: true,
                    error: None,
                    server_id: Some(server_id),
                },
                Err(e) => DispatchResult {
                    ok: false,
                    error: Some(e),
                    server_id: Some(server_id),
                },
            },
            EngineCommand::DisconnectServer { server_id, reason } => {
                match self.disconnect_server(&server_id, reason) {
                    Ok(_) => DispatchResult {
                        ok: true,
                        error: None,
                        server_id: Some(server_id),
                    },
                    Err(e) => DispatchResult {
                        ok: false,
                        error: Some(e),
                        server_id: Some(server_id),
                    },
                }
            }
            EngineCommand::SendUserInput {
                server_id,
                buffer_name,
                input,
            } => self.send_ctrl(
                &server_id,
                ConnectionControl::UserInput { buffer_name, input },
            ),
            EngineCommand::SendRawLine {
                server_id,
                raw_line,
            } => self.send_ctrl(&server_id, ConnectionControl::SendRawLine(raw_line)),
            EngineCommand::SendReply {
                server_id,
                buffer_name,
                reply_to_msgid,
                text,
            } => {
                let msg = IrcMessage::privmsg(buffer_name, text).with_tag("+reply", Some(reply_to_msgid));
                self.send_ctrl(&server_id, ConnectionControl::SendMessage(msg))
            }
            EngineCommand::SendReaction {
                server_id,
                buffer_name,
                target_msgid,
                emoji,
            } => {
                let msg = IrcMessage::tagmsg(buffer_name)
                    .with_tag("+draft/react", Some(emoji))
                    .with_tag("+reply", Some(target_msgid));
                self.send_ctrl(&server_id, ConnectionControl::SendMessage(msg))
            }
            EngineCommand::SendRedact {
                server_id,
                buffer_name,
                target_msgid,
                reason,
            } => {
                let msg = IrcMessage::redact(buffer_name, target_msgid, reason);
                self.send_ctrl(&server_id, ConnectionControl::SendMessage(msg))
            }
            EngineCommand::MarkBufferRead {
                server_id,
                buffer_name,
            } => {
                if let Some(arc) = self.get_server(&server_id) {
                    {
                        let mut active = self.shared.client_active_buffers.write().unwrap();
                        active.insert(
                            client_id.to_string(),
                            (server_id.clone(), buffer_name.clone()),
                        );
                    }
                    let latest_ts = {
                        let mut rt = arc.lock().unwrap();
                        let mut max_ts = Utc::now().timestamp_millis();
                        for buf in rt.buffers.values_mut() {
                            if buf.name.eq_ignore_ascii_case(&buffer_name) {
                                buf.active_buffer = true;
                                buf.unread_count = 0;
                                buf.mention_count = 0;
                                if let Some(last) = buf.messages.back() {
                                    max_ts = max_ts.max(last.timestamp_ms);
                                }
                            }
                        }
                        max_ts
                    };
                    self.shared.recompute_active_buffers();
                    self.shared.write_db(DbWriteOp::MarkRead {
                        server_id: server_id.clone(),
                        buffer_name: buffer_name.clone(),
                        last_read_ts: latest_ts,
                    });
                    self.shared.emit(EngineEvent::UnreadUpdated {
                        server_id: server_id.clone(),
                        buffer_name,
                        unread_count: 0,
                        mention_count: 0,
                    });
                    DispatchResult {
                        ok: true,
                        error: None,
                        server_id: Some(server_id),
                    }
                } else {
                    DispatchResult {
                        ok: false,
                        error: Some("Unknown server".into()),
                        server_id: Some(server_id),
                    }
                }
            }
            EngineCommand::JoinChannel {
                server_id,
                channel,
                key,
            } => {
                let norm = if channel.starts_with(['#', '&']) {
                    channel
                } else {
                    format!("#{channel}")
                };
                self.send_ctrl(
                    &server_id,
                    ConnectionControl::SendMessage(IrcMessage::join(norm, key)),
                )
            }
            EngineCommand::PartBuffer {
                server_id,
                buffer_name,
                reason,
            } => {
                if buffer_name.eq_ignore_ascii_case(STATUS_BUFFER) {
                    return DispatchResult {
                        ok: false,
                        error: Some("Cannot close server status buffer".into()),
                        server_id: Some(server_id),
                    };
                }
                let Some(arc) = self.get_server(&server_id) else {
                    return DispatchResult {
                        ok: false,
                        error: Some("Unknown server".into()),
                        server_id: Some(server_id),
                    };
                };

                let (canonical_name, is_channel, was_joined, latest_ts, removed, conn_tx) = {
                    let mut rt = arc.lock().unwrap();
                    let (canonical_name, is_channel, was_joined, latest_ts) =
                        if let Some(b) = rt.find_buffer_mut(&buffer_name) {
                            let latest_ts = b
                                .messages
                                .back()
                                .map(|m| m.timestamp_ms)
                                .unwrap_or_else(|| Utc::now().timestamp_millis());
                            (
                                b.name.clone(),
                                b.kind == BufferKind::Channel,
                                b.joined,
                                latest_ts,
                            )
                        } else {
                            (
                                buffer_name.clone(),
                                rt.isupport.is_channel(&buffer_name),
                                false,
                                Utc::now().timestamp_millis(),
                            )
                        };
                    let removed = rt.remove_buffer(&canonical_name).is_some();
                    let conn_tx = rt.conn_tx.clone();
                    (
                        canonical_name,
                        is_channel,
                        was_joined,
                        latest_ts,
                        removed,
                        conn_tx,
                    )
                };

                if is_channel && was_joined {
                    if let Some(tx) = conn_tx {
                        let _ = tx.send(ConnectionControl::SendMessage(IrcMessage::part(
                            canonical_name.clone(),
                            reason,
                        )));
                    }
                }

                {
                    let mut active = self.shared.client_active_buffers.write().unwrap();
                    active.retain(|_, (srv, buf)| {
                        !(srv == &server_id && buf.eq_ignore_ascii_case(&canonical_name))
                    });
                }
                self.shared.recompute_active_buffers();

                if removed {
                    self.shared.write_db(DbWriteOp::MarkRead {
                        server_id: server_id.clone(),
                        buffer_name: canonical_name.clone(),
                        last_read_ts: latest_ts,
                    });
                    self.shared.emit(EngineEvent::BufferRemoved {
                        server_id: server_id.clone(),
                        buffer_name: canonical_name,
                    });
                }

                DispatchResult {
                    ok: true,
                    error: None,
                    server_id: Some(server_id),
                }
            }
            EngineCommand::OpenDirectMessage { server_id, nick } => {
                if let Some(arc) = self.get_server(&server_id) {
                    let mut rt = arc.lock().unwrap();
                    let isupport = rt.isupport.clone();
                    let (buf, _) = rt.ensure_buffer(&nick, BufferKind::DirectMessage);
                    let snap = buf.to_snapshot(&isupport);
                    self.shared.emit(EngineEvent::BufferUpdated {
                        server_id: server_id.clone(),
                        buffer: snap,
                    });
                    DispatchResult {
                        ok: true,
                        error: None,
                        server_id: Some(server_id),
                    }
                } else {
                    DispatchResult {
                        ok: false,
                        error: Some("Unknown server".into()),
                        server_id: Some(server_id),
                    }
                }
            }
            EngineCommand::TriggerMockAction { server_id, action } => {
                if let Some(arc) = self.get_server(&server_id) {
                    let mock_tx = arc.lock().unwrap().mock_tx.clone();
                    if let Some(tx) = mock_tx {
                        let _ = tx.send(action);
                        DispatchResult {
                            ok: true,
                            error: None,
                            server_id: Some(server_id),
                        }
                    } else {
                        DispatchResult {
                            ok: false,
                            error: Some("Mock server is not connected".into()),
                            server_id: Some(server_id),
                        }
                    }
                } else {
                    DispatchResult {
                        ok: false,
                        error: Some("Unknown server".into()),
                        server_id: Some(server_id),
                    }
                }
            }
            EngineCommand::ClearRawLog { server_id } => {
                if let Some(arc) = self.get_server(&server_id) {
                    arc.lock().unwrap().raw_log.clear();
                    DispatchResult {
                        ok: true,
                        error: None,
                        server_id: Some(server_id),
                    }
                } else {
                    DispatchResult {
                        ok: false,
                        error: Some("Unknown server".into()),
                        server_id: Some(server_id),
                    }
                }
            }
            EngineCommand::SavePreferences { preferences_json } => {
                let keywords = extract_highlight_keywords(&preferences_json);
                *self.shared.highlight_keywords.write().unwrap() = keywords;
                match self
                    .shared
                    .storage
                    .set_preference(PREFS_KEY_USER, &preferences_json)
                {
                    Ok(()) => DispatchResult {
                        ok: true,
                        error: None,
                        server_id: None,
                    },
                    Err(e) => DispatchResult {
                        ok: false,
                        error: Some(e.to_string()),
                        server_id: None,
                    },
                }
            }
            EngineCommand::SetHighlightKeywords { keywords } => {
                let normalized = normalize_keywords(keywords);
                *self.shared.highlight_keywords.write().unwrap() = normalized.clone();
                let mut prefs_obj = self
                    .shared
                    .storage
                    .get_preference(PREFS_KEY_USER)
                    .ok()
                    .flatten()
                    .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                    .unwrap_or_else(|| serde_json::json!({}));
                if let Some(map) = prefs_obj.as_object_mut() {
                    map.insert(
                        "highlightKeywords".to_string(),
                        serde_json::Value::Array(
                            normalized
                                .into_iter()
                                .map(serde_json::Value::String)
                                .collect(),
                        ),
                    );
                }
                match self
                    .shared
                    .storage
                    .set_preference(PREFS_KEY_USER, &prefs_obj.to_string())
                {
                    Ok(()) => DispatchResult {
                        ok: true,
                        error: None,
                        server_id: None,
                    },
                    Err(e) => DispatchResult {
                        ok: false,
                        error: Some(e.to_string()),
                        server_id: None,
                    },
                }
            }
            EngineCommand::ReconnectRemote | EngineCommand::SetRawLogSubscription { .. } => {
                DispatchResult {
                    ok: true,
                    error: None,
                    server_id: None,
                }
            }
        }
    }

    fn connect_server(&self, server_id: &str) -> Result<(), String> {
        let arc = self
            .get_server(server_id)
            .ok_or_else(|| format!("Unknown server '{server_id}'"))?;

        let (tx, rx) = mpsc::unbounded_channel();
        let sink: Arc<dyn EngineSink> = self.shared.clone();
        let (generation, old_tx) = {
            let mut rt = arc.lock().unwrap();
            rt.connection_gen += 1;
            rt.user_disconnected = false;
            let old_tx = rt.conn_tx.take();
            rt.conn_tx = Some(tx);
            rt.phase = ConnectionPhase::Connecting;
            rt.reconnect.last_error = None;
            rt.reconnect.next_retry_at_ms = None;
            emit_phase_locked(&rt, &sink);
            (rt.connection_gen, old_tx)
        };

        if let Some(prev) = old_tx {
            let _ = prev.send(ConnectionControl::Disconnect(Some("Reconnecting".into())));
        }

        let _guard = self.runtime.enter();
        spawn_server_connection(arc, sink, rx, generation);
        Ok(())
    }

    fn disconnect_server(&self, server_id: &str, reason: Option<String>) -> Result<(), String> {
        let arc = self
            .get_server(server_id)
            .ok_or_else(|| format!("Unknown server '{server_id}'"))?;
        let sink: Arc<dyn EngineSink> = self.shared.clone();
        let old_tx = {
            let mut rt = arc.lock().unwrap();
            rt.connection_gen += 1;
            rt.user_disconnected = true;
            let old_tx = rt.conn_tx.take();
            rt.mock_tx = None;
            rt.phase = ConnectionPhase::Disconnected;
            rt.reconnect.next_retry_at_ms = None;
            rt.reconnect.attempt = 0;
            mark_channels_unjoined(&mut rt);
            emit_phase_locked(&rt, &sink);
            old_tx
        };
        if let Some(tx) = old_tx {
            let _ = tx.send(ConnectionControl::Disconnect(reason));
        }
        Ok(())
    }

    fn send_ctrl(&self, server_id: &str, ctrl: ConnectionControl) -> DispatchResult {
        let Some(arc) = self.get_server(server_id) else {
            return DispatchResult {
                ok: false,
                error: Some(format!("Unknown server '{server_id}'")),
                server_id: Some(server_id.to_string()),
            };
        };
        let tx = arc.lock().unwrap().conn_tx.clone();
        match tx {
            Some(tx) if tx.send(ctrl).is_ok() => DispatchResult {
                ok: true,
                error: None,
                server_id: Some(server_id.to_string()),
            },
            _ => DispatchResult {
                ok: false,
                error: Some("Server is not connected".to_string()),
                server_id: Some(server_id.to_string()),
            },
        }
    }

    fn get_server(&self, server_id: &str) -> Option<Arc<Mutex<ServerRuntime>>> {
        self.shared.servers.read().unwrap().get(server_id).cloned()
    }

    pub fn drain_events(&self, max_events: usize) -> Vec<EngineEvent> {
        let mut q = self.shared.outbox.lock().unwrap();
        let count = max_events.min(q.len());
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            if let Some(ev) = q.pop_front() {
                out.push(ev);
            }
        }
        out
    }

    pub fn snapshot(&self) -> EngineSnapshot {
        self.snapshot_bounded(usize::MAX)
    }

    pub fn snapshot_bounded(&self, max_messages_per_buffer: usize) -> EngineSnapshot {
        let order = self.shared.server_order.read().unwrap().clone();
        let map = self.shared.servers.read().unwrap();
        let servers = order
            .iter()
            .filter_map(|id| map.get(id))
            .map(|arc| arc.lock().unwrap().to_snapshot_bounded(max_messages_per_buffer))
            .collect();
        let preferences_json = self
            .shared
            .storage
            .get_preference(PREFS_KEY_USER)
            .ok()
            .flatten();
        EngineSnapshot {
            servers,
            version: env!("CARGO_PKG_VERSION").to_string(),
            preferences_json,
        }
    }

    pub fn subscribe_events(&self) -> (u64, broadcast::Receiver<(u64, EngineEvent)>) {
        let _ring_guard = self.shared.event_ring.lock().unwrap();
        let seq = self.shared.next_event_seq.load(Ordering::SeqCst);
        let rx = self.shared.event_tx.subscribe();
        (seq, rx)
    }

    pub fn events_since(&self, last_seq: u64) -> Option<Vec<(u64, EngineEvent)>> {
        let ring = self.shared.event_ring.lock().unwrap();
        let current = self.shared.next_event_seq.load(Ordering::SeqCst);
        if last_seq > current {
            return None;
        }
        if last_seq == current {
            return Some(Vec::new());
        }
        let front = ring.front()?;
        if front.0 > last_seq + 1 {
            return None;
        }
        Some(
            ring.iter()
                .filter(|(seq, _)| *seq > last_seq)
                .cloned()
                .collect(),
        )
    }

    pub fn set_client_active_buffer(&self, client_id: &str, active: Option<(String, String)>) {
        {
            let mut guard = self.shared.client_active_buffers.write().unwrap();
            match active {
                Some(pair) => {
                    guard.insert(client_id.to_string(), pair);
                }
                None => {
                    guard.remove(client_id);
                }
            }
        }
        self.shared.recompute_active_buffers();
    }

    pub fn remove_client_active_buffer(&self, client_id: &str) {
        self.set_client_active_buffer(client_id, None);
    }

    pub fn set_auto_away(&self, away_message: Option<&str>) {
        let map = self.shared.servers.read().unwrap().clone();
        for arc in map.values() {
            let tx = arc.lock().unwrap().conn_tx.clone();
            if let Some(tx) = tx {
                let _ = tx.send(ConnectionControl::SetAutoAway(
                    away_message.map(str::to_string),
                ));
            }
        }
    }

    pub fn load_buffer_history(&self, query: &BufferHistoryQuery) -> BufferHistoryPage {
        let limit = query.limit.unwrap_or(100).clamp(1, 500) as usize;
        let Ok(mut msgs) = self.shared.storage.load_recent_messages_before(
            &query.server_id,
            &query.buffer_name,
            limit + 1,
            query.before_ts_ms,
            query.before_id.as_deref(),
        ) else {
            return BufferHistoryPage {
                server_id: query.server_id.clone(),
                buffer_name: query.buffer_name.clone(),
                messages: Vec::new(),
                has_more: false,
            };
        };

        let has_more = msgs.len() > limit;
        if has_more {
            msgs = msgs.split_off(msgs.len() - limit);
        }

        let msgids: Vec<String> = msgs.iter().filter_map(|m| m.msgid.clone()).collect();
        let reactions_map = self
            .shared
            .storage
            .load_reactions_for_msgids(&query.server_id, &msgids)
            .unwrap_or_default();

        let mut in_page_lookup: HashMap<String, (String, String)> = HashMap::new();
        let mut hydrated = Vec::with_capacity(msgs.len());
        for sm in msgs {
            let mut chat = hydrate_chat_message(sm, &reactions_map);
            if let Some(reply_to) = chat.reply_to_msgid.as_deref() {
                if let Some((rn, rc)) = in_page_lookup.get(reply_to).cloned().or_else(|| {
                    self.shared
                        .storage
                        .find_by_msgid(&query.server_id, reply_to)
                        .ok()
                        .flatten()
                }) {
                    chat.reply_preview_nick = Some(rn);
                    chat.reply_preview_text = Some(rc);
                }
            }
            if let Some(mid) = &chat.msgid {
                in_page_lookup.insert(
                    mid.clone(),
                    (chat.sender_nick.clone(), chat.content.clone()),
                );
            }
            hydrated.push(chat);
        }

        BufferHistoryPage {
            server_id: query.server_id.clone(),
            buffer_name: query.buffer_name.clone(),
            messages: hydrated,
            has_more,
        }
    }

    /// Gracefully disconnects all IRC connections and flushes pending SQLite writes.
    pub fn shutdown(&self) {
        let map = self.shared.servers.read().unwrap().clone();
        for arc in map.values() {
            let tx = {
                let mut rt = arc.lock().unwrap();
                rt.user_disconnected = true;
                rt.conn_tx.take()
            };
            if let Some(tx) = tx {
                let _ = tx.send(ConnectionControl::Disconnect(Some("Relaypoint daemon shutting down".into())));
            }
        }
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let _ = self.shared.db_tx.send(DbWriteOp::Flush(tx));
        let _ = rx.recv_timeout(Duration::from_secs(3));
    }

    pub fn server_inspector(&self, server_id: &str) -> Option<ServerInspectorSnapshot> {
        let arc = self.get_server(server_id)?;
        let snap = arc.lock().unwrap().inspector_snapshot();
        Some(snap)
    }

    pub fn raw_log(&self, server_id: &str, limit: usize) -> Vec<RawIrcEntry> {
        let Some(arc) = self.get_server(server_id) else {
            return Vec::new();
        };
        let rt = arc.lock().unwrap();
        let take = limit.min(rt.raw_log.len());
        let skip = rt.raw_log.len().saturating_sub(take);
        rt.raw_log.iter().skip(skip).cloned().collect()
    }

    pub fn search_history(&self, query: &HistoryQuery) -> Vec<HistorySearchHit> {
        self.shared.storage.search_messages(query).unwrap_or_default()
    }
}

impl Drop for RelaypointEngine {
    fn drop(&mut self) {
        let map = self.shared.servers.read().unwrap().clone();
        for arc in map.values() {
            let tx = {
                let mut rt = arc.lock().unwrap();
                rt.user_disconnected = true;
                rt.conn_tx.take()
            };
            if let Some(tx) = tx {
                let _ = tx.send(ConnectionControl::Disconnect(Some("Relaypoint closing".into())));
            }
        }
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let _ = self.shared.db_tx.send(DbWriteOp::Flush(tx));
        let _ = rx.recv_timeout(Duration::from_millis(500));
    }
}

fn hydrate_chat_message(
    sm: StoredMessage,
    reactions_map: &HashMap<String, Vec<StoredReaction>>,
) -> ChatMessage {
    let mut grouped_reactions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(msgid) = &sm.msgid {
        if let Some(list) = reactions_map.get(msgid) {
            for r in list {
                grouped_reactions
                    .entry(r.emoji.clone())
                    .or_default()
                    .push(r.sender_nick.clone());
            }
        }
    }
    let reactions = grouped_reactions
        .into_iter()
        .map(|(emoji, nicks)| ReactionSummary { emoji, nicks })
        .collect();

    ChatMessage {
        id: sm.id,
        server_id: sm.server_id,
        buffer_name: sm.buffer_name,
        msgid: sm.msgid,
        reply_to_msgid: sm.reply_to_msgid,
        reply_preview_nick: None,
        reply_preview_text: None,
        timestamp_ms: sm.timestamp_ms,
        kind: MessageKind::from_storage(&sm.kind),
        sender_nick: sm.sender_nick,
        sender_prefixes: sm.sender_prefixes,
        sender_account: sm.sender_account,
        content: sm.content,
        tags: sm.tags,
        is_highlight: sm.is_highlight,
        is_self: sm.is_echo,
        redacted: sm.redacted,
        redacted_reason: sm.redacted_reason,
        reactions,
        standard_reply_level: None,
    }
}

fn sanitize_nick(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '[' | ']' | '^'))
        .take(16)
        .collect();
    if cleaned.is_empty() {
        "relayuser".to_string()
    } else {
        cleaned
    }
}

fn normalize_keywords(keywords: Vec<String>) -> Vec<String> {
    let mut seen = Vec::new();
    for k in keywords {
        let trimmed = k.trim().to_string();
        if !trimmed.is_empty() && !seen.iter().any(|x: &String| x.eq_ignore_ascii_case(&trimmed)) {
            seen.push(trimmed);
        }
    }
    seen
}

fn extract_highlight_keywords(prefs_json: &str) -> Vec<String> {
    serde_json::from_str::<serde_json::Value>(prefs_json)
        .ok()
        .and_then(|v| {
            v.get("highlightKeywords")?
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect()
                })
        })
        .map(normalize_keywords)
        .unwrap_or_default()
}
