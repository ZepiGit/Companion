//! The JSON-lines codec of the overlay protocol: one message per line, one
//! `\n` at the end. The 4 MiB line limit protects the session reader from
//! buffering an unbounded line; the old native bridge used 64 KiB frames,
//! the rewrite allows the larger snapshots the overlay panels need.
//!
//! Decoding dispatches on the tag first instead of deriving `Deserialize`
//! on `Message` — see `message` for why.

use super::message::{Message, Role, WindowRect, WindowTarget};
use crate::events::EventName;
use serde::de::IgnoredAny;
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::Value;
use std::fmt;

/// The longest line the codec accepts, newline excluded. A longer line is a
/// protocol violation and yields [`CodecError::TooLong`].
pub const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

/// Why a line could not be turned into a [`Message`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodecError {
    /// The line exceeded [`MAX_LINE_BYTES`].
    TooLong,
    /// The line was not valid JSON or not a valid message shape; the string
    /// carries the parser's explanation. Session errors must stay cloneable,
    /// and `serde_json::Error` is neither `Clone` nor `PartialEq`.
    Json(String),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => write!(f, "line exceeds {} bytes", MAX_LINE_BYTES),
            Self::Json(error) => write!(f, "invalid JSON line: {error}"),
        }
    }
}

impl std::error::Error for CodecError {}

/// Encodes one message as a single JSON line with a trailing `\n`.
pub fn encode(message: &Message) -> String {
    // Message serialization cannot fail: every field is a JSON-native type
    // and RawValue carries already valid JSON text.
    let mut line = serde_json::to_string(message).expect("Message always serializes");
    line.push('\n');
    line
}

/// The tag field every message carries; reading it first steers the dispatch.
#[derive(Deserialize)]
struct Tag {
    t: String,
}

/// One private shape per message variant. They mirror the enum exactly so a
/// plain `serde_json::from_str` can parse the whole line — which is what
/// keeps the `RawValue` passthrough working. Each declares the tag field it
/// does not need, so a line that repeats `t` is refused by this one parse as
/// it is by [`Tag`].
#[derive(Deserialize)]
struct HelloWire {
    #[serde(rename = "t")]
    _tag: IgnoredAny,
    protocol: u32,
    role: Role,
    pid: u32,
    hwnds: Vec<u64>,
}

#[derive(Deserialize)]
struct EventWire {
    #[serde(rename = "t")]
    _tag: IgnoredAny,
    name: EventName,
    payload: Box<RawValue>,
}

#[derive(Deserialize)]
struct RequestWire {
    #[serde(rename = "t")]
    _tag: IgnoredAny,
    id: u64,
    cmd: String,
    args: Box<RawValue>,
}

#[derive(Deserialize)]
struct ResponseWire {
    #[serde(rename = "t")]
    _tag: IgnoredAny,
    id: u64,
    ok: Option<Value>,
    err: Option<String>,
}

#[derive(Deserialize)]
struct WindowWire {
    #[serde(rename = "t")]
    _tag: IgnoredAny,
    target: WindowTarget,
    visible: bool,
    rect: WindowRect,
    interactive: bool,
}

#[derive(Deserialize)]
struct ByeWire {
    #[serde(rename = "t")]
    _tag: IgnoredAny,
    reason: String,
}

fn json_error(error: serde_json::Error) -> CodecError {
    CodecError::Json(error.to_string())
}

/// Decodes one line (with or without the trailing `\n`) into a message.
///
/// A line in the form [`encode`] writes starts with its tag, `{"t":"event",…`,
/// so the tag is read off that prefix and the line is parsed once, straight
/// into its variant. Any other spelling (keys in another order, whitespace,
/// an escaped tag) parses the tag first and then the variant, which is the
/// same verdict at the cost of a second pass; replies of several MiB (the
/// catalogs) are why the common form skips it.
pub fn decode(line: &str) -> Result<Message, CodecError> {
    // The limit counts the message, not the newline that frames it.
    if line.strip_suffix('\n').unwrap_or(line).len() > MAX_LINE_BYTES {
        return Err(CodecError::TooLong);
    }
    if let Some(decoded) = leading_tag(line).and_then(|tag| decode_variant(tag, line)) {
        return decoded;
    }
    let tag = serde_json::from_str::<Tag>(line).map_err(json_error)?.t;
    decode_variant(&tag, line)
        .unwrap_or_else(|| Err(CodecError::Json(format!("unknown message tag {tag:?}"))))
}

/// The tag of a line that opens like [`encode`] writes it, `{"t":"<tag>"`.
/// `None` for any other opening, and for a tag with an escape in it, whose
/// raw text would not be the tag it decodes to.
fn leading_tag(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(r#"{"t":""#)?;
    let tag = &rest[..rest.find('"')?];
    (!tag.contains('\\')).then_some(tag)
}

/// Parses `line` as the variant `tag` names; `None` when the tag names none.
fn decode_variant(tag: &str, line: &str) -> Option<Result<Message, CodecError>> {
    let decoded = match tag {
        "hello" => serde_json::from_str(line).map(|shape: HelloWire| Message::Hello {
            protocol: shape.protocol,
            role: shape.role,
            pid: shape.pid,
            hwnds: shape.hwnds,
        }),
        "event" => serde_json::from_str(line).map(|shape: EventWire| Message::Event {
            name: shape.name,
            payload: shape.payload,
        }),
        "request" => serde_json::from_str(line).map(|shape: RequestWire| Message::Request {
            id: shape.id,
            cmd: shape.cmd,
            args: shape.args,
        }),
        "response" => serde_json::from_str(line).map(|shape: ResponseWire| Message::Response {
            id: shape.id,
            ok: shape.ok,
            err: shape.err,
        }),
        "window" => serde_json::from_str(line).map(|shape: WindowWire| Message::Window {
            target: shape.target,
            visible: shape.visible,
            rect: shape.rect,
            interactive: shape.interactive,
        }),
        "bye" => serde_json::from_str(line).map(|shape: ByeWire| Message::Bye {
            reason: shape.reason,
        }),
        _ => return None,
    };
    Some(decoded.map_err(json_error))
}
