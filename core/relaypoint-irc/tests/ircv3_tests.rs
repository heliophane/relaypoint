use std::num::NonZeroU32;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use pbkdf2::pbkdf2_hmac;
use relaypoint_irc::{
    chunk_cap_req, encode_authenticate_chunks, escape_tag_value, format_ctcp_action, hmac_sha256,
    parse_ctcp, parse_user_input, strip_formatting, unescape_tag_value, BatchOutcome, BatchTracker,
    CapAction, CapPhase, CapState, IrcMessage, IrcTags, IsupportState, LabelTracker, Prefix,
    SaslCredentials, SaslMechanism, SaslSession, SaslStep, StandardReply, StandardReplyLevel,
    UserCommand,
};
use sha2::{Digest, Sha256};

#[test]
fn tag_escaping_and_unescaping_roundtrip() {
    let raw = r"@time=2026-12-07T14:00:00.000Z;+reply=msg-123;display=hello\sworld\:line\r\n\\end;empty=;flag;trailing=ok\:yes";
    let tags = IrcTags::parse(raw);

    assert_eq!(tags.get("time"), Some("2026-12-07T14:00:00.000Z"));
    assert_eq!(tags.reply_to(), Some("msg-123"));
    assert_eq!(
        tags.get("display"),
        Some("hello world;line\r\n\\end")
    );
    assert_eq!(tags.get("trailing"), Some("ok;yes"));
    assert!(tags.contains("empty"));
    assert_eq!(tags.get("empty"), None);
    assert!(tags.contains("flag"));
    assert!(IrcTags::is_client_only("+reply"));
    assert!(!IrcTags::is_client_only("time"));

    // Unknown escape `\a` -> `a`, lone trailing `\` dropped
    assert_eq!(unescape_tag_value(r"\a\b\"), "ab");

    let original = "a;b c\\d\re\nf";
    let escaped = escape_tag_value(original);
    assert_eq!(unescape_tag_value(&escaped), original);
}

#[test]
fn server_time_and_ircv3_helper_tags() {
    let tags = IrcTags::parse(
        "@time=2026-12-07T12:34:56.789Z;msgid=m-42;account=alice;label=rp-7;batch=b1;+reply=m-41;+draft/react=🚀;+typing=active",
    );
    assert_eq!(tags.msgid(), Some("m-42"));
    assert!(tags.server_time_ms().is_some());
    assert_eq!(tags.account(), Some("alice"));
    assert_eq!(tags.label(), Some("rp-7"));
    assert_eq!(tags.batch(), Some("b1"));
    assert_eq!(tags.reply_to(), Some("m-41"));
    assert_eq!(tags.reaction(), Some("🚀"));
    assert_eq!(tags.typing(), Some("active"));
}

#[test]
fn parse_and_serialize_messages_with_tags_and_prefixes() {
    let wire = "@time=2026-12-07T12:00:00.000Z;msgid=abc :alice!~a@example.org PRIVMSG #relaypoint :hello :world";
    let msg = IrcMessage::parse(wire).expect("valid IRCv3 line");
    assert_eq!(msg.tags.msgid(), Some("abc"));
    assert_eq!(
        msg.prefix,
        Some(Prefix::User {
            nick: "alice".into(),
            user: Some("~a".into()),
            host: Some("example.org".into()),
        })
    );
    assert_eq!(msg.command, "PRIVMSG");
    assert_eq!(msg.params, vec!["#relaypoint", "hello :world"]);

    let reserialized = msg.to_wire();
    let reparsed = IrcMessage::parse(&reserialized).expect("re-parse");
    assert_eq!(reparsed, msg);

    // Trailing parameter starting with colon must keep colon on wire
    let colon_msg = IrcMessage::privmsg("#test", ":leading");
    assert_eq!(colon_msg.to_wire(), "PRIVMSG #test ::leading");
    assert_eq!(IrcMessage::parse(&colon_msg.to_wire()).unwrap(), colon_msg);

    // Empty trailing parameter
    let empty_msg = IrcMessage::privmsg("#test", "");
    assert_eq!(empty_msg.to_wire(), "PRIVMSG #test :");
    assert_eq!(IrcMessage::parse(&empty_msg.to_wire()).unwrap(), empty_msg);
}

#[test]
fn parse_bytes_latin1_fallback_and_ctcp_stripping() {
    // Invalid UTF-8 byte 0xE9 ('é' in Latin-1)
    let raw = b":bob!b@h PRIVMSG #chan :caf\xe9\r\n";
    let msg = IrcMessage::parse_bytes(raw).expect("latin1 fallback");
    assert_eq!(msg.trailing(), Some("café"));

    let action = format_ctcp_action("waves to everyone");
    let ctcp = parse_ctcp(&action).expect("ctcp");
    assert_eq!(ctcp.command, "ACTION");
    assert_eq!(ctcp.body, Some("waves to everyone"));

    let formatted = "\x02bold\x02 \x0304,02colored\x03 text\x0F, comma \x0312,notbg";
    assert_eq!(strip_formatting(formatted), "bold colored text, comma ,notbg");
}

#[test]
fn cap_302_multiline_negotiation_and_cap_notify() {
    let mut cap = CapState::new();
    let ls = cap.start_ls();
    assert_eq!(ls.to_wire(), "CAP LS 302");
    assert_eq!(cap.phase, CapPhase::Listing);

    // Multiline LS *
    let ls1 = IrcMessage::parse(
        ":irc.example CAP * LS * :sasl=PLAIN,SCRAM-SHA-256 message-tags server-time cap-notify batch",
    )
    .unwrap();
    assert_eq!(cap.handle_cap_message(&ls1, true), CapAction::None);

    let ls2 = IrcMessage::parse(
        ":irc.example CAP * LS :chghost setname away-notify account-notify multi-prefix echo-message labeled-response standard-replies",
    )
    .unwrap();
    let action = cap.handle_cap_message(&ls2, true);
    let CapAction::SendMessages(reqs) = action else {
        panic!("expected CAP REQ messages");
    };
    assert!(!reqs.is_empty());
    assert_eq!(cap.phase, CapPhase::Requesting);

    // ACK all requested caps
    let mut all_acked = Vec::new();
    for req in &reqs {
        all_acked.push(req.param(1).unwrap().to_string());
    }
    let ack_line = format!(":irc.example CAP * ACK :{}", all_acked.join(" "));
    let ack_msg = IrcMessage::parse(&ack_line).unwrap();
    let next = cap.handle_cap_message(&ack_msg, true);
    match next {
        CapAction::StartSasl { available_mechs } => {
            assert!(available_mechs.contains(&"SCRAM-SHA-256".to_string()));
        }
        other => panic!("expected StartSasl, got {other:?}"),
    }
    assert_eq!(cap.phase, CapPhase::Authenticating);

    // Finish SASL
    let end_msg = cap.finish_negotiation().expect("CAP END");
    assert_eq!(end_msg.to_wire(), "CAP END");
    assert_eq!(cap.phase, CapPhase::Finished);

    // cap-notify NEW & DEL
    let new_msg = IrcMessage::parse(":irc.example CAP alice NEW :draft/message-redaction").unwrap();
    match cap.handle_cap_message(&new_msg, true) {
        CapAction::SendMessages(reqs) => {
            assert_eq!(reqs[0].to_wire(), "CAP REQ draft/message-redaction");
        }
        other => panic!("expected auto CAP REQ on NEW, got {other:?}"),
    }

    let del_msg = IrcMessage::parse(":irc.example CAP alice DEL :batch").unwrap();
    match cap.handle_cap_message(&del_msg, true) {
        CapAction::CapsUpdated { removed, .. } => {
            assert_eq!(removed, vec!["batch".to_string()]);
            assert!(!cap.enabled.contains("batch"));
        }
        other => panic!("expected CapsUpdated, got {other:?}"),
    }

    // Chunking check for large capability sets
    let many: Vec<String> = (0..40).map(|i| format!("draft/capability-number-{i:02}")).collect();
    let chunked = chunk_cap_req(&many);
    assert!(chunked.len() >= 2);
    for msg in chunked {
        assert!(msg.to_wire().len() <= 510);
    }
}

#[test]
fn cap_nak_continues_without_stalling() {
    let mut cap = CapState::new();
    cap.start_ls();
    let ls = IrcMessage::parse(":srv CAP * LS :message-tags echo-message").unwrap();
    let CapAction::SendMessages(_) = cap.handle_cap_message(&ls, false) else {
        panic!("expected CAP REQ");
    };
    let ack = IrcMessage::parse(":srv CAP * ACK :message-tags").unwrap();
    assert_eq!(cap.handle_cap_message(&ack, false), CapAction::None);

    let nak = IrcMessage::parse(":srv CAP * NAK :echo-message").unwrap();
    match cap.handle_cap_message(&nak, false) {
        CapAction::EndNegotiation(m) => assert_eq!(m.to_wire(), "CAP END"),
        other => panic!("expected EndNegotiation after NAK, got {other:?}"),
    }
    assert!(cap.enabled.contains("message-tags"));
    assert!(cap.rejected.contains("echo-message"));
}

#[test]
fn sasl_plain_and_external_chunking() {
    // 300-byte raw payload encodes to exactly 400 base64 bytes -> requires trailing `AUTHENTICATE +`
    let exact_300 = vec![b'a'; 300];
    let chunks = encode_authenticate_chunks(&exact_300);
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0].param(0).unwrap().len(), 400);
    assert_eq!(chunks[1].to_wire(), "AUTHENTICATE +");

    // PLAIN flow
    let creds = SaslCredentials {
        mechanism: SaslMechanism::Plain,
        username: "alice".into(),
        password: "secret".into(),
        authzid: None,
    };
    let (mut session, start) =
        SaslSession::start(creds, &["PLAIN".into()], false).expect("start PLAIN");
    assert_eq!(start.to_wire(), "AUTHENTICATE PLAIN");

    let step = session.handle_message(&IrcMessage::authenticate("+"));
    let SaslStep::Send(msgs) = step else {
        panic!("expected PLAIN response");
    };
    let expected = B64.encode(b"\0alice\0secret");
    assert_eq!(msgs[0].param(0), Some(expected.as_str()));

    let ok = session.handle_message(&IrcMessage::new("903", vec!["alice".into(), "SASL ok".into()]));
    assert!(matches!(ok, SaslStep::Succeeded(_)));

    // EXTERNAL flow
    let ext_creds = SaslCredentials {
        mechanism: SaslMechanism::External,
        username: String::new(),
        password: String::new(),
        authzid: None,
    };
    let (mut ext_sess, ext_start) =
        SaslSession::start(ext_creds, &["EXTERNAL".into()], true).expect("start EXTERNAL");
    assert_eq!(ext_start.to_wire(), "AUTHENTICATE EXTERNAL");
    match ext_sess.handle_message(&IrcMessage::authenticate("+")) {
        SaslStep::Send(msgs) => assert_eq!(msgs[0].to_wire(), "AUTHENTICATE +"),
        other => panic!("expected AUTHENTICATE +, got {other:?}"),
    }
}

