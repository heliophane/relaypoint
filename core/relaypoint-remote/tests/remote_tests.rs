use std::sync::Arc;
use std::time::{Duration, Instant};

use relaypoint_core::{
    BufferHistoryQuery, ConnectionPhase, EngineCommand, EngineConfig, EngineEvent, MockAction,
    RelaypointEngine, RemoteConfig, RemoteConnectionState,
};
use relaypoint_remote::{
    generate_auth_token, generate_self_signed_cert, hash_auth_token,
    is_tailscale_or_loopback_host, spawn_remote_server, test_remote_connection, RemoteEngineClient,
    RemoteServerConfig,
};
use relaypoint_storage::HistoryQuery;

fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut pred: F) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn new_loopback_engine() -> Arc<RelaypointEngine> {
    Arc::new(
        RelaypointEngine::new(
            EngineConfig {
                db_path: ":memory:".to_string(),
                default_nick: "remoteuser".to_string(),
                skip_default_seed: false,
                disable_os_vault: true,
                remote: None,
            },
            None,
            std::ptr::null_mut(),
        )
        .expect("create local engine"),
    )
}

fn wait_for_loopback_connected(engine: &RelaypointEngine) {
    let ok = wait_until(Duration::from_secs(5), || {
        let _ = engine.drain_events(256);
        engine.snapshot().servers.iter().any(|s| {
            s.config.id == "loopback-lab"
                && s.phase == ConnectionPhase::Connected
                && s.buffers.iter().any(|b| b.name == "#relaypoint" && b.joined)
        })
    });
    assert!(ok, "Loopback Lab should connect and join #relaypoint");
}

#[test]
fn rejects_missing_or_invalid_bearer_token() {
    let engine = new_loopback_engine();
    wait_for_loopback_connected(&engine);

    let token = generate_auth_token();
    let hash = hash_auth_token(&token);

    let rt = tokio::runtime::Runtime::new().unwrap();
    let handle = rt
        .block_on(spawn_remote_server(
            engine.clone(),
            RemoteServerConfig {
                listen_addr: "127.0.0.1:0".into(),
                auth_token_hash: hash,
                ..Default::default()
            },
        ))
        .expect("spawn remote server");
    let url = format!("ws://{}/v1/ws", handle.local_addr);

    // 1. Test connection with wrong token fails
    let bad_test = test_remote_connection(&RemoteConfig {
        url: url.clone(),
        auth_token: "wrong-token".into(),
        verify_tls: false,
        cert_fingerprint_sha256: None,
        allow_insecure_ws: false,
        client_name: None,
    });
    assert!(!bad_test.ok);
    assert!(bad_test.error.unwrap_or_default().contains("401"));

    // 2. RemoteEngineClient transitions to AuthFailed
    let client = RemoteEngineClient::new(
        RemoteConfig {
            url,
            auth_token: "wrong-token".into(),
            verify_tls: false,
            cert_fingerprint_sha256: None,
            allow_insecure_ws: false,
            client_name: Some("AuthTest".into()),
        },
        None,
        std::ptr::null_mut(),
    )
    .expect("create remote client");

    let saw_auth_failed = wait_until(Duration::from_secs(5), || {
        let _ = client.drain_events(64);
        client.remote_status().state == RemoteConnectionState::AuthFailed
    });
    assert!(saw_auth_failed, "Bad token must put client in AuthFailed state");

    drop(client);
    rt.block_on(handle.shutdown());
    engine.shutdown();
}

