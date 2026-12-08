use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::prefix::Prefix;
use crate::tags::IrcTags;

/// Errors returned when parsing a raw IRC wire line.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ParseError {
    #[error("empty IRC line")]
    EmptyLine,
    #[error("missing IRC command")]
    MissingCommand,
}

/// Parsed IRC/IRCv3 message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrcMessage {
    pub tags: IrcTags,
    pub prefix: Option<Prefix>,
    pub command: String,
    pub params: Vec<String>,
}

impl IrcMessage {
    /// Creates a minimal IRC message with command and parameters.
    pub fn new(command: impl Into<String>, params: Vec<String>) -> Self {
        Self {
            tags: IrcTags::new(),
            prefix: None,
            command: command.into().to_ascii_uppercase(),
            params,
        }
    }

    /// Attaches a tag to this message using builder style.
    pub fn with_tag(mut self, key: impl Into<String>, value: Option<String>) -> Self {
        self.tags.insert(key, value);
        self
    }

    /// Parses raw wire bytes, preferring UTF-8 and falling back to Latin-1 per byte on invalid sequences.
    pub fn parse_bytes(raw: &[u8]) -> Result<Self, ParseError> {
        let stripped = raw
            .strip_suffix(b"\r\n")
            .or_else(|| raw.strip_suffix(b"\n"))
            .or_else(|| raw.strip_suffix(b"\r"))
            .unwrap_or(raw);

        match std::str::from_utf8(stripped) {
            Ok(s) => Self::parse(s),
            Err(_) => {
                let decoded: String = stripped.iter().map(|&b| b as char).collect();
                Self::parse(&decoded)
            }
        }
    }

    /// Parses a single IRC/IRCv3 line (with or without trailing CR/LF).
    pub fn parse(line: &str) -> Result<Self, ParseError> {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.trim_matches(' ').is_empty() {
            return Err(ParseError::EmptyLine);
        }

        let mut rest = line;

        // 1. Optional @tags section
        let tags = if rest.starts_with('@') {
            if let Some((tag_part, after)) = split_first_space_run(rest) {
                rest = after;
                IrcTags::parse(tag_part)
            } else {
                return Err(ParseError::MissingCommand);
            }
        } else {
            IrcTags::new()
        };

        rest = rest.trim_start_matches(' ');
        if rest.is_empty() {
            return Err(ParseError::MissingCommand);
        }

        // 2. Optional :prefix section
        let prefix = if rest.starts_with(':') {
            if let Some((prefix_part, after)) = split_first_space_run(rest) {
                rest = after;
                Prefix::parse(prefix_part)
            } else {
                return Err(ParseError::MissingCommand);
            }
        } else {
            None
        };

        rest = rest.trim_start_matches(' ');
        if rest.is_empty() {
            return Err(ParseError::MissingCommand);
        }

        // 3. Command
        let (cmd_raw, after_cmd) = match split_first_space_run(rest) {
            Some((c, after)) => (c, after),
            None => (rest, ""),
        };
        if cmd_raw.is_empty() {
            return Err(ParseError::MissingCommand);
        }
        let command = cmd_raw.to_ascii_uppercase();

        // 4. Parameters
        let mut params = Vec::new();
        let mut p_rest = after_cmd.trim_start_matches(' ');
        while !p_rest.is_empty() {
            if let Some(trailing) = p_rest.strip_prefix(':') {
                params.push(trailing.to_string());
                break;
            }
            match split_first_space_run(p_rest) {
                Some((param, next)) => {
                    params.push(param.to_string());
                    p_rest = next.trim_start_matches(' ');
                }
                None => {
                    params.push(p_rest.to_string());
                    break;
                }
            }
        }

        Ok(Self {
            tags,
            prefix,
            command,
            params,
        })
    }

    /// Serializes the message back into IRC wire format without CRLF.
    pub fn to_wire(&self) -> String {
        let mut out = String::new();
        if !self.tags.is_empty() {
            out.push('@');
            out.push_str(&self.tags.to_wire());
            out.push(' ');
        }
        if let Some(prefix) = &self.prefix {
            out.push(':');
            out.push_str(&prefix.to_string());
            out.push(' ');
        }
        out.push_str(&self.command);

        for (idx, param) in self.params.iter().enumerate() {
            out.push(' ');
            let is_last = idx + 1 == self.params.len();
            let needs_colon = is_last
                && (param.is_empty() || param.contains(' ') || param.starts_with(':'));
            if needs_colon {
                out.push(':');
            }
            out.push_str(param);
        }
        out
    }

    /// Serializes the message with a trailing `\r\n`.
    pub fn to_wire_crlf(&self) -> String {
        let mut s = self.to_wire();
        s.push_str("\r\n");
        s
    }

    /// Returns the trailing (or indexed) parameter as a `&str`.
    pub fn param(&self, index: usize) -> Option<&str> {
        self.params.get(index).map(String::as_str)
    }

    /// Returns the last parameter if present.
    pub fn trailing(&self) -> Option<&str> {
        self.params.last().map(String::as_str)
    }

    /// Convenience constructors
    pub fn privmsg(target: impl Into<String>, text: impl Into<String>) -> Self {
        Self::new("PRIVMSG", vec![target.into(), text.into()])
    }