#[test]
fn sasl_scram_sha256_handshake_and_tamper_rejection() {
    let creds = SaslCredentials {
        mechanism: SaslMechanism::ScramSha256,
        username: "alice".into(),
        password: "correct-horse-battery".into(),
        authzid: None,
    };
    let client_nonce = "cNonce123".to_string();
    let (mut session, start) = SaslSession::start_scram_with_nonce(creds.clone(), client_nonce.clone());
    assert_eq!(start.to_wire(), "AUTHENTICATE SCRAM-SHA-256");

    // Server sends `AUTHENTICATE +`
    let SaslStep::Send(cf_msgs) = session.handle_message(&IrcMessage::authenticate("+")) else {
        panic!("expected client-first");
    };
    let client_first_bytes = B64.decode(cf_msgs[0].param(0).unwrap()).unwrap();
    let client_first = String::from_utf8(client_first_bytes).unwrap();
    assert_eq!(client_first, "n,,n=alice,r=cNonce123");

    // Server computes legitimate server-first and server-final
    let salt = b"salty-bytes-1234";
    let iterations = 4096u32;
    let combined_nonce = format!("{client_nonce}sNonce456");
    let server_first = format!("r={combined_nonce},s={},i={iterations}", B64.encode(salt));

    let challenge1 = IrcMessage::authenticate(B64.encode(server_first.as_bytes()));
    let SaslStep::Send(cfin_msgs) = session.handle_message(&challenge1) else {
        panic!("expected client-final");
    };
    let client_final_str =
        String::from_utf8(B64.decode(cfin_msgs[0].param(0).unwrap()).unwrap()).unwrap();
    assert!(client_final_str.contains(&format!("r={combined_nonce}")));

    // Reconstruct expected ServerSignature independently
    let mut salted = [0u8; 32];
    pbkdf2_hmac::<Sha256>(
        creds.password.as_bytes(),
        salt,
        NonZeroU32::new(iterations).unwrap().get(),
        &mut salted,
    );
    let client_key = hmac_sha256(&salted, b"Client Key");
    let stored_key: [u8; 32] = Sha256::digest(client_key).into();
    let auth_message = format!(
        "n=alice,r={client_nonce},{server_first},c={},r={combined_nonce}",
        B64.encode(b"n,,")
    );
    let client_sig = hmac_sha256(&stored_key, auth_message.as_bytes());
    let mut expected_proof = [0u8; 32];
    for i in 0..32 {
        expected_proof[i] = client_key[i] ^ client_sig[i];
    }
    assert!(client_final_str.ends_with(&format!(",p={}", B64.encode(expected_proof))));

    let server_key = hmac_sha256(&salted, b"Server Key");
    let server_sig = hmac_sha256(&server_key, auth_message.as_bytes());

    // Tampered signature must fail
    let mut cloned_session = session.clone();
    let bad_server_final = format!("v={}", B64.encode([0u8; 32]));
    let bad_step = cloned_session.handle_message(&IrcMessage::authenticate(B64.encode(bad_server_final)));
    assert!(matches!(bad_step, SaslStep::Failed(_)));

    // Valid signature succeeds and sends AUTHENTICATE +
    let server_final = format!("v={}", B64.encode(server_sig));
    let final_step = session.handle_message(&IrcMessage::authenticate(B64.encode(server_final)));
    match final_step {
        SaslStep::Send(msgs) => assert_eq!(msgs[0].to_wire(), "AUTHENTICATE +"),
        other => panic!("expected final AUTHENTICATE +, got {other:?}"),
    }
    let done = session.handle_message(&IrcMessage::new("903", vec!["alice".into(), "ok".into()]));
    assert!(matches!(done, SaslStep::Succeeded(_)));
}

