use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use relaypoint_core::{
    sha256_fingerprint_colon, ConnectionPhase, EngineCommand, EngineConfig, EngineEvent,
    FingerprintAwareVerifier, MockAction, RelaypointEngine, ServerConfig, TlsInspectorInfo,
};
use relaypoint_irc::{AuthMethod, SaslMechanism};
use relaypoint_storage::HistoryQuery;
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::RootCertStore;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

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

#[test]
fn loopback_full_lifecycle_showcase_and_burst_500() {
    let engine = RelaypointEngine::new(
        EngineConfig {
            db_path: ":memory:".to_string(),
            default_nick: "tester".to_string(),
            skip_default_seed: false,
            ..Default::default()
        },
        None,
        std::ptr::null_mut(),
    )
    .expect("create engine");

    // 1. Wait for Loopback Lab to connect, complete SCRAM-SHA-256 SASL, and auto-join #relaypoint
    let connected = wait_until(Duration::from_secs(5), || {
        let _ = engine.drain_events(256);
        let snap = engine.snapshot();
        snap.servers.iter().any(|s| {
            s.config.id == "loopback-lab"
                && s.phase == ConnectionPhase::Connected
                && s.buffers.iter().any(|b| {
                    b.name == "#relaypoint"
                        && b.joined
                        && !b.members.is_empty()
                        && b.messages.iter().any(|m| m.reactions.iter().any(|r| r.emoji == "🚀"))
                })
        })
    });
    assert!(connected, "Loopback Lab should connect, authenticate, and join #relaypoint");

    // Verify inspector details (CAP, ISUPPORT, SASL)
    let inspector = engine
        .server_inspector("loopback-lab")
        .expect("loopback inspector");
    assert_eq!(inspector.network_name.as_deref(), Some("RelaypointLab"));
    assert!(inspector.caps_enabled.contains(&"sasl".to_string()));
    assert!(inspector.caps_enabled.contains(&"message-tags".to_string()));
    assert!(inspector.caps_enabled.contains(&"multi-prefix".to_string()));
    assert!(inspector.isupport.contains_key("PREFIX"));

    // Verify multi-prefix sorting (~@founder before @ops before %mod before +voice)
    let snap = engine.snapshot();
    let lab = snap
        .servers
        .iter()
        .find(|s| s.config.id == "loopback-lab")
        .unwrap();
    assert_eq!(lab.config.sasl_mechanism, SaslMechanism::ScramSha256);
    let chan = lab
        .buffers
        .iter()
        .find(|b| b.name == "#relaypoint")
        .unwrap();
    assert_eq!(chan.members[0].nick, "founder");
    assert_eq!(chan.members[0].prefixes, "~@");

    // 2. Trigger IRCv3 Showcase
    let res = engine.dispatch(EngineCommand::TriggerMockAction {
        server_id: "loopback-lab".to_string(),
        action: MockAction::EmitIrcv3Showcase {
            buffer: "#relaypoint".to_string(),
        },
    });
    assert!(res.ok);

    let showcase_ok = wait_until(Duration::from_secs(5), || {
        let _ = engine.drain_events(256);
        let snap = engine.snapshot();
        let lab = snap
            .servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .unwrap();
        let ch = lab
            .buffers
            .iter()
            .find(|b| b.name == "#relaypoint")
            .unwrap();
        let has_alice_chghost = ch
            .members
            .iter()
            .any(|m| m.nick == "alice" && m.host.as_deref() == Some("verified/alice"));
        let has_bob_away = ch.members.iter().any(|m| m.nick == "bob" && m.is_away);
        let has_redacted = ch.messages.iter().any(|m| m.redacted);
        let has_std_reply = ch
            .messages
            .iter()
            .any(|m| m.standard_reply_level.is_some());
        has_alice_chghost && has_bob_away && has_redacted && has_std_reply
    });
    assert!(showcase_ok, "IRCv3 showcase updates should apply cleanly");

    // 3. Fire 500-message burst and ensure all 500 are processed and persisted to SQLite FTS5
    let burst_res = engine.dispatch(EngineCommand::TriggerMockAction {
        server_id: "loopback-lab".to_string(),
        action: MockAction::BurstMessages {
            buffer: "#relaypoint".to_string(),
            count: 500,
        },
    });
    assert!(burst_res.ok);

    let burst_ok = wait_until(Duration::from_secs(5), || {
        let _ = engine.drain_events(1024);
        let snap = engine.snapshot();
        let lab = snap
            .servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .unwrap();
        let ch = lab
            .buffers
            .iter()
            .find(|b| b.name == "#relaypoint")
            .unwrap();
        ch.messages
            .iter()
            .filter(|m| m.content.contains("[Burst #"))
            .count()
            >= 500
    });
    assert!(burst_ok, "All 500 burst messages should arrive rapidly");

    // Give background batched SQLite writer a brief moment to flush final batch
    let search_ok = wait_until(Duration::from_secs(3), || {
        let hits = engine.search_history(&HistoryQuery {
            query: "Burst #500".to_string(),
            server_id: Some("loopback-lab".to_string()),
            buffer_name: Some("#relaypoint".to_string()),
            limit: Some(10),
        });
        !hits.is_empty()
    });
    assert!(search_ok, "Burst #500 should be indexed and searchable in SQLite FTS5");

    // 4. Send user input /msg to echo-bot and verify echo + bot reply + raw log masking
    let msg_res = engine.dispatch(EngineCommand::SendUserInput {
        server_id: "loopback-lab".to_string(),
        buffer_name: "#relaypoint".to_string(),
        input: "hello echo-bot!".to_string(),
    });
    assert!(msg_res.ok);

    let reply_ok = wait_until(Duration::from_secs(3), || {
        let events = engine.drain_events(256);
        let _ = events;
        let snap = engine.snapshot();
        let lab = snap
            .servers
            .iter()
            .find(|s| s.config.id == "loopback-lab")
            .unwrap();
        let ch = lab
            .buffers
            .iter()
            .find(|b| b.name == "#relaypoint")
            .unwrap();
        ch.messages
            .iter()
            .any(|m| m.sender_nick == "echo-bot" && m.reply_to_msgid.is_some())
    });
    assert!(reply_ok, "echo-bot should reply with +reply tag");

    // Raw log should exist and include CAP + AUTHENTICATE entries
    let raw = engine.raw_log("loopback-lab", 2000);
    assert!(raw.iter().any(|r| r.is_cap));
    assert!(raw.iter().any(|r| r.is_sasl));

    // Mention notification check
    let mut saw_notif = false;
    engine.dispatch(EngineCommand::TriggerMockAction {
        server_id: "loopback-lab".to_string(),
        action: MockAction::EmitMention {
            buffer: "#relaypoint".to_string(),
        },
    });
    let notif_ok = wait_until(Duration::from_secs(3), || {
        for ev in engine.drain_events(256) {
            if matches!(ev, EngineEvent::NotificationTriggered { .. }) {
                saw_notif = true;
            }
        }
        saw_notif
    });
    assert!(notif_ok, "Mention should trigger NotificationTriggered event");
}