#[test]
fn remote_sync_offline_unread_history_pagination_and_search() {
    let engine = new_loopback_engine();
    wait_for_loopback_connected(&engine);

    let token = generate_auth_token();
    let hash = hash_auth_token(&token);

    let rt = tokio::runtime::Runtime::new().unwrap();
    let handle = rt
        .block_on(spawn_remote_server(
            engine.clone(),
            RemoteServerConfig {
                listen_addr: "127.0.0.1:0".into(),
                auth_token_hash: hash,
                snapshot_messages_per_buffer: 50,
                ..Default::default()
            },
        ))
        .expect("spawn remote server");
    let url = format!("ws://{}/v1/ws", handle.local_addr);
    let remote_cfg = RemoteConfig {
        url: url.clone(),
        auth_token: token.clone(),
        verify_tls: false,
        cert_fingerprint_sha256: None,
        allow_insecure_ws: false,
        client_name: Some("PrimaryClient".into()),
    };

    // Test connection succeeds with RTT + version
    let test_res = test_remote_connection(&remote_cfg);
    assert!(test_res.ok, "test_remote_connection failed: {:?}", test_res.error);
    assert!(test_res.daemon_version.is_some());
    assert!(test_res.server_count.unwrap_or(0) >= 1);

    // Connect primary remote client
    let client = RemoteEngineClient::new(remote_cfg.clone(), None, std::ptr::null_mut())
        .expect("create client");
    let hydrated = wait_until(Duration::from_secs(5), || {
        let mut got_hydrated = false;
        for ev in client.drain_events(256) {
            if matches!(ev, EngineEvent::SessionHydrated { .. }) {
                got_hydrated = true;
            }
        }
        let snap = client.snapshot();
        (got_hydrated || !snap.servers.is_empty())
            && client.remote_status().state == RemoteConnectionState::Connected
            && snap.servers.iter().any(|s| s.config.id == "loopback-lab")
    });
    assert!(hydrated, "Remote client should connect and hydrate");

    // Mark #relaypoint read and enable raw log subscription
    assert!(
        client
            .dispatch(EngineCommand::MarkBufferRead {
                server_id: "loopback-lab".into(),
                buffer_name: "#relaypoint".into(),
            })
            .ok
    );
    assert!(
        client
            .dispatch(EngineCommand::SetRawLogSubscription { enabled: true })
            .ok
    );

    // Send live input and verify echo-bot reply arrives over remote WS + raw log populates
    assert!(
        client
            .dispatch(EngineCommand::SendUserInput {
                server_id: "loopback-lab".into(),
                buffer_name: "#relaypoint".into(),
                input: "ping remote echo-bot".into(),
            })
            .ok
    );
    let live_replied = wait_until(Duration::from_secs(4), || {
        let _ = client.drain_events(256);
        let snap = client.snapshot();
        snap.servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .and_then(|s| s.buffers.iter().find(|b| b.name == "#relaypoint"))
            .is_some_and(|b| {
                b.messages
                    .iter()
                    .any(|m| m.sender_nick == "echo-bot" && m.content.contains("remote echo-bot"))
            })
    });
    assert!(live_replied, "Live message + echo-bot reply should sync to remote client");
    assert!(
        !client.raw_log("loopback-lab", 100).is_empty(),
        "Raw logs should be available when subscribed"
    );

    // Disconnect client (simulate laptop sleeping) and wait until server clears active_buffer
    drop(client);
    std::thread::sleep(Duration::from_millis(80));

    // Trigger 250-message burst (for pagination/FTS5) plus regular non-batched messages + mention while detached
    assert!(
        engine
            .dispatch(EngineCommand::TriggerMockAction {
                server_id: "loopback-lab".into(),
                action: MockAction::BurstMessages {
                    buffer: "#relaypoint".into(),
                    count: 250,
                },
            })
            .ok
    );
    assert!(
        engine
            .dispatch(EngineCommand::TriggerMockAction {
                server_id: "loopback-lab".into(),
                action: MockAction::InjectRawServerLine {
                    raw_line: ":alice!a@h PRIVMSG #relaypoint :offline msg one".into(),
                },
            })
            .ok
    );
    assert!(
        engine
            .dispatch(EngineCommand::TriggerMockAction {
                server_id: "loopback-lab".into(),
                action: MockAction::InjectRawServerLine {
                    raw_line: ":bob!b@h PRIVMSG #relaypoint :offline msg two".into(),
                },
            })
            .ok
    );
    assert!(
        engine
            .dispatch(EngineCommand::TriggerMockAction {
                server_id: "loopback-lab".into(),
                action: MockAction::EmitMention {
                    buffer: "#relaypoint".into(),
                },
            })
            .ok
    );

    let daemon_received_burst = wait_until(Duration::from_secs(5), || {
        let _ = engine.drain_events(512);
        let snap = engine.snapshot();
        snap.servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .and_then(|s| s.buffers.iter().find(|b| b.name == "#relaypoint"))
            .is_some_and(|b| {
                b.messages
                    .iter()
                    .filter(|m| m.content.contains("[Burst #"))
                    .count()
                    >= 250
                    && b.unread_count >= 3
                    && b.mention_count >= 1
            })
    });
    assert!(daemon_received_burst, "Daemon should accumulate burst + unread/mention counts while detached");

    // Reconnect a fresh client with bounded snapshot (50 msgs)
    let client2 = RemoteEngineClient::new(remote_cfg, None, std::ptr::null_mut())
        .expect("create client2");
    let rehydrated = wait_until(Duration::from_secs(5), || {
        for ev in client2.drain_events(256) {
            assert!(
                !matches!(ev, EngineEvent::NotificationTriggered { .. }),
                "Offline catch-up must not replay stale desktop notifications"
            );
        }
        client2.remote_status().state == RemoteConnectionState::Connected
            && !client2.snapshot().servers.is_empty()
    });
    assert!(rehydrated);

    let snap2 = client2.snapshot();
    let chan2 = snap2
        .servers
        .iter()
        .find(|s| s.config.id == "loopback-lab")
        .unwrap()
        .buffers
        .iter()
        .find(|b| b.name == "#relaypoint")
        .unwrap();
    assert_eq!(chan2.messages.len(), 50);
    assert!(chan2.has_more_history, "Bounded snapshot should advertise older SQLite history");
    assert_eq!(chan2.unread_count, 3);
    assert_eq!(chan2.mention_count, 1);

    // Trigger live delta catch-up via ReconnectRemote (exercises resume_seq path)
    assert!(client2.dispatch(EngineCommand::ReconnectRemote).ok);
    assert!(wait_until(Duration::from_secs(4), || {
        let _ = client2.drain_events(128);
        client2.remote_status().state == RemoteConnectionState::Connected
    }));
    assert!(
        engine
            .dispatch(EngineCommand::TriggerMockAction {
                server_id: "loopback-lab".into(),
                action: MockAction::InjectRawServerLine {
                    raw_line: ":alice!a@h PRIVMSG #relaypoint :resumed msg three".into(),
                },
            })
            .ok
    );
    assert!(wait_until(Duration::from_secs(4), || {
        let _ = client2.drain_events(128);
        client2
            .snapshot()
            .servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .and_then(|s| s.buffers.iter().find(|b| b.name == "#relaypoint"))
            .is_some_and(|b| b.messages.iter().any(|m| m.content == "resumed msg three"))
    }));

    // Remote FTS5 search (also guarantees batched SQLite writer flushed the burst)
    let search_ready = wait_until(Duration::from_secs(3), || {
        !client2
            .search_history(&HistoryQuery {
                query: "Burst #1".into(),
                server_id: Some("loopback-lab".into()),
                buffer_name: Some("#relaypoint".into()),
                limit: Some(10),
            })
            .is_empty()
    });
    assert!(search_ready, "Remote FTS5 search should find older burst messages");

    // Load older history via cursor pagination (handles identical-millisecond burst lines cleanly)
    let oldest = chan2.messages.first().unwrap();
    let page1 = client2.load_buffer_history(&BufferHistoryQuery {
        server_id: "loopback-lab".into(),
        buffer_name: "#relaypoint".into(),
        before_ts_ms: Some(oldest.timestamp_ms),
        before_id: Some(oldest.id.clone()),
        limit: Some(120),
    });
    assert_eq!(page1.messages.len(), 120);
    assert!(page1.has_more);
    assert!(page1.messages.last().unwrap().timestamp_ms <= oldest.timestamp_ms);
    assert!(page1.messages.iter().all(|m| m.id != oldest.id));

    drop(client2);
    rt.block_on(handle.shutdown());
    engine.shutdown();
}

