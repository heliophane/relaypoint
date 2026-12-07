use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::message::IrcMessage;

/// An in-flight IRCv3 `BATCH` container.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveBatch {
    pub reference: String,
    pub batch_type: String,
    pub params: Vec<String>,
    pub parent_ref: Option<String>,
    pub messages: Vec<IrcMessage>,
    pub started_at_ms: i64,
}

/// Summary of an active batch suitable for inspector telemetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveBatchSummary {
    pub reference: String,
    pub batch_type: String,
    pub params: Vec<String>,
    pub message_count: usize,
    pub started_at_ms: i64,
}

/// Event produced when a `BATCH` starts or completes.
#[derive(Debug, Clone)]
pub enum BatchOutcome {
    Started(String),
    Completed(ActiveBatch),
}

/// Tracks active nested and flat IRCv3 batches.
#[derive(Debug, Clone, Default)]
pub struct BatchTracker {
    active: HashMap<String, ActiveBatch>,
    order: Vec<String>,
    pub completed_count: u64,
}

impl BatchTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes a `BATCH +ref type [params...]` or `BATCH -ref` message.
    pub fn handle_batch_command(
        &mut self,
        msg: &IrcMessage,
        now_ms: i64,
    ) -> Option<BatchOutcome> {
        let ref_arg = msg.param(0)?;
        if let Some(reference) = ref_arg.strip_prefix('+') {
            let batch_type = msg.param(1).unwrap_or("unknown").to_string();
            let params = if msg.params.len() > 2 {
                msg.params[2..].to_vec()
            } else {
                Vec::new()
            };
            let parent_ref = msg.tags.batch().map(str::to_string);
            let batch = ActiveBatch {
                reference: reference.to_string(),
                batch_type,
                params,
                parent_ref,
                messages: Vec::new(),
                started_at_ms: now_ms,
            };
            self.active.insert(reference.to_string(), batch);
            if !self.order.iter().any(|r| r == reference) {
                self.order.push(reference.to_string());
            }
            Some(BatchOutcome::Started(reference.to_string()))
        } else if let Some(reference) = ref_arg.strip_prefix('-') {
            self.order.retain(|r| r != reference);
            let finished = self.active.remove(reference)?;
            self.completed_count += 1;
            Some(BatchOutcome::Completed(finished))
        } else {
            None
        }
    }

    /// Appends a message carrying a `batch=<ref>` tag to its active batch if open.
    /// Returns `true` if captured into an active batch.
    pub fn push_if_batched(&mut self, msg: IrcMessage) -> bool {
        let Some(reference) = msg.tags.batch().map(str::to_string) else {
            return false;
        };
        if let Some(batch) = self.active.get_mut(&reference) {
            batch.messages.push(msg);
            true
        } else {
            false
        }
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn active_summaries(&self) -> Vec<ActiveBatchSummary> {
        self.order
            .iter()
            .filter_map(|r| self.active.get(r))
            .map(|b| ActiveBatchSummary {
                reference: b.reference.clone(),
                batch_type: b.batch_type.clone(),
                params: b.params.clone(),
                message_count: b.messages.len(),
                started_at_ms: b.started_at_ms,
            })
            .collect()
    }
}

/// Generates and tracks IRCv3 `labeled-response` correlation tags.
#[derive(Debug, Clone, Default)]
pub struct LabelTracker {
    next_id: u64,
    pending: BTreeMap<String, String>,
}

impl LabelTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates a new unique `label` tag for an outgoing request.
    pub fn allocate(&mut self, description: impl Into<String>) -> String {
        self.next_id += 1;
        let label = format!("rp-{}", self.next_id);
        self.pending.insert(label.clone(), description.into());
        label
    }

    /// Resolves a label from an incoming message or `ACK`.
    pub fn resolve(&mut self, label: &str) -> Option<String> {
        self.pending.remove(label)
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}

/// Severity of an IRCv3 `standard-replies` message (`FAIL`, `WARN`, `NOTE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StandardReplyLevel {
    Fail,
    Warn,
    Note,
}

/// Parsed IRCv3 `standard-replies` payload:
/// `<FAIL|WARN|NOTE> <command> <code> [context...] :<description>`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StandardReply {
    pub level: StandardReplyLevel,
    pub target_command: String,
    pub code: String,
    pub context: Vec<String>,
    pub description: String,
}

impl StandardReply {
    pub fn parse(msg: &IrcMessage) -> Option<Self> {
        let level = match msg.command.as_str() {
            "FAIL" => StandardReplyLevel::Fail,
            "WARN" => StandardReplyLevel::Warn,
            "NOTE" => StandardReplyLevel::Note,
            _ => return None,
        };
        if msg.params.len() < 3 {
            return None;
        }
        let target_command = msg.params[0].clone();
        let code = msg.params[1].clone();
        let description = msg.params.last().cloned().unwrap_or_default();
        let context = if msg.params.len() > 3 {
            msg.params[2..msg.params.len() - 1].to_vec()
        } else {
            Vec::new()
        };
        Some(Self {
            level,
            target_command,
            code,
            context,
            description,
        })
    }
}