#[test]
fn tls_fingerprint_verifier_matches_and_rejects_mismatch() {
    let cert_bytes = b"synthetic-der-certificate-payload-for-fingerprint-test";
    let expected_fp = sha256_fingerprint_colon(cert_bytes);
    let cert = CertificateDer::from(cert_bytes.as_slice());
    let server_name = ServerName::try_from("irc.example.org").unwrap();

    // Matching pinned fingerprint (without CA chain check, simulating self-signed pin)
    let observed = Arc::new(Mutex::new(TlsInspectorInfo::default()));
    let verifier = FingerprintAwareVerifier::new(
        Arc::new(RootCertStore::empty()),
        false,
        Some(expected_fp.clone()),
        observed.clone(),
    )
    .unwrap();
    let res = verifier.verify_server_cert(&cert, &[], &server_name, &[], UnixTime::now());
    assert!(res.is_ok());
    let info = observed.lock().unwrap();
    assert!(info.verified);
    assert_eq!(info.fingerprint_matched, Some(true));
    assert_eq!(info.observed_fingerprint.as_deref(), Some(expected_fp.as_str()));

    // Mismatched pinned fingerprint must reject
    let observed_bad = Arc::new(Mutex::new(TlsInspectorInfo::default()));
    let bad_verifier = FingerprintAwareVerifier::new(
        Arc::new(RootCertStore::empty()),
        false,
        Some("00:11:22:33:44:55".to_string()),
        observed_bad.clone(),
    )
    .unwrap();
    let bad_res =
        bad_verifier.verify_server_cert(&cert, &[], &server_name, &[], UnixTime::now());
    assert!(bad_res.is_err());
    let bad_info = observed_bad.lock().unwrap();
    assert!(!bad_info.verified);
    assert_eq!(bad_info.fingerprint_matched, Some(false));
}

