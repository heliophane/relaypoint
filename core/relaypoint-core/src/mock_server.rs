use std::collections::HashSet;
use std::num::NonZeroU32;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chrono::Utc;
use pbkdf2::pbkdf2_hmac;
use relaypoint_irc::{hmac_sha256, IrcMessage};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::mpsc;

use crate::models::{MockAction, ServerConfig};

const MOCK_SERVER_HOST: &str = "loopback.relaypoint.local";

struct MockSessionState {
    nick: String,
    username: String,
    account: Option<String>,
    server_password: Option<String>,
    registered: bool,
    caps_enabled: HashSet<String>,
    joined_channels: HashSet<String>,
    msg_seq: u64,
    batch_seq: u64,
    sasl_mech: Option<String>,
    sasl_scram_expected_proof: Option<[u8; 32]>,
    sasl_scram_server_sig: Option<[u8; 32]>,
    sasl_user_pending: Option<String>,
}

impl MockSessionState {
    fn new(config: &ServerConfig) -> Self {
        Self {
            nick: config.nick.clone(),
            username: config.username.clone(),
            account: None,
            server_password: None,
            registered: false,
            caps_enabled: HashSet::new(),
            joined_channels: HashSet::new(),
            msg_seq: 1,
            batch_seq: 1,
            sasl_mech: None,
            sasl_scram_expected_proof: None,
            sasl_scram_server_sig: None,
            sasl_user_pending: None,
        }
    }

    fn next_msgid(&mut self) -> String {
        let id = format!("mock-msg-{:06}", self.msg_seq);
        self.msg_seq += 1;
        id
    }

    fn next_batch_ref(&mut self, prefix: &str) -> String {
        let id = format!("{prefix}{}", self.batch_seq);
        self.batch_seq += 1;
        id
    }

    fn now_iso(&self) -> String {
        Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    }

    fn has_cap(&self, cap: &str) -> bool {
        self.caps_enabled.contains(cap)
    }
}

/// Spawns an authentic in-process IRCv3 loopback server over a Tokio `DuplexStream`.
pub fn spawn_mock_irc_server(
    stream: DuplexStream,
    mut control_rx: mpsc::UnboundedReceiver<MockAction>,
    config: ServerConfig,
    expected_password: Option<String>,
) {
    tokio::spawn(async move {
        let (read_half, mut write_half) = tokio::io::split(stream);
        let mut lines = BufReader::new(read_half).lines();
        let mut state = MockSessionState::new(&config);
        let expected_sasl_password = expected_password
            .filter(|s| !s.is_empty())
            .or_else(|| (!config.sasl_password.is_empty()).then_some(config.sasl_password.clone()))
            .unwrap_or_else(|| "relaypoint-demo".to_string());

        loop {
            tokio::select! {
                line_res = lines.next_line() => {
                    match line_res {
                        Ok(Some(raw)) => {
                            let Ok(msg) = IrcMessage::parse(&raw) else {
                                continue;
                            };
                            let mut replies = Vec::new();
                            let should_close = handle_client_msg(
                                &msg,
                                &mut state,
                                &expected_sasl_password,
                                &mut replies,
                            );
                            for line in replies {
                                if write_half.write_all(line.as_bytes()).await.is_err() {
                                    return;
                                }
                            }
                            let _ = write_half.flush().await;
                            if should_close {
                                return;
                            }
                        }
                        Ok(None) | Err(_) => return,
                    }
                }
                ctrl = control_rx.recv() => {
                    let Some(action) = ctrl else {
                        return;
                    };
                    match action {
                        MockAction::SimulateDisconnect => {
                            let _ = write_half.write_all(
                                format!(":{MOCK_SERVER_HOST} ERROR :Simulated loopback disconnect\r\n").as_bytes()
                            ).await;
                            let _ = write_half.flush().await;
                            return;
                        }
                        other => {
                            let out = handle_mock_action(other, &mut state);
                            for line in out {
                                if write_half.write_all(line.as_bytes()).await.is_err() {
                                    return;
                                }
                            }
                            let _ = write_half.flush().await;
                        }
                    }
                }
            }
        }
    });
}

