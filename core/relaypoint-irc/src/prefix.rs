use std::fmt;

use serde::{Deserialize, Serialize};

/// IRC message source prefix (`:server.name` or `:nick!user@host`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Prefix {
    Server(String),
    User {
        nick: String,
        user: Option<String>,
        host: Option<String>,
    },
}

impl Prefix {
    /// Parses a prefix string (with or without a leading `:`).
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.strip_prefix(':').unwrap_or(raw);
        if s.is_empty() {
            return None;
        }

        if let Some((nick_part, host)) = s.split_once('@') {
            if let Some((nick, user)) = nick_part.split_once('!') {
                return Some(Self::User {
                    nick: nick.to_string(),
                    user: (!user.is_empty()).then(|| user.to_string()),
                    host: (!host.is_empty()).then(|| host.to_string()),
                });
            }
            return Some(Self::User {
                nick: nick_part.to_string(),
                user: None,
                host: (!host.is_empty()).then(|| host.to_string()),
            });
        }

        if let Some((nick, user)) = s.split_once('!') {
            return Some(Self::User {
                nick: nick.to_string(),
                user: (!user.is_empty()).then(|| user.to_string()),
                host: None,
            });
        }

        if s.contains('.') {
            Some(Self::Server(s.to_string()))
        } else {
            Some(Self::User {
                nick: s.to_string(),
                user: None,
                host: None,
            })
        }
    }

    /// Returns the nickname if this is a user prefix, or the server name if a server prefix.
    pub fn display_name(&self) -> &str {
        match self {
            Self::Server(name) => name,
            Self::User { nick, .. } => nick,
        }
    }

    /// Returns the nick only when this is a `User` prefix.
    pub fn nick(&self) -> Option<&str> {
        match self {
            Self::User { nick, .. } => Some(nick),
            Self::Server(_) => None,
        }
    }

    /// Returns the username when available.
    pub fn user(&self) -> Option<&str> {
        match self {
            Self::User { user, .. } => user.as_deref(),
            Self::Server(_) => None,
        }
    }

    /// Returns the host when available.
    pub fn host(&self) -> Option<&str> {
        match self {
            Self::User { host, .. } => host.as_deref(),
            Self::Server(_) => None,
        }
    }
}

impl fmt::Display for Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Server(s) => write!(f, "{s}"),
            Self::User { nick, user, host } => {
                write!(f, "{nick}")?;
                if let Some(u) = user {
                    write!(f, "!{u}")?;
                }
                if let Some(h) = host {
                    write!(f, "@{h}")?;
                }
                Ok(())
            }
        }
    }
}
