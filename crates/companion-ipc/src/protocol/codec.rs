//! The JSON-lines codec of the overlay protocol: one message per line, one
//! `\n` at the end. The 4 MiB line limit protects the session reader from
//! buffering an unbounded line; the old native bridge used 64 KiB frames,
//! the rewrite allows the larger snapshots the overlay panels need.
//!
//! Decoding dispatches on the tag first instead of deriving `Deserialize`
//! on `Message` — see `message` for why.

use super::message::{Message, Role, WindowRect, WindowTarget};
use crate::events::EventName;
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
/// keeps the `RawValue` passthrough working.
#[derive(Deserialize)]
struct HelloWire {
    protocol: u32,
    role: Role,
    pid: u32,
    hwnds: Vec<u64>,
}

#[derive(Deserialize)]
struct EventWire {
    name: EventName,
    payload: Box<RawValue>,
}

#[derive(Deserialize)]
struct RequestWire {
    id: u64,
    cmd: String,
    args: Box<RawValue>,
}

#[derive(Deserialize)]
struct ResponseWire {
    id: u64,
    ok: Option<Value>,
    err: Option<String>,
}

#[derive(Deserialize)]
struct WindowWire {
    target: WindowTarget,
    visible: bool,
    rect: WindowRect,
    interactive: bool,
}

#[derive(Deserialize)]
struct ByeWire {
    reason: String,
}

fn json_error(error: serde_json::Error) -> CodecError {
    CodecError::Json(error.to_string())
}

/// Decodes one line (with or without the trailing `\n`) into a message.
pub fn decode(line: &str) -> Result<Message, CodecError> {
    if line.len() > MAX_LINE_BYTES {
        return Err(CodecError::TooLong);
    }
    let tag = serde_json::from_str::<Tag>(line).map_err(json_error)?.t;
    match tag.as_str() {
        "hello" => {
            let shape: HelloWire = serde_json::from_str(line).map_err(json_error)?;
            Ok(Message::Hello {
                protocol: shape.protocol,
                role: shape.role,
                pid: shape.pid,
                hwnds: shape.hwnds,
            })
        }
        "event" => {
            let shape: EventWire = serde_json::from_str(line).map_err(json_error)?;
            Ok(Message::Event {
                name: shape.name,
                payload: shape.payload,
            })
        }
        "request" => {
            let shape: RequestWire = serde_json::from_str(line).map_err(json_error)?;
            Ok(Message::Request {
                id: shape.id,
                cmd: shape.cmd,
                args: shape.args,
            })
        }
        "response" => {
            let shape: ResponseWire = serde_json::from_str(line).map_err(json_error)?;
            Ok(Message::Response {
                id: shape.id,
                ok: shape.ok,
                err: shape.err,
            })
        }
        "window" => {
            let shape: WindowWire = serde_json::from_str(line).map_err(json_error)?;
            Ok(Message::Window {
                target: shape.target,
                visible: shape.visible,
                rect: shape.rect,
                interactive: shape.interactive,
            })
        }
        "bye" => {
            let shape: ByeWire = serde_json::from_str(line).map_err(json_error)?;
            Ok(Message::Bye {
                reason: shape.reason,
            })
        }
        other => Err(CodecError::Json(format!("unknown message tag {other:?}"))),
    }
}