#[test]
fn multi_client_read_sync() {
    let engine = new_loopback_engine();
    wait_for_loopback_connected(&engine);

    let token = generate_auth_token();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let handle = rt
        .block_on(spawn_remote_server(
            engine.clone(),
            RemoteServerConfig {
                listen_addr: "127.0.0.1:0".into(),
                auth_token_hash: hash_auth_token(&token),
                ..Default::default()
            },
        ))
        .unwrap();
    let url = format!("ws://{}/v1/ws", handle.local_addr);

    let cfg_a = RemoteConfig {
        url: url.clone(),
        auth_token: token.clone(),
        verify_tls: false,
        cert_fingerprint_sha256: None,
        allow_insecure_ws: false,
        client_name: Some("ClientA".into()),
    };
    let cfg_b = RemoteConfig {
        url,
        auth_token: token,
        verify_tls: false,
        cert_fingerprint_sha256: None,
        allow_insecure_ws: false,
        client_name: Some("ClientB".into()),
    };

    let client_a = RemoteEngineClient::new(cfg_a, None, std::ptr::null_mut()).unwrap();
    let client_b = RemoteEngineClient::new(cfg_b, None, std::ptr::null_mut()).unwrap();

    assert!(wait_until(Duration::from_secs(5), || {
        let _ = client_a.drain_events(128);
        let _ = client_b.drain_events(128);
        client_a.remote_status().state == RemoteConnectionState::Connected
            && client_b.remote_status().state == RemoteConnectionState::Connected
    }));

    // Trigger unread mention in #ircv3-lab while neither client views it
    assert!(
        engine
            .dispatch(EngineCommand::TriggerMockAction {
                server_id: "loopback-lab".into(),
                action: MockAction::EmitMention {
                    buffer: "#ircv3-lab".into(),
                },
            })
            .ok
    );

    let b_saw_unread = wait_until(Duration::from_secs(4), || {
        let _ = client_b.drain_events(128);
        client_b
            .snapshot()
            .servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .and_then(|s| s.buffers.iter().find(|b| b.name == "#ircv3-lab"))
            .is_some_and(|b| b.unread_count >= 1)
    });
    assert!(b_saw_unread);

    // Client A marks #ircv3-lab read -> Client B receives UnreadUpdated(0, 0)
    assert!(
        client_a
            .dispatch(EngineCommand::MarkBufferRead {
                server_id: "loopback-lab".into(),
                buffer_name: "#ircv3-lab".into(),
            })
            .ok
    );

    let b_cleared = wait_until(Duration::from_secs(4), || {
        let _ = client_b.drain_events(128);
        client_b
            .snapshot()
            .servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .and_then(|s| s.buffers.iter().find(|b| b.name == "#ircv3-lab"))
            .is_some_and(|b| b.unread_count == 0 && b.mention_count == 0)
    });
    assert!(b_cleared, "Client B should receive synced UnreadUpdated(0,0)");

    drop(client_a);
    drop(client_b);
    rt.block_on(handle.shutdown());
    engine.shutdown();
}

