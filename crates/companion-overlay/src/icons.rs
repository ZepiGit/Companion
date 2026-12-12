//! Item icons for the panels, fetched through the backend's `get_image`.
//!
//! The webview loads `<img src>` straight from the CDN; the overlay process
//! has no network of its own, so it asks the host for the bytes. The reply is
//! base64 PNG. Decoding happens on the fetching task, the texture upload on
//! the UI thread (only it owns the `egui::Context` frame), and until the
//! texture exists a panel paints a placeholder of the final size.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use companion_ipc::CommandName;
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::writes::WriteHost;

/// Data Dragon item icons are 64 px squares. A larger image is not an icon,
/// and refusing it up front keeps a wrong reply from allocating megabytes.
const MAX_EDGE: u32 = 512;

/// How long a URL the host failed to fetch waits before a look asks for it
/// again: the page's rows build new `img` elements that load once more, and
/// a moment of CDN or pipe trouble must not leave the item name in place of
/// its icon for the rest of the overlay process.
const RETRY_AFTER: Duration = Duration::from_secs(60);

/// What a panel gets for a URL right now.
#[derive(Clone)]
pub enum Icon {
    /// Requested, not decoded yet: paint the placeholder.
    Pending,
    Ready(egui::TextureHandle),
    /// The host refused or the bytes were no usable PNG. The panel falls back
    /// to the item name, like the `error` handler of the JS `img`. A refusal
    /// is asked for again after a back-off; bytes that are no icon are not.
    Failed,
}

// `TextureHandle` has no `Debug`; the state alone is what a failing test needs.
impl std::fmt::Debug for Icon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Pending => "Icon::Pending",
            Self::Ready(_) => "Icon::Ready",
            Self::Failed => "Icon::Failed",
        })
    }
}

enum Slot {
    Pending,
    /// Decoded off the UI thread, waiting for its texture upload.
    Decoded(egui::ColorImage),
    Texture(egui::TextureHandle),
    /// `retry_at` is when a look may ask the host again; `None` for an
    /// answer that asking again would only repeat.
    Failed {
        retry_at: Option<Instant>,
    },
}

#[derive(Default)]
struct Inner {
    slots: HashMap<String, Slot>,
    /// Taken from the first `icon` call so a delivery can wake the UI.
    repaint: Option<egui::Context>,
}

/// Shared handle: the UI thread reads it, the fetch task fills it.
#[derive(Clone)]
pub struct IconCache {
    inner: Arc<Mutex<Inner>>,
    requests: Option<UnboundedSender<String>>,
    retry_after: Duration,
}

impl IconCache {
    /// A cache with its request queue. The caller drives [`serve`](Self::serve)
    /// with the receiver exactly once.
    pub fn new() -> (Self, UnboundedReceiver<String>) {
        let (sender, receiver) = unbounded_channel();
        (
            Self {
                inner: Arc::default(),
                requests: Some(sender),
                retry_after: RETRY_AFTER,
            },
            receiver,
        )
    }

    /// A cache nobody fills on its own: preview and the shell before the host
    /// connects. Images can still be handed to [`deliver`](Self::deliver).
    pub fn detached() -> Self {
        Self {
            inner: Arc::default(),
            requests: None,
            retry_after: RETRY_AFTER,
        }
    }