fn handle_client_msg(
    msg: &IrcMessage,
    state: &mut MockSessionState,
    expected_password: &str,
    out: &mut Vec<String>,
) -> bool {
    let label = msg.tags.label().map(str::to_string);
    match msg.command.as_str() {
        "CAP" => {
            let sub = msg.param(0).unwrap_or("").to_ascii_uppercase();
            match sub.as_str() {
                "LS" => {
                    out.push(format!(
                        ":{MOCK_SERVER_HOST} CAP * LS * :sasl=SCRAM-SHA-256,PLAIN,EXTERNAL message-tags server-time cap-notify batch chghost setname\r\n"
                    ));
                    out.push(format!(
                        ":{MOCK_SERVER_HOST} CAP * LS :away-notify account-notify multi-prefix echo-message labeled-response standard-replies extended-join invite-notify account-tag draft/chathistory draft/message-redaction\r\n"
                    ));
                }
                "REQ" => {
                    let req = msg.param(1).unwrap_or("");
                    let mut acked = Vec::new();
                    for cap in req.split_whitespace() {
                        state.caps_enabled.insert(cap.to_string());
                        acked.push(cap);
                    }
                    out.push(format!(
                        ":{MOCK_SERVER_HOST} CAP * ACK :{}\r\n",
                        acked.join(" ")
                    ));
                }
                "END"
                    if !state.registered && !state.nick.is_empty() && !state.username.is_empty() =>
                {
                    emit_registration_burst(state, out);
                }
                _ => {}
            }
        }
        "PASS" => {
            state.server_password = msg.param(0).map(str::to_string);
        }
        "AUTHENTICATE" => {
            let arg = msg.param(0).unwrap_or("");
            handle_mock_sasl(arg, state, expected_password, out);
        }
        "NICK" => {
            let new_nick = msg.param(0).unwrap_or("relayuser").to_string();
            if !state.registered {
                state.nick = new_nick;
            } else {
                let old_nick = state.nick.clone();
                state.nick = new_nick.clone();
                let mut line = String::new();
                if state.has_cap("server-time") {
                    line.push_str(&format!("@time={}", state.now_iso()));
                    if let Some(l) = &label {
                        line.push_str(&format!(";label={l}"));
                    }
                    line.push(' ');
                }
                line.push_str(&format!(
                    ":{old_nick}!{}@localhost NICK :{new_nick}\r\n",
                    state.username
                ));
                out.push(line);
            }
        }
        "USER" => {
            if let Some(u) = msg.param(0) {
                state.username = u.to_string();
            }
            if !state.registered && state.sasl_mech.is_none() {
                // If CAP END wasn't awaited (non-CAP clients) or CAP already ended, wait for CAP END when caps were negotiated;
                // if user already sent CAP END before USER, complete registration now.
            }
        }
        "PING" => {
            let token = msg.param(0).unwrap_or("relaypoint");
            let mut prefix_tags = String::new();
            if let Some(l) = &label {
                prefix_tags = format!("@label={l} ");
            }
            out.push(format!(
                "{prefix_tags}:{MOCK_SERVER_HOST} PONG {MOCK_SERVER_HOST} :{token}\r\n"
            ));
        }
        "JOIN" => {
            let channels_raw = msg.param(0).unwrap_or("");
            for chan in channels_raw.split(',').filter(|c| !c.is_empty()) {
                emit_channel_join(chan, state, label.as_deref(), out);
            }
        }
        "PART" => {
            let chan = msg.param(0).unwrap_or("");
            let reason = msg.param(1).unwrap_or("Leaving");
            if state.joined_channels.remove(chan) {
                out.push(format!(
                    "@time={} :{}!{}@localhost PART {chan} :{reason}\r\n",
                    state.now_iso(),
                    state.nick,
                    state.username
                ));
            }
        }
        "PRIVMSG" => {
            let target = msg.param(0).unwrap_or("");
            let text = msg.param(1).unwrap_or("");
            if target.eq_ignore_ascii_case("NickServ") {
                let trimmed = text.trim();
                let rest_after_cmd = trimmed
                    .strip_prefix("IDENTIFY")
                    .or_else(|| trimmed.strip_prefix("identify"))
                    .map(str::trim);
                if let Some(args) = rest_after_cmd {
                    let parts: Vec<&str> = args.split_whitespace().collect();
                    let (account_user, supplied_pw) = match parts.as_slice() {
                        [pw] => (state.nick.as_str(), *pw),
                        [acct, pw, ..] => (*acct, *pw),
                        _ => (state.nick.as_str(), ""),
                    };
                    if !supplied_pw.is_empty() && supplied_pw == expected_password {
                        state.account = Some(account_user.to_string());
                        let nick = &state.nick;
                        let user = &state.username;
                        out.push(format!(
                            ":{MOCK_SERVER_HOST} 900 {nick} {nick}!{user}@localhost {account_user} :You are now logged in as {account_user}\r\n"
                        ));
                        out.push(format!(
                            ":NickServ!services@services.loopback.local NOTICE {nick} :You are now identified for {account_user}.\r\n"
                        ));
                    } else {
                        out.push(format!(
                            ":NickServ!services@services.loopback.local NOTICE {} :Invalid password for {account_user}.\r\n",
                            state.nick
                        ));
                    }
                    return false;
                }
            }
            let msgid = state.next_msgid();
            let now = state.now_iso();

            // Echo back if echo-message is enabled
            if state.has_cap("echo-message") {
                let mut tags = format!("@time={now};msgid={msgid}");
                if let Some(acc) = &state.account {
                    tags.push_str(&format!(";account={acc}"));
                }
                if let Some(l) = &label {
                    tags.push_str(&format!(";label={l}"));
                }
                if let Some(reply) = msg.tags.reply_to() {
                    tags.push_str(&format!(";+reply={reply}"));
                }
                out.push(format!(
                    "{tags} :{}!{}@localhost PRIVMSG {target} :{text}\r\n",
                    state.nick, state.username
                ));
            } else if let Some(l) = &label {
                out.push(format!("@label={l} :{MOCK_SERVER_HOST} ACK\r\n"));
            }

            // Friendly loopback echo-bot replies when talking in #relaypoint or DMing echo-bot
            if target.eq_ignore_ascii_case("echo-bot")
                || (target.eq_ignore_ascii_case("#relaypoint")
                    && !text.starts_with('\x01')
                    && (text.to_ascii_lowercase().contains("echo-bot")
                        || text.to_ascii_lowercase().contains("ping")))
            {
                let reply_target = if target.eq_ignore_ascii_case("echo-bot") {
                    state.nick.clone()
                } else {
                    target.to_string()
                };
                let bot_msgid = state.next_msgid();
                out.push(format!(
                    "@time={};msgid={bot_msgid};account=echobot;+reply={msgid} :echo-bot!bot@relaypoint.local PRIVMSG {reply_target} :Received \"{text}\" via IRCv3 loopback (msgid={msgid})\r\n",
                    state.now_iso(),
                ));
            }
        }
        "NOTICE" => {
            let target = msg.param(0).unwrap_or("");
            let text = msg.param(1).unwrap_or("");
            if state.has_cap("echo-message") {
                let msgid = state.next_msgid();
                out.push(format!(
                    "@time={};msgid={msgid} :{}!{}@localhost NOTICE {target} :{text}\r\n",
                    state.now_iso(),
                    state.nick,
                    state.username
                ));
            }
        }
        "TAGMSG" => {
            let target = msg.param(0).unwrap_or("");
            let msgid = state.next_msgid();
            let mut tags = format!("@time={};msgid={msgid}", state.now_iso());
            if let Some(react) = msg.tags.reaction() {
                tags.push_str(&format!(";+draft/react={react}"));
            }
            if let Some(reply) = msg.tags.reply_to() {
                tags.push_str(&format!(";+reply={reply}"));
            }
            if let Some(l) = &label {
                tags.push_str(&format!(";label={l}"));
            }
            out.push(format!(
                "{tags} :{}!{}@localhost TAGMSG {target}\r\n",
                state.nick, state.username
            ));
        }
        "REDACT" => {
            let target = msg.param(0).unwrap_or("");
            let target_msgid = msg.param(1).unwrap_or("");
            let reason = msg.param(2);
            let reason_suffix = reason.map(|r| format!(" :{r}")).unwrap_or_default();
            out.push(format!(
                "@time={} :{}!{}@localhost REDACT {target} {target_msgid}{reason_suffix}\r\n",
                state.now_iso(),
                state.nick,
                state.username
            ));
        }
        "TOPIC" => {
            let chan = msg.param(0).unwrap_or("");
            if let Some(new_topic) = msg.param(1) {
                out.push(format!(
                    "@time={} :{}!{}@localhost TOPIC {chan} :{new_topic}\r\n",
                    state.now_iso(),
                    state.nick,
                    state.username
                ));
            }
        }
        "AWAY" => {
            if let Some(away_msg) = msg.param(0).filter(|s| !s.is_empty()) {
                out.push(format!(
                    "@time={} :{}!{}@localhost AWAY :{away_msg}\r\n",
                    state.now_iso(),
                    state.nick,
                    state.username
                ));
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 306 {} :You have been marked as being away\r\n",
                    state.nick
                ));
            } else {
                out.push(format!(
                    "@time={} :{}!{}@localhost AWAY\r\n",
                    state.now_iso(),
                    state.nick,
                    state.username
                ));
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 305 {} :You are no longer marked as being away\r\n",
                    state.nick
                ));
            }
        }
        "WHOIS" => {
            let target = msg.param(0).unwrap_or("alice");
            out.push(format!(
                ":{MOCK_SERVER_HOST} 311 {} {target} ~{target} relaypoint.local * :{target} (Loopback Lab User)\r\n",
                state.nick
            ));
            out.push(format!(
                ":{MOCK_SERVER_HOST} 312 {} {target} {MOCK_SERVER_HOST} :Relaypoint Built-in IRCv3 Lab\r\n",
                state.nick
            ));
            out.push(format!(
                ":{MOCK_SERVER_HOST} 330 {} {target} {target} :is logged in as\r\n",
                state.nick
            ));
            out.push(format!(
                ":{MOCK_SERVER_HOST} 318 {} {target} :End of /WHOIS list.\r\n",
                state.nick
            ));
        }
        "MODE" => {
            if msg.params.len() >= 2 {
                let target = &msg.params[0];
                let flags = &msg.params[1..].join(" ");
                out.push(format!(
                    "@time={} :{}!{}@localhost MODE {target} {flags}\r\n",
                    state.now_iso(),
                    state.nick,
                    state.username
                ));
            } else if let Some(target) = msg.param(0) {
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 324 {} {target} +nt\r\n",
                    state.nick
                ));
            }
        }
        "QUIT" => {
            let reason = msg.param(0).unwrap_or("Client Quit");
            out.push(format!(
                ":{MOCK_SERVER_HOST} ERROR :Closing Link: localhost ({reason})\r\n"
            ));
            return true;
        }
        _ => {
            if let Some(l) = &label {
                out.push(format!("@label={l} :{MOCK_SERVER_HOST} ACK\r\n"));
            }
        }
    }
    false
}

