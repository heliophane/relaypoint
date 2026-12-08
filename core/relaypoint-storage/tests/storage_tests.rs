use std::collections::BTreeMap;

use relaypoint_irc::{AuthMethod, SaslMechanism};
use relaypoint_storage::{
    open_secret_store, sasl_secret_account, server_pass_secret_account, FileSecretStore,
    HistoryQuery, MemorySecretStore, SecretStore, Storage, StoredChannelSettings, StoredMessage,
    StoredServerConfig,
};

fn sample_server(id: &str) -> StoredServerConfig {
    StoredServerConfig {
        id: id.to_string(),
        name: "Test Network".to_string(),
        host: "irc.example.org".to_string(),
        port: 6697,
        use_tls: true,
        verify_tls: true,
        cert_fingerprint_sha256: Some("AA:BB:CC".to_string()),
        client_cert_path: None,
        client_key_path: None,
        nick: "alex".to_string(),
        alt_nick: "alex_".to_string(),
        username: "alex".to_string(),
        realname: "Alex".to_string(),
        auth_method: AuthMethod::SaslOrNickServ,
        sasl_mechanism: SaslMechanism::ScramSha256,
        sasl_username: "alex".to_string(),
        sasl_password: String::new(),
        sasl_password_ref: Some(sasl_secret_account(id)),
        server_password_ref: Some(server_pass_secret_account(id)),
        nickserv_service: "NickServ".to_string(),
        auto_connect: true,
        auto_join: vec!["#relaypoint".to_string(), "#rust".to_string()],
        is_mock: false,
    }
}

fn sample_message(
    id: &str,
    server_id: &str,
    buffer: &str,
    msgid: Option<&str>,
    ts: i64,
    nick: &str,
    content: &str,
) -> StoredMessage {
    StoredMessage {
        id: id.to_string(),
        server_id: server_id.to_string(),
        buffer_name: buffer.to_string(),
        msgid: msgid.map(str::to_string),
        reply_to_msgid: None,
        timestamp_ms: ts,
        kind: "privmsg".to_string(),
        sender_nick: nick.to_string(),
        sender_user: Some("u".to_string()),
        sender_host: Some("h".to_string()),
        sender_account: Some(nick.to_string()),
        sender_prefixes: "@".to_string(),
        content: content.to_string(),
        tags: BTreeMap::new(),
        is_highlight: false,
        is_echo: false,
        redacted: false,
        redacted_reason: None,
    }
}

#[test]
fn server_crud_and_channel_settings() {
    let db = Storage::open_in_memory().expect("open in-memory db");
    let srv = sample_server("srv-1");
    db.upsert_server(&srv).unwrap();

    let list = db.list_servers().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].sasl_mechanism, SaslMechanism::ScramSha256);
    assert_eq!(list[0].auto_join, vec!["#relaypoint", "#rust"]);

    db.upsert_channel_settings(&StoredChannelSettings {
        server_id: "srv-1".into(),
        channel_name: "#relaypoint".into(),
        auto_join: true,
        muted: false,
        highlight_words: vec!["deploy".into()],
        last_read_ts: 12345,
    })
    .unwrap();

    db.delete_server("srv-1").unwrap();
    assert!(db.list_servers().unwrap().is_empty());
}