    /// The same cache with another back-off for failed fetches.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_retry_after(mut self, retry_after: Duration) -> Self {
        self.retry_after = retry_after;
        self
    }

    /// The icon for `url`. The first look queues the request; later looks do
    /// not repeat it, except the first look after a failed fetch's back-off.
    pub fn icon(&self, ctx: &egui::Context, url: &str) -> Icon {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.repaint.get_or_insert_with(|| ctx.clone());
        // Panels look every icon up in every frame, so a known URL is read in
        // place: its key is copied once, when the URL is first seen.
        let Some(slot) = inner.slots.get_mut(url) else {
            inner.slots.insert(url.to_owned(), Slot::Pending);
            if let Some(requests) = &self.requests {
                // A closed queue means the host side is gone; the icon then
                // stays a placeholder.
                let _ = requests.send(url.to_owned());
            }
            return Icon::Pending;
        };
        match slot {
            Slot::Pending => Icon::Pending,
            Slot::Failed {
                retry_at: Some(retry_at),
            } if Instant::now() >= *retry_at => match &self.requests {
                Some(requests) => {
                    *slot = Slot::Pending;
                    let _ = requests.send(url.to_owned());
                    Icon::Pending
                }
                // Nobody could answer a second request.
                None => Icon::Failed,
            },
            Slot::Failed { .. } => Icon::Failed,
            Slot::Texture(handle) => Icon::Ready(handle.clone()),
            Slot::Decoded(image) => {
                let handle = ctx.load_texture(
                    format!("item-icon:{url}"),
                    std::mem::take(image),
                    egui::TextureOptions::LINEAR,
                );
                *slot = Slot::Texture(handle.clone());
                Icon::Ready(handle)
            }
        }
    }

    /// Stores the host's answer for `url`: base64 PNG, or the error text.
    pub fn deliver(&self, url: &str, reply: Result<String, String>) {
        let slot = match reply {
            Err(_) => Slot::Failed {
                retry_at: Some(Instant::now() + self.retry_after),
            },
            Ok(text) => match decode_reply(&text) {
                Ok(image) => Slot::Decoded(image),
                Err(_) => Slot::Failed { retry_at: None },
            },
        };
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.slots.insert(url.to_owned(), slot);
        if let Some(ctx) = &inner.repaint {
            ctx.request_repaint();
        }
    }

    /// Answers the queued requests one at a time until every sender is gone.
    /// The host call is the generic storage-and-command seam of the shell, so
    /// the loop needs no pipe types of its own. Over the pipe the session
    /// waits for `get_image` as long as the host's own fetch takes, so a slow
    /// CDN delays an icon instead of failing it; a failed fetch is asked for
    /// again after the back-off.
    pub async fn serve(self, mut requests: UnboundedReceiver<String>, host: Arc<dyn WriteHost>) {
        while let Some(url) = requests.recv().await {
            let reply = host
                .invoke(CommandName::GetImage.as_str(), json!({ "url": url }))
                .await
                .and_then(|value| match value {
                    Value::String(text) => Ok(text),
                    other => Err(format!("get_image answered {other}")),
                });
            self.deliver(&url, reply);
        }
    }
}

fn decode_reply(text: &str) -> Result<egui::ColorImage, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|error| format!("get_image: base64: {error}"))?;
    decode_png_bytes(&bytes)
}

/// Decodes a PNG of any colour type and depth to straight RGBA.
#[cfg(any(test, feature = "test-support"))]
pub fn decode_png(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    decode_png_bytes(bytes)
}

fn decode_png_bytes(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: (MAX_EDGE as usize) * (MAX_EDGE as usize) * 4,
        },
    );
    // Palettes and sub-byte greys expand to 8 bit, a tRNS chunk becomes
    // alpha, and 16-bit samples drop to their high byte.
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder
        .read_info()
        .map_err(|error| format!("png: {error}"))?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
        return Err(format!("png: {width}x{height} is not an icon"));
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "png: too large".to_owned())?;
    let mut buffer = vec![0; size];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|error| format!("png: {error}"))?;
    let data = &buffer[..frame.buffer_size()];
    let pixels = (width * height) as usize;
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|[red, green, blue]| [*red, *green, *blue, 255])
            .collect(),
        png::ColorType::Grayscale => data
            .iter()
            .flat_map(|grey| [*grey, *grey, *grey, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|[grey, alpha]| [*grey, *grey, *grey, *alpha])
            .collect(),
        png::ColorType::Indexed => return Err("png: palette was not expanded".to_owned()),
    };
    if rgba.len() != pixels * 4 {
        return Err("png: pixel data does not match the header".to_owned());
    }
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        &rgba,
    ))
}
