//! The collection sub-tab of the profile: the skins, profile icons, ward skins
//! and emotes the account owns, with the optional full skin catalog, a search,
//! a champion picker, two groupings and a splash lightbox
//! (`collectionView`, `fetchCollection` and `openLightbox` of
//! ui/profile-view.js).
//!
//! Data in, data out: the controls arrive as a [`view::ViewState`], the data as
//! [`data::Collection`], the champion catalog as [`Assets`](crate::assets_url::Assets), and
//! every text the UI translates is composed through a caller-supplied
//! translator. The golden cases (`tools/oracle/cases/profile_collection.mjs`)
//! record the running JS, so the Dioxus tab and the tests drive the very same
//! functions.

pub mod collator;
pub mod data;
pub mod lightbox;
pub mod rarity;
pub mod view;

pub use collator::{champion_name, collation_names, Collator};
pub use data::{Collection, InventoryEntry, InventoryItem, SkinEntry};
pub use lightbox::{key_action, key_table, lightbox_view, KeyAction, LightboxSkin, LightboxView};
pub use rarity::{rarity_bucket, Rarity};
pub use view::{
    allowed_image_url, page_view, skin_splash_url, ward_asset_url, Card, Category, ChampFilter,
    ContentView, Env, Grouping, Inputs, PageView, ShowAll, ViewState,
};
