use std::collections::BTreeMap;
use std::fmt;

use chrono::DateTime;
use serde::{Deserialize, Serialize};

/// Collection of IRCv3 message tags (`@key=value;flag`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IrcTags(pub BTreeMap<String, Option<String>>);

impl IrcTags {
    /// Creates an empty tag map.
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Parses raw IRCv3 tag string (with or without a leading `@`).
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.strip_prefix('@').unwrap_or(raw);
        let mut map = BTreeMap::new();
        if trimmed.is_empty() {
            return Self(map);
        }

        for part in trimmed.split(';') {
            if part.is_empty() {
                continue;
            }
            if let Some((key, value)) = part.split_once('=') {
                if !key.is_empty() {
                    let unescaped = unescape_tag_value(value);
                    if unescaped.is_empty() {
                        // Per IRCv3, `key=` is semantically equivalent to `key` (missing/empty value),
                        // though we preserve `Some("")` or `None` consistently — storing `None` matches
                        // IRCv3 "missing or empty value" semantics cleanly while still allowing explicit check.
                        map.insert(key.to_string(), None);
                    } else {
                        map.insert(key.to_string(), Some(unescaped));
                    }
                }
            } else {
                map.insert(part.to_string(), None);
            }
        }

        Self(map)
    }

    /// Formats tags into IRCv3 wire representation (without leading `@` and without trailing space).
    /// Returns an empty string if there are no tags.
    pub fn to_wire(&self) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        let mut out = String::new();
        for (idx, (key, val)) in self.0.iter().enumerate() {
            if idx > 0 {
                out.push(';');
            }
            out.push_str(key);
            if let Some(v) = val {
                if !v.is_empty() {
                    out.push('=');
                    out.push_str(&escape_tag_value(v));
                }
            }
        }
        out
    }

    /// Inserts a tag with an optional value.
    pub fn insert(&mut self, key: impl Into<String>, value: Option<String>) {
        self.0.insert(key.into(), value);
    }

    /// Retrieves a tag value if present and non-empty.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(|v| v.as_deref())
    }

    /// Returns whether a tag key exists (with or without value).
    pub fn contains(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    /// Returns `true` if there are no tags.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns `true` for IRCv3 client-only tags (prefixed with `+`).
    pub fn is_client_only(key: &str) -> bool {
        key.starts_with('+')
    }

    /// Returns the IRCv3 `msgid` tag value if present.
    pub fn msgid(&self) -> Option<&str> {
        self.get("msgid")
    }

    /// Parses the IRCv3 `time` tag (RFC3339 / ISO-8601) into UTC epoch milliseconds.
    pub fn server_time_ms(&self) -> Option<i64> {
        let raw = self.get("time")?;
        DateTime::parse_from_rfc3339(raw)
            .ok()
            .map(|dt| dt.timestamp_millis())
    }

    /// Returns the IRCv3 `account` tag value if present.
    pub fn account(&self) -> Option<&str> {
        self.get("account")
    }

    /// Returns the IRCv3 `label` tag value if present.
    pub fn label(&self) -> Option<&str> {
        self.get("label")
    }

    /// Returns the IRCv3 `batch` tag value if present.
    pub fn batch(&self) -> Option<&str> {
        self.get("batch")
    }

    /// Returns the IRCv3 `+reply` or `draft/reply` target msgid if present.
    pub fn reply_to(&self) -> Option<&str> {
        self.get("+reply").or_else(|| self.get("+draft/reply"))
    }

    /// Returns the IRCv3 `+draft/react` reaction string if present.
    pub fn reaction(&self) -> Option<&str> {
        self.get("+draft/react")
    }

    /// Returns the IRCv3 `+typing` tag value if present.
    pub fn typing(&self) -> Option<&str> {
        self.get("+typing")
    }

    /// Converts tags into a plain `BTreeMap<String, Option<String>>`.
    pub fn as_map(&self) -> &BTreeMap<String, Option<String>> {
        &self.0
    }
}

impl fmt::Display for IrcTags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            Ok(())
        } else {
            write!(f, "@{}", self.to_wire())
        }
    }
}

/// Unescapes an IRCv3 tag value according to the IRCv3 Message Tags spec:
/// `\:` -> `;`, `\s` -> ` `, `\\` -> `\`, `\r` -> `\r`, `\n` -> `\n`.
/// Any other `\x` yields `x`; a trailing lone `\` is dropped.
pub fn unescape_tag_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some(':') => out.push(';'),
                Some('s') => out.push(' '),
                Some('\\') => out.push('\\'),
                Some('r') => out.push('\r'),
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => {} // Trailing lone backslash is dropped per IRCv3 spec.
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Escapes an IRCv3 tag value according to the IRCv3 Message Tags spec.
pub fn escape_tag_value(val: &str) -> String {
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            ';' => out.push_str(r"\:"),
            ' ' => out.push_str(r"\s"),
            '\\' => out.push_str(r"\\"),
            '\r' => out.push_str(r"\r"),
            '\n' => out.push_str(r"\n"),
            other => out.push(other),
        }
    }
    out
}
