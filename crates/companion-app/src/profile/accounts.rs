//! The account side of the tab: the favorites, the favorite toggle, the
//! recently seen accounts, the back row to the own profile and the offline
//! notice of a stored snapshot (ui/profile-view.js:21-132, :248-270,
//! :1505-1547, :1645-1657). The bookkeeping itself is
//! `companion_core::profile_overview::accounts`; the storage keys are shared
//! with the old UI.

use companion_core::champs_model::replace_tokens;
use companion_core::i18n::Lang;
use companion_core::profile_overview::accounts::{self, FavoriteAccount, RecentAccount};
use companion_core::profile_overview::clock::{format_utc_minute, valid_instant};
use companion_core::profile_overview::{profile_display_name, valid_puuid, AccountIdentity};
use dioxus::prelude::*;

use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::profile::state::go_back_to_own;
use crate::profile::{host_of, spawn_open_foreign, use_snapshot_assets};
use crate::state::AppState;
use crate::state_card::StateCard;

/// `formatCachedAt` for a list of instants: medium date plus short time in
/// the app language, formatted by the platform's `Intl` through the document
/// (the web view and the browser both have it). Until the answer arrives — and
/// in a headless render — the neutral UTC text stands in.
fn use_date_labels(stamps: Vec<i64>, lang: Lang) -> Vec<String> {
    let request = stamps.clone();
    let resource = use_resource(use_reactive!(|(request, lang)| async move {
        let stamps = request;
        if stamps.is_empty() {
            return None;
        }
        let list = serde_json::to_string(&stamps).expect("instants serialize");
        let script = format!(
            r#"const lang = {lang};
const format = (ms) => {{
    const date = new Date(ms);
    try {{
        return new Intl.DateTimeFormat(lang, {{ dateStyle: "medium", timeStyle: "short" }}).format(date);
    }} catch {{
        return date.toLocaleString();
    }}
}};
return {list}.map(format);"#,
            lang = serde_json::to_string(lang.code()).expect("a code serializes"),
        );
        let value = dioxus::document::eval(&script).await.ok()?;
        serde_json::from_value::<Vec<String>>(value).ok()
    }));
    let answer = resource.read().clone().flatten();
    match answer {
        Some(labels) if labels.len() == stamps.len() => labels,
        _ => stamps.iter().map(|ms| format_utc_minute(*ms)).collect(),
    }
}

fn identity_of_favorite(account: &FavoriteAccount) -> AccountIdentity {
    AccountIdentity {
        puuid: Some(account.puuid.clone()),
        game_name: account.game_name.clone(),
        tag_line: account.tag_line.clone(),
        profile_icon_id: account.profile_icon_id,
        level: None,
    }
}