#[test]
fn isupport_005_parsing_removal_and_multiprefix() {
    let mut isup = IsupportState::new();
    isup.apply_005(&[
        "alex".into(),
        "NETWORK=RelaypointLab".into(),
        "PREFIX=(qaohv)~&@%+".into(),
        "CHANTYPES=#&".into(),
        "CASEMAPPING=ascii".into(),
        "UTF8ONLY".into(),
        "LINELEN=512".into(),
        "are supported by this server".into(),
    ]);

    assert_eq!(isup.network(), Some("RelaypointLab"));
    assert_eq!(isup.casemapping(), "ascii");
    assert_eq!(isup.linelen(), Some(512));
    assert!(isup.utf8only());
    assert!(isup.is_channel("#relaypoint"));
    assert!(!isup.is_channel("alice"));
    assert_eq!(isup.mode_to_sigil('o'), Some('@'));
    assert_eq!(isup.sigil_to_mode('%'), Some('h'));
    assert_eq!(isup.prefix_rank('~'), Some(0));
    assert_eq!(isup.prefix_rank('+'), Some(4));

    let (prefixes, nick) = isup.split_nick_prefixes("+@~alice");
    assert_eq!(prefixes, "~@+");
    assert_eq!(nick, "alice");

    // Token removal with -TOKEN
    isup.apply_005(&[
        "alex".into(),
        "-UTF8ONLY".into(),
        "are supported".into(),
    ]);
    assert!(!isup.utf8only());
}