#[test]
fn auto_auth_libera_sasl_fallback_pass_redaction_and_preferences() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (port, seen_lines_arc) = rt.block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_bg = seen.clone();

        tokio::spawn(async move {
            let Ok((socket, _)) = listener.accept().await else {
                return;
            };
            let (read_half, mut write_half) = tokio::io::split(socket);
            let mut lines = BufReader::new(read_half).lines();
            let mut saw_pass = false;
            let mut awaiting_plain = false;

            while let Ok(Some(line)) = lines.next_line().await {
                seen_bg.lock().unwrap().push(line.clone());
                if line.starts_with("PASS ") {
                    saw_pass = line == "PASS bouncer-secret";
                } else if line.starts_with("CAP LS") {
                    let _ = write_half
                        .write_all(b":mock.libera CAP * LS :sasl message-tags\r\n")
                        .await;
                } else if line.starts_with("CAP REQ") {
                    let _ = write_half
                        .write_all(b":mock.libera CAP * ACK :sasl message-tags\r\n")
                        .await;
                } else if line == "AUTHENTICATE SCRAM-SHA-256" {
                    let _ = write_half
                        .write_all(b":mock.libera 908 * PLAIN,EXTERNAL :are available SASL mechanisms\r\n")
                        .await;
                    let _ = write_half
                        .write_all(b":mock.libera 904 * :SASL authentication failed\r\n")
                        .await;
                } else if line == "AUTHENTICATE PLAIN" {
                    awaiting_plain = true;
                    let _ = write_half.write_all(b"AUTHENTICATE +\r\n").await;
                } else if awaiting_plain && line.starts_with("AUTHENTICATE ") {
                    awaiting_plain = false;
                    // Base64 of "\0libnick\0libera-pw" = "AGxpYm5pY2sAbGliZXJhLXB3"
                    if line == "AUTHENTICATE AGxpYm5pY2sAbGliZXJhLXB3" && saw_pass {
                        let _ = write_half
                            .write_all(b":mock.libera 900 libnick libnick!libnick@host libnick :You are now logged in as libnick\r\n")
                            .await;
                        let _ = write_half
                            .write_all(b":mock.libera 903 libnick :SASL authentication successful\r\n")
                            .await;
                    } else {
                        let _ = write_half
                            .write_all(b":mock.libera 904 libnick :SASL authentication failed\r\n")
                            .await;
                    }
                } else if line == "CAP END" {
                    let _ = write_half
                        .write_all(b":mock.libera 001 libnick :Welcome to Libera Mock\r\n")
                        .await;
                    let _ = write_half
                        .write_all(b":bob!bob@host PRIVMSG #test :urgent deploy ready\r\n")
                        .await;
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        });

        (port, seen)
    });
    let _guard = rt.enter();

    let temp_db = std::env::temp_dir().join(format!(
        "relaypoint-m1-test-{}.sqlite3",
        uuid::Uuid::new_v4()
    ));
    let db_str = temp_db.to_string_lossy().to_string();

    let engine = RelaypointEngine::new(
        EngineConfig {
            db_path: db_str.clone(),
            default_nick: "libnick".to_string(),
            skip_default_seed: true,
            disable_os_vault: true,
            ..Default::default()
        },
        None,
        std::ptr::null_mut(),
    )
    .expect("create engine with temp db");

    // Set custom highlight keyword + persisted preferences
    let kw_res = engine.dispatch(EngineCommand::SetHighlightKeywords {
        keywords: vec!["deploy".to_string()],
    });
    assert!(kw_res.ok);

    let add_res = engine.dispatch(EngineCommand::AddServer {
        config: ServerConfig {
            id: "libera-test".into(),
            name: "Libera Test".into(),
            host: "127.0.0.1".into(),
            port,
            use_tls: false,
            verify_tls: false,
            cert_fingerprint_sha256: None,
            client_cert_path: None,
            client_key_path: None,
            nick: "libnick".into(),
            alt_nick: "libnick_".into(),
            username: "libnick".into(),
            realname: "Libera Tester".into(),
            auth_method: AuthMethod::SaslOrNickServ,
            sasl_mechanism: SaslMechanism::Auto,
            sasl_username: String::new(), // blank -> falls back to `nick` ("libnick")
            sasl_password: "libera-pw".into(),
            clear_sasl_password: false,
            has_sasl_password: false,
            server_password: "bouncer-secret".into(),
            clear_server_password: false,
            has_server_password: false,
            nickserv_service: "NickServ".into(),
            auto_connect: true,
            auto_join: vec!["#test".into()],
            is_mock: false,
        },
    });
    assert!(add_res.ok);

    // Wait for SASL fallback authentication, 001 welcome, and highlight keyword message
    let ready = wait_until(Duration::from_secs(5), || {
        let _ = engine.drain_events(256);
        let snap = engine.snapshot();
        snap.servers.iter().any(|s| {
            s.config.id == "libera-test"
                && s.phase == ConnectionPhase::Connected
                && s.inspector.authenticated_account.as_deref() == Some("libnick")
                && s.buffers.iter().any(|b| {
                    b.name == "#test"
                        && b.messages
                            .iter()
                            .any(|m| m.content.contains("deploy") && m.is_highlight)
                })
        })
    });
    assert!(ready, "Libera mock TCP server should authenticate via 908 SCRAM->PLAIN fallback and highlight custom keyword");

    // Snapshot & raw logs must redact both PASS and SASL PLAIN payload, and NickServ IDENTIFY was not sent
    let snap = engine.snapshot();
    let srv = &snap.servers[0];
    assert!(srv.config.sasl_password.is_empty());
    assert!(srv.config.server_password.is_empty());
    assert!(srv.config.has_sasl_password);
    assert!(srv.config.has_server_password);
    assert_eq!(srv.inspector.secret_backend, "MemorySecretStore");

    let raw = engine.raw_log("libera-test", 500);
    assert!(raw.iter().any(|r| r.raw_line == "PASS [redacted]"));
    assert!(raw
        .iter()
        .any(|r| r.raw_line == "AUTHENTICATE [redacted SASL PLAIN payload]"));
    assert!(!raw.iter().any(|r| r.raw_line.contains("bouncer-secret")));
    assert!(!raw.iter().any(|r| r.raw_line.contains("AGxpYm5pY2sAbGliZXJhLXB3")));
    let wire_seen = seen_lines_arc.lock().unwrap();
    assert!(!wire_seen.iter().any(|l| l.contains("IDENTIFY")));

    // UpdateServer with empty password preserves existing password flags; clear flag wipes it
    let mut updated_cfg = srv.config.clone();
    updated_cfg.realname = "Updated Name".into();
    assert!(engine.dispatch(EngineCommand::UpdateServer { config: updated_cfg }).ok);
    let snap2 = engine.snapshot();
    assert!(snap2.servers[0].config.has_sasl_password);
    assert!(snap2.servers[0].config.has_server_password);

    let mut cleared_cfg = snap2.servers[0].config.clone();
    cleared_cfg.clear_sasl_password = true;
    assert!(engine.dispatch(EngineCommand::UpdateServer { config: cleared_cfg }).ok);
    let snap3 = engine.snapshot();
    assert!(!snap3.servers[0].config.has_sasl_password);
    assert!(snap3.servers[0].config.has_server_password);

    drop(engine);

    // Reopen same SQLite DB and verify preferencesJson persisted cleanly
    let engine_reopen = RelaypointEngine::new(
        EngineConfig {
            db_path: db_str,
            default_nick: "libnick".to_string(),
            skip_default_seed: true,
            disable_os_vault: true,
            ..Default::default()
        },
        None,
        std::ptr::null_mut(),
    )
    .unwrap();
    let reopen_snap = engine_reopen.snapshot();
    assert!(reopen_snap
        .preferences_json
        .as_deref()
        .is_some_and(|p| p.contains("deploy")));

    let _ = std::fs::remove_file(temp_db);
}

