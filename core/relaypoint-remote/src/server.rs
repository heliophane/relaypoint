use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use relaypoint_core::{EngineCommand, EngineEvent, RelaypointEngine};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::handshake::server::{
    Callback, ErrorResponse, Request, Response,
};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::protocol::{
    verify_auth_token, ClientFrame, DaemonInfo, RemoteQuery, RemoteQueryResult, ServerFrame,
    PROTOCOL_VERSION,
};
use crate::tls::build_server_tls_acceptor;

#[derive(Debug, Clone)]
pub struct RemoteServerConfig {
    pub listen_addr: String,
    pub auth_token_hash: String,
    pub tls_cert_path: Option<PathBuf>,
    pub tls_key_path: Option<PathBuf>,
    pub auto_away_enabled: bool,
    pub auto_away_message: String,
    pub auto_away_delay_secs: u64,
    pub snapshot_messages_per_buffer: usize,
}

impl Default for RemoteServerConfig {
    fn default() -> Self {
        Self {
            listen_addr: "127.0.0.1:7654".to_string(),
            auth_token_hash: String::new(),
            tls_cert_path: None,
            tls_key_path: None,
            auto_away_enabled: false,
            auto_away_message: "Away (no Relaypoint clients attached)".to_string(),
            auto_away_delay_secs: 60,
            snapshot_messages_per_buffer: 200,
        }
    }
}

pub struct RemoteServerHandle {
    pub local_addr: SocketAddr,
    pub tls_fingerprint: Option<String>,
    shutdown_tx: watch::Sender<bool>,
    join_handle: JoinHandle<()>,
}

impl RemoteServerHandle {
    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(true);
        let _ = self.join_handle.await;
    }
}

struct ClientMeta {
    #[allow(dead_code)]
    client_name: String,
}

struct ServerShared {
    engine: Arc<RelaypointEngine>,
    config: RemoteServerConfig,
    server_session_id: String,
    clients: Mutex<HashMap<String, ClientMeta>>,
    away_generation: AtomicU64,
}

pub async fn spawn_remote_server(
    engine: Arc<RelaypointEngine>,
    config: RemoteServerConfig,
) -> Result<RemoteServerHandle, String> {
    if config.auth_token_hash.trim().is_empty() {
        return Err("RemoteServerConfig requires a non-empty auth_token_hash".into());
    }

    let (tls_acceptor, tls_fingerprint) = match (&config.tls_cert_path, &config.tls_key_path) {
        (Some(cert), Some(key)) => {
            let (acc, fp) = build_server_tls_acceptor(cert, key)?;
            (Some(acc), Some(fp))
        }
        (None, None) => (None, None),
        _ => {
            return Err(
                "Both tls_cert_path and tls_key_path must be set together when enabling TLS".into(),
            );
        }
    };

    let listener = TcpListener::bind(&config.listen_addr)
        .await
        .map_err(|e| format!("Failed binding remote server on '{}': {e}", config.listen_addr))?;
    let local_addr = listener
        .local_addr()
        .map_err(|e| format!("Failed reading bound local_addr: {e}"))?;

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let shared = Arc::new(ServerShared {
        engine,
        config,
        server_session_id: Uuid::new_v4().to_string(),
        clients: Mutex::new(HashMap::new()),
        away_generation: AtomicU64::new(0),
    });

    info!(
        listen = %local_addr,
        tls = tls_acceptor.is_some(),
        "Relaypoint remote server listening"
    );

    let join_handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, peer_addr)) => {
                            let _ = stream.set_nodelay(true);
                            let shared_conn = shared.clone();
                            let tls_opt = tls_acceptor.clone();
                            let conn_shutdown = shutdown_rx.clone();
                            tokio::spawn(async move {
                                handle_tcp_connection(
                                    stream,
                                    peer_addr,
                                    tls_opt,
                                    shared_conn,
                                    conn_shutdown,
                                ).await;
                            });
                        }
                        Err(e) => {
                            warn!("Remote server accept error: {e}");
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                    }
                }
            }
        }
    });

    Ok(RemoteServerHandle {
        local_addr,
        tls_fingerprint,
        shutdown_tx,
        join_handle,
    })
}