#[test]
fn batch_insert_500_messages_redaction_reactions_and_fts_search() {
    let db = Storage::open_in_memory().unwrap();
    db.upsert_server(&sample_server("srv-1")).unwrap();
    db.upsert_server(&sample_server("srv-2")).unwrap();

    let mut batch = Vec::with_capacity(500);
    for i in 0..500 {
        batch.push(sample_message(
            &format!("id-{i}"),
            "srv-1",
            if i % 2 == 0 { "#relaypoint" } else { "#rust" },
            Some(&format!("msg-{i}")),
            1_700_000_000_000 + i as i64,
            if i % 3 == 0 { "alice" } else { "bob" },
            &format!("Benchmark line {i} testing IRCv3-tags #relaypoint"),
        ));
    }
    batch.push(sample_message(
        "id-other",
        "srv-2",
        "#other",
        Some("msg-other"),
        1_700_000_001_000,
        "carol",
        "Completely unrelated server message with foo-bar",
    ));

    db.insert_messages_batch(&batch).unwrap();

    let recent = db
        .load_recent_messages("srv-1", "#relaypoint", 50, None)
        .unwrap();
    assert_eq!(recent.len(), 50);
    assert!(recent.first().unwrap().timestamp_ms < recent.last().unwrap().timestamp_ms);

    // Redaction
    let redacted_rows = db
        .redact_message("srv-1", "msg-10", Some("typo"))
        .unwrap();
    assert_eq!(redacted_rows, 1);

    // Reactions
    db.add_reaction("srv-1", "msg-12", "alice", "🚀", 1_700_000_002_000)
        .unwrap();
    db.add_reaction("srv-1", "msg-12", "alice", "🚀", 1_700_000_002_000)
        .unwrap();
    db.add_reaction("srv-1", "msg-12", "bob", "👍", 1_700_000_002_001)
        .unwrap();
    let reactions = db
        .load_reactions_for_msgids("srv-1", &["msg-12".into()])
        .unwrap();
    assert_eq!(reactions.get("msg-12").unwrap().len(), 2);

    // Search with IRC punctuation like `#`, `-`, and channel scoping
    let hits = db
        .search_messages(&HistoryQuery {
            query: "#relaypoint IRCv3-tags".into(),
            server_id: Some("srv-1".into()),
            buffer_name: Some("#relaypoint".into()),
            limit: Some(25),
        })
        .unwrap();
    assert_eq!(hits.len(), 25);
    assert!(hits.iter().all(|h| h.buffer_name == "#relaypoint"));

    // Search with quotes / special chars should not error
    let special_hits = db
        .search_messages(&HistoryQuery {
            query: "\"foo-bar\" :unrelated".into(),
            server_id: None,
            buffer_name: None,
            limit: None,
        })
        .unwrap();
    assert_eq!(special_hits.len(), 1);
    assert_eq!(special_hits[0].sender_nick, "carol");

    // Redacted content should no longer match original benchmark text
    let after_redact = db
        .search_messages(&HistoryQuery {
            query: "\"line 10\"".into(),
            server_id: Some("srv-1".into()),
            buffer_name: None,
            limit: Some(10),
        })
        .unwrap();
    assert!(!after_redact.iter().any(|h| h.msgid.as_deref() == Some("msg-10")));
}

#[test]
fn memory_secret_store_preferences_and_legacy_password_migration() {
    // Ephemeral vault (`open_secret_store(false)`) must stay completely in-memory
    let store = open_secret_store(false);
    assert_eq!(store.backend_name(), "MemorySecretStore");

    let mem = MemorySecretStore::new();
    let sasl_key = sasl_secret_account("srv-legacy");
    let pass_key = server_pass_secret_account("srv-legacy");
    assert_eq!(mem.get_secret(&sasl_key).unwrap(), None);
    mem.set_secret(&sasl_key, "hunter2").unwrap();
    mem.set_secret(&pass_key, "bouncerpass").unwrap();
    assert_eq!(mem.get_secret(&sasl_key).unwrap().as_deref(), Some("hunter2"));
    assert_eq!(mem.get_secret(&pass_key).unwrap().as_deref(), Some("bouncerpass"));
    mem.delete_secret(&pass_key).unwrap();
    assert_eq!(mem.get_secret(&pass_key).unwrap(), None);

    // Preferences & legacy schema migration simulation
    let db = Storage::open_in_memory().unwrap();
    db.set_preference("user_preferences", r#"{"highlightKeywords":["deploy","urgent"]}"#)
        .unwrap();
    assert_eq!(
        db.get_preference("user_preferences").unwrap().as_deref(),
        Some(r#"{"highlightKeywords":["deploy","urgent"]}"#)
    );

    let mut legacy = sample_server("srv-legacy");
    legacy.sasl_password = "legacy-plaintext-password".into();
    legacy.sasl_password_ref = None;
    legacy.auth_method = AuthMethod::NickServ;
    legacy.nickserv_service = "AuthServ".into();
    db.upsert_server(&legacy).unwrap();

    db.scrub_legacy_sasl_password("srv-legacy", &sasl_key).unwrap();
    let list = db.list_servers().unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].sasl_password.is_empty());
    assert_eq!(list[0].sasl_password_ref.as_deref(), Some(sasl_key.as_str()));
    assert_eq!(list[0].auth_method, AuthMethod::NickServ);
    assert_eq!(list[0].nickserv_service, "AuthServ");
}

