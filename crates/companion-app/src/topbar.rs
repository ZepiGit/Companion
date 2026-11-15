//! The topbar: `header.app-topbar` of ui/index.html — champion
//! banner, mode selector and badges. The banner line and the badge states are
//! derived from the app state (gameflow phase, mode, status and live events);
//! the sync logic of ui/tab-router.js (syncModeButtons) and main.js
//! (listen("status"), listen("live")) lives in the state and core modules.

use dioxus::prelude::*;

use companion_core::draft_board::banner::{MatchupChip, MatchupView};
use companion_core::draft_board::{banner_matchup, banner_sources, second_line, BannerInputs};
use companion_core::i18n::Lang;
use companion_core::shell::{banner_champion, banner_text, BannerSources, Mode, TabId};

use companion_core::assets_url::Assets;

use crate::data::static_data::CatalogState;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::state::AppState;

#[component]
pub fn Topbar() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let mode = state.mode();
    let active_tab_signal = state.active_tab;
    let active_tab: TabId = *active_tab_signal.read();
    // The champ select and the running game drive the banner: the second
    // line, the compact lane line and the matchup chips.
    let (champ_text, phase_text, vs, matchup, icon) = banner_of(&state, mode, lang);
    // The click handlers need their own copies of the Copy signal handles.
    let set_mode_state = state.clone();

    rsx! {
        header { class: "app-topbar",
            // Champion banner: portrait, name and matchup of the banner
            // champion; without one the portrait stays hidden.
            div { class: "topbar-champ",
                FallbackImg {
                    id: Some("banner-icon".to_owned()),
                    class: "banner-icon".to_owned(),
                    title: String::new(),
                    alt: Some(String::new()),
                    primary: icon,
                }
                div { class: "banner-info",
                    span { class: "banner-title-row",
                        strong { id: "champ", "{champ_text}" }
                        span { id: "champ-vs", class: "champ-vs", hidden: vs.is_none(),
                            if let Some(vs) = &vs {
                                "{vs}"
                            }
                        }
                        span { class: "topbar-matchup", id: "banner-matchup", hidden: matchup.is_none(),
                            if let Some(matchup) = &matchup {
                                BannerMatchup { matchup: matchup.clone() }
                            }
                        }
                    }
                    span { id: "phase", class: "banner-sub", hidden: phase_text.is_empty(), "{phase_text}" }
                }
            }

            // Mode selector: the parent group picks ARAM and shows its three
            // sub-modes; data-mode is deliberately not used on the toggle.
            nav {
                class: "mode-control topbar-modes",
                id: "mode-control",
                aria_label: "Game mode",
                "data-i18n-aria": "mode.label",

                ModeButton { mode: Mode::Rift, label_key: "mode.riftShort", lang: lang }
                button {
                    class: if mode_is_alt(mode) { "mode-btn mode-alt-toggle active" } else { "mode-btn mode-alt-toggle" },
                    "type": "button",
                    id: "mode-alt-toggle",
                    aria_controls: "mode-alt-options",
                    aria_expanded: if mode_is_alt(mode) { "true" } else { "false" },
                    aria_pressed: if mode_is_alt(mode) { "true" } else { "false" },
                    "data-i18n": "mode.alt",
                    onclick: move |_| {
                        // The "ARAM & Arena" parent group selects ARAM, its
                        // default (tab-router.js).
                        set_mode_state.set_mode(Mode::Aram);
                    },
                    {i18n_ctx::tr(lang, "mode.alt").as_ref()}
                }
                div {
                    class: "mode-alt-options",
                    id: "mode-alt-options",
                    role: "group",
                    "data-i18n-aria": "mode.alt",
                    // The alt-mode group is visible only when the current mode
                    // is an alt mode; rift hides it.
                    hidden: !mode_is_alt(mode),
                    ModeButton { mode: Mode::Aram, label_key: "mode.aram", lang: lang }
                    ModeButton { mode: Mode::Mayhem, label_key: "mode.mayhem", lang: lang }
                    ModeButton { mode: Mode::Arena, label_key: "mode.arena", lang: lang }
                }
            }

            div { class: "badges",
                // Customize belongs to the live tab's edit mode and hides on
                // every other tab (switchTab in tab-router.js).
                button {
                    id: "customize-btn",
                    class: "mini",
                    "data-mode": "both",
                    "data-i18n": "customize.button",
                    title: "Customize dashboard layout - drag widgets to reorder, hide unwanted sections",
                    aria_label: "Customize dashboard layout",
                    aria_pressed: "false",
                    hidden: active_tab != TabId::Live,
                    {i18n_ctx::tr(lang, "customize.button").as_ref()}
                }
                span {
                    id: "badge-lcu",
                    class: if state.lcu_connected() { "badge on" } else { "badge off" },
                    "data-i18n": "badge.client",
                    {i18n_ctx::tr(lang, "badge.client").as_ref()}
                }
                span {
                    id: "badge-live",
                    class: if state.in_game() { "badge on" } else { "badge off" },
                    "data-i18n": "badge.ingame",
                    {i18n_ctx::tr(lang, "badge.ingame").as_ref()}
                }
                // Update notice: only visible when check_update reports a
                // newer release (the update check follows with the app surface).
                button { id: "update-badge", class: "badge update", hidden: true }
                // Fullscreen notice: only visible when the backend detects
                // real exclusive fullscreen (the hint source follows later).
                button { id: "overlay-hint-badge", class: "badge update", hidden: true }
            }
        }
    }
}