fn handle_mock_sasl(
    arg: &str,
    state: &mut MockSessionState,
    expected_password: &str,
    out: &mut Vec<String>,
) {
    if state.sasl_mech.is_none() {
        let mech = arg.to_ascii_uppercase();
        state.sasl_mech = Some(mech.clone());
        match mech.as_str() {
            "PLAIN" | "EXTERNAL" | "SCRAM-SHA-256" => {
                out.push("AUTHENTICATE +\r\n".to_string());
            }
            _ => {
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 908 * SCRAM-SHA-256,PLAIN,EXTERNAL :are available SASL mechanisms\r\n"
                ));
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 904 * :SASL authentication failed\r\n"
                ));
                state.sasl_mech = None;
            }
        }
        return;
    }

    let mech = state.sasl_mech.clone().unwrap_or_default();
    match mech.as_str() {
        "PLAIN" => {
            if let Ok(bytes) = B64.decode(arg) {
                let parts: Vec<&[u8]> = bytes.split(|&b| b == 0).collect();
                let user = parts
                    .get(1)
                    .map(|u| String::from_utf8_lossy(u).to_string())
                    .filter(|u| !u.is_empty())
                    .unwrap_or_else(|| state.nick.clone());
                state.account = Some(user.clone());
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 900 {} {}!{}@localhost {user} :You are now logged in as {user}\r\n",
                    state.nick, state.nick, state.username
                ));
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 903 {} :SASL authentication successful\r\n",
                    state.nick
                ));
            } else {
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 904 {} :Invalid PLAIN payload\r\n",
                    state.nick
                ));
            }
            state.sasl_mech = None;
        }
        "EXTERNAL" => {
            let user = state.nick.clone();
            state.account = Some(user.clone());
            out.push(format!(
                ":{MOCK_SERVER_HOST} 900 {} {}!{}@localhost {user} :You are now logged in as {user}\r\n",
                state.nick, state.nick, state.username
            ));
            out.push(format!(
                ":{MOCK_SERVER_HOST} 903 {} :SASL EXTERNAL authentication successful\r\n",
                state.nick
            ));
            state.sasl_mech = None;
        }
        "SCRAM-SHA-256" => {
            if arg == "+" && state.sasl_scram_server_sig.is_some() {
                let user = state
                    .sasl_user_pending
                    .take()
                    .unwrap_or_else(|| state.nick.clone());
                state.account = Some(user.clone());
                state.sasl_scram_expected_proof = None;
                state.sasl_scram_server_sig = None;
                state.sasl_mech = None;
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 900 {} {}!{}@localhost {user} :You are now logged in as {user}\r\n",
                    state.nick, state.nick, state.username
                ));
                out.push(format!(
                    ":{MOCK_SERVER_HOST} 903 {} :SASL SCRAM-SHA-256 authentication successful\r\n",
                    state.nick
                ));
                return;
            }

            let Ok(decoded) = B64.decode(arg) else {
                out.push(format!(":{MOCK_SERVER_HOST} 904 * :Malformed SCRAM base64\r\n"));
                state.sasl_mech = None;
                return;
            };
            let Ok(text) = String::from_utf8(decoded) else {
                out.push(format!(":{MOCK_SERVER_HOST} 904 * :Malformed SCRAM UTF-8\r\n"));
                state.sasl_mech = None;
                return;
            };

            if state.sasl_scram_expected_proof.is_none() {
                // Client-first message: n,,n=user,r=cNonce
                let bare = text
                    .split_once(",,")
                    .map(|(_, b)| b)
                    .unwrap_or(&text)
                    .to_string();
                let mut user = state.nick.clone();
                let mut cnonce = String::new();
                for part in bare.split(',') {
                    if let Some(u) = part.strip_prefix("n=") {
                        user = u.replace("=3D", "=").replace("=2C", ",");
                    } else if let Some(r) = part.strip_prefix("r=") {
                        cnonce = r.to_string();
                    }
                }
                let combined_nonce = format!("{cnonce}RelaypointServerNonce");
                let salt = b"RelaypointMockSalt16";
                let iterations = 4096u32;
                let server_first =
                    format!("r={combined_nonce},s={},i={iterations}", B64.encode(salt));

                let mut salted = [0u8; 32];
                pbkdf2_hmac::<Sha256>(
                    expected_password.as_bytes(),
                    salt,
                    NonZeroU32::new(iterations).unwrap().get(),
                    &mut salted,
                );
                let client_key = hmac_sha256(&salted, b"Client Key");
                let stored_key: [u8; 32] = Sha256::digest(client_key).into();
                let channel_binding = B64.encode(b"n,,");
                let auth_msg = format!(
                    "{bare},{server_first},c={channel_binding},r={combined_nonce}"
                );
                let client_sig = hmac_sha256(&stored_key, auth_msg.as_bytes());
                let mut expected_proof = [0u8; 32];
                for i in 0..32 {
                    expected_proof[i] = client_key[i] ^ client_sig[i];
                }
                let server_key = hmac_sha256(&salted, b"Server Key");
                let server_sig = hmac_sha256(&server_key, auth_msg.as_bytes());

                state.sasl_user_pending = Some(user);
                state.sasl_scram_expected_proof = Some(expected_proof);
                state.sasl_scram_server_sig = Some(server_sig);

                out.push(format!(
                    "AUTHENTICATE {}\r\n",
                    B64.encode(server_first.as_bytes())
                ));
            } else {
                // Client-final message: c=...,r=...,p=...
                let provided_proof = text
                    .split(',')
                    .find_map(|p| p.strip_prefix("p="))
                    .and_then(|b64| B64.decode(b64).ok());

                if provided_proof.as_deref()
                    != state.sasl_scram_expected_proof.as_ref().map(|a| a.as_slice())
                {
                    state.sasl_mech = None;
                    state.sasl_scram_expected_proof = None;
                    state.sasl_scram_server_sig = None;
                    out.push(format!(
                        ":{MOCK_SERVER_HOST} 904 {} :SCRAM proof mismatch\r\n",
                        state.nick
                    ));
                    return;
                }

                let server_sig = state.sasl_scram_server_sig.unwrap();
                let server_final = format!("v={}", B64.encode(server_sig));
                out.push(format!(
                    "AUTHENTICATE {}\r\n",
                    B64.encode(server_final.as_bytes())
                ));
            }
        }
        _ => {}
    }
}

