use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Tracks `005 RPL_ISUPPORT` tokens advertised by an IRC server.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IsupportState {
    pub tokens: BTreeMap<String, Option<String>>,
}

impl IsupportState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies parameters from a `005` numeric (`params[1..params.len()-1]`, excluding nick & trailing text).
    pub fn apply_005(&mut self, params: &[String]) {
        if params.len() < 2 {
            return;
        }
        // params[0] is target nick, params.last() is "are supported by this server"
        let token_slice = if params.len() > 2 {
            &params[1..params.len() - 1]
        } else {
            &params[1..]
        };

        for raw_token in token_slice {
            if let Some(removed) = raw_token.strip_prefix('-') {
                self.tokens.remove(&removed.to_ascii_uppercase());
                continue;
            }
            if let Some((key, val)) = raw_token.split_once('=') {
                self.tokens
                    .insert(key.to_ascii_uppercase(), Some(unescape_isupport(val)));
            } else if !raw_token.is_empty() {
                self.tokens.insert(raw_token.to_ascii_uppercase(), None);
            }
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.tokens
            .get(&key.to_ascii_uppercase())
            .and_then(|v| v.as_deref())
    }

    pub fn has(&self, key: &str) -> bool {
        self.tokens.contains_key(&key.to_ascii_uppercase())
    }

    /// Network name (`NETWORK=`).
    pub fn network(&self) -> Option<&str> {
        self.get("NETWORK")
    }

    /// Valid channel prefix characters (`CHANTYPES=`, defaults to `#&`).
    pub fn chantypes(&self) -> &str {
        self.get("CHANTYPES").unwrap_or("#&")
    }

    /// Returns `true` if `target` starts with one of the server's `CHANTYPES`.
    pub fn is_channel(&self, target: &str) -> bool {
        target
            .chars()
            .next()
            .is_some_and(|c| self.chantypes().contains(c))
    }

    /// Case mapping (`CASEMAPPING=`, defaults to `rfc1459`).
    pub fn casemapping(&self) -> &str {
        self.get("CASEMAPPING").unwrap_or("rfc1459")
    }

    /// `CHANMODES=` token if present.
    pub fn chanmodes(&self) -> Option<&str> {
        self.get("CHANMODES")
    }

    /// `STATUSMSG=` prefixes if present.
    pub fn statusmsg(&self) -> Option<&str> {
        self.get("STATUSMSG")
    }

    /// `LINELEN=` maximum line length if present.
    pub fn linelen(&self) -> Option<usize> {
        self.get("LINELEN").and_then(|v| v.parse().ok())
    }

    /// `UTF8ONLY` flag.
    pub fn utf8only(&self) -> bool {
        self.has("UTF8ONLY")
    }

    /// Ordered `(mode_char, sigil_char)` pairs from highest rank to lowest rank.
    /// Defaults to `[('o', '@'), ('v', '+')]` if `PREFIX` is absent.
    pub fn prefixes(&self) -> Vec<(char, char)> {
        let Some(raw) = self.get("PREFIX") else {
            return vec![('o', '@'), ('v', '+')];
        };
        let Some(inner) = raw.strip_prefix('(') else {
            return vec![('o', '@'), ('v', '+')];
        };
        let Some((modes, sigils)) = inner.split_once(')') else {
            return vec![('o', '@'), ('v', '+')];
        };
        let parsed: Vec<(char, char)> = modes.chars().zip(sigils.chars()).collect();
        if parsed.is_empty() {
            vec![('o', '@'), ('v', '+')]
        } else {
            parsed
        }
    }

    /// Returns the rank index (0 = highest) for a membership sigil (`~`, `&`, `@`, `%`, `+`).
    pub fn prefix_rank(&self, sigil: char) -> Option<usize> {
        self.prefixes().iter().position(|&(_, s)| s == sigil)
    }

    /// Maps a channel membership mode letter (e.g. `'o'`) to its prefix sigil (e.g. `'@'`).
    pub fn mode_to_sigil(&self, mode: char) -> Option<char> {
        self.prefixes()
            .into_iter()
            .find(|&(m, _)| m == mode)
            .map(|(_, s)| s)
    }

    /// Maps a membership prefix sigil (e.g. `'@'`) to its mode letter (e.g. `'o'`).
    pub fn sigil_to_mode(&self, sigil: char) -> Option<char> {
        self.prefixes()
            .into_iter()
            .find(|&(_, s)| s == sigil)
            .map(|(m, _)| m)
    }

    /// Splits leading membership sigils from a `NAMES` entry (supports `multi-prefix`, e.g. `~@alice`).
    pub fn split_nick_prefixes<'a>(&self, raw: &'a str) -> (String, &'a str) {
        let sigils: Vec<char> = self.prefixes().into_iter().map(|(_, s)| s).collect();
        let mut split_idx = 0;
        for (idx, ch) in raw.char_indices() {
            if sigils.contains(&ch) {
                split_idx = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        let sorted = self.sort_prefixes(&raw[..split_idx]);
        (sorted, &raw[split_idx..])
    }

    /// Sorts a set of membership sigils in canonical highest-to-lowest order and deduplicates them.
    pub fn sort_prefixes(&self, raw_sigils: &str) -> String {
        let order = self.prefixes();
        let mut result = String::new();
        for (_, sigil) in order {
            if raw_sigils.contains(sigil) && !result.contains(sigil) {
                result.push(sigil);
            }
        }
        result
    }
}

fn unescape_isupport(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.as_str().starts_with('x') {
            chars.next();
            let h1 = chars.next();
            let h2 = chars.next();
            if let (Some(a), Some(b)) = (h1, h2) {
                let hex_str = format!("{a}{b}");
                if let Ok(byte) = u8::from_str_radix(&hex_str, 16) {
                    out.push(byte as char);
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}
