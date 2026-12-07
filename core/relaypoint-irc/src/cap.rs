use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::message::IrcMessage;

/// Default modern IRCv3 capabilities Relaypoint negotiates during `CAP LS 302`.
pub const DEFAULT_REQUESTED_CAPS: &[&str] = &[
    "sasl",
    "message-tags",
    "server-time",
    "cap-notify",
    "batch",
    "chghost",
    "setname",
    "away-notify",
    "account-notify",
    "multi-prefix",
    "echo-message",
    "labeled-response",
    "standard-replies",
    "extended-join",
    "invite-notify",
    "account-tag",
    "draft/chathistory",
    "draft/message-redaction",
];

/// Current state of IRCv3 capability negotiation (`CAP 302`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CapPhase {
    Idle,
    Listing,
    Requesting,
    Authenticating,
    Finished,
}

/// Action returned by `CapState::handle_cap_message` for the connection loop to execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapAction {
    None,
    SendMessages(Vec<IrcMessage>),
    StartSasl { available_mechs: Vec<String> },
    EndNegotiation(IrcMessage),
    CapsUpdated {
        added: Vec<String>,
        removed: Vec<String>,
    },
}

/// Manages IRCv3 CAP 302 negotiation and `cap-notify` updates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapState {
    pub phase: CapPhase,
    pub available: BTreeMap<String, Option<String>>,
    pub requested: BTreeSet<String>,
    pub enabled: BTreeSet<String>,
    pub rejected: BTreeSet<String>,
    pending_requests: BTreeSet<String>,
    pending_ls: bool,
}

impl Default for CapState {
    fn default() -> Self {
        Self::new()
    }
}

impl CapState {
    pub fn new() -> Self {
        Self {
            phase: CapPhase::Idle,
            available: BTreeMap::new(),
            requested: DEFAULT_REQUESTED_CAPS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            enabled: BTreeSet::new(),
            rejected: BTreeSet::new(),
            pending_requests: BTreeSet::new(),
            pending_ls: false,
        }
    }

    /// Transitions into `Listing` and builds `CAP LS 302`.
    pub fn start_ls(&mut self) -> IrcMessage {
        self.phase = CapPhase::Listing;
        self.available.clear();
        self.enabled.clear();
        self.rejected.clear();
        self.pending_requests.clear();
        self.pending_ls = false;
        IrcMessage::cap_ls()
    }