fn emit_registration_burst(state: &mut MockSessionState, out: &mut Vec<String>) {
    state.registered = true;
    let nick = state.nick.clone();
    out.push(format!(
        ":{MOCK_SERVER_HOST} 001 {nick} :Welcome to Relaypoint Loopback Lab, {nick}!{}@localhost\r\n",
        state.username
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 002 {nick} :Your host is {MOCK_SERVER_HOST}, running Relaypoint-IRCv3-Mock/1.0\r\n"
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 003 {nick} :This loopback lab was created just now\r\n"
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 004 {nick} {MOCK_SERVER_HOST} Relaypoint-Mock-1.0 o o\r\n"
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 005 {nick} NETWORK=RelaypointLab PREFIX=(qaohv)~&@%+ CHANTYPES=#& CASEMAPPING=rfc1459 STATUSMSG=~&@%+ CHANMODES=eIbq,k,flj,CFLMPQScgimnprstuz LINELEN=512 UTF8ONLY DRAFT/CHATHISTORY=50 :are supported by this server\r\n"
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 375 {nick} :- {MOCK_SERVER_HOST} Message of the Day -\r\n"
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 372 {nick} :- Welcome to the offline IRCv3 test harness. Try DevTools -> Loopback Lab or chat with echo-bot!\r\n"
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 376 {nick} :End of /MOTD command.\r\n"
    ));
}