#[test]
fn batch_labels_standard_replies_and_commands() {
    let mut batches = BatchTracker::new();
    let start = IrcMessage::parse("BATCH +hist1 chathistory #relaypoint").unwrap();
    assert!(matches!(
        batches.handle_batch_command(&start, 1000),
        Some(BatchOutcome::Started(_))
    ));
    assert_eq!(batches.active_count(), 1);

    // Nested child batch inside hist1
    let child_start = IrcMessage::parse("@batch=hist1 BATCH +sub1 labeled-response").unwrap();
    assert!(matches!(
        batches.handle_batch_command(&child_start, 1005),
        Some(BatchOutcome::Started(_))
    ));
    assert_eq!(batches.active_count(), 2);

    let inner_msg = IrcMessage::parse("@batch=hist1;msgid=m1 :alice!a@h PRIVMSG #relaypoint :hi").unwrap();
    assert!(batches.push_if_batched(inner_msg));

    let child_end = IrcMessage::parse("BATCH -sub1").unwrap();
    assert!(matches!(
        batches.handle_batch_command(&child_end, 1010),
        Some(BatchOutcome::Completed(_))
    ));

    let end = IrcMessage::parse("BATCH -hist1").unwrap();
    let Some(BatchOutcome::Completed(completed)) = batches.handle_batch_command(&end, 1020) else {
        panic!("expected completed hist1");
    };
    assert_eq!(completed.batch_type, "chathistory");
    assert_eq!(completed.messages.len(), 1);
    assert_eq!(batches.completed_count, 2);

    // Label tracker
    let mut labels = LabelTracker::new();
    let l1 = labels.allocate("WHOIS alice");
    let l2 = labels.allocate("JOIN #test");
    assert_ne!(l1, l2);
    assert_eq!(labels.pending_count(), 2);
    assert_eq!(labels.resolve(&l1), Some("WHOIS alice".to_string()));
    assert_eq!(labels.pending_count(), 1);

    // Standard replies
    let fail = IrcMessage::parse("FAIL REDACT CANNOT_REDACT #relaypoint m-1 :Message too old").unwrap();
    let parsed_fail = StandardReply::parse(&fail).expect("FAIL reply");
    assert_eq!(parsed_fail.level, StandardReplyLevel::Fail);
    assert_eq!(parsed_fail.target_command, "REDACT");
    assert_eq!(parsed_fail.code, "CANNOT_REDACT");
    assert_eq!(parsed_fail.context, vec!["#relaypoint", "m-1"]);
    assert_eq!(parsed_fail.description, "Message too old");

    // User slash commands
    assert_eq!(
        parse_user_input("/join relaypoint secret", None).unwrap(),
        UserCommand::Join {
            channel: "#relaypoint".into(),
            key: Some("secret".into())
        }
    );
    assert_eq!(
        parse_user_input("/msg alice hello there", None).unwrap(),
        UserCommand::Msg {
            target: "alice".into(),
            text: "hello there".into()
        }
    );
    assert_eq!(
        parse_user_input("/me dances", Some("#relaypoint")).unwrap(),
        UserCommand::Action {
            target: "#relaypoint".into(),
            text: "dances".into()
        }
    );
    assert_eq!(
        parse_user_input("/raw PING :12345", None).unwrap(),
        UserCommand::Raw {
            line: "PING :12345".into()
        }
    );
    assert_eq!(
        parse_user_input("//notacommand", Some("#relaypoint")).unwrap(),
        UserCommand::Say {
            target: "#relaypoint".into(),
            text: "/notacommand".into()
        }
    );
}