#[test]
fn auto_away_on_detach_and_preserves_manual_away() {
    let engine = new_loopback_engine();
    wait_for_loopback_connected(&engine);

    let token = generate_auth_token();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let handle = rt
        .block_on(spawn_remote_server(
            engine.clone(),
            RemoteServerConfig {
                listen_addr: "127.0.0.1:0".into(),
                auth_token_hash: hash_auth_token(&token),
                auto_away_enabled: true,
                auto_away_message: "Auto away from daemon".into(),
                auto_away_delay_secs: 0,
                ..Default::default()
            },
        ))
        .unwrap();
    let url = format!("ws://{}/v1/ws", handle.local_addr);
    let cfg = RemoteConfig {
        url,
        auth_token: token,
        verify_tls: false,
        cert_fingerprint_sha256: None,
        allow_insecure_ws: false,
        client_name: Some("AwayTester".into()),
    };

    // 1. Attach then detach -> auto-away sets AWAY
    let c1 = RemoteEngineClient::new(cfg.clone(), None, std::ptr::null_mut()).unwrap();
    assert!(wait_until(Duration::from_secs(5), || {
        let _ = c1.drain_events(64);
        c1.remote_status().state == RemoteConnectionState::Connected
    }));
    drop(c1);

    let auto_away_on = wait_until(Duration::from_secs(4), || {
        let _ = engine.drain_events(64);
        engine
            .snapshot()
            .servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .is_some_and(|s| s.is_away)
    });
    assert!(auto_away_on, "Daemon should mark AWAY after last client disconnects");

    // 2. Reattach -> auto-away clears AWAY
    let c2 = RemoteEngineClient::new(cfg.clone(), None, std::ptr::null_mut()).unwrap();
    let auto_away_off = wait_until(Duration::from_secs(4), || {
        let _ = c2.drain_events(64);
        let _ = engine.drain_events(64);
        c2.remote_status().state == RemoteConnectionState::Connected
            && engine
                .snapshot()
                .servers
                .iter()
                .find(|s| s.config.id == "loopback-lab")
                .is_some_and(|s| !s.is_away)
    });
    assert!(auto_away_off, "Daemon should clear auto-AWAY when client attaches");

    // 3. User manually runs /away -> preserved across detach & reattach
    assert!(
        c2.dispatch(EngineCommand::SendUserInput {
            server_id: "loopback-lab".into(),
            buffer_name: "*status".into(),
            input: "/away Lunch break".into(),
        })
        .ok
    );
    assert!(wait_until(Duration::from_secs(4), || {
        let _ = engine.drain_events(64);
        engine
            .snapshot()
            .servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .is_some_and(|s| s.is_away)
    }));
    drop(c2);
    std::thread::sleep(Duration::from_millis(120));

    let c3 = RemoteEngineClient::new(cfg, None, std::ptr::null_mut()).unwrap();
    assert!(wait_until(Duration::from_secs(5), || {
        let _ = c3.drain_events(64);
        c3.remote_status().state == RemoteConnectionState::Connected
    }));
    std::thread::sleep(Duration::from_millis(150));
    let _ = engine.drain_events(64);
    let still_away = engine
        .snapshot()
        .servers
        .iter()
        .find(|s| s.config.id == "loopback-lab")
        .is_some_and(|s| s.is_away);
    assert!(still_away, "Manual /away must NOT be cleared on reattach");

    drop(c3);
    rt.block_on(handle.shutdown());
    engine.shutdown();
}

