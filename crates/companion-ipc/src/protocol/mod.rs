//! The overlay wire protocol between the host process and the overlay
//! process: the message vocabulary (`message`), the JSON-lines codec
//! (`codec`), and the client/server sessions over any `AsyncRead +
//! AsyncWrite` transport (`session`). The sessions are native-only — the
//! wasm UI reaches the backend through the `Backend` seam instead of driving
//! its own process.

pub mod codec;
pub mod message;
#[cfg(not(target_arch = "wasm32"))]
pub mod session;

pub use codec::{decode, encode, CodecError, MAX_LINE_BYTES};
pub use message::{Message, Role, WindowRect, WindowTarget, PROTOCOL};
#[cfg(not(target_arch = "wasm32"))]
pub use session::{
    ClientSession, EventStream, Ordered, Queued, ServerSession, SessionError, WindowMessage,
    WindowStream, INVOKE_TIMEOUT,
};