/// `.profile-favorites`: the favorite accounts, each one click from its
/// profile, with a remove button.
#[component]
pub(crate) fn Favorites(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let rows = accounts::favorite_accounts(&*state.prefs().read());
    rsx! {
        section { class: "profile-favorites",
            h3 { class: "profile-favorites-title", {t("profile.favorite.title")} }
            if rows.is_empty() {
                p { class: "profile-favorites-empty", {t("profile.favorite.empty")} }
            } else {
                div { class: "profile-favorites-list",
                    for account in rows {
                        {
                            let name = profile_display_name(account.game_name.as_deref(), account.tag_line.as_deref());
                            let remove_label = format!("{}: {name}", t("profile.favorite.remove"));
                            let (open_state, remove_state) = (state.clone(), state.clone());
                            let (open_puuid, remove_identity) = (account.puuid.clone(), identity_of_favorite(&account));
                            rsx! {
                                div { key: "{account.puuid}", class: "profile-favorite-entry",
                                    button {
                                        class: "profile-favorite-open",
                                        "type": "button",
                                        "data-puuid": "{account.puuid}",
                                        onclick: move |_| spawn_open_foreign(&open_state, open_puuid.clone()),
                                        "{name}"
                                    }
                                    button {
                                        class: "profile-favorite-remove",
                                        "type": "button",
                                        "data-puuid": "{account.puuid}",
                                        aria_label: "{remove_label}",
                                        onclick: move |_| {
                                            let identity = remove_identity.clone();
                                            remove_state.with_store(|store| accounts::set_profile_favorite(store, &identity, false));
                                        },
                                        "\u{d7}"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// `.profile-favorite-toggle` of the hero: adds or removes the displayed
/// account. Only an account with a valid puuid can be a favorite.
#[component]
pub(crate) fn FavoriteToggle(identity: AccountIdentity, lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let Some(puuid) = identity.puuid.as_deref().and_then(valid_puuid) else {
        return rsx! {};
    };
    let active =
        accounts::is_favorite(&accounts::favorite_accounts(&*state.prefs().read()), &puuid);
    let label = i18n_ctx::tr(
        lang,
        if active {
            "profile.favorite.remove"
        } else {
            "profile.favorite.add"
        },
    );
    rsx! {
        button {
            class: "profile-favorite-toggle",
            "type": "button",
            "data-puuid": "{puuid}",
            aria_pressed: if active { "true" } else { "false" },
            onclick: move |_| {
                let identity = identity.clone();
                state.with_store(|store| accounts::set_profile_favorite(store, &identity, !active));
            },
            {label.as_ref()}
        }
    }
}

/// `.profile-recent-accounts`: the recently seen or deliberately opened
/// accounts. They are not Riot login switches: with the client running they
/// reload fresh, otherwise they fall back to the local snapshot.
#[component]
pub(crate) fn RecentAccounts(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let assets = use_snapshot_assets();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let recents: Vec<RecentAccount> = accounts::recent_accounts(&*state.prefs().read());
    // The sentinel filter runs once; the labels follow the stamps in order.
    let cached_stamps: Vec<Option<i64>> = recents
        .iter()
        .map(|account| account.cached_at.filter(|at| *at != 0))
        .collect();
    let stamps: Vec<i64> = cached_stamps.iter().filter_map(|stamp| *stamp).collect();
    let labels = use_date_labels(stamps, lang);
    let metas: Vec<String> = {
        let mut stamp_index = 0;
        cached_stamps
            .iter()
            .map(|stamp| match stamp {
                Some(_) => {
                    let date = labels.get(stamp_index).cloned().unwrap_or_default();
                    stamp_index += 1;
                    replace_tokens(&t("profile.recent.cached"), &[("date", &date)])
                }
                None => t("profile.recent.noSnapshot"),
            })
            .collect()
    };
    rsx! {
        // A named container needs a role (axe aria-prohibited-attr).
        div { class: "profile-recent-accounts", role: "group", aria_label: t("profile.recent.title"),
            if !recents.is_empty() {
                div { class: "profile-recent-title", {t("profile.recent.title")} }
                div { class: "profile-recent-list",
                    for (account, meta) in recents.into_iter().zip(metas) {
                        {
                            let name = profile_display_name(Some(&account.game_name), Some(&account.tag_line));
                            let (primary, fallback) = match account.profile_icon_id {
                                Some(id) => {
                                    (assets.profile_icon_url(id), assets.profile_icon_fallback_url(id))
                                }
                                None => (None, None),
                            };
                            let open_label = replace_tokens(&t("profile.recent.open"), &[("name", &name)]);
                            let forget_label = replace_tokens(&t("profile.recent.forgetNamed"), &[("name", &name)]);
                            let (open_state, forget_state) = (state.clone(), state.clone());
                            let (open_puuid, forget_puuid) = (account.puuid.clone(), account.puuid.clone());
                            rsx! {
                                div { key: "{account.puuid}", class: "profile-recent-account",
                                    button {
                                        class: "profile-recent-open",
                                        "type": "button",
                                        aria_label: "{open_label}",
                                        onclick: move |_| spawn_open_foreign(&open_state, open_puuid.clone()),
                                        if primary.is_some() || fallback.is_some() {
                                            FallbackImg { class: "profile-recent-icon".to_owned(), title: String::new(), primary, fallback }
                                        }
                                        span { class: "profile-recent-copy",
                                            span { class: "profile-recent-name", "{name}" }
                                            span { class: "profile-recent-meta", "{meta}" }
                                        }
                                    }
                                    button {
                                        class: "profile-recent-forget",
                                        "type": "button",
                                        title: {t("profile.recent.forget")},
                                        aria_label: "{forget_label}",
                                        onclick: move |_| {
                                            let puuid = forget_puuid.clone();
                                            forget_state.with_store(|store| accounts::forget_profile_account(store, &puuid));
                                        },
                                        "\u{d7}"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// `.profile-back`: from a foreign profile back to the own one, without
/// refetching.
#[component]
pub(crate) fn BackRow(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let label = format!("\u{2190} {}", i18n_ctx::tr(lang, "profile.search.back"));
    rsx! {
        div { class: "profile-back",
            button {
                class: "profile-back-btn",
                "type": "button",
                onclick: move |_| go_back_to_own(&host_of(&state)),
                "{label}"
            }
        }
    }
}

/// `.profile-cache-notice`: the shown profile is a stored snapshot, so the
/// numbers may be old.
#[component]
pub(crate) fn CacheNotice(cached_at: Option<i64>, lang: Lang) -> Element {
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let instant = valid_instant(cached_at.map(|at| at as f64));
    let labels = use_date_labels(instant.into_iter().collect(), lang);
    let date = labels
        .into_iter()
        .next()
        .unwrap_or_else(|| t("profile.cache.unknownAge"));
    let copy = replace_tokens(&t("profile.cache.updated"), &[("date", &date)]);
    rsx! {
        div { class: "profile-cache-notice", role: "status",
            strong { class: "profile-cache-notice-title", {t("profile.cache.offline")} }
            span { class: "profile-cache-notice-copy", "{copy}" }
        }
    }
}

/// The welcome card: no profile to show, but the favorites and the search.
#[component]
pub(crate) fn Welcome(lang: Lang) -> Element {
    rsx! {
        Favorites { lang }
        StateCard {
            kind: "nodata".to_owned(),
            title_key: "profile.welcome.title".to_owned(),
            body_key: Some("profile.welcome.body".to_owned()),
            lang,
        }
        crate::profile::search::SearchRow { open: true, lang }
    }
}