    pub fn notice(target: impl Into<String>, text: impl Into<String>) -> Self {
        Self::new("NOTICE", vec![target.into(), text.into()])
    }

    pub fn tagmsg(target: impl Into<String>) -> Self {
        Self::new("TAGMSG", vec![target.into()])
    }

    pub fn join(channel: impl Into<String>, key: Option<String>) -> Self {
        match key {
            Some(k) if !k.is_empty() => Self::new("JOIN", vec![channel.into(), k]),
            _ => Self::new("JOIN", vec![channel.into()]),
        }
    }

    pub fn part(channel: impl Into<String>, reason: Option<String>) -> Self {
        match reason {
            Some(r) if !r.is_empty() => Self::new("PART", vec![channel.into(), r]),
            _ => Self::new("PART", vec![channel.into()]),
        }
    }

    pub fn nick(nick: impl Into<String>) -> Self {
        Self::new("NICK", vec![nick.into()])
    }

    pub fn pass(password: impl Into<String>) -> Self {
        Self::new("PASS", vec![password.into()])
    }

    pub fn user(username: impl Into<String>, realname: impl Into<String>) -> Self {
        Self::new(
            "USER",
            vec![
                username.into(),
                "0".to_string(),
                "*".to_string(),
                realname.into(),
            ],
        )
    }

    pub fn quit(reason: Option<String>) -> Self {
        match reason {
            Some(r) if !r.is_empty() => Self::new("QUIT", vec![r]),
            _ => Self::new("QUIT", vec!["Leaving".to_string()]),
        }
    }

    pub fn ping(token: impl Into<String>) -> Self {
        Self::new("PING", vec![token.into()])
    }

    pub fn pong(token: impl Into<String>) -> Self {
        Self::new("PONG", vec![token.into()])
    }

    pub fn cap_ls() -> Self {
        Self::new("CAP", vec!["LS".to_string(), "302".to_string()])
    }

    pub fn cap_req(caps: impl Into<String>) -> Self {
        Self::new("CAP", vec!["REQ".to_string(), caps.into()])
    }

    pub fn cap_end() -> Self {
        Self::new("CAP", vec!["END".to_string()])
    }

    pub fn authenticate(payload: impl Into<String>) -> Self {
        Self::new("AUTHENTICATE", vec![payload.into()])
    }

    pub fn redact(target: impl Into<String>, msgid: impl Into<String>, reason: Option<String>) -> Self {
        let mut params = vec![target.into(), msgid.into()];
        if let Some(r) = reason {
            if !r.is_empty() {
                params.push(r);
            }
        }
        Self::new("REDACT", params)
    }
}

impl fmt::Display for IrcMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_wire())
    }
}

fn split_first_space_run(input: &str) -> Option<(&str, &str)> {
    let idx = input.find(' ')?;
    let head = &input[..idx];
    let tail = input[idx..].trim_start_matches(' ');
    Some((head, tail))
}

/// Decoded CTCP message (`\x01CMD args\x01`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtcpMessage<'a> {
    pub command: &'a str,
    pub body: Option<&'a str>,
}

/// Parses a CTCP payload if delimited by `\x01`.
pub fn parse_ctcp(text: &str) -> Option<CtcpMessage<'_>> {
    let inner = text.strip_prefix('\x01')?;
    let inner = inner.strip_suffix('\x01').unwrap_or(inner);
    if inner.is_empty() {
        return None;
    }
    match inner.split_once(' ') {
        Some((cmd, body)) => Some(CtcpMessage {
            command: cmd,
            body: Some(body),
        }),
        None => Some(CtcpMessage {
            command: inner,
            body: None,
        }),
    }
}

/// Formats a CTCP ACTION (`/me`) payload.
pub fn format_ctcp_action(action: &str) -> String {
    format!("\x01ACTION {action}\x01")
}

/// Strips mIRC/IRC color and formatting control codes (`\x02`, `\x03[fg[,bg]]`, `\x04[hex]`,
/// `\x0F`, `\x11`, `\x16`, `\x1D`, `\x1E`, `\x1F`) from text for clean search/notification display.
pub fn strip_formatting(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\x02' | '\x0F' | '\x11' | '\x16' | '\x1D' | '\x1E' | '\x1F' => {}
            '\x03' => {
                // Consume up to 2 digits foreground
                for _ in 0..2 {
                    if chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                        chars.next();
                    } else {
                        break;
                    }
                }
                // Optional `,` + up to 2 digits background (only consume comma if followed by digit)
                if chars.peek() == Some(&',') {
                    let mut look = chars.clone();
                    look.next();
                    if look.peek().is_some_and(|c| c.is_ascii_digit()) {
                        chars.next(); // consume ','
                        for _ in 0..2 {
                            if chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                                chars.next();
                            } else {
                                break;
                            }
                        }
                    }
                }
            }
            '\x04' => {
                // Hex color code: up to 6 hex chars, optional `,` + 6 hex chars
                for _ in 0..6 {
                    if chars.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                        chars.next();
                    } else {
                        break;
                    }
                }
                if chars.peek() == Some(&',') {
                    let mut look = chars.clone();
                    look.next();
                    if look.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                        chars.next();
                        for _ in 0..6 {
                            if chars.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                                chars.next();
                            } else {
                                break;
                            }
                        }
                    }
                }
            }
            other => out.push(other),
        }
    }
    out
}
