//! The splash lightbox of the collection (`openLightbox` of
//! ui/profile-view.js): what it shows for a skin and what its keys do. The
//! lightbox is modal: Escape closes it, a click anywhere closes it, and Tab
//! stays on the close button, which is the only thing in it that can take the
//! focus.

use serde_json::{json, Value};

use crate::assets_url::Assets;
use crate::profile_overview::replace_tokens;

use super::rarity::Rarity;
use super::view::skin_splash_url;

/// The skin a lightbox opens with, as the card it was opened from knew it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LightboxSkin {
    pub champion_id: Option<i64>,
    pub num: Option<i64>,
    pub name: Option<String>,
    /// The champion's name, the title of a skin without a name of its own.
    pub champion_name: String,
    pub rarity: Rarity,
    pub owned: bool,
}

/// Everything the lightbox paints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LightboxView {
    pub aria_label: String,
    /// The full-width splash; none while the catalog does not know the
    /// champion.
    pub splash: Option<String>,
    /// The tooltip and alternative text of the splash.
    pub alt: String,
    /// `col-lb-bar r-<tier>`.
    pub bar_class: String,
    pub title: String,
    /// The tier's name, or "not owned".
    pub sub: String,
    pub close_text: String,
}

/// `openLightbox`: the view of one skin. The splash source is built once, here,
/// from the catalog of this moment, like the old UI builds it when the
/// lightbox opens.
pub fn lightbox_view(
    skin: &LightboxSkin,
    assets: &Assets,
    t: &dyn Fn(&str) -> String,
) -> LightboxView {
    let name = skin.name.as_deref().filter(|name| !name.is_empty());
    LightboxView {
        aria_label: t("profile.col.zoomAria"),
        splash: skin_splash_url(assets, skin.champion_id, skin.num),
        alt: replace_tokens(
            &t("profile.col.previewAria"),
            &[("name", name.unwrap_or_default().to_owned())],
        ),
        bar_class: format!("col-lb-bar r-{}", skin.rarity.class()),
        title: name.map_or_else(|| skin.champion_name.clone(), str::to_owned),
        sub: if skin.owned {
            t(skin.rarity.label_key())
        } else {
            t("profile.col.notOwned")
        },
        close_text: t("profile.col.close"),
    }
}

/// What a key does while the lightbox is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// Escape: closes the lightbox and goes no further.
    Close,
    /// Tab: cancelled, and the focus goes to the close button.
    FocusClose,
    /// Any other key travels on untouched.
    Ignore,
}

pub fn key_action(key: &str) -> KeyAction {
    match key {
        "Escape" => KeyAction::Close,
        "Tab" => KeyAction::FocusClose,
        _ => KeyAction::Ignore,
    }
}

/// The keys that act, and what they do, as the table the document listener
/// reads: the script holds no rule of its own.
pub fn key_table() -> Value {
    let name = |action: KeyAction| match action {
        KeyAction::Close => "close",
        KeyAction::FocusClose => "focus",
        KeyAction::Ignore => "ignore",
    };
    let mut table = serde_json::Map::new();
    for key in ["Escape", "Tab"] {
        table.insert(key.to_owned(), json!(name(key_action(key))));
    }
    Value::Object(table)
}