async fn handle_tcp_connection(
    stream: TcpStream,
    peer_addr: SocketAddr,
    tls_acceptor: Option<TlsAcceptor>,
    shared: Arc<ServerShared>,
    shutdown_rx: watch::Receiver<bool>,
) {
    if let Some(acceptor) = tls_acceptor {
        match tokio::time::timeout(Duration::from_secs(10), acceptor.accept(stream)).await {
            Ok(Ok(tls_stream)) => {
                handle_transport_connection(tls_stream, peer_addr, shared, shutdown_rx).await;
            }
            Ok(Err(e)) => {
                debug!(peer = %peer_addr, "TLS handshake failed: {e}");
            }
            Err(_) => {
                debug!(peer = %peer_addr, "TLS handshake timed out");
            }
        }
    } else {
        handle_transport_connection(stream, peer_addr, shared, shutdown_rx).await;
    }
}

async fn handle_transport_connection<S>(
    stream: S,
    peer_addr: SocketAddr,
    shared: Arc<ServerShared>,
    mut shutdown_rx: watch::Receiver<bool>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let prefixed = match read_head_or_serve_health(stream, &shared).await {
        Ok(Some(p)) => p,
        Ok(None) => return,
        Err(e) => {
            debug!(peer = %peer_addr, "Pre-upgrade read failed: {e}");
            return;
        }
    };

    let auth_cb = WsAuthCallback {
        expected_hash: shared.config.auth_token_hash.clone(),
    };
    let ws = match tokio_tungstenite::accept_hdr_async(prefixed, auth_cb).await {
        Ok(ws) => ws,
        Err(e) => {
            debug!(peer = %peer_addr, "WebSocket upgrade rejected: {e}");
            return;
        }
    };

    let (mut ws_tx, mut ws_rx) = ws.split();

    // Expect Hello within 10 seconds
    let hello_msg = tokio::time::timeout(Duration::from_secs(10), ws_rx.next()).await;
    let (client_name, resume_session_id, resume_seq, mut subscribe_raw_log, snapshot_limit) =
        match hello_msg {
            Ok(Some(Ok(WsMessage::Text(txt)))) => match serde_json::from_str::<ClientFrame>(&txt) {
                Ok(ClientFrame::Hello {
                    protocol_version,
                    client_name,
                    resume_session_id,
                    resume_seq,
                    subscribe_raw_log,
                    snapshot_messages_per_buffer,
                }) => {
                    if protocol_version != PROTOCOL_VERSION {
                        let err = ServerFrame::HelloErr {
                            code: "unsupported_protocol".into(),
                            message: format!(
                                "Unsupported protocol version {protocol_version} (expected {PROTOCOL_VERSION})"
                            ),
                        };
                        let _ = send_frame(&mut ws_tx, &err).await;
                        return;
                    }
                    let limit = snapshot_messages_per_buffer
                        .unwrap_or(shared.config.snapshot_messages_per_buffer)
                        .clamp(20, 2000);
                    (
                        client_name,
                        resume_session_id,
                        resume_seq,
                        subscribe_raw_log,
                        limit,
                    )
                }
                Ok(_) => {
                    let err = ServerFrame::HelloErr {
                        code: "expected_hello".into(),
                        message: "First frame must be hello".into(),
                    };
                    let _ = send_frame(&mut ws_tx, &err).await;
                    return;
                }
                Err(e) => {
                    let err = ServerFrame::HelloErr {
                        code: "invalid_hello".into(),
                        message: format!("Invalid hello frame: {e}"),
                    };
                    let _ = send_frame(&mut ws_tx, &err).await;
                    return;
                }
            },
            _ => return,
        };

    let client_id = Uuid::new_v4().to_string();
    let (was_empty, connected_clients) = {
        shared.away_generation.fetch_add(1, Ordering::SeqCst);
        let mut guard = shared.clients.lock().unwrap();
        let empty = guard.is_empty();
        guard.insert(
            client_id.clone(),
            ClientMeta {
                client_name: client_name.clone(),
            },
        );
        (empty, guard.len() as u32)
    };
    if was_empty && shared.config.auto_away_enabled {
        shared.engine.set_auto_away(None);
    }

    // Subscribe before taking snapshot / checking replay ring so no events are missed.
    let (baseline_seq, mut event_rx) = shared.engine.subscribe_events();

    let replay_events = if resume_session_id.as_deref() == Some(&shared.server_session_id) {
        resume_seq.and_then(|seq| shared.engine.events_since(seq))
    } else {
        None
    };

    let (resumed, snapshot, missed_to_send) = match replay_events {
        Some(missed) => (true, None, missed),
        None => {
            let eng = shared.engine.clone();
            let snap = tokio::task::spawn_blocking(move || eng.snapshot_bounded(snapshot_limit))
                .await
                .unwrap_or_else(|_| shared.engine.snapshot_bounded(snapshot_limit));
            (false, Some(snap), Vec::new())
        }
    };

    let server_count = shared.engine.snapshot_bounded(0).servers.len();
    let hello_ok = ServerFrame::HelloOk {
        protocol_version: PROTOCOL_VERSION,
        session_id: shared.server_session_id.clone(),
        current_seq: baseline_seq,
        resumed,
        snapshot,
        daemon_info: DaemonInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_version: PROTOCOL_VERSION,
            connected_clients,
            server_count,
        },
    };
    if send_frame(&mut ws_tx, &hello_ok).await.is_err() {
        cleanup_client(&shared, &client_id);
        return;
    }

    for (seq, ev) in missed_to_send {
        if seq > baseline_seq {
            continue;
        }
        if matches!(ev, EngineEvent::NotificationTriggered { .. }) {
            continue;
        }
        if !subscribe_raw_log && matches!(ev, EngineEvent::RawLine { .. }) {
            continue;
        }
        if send_frame(&mut ws_tx, &ServerFrame::Event { seq, event: ev })
            .await
            .is_err()
        {
            cleanup_client(&shared, &client_id);
            return;
        }
    }

    info!(client_id = %client_id, client = %client_name, peer = %peer_addr, resumed, "Remote client attached");

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    let _ = ws_tx.send(WsMessage::Close(None)).await;
                    break;
                }
            }
            ev_res = event_rx.recv() => {
                match ev_res {
                    Ok((seq, ev)) => {
                        if seq > 0 && seq <= baseline_seq {
                            continue;
                        }
                        if !subscribe_raw_log && matches!(ev, EngineEvent::RawLine { .. }) {
                            continue;
                        }
                        if send_frame(&mut ws_tx, &ServerFrame::Event { seq, event: ev }).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let eng = shared.engine.clone();
                        let snap = tokio::task::spawn_blocking(move || eng.snapshot_bounded(snapshot_limit))
                            .await
                            .unwrap_or_else(|_| shared.engine.snapshot_bounded(snapshot_limit));
                        let frame = ServerFrame::Event {
                            seq: 0,
                            event: EngineEvent::SessionHydrated { snapshot: snap },
                        };
                        if send_frame(&mut ws_tx, &frame).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            ws_item = ws_rx.next() => {
                match ws_item {
                    Some(Ok(WsMessage::Text(txt))) => {
                        let Ok(frame) = serde_json::from_str::<ClientFrame>(&txt) else {
                            continue;
                        };
                        match frame {
                            ClientFrame::Hello { .. } => {}
                            ClientFrame::Command { req_id, command } => {
                                if let EngineCommand::SetRawLogSubscription { enabled } = command {
                                    subscribe_raw_log = enabled;
                                    let res = ServerFrame::CommandResult {
                                        req_id,
                                        result: relaypoint_core::DispatchResult {
                                            ok: true,
                                            error: None,
                                            server_id: None,
                                        },
                                    };
                                    if send_frame(&mut ws_tx, &res).await.is_err() {
                                        break;
                                    }
                                    continue;
                                }
                                let eng = shared.engine.clone();
                                let cid = client_id.clone();
                                let result = tokio::task::spawn_blocking(move || {
                                    eng.dispatch_from_client(&cid, command)
                                })
                                .await
                                .unwrap_or_else(|e| relaypoint_core::DispatchResult {
                                    ok: false,
                                    error: Some(format!("Command task failed: {e}")),
                                    server_id: None,
                                });
                                if send_frame(&mut ws_tx, &ServerFrame::CommandResult { req_id, result })
                                    .await
                                    .is_err()
                                {
                                    break;
                                }
                            }
                            ClientFrame::Query { req_id, query } => {
                                let eng = shared.engine.clone();
                                let result = tokio::task::spawn_blocking(move || {
                                    execute_remote_query(&eng, query)
                                })
                                .await;
                                if let Ok(res_payload) = result {
                                    if send_frame(&mut ws_tx, &ServerFrame::QueryResult {
                                        req_id,
                                        result: res_payload,
                                    })
                                    .await
                                    .is_err()
                                    {
                                        break;
                                    }
                                }
                            }
                            ClientFrame::SetActiveBuffer { server_id, buffer_name } => {
                                shared
                                    .engine
                                    .set_client_active_buffer(&client_id, server_id.zip(buffer_name));
                            }
                            ClientFrame::SetRawLogSubscription { enabled } => {
                                subscribe_raw_log = enabled;
                            }
                            ClientFrame::Ping { ts_ms } => {
                                let count = shared.clients.lock().unwrap().len() as u32;
                                let pong = ServerFrame::Pong {
                                    ts_ms,
                                    server_time_ms: Utc::now().timestamp_millis(),
                                    connected_clients: count,
                                };
                                if send_frame(&mut ws_tx, &pong).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Some(Ok(WsMessage::Ping(payload))) => {
                        if ws_tx.send(WsMessage::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(WsMessage::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                }
            }
        }
    }

    cleanup_client(&shared, &client_id);
    info!(client_id = %client_id, "Remote client detached");
}

fn execute_remote_query(engine: &RelaypointEngine, query: RemoteQuery) -> RemoteQueryResult {
    match query {
        RemoteQuery::Snapshot { messages_per_buffer } => RemoteQueryResult::Snapshot {
            snapshot: engine.snapshot_bounded(messages_per_buffer),
        },
        RemoteQuery::ServerInspector { server_id } => RemoteQueryResult::ServerInspector {
            inspector: engine.server_inspector(&server_id),
        },
        RemoteQuery::RawLog { server_id, limit } => RemoteQueryResult::RawLog {
            entries: engine.raw_log(&server_id, limit),
        },
        RemoteQuery::SearchHistory { query } => RemoteQueryResult::SearchHistory {
            hits: engine.search_history(&query),
        },
        RemoteQuery::BufferHistory { query } => RemoteQueryResult::BufferHistory {
            page: engine.load_buffer_history(&query),
        },
    }
}

fn cleanup_client(shared: &Arc<ServerShared>, client_id: &str) {
    shared.engine.remove_client_active_buffer(client_id);
    let now_empty = {
        let mut guard = shared.clients.lock().unwrap();
        guard.remove(client_id);
        guard.is_empty()
    };

    if now_empty && shared.config.auto_away_enabled {
        let gen = shared.away_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let delay = Duration::from_secs(shared.config.auto_away_delay_secs);
        let msg = if shared.config.auto_away_message.trim().is_empty() {
            "Away (no Relaypoint clients attached)".to_string()
        } else {
            shared.config.auto_away_message.clone()
        };
        let shared_bg = shared.clone();
        tokio::spawn(async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            if shared_bg.away_generation.load(Ordering::SeqCst) == gen
                && shared_bg.clients.lock().unwrap().is_empty()
            {
                shared_bg.engine.set_auto_away(Some(&msg));
            }
        });
    }
}

async fn send_frame<S>(ws_tx: &mut S, frame: &ServerFrame) -> Result<(), ()>
where
    S: futures_util::Sink<WsMessage> + Unpin,
{
    let json = serde_json::to_string(frame).map_err(|_| ())?;
    ws_tx.send(WsMessage::Text(json.into())).await.map_err(|_| ())
}

struct WsAuthCallback {
    expected_hash: String,
}

impl Callback for WsAuthCallback {
    fn on_request(self, request: &Request, response: Response) -> Result<Response, ErrorResponse> {
        if request.uri().path() != "/v1/ws" {
            let mut resp = ErrorResponse::new(Some("Not Found".into()));
            *resp.status_mut() = StatusCode::NOT_FOUND;
            return Err(resp);
        }

        let auth_header = request
            .headers()
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let token = auth_header
            .strip_prefix("Bearer ")
            .or_else(|| auth_header.strip_prefix("bearer "))
            .map(str::trim)
            .unwrap_or("");

        if token.is_empty() || !verify_auth_token(token, &self.expected_hash) {
            let mut resp = ErrorResponse::new(Some("Unauthorized".into()));
            *resp.status_mut() = StatusCode::UNAUTHORIZED;
            return Err(resp);
        }

        Ok(response)
    }
}

async fn read_head_or_serve_health<S>(
    mut stream: S,
    shared: &Arc<ServerShared>,
) -> io::Result<Option<PrefixedStream<S>>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 1024];

    let head_res = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if find_header_end(&buf).is_some() || buf.len() >= 8192 {
                break;
            }
            let n = stream.read(&mut tmp).await?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
        }
        Ok::<(), io::Error>(())
    })
    .await;

    match head_res {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(io::Error::new(io::ErrorKind::TimedOut, "HTTP header timeout")),
    }

    if buf.is_empty() {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "empty request"));
    }

    let head_text = String::from_utf8_lossy(&buf);
    let mut lines = head_text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let path = target.split('?').next().unwrap_or("");
    let is_ws_upgrade = lines.any(|line| {
        if let Some((name, val)) = line.split_once(':') {
            name.trim().eq_ignore_ascii_case("upgrade")
                && val.to_ascii_lowercase().contains("websocket")
        } else {
            false
        }
    });

    if method == "GET" && path == "/v1/health" && !is_ws_upgrade {
        let clients = shared.clients.lock().unwrap().len();
        let servers = shared.engine.snapshot_bounded(0).servers.len();
        let body = serde_json::json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": PROTOCOL_VERSION,
            "connectedClients": clients,
            "serverCount": servers,
        })
        .to_string();
        let http_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(http_resp.as_bytes()).await?;
        stream.flush().await?;
        let _ = stream.shutdown().await;
        return Ok(None);
    }

    Ok(Some(PrefixedStream::new(buf, stream)))
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

struct PrefixedStream<S> {
    prefix: Vec<u8>,
    pos: usize,
    inner: S,
}

impl<S> PrefixedStream<S> {
    fn new(prefix: Vec<u8>, inner: S) -> Self {
        Self {
            prefix,
            pos: 0,
            inner,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for PrefixedStream<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.pos < self.prefix.len() {
            let remaining = &self.prefix[self.pos..];
            let to_copy = remaining.len().min(buf.remaining());
            buf.put_slice(&remaining[..to_copy]);
            self.pos += to_copy;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for PrefixedStream<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
