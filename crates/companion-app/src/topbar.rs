//! The topbar: `header.app-topbar` of ui/index.html — champion
//! banner, mode selector and badges. The banner line and the badge states are
//! derived from the app state (gameflow phase, mode, status and live events);
//! the sync logic of ui/tab-router.js (syncModeButtons) and main.js
//! (listen("status"), listen("live")) lives in the state and core modules.

use companion_ipc::backend::Backend;
use dioxus::prelude::*;

use std::cell::Cell;
use std::rc::Rc;

use companion_core::draft_board::banner::{MatchupChip, MatchupView};
use companion_core::i18n::Lang;
use companion_core::rec_model::is_alt_game_mode;
use companion_core::shell::{banner_line, BannerLine, Mode, TabId};

use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::remount::Remount;
use crate::state::AppState;

#[component]
pub fn Topbar() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let mode = state.mode();
    // The visible draft applies language changes itself, including the banner.
    let last = use_hook(|| Rc::new(Cell::new((mode, lang))));
    {
        let state = state.clone();
        use_effect(use_reactive!(|(mode, lang)| {
            let (old_mode, old_lang) = last.replace((mode, lang));
            if mode != old_mode || (lang != old_lang && !crate::live::draft::live_tab_shown(&state))
            {
                state.live.refresh_banner(&state);
            }
        }));
    }
    let active_tab_signal = state.active_tab;
    let active_tab: TabId = *active_tab_signal.read();
    // The banner as its last refresh drew it (`refreshBannerChampion`,
    // `refreshBannerMatchup`), not as the state is now: the old page redraws
    // it only at its refresh points.
    let (banner, icon_id, (refreshes, chip_renders)) = {
        let session = state.live.session.read();
        (
            session.banner().clone(),
            session.banner_icon(),
            session.banner_epochs(),
        )
    };
    // SSR runs before boot's first banner refresh. Keep later snapshots intact.
    let mut phase = banner.phase.as_str();
    if refreshes == 0 {
        if let BannerLine::ModeMap(map) = banner_line("", mode) {
            phase = map;
        }
    }
    // `applyBannerSecondLine` asks for the portrait once the catalog is in.
    let icon = icon_id.and_then(|id| state.data.static_data.read_assets().champ_icon_url(id));
    // Every refresh sets the portrait's source again (`setImgSrc`): an image
    // that did not load starts a fresh attempt, a loaded one stays.
    let icon_state = use_hook(|| Rc::new(Cell::new((false, 0u64, 0u64))));
    let icon_epoch = {
        let (failed, seen, epoch) = icon_state.get();
        if refreshes != seen {
            let epoch = if failed { epoch + 1 } else { epoch };
            icon_state.set((false, refreshes, epoch));
            epoch
        } else {
            epoch
        }
    };
    let icon_mark = |failed: bool| {
        let icon_state = icon_state.clone();
        move |_| {
            let (_, seen, epoch) = icon_state.get();
            icon_state.set((failed, seen, epoch));
        }
    };
    let icon_failed = icon_mark(true);
    let icon_loaded = icon_mark(false);
    // The customize button as the edit mode's last sync left it.
    let customize = {
        let board = state.board.board.read();
        (board.dashboard.button_key, board.dashboard.button_pressed)
    };
    let customize_click = {
        let state = state.clone();
        Callback::new(move |_: ()| state.board.toggle_customize(&state))
    };
    // The click handlers need their own copies of the Copy signal handles.
    let set_mode_state = state.clone();
    // The exclusive-fullscreen hint, followed: the badge appears with the
    // `overlay-hint` event and leaves when the next game starts. The memo
    // passes on only the flag, since the facts move with every live snapshot
    // and the topbar paints none of them.
    let hint_state = state.clone();
    let fullscreen = use_memo(move || hint_state.overlay.facts().fullscreen_hint);
    let mut fullscreen_open = use_signal(|| false);
    // The modal opens by itself on the hint's rising edge, once per session
    // like `fullscreenModalShown` of the old page: a hint the next match
    // raises again shows the badge, and the badge opens the modal on demand.
    // Opening it from the render instead put it back on every repaint while
    // the hint stood, so "Understood" could not close it until the next game.
    let opened_once = use_hook(|| Rc::new(Cell::new(false)));
    use_effect(move || {
        if !fullscreen() {
            fullscreen_open.set(false);
        } else if !opened_once.replace(true) {
            fullscreen_open.set(true);
        }
    });

    rsx! {
        header { class: "app-topbar",
            // Champion banner: portrait, name and matchup of the banner
            // champion; without one the portrait stays hidden.
            div { class: "topbar-champ",
                Remount { epoch: icon_epoch,
                    FallbackImg {
                        id: Some("banner-icon".to_owned()),
                        class: "banner-icon".to_owned(),
                        title: String::new(),
                        alt: Some(String::new()),
                        primary: icon,
                        on_error: icon_failed,
                        on_load: icon_loaded,
                    }
                }
                div { class: "banner-info",
                    span { class: "banner-title-row",
                        strong { id: "champ", "{banner.champ}" }
                        span { id: "champ-vs", class: "champ-vs", hidden: banner.vs.is_none(),
                            if let Some(vs) = &banner.vs {
                                "{vs}"
                            }
                        }
                        span { class: "topbar-matchup", id: "banner-matchup", hidden: banner.matchup.is_none(),
                            // `renderBanner` builds the chips anew on every
                            // refresh: fresh images, also for the same URL.
                            Remount { epoch: chip_renders,
                                if let Some(matchup) = &banner.matchup {
                                    BannerMatchup { matchup: matchup.clone() }
                                }
                            }
                        }
                    }
                    span { id: "phase", class: "banner-sub", hidden: phase.is_empty(), "{phase}" }
                }
            }

            // Mode selector: the parent group picks ARAM and shows its three
            // sub-modes; data-mode is deliberately not used on the toggle.
            nav {
                class: "mode-control topbar-modes",
                id: "mode-control",
                aria_label: "{i18n_ctx::tr(lang, \"mode.label\")}",
                "data-i18n-aria": "mode.label",

                ModeButton { mode: Mode::Rift, label_key: "mode.riftShort", lang: lang }
                // The topbar has no lane scope, so the core predicate reads
                // the mode alone (the empty lane names no alt lane).
                button {
                    class: if is_alt_game_mode(mode, "") { "mode-btn mode-alt-toggle active" } else { "mode-btn mode-alt-toggle" },
                    "type": "button",
                    id: "mode-alt-toggle",
                    aria_controls: "mode-alt-options",
                    aria_expanded: if is_alt_game_mode(mode, "") { "true" } else { "false" },
                    aria_pressed: if is_alt_game_mode(mode, "") { "true" } else { "false" },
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
                    aria_label: "{i18n_ctx::tr(lang, \"mode.alt\")}",
                    "data-i18n-aria": "mode.alt",
                    // The alt-mode group is visible only when the current mode
                    // is an alt mode; rift hides it.
                    hidden: !is_alt_game_mode(mode, ""),
                    ModeButton { mode: Mode::Aram, label_key: "mode.aram", lang: lang }
                    ModeButton { mode: Mode::Mayhem, label_key: "mode.mayhem", lang: lang }
                    ModeButton { mode: Mode::Arena, label_key: "mode.arena", lang: lang }
                }
            }

            div { class: "badges",
                // Customize belongs to the live tab's edit mode and hides on
                // every other tab (switchTab in tab-router.js).
                crate::live::customize::CustomizeButton {
                    key_name: customize.0,
                    pressed: customize.1,
                    hidden: active_tab != TabId::Live,
                    lang,
                    on_click: customize_click,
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
                {
                    let opener = state.clone();
                    let notice = state.update.read().clone();
                    let latest = notice.as_ref().and_then(|value| value.get("latest"));
                    let hidden = latest.is_none();
                    let url = notice.as_ref().and_then(|value| value.get("url")).and_then(|value| value.as_str()).unwrap_or("").to_owned();
                    let label = latest.and_then(|value| value.as_str()).unwrap_or("").to_owned();
                    rsx! {
                        button {
                            id: "update-badge",
                            class: "badge update",
                            hidden,
                            onclick: move |_| {
                                let opener = opener.clone();
                                let url = url.clone();
                                spawn(async move {
                                    let _ = opener.backend().invoke(
                                        companion_ipc::CommandName::OpenRelease,
                                        serde_json::json!({ "url": url }),
                                    ).await;
                                });
                            },
                            "v{label}"
                        }
                    }
                }
                // Fullscreen notice: visible while the backend's
                // exclusive-fullscreen hint stands; a click opens the warning
                // again after it was closed.
                button {
                    id: "overlay-hint-badge",
                    class: "badge update",
                    hidden: !fullscreen(),
                    onclick: move |_| fullscreen_open.set(true),
                    {i18n_ctx::tr(lang, "overlay.hintBadge").as_ref()}
                }
            }
            if *fullscreen_open.read() {
                div { id: "fullscreen-warning-modal", class: "modal-backdrop",
                    h3 { "data-i18n": "overlay.fullscreenTitle",
                        {i18n_ctx::tr(lang, "overlay.fullscreenTitle").as_ref()}
                    }
                    button {
                        id: "close-fullscreen-warning",
                        class: "btn primary",
                        onclick: move |_| fullscreen_open.set(false),
                        {i18n_ctx::tr(lang, "common.understood").as_ref()}
                    }
                }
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use companion_core::assets_url::{ChampionAsset, StaticMeta};
    use serde_json::json;

    use super::*;
    use crate::data::static_data::CatalogState;
    use crate::dom_tests::Page;

    type Slot = Rc<RefCell<Option<AppState>>>;

    /// The topbar over a champ select of Ahri against Yasuo with the champion
    /// catalog loaded: the banner shows the matchup chips.
    fn page() -> (Page, AppState) {
        let slot: Slot = Rc::default();
        let mut page = Page::new({
            let slot = slot.clone();
            move || {
                let state = use_hook(AppState::new);
                use_context_provider(|| state.clone());
                use_hook(|| {
                    let mut catalogs = state.data.static_data.state;
                    let champ = |slug: &str| ChampionAsset {
                        slug: slug.to_owned(),
                        name: slug.to_owned(),
                        title: String::new(),
                        abilities: BTreeMap::new(),
                    };
                    catalogs.write().meta = CatalogState::Ready(StaticMeta {
                        version: "16.18.1".to_owned(),
                        champions: BTreeMap::from([(103, champ("Ahri")), (157, champ("Yasuo"))]),
                        ..StaticMeta::default()
                    });
                    state.live.gameflow(&state, "ChampSelect");
                    state.live.champ_select(
                        &state,
                        &json!({
                            "championId": 103, "name": "Ahri", "queueId": 420, "gameMode": "CLASSIC", "mapId": 11,
                            "position": "MID", "role": "MID",
                            "enemies": [{ "championId": 157, "name": "Yasuo" }],
                            "enemyPositions": [{ "championId": 157, "name": "Yasuo", "position": "MID" }],
                            "allies": [],
                        }),
                    );
                    slot.replace(Some(state.clone()));
                });
                rsx! { Topbar {} }
            }
        });
        page.settle();
        let state = slot.borrow().clone().expect("the page seeded");
        (page, state)
    }

    /// Fails every image of the page until every source gave up.
    fn fail_every_image(page: &mut Page) {
        for _ in 0..4 {
            for nth in 0..page.listener_count("error") {
                page.fire_image("error", nth);
            }
            page.run_effects();
        }
    }

    fn chips(html: &str) -> &str {
        let from = html.find(r#"id="banner-matchup""#).expect("the matchup");
        let to = html[from..].find(r#"id="phase""#).expect("the second line") + from;
        &html[from..to]
    }

    /// The backend's `overlay-hint` for a game in exclusive fullscreen.
    fn fullscreen_hint() -> companion_ipc::AppEvent {
        companion_ipc::AppEvent {
            name: companion_ipc::EventName::OverlayHint,
            payload: serde_json::value::RawValue::from_string(
                json!({ "kind": "exclusive_fullscreen" }).to_string(),
            )
            .expect("valid JSON"),
        }
    }

    /// The opening tag carrying `marker`, from its `<` to its `>`.
    fn opening_tag<'a>(html: &'a str, marker: &str) -> &'a str {
        let at = html.find(marker).expect("the element");
        let from = html[..at].rfind('<').expect("the tag");
        let to = at + html[at..].find('>').expect("the end of the tag");
        &html[from..to]
    }

    fn badge_hidden(html: &str) -> bool {
        opening_tag(html, r#"id="overlay-hint-badge""#).contains("hidden=true")
    }

    /// The hint raised again: the badge is back, the warning stays closed.
    fn hint_again_shows_badge_without_warning(page: &mut Page, state: &AppState) {
        page.update(|| state.apply_event(fullscreen_hint()));
        page.run_effects();
        let html = page.html();
        assert!(!badge_hidden(&html), "{html}");
        assert!(!html.contains("fullscreen-warning-modal"), "{html}");
    }

    #[test]
    fn the_banner_follows_mode_changes_without_a_live_panel() {
        let (mut page, state) = page();
        page.update_in_app(|| {
            state.switch_tab(TabId::Profile);
            state.live.gameflow(&state, "Lobby");
        });
        page.run_effects();
        page.update(|| {
            let mut prefs = state.prefs();
            prefs
                .write()
                .set_item(companion_core::prefs::keys::MODE_V1, "aram");
        });
        page.run_effects();
        let html = page.html();
        assert!(html.contains(">Howling Abyss</span>"), "{html}");

        page.update_in_app(|| state.live.gameflow(&state, "GameComplete"));
        page.run_effects();
        assert!(page.html().contains(">Ending</span>"));
        page.update(|| {
            state
                .prefs()
                .write()
                .set_item(companion_core::prefs::keys::UI_LANG_V1, "de");
        });
        page.run_effects();
        let html = page.html();
        assert!(html.contains(">Endet</span>"), "{html}");
    }

    #[test]
    fn withdrawing_the_fullscreen_hint_closes_its_warning() {
        let (mut page, state) = page();
        page.update(|| state.apply_event(fullscreen_hint()));
        page.run_effects();
        assert!(page.html().contains(r#"id="fullscreen-warning-modal""#));
        page.update(|| {
            state.apply_event(companion_ipc::AppEvent {
                name: companion_ipc::EventName::OverlayHint,
                payload: serde_json::value::RawValue::from_string(
                    json!({ "kind": "exclusive_fullscreen", "active": false }).to_string(),
                )
                .expect("valid JSON"),
            });
        });
        page.run_effects();
        let html = page.html();
        assert!(badge_hidden(&html), "{html}");
        assert!(!html.contains("fullscreen-warning-modal"), "{html}");
        hint_again_shows_badge_without_warning(&mut page, &state);
    }

    #[test]
    fn the_fullscreen_warning_closes_while_the_hint_stands() {
        let (mut page, state) = page();
        assert!(badge_hidden(&page.html()));
        let before = page.listener_count("click");

        // The hint alone, with no other repaint of the topbar, shows the
        // badge and opens the warning.
        page.update(|| state.apply_event(fullscreen_hint()));
        page.run_effects();
        let html = page.html();
        assert!(!badge_hidden(&html), "{html}");
        assert!(html.contains(r#"id="fullscreen-warning-modal""#), "{html}");

        // "Understood" closes it while the hint still stands, and a later
        // repaint of the topbar leaves it closed.
        assert_eq!(page.listener_count("click"), before + 1, "the close button");
        page.click(before);
        page.run_effects();
        page.update(|| state.switch_tab(TabId::Profile));
        page.run_effects();
        let html = page.html();
        assert!(state.overlay.facts_peek().fullscreen_hint);
        assert!(!html.contains("fullscreen-warning-modal"), "{html}");
        assert!(!badge_hidden(&html), "the badge stays while the hint does");

        // The next game ends the hint and the badge leaves with it. When the
        // following match raises the hint again, the badge returns and the
        // warning waits for it: it opens by itself once per session.
        page.update(|| {
            state
                .overlay
                .set_facts(|facts| facts.fullscreen_hint = false)
        });
        page.run_effects();
        assert!(badge_hidden(&page.html()), "{}", page.html());
        hint_again_shows_badge_without_warning(&mut page, &state);
    }

    #[test]
    fn a_refresh_of_the_same_matchup_gives_its_chips_a_fresh_image_attempt() {
        let (mut page, state) = page();
        let html = page.html();
        assert!(chips(&html).contains(r#"class="mu-icon""#), "{html}");
        fail_every_image(&mut page);
        let html = page.html();
        assert!(chips(&html).contains("mu-icon img-missing"), "{html}");

        // A render that is no banner refresh leaves the failed images alone.
        page.update(|| state.switch_tab(TabId::Profile));
        let html = page.html();
        assert!(chips(&html).contains("mu-icon img-missing"));

        // `refreshBannerMatchup()` with the same matchup: new chips, new images.
        page.update(|| state.live.refresh_banner_matchup(&state));
        let html = page.html();
        assert!(!chips(&html).contains("img-missing"), "{html}");
        assert!(chips(&html).contains("Yasuo.png"), "{html}");
    }

    #[test]
    fn a_refresh_retries_a_failed_portrait_and_leaves_a_loaded_one() {
        let (mut page, state) = page();
        let portrait = |html: &str| opening_tag(html, r#"id="banner-icon""#).to_owned();
        assert!(portrait(&page.html()).contains("Ahri.png"));
        let chip_images = page.html().matches("mu-icon").count();
        assert_eq!(chip_images, 2);
        // A loaded portrait stays as it is through a refresh: only the chips
        // are built anew.
        page.fire_image("load", 0);
        let before = page.listener_count("load");
        page.update(|| state.live.refresh_banner(&state));
        assert_eq!(page.listener_count("load") - before, chip_images);
        fail_every_image(&mut page);
        assert!(
            portrait(&page.html()).contains("img-missing"),
            "{}",
            page.html()
        );
        // A failed one starts over with the next refresh, with the chips.
        let before = page.listener_count("load");
        page.update(|| state.live.refresh_banner(&state));
        let html = page.html();
        assert!(
            portrait(&html).contains("Ahri.png") && !portrait(&html).contains("img-missing"),
            "{html}"
        );
        assert_eq!(page.listener_count("load") - before, chip_images + 1);
    }
}
