use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use relaypoint_core::{
    build_custom_tls_connector, BufferHistoryPage, BufferHistoryQuery, BufferKind, BufferSnapshot,
    DispatchResult, EngineCommand, EngineEvent, EngineSnapshot, RawIrcEntry, ReactionSummary,
    RemoteConfig, RemoteConnectionState, RemoteStatusSnapshot, RemoteTestResult,
    ServerInspectorSnapshot, TlsInspectorInfo, WakeCallbackFn,
};
use relaypoint_storage::{HistoryQuery, HistorySearchHit};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::{Error as WsError, Message as WsMessage};
use tokio_tungstenite::WebSocketStream;
use url::Url;

use crate::protocol::{
    is_tailscale_or_loopback_host, ClientFrame, RemoteQuery, RemoteQueryResult, ServerFrame,
    PROTOCOL_VERSION,
};
use crate::tls::normalize_remote_ws_url;

const MAX_OUTBOX_EVENTS: usize = 16_384;
const MAX_CACHED_RAW_ENTRIES: usize = 4_000;
const MAX_CACHED_MESSAGES_PER_BUFFER: usize = 2_000;

#[derive(Clone, Copy)]
struct WakeTarget {
    cb: Option<WakeCallbackFn>,
    user_data: usize,
}

impl WakeTarget {
    fn invoke(self) {
        if let Some(cb) = self.cb {
            // SAFETY: Caller guarantees `user_data` remains valid until `RemoteEngineClient` is dropped.
            unsafe {
                cb(self.user_data as *mut std::ffi::c_void);
            }
        }
    }
}

enum PendingReply {
    Command(oneshot::Sender<DispatchResult>),
    Query(oneshot::Sender<RemoteQueryResult>),
}

#[allow(clippy::large_enum_variant)]
enum OutboundAction {
    Frame(ClientFrame),
    ReconnectNow,
    Shutdown,
}

struct RemoteClientInner {
    config: RemoteConfig,
    status: RwLock<RemoteStatusSnapshot>,
    cached_snapshot: RwLock<EngineSnapshot>,
    cached_inspectors: RwLock<HashMap<String, ServerInspectorSnapshot>>,
    cached_raw_logs: RwLock<HashMap<String, VecDeque<RawIrcEntry>>>,
    outbox: Mutex<VecDeque<EngineEvent>>,
    wake: WakeTarget,
    pending_reqs: Mutex<HashMap<u64, PendingReply>>,
    next_req_id: AtomicU64,
    last_session_id: RwLock<Option<String>>,
    last_seq: AtomicU64,
    subscribe_raw_log: AtomicBool,
    active_buffer: RwLock<Option<(String, String)>>,
    cmd_tx: mpsc::UnboundedSender<OutboundAction>,
}

