//! The message vocabulary of the overlay protocol. The tag `"t"` and the
//! field spellings are the wire contract with the overlay process; the
//! golden strings in `tests/protocol.rs` pin the encoded form byte for byte.
//! `RawValue` keeps event payloads and request arguments byte-identical
//! instead of rebuilding them from a parsed tree.
//!
//! There is no derived `Deserialize` on purpose: serde's internally tagged
//! enums buffer their fields and lose the raw JSON text (serde-rs/json#779).
//! Parsing goes through [`crate::protocol::codec::decode`], which dispatches
//! on the tag first and parses the line into a plain struct of that variant,
//! keeping the raw passthrough alive.

use crate::events::EventName;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::Value;

/// The protocol version both sides announce in `Hello`. A peer that answers
/// with a different version is told `Bye` and the session ends.
pub const PROTOCOL: u32 = 1;

/// Which side of the protocol a session belongs to, announced in `Hello`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// The main process that owns the command handlers and the event pump.
    Host,
    /// The overlay process that draws the windows and invokes commands.
    Overlay,
}

/// Which of the overlay process's windows a `Window` message addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowTarget {
    /// The in-game overlay window.
    Overlay,
    /// The loading-screen window.
    Loadscreen,
}

/// Window geometry in physical pixels; screen coordinates can be negative on
/// multi-monitor setups, sizes cannot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// One message on the overlay wire. Everything between the two processes
/// travels as one of these, encoded as a single JSON line (`codec`).
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum Message {
    /// The opening handshake; both sides send one before anything else.
    Hello {
        protocol: u32,
        role: Role,
        pid: u32,
        /// Reserved for the HWND exchange the spec keeps for the overlay
        /// child (spec.md: the child reports its windows back). Both sides
        /// send an empty list today; the field exists so the wire shape does
        /// not change when the exchange lands (`protocol` would have to
        /// change with it, since nothing reads the list yet).
        hwnds: Vec<u64>,
    },
    /// An event from the host to the overlay: the wire name plus the payload
    /// JSON, untouched — the same shape as `AppEvent`.
    Event {
        name: EventName,
        payload: Box<RawValue>,
    },
    /// A command invocation from the overlay to the host.
    Request {
        id: u64,
        cmd: String,
        args: Box<RawValue>,
    },
    /// The host's answer to a `Request`, matched by `id`.
    Response {
        id: u64,
        ok: Option<Value>,
        err: Option<String>,
    },
    /// The host mirroring anchor-window state to the overlay process.
    Window {
        target: WindowTarget,
        visible: bool,
        rect: WindowRect,
        interactive: bool,
    },
    /// A deliberate goodbye; the receiver ends the session.
    Bye { reason: String },
}