/// One `mode-btn` of the selector; the active and pressed states follow
/// syncModeButtons in tab-router.js.
#[component]
fn ModeButton(mode: Mode, label_key: &'static str, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let current = state.mode();
    rsx! {
        button {
            class: if current == mode { "mode-btn active" } else { "mode-btn" },
            "type": "button",
            "data-mode": "{mode.as_str()}",
            aria_pressed: if current == mode { "true" } else { "false" },
            "data-i18n": "{label_key}",
            onclick: move |_| state.set_mode(mode),
            {i18n_ctx::tr(lang, label_key).as_ref()}
        }
    }
}

/// The champion banner (`refreshBannerChampion`): `#champ` through the
/// fallback chain of `resolveBannerChampion` (the running game, the champ
/// select, the last selection, the stored last pick, the champion of the
/// profile's most recent match), the second line, and the lane line and
/// chips of `refreshBannerMatchup`.
fn banner_of(
    state: &AppState,
    mode: Mode,
    lang: Lang,
) -> (
    String,
    String,
    Option<String>,
    Option<MatchupView>,
    Option<String>,
) {
    let session = state.live.session.read();
    // The banner names and portraits come from the champion catalog alone;
    // the item table stays where it is.
    let assets = match &state.data.static_data.state.read().meta {
        CatalogState::Ready(meta) => Assets {
            version: Some(meta.version.clone()),
            meta_version: Some(meta.version.clone()),
            champs: Some(meta.champions.clone()),
            ..Assets::default()
        },
        _ => Assets::default(),
    };
    let selection = &state.data.champion;
    let banner = selection.banner.read().clone();
    let last = {
        let prefs = state.prefs();
        let prefs = prefs.read();
        crate::data::champion::last_champ(&mut crate::data::Peek(&prefs))
    };
    let recent = state
        .profile
        .state
        .read()
        .displayed
        .as_ref()
        .and_then(|shown| {
            shown
                .data
                .matches
                .as_ref()?
                .first()?
                .get("championId")?
                .as_i64()
        });
    let sources = BannerSources {
        banner: banner.as_ref().map(|pick| (pick.id, pick.name.as_str())),
        last: last.as_ref().map(|pick| (pick.id, pick.name.as_str())),
        recent,
        ..banner_sources(&session, &assets)
    };
    let resolved = banner_champion(&sources, |id| {
        assets
            .champs
            .as_ref()?
            .get(&id)
            .map(|champ| champ.name.clone())
    });
    let rec_pos = state.data.champs.rec_pos.read().clone();
    let detail = state.data.champs.detail.page.read();
    let position = detail
        .last_rec
        .as_ref()
        .and_then(|rec| rec.get("position"))
        .and_then(serde_json::Value::as_str);
    let inputs = BannerInputs {
        assets: &assets,
        lang,
        own_id: resolved.as_ref().map(|(id, _)| *id),
        rec_pos: &rec_pos,
        browse_synergies: detail.last_syn.as_ref(),
        browse_position: position,
    };
    let (vs, matchup) = banner_matchup(&session, &inputs);
    (
        banner_text(resolved.as_ref(), lang),
        second_line(&session, mode, lang),
        vs,
        matchup,
        // `applyBannerSecondLine(c?.id)`: the portrait of the banner champion.
        resolved
            .as_ref()
            .and_then(|(id, _)| assets.champ_icon_url(*id)),
    )
}

/// `LiveMatchup.renderBanner`: own pick [+ partner] VS the opponents.
#[component]
fn BannerMatchup(matchup: MatchupView) -> Element {
    rsx! {
        div { class: "mu-side",
            BannerChip { chip: matchup.own.clone() }
            if let Some(partner) = &matchup.partner {
                span { class: "mu-plus", "+" }
                BannerChip { chip: partner.clone() }
            }
        }
        span { class: "mu-vs", "{matchup.vs}" }
        div { class: "mu-side",
            for (index, chip) in matchup.opponents.iter().enumerate() {
                BannerChip { key: "{index}", chip: chip.clone() }
            }
        }
    }
}

/// `champChip` of ui/live-matchup.js.
#[component]
fn BannerChip(chip: MatchupChip) -> Element {
    rsx! {
        div { class: "mu-chip",
            crate::live::draft::Img { img: chip.icon.clone() }
            div { class: "mu-chip-text",
                span { class: "mu-name", "{chip.name}" }
                if let Some(role) = &chip.role {
                    span { class: "mu-role", "{role}" }
                }
                if let Some(wr) = &chip.wr {
                    span { class: "{wr.class}", title: "{chip.wr_title}", "{wr.text}" }
                }
            }
        }
    }
}

fn mode_is_alt(mode: Mode) -> bool {
    matches!(mode, Mode::Aram | Mode::Mayhem | Mode::Arena)
}