impl RemoteClientInner {
    fn emit(&self, event: EngineEvent) {
        let should_wake = {
            let mut q = self.outbox.lock().unwrap();
            if q.len() >= MAX_OUTBOX_EVENTS {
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

    fn set_status(&self, updater: impl FnOnce(&mut RemoteStatusSnapshot)) {
        let snap = {
            let mut guard = self.status.write().unwrap();
            updater(&mut guard);
            guard.clone()
        };
        self.emit(EngineEvent::RemoteStatusChanged { status: snap });
    }

    fn fail_all_pending(&self, reason: &str) {
        let mut map = self.pending_reqs.lock().unwrap();
        for (_, pending) in map.drain() {
            if let PendingReply::Command(tx) = pending {
                let _ = tx.send(DispatchResult {
                    ok: false,
                    error: Some(reason.to_string()),
                    server_id: None,
                });
            }
        }
    }
}

/// Remote WebSocket client mirroring the `RelaypointEngine` FFI interface over Tailscale/TLS.
pub struct RemoteEngineClient {
    inner: Arc<RemoteClientInner>,
    runtime: Option<tokio::runtime::Runtime>,
}

impl RemoteEngineClient {
    pub fn new(
        config: RemoteConfig,
        wake_cb: Option<WakeCallbackFn>,
        user_data: *mut std::ffi::c_void,
    ) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| format!("Failed creating remote Tokio runtime: {e}"))?;

        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let initial_status = RemoteStatusSnapshot {
            state: RemoteConnectionState::Connecting,
            url: config.url.clone(),
            rtt_ms: None,
            daemon_version: None,
            connected_clients: None,
            last_error: None,
            tls_verified: None,
            observed_fingerprint: None,
            last_sync_ms: None,
        };

        let inner = Arc::new(RemoteClientInner {
            config,
            status: RwLock::new(initial_status),
            cached_snapshot: RwLock::new(EngineSnapshot {
                servers: Vec::new(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                preferences_json: None,
            }),
            cached_inspectors: RwLock::new(HashMap::new()),
            cached_raw_logs: RwLock::new(HashMap::new()),
            outbox: Mutex::new(VecDeque::new()),
            wake: WakeTarget {
                cb: wake_cb,
                user_data: user_data as usize,
            },
            pending_reqs: Mutex::new(HashMap::new()),
            next_req_id: AtomicU64::new(1),
            last_session_id: RwLock::new(None),
            last_seq: AtomicU64::new(0),
            subscribe_raw_log: AtomicBool::new(false),
            active_buffer: RwLock::new(None),
            cmd_tx,
        });

        let bg_inner = inner.clone();
        runtime.spawn(async move {
            run_remote_supervisor(bg_inner, cmd_rx).await;
        });

        Ok(Self {
            inner,
            runtime: Some(runtime),
        })
    }

    pub fn dispatch(&self, cmd: EngineCommand) -> DispatchResult {
        match &cmd {
            EngineCommand::ReconnectRemote => {
                let _ = self.inner.cmd_tx.send(OutboundAction::ReconnectNow);
                return DispatchResult {
                    ok: true,
                    error: None,
                    server_id: None,
                };
            }
            EngineCommand::SetRawLogSubscription { enabled } => {
                self.inner
                    .subscribe_raw_log
                    .store(*enabled, Ordering::SeqCst);
                let _ = self.inner.cmd_tx.send(OutboundAction::Frame(
                    ClientFrame::SetRawLogSubscription { enabled: *enabled },
                ));
                return DispatchResult {
                    ok: true,
                    error: None,
                    server_id: None,
                };
            }
            EngineCommand::MarkBufferRead {
                server_id,
                buffer_name,
            } => {
                *self.inner.active_buffer.write().unwrap() =
                    Some((server_id.clone(), buffer_name.clone()));
            }
            EngineCommand::ClearRawLog { server_id } => {
                self.inner
                    .cached_raw_logs
                    .write()
                    .unwrap()
                    .remove(server_id);
            }
            _ => {}
        }

        if self.inner.status.read().unwrap().state != RemoteConnectionState::Connected {
            return DispatchResult {
                ok: false,
                error: Some("Not connected to remote Relaypoint daemon".into()),
                server_id: None,
            };
        }

        let req_id = self.inner.next_req_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.inner
            .pending_reqs
            .lock()
            .unwrap()
            .insert(req_id, PendingReply::Command(tx));

        if self
            .inner
            .cmd_tx
            .send(OutboundAction::Frame(ClientFrame::Command {
                req_id,
                command: cmd,
            }))
            .is_err()
        {
            self.inner.pending_reqs.lock().unwrap().remove(&req_id);
            return DispatchResult {
                ok: false,
                error: Some("Remote worker channel closed".into()),
                server_id: None,
            };
        }

        match self.wait_reply(rx, Duration::from_secs(5)) {
            Ok(res) => res,
            Err(err) => {
                self.inner.pending_reqs.lock().unwrap().remove(&req_id);
                DispatchResult {
                    ok: false,
                    error: Some(err),
                    server_id: None,
                }
            }
        }
    }

    pub fn drain_events(&self, max_events: usize) -> Vec<EngineEvent> {
        let mut q = self.inner.outbox.lock().unwrap();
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
        self.inner.cached_snapshot.read().unwrap().clone()
    }

    pub fn server_inspector(&self, server_id: &str) -> Option<ServerInspectorSnapshot> {
        if let Some(found) = self
            .inner
            .cached_inspectors
            .read()
            .unwrap()
            .get(server_id)
            .cloned()
        {
            return Some(found);
        }
        if self.inner.status.read().unwrap().state != RemoteConnectionState::Connected {
            return None;
        }
        if let Ok(RemoteQueryResult::ServerInspector { inspector }) = self.send_query(
            RemoteQuery::ServerInspector {
                server_id: server_id.to_string(),
            },
            Duration::from_secs(3),
        ) {
            if let Some(ref insp) = inspector {
                self.inner
                    .cached_inspectors
                    .write()
                    .unwrap()
                    .insert(server_id.to_string(), insp.clone());
            }
            return inspector;
        }
        None
    }

    pub fn raw_log(&self, server_id: &str, limit: usize) -> Vec<RawIrcEntry> {
        {
            let guard = self.inner.cached_raw_logs.read().unwrap();
            if let Some(q) = guard.get(server_id) {
                if !q.is_empty() {
                    let take = limit.min(q.len());
                    let skip = q.len().saturating_sub(take);
                    return q.iter().skip(skip).cloned().collect();
                }
            }
        }
        if self.inner.status.read().unwrap().state != RemoteConnectionState::Connected {
            return Vec::new();
        }
        if let Ok(RemoteQueryResult::RawLog { entries }) = self.send_query(
            RemoteQuery::RawLog {
                server_id: server_id.to_string(),
                limit,
            },
            Duration::from_secs(3),
        ) {
            let mut guard = self.inner.cached_raw_logs.write().unwrap();
            let q = guard.entry(server_id.to_string()).or_default();
            *q = entries.iter().cloned().collect();
            return entries;
        }
        Vec::new()
    }

    pub fn search_history(&self, query: &HistoryQuery) -> Vec<HistorySearchHit> {
        if self.inner.status.read().unwrap().state != RemoteConnectionState::Connected {
            return Vec::new();
        }
        match self.send_query(
            RemoteQuery::SearchHistory {
                query: query.clone(),
            },
            Duration::from_secs(10),
        ) {
            Ok(RemoteQueryResult::SearchHistory { hits }) => hits,
            _ => Vec::new(),
        }
    }

    pub fn load_buffer_history(&self, query: &BufferHistoryQuery) -> BufferHistoryPage {
        if self.inner.status.read().unwrap().state != RemoteConnectionState::Connected {
            return BufferHistoryPage {
                server_id: query.server_id.clone(),
                buffer_name: query.buffer_name.clone(),
                messages: Vec::new(),
                has_more: false,
            };
        }
        match self.send_query(
            RemoteQuery::BufferHistory {
                query: query.clone(),
            },
            Duration::from_secs(10),
        ) {
            Ok(RemoteQueryResult::BufferHistory { page }) => page,
            _ => BufferHistoryPage {
                server_id: query.server_id.clone(),
                buffer_name: query.buffer_name.clone(),
                messages: Vec::new(),
                has_more: false,
            },
        }
    }

    pub fn remote_status(&self) -> RemoteStatusSnapshot {
        self.inner.status.read().unwrap().clone()
    }

    fn send_query(&self, query: RemoteQuery, timeout: Duration) -> Result<RemoteQueryResult, String> {
        let req_id = self.inner.next_req_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.inner
            .pending_reqs
            .lock()
            .unwrap()
            .insert(req_id, PendingReply::Query(tx));

        if self
            .inner
            .cmd_tx
            .send(OutboundAction::Frame(ClientFrame::Query { req_id, query }))
            .is_err()
        {
            self.inner.pending_reqs.lock().unwrap().remove(&req_id);
            return Err("Remote worker channel closed".into());
        }

        match self.wait_reply(rx, timeout) {
            Ok(res) => Ok(res),
            Err(err) => {
                self.inner.pending_reqs.lock().unwrap().remove(&req_id);
                Err(err)
            }
        }
    }

    fn wait_reply<T>(&self, mut rx: oneshot::Receiver<T>, timeout: Duration) -> Result<T, String> {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let _ = handle;
            let deadline = Instant::now() + timeout;
            loop {
                match rx.try_recv() {
                    Ok(v) => return Ok(v),
                    Err(oneshot::error::TryRecvError::Closed) => {
                        return Err("Remote request cancelled".into());
                    }
                    Err(oneshot::error::TryRecvError::Empty) => {
                        if Instant::now() >= deadline {
                            return Err("Remote request timed out".into());
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            }
        }
        let Some(rt) = &self.runtime else {
            return Err("Remote runtime stopped".into());
        };
        rt.block_on(async move {
            tokio::time::timeout(timeout, rx)
                .await
                .map_err(|_| "Remote request timed out".to_string())?
                .map_err(|_| "Remote request cancelled".to_string())
        })
    }
}

impl Drop for RemoteEngineClient {
    fn drop(&mut self) {
        let _ = self.inner.cmd_tx.send(OutboundAction::Shutdown);
        if let Some(rt) = self.runtime.take() {
            rt.shutdown_timeout(Duration::from_millis(300));
        }
    }
}

/// Performs an ephemeral connectivity + auth + RTT check against a remote daemon.
pub fn test_remote_connection(config: &RemoteConfig) -> RemoteTestResult {
    let url = match validate_remote_url(config) {
        Ok(u) => u,
        Err(err) => {
            return RemoteTestResult {
                ok: false,
                error: Some(err),
                daemon_version: None,
                rtt_ms: None,
                tls_verified: None,
                observed_fingerprint: None,
                server_count: None,
            };
        }
    };

    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return RemoteTestResult {
            ok: false,
            error: Some("Failed creating Tokio runtime for connection test".into()),
            daemon_version: None,
            rtt_ms: None,
            tls_verified: None,
            observed_fingerprint: None,
            server_count: None,
        };
    };

    rt.block_on(async move {
        let observed_tls = Arc::new(Mutex::new(TlsInspectorInfo::default()));
        let res = tokio::time::timeout(
            Duration::from_secs(8),
            run_test_handshake(&url, config, observed_tls.clone()),
        )
        .await;
        let tls_info = observed_tls.lock().unwrap().clone();
        match res {
            Ok(Ok(mut ok)) => {
                ok.tls_verified = if url.scheme() == "wss" {
                    Some(tls_info.verified)
                } else {
                    None
                };
                ok.observed_fingerprint = tls_info.observed_fingerprint;
                ok
            }
            Ok(Err(err)) => RemoteTestResult {
                ok: false,
                error: Some(err),
                daemon_version: None,
                rtt_ms: None,
                tls_verified: if url.scheme() == "wss" {
                    Some(tls_info.verified)
                } else {
                    None
                },
                observed_fingerprint: tls_info.observed_fingerprint,
                server_count: None,
            },
        Err(_) => RemoteTestResult {
                ok: false,
                error: Some("Connection timed out after 8s".into()),
                daemon_version: None,
                rtt_ms: None,
                tls_verified: if url.scheme() == "wss" {
                    Some(tls_info.verified)
                } else {
                    None
                },
                observed_fingerprint: tls_info.observed_fingerprint,
                server_count: None,
            },
        }
    })
}

/// Checks `/v1/health` on a running local or remote daemon endpoint and returns the JSON body.
pub fn check_remote_health(connect_addr: &str, use_tls: bool) -> Result<String, String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Failed creating runtime: {e}"))?;

    let addr = connect_addr.to_string();
    rt.block_on(async move {
        let tcp = tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(&addr))
            .await
            .map_err(|_| format!("Timed out connecting to {addr}"))?
            .map_err(|e| format!("Failed connecting to {addr}: {e}"))?;

        let req = format!(
            "GET /v1/health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
        );

        let raw_resp = if use_tls {
            let host_only = addr
                .rsplit_once(':')
                .map(|(h, _)| h)
                .unwrap_or("127.0.0.1")
                .trim_matches(|c| c == '[' || c == ']');
            let observed = Arc::new(Mutex::new(TlsInspectorInfo::default()));
            let connector = build_custom_tls_connector(false, None, observed)?;
            let server_name = ServerName::try_from(host_only.to_string())
                .map_err(|_| format!("Invalid host '{host_only}'"))?;
            let mut tls = connector
                .connect(server_name, tcp)
                .await
                .map_err(|e| format!("TLS connect failed: {e}"))?;
            tls.write_all(req.as_bytes())
                .await
                .map_err(|e| format!("Write failed: {e}"))?;
            let mut buf = Vec::new();
            let _ = tls.read_to_end(&mut buf).await;
            String::from_utf8_lossy(&buf).into_owned()
        } else {
            let mut tcp = tcp;
            tcp.write_all(req.as_bytes())
                .await
                .map_err(|e| format!("Write failed: {e}"))?;
            let mut buf = Vec::new();
            let _ = tcp.read_to_end(&mut buf).await;
            String::from_utf8_lossy(&buf).into_owned()
        };

        let (_, json_body) = raw_resp
            .split_once("\r\n\r\n")
            .ok_or_else(|| "Malformed HTTP response from daemon".to_string())?;
        Ok::<String, String>(json_body.to_string())
    })
}

async fn run_test_handshake(
    url: &Url,
    config: &RemoteConfig,
    observed_tls: Arc<Mutex<TlsInspectorInfo>>,
) -> Result<RemoteTestResult, String> {
    let (host, port, use_tls) = url_endpoint(url)?;
    let addr = format!("{host}:{port}");
    let tcp = TcpStream::connect(&addr)
        .await
        .map_err(|e| format!("TCP connect to {addr} failed: {e}"))?;
    let _ = tcp.set_nodelay(true);

    let req = build_ws_request(url, &config.auth_token)?;
    if use_tls {
        let connector = build_custom_tls_connector(
            config.verify_tls,
            config.cert_fingerprint_sha256.clone(),
            observed_tls,
        )?;
        let server_name = ServerName::try_from(host.clone())
            .map_err(|_| format!("Invalid TLS host name '{host}'"))?;
        let tls_stream = connector
            .connect(server_name, tcp)
            .await
            .map_err(|e| format!("TLS handshake failed: {e}"))?;
        let (ws, _) = tokio_tungstenite::client_async(req, tls_stream)
            .await
            .map_err(format_ws_connect_err)?;
        finish_test_ws(ws).await
    } else {
        let (ws, _) = tokio_tungstenite::client_async(req, tcp)
            .await
            .map_err(format_ws_connect_err)?;
        finish_test_ws(ws).await
    }
}

async fn finish_test_ws<S: AsyncRead + AsyncWrite + Unpin>(
    mut ws: WebSocketStream<S>,
) -> Result<RemoteTestResult, String> {
    let hello = ClientFrame::Hello {
        protocol_version: PROTOCOL_VERSION,
        client_name: "Relaypoint Connection Test".into(),
        resume_session_id: None,
        resume_seq: None,
        subscribe_raw_log: false,
        snapshot_messages_per_buffer: Some(20),
    };
    let hello_txt = serde_json::to_string(&hello).map_err(|e| e.to_string())?;
    ws.send(WsMessage::Text(hello_txt.into()))
        .await
        .map_err(|e| format!("Failed sending hello: {e}"))?;

    while let Some(item) = ws.next().await {
        let msg = item.map_err(|e| format!("WebSocket read error: {e}"))?;
        let WsMessage::Text(txt) = msg else {
            continue;
        };
        let frame: ServerFrame =
            serde_json::from_str(&txt).map_err(|e| format!("Invalid daemon response: {e}"))?;
        match frame {
            ServerFrame::HelloOk { daemon_info, .. } => {
                let daemon_version = Some(daemon_info.version);
                let server_count = Some(daemon_info.server_count);
                let ping = ClientFrame::Ping {
                    ts_ms: Utc::now().timestamp_millis(),
                };
                let ping_txt = serde_json::to_string(&ping).map_err(|e| e.to_string())?;
                let started = Instant::now();
                ws.send(WsMessage::Text(ping_txt.into()))
                    .await
                    .map_err(|e| format!("Failed sending ping: {e}"))?;
                while let Some(pong_item) = ws.next().await {
                    if let Ok(WsMessage::Text(p_txt)) = pong_item {
                        if let Ok(ServerFrame::Pong { .. }) = serde_json::from_str(&p_txt) {
                            let rtt_ms = started.elapsed().as_millis() as u64;
                            let _ = ws.send(WsMessage::Close(None)).await;
                            return Ok(RemoteTestResult {
                                ok: true,
                                error: None,
                                daemon_version,
                                rtt_ms: Some(rtt_ms),
                                tls_verified: None,
                                observed_fingerprint: None,
                                server_count,
                            });
                        }
                    }
                }
                break;
            }
            ServerFrame::HelloErr { message, .. } => {
                return Err(message);
            }
            _ => {}
        }
    }
    Err("Daemon closed connection before completing handshake".into())
}

fn validate_remote_url(config: &RemoteConfig) -> Result<Url, String> {
    let url = normalize_remote_ws_url(&config.url)?;
    if url.scheme() == "ws" {
        let host = url.host_str().unwrap_or("");
        if !is_tailscale_or_loopback_host(host) && !config.allow_insecure_ws {
            return Err(format!(
                "Plain ws:// is only allowed for Tailscale (100.64.0.0/10, *.ts.net) or localhost; use wss:// for '{host}' or explicitly enable allowInsecureWs"
            ));
        }
    }
    Ok(url)
}

fn url_endpoint(url: &Url) -> Result<(String, u16, bool), String> {
    let use_tls = url.scheme() == "wss";
    let host = url
        .host_str()
        .ok_or_else(|| "Remote URL is missing host".to_string())?
        .to_string();
    let port = url
        .port_or_known_default()
        .ok_or_else(|| "Remote URL is missing port".to_string())?;
    Ok((host, port, use_tls))
}

fn build_ws_request(
    url: &Url,
    auth_token: &str,
) -> Result<tokio_tungstenite::tungstenite::handshake::client::Request, String> {
    let mut req = url
        .as_str()
        .into_client_request()
        .map_err(|e| format!("Invalid WebSocket request: {e}"))?;
    let trimmed = auth_token.trim();
    if !trimmed.is_empty() {
        let header_val = HeaderValue::from_str(&format!("Bearer {trimmed}"))
            .map_err(|e| format!("Invalid bearer token characters: {e}"))?;
        req.headers_mut().insert("Authorization", header_val);
    }
    Ok(req)
}

fn format_ws_connect_err(err: WsError) -> String {
    match err {
        WsError::Http(resp) if resp.status() == StatusCode::UNAUTHORIZED => {
            "Authentication failed (401 Unauthorized) — verify your bearer token".to_string()
        }
        WsError::Http(resp) => {
            format!("Remote server rejected upgrade with HTTP {}", resp.status())
        }
        other => format!("WebSocket handshake failed: {other}"),
    }
}

async fn run_remote_supervisor(
    inner: Arc<RemoteClientInner>,
    mut cmd_rx: mpsc::UnboundedReceiver<OutboundAction>,
) {
    let url = match validate_remote_url(&inner.config) {
        Ok(u) => u,
        Err(err) => {
            inner.set_status(|s| {
                s.state = RemoteConnectionState::Error;
                s.last_error = Some(err);
            });
            while let Some(action) = cmd_rx.recv().await {
                if matches!(action, OutboundAction::Shutdown) {
                    return;
                }
            }
            return;
        }
    };

    let backoff_steps = [0u64, 1, 2, 4, 8, 15, 30];
    let mut attempt = 0usize;

    loop {
        if attempt > 0 {
            let secs = backoff_steps[attempt.min(backoff_steps.len() - 1)];
            inner.set_status(|s| {
                s.state = RemoteConnectionState::Reconnecting;
            });
            let sleep = tokio::time::sleep(Duration::from_secs(secs));
            tokio::pin!(sleep);
            loop {
                tokio::select! {
                    _ = &mut sleep => break,
                    action = cmd_rx.recv() => {
                        match action {
                            Some(OutboundAction::ReconnectNow) => break,
                            Some(OutboundAction::Shutdown) | None => return,
                            Some(OutboundAction::Frame(_)) => {}
                        }
                    }
                }
            }
        }

        inner.set_status(|s| {
            s.state = RemoteConnectionState::Connecting;
            s.last_error = None;
        });

        let observed_tls = Arc::new(Mutex::new(TlsInspectorInfo::default()));
        let outcome = connect_and_run_once(&url, &inner, &mut cmd_rx, observed_tls.clone()).await;

        let tls_snap = observed_tls.lock().unwrap().clone();
        inner.fail_all_pending("Disconnected from remote daemon");

        match outcome {
            SessionOutcome::Shutdown => {
                inner.set_status(|s| {
                    s.state = RemoteConnectionState::Disconnected;
                });
                return;
            }
            SessionOutcome::AuthFailed(err) => {
                inner.set_status(|s| {
                    s.state = RemoteConnectionState::AuthFailed;
                    s.last_error = Some(err);
                    if url.scheme() == "wss" {
                        s.tls_verified = Some(tls_snap.verified);
                        s.observed_fingerprint = tls_snap.observed_fingerprint.clone();
                    }
                });
                // Wait until explicit ReconnectNow or Shutdown instead of hammering 401
                loop {
                    match cmd_rx.recv().await {
                        Some(OutboundAction::ReconnectNow) => {
                            attempt = 0;
                            break;
                        }
                        Some(OutboundAction::Shutdown) | None => return,
                        Some(OutboundAction::Frame(_)) => {}
                    }
                }
            }
            SessionOutcome::Disconnected { was_connected, error } => {
                if was_connected {
                    attempt = 1;
                } else {
                    attempt = (attempt + 1).min(backoff_steps.len() - 1);
                }
                inner.set_status(|s| {
                    s.state = RemoteConnectionState::Reconnecting;
                    s.last_error = error;
                    if url.scheme() == "wss" {
                        s.tls_verified = Some(tls_snap.verified);
                        s.observed_fingerprint = tls_snap.observed_fingerprint.clone();
                    }
                });
            }
        }
    }
}

enum SessionOutcome {
    Shutdown,
    AuthFailed(String),
    Disconnected {
        was_connected: bool,
        error: Option<String>,
    },
}

async fn connect_and_run_once(
    url: &Url,
    inner: &Arc<RemoteClientInner>,
    cmd_rx: &mut mpsc::UnboundedReceiver<OutboundAction>,
    observed_tls: Arc<Mutex<TlsInspectorInfo>>,
) -> SessionOutcome {
    let (host, port, use_tls) = match url_endpoint(url) {
        Ok(v) => v,
        Err(e) => {
            return SessionOutcome::Disconnected {
                was_connected: false,
                error: Some(e),
            };
        }
    };

    let addr = format!("{host}:{port}");
    let tcp = match tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(&addr)).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(e)) => {
            return SessionOutcome::Disconnected {
                was_connected: false,
                error: Some(format!("TCP connect to {addr} failed: {e}")),
            };
        }
        Err(_) => {
            return SessionOutcome::Disconnected {
                was_connected: false,
                error: Some(format!("TCP connect to {addr} timed out")),
            };
        }
    };
    let _ = tcp.set_nodelay(true);

    let req = match build_ws_request(url, &inner.config.auth_token) {
        Ok(r) => r,
        Err(e) => return SessionOutcome::AuthFailed(e),
    };

    inner.set_status(|s| {
        s.state = RemoteConnectionState::Authenticating;
    });

    if use_tls {
        let connector = match build_custom_tls_connector(
            inner.config.verify_tls,
            inner.config.cert_fingerprint_sha256.clone(),
            observed_tls.clone(),
        ) {
            Ok(c) => c,
            Err(e) => {
                return SessionOutcome::Disconnected {
                    was_connected: false,
                    error: Some(e),
                };
            }
        };
        let server_name = match ServerName::try_from(host) {
            Ok(sn) => sn,
            Err(_) => {
                return SessionOutcome::Disconnected {
                    was_connected: false,
                    error: Some("Invalid TLS host name".into()),
                };
            }
        };
        let tls_stream = match tokio::time::timeout(
            Duration::from_secs(10),
            connector.connect(server_name, tcp),
        )
        .await
        {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                return SessionOutcome::Disconnected {
                    was_connected: false,
                    error: Some(format!("TLS handshake failed: {e}")),
                };
            }
            Err(_) => {
                return SessionOutcome::Disconnected {
                    was_connected: false,
                    error: Some("TLS handshake timed out".into()),
                };
            }
        };

        match tokio_tungstenite::client_async(req, tls_stream).await {
            Ok((ws, _)) => run_ws_loop(ws, true, inner, cmd_rx, &observed_tls).await,
            Err(WsError::Http(resp)) if resp.status() == StatusCode::UNAUTHORIZED => {
                SessionOutcome::AuthFailed(
                    "Authentication failed (401 Unauthorized) — check bearer token".into(),
                )
            }
            Err(e) => SessionOutcome::Disconnected {
                was_connected: false,
                error: Some(format_ws_connect_err(e)),
            },
        }
    } else {
        match tokio_tungstenite::client_async(req, tcp).await {
            Ok((ws, _)) => run_ws_loop(ws, false, inner, cmd_rx, &observed_tls).await,
            Err(WsError::Http(resp)) if resp.status() == StatusCode::UNAUTHORIZED => {
                SessionOutcome::AuthFailed(
                    "Authentication failed (401 Unauthorized) — check bearer token".into(),
                )
            }
            Err(e) => SessionOutcome::Disconnected {
                was_connected: false,
                error: Some(format_ws_connect_err(e)),
            },
        }
    }
}