#[test]
fn nickserv_fallback_identifies_on_001_and_redacts_raw_log() {
    let engine = RelaypointEngine::new(
        EngineConfig {
            db_path: ":memory:".to_string(),
            default_nick: "alex".to_string(),
            skip_default_seed: true,
            disable_os_vault: true,
            ..Default::default()
        },
        None,
        std::ptr::null_mut(),
    )
    .unwrap();

    let res = engine.dispatch(EngineCommand::AddServer {
        config: ServerConfig {
            id: "nickserv-lab".into(),
            name: "NickServ Lab".into(),
            host: "loopback.relaypoint.local".into(),
            port: 6697,
            use_tls: false,
            verify_tls: false,
            cert_fingerprint_sha256: None,
            client_cert_path: None,
            client_key_path: None,
            nick: "alex".into(),
            alt_nick: "alex_".into(),
            username: "alex".into(),
            realname: "Alex".into(),
            auth_method: AuthMethod::NickServ,
            sasl_mechanism: SaslMechanism::Auto,
            sasl_username: String::new(),
            sasl_password: "relaypoint-demo".into(),
            clear_sasl_password: false,
            has_sasl_password: false,
            server_password: String::new(),
            clear_server_password: false,
            has_server_password: false,
            nickserv_service: "NickServ".into(),
            auto_connect: true,
            auto_join: vec!["#relaypoint".into()],
            is_mock: true,
        },
    });
    assert!(res.ok);

    let identified = wait_until(Duration::from_secs(5), || {
        let _ = engine.drain_events(256);
        let snap = engine.snapshot();
        snap.servers.iter().any(|s| {
            s.config.id == "nickserv-lab"
                && s.phase == ConnectionPhase::Connected
                && s.inspector.authenticated_account.as_deref() == Some("alex")
                && s.inspector.auth_status.contains("Authenticated via NickServ")
        })
    });
    assert!(identified, "NickServ-only mode should IDENTIFY on 001 and receive account confirmation");

    let raw = engine.raw_log("nickserv-lab", 500);
    assert!(raw.iter().any(|r| r.raw_line == "PRIVMSG NickServ :IDENTIFY [redacted]"));
    assert!(!raw.iter().any(|r| r.raw_line.contains("relaypoint-demo")));
}
