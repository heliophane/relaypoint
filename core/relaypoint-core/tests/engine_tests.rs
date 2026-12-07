use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use relaypoint_core::{
    sha256_fingerprint_colon, ConnectionPhase, EngineCommand, EngineConfig, EngineEvent,
    FingerprintAwareVerifier, MockAction, RelaypointEngine, TlsInspectorInfo,
};
use relaypoint_irc::SaslMechanism;
use relaypoint_storage::HistoryQuery;
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::RootCertStore;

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