async fn run_ws_loop<S: AsyncRead + AsyncWrite + Unpin>(
    ws: WebSocketStream<S>,
    use_tls: bool,
    inner: &Arc<RemoteClientInner>,
    cmd_rx: &mut mpsc::UnboundedReceiver<OutboundAction>,
    observed_tls: &Arc<Mutex<TlsInspectorInfo>>,
) -> SessionOutcome {
    let (mut ws_tx, mut ws_rx) = ws.split();

    let resume_session_id = inner.last_session_id.read().unwrap().clone();
    let resume_seq = resume_session_id
        .as_ref()
        .map(|_| inner.last_seq.load(Ordering::SeqCst));
    let client_name = inner
        .config
        .client_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Relaypoint Desktop")
        .to_string();

    let hello = ClientFrame::Hello {
        protocol_version: PROTOCOL_VERSION,
        client_name,
        resume_session_id,
        resume_seq,
        subscribe_raw_log: inner.subscribe_raw_log.load(Ordering::SeqCst),
        snapshot_messages_per_buffer: None,
    };
    let Ok(hello_txt) = serde_json::to_string(&hello) else {
        return SessionOutcome::Disconnected {
            was_connected: false,
            error: Some("Failed encoding hello frame".into()),
        };
    };
    if ws_tx.send(WsMessage::Text(hello_txt.into())).await.is_err() {
        return SessionOutcome::Disconnected {
            was_connected: false,
            error: Some("Failed sending hello frame".into()),
        };
    }

    // Await HelloOk
    let hello_resp = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(item) = ws_rx.next().await {
            match item {
                Ok(WsMessage::Text(txt)) => {
                    if let Ok(frame) = serde_json::from_str::<ServerFrame>(&txt) {
                        return Ok(frame);
                    }
                }
                Ok(WsMessage::Close(_)) | Err(_) => break,
                _ => {}
            }
        }
        Err("Connection closed before HelloOk".to_string())
    })
    .await;

    let (session_id, current_seq, resumed, snapshot, daemon_info) = match hello_resp {
        Ok(Ok(ServerFrame::HelloOk {
            session_id,
            current_seq,
            resumed,
            snapshot,
            daemon_info,
            ..
        })) => (session_id, current_seq, resumed, snapshot, daemon_info),
        Ok(Ok(ServerFrame::HelloErr { code, message })) => {
            if code == "unauthorized" {
                return SessionOutcome::AuthFailed(message);
            }
            return SessionOutcome::Disconnected {
                was_connected: false,
                error: Some(message),
            };
        }
        Ok(Ok(_)) => {
            return SessionOutcome::Disconnected {
                was_connected: false,
                error: Some("Unexpected frame before HelloOk".into()),
            };
        }
        Ok(Err(e)) => {
            return SessionOutcome::Disconnected {
                was_connected: false,
                error: Some(e),
            };
        }
        Err(_) => {
            return SessionOutcome::Disconnected {
                was_connected: false,
                error: Some("Timed out waiting for daemon HelloOk".into()),
            };
        }
    };

    *inner.last_session_id.write().unwrap() = Some(session_id);
    inner.last_seq.store(current_seq, Ordering::SeqCst);

    if let Some(snap) = snapshot {
        apply_snapshot_to_cache(inner, &snap);
        inner.emit(EngineEvent::SessionHydrated { snapshot: snap });
    } else if !resumed {
        let snap = inner.cached_snapshot.read().unwrap().clone();
        inner.emit(EngineEvent::SessionHydrated { snapshot: snap });
    }

    let active_opt = { inner.active_buffer.read().unwrap().clone() };
    if let Some((srv_id, buf_name)) = active_opt {
        let active_frame = ClientFrame::SetActiveBuffer {
            server_id: Some(srv_id),
            buffer_name: Some(buf_name),
        };
        if let Ok(txt) = serde_json::to_string(&active_frame) {
            let _ = ws_tx.send(WsMessage::Text(txt.into())).await;
        }
    }

    let tls_snap = observed_tls.lock().unwrap().clone();
    inner.set_status(|s| {
        s.state = RemoteConnectionState::Connected;
        s.daemon_version = Some(daemon_info.version.clone());
        s.connected_clients = Some(daemon_info.connected_clients);
        s.last_error = None;
        s.last_sync_ms = Some(Utc::now().timestamp_millis());
        if use_tls {
            s.tls_verified = Some(tls_snap.verified);
            s.observed_fingerprint = tls_snap.observed_fingerprint.clone();
        }
    });

    let mut ping_interval = tokio::time::interval(Duration::from_secs(15));
    ping_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut pending_ping_sent: Option<Instant> = None;

    loop {
        tokio::select! {
            _ = ping_interval.tick() => {
                if let Some(sent_at) = pending_ping_sent {
                    if sent_at.elapsed() > Duration::from_secs(10) {
                        return SessionOutcome::Disconnected {
                            was_connected: true,
                            error: Some("Remote daemon ping timed out".into()),
                        };
                    }
                } else {
                    let ping = ClientFrame::Ping { ts_ms: Utc::now().timestamp_millis() };
                    if let Ok(txt) = serde_json::to_string(&ping) {
                        if ws_tx.send(WsMessage::Text(txt.into())).await.is_err() {
                            return SessionOutcome::Disconnected {
                                was_connected: true,
                                error: Some("WebSocket write failed during ping".into()),
                            };
                        }
                        pending_ping_sent = Some(Instant::now());
                    }
                }
            }
            action = cmd_rx.recv() => {
                match action {
                    Some(OutboundAction::Frame(frame)) => {
                        if let Ok(txt) = serde_json::to_string(&frame) {
                            if ws_tx.send(WsMessage::Text(txt.into())).await.is_err() {
                                return SessionOutcome::Disconnected {
                                    was_connected: true,
                                    error: Some("WebSocket write failed".into()),
                                };
                            }
                        }
                    }
                    Some(OutboundAction::ReconnectNow) => {
                        let _ = ws_tx.send(WsMessage::Close(None)).await;
                        return SessionOutcome::Disconnected {
                            was_connected: true,
                            error: None,
                        };
                    }
                    Some(OutboundAction::Shutdown) | None => {
                        let _ = ws_tx.send(WsMessage::Close(None)).await;
                        return SessionOutcome::Shutdown;
                    }
                }
            }
            ws_item = ws_rx.next() => {
                match ws_item {
                    Some(Ok(WsMessage::Text(txt))) => {
                        let Ok(frame) = serde_json::from_str::<ServerFrame>(&txt) else {
                            continue;
                        };
                        match frame {
                            ServerFrame::Event { seq, event } => {
                                if seq > 0 {
                                    inner.last_seq.store(seq, Ordering::SeqCst);
                                }
                                apply_event_to_cache(inner, &event);
                                inner.emit(event);
                                let mut st = inner.status.write().unwrap();
                                st.last_sync_ms = Some(Utc::now().timestamp_millis());
                            }
                            ServerFrame::CommandResult { req_id, result } => {
                                if let Some(PendingReply::Command(tx)) = inner.pending_reqs.lock().unwrap().remove(&req_id) {
                                    let _ = tx.send(result);
                                }
                            }
                            ServerFrame::QueryResult { req_id, result } => {
                                if let Some(PendingReply::Query(tx)) = inner.pending_reqs.lock().unwrap().remove(&req_id) {
                                    let _ = tx.send(result);
                                }
                            }
                            ServerFrame::Pong { connected_clients, .. } => {
                                let rtt = pending_ping_sent.take().map(|t| t.elapsed().as_millis() as u64);
                                inner.set_status(|s| {
                                    if let Some(ms) = rtt {
                                        s.rtt_ms = Some(ms);
                                    }
                                    s.connected_clients = Some(connected_clients);
                                    s.last_sync_ms = Some(Utc::now().timestamp_millis());
                                });
                            }
                            ServerFrame::HelloOk { .. } | ServerFrame::HelloErr { .. } => {}
                        }
                    }
                    Some(Ok(WsMessage::Ping(payload))) => {
                        if ws_tx.send(WsMessage::Pong(payload)).await.is_err() {
                            return SessionOutcome::Disconnected {
                                was_connected: true,
                                error: Some("WebSocket pong failed".into()),
                            };
                        }
                    }
                    Some(Ok(WsMessage::Close(_))) | None => {
                        return SessionOutcome::Disconnected {
                            was_connected: true,
                            error: Some("Remote daemon closed connection".into()),
                        };
                    }
                    Some(Err(e)) => {
                        return SessionOutcome::Disconnected {
                            was_connected: true,
                            error: Some(format!("WebSocket read error: {e}")),
                        };
                    }
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}

fn apply_snapshot_to_cache(inner: &RemoteClientInner, snap: &EngineSnapshot) {
    *inner.cached_snapshot.write().unwrap() = snap.clone();
    let mut insp_map = inner.cached_inspectors.write().unwrap();
    insp_map.clear();
    for srv in &snap.servers {
        insp_map.insert(srv.config.id.clone(), srv.inspector.clone());
    }
}

fn apply_event_to_cache(inner: &RemoteClientInner, event: &EngineEvent) {
    match event {
        EngineEvent::SessionHydrated { snapshot } => {
            apply_snapshot_to_cache(inner, snapshot);
        }
        EngineEvent::ServerPhaseChanged {
            server_id,
            phase,
            current_nick,
            is_away,
            ..
        } => {
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(srv) = snap.servers.iter_mut().find(|s| s.config.id == *server_id) {
                srv.phase = *phase;
                srv.current_nick = current_nick.clone();
                srv.is_away = *is_away;
            }
        }
        EngineEvent::BufferUpdated { server_id, buffer } => {
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(srv) = snap.servers.iter_mut().find(|s| s.config.id == *server_id) {
                if let Some(existing) = srv
                    .buffers
                    .iter_mut()
                    .find(|b| b.name.eq_ignore_ascii_case(&buffer.name))
                {
                    *existing = buffer.clone();
                } else {
                    srv.buffers.push(buffer.clone());
                }
            }
        }
        EngineEvent::BufferRemoved {
            server_id,
            buffer_name,
        } => {
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(srv) = snap.servers.iter_mut().find(|s| s.config.id == *server_id) {
                srv.buffers
                    .retain(|b| !b.name.eq_ignore_ascii_case(buffer_name));
            }
        }
        EngineEvent::MessageReceived {
            server_id,
            buffer_name,
            message,
        } => {
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(srv) = snap.servers.iter_mut().find(|s| s.config.id == *server_id) {
                if let Some(buf) = srv
                    .buffers
                    .iter_mut()
                    .find(|b| b.name.eq_ignore_ascii_case(buffer_name))
                {
                    buf.messages.push(message.clone());
                    if buf.messages.len() > MAX_CACHED_MESSAGES_PER_BUFFER {
                        let excess = buf.messages.len() - MAX_CACHED_MESSAGES_PER_BUFFER;
                        buf.messages.drain(0..excess);
                        buf.has_more_history = true;
                    }
                } else {
                    let kind = if buffer_name == "*status" {
                        BufferKind::ServerConsole
                    } else if buffer_name.starts_with(['#', '&']) {
                        BufferKind::Channel
                    } else {
                        BufferKind::DirectMessage
                    };
                    srv.buffers.push(BufferSnapshot {
                        server_id: server_id.clone(),
                        name: buffer_name.clone(),
                        kind,
                        topic: None,
                        topic_set_by: None,
                        unread_count: 0,
                        mention_count: 0,
                        members: Vec::new(),
                        messages: vec![message.clone()],
                        joined: true,
                        channel_modes: String::new(),
                        has_more_history: false,
                    });
                }
            }
        }
        EngineEvent::MessageRedacted {
            server_id,
            buffer_name,
            msgid,
            reason,
        } => {
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(srv) = snap.servers.iter_mut().find(|s| s.config.id == *server_id) {
                if let Some(buf) = srv
                    .buffers
                    .iter_mut()
                    .find(|b| b.name.eq_ignore_ascii_case(buffer_name))
                {
                    for msg in &mut buf.messages {
                        if msg.msgid.as_deref() == Some(msgid.as_str()) {
                            msg.redacted = true;
                            msg.redacted_reason = reason.clone();
                            msg.content = "[message redacted]".to_string();
                        }
                    }
                }
            }
        }
        EngineEvent::ReactionAdded {
            server_id,
            buffer_name,
            target_msgid,
            sender_nick,
            emoji,
        } => {
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(srv) = snap.servers.iter_mut().find(|s| s.config.id == *server_id) {
                if let Some(buf) = srv
                    .buffers
                    .iter_mut()
                    .find(|b| b.name.eq_ignore_ascii_case(buffer_name))
                {
                    for msg in &mut buf.messages {
                        if msg.msgid.as_deref() == Some(target_msgid.as_str()) {
                            if let Some(r) = msg.reactions.iter_mut().find(|r| r.emoji == *emoji) {
                                if !r.nicks.iter().any(|n| n.eq_ignore_ascii_case(sender_nick)) {
                                    r.nicks.push(sender_nick.clone());
                                }
                            } else {
                                msg.reactions.push(ReactionSummary {
                                    emoji: emoji.clone(),
                                    nicks: vec![sender_nick.clone()],
                                });
                            }
                        }
                    }
                }
            }
        }
        EngineEvent::MembersUpdated {
            server_id,
            buffer_name,
            members,
        } => {
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(srv) = snap.servers.iter_mut().find(|s| s.config.id == *server_id) {
                if let Some(buf) = srv
                    .buffers
                    .iter_mut()
                    .find(|b| b.name.eq_ignore_ascii_case(buffer_name))
                {
                    buf.members = members.clone();
                }
            }
        }
        EngineEvent::UnreadUpdated {
            server_id,
            buffer_name,
            unread_count,
            mention_count,
        } => {
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(srv) = snap.servers.iter_mut().find(|s| s.config.id == *server_id) {
                if let Some(buf) = srv
                    .buffers
                    .iter_mut()
                    .find(|b| b.name.eq_ignore_ascii_case(buffer_name))
                {
                    buf.unread_count = *unread_count;
                    buf.mention_count = *mention_count;
                }
            }
        }
        EngineEvent::RawLine { entry } => {
            let mut logs = inner.cached_raw_logs.write().unwrap();
            let q = logs.entry(entry.server_id.clone()).or_default();
            if q.len() >= MAX_CACHED_RAW_ENTRIES {
                q.pop_front();
            }
            q.push_back(entry.clone());
        }
        EngineEvent::InspectorUpdated { inspector } => {
            inner
                .cached_inspectors
                .write()
                .unwrap()
                .insert(inspector.server_id.clone(), inspector.clone());
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(srv) = snap
                .servers
                .iter_mut()
                .find(|s| s.config.id == inspector.server_id)
            {
                srv.inspector = inspector.clone();
            }
        }
        EngineEvent::ServerAdded { server } => {
            inner
                .cached_inspectors
                .write()
                .unwrap()
                .insert(server.config.id.clone(), server.inspector.clone());
            let mut snap = inner.cached_snapshot.write().unwrap();
            if !snap.servers.iter().any(|s| s.config.id == server.config.id) {
                snap.servers.push(server.clone());
            }
        }
        EngineEvent::ServerUpdated { server } => {
            inner
                .cached_inspectors
                .write()
                .unwrap()
                .insert(server.config.id.clone(), server.inspector.clone());
            let mut snap = inner.cached_snapshot.write().unwrap();
            if let Some(existing) = snap
                .servers
                .iter_mut()
                .find(|s| s.config.id == server.config.id)
            {
                *existing = server.clone();
            } else {
                snap.servers.push(server.clone());
            }
        }
        EngineEvent::ServerRemoved { server_id } => {
            inner.cached_inspectors.write().unwrap().remove(server_id);
            inner.cached_raw_logs.write().unwrap().remove(server_id);
            let mut snap = inner.cached_snapshot.write().unwrap();
            snap.servers.retain(|s| s.config.id != *server_id);
        }
        EngineEvent::NotificationTriggered { .. }
        | EngineEvent::ErrorBanner { .. }
        | EngineEvent::RemoteStatusChanged { .. } => {}
    }
}
