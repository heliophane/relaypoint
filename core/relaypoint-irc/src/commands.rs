/// Parsed client slash-command or plain chat message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserCommand {
    Say { target: String, text: String },
    Action { target: String, text: String },
    Notice { target: String, text: String },
    Join { channel: String, key: Option<String> },
    Part { channel: String, reason: Option<String> },
    Msg { target: String, text: String },
    Nick { new_nick: String },
    Away { message: Option<String> },
    Topic { channel: String, topic: Option<String> },
    Quit { reason: Option<String> },
    Whois { target: String },
    Mode { target: String, args: Vec<String> },
    Kick { channel: String, nick: String, reason: Option<String> },
    Invite { nick: String, channel: String },
    Reply { target: String, msgid: String, text: String },
    React { target: String, msgid: String, emoji: String },
    Redact { target: String, msgid: String, reason: Option<String> },
    Raw { line: String },
    ClearBuffer,
    Help,
}

/// Parses user input from the command bar, resolving buffer-relative commands using `active_target`.
pub fn parse_user_input(input: &str, active_target: Option<&str>) -> Result<UserCommand, String> {
    let trimmed = input.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() {
        return Err("Empty input".to_string());
    }

    // Escaped leading slash (`//foo` sends literal `/foo`).
    if let Some(escaped) = trimmed.strip_prefix("//") {
        let target = active_target
            .filter(|t| !t.starts_with('*'))
            .ok_or_else(|| "Select a channel or DM buffer to send a message".to_string())?;
        return Ok(UserCommand::Say {
            target: target.to_string(),
            text: format!("/{escaped}"),
        });
    }

    if !trimmed.starts_with('/') {
        let target = active_target
            .filter(|t| !t.starts_with('*'))
            .ok_or_else(|| "Select a channel or DM buffer to send a message".to_string())?;
        return Ok(UserCommand::Say {
            target: target.to_string(),
            text: trimmed.to_string(),
        });
    }

    let body = &trimmed[1..];
    let (cmd_raw, args_raw) = match body.split_once(char::is_whitespace) {
        Some((c, rest)) => (c, rest.trim_start()),
        None => (body, ""),
    };
    let cmd = cmd_raw.to_ascii_lowercase();

    match cmd.as_str() {
        "join" | "j" => {
            let mut parts = args_raw.split_whitespace();
            let channel = parts
                .next()
                .ok_or_else(|| "Usage: /join <#channel> [key]".to_string())?;
            let normalized = if channel.starts_with(['#', '&']) {
                channel.to_string()
            } else {
                format!("#{channel}")
            };
            let key = parts.next().map(str::to_string);
            Ok(UserCommand::Join {
                channel: normalized,
                key,
            })
        }
        "part" | "leave" => {
            if args_raw.is_empty() {
                let channel = active_target
                    .filter(|t| !t.starts_with('*'))
                    .ok_or_else(|| "Usage: /part [#channel] [reason]".to_string())?;
                return Ok(UserCommand::Part {
                    channel: channel.to_string(),
                    reason: None,
                });
            }
            let (first, rest) = split_first_word(args_raw);
            if first.starts_with(['#', '&']) {
                Ok(UserCommand::Part {
                    channel: first.to_string(),
                    reason: (!rest.is_empty()).then(|| rest.to_string()),
                })
            } else {
                let channel = active_target
                    .filter(|t| !t.starts_with('*'))
                    .ok_or_else(|| "Usage: /part <#channel> [reason]".to_string())?;
                Ok(UserCommand::Part {
                    channel: channel.to_string(),
                    reason: Some(args_raw.to_string()),
                })
            }
        }
        "msg" | "query" | "m" => {
            let (target, text) = split_first_word(args_raw);
            if target.is_empty() || text.is_empty() {
                return Err("Usage: /msg <target> <message>".to_string());
            }
            Ok(UserCommand::Msg {
                target: target.to_string(),
                text: text.to_string(),
            })
        }
        "notice" => {
            let (target, text) = split_first_word(args_raw);
            if target.is_empty() || text.is_empty() {
                return Err("Usage: /notice <target> <message>".to_string());
            }
            Ok(UserCommand::Notice {
                target: target.to_string(),
                text: text.to_string(),
            })
        }
        "nick" => {
            let (new_nick, _) = split_first_word(args_raw);
            if new_nick.is_empty() {
                return Err("Usage: /nick <new_nick>".to_string());
            }
            Ok(UserCommand::Nick {
                new_nick: new_nick.to_string(),
            })
        }
        "away" => Ok(UserCommand::Away {
            message: (!args_raw.is_empty()).then(|| args_raw.to_string()),
        }),
        "topic" | "t" => {
            if args_raw.is_empty() {
                let channel = active_target
                    .filter(|t| t.starts_with(['#', '&']))
                    .ok_or_else(|| "Usage: /topic [#channel] [new topic]".to_string())?;
                return Ok(UserCommand::Topic {
                    channel: channel.to_string(),
                    topic: None,
                });
            }
            let (first, rest) = split_first_word(args_raw);
            if first.starts_with(['#', '&']) {
                Ok(UserCommand::Topic {
                    channel: first.to_string(),
                    topic: (!rest.is_empty()).then(|| rest.to_string()),
                })
            } else {
                let channel = active_target
                    .filter(|t| t.starts_with(['#', '&']))
                    .ok_or_else(|| "Usage: /topic <#channel> <new topic>".to_string())?;
                Ok(UserCommand::Topic {
                    channel: channel.to_string(),
                    topic: Some(args_raw.to_string()),
                })
            }
        }
        "me" => {
            if args_raw.is_empty() {
                return Err("Usage: /me <action>".to_string());
            }
            let target = active_target
                .filter(|t| !t.starts_with('*'))
                .ok_or_else(|| "Select a channel or DM buffer to perform an action".to_string())?;
            Ok(UserCommand::Action {
                target: target.to_string(),
                text: args_raw.to_string(),
            })
        }
        "quit" => Ok(UserCommand::Quit {
            reason: (!args_raw.is_empty()).then(|| args_raw.to_string()),
        }),
        "whois" | "wi" => {
            let (target, _) = split_first_word(args_raw);
            if target.is_empty() {
                return Err("Usage: /whois <nick>".to_string());
            }
            Ok(UserCommand::Whois {
                target: target.to_string(),
            })
        }
        "mode" => {
            let parts: Vec<String> = args_raw.split_whitespace().map(str::to_string).collect();
            if parts.is_empty() {
                return Err("Usage: /mode <target> [flags...]".to_string());
            }
            Ok(UserCommand::Mode {
                target: parts[0].clone(),
                args: parts[1..].to_vec(),
            })
        }
        "kick" => {
            let parts: Vec<&str> = args_raw.splitn(3, char::is_whitespace).collect();
            if parts.len() < 2 {
                if let (Some(ch), Some(nick)) = (
                    active_target.filter(|t| t.starts_with(['#', '&'])),
                    parts.first().filter(|s| !s.is_empty()),
                ) {
                    return Ok(UserCommand::Kick {
                        channel: ch.to_string(),
                        nick: (*nick).to_string(),
                        reason: None,
                    });
                }
                return Err("Usage: /kick [#channel] <nick> [reason]".to_string());
            }
            if parts[0].starts_with(['#', '&']) {
                Ok(UserCommand::Kick {
                    channel: parts[0].to_string(),
                    nick: parts[1].to_string(),
                    reason: parts.get(2).map(|r| r.trim().to_string()).filter(|r| !r.is_empty()),
                })
            } else {
                let ch = active_target
                    .filter(|t| t.starts_with(['#', '&']))
                    .ok_or_else(|| "Usage: /kick <#channel> <nick> [reason]".to_string())?;
                let reason = args_raw[parts[0].len()..].trim();
                Ok(UserCommand::Kick {
                    channel: ch.to_string(),
                    nick: parts[0].to_string(),
                    reason: (!reason.is_empty()).then(|| reason.to_string()),
                })
            }
        }
        "invite" => {
            let mut parts = args_raw.split_whitespace();
            let nick = parts
                .next()
                .ok_or_else(|| "Usage: /invite <nick> [#channel]".to_string())?;
            let channel = parts
                .next()
                .or_else(|| active_target.filter(|t| t.starts_with(['#', '&'])))
                .ok_or_else(|| "Usage: /invite <nick> <#channel>".to_string())?;
            Ok(UserCommand::Invite {
                nick: nick.to_string(),
                channel: channel.to_string(),
            })
        }
        "reply" => {
            let (msgid, text) = split_first_word(args_raw);
            if msgid.is_empty() || text.is_empty() {
                return Err("Usage: /reply <msgid> <message>".to_string());
            }
            let target = active_target
                .filter(|t| !t.starts_with('*'))
                .ok_or_else(|| "Select a channel or DM buffer to reply".to_string())?;
            Ok(UserCommand::Reply {
                target: target.to_string(),
                msgid: msgid.to_string(),
                text: text.to_string(),
            })
        }
        "react" => {
            let (msgid, emoji) = split_first_word(args_raw);
            if msgid.is_empty() || emoji.is_empty() {
                return Err("Usage: /react <msgid> <emoji>".to_string());
            }
            let target = active_target
                .filter(|t| !t.starts_with('*'))
                .ok_or_else(|| "Select a channel or DM buffer to react".to_string())?;
            Ok(UserCommand::React {
                target: target.to_string(),
                msgid: msgid.to_string(),
                emoji: emoji.trim().to_string(),
            })
        }
        "redact" => {
            let (msgid, reason) = split_first_word(args_raw);
            if msgid.is_empty() {
                return Err("Usage: /redact <msgid> [reason]".to_string());
            }
            let target = active_target
                .filter(|t| !t.starts_with('*'))
                .ok_or_else(|| "Select a channel or DM buffer to redact".to_string())?;
            Ok(UserCommand::Redact {
                target: target.to_string(),
                msgid: msgid.to_string(),
                reason: (!reason.is_empty()).then(|| reason.to_string()),
            })
        }
        "raw" | "quote" => {
            if args_raw.is_empty() {
                return Err("Usage: /raw <IRC wire line>".to_string());
            }
            Ok(UserCommand::Raw {
                line: args_raw.to_string(),
            })
        }
        "clear" => Ok(UserCommand::ClearBuffer),
        "help" => Ok(UserCommand::Help),
        other => Err(format!("Unknown command: /{other} (use /help for list)")),
    }
}

fn split_first_word(input: &str) -> (&str, &str) {
    match input.split_once(char::is_whitespace) {
        Some((head, tail)) => (head, tail.trim_start()),
        None => (input, ""),
    }
}