#[test]
fn sasl_auto_falls_back_from_scram_to_plain_on_908_or_prechallenge_904() {
    let creds = SaslCredentials {
        mechanism: SaslMechanism::Auto,
        username: "alice".into(),
        password: "secret".into(),
        authzid: None,
    };

    // Unvalued `CAP LS :sasl` -> Auto tries SCRAM-SHA-256 first, server rejects via 908 + 904
    let (mut session, first) = SaslSession::start(creds.clone(), &[], false).expect("start auto");
    assert_eq!(first.to_wire(), "AUTHENTICATE SCRAM-SHA-256");

    let r908 = IrcMessage::parse(":srv 908 * PLAIN,EXTERNAL :are available SASL mechanisms").unwrap();
    let SaslStep::Send(fallback_msgs) = session.handle_message(&r908) else {
        panic!("expected AUTHENTICATE PLAIN fallback after 908");
    };
    assert_eq!(fallback_msgs[0].to_wire(), "AUTHENTICATE PLAIN");
    assert_eq!(session.mechanism_name(), "PLAIN");

    // Server may also send trailing 904 for the rejected SCRAM attempt; ignore it once
    let trailing_904 = IrcMessage::parse(":srv 904 * :SASL authentication failed").unwrap();
    assert_eq!(session.handle_message(&trailing_904), SaslStep::None);

    // Server now challenges PLAIN
    let SaslStep::Send(plain_resp) = session.handle_message(&IrcMessage::authenticate("+")) else {
        panic!("expected PLAIN response");
    };
    assert_eq!(plain_resp[0].param(0), Some(B64.encode(b"\0alice\0secret").as_str()));

    let ok = session.handle_message(&IrcMessage::new("903", vec!["alice".into(), "SASL ok".into()]));
    assert!(matches!(ok, SaslStep::Succeeded(_)));

    // Direct pre-challenge 904 fallback
    let (mut sess2, first2) = SaslSession::start(creds, &[], false).expect("start auto 2");
    assert_eq!(first2.to_wire(), "AUTHENTICATE SCRAM-SHA-256");
    let SaslStep::Send(fb2) = sess2.handle_message(&trailing_904) else {
        panic!("expected PLAIN fallback on pre-challenge 904");
    };
    assert_eq!(fb2[0].to_wire(), "AUTHENTICATE PLAIN");
    let SaslStep::Send(_) = sess2.handle_message(&IrcMessage::authenticate("+")) else {
        panic!("expected PLAIN payload");
    };
    // Post-challenge 904 (bad password) must fail
    assert!(matches!(sess2.handle_message(&trailing_904), SaslStep::Failed(_)));

    // PASS message formatting
    assert_eq!(IrcMessage::pass("hunter2").to_wire(), "PASS hunter2");
}