fn emit_channel_join(
    chan: &str,
    state: &mut MockSessionState,
    label: Option<&str>,
    out: &mut Vec<String>,
) {
    state.joined_channels.insert(chan.to_string());
    let now = state.now_iso();
    let mut join_tags = format!("@time={now}");
    if let Some(l) = label {
        join_tags.push_str(&format!(";label={l}"));
    }

    if state.has_cap("extended-join") {
        let acc = state.account.as_deref().unwrap_or("*");
        out.push(format!(
            "{join_tags} :{}!{}@localhost JOIN {chan} {acc} :Relaypoint Operator\r\n",
            state.nick, state.username
        ));
    } else {
        out.push(format!(
            "{join_tags} :{}!{}@localhost JOIN {chan}\r\n",
            state.nick, state.username
        ));
    }

    let topic = if chan.eq_ignore_ascii_case("#relaypoint") {
        "Relaypoint Loopback Lab | IRCv3 tags, SCRAM-SHA-256, multi-prefix & DevTools enabled"
    } else {
        "IRCv3 Feature Testing Ground — inspect CAP, BATCH, +reply, +draft/react & REDACT"
    };
    out.push(format!(
        ":{MOCK_SERVER_HOST} 332 {} {chan} :{topic}\r\n",
        state.nick
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 333 {} {chan} founder!root@relaypoint.local 1765090000\r\n",
        state.nick
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 324 {} {chan} +nt\r\n",
        state.nick
    ));

    // Multi-prefix NAMES list
    out.push(format!(
        ":{MOCK_SERVER_HOST} 353 {} = {chan} :~@founder @ops %mod +voice @{} alice bob echo-bot\r\n",
        state.nick, state.nick
    ));
    out.push(format!(
        ":{MOCK_SERVER_HOST} 366 {} {chan} :End of /NAMES list.\r\n",
        state.nick
    ));

    // Emit initial chathistory batch with +reply and +draft/react so the UI looks alive immediately
    let batch_ref = state.next_batch_ref("hist");
    let m1 = state.next_msgid();
    let m2 = state.next_msgid();
    let m3 = state.next_msgid();
    let m4 = state.next_msgid();
    let m5 = state.next_msgid();
    let t_base = Utc::now() - chrono::Duration::seconds(90);
    let t1 = t_base.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let t2 = (t_base + chrono::Duration::seconds(18))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let t3 = (t_base + chrono::Duration::seconds(32))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let t4 = (t_base + chrono::Duration::seconds(48))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let t5 = (t_base + chrono::Duration::seconds(64))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

    out.push(format!(
        ":{MOCK_SERVER_HOST} BATCH +{batch_ref} chathistory {chan}\r\n"
    ));
    out.push(format!(
        "@batch={batch_ref};time={t1};msgid={m1};account=founder :founder!root@relaypoint.local PRIVMSG {chan} :Welcome to {chan}! All IRCv3 tags, batching, and SASL SCRAM-SHA-256 are active.\r\n"
    ));
    out.push(format!(
        "@batch={batch_ref};time={t2};msgid={m2};account=alice;+reply={m1} :alice!~alice@relaypoint.local PRIVMSG {chan} :Try DevTools (⌥⌘I) for raw CAP/SASL logs, 005 ISUPPORT tokens, or a 500-message burst test!\r\n"
    ));
    out.push(format!(
        "@batch={batch_ref};time={t3};msgid={m3};account=bob;+draft/react=🚀;+reply={m1} :bob!~bob@relaypoint.local TAGMSG {chan}\r\n"
    ));
    out.push(format!(
        "@batch={batch_ref};time={t4};msgid={m4};account=echobot :echo-bot!bot@relaypoint.local PRIVMSG {chan} :\x01ACTION listens for mentions and direct messages\x01\r\n"
    ));
    out.push(format!(
        "@batch={batch_ref};time={t5};msgid={m5};account=ops :ops!~ops@relaypoint.local NOTICE {chan} :Channel mode +nt active — click T/N/S/I/P/M above to toggle modes live.\r\n"
    ));
    out.push(format!(":{MOCK_SERVER_HOST} BATCH -{batch_ref}\r\n"));
}