    /// Returns advertised SASL mechanisms from `available["sasl"]`, if any.
    pub fn sasl_mechanisms(&self) -> Vec<String> {
        self.available
            .get("sasl")
            .and_then(|v| v.as_deref())
            .map(|raw| {
                raw.split(',')
                    .filter(|m| !m.is_empty())
                    .map(|m| m.to_ascii_uppercase())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Marks SASL phase finished and generates `CAP END` if still negotiating.
    pub fn finish_negotiation(&mut self) -> Option<IrcMessage> {
        if self.phase != CapPhase::Finished {
            self.phase = CapPhase::Finished;
            Some(IrcMessage::cap_end())
        } else {
            None
        }
    }

    /// Processes an incoming `CAP` message.
    pub fn handle_cap_message(
        &mut self,
        msg: &IrcMessage,
        has_sasl_config: bool,
    ) -> CapAction {
        if !msg.command.eq_ignore_ascii_case("CAP") || msg.params.len() < 3 {
            return CapAction::None;
        }

        let subcommand = msg.params[1].to_ascii_uppercase();
        match subcommand.as_str() {
            "LS" => self.handle_ls(msg, has_sasl_config),
            "ACK" => self.handle_ack(msg, has_sasl_config),
            "NAK" => self.handle_nak(msg, has_sasl_config),
            "NEW" => self.handle_new(msg),
            "DEL" => self.handle_del(msg),
            "LIST" => CapAction::None,
            _ => CapAction::None,
        }
    }

    fn handle_ls(&mut self, msg: &IrcMessage, has_sasl_config: bool) -> CapAction {
        // Format: CAP <nick|*> LS [*] :<caps>
        let is_multiline = msg.params.get(2).is_some_and(|p| p == "*");
        let caps_str = msg.params.last().map(String::as_str).unwrap_or("");
        self.parse_cap_tokens_into_available(caps_str);

        if is_multiline {
            self.pending_ls = true;
            return CapAction::None;
        }
        self.pending_ls = false;

        let to_request: Vec<String> = self
            .requested
            .iter()
            .filter(|cap| {
                if cap.as_str() == "sasl" && !has_sasl_config {
                    return false;
                }
                self.available.contains_key(cap.as_str())
            })
            .cloned()
            .collect();

        if to_request.is_empty() {
            self.phase = CapPhase::Finished;
            return CapAction::EndNegotiation(IrcMessage::cap_end());
        }

        self.phase = CapPhase::Requesting;
        self.pending_requests = to_request.iter().cloned().collect();
        let req_msgs = chunk_cap_req(&to_request);
        CapAction::SendMessages(req_msgs)
    }

    fn handle_ack(&mut self, msg: &IrcMessage, has_sasl_config: bool) -> CapAction {
        let caps_str = msg.params.last().map(String::as_str).unwrap_or("");
        for token in caps_str.split_whitespace() {
            if let Some(disabled) = token.strip_prefix('-') {
                self.enabled.remove(disabled);
                self.pending_requests.remove(disabled);
            } else {
                let name = token.split('=').next().unwrap_or(token);
                self.enabled.insert(name.to_string());
                self.pending_requests.remove(name);
            }
        }
        self.check_request_completion(has_sasl_config)
    }

    fn handle_nak(&mut self, msg: &IrcMessage, has_sasl_config: bool) -> CapAction {
        let caps_str = msg.params.last().map(String::as_str).unwrap_or("");
        for token in caps_str.split_whitespace() {
            let name = token.trim_start_matches('-');
            self.rejected.insert(name.to_string());
            self.pending_requests.remove(name);
        }
        self.check_request_completion(has_sasl_config)
    }

    fn check_request_completion(&mut self, has_sasl_config: bool) -> CapAction {
        if self.phase != CapPhase::Requesting || !self.pending_requests.is_empty() {
            return CapAction::None;
        }

        if has_sasl_config && self.enabled.contains("sasl") {
            self.phase = CapPhase::Authenticating;
            return CapAction::StartSasl {
                available_mechs: self.sasl_mechanisms(),
            };
        }

        self.phase = CapPhase::Finished;
        CapAction::EndNegotiation(IrcMessage::cap_end())
    }

    fn handle_new(&mut self, msg: &IrcMessage) -> CapAction {
        let caps_str = msg.params.last().map(String::as_str).unwrap_or("");
        let mut added = Vec::new();
        let mut req_new = Vec::new();
        for token in caps_str.split_whitespace() {
            let (name, value) = split_cap_token(token);
            self.available.insert(name.clone(), value);
            added.push(name.clone());
            if self.requested.contains(&name) && !self.enabled.contains(&name) && name != "sasl" {
                req_new.push(name);
            }
        }
        if !req_new.is_empty() {
            return CapAction::SendMessages(chunk_cap_req(&req_new));
        }
        CapAction::CapsUpdated {
            added,
            removed: Vec::new(),
        }
    }

    fn handle_del(&mut self, msg: &IrcMessage) -> CapAction {
        let caps_str = msg.params.last().map(String::as_str).unwrap_or("");
        let mut removed = Vec::new();
        for token in caps_str.split_whitespace() {
            let name = token.split('=').next().unwrap_or(token).to_string();
            self.available.remove(&name);
            self.enabled.remove(&name);
            removed.push(name);
        }
        CapAction::CapsUpdated {
            added: Vec::new(),
            removed,
        }
    }

    fn parse_cap_tokens_into_available(&mut self, raw: &str) {
        for token in raw.split_whitespace() {
            let (name, value) = split_cap_token(token);
            self.available.insert(name, value);
        }
    }
}

fn split_cap_token(token: &str) -> (String, Option<String>) {
    match token.split_once('=') {
        Some((k, v)) => (k.to_string(), Some(v.to_string())),
        None => (token.to_string(), None),
    }
}

/// Splits requested capability names into `CAP REQ` messages kept well under 512-byte IRC limits.
pub fn chunk_cap_req(caps: &[String]) -> Vec<IrcMessage> {
    const MAX_CAP_ARG_BYTES: usize = 450;
    let mut out = Vec::new();
    let mut current = String::new();

    for cap in caps {
        let needed = if current.is_empty() {
            cap.len()
        } else {
            cap.len() + 1
        };
        if !current.is_empty() && current.len() + needed > MAX_CAP_ARG_BYTES {
            out.push(IrcMessage::cap_req(std::mem::take(&mut current)));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(cap);
    }

    if !current.is_empty() {
        out.push(IrcMessage::cap_req(current));
    }
    out
}
