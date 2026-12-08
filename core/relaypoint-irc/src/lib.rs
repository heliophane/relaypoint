//! Pure IRC / IRCv3 protocol parser, serializer, CAP 302 negotiation,
//! SASL (`PLAIN`, `EXTERNAL`, `SCRAM-SHA-256`), ISUPPORT (`005`), batch/label
//! correlation, and slash command parsing.

pub mod batch;
pub mod cap;
pub mod commands;
pub mod isupport;
pub mod message;
pub mod prefix;
pub mod sasl;
pub mod tags;

pub use batch::{ActiveBatch, ActiveBatchSummary, BatchOutcome, BatchTracker, LabelTracker, StandardReply, StandardReplyLevel};
pub use cap::{chunk_cap_req, CapAction, CapPhase, CapState, DEFAULT_REQUESTED_CAPS};
pub use commands::{parse_user_input, UserCommand};
pub use isupport::IsupportState;
pub use message::{format_ctcp_action, parse_ctcp, strip_formatting, CtcpMessage, IrcMessage, ParseError};
pub use prefix::Prefix;
pub use sasl::{
    encode_authenticate_chunks, hmac_sha256, scram_escape_username, AuthMethod, SaslCredentials,
    SaslMechanism, SaslSession, SaslStep,
};
pub use tags::{escape_tag_value, unescape_tag_value, IrcTags};
