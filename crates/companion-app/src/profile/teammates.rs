//! The "recently played with" card of the sidebar (`teammatesCard`): the
//! players the own account shared a team with at least twice in the local
//! window, from `get_profile_stats.recentlyPlayedWith`.

use companion_core::i18n::Lang;
use companion_core::profile::Teammate;
use companion_core::profile_overview::sidebar::teammate_card_rows;
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::profile::image::FallbackImg;
use crate::profile::AssetsMemo;
use crate::state_card::StateCard;

/// `.teammates-card`; `window_label` names the local window (empty while it
/// is unknown).
#[component]
pub fn TeammatesCard(rows: Vec<Teammate>, window_label: String, lang: Lang) -> Element {
    let assets = use_context::<AssetsMemo>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let list = teammate_card_rows(&rows);
    rsx! {
        section { class: "card side-card profile-side-card teammates-card",
            div { class: "profile-side-head",
                h3 { class: "side-card-title", "data-i18n": "profile.side.playedWith", {t("profile.side.playedWith")} }
                span { class: "profile-side-meta", "{window_label}" }
            }
            if list.is_empty() {
                StateCard {
                    kind: "nodata".to_owned(),
                    title_key: "profile.side.playedWith".to_owned(),
                    body_key: Some("profile.mates.empty".to_owned()),
                    lang,
                }
            } else {
                div { class: "teammate-list", role: "list", aria_label: t("profile.mates.aria"),
                    for row in list {
                        {
                            let (primary, fallback) = match row.icon_id {
                                Some(id) => {
                                    let assets = assets.read();
                                    (assets.profile_icon_url(id), assets.profile_icon_fallback_url(id))
                                }
                                None => (None, None),
                            };
                            // A known icon id always has the CDragon fallback, so the
                            // monogram shows only for players without any icon id.
                            let has_icon = primary.is_some() || fallback.is_some();
                            let wr_class = match row.wr_class() {
                                "" => "teammate-wr".to_owned(),
                                direction => format!("teammate-wr {direction}"),
                            };
                            rsx! {
                                div { key: "{row.key}", class: "teammate-row", role: "listitem",
                                    span { class: "teammate-avatar", aria_hidden: "true",
                                        if has_icon {
                                            FallbackImg { class: "teammate-avatar-image".to_owned(), title: String::new(), primary, fallback }
                                        } else {
                                            span { class: "teammate-avatar-fallback", "{row.monogram}" }
                                        }
                                    }
                                    span { class: "teammate-copy",
                                        span { class: "teammate-name", "{row.name}" }
                                        span { class: "teammate-games", {row.games_text(&t)} }
                                    }
                                    span { class: "{wr_class}", {row.wr_text(&t)} }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