#[test]
fn tls_self_signed_pinning_and_tailscale_ws_policy() {
    // Host policy checks
    assert!(is_tailscale_or_loopback_host("127.0.0.1"));
    assert!(is_tailscale_or_loopback_host("::1"));
    assert!(is_tailscale_or_loopback_host("localhost"));
    assert!(is_tailscale_or_loopback_host("100.64.0.1"));
    assert!(is_tailscale_or_loopback_host("100.101.42.88"));
    assert!(is_tailscale_or_loopback_host("100.127.255.254"));
    assert!(is_tailscale_or_loopback_host("fd7a:115c:a1e0::1"));
    assert!(is_tailscale_or_loopback_host("ircbox.tail1234.ts.net"));
    assert!(!is_tailscale_or_loopback_host("8.8.8.8"));
    assert!(!is_tailscale_or_loopback_host("100.128.0.1"));
    assert!(!is_tailscale_or_loopback_host("192.168.1.25"));
    assert!(!is_tailscale_or_loopback_host("irc.example.org"));

    let public_ws = test_remote_connection(&RemoteConfig {
        url: "ws://8.8.8.8:7654/v1/ws".into(),
        auth_token: "abc".into(),
        verify_tls: true,
        cert_fingerprint_sha256: None,
        allow_insecure_ws: false,
        client_name: None,
    });
    assert!(!public_ws.ok);
    assert!(public_ws.error.unwrap_or_default().contains("Tailscale"));

    // Self-signed TLS + SHA-256 fingerprint pin
    let dir = std::env::temp_dir().join(format!(
        "rp-tls-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let cert_path = dir.join("cert.pem");
    let key_path = dir.join("key.pem");
    let fp = generate_self_signed_cert(
        &["localhost".into(), "127.0.0.1".into()],
        &cert_path,
        &key_path,
    )
    .expect("generate self-signed cert");

    let engine = new_loopback_engine();
    let token = generate_auth_token();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let handle = rt
        .block_on(spawn_remote_server(
            engine.clone(),
            RemoteServerConfig {
                listen_addr: "127.0.0.1:0".into(),
                auth_token_hash: hash_auth_token(&token),
                tls_cert_path: Some(cert_path),
                tls_key_path: Some(key_path),
                ..Default::default()
            },
        ))
        .unwrap();
    let wss_url = format!("wss://127.0.0.1:{}/v1/ws", handle.local_addr.port());

    // Untrusted without pin fails, yet surfaces observed_fingerprint
    let untrusted = test_remote_connection(&RemoteConfig {
        url: wss_url.clone(),
        auth_token: token.clone(),
        verify_tls: true,
        cert_fingerprint_sha256: None,
        allow_insecure_ws: false,
        client_name: None,
    });
    assert!(!untrusted.ok);
    assert_eq!(untrusted.observed_fingerprint.as_deref(), Some(fp.as_str()));

    // Pinned self-signed succeeds
    let pinned = test_remote_connection(&RemoteConfig {
        url: wss_url.clone(),
        auth_token: token.clone(),
        verify_tls: false,
        cert_fingerprint_sha256: Some(fp),
        allow_insecure_ws: false,
        client_name: None,
    });
    assert!(pinned.ok, "Pinned TLS test failed: {:?}", pinned.error);
    assert_eq!(pinned.tls_verified, Some(true));

    // Wrong pin fails
    let wrong_pin = test_remote_connection(&RemoteConfig {
        url: wss_url,
        auth_token: token,
        verify_tls: false,
        cert_fingerprint_sha256: Some("00:11:22:33:44:55".into()),
        allow_insecure_ws: false,
        client_name: None,
    });
    assert!(!wrong_pin.ok);

    rt.block_on(handle.shutdown());
    engine.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