fn handle_mock_action(action: MockAction, state: &mut MockSessionState) -> Vec<String> {
    let mut out = Vec::new();
    match action {
        MockAction::BurstMessages { buffer, count } => {
            let count = count.clamp(1, 5000);
            let nicks = ["alice", "bob", "founder", "ops", "echo-bot"];
            let batch_ref = state.next_batch_ref("burst");
            out.push(format!(
                ":{MOCK_SERVER_HOST} BATCH +{batch_ref} labeled-response {buffer}\r\n"
            ));
            for i in 0..count {
                let msgid = state.next_msgid();
                let sender = nicks[(i as usize) % nicks.len()];
                let ts = state.now_iso();
                out.push(format!(
                    "@batch={batch_ref};time={ts};msgid={msgid};account={sender} :{sender}!~{sender}@relaypoint.local PRIVMSG {buffer} :[Burst #{}/{count}] High-throughput IRCv3 stress frame verified via shared Rust core.\r\n",
                    i + 1
                ));
            }
            out.push(format!(":{MOCK_SERVER_HOST} BATCH -{batch_ref}\r\n"));
        }
        MockAction::EmitIrcv3Showcase { buffer } => {
            let now = state.now_iso();
            // 1. netjoin batch
            let b_ref = state.next_batch_ref("nj");
            out.push(format!(
                ":{MOCK_SERVER_HOST} BATCH +{b_ref} netjoin irc.hub.local irc.leaf.local\r\n"
            ));
            out.push(format!(
                "@batch={b_ref};time={now} :carol!~carol@relaypoint.local JOIN {buffer} carol :Carol Dev\r\n"
            ));
            out.push(format!(":{MOCK_SERVER_HOST} BATCH -{b_ref}\r\n"));

            // 2. chghost, setname, away-notify, account-notify
            out.push(format!(
                "@time={now} :alice!~alice@relaypoint.local CHGHOST ~alice verified/alice\r\n"
            ));
            out.push(format!(
                "@time={now} :alice!~alice@verified/alice SETNAME :Alice (IRCv3 Maintainer)\r\n"
            ));
            out.push(format!(
                "@time={now} :bob!~bob@relaypoint.local AWAY :Grabbing coffee ☕\r\n"
            ));
            out.push(format!(
                "@time={now} :carol!~carol@relaypoint.local ACCOUNT carol-verified\r\n"
            ));

            // 3. cap-notify NEW and DEL
            out.push(format!(
                ":{MOCK_SERVER_HOST} CAP {} NEW :draft/multiline\r\n",
                state.nick
            ));

            // 4. Message + Reply + Reaction + Redact
            let m_root = state.next_msgid();
            let m_reply = state.next_msgid();
            let m_temp = state.next_msgid();
            out.push(format!(
                "@time={now};msgid={m_root};account=alice :alice!~alice@verified/alice PRIVMSG {buffer} :IRCv3 showcase: chghost, setname, away-notify, account-notify, +reply, +draft/react & REDACT all live!\r\n"
            ));
            out.push(format!(
                "@time={now};msgid={m_reply};account=bob;+reply={m_root} :bob!~bob@relaypoint.local PRIVMSG {buffer} :Threaded reply attached cleanly via +reply tag.\r\n"
            ));
            out.push(format!(
                "@time={now};msgid={};account=carol-verified;+draft/react=✨;+reply={m_root} :carol!~carol@relaypoint.local TAGMSG {buffer}\r\n",
                state.next_msgid()
            ));
            out.push(format!(
                "@time={now};msgid={m_temp};account=ops :ops!~ops@relaypoint.local PRIVMSG {buffer} :Temporary message about to be redacted...\r\n"
            ));
            out.push(format!(
                "@time={now} :ops!~ops@relaypoint.local REDACT {buffer} {m_temp} :Demonstrating draft/message-redaction\r\n"
            ));

            // 5. standard-replies NOTE / WARN / FAIL
            out.push(format!(
                ":{MOCK_SERVER_HOST} NOTE SHOWCASE IRCV3_OK {buffer} :Standard reply NOTE verified\r\n"
            ));
            out.push(format!(
                ":{MOCK_SERVER_HOST} WARN SHOWCASE RATE_HINT {buffer} :Standard reply WARN simulated\r\n"
            ));
        }
        MockAction::EmitMention { buffer } => {
            let msgid = state.next_msgid();
            let nick = state.nick.clone();
            out.push(format!(
                "@time={};msgid={msgid};account=alice :alice!~alice@relaypoint.local PRIVMSG {buffer} :Hey {nick}, check out the live TLS & CAP inspector metrics!\r\n",
                state.now_iso()
            ));
        }
        MockAction::EmitDirectMessage { from_nick, text } => {
            let msgid = state.next_msgid();
            out.push(format!(
                "@time={};msgid={msgid};account={from_nick} :{from_nick}!~{from_nick}@relaypoint.local PRIVMSG {} :{text}\r\n",
                state.now_iso(),
                state.nick
            ));
        }
        MockAction::InjectRawServerLine { raw_line } => {
            let cleaned = raw_line.trim_end_matches(['\r', '\n']);
            out.push(format!("{cleaned}\r\n"));
        }
        MockAction::SimulateDisconnect => {}
    }
    out
}