#[test]
fn file_secret_store_persistence_permissions_and_tamper_detection() {
    let dir = std::env::temp_dir().join(format!(
        "rp-sec-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();

    let key = sasl_secret_account("srv-file");
    {
        let store = FileSecretStore::new(&dir);
        assert_eq!(store.backend_name(), "Encrypted File Vault");
        assert_eq!(store.get_secret(&key).unwrap(), None);
        store.set_secret(&key, "super-secret-sasl").unwrap();
    }

    // Reopen fresh instance against the same directory
    let reopened = FileSecretStore::new(&dir);
    assert_eq!(
        reopened.get_secret(&key).unwrap().as_deref(),
        Some("super-secret-sasl")
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let vault_mode = std::fs::metadata(dir.join("secrets.enc"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        let key_mode = std::fs::metadata(dir.join("master.key"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(vault_mode, 0o600);
        assert_eq!(key_mode, 0o600);
    }

    // Delete removes entry
    reopened.delete_secret(&key).unwrap();
    assert_eq!(reopened.get_secret(&key).unwrap(), None);

    // Tamper check
    reopened.set_secret(&key, "integrity-check").unwrap();
    let mut raw = std::fs::read(dir.join("secrets.enc")).unwrap();
    let last = raw.len() - 1;
    raw[last] ^= 0xFF;
    std::fs::write(dir.join("secrets.enc"), &raw).unwrap();
    assert!(reopened.get_secret(&key).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unread_persistence_pagination_probe_and_import_from_db() {
    let dir = std::env::temp_dir().join(format!(
        "rp-import-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let src_path = dir.join("source.db");
    let dst_path = dir.join("dest.db");

    {
        let src = Storage::open(&src_path).unwrap();
        src.upsert_server(&sample_server("srv-1")).unwrap();
        src.set_preference("user_preferences", r#"{"highlightKeywords":["alert"]}"#)
            .unwrap();

        let mut msg_hl = sample_message(
            "m-2",
            "srv-1",
            "#ops",
            Some("msgid-2"),
            2_000,
            "alice",
            "alert: disk high",
        );
        msg_hl.is_highlight = true;

        let mut msg_echo = sample_message(
            "m-3",
            "srv-1",
            "#ops",
            Some("msgid-3"),
            3_000,
            "alex",
            "my own reply",
        );
        msg_echo.is_echo = true;

        src.insert_messages_batch(&[
            sample_message("m-1", "srv-1", "#ops", Some("msgid-1"), 1_000, "bob", "older msg"),
            msg_hl,
            msg_echo,
            sample_message("m-4", "srv-1", "#legacy", Some("msgid-4"), 4_000, "bob", "legacy chan"),
        ])
        .unwrap();
        src.add_reaction("srv-1", "msgid-2", "bob", "🔥", 2_500).unwrap();

        // Mark #ops read at ts=1000 so m-2 (2000) is unread/mention, m-3 is echo (ignored)
        src.update_last_read_ts("srv-1", "#ops", 1_000).unwrap();
        // #newdm has baseline 0 -> incoming msg counts as unread
        src.ensure_unread_baseline("srv-1", "bob").unwrap();
        src.insert_messages_batch(&[sample_message(
            "m-5",
            "srv-1",
            "bob",
            Some("msgid-5"),
            5_000,
            "bob",
            "dm ping",
        )])
        .unwrap();

        assert!(src.has_messages_before("srv-1", "#ops", 2_000).unwrap());
        assert!(!src.has_messages_before("srv-1", "#ops", 1_000).unwrap());

        let unreads = src.load_unread_counts("srv-1").unwrap();
        assert_eq!(unreads.get("#ops"), Some(&(1, 1)));
        assert_eq!(unreads.get("bob"), Some(&(1, 0)));
        assert_eq!(unreads.get("#legacy"), None);
    }

    let dst = Storage::open(&dst_path).unwrap();
    let report = dst.import_from_db(&src_path, false).unwrap();
    assert_eq!(report.servers_imported, 1);
    assert_eq!(report.messages_imported, 5);
    assert_eq!(report.reactions_imported, 1);
    assert_eq!(report.channel_settings_imported, 2);
    assert!(report.preferences_imported);
    assert_eq!(report.servers_needing_credentials.len(), 1);

    // Imported messages must be indexed in FTS5 and unreads preserved
    let hits = dst
        .search_messages(&HistoryQuery {
            query: "disk high".into(),
            server_id: Some("srv-1".into()),
            buffer_name: Some("#ops".into()),
            limit: Some(10),
        })
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(dst.load_unread_counts("srv-1").unwrap().get("#ops"), Some(&(1, 1)));

    // Imported server refs were cleared so stale OS keychain refs don't linger
    let imported_srv = &dst.list_servers().unwrap()[0];
    assert!(imported_srv.sasl_password_ref.is_none());
    assert!(imported_srv.server_password_ref.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}
