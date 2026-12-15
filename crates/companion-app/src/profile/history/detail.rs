//! The detail panel of an opened match (`renderMatchDetail`, ui/profile-view.js:
//! 839) in two columns: `.md-main` holds the player's rune board with the
//! skill panel and the gold curve below it, `.md-side` the real teams or Arena
//! subteams with a loadout mini per player. A champion icon expands the compact
//! rune strip of that player (one at a time), and a name opens that player's
//! profile. Any field may be missing, so everything renders defensively.

use std::collections::BTreeSet;
use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::profile::ProfileAccount;
use companion_core::profile_history::data::{HistoryRow, MatchDetail};
use companion_core::profile_history::detail::{
    detail_context, find_self, panel_participant, participants_of, teams, LoadoutPart, PlayerName,
    PlayerView, TeamView, TeamsEnv,
};
use companion_core::profile_history::runes::{
    detail_strip, rune_board, Board, BoardLine, BoardOption, StripItem,
};
use dioxus::prelude::*;
use serde_json::Value;

use super::gold_curve::GoldPanel;
use super::review::ReviewPanel;
use super::row::{detail_panel_id, IconImg};
use super::state::PanelLoad;
use super::timeline::SkillPanel;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::profile::search::ProviderDiagnostic;
use crate::profile::{spawn_open_foreign, use_snapshot_assets};
use crate::state::AppState;
use crate::state_card::StateCard;

/// `.match-detail`: loading, the failure notes, or the two columns.
#[component]
pub(crate) fn MatchDetailPanel(row: HistoryRow, game_id: i64, hidden: bool, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    if hidden {
        let id = detail_panel_id(game_id);
        return rsx! { div { id: "{id}", class: "match-detail", hidden: true } };
    }
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let load = app
        .profile
        .history
        .read()
        .panels
        .get(&game_id)
        .map(|slot| slot.load.clone());
    let id = detail_panel_id(game_id);
    let Some(load) = load else {
        // The panel of a closed list: nothing to show.
        return rsx! {};
    };
    let inner = match load {
        PanelLoad::Loading => rsx! {
            div { class: "match-detail-note", {t("profile.detail.loading")} }
        },
        PanelLoad::Unavailable => rsx! {
            div { class: "match-detail-note", {t("profile.detail.notAvailable")} }
        },
        PanelLoad::Failed(error) => rsx! {
            StateCard {
                kind: "error".to_owned(),
                title_key: "profile.detail.failed".to_owned(),
                body_key: Some("profile.detail.notAvailable".to_owned()),
                lang,
            }
            ProviderDiagnostic { error, lang }
        },
        PanelLoad::Ready(detail) if participants_of(&detail).is_empty() => rsx! {
            div { class: "match-detail-note", {t("profile.match.noDetail")} }
        },
        PanelLoad::Ready(detail) => {
            return rsx! { DetailBody { id, row, detail, game_id, hidden, lang } };
        }
    };
    rsx! {
        div { id: "{id}", class: "match-detail", hidden,
            {inner}
        }
    }
}

/// The two columns of a detail with participants.
#[component]
fn DetailBody(
    id: String,
    row: HistoryRow,
    detail: Rc<MatchDetail>,
    game_id: i64,
    hidden: bool,
    lang: Lang,
) -> Element {
    let app = use_context::<AppState>();
    let assets = use_snapshot_assets();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    // The displayed account is not necessarily the logged-in account. A memo:
    // the panel follows an account change, not every write to the tab state.
    let account = use_memo(move || {
        app.profile
            .state
            .read()
            .displayed
            .as_ref()
            .map(|displayed| ProfileAccount {
                puuid: displayed.data.puuid.clone(),
                game_name: displayed.data.game_name.clone(),
                tag_line: displayed.data.tag_line.clone(),
            })
    });
    let participants = participants_of(&detail);
    let me = find_self(participants, &row, account.read().as_ref());
    let context = detail_context(&row, &detail);
    let me_part = me.map(|index| &participants[index]);
    let board = context
        .runes_applicable
        .then(|| rune_board(me_part.and_then(|me| me.runes.value()), &assets, &t));
    let env = TeamsEnv {
        game_id: row.game_id.get(),
        context: &context,
        assets: &assets,
        lang: lang.code(),
    };
    let team_views = teams(participants, me, &env, &t);
    let panels = panel_participant(row.game_id.get(), me_part)
        .map(|participant_id| (participant_id, me_part.and_then(|me| me.champion_id.get())));
    let class = if context.runes_applicable {
        "match-detail"
    } else {
        "match-detail no-runes"
    };
    // What a strip is built from; the strip itself is built when its player is
    // first expanded, from the catalog of that moment. Shared by reference:
    // every player row carries the same source, and only the one strip that
    // opens reads a single entry of it.
    let strips = Rc::new(StripSource {
        applicable: context.runes_applicable,
        runes: participants
            .iter()
            .map(|part| part.runes.value().cloned())
            .collect(),
    });
    rsx! {
        div { id: "{id}", class: "{class}", hidden,
            div { class: "md-main",
                if let Some(board) = board {
                    match board {
                        Some(board) => rsx! { BoardView { board } },
                        None => rsx! {
                            StateCard {
                                kind: "nodata".to_owned(),
                                title_key: "profile.match.runes".to_owned(),
                                body_key: Some("profile.match.runesMissing".to_owned()),
                                lang,
                            }
                        },
                    }
                }
                if me_part.is_some() && row.game_id.get() == Some(game_id) {
                    ReviewPanel { key: "{game_id}", row: row.clone(), detail: detail.clone(), me, game_id, lang }
                }
                if let Some((participant_id, champion_id)) = panels {
                    SkillPanel { game_id, participant_id, champion_id, lang }
                    GoldPanel { game_id, participant_id, lang }
                }
            }
            Teams { teams: team_views, strips, game_id, lang }
        }
    }
}

/// The image class of a board option: its own class, lit when chosen.
fn lit_class(option: &BoardOption) -> String {
    if option.on {
        format!("{} on", option.class)
    } else {
        option.class.to_owned()
    }
}

/// One option of the rune board: its icon, lit when the player chose it, with
/// a check mark; a shard without an icon shows its label as text.
#[component]
fn OptionView(option: BoardOption) -> Element {
    let choice = if option.on {
        "md-rune-option is-selected"
    } else {
        "md-rune-option"
    };
    let class = lit_class(&option);
    rsx! {
        span { class: "{choice}",
            if option.dot {
                span { class: "shard-dot", "{option.icon.title}" }
            } else {
                IconImg { class, icon: option.icon.clone() }
            }
            if option.on {
                span { class: "rune-selected-mark", "aria-hidden": "true", "\u{2713}" }
            }
        }
    }
}

/// One tree of the selector row: a bare image, lit for the tree of the player.
#[component]
fn TreeImage(option: BoardOption) -> Element {
    let class = lit_class(&option);
    rsx! { IconImg { class, icon: option.icon.clone() } }
}

/// `.md-rune-board`: with the rune trees of the catalog every option of every
/// slot, the chosen ones lit, under two tree selectors; without them the runes
/// the player chose. Both end with the three rows of stat shards.
#[component]
fn BoardView(board: Board) -> Element {
    rsx! {
        div { class: "md-rune-board", role: "img", "aria-label": "{board.aria}",
            for (column_index, column) in board.columns.into_iter().enumerate() {
                div { key: "{column_index}", class: "md-rune-col",
                    for (line_index, line) in column.into_iter().enumerate() {
                        match line {
                            BoardLine::Row { keystone_row, options } => rsx! {
                                div {
                                    key: "{line_index}",
                                    class: if keystone_row { "md-rune-rowline keys" } else { "md-rune-rowline wells" },
                                    for (index, option) in options.into_iter().enumerate() {
                                        OptionView { key: "{index}", option }
                                    }
                                }
                            },
                            BoardLine::Trees(options) => rsx! {
                                div { key: "{line_index}", class: "md-rune-rowline trees",
                                    for (index, option) in options.into_iter().enumerate() {
                                        TreeImage { key: "{index}", option }
                                    }
                                }
                            },
                            BoardLine::Shards(rows) => rsx! {
                                div { key: "{line_index}", class: "md-rune-shards",
                                    for (row_index, options) in rows.into_iter().enumerate() {
                                        div { key: "{row_index}", class: "md-rune-rowline",
                                            for (index, option) in options.into_iter().enumerate() {
                                                OptionView { key: "{index}", option }
                                            }
                                        }
                                    }
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}

/// The loadout mini of a player.
#[component]
fn Loadout(parts: Vec<LoadoutPart>, aria: String) -> Element {
    rsx! {
        span { class: "md-player-loadout", "aria-label": "{aria}",
            for (index, part) in parts.into_iter().enumerate() {
                match part {
                    LoadoutPart::Keystone(icon) => rsx! { IconImg { key: "{index}", class: "lo-key".to_owned(), icon } },
                    LoadoutPart::Rune(icon) => rsx! {
                        FallbackImg {
                            key: "{index}",
                            class: "lo-rune".to_owned(),
                            title: icon.title,
                            alt: Some(String::new()),
                            primary: icon.url,
                        }
                    },
                    LoadoutPart::Spell(icon) => rsx! { IconImg { key: "{index}", class: "lo-spell".to_owned(), icon } },
                    LoadoutPart::Item(icon) => rsx! { IconImg { key: "{index}", class: "lo-item".to_owned(), icon } },
                    LoadoutPart::Separator => rsx! { span { key: "{index}", class: "lo-sep", "aria-hidden": "true" } },
                }
            }
        }
    }
}

/// What the compact rune strips of a detail are made of: the participants'
/// runes and whether the mode has runes at all.
#[derive(Clone, Debug, PartialEq)]
struct StripSource {
    applicable: bool,
    runes: Vec<Option<Value>>,
}

/// The compact rune strip of an expanded player. `mdPlayerDetailStrip` runs
/// when the player is first expanded and reads the catalog then: the component
/// only exists from that expansion on, and takes its snapshot when it is built.
#[component]
fn Strip(source: Rc<StripSource>, player: usize, id: String, hidden: bool, lang: Lang) -> Element {
    let assets = use_snapshot_assets();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let items = detail_strip(
        source.applicable,
        source.runes.get(player).and_then(Option::as_ref),
        &assets,
        &t,
    );
    rsx! {
        div { id: "{id}", class: "md-player-detail", hidden,
            for (index, item) in items.into_iter().enumerate() {
                match item {
                    StripItem::Keystone(icon) => rsx! { IconImg { key: "{index}", class: "pd-key".to_owned(), icon } },
                    StripItem::Rune(icon) => rsx! { IconImg { key: "{index}", class: "pd-rune".to_owned(), icon } },
                    StripItem::Shard(icon) => rsx! { IconImg { key: "{index}", class: "pd-shard".to_owned(), icon } },
                    StripItem::Separator => rsx! { span { key: "{index}", class: "pd-sep", "aria-hidden": "true" } },
                    StripItem::Missing(key) => rsx! { span { key: "{index}", class: "pd-missing", {t(key)} } },
                }
            }
        }
    }
}

/// One player row with its strip.
#[component]
fn PlayerRow(
    player: PlayerView,
    strips: Rc<StripSource>,
    game_id: i64,
    open: bool,
    built: bool,
    on_toggle: EventHandler<usize>,
    lang: Lang,
) -> Element {
    let app = use_context::<AppState>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let controls = player
        .participant_id
        .map(|id| format!("md-player-detail-{game_id}-{id}"));
    let expand = t("profile.detail.expandParticipant");
    let open_profile = t("profile.detail.openProfile");
    let index = player.index;
    let row_class = if player.is_me {
        "md-player detail-part me"
    } else {
        "md-player detail-part"
    };
    rsx! {
        div { class: "md-player-wrap", role: "listitem",
            div { class: "{row_class}",
                if player.expandable {
                    button {
                        class: "md-player-icon-btn",
                        "type": "button",
                        "aria-expanded": if open { "true" } else { "false" },
                        title: "{expand}",
                        "aria-label": "{expand}: {player.display_name}",
                        "aria-controls": controls.clone(),
                        onclick: move |_| on_toggle.call(index),
                        IconImg { class: "md-champ".to_owned(), icon: player.champion.clone() }
                    }
                } else {
                    IconImg { class: "md-champ".to_owned(), icon: player.champion.clone() }
                }
                span { class: "md-player-copy",
                    match player.name.clone() {
                        PlayerName::You => rsx! { span { class: "md-player-name", {t("profile.match.you")} } },
                        PlayerName::Profile(puuid) => rsx! {
                            button {
                                class: "md-player-name-btn detail-part-link",
                                "type": "button",
                                title: "{open_profile}",
                                "aria-label": "{open_profile}: {player.display_name}",
                                onclick: {
                                    let app = app.clone();
                                    move |_| spawn_open_foreign(&app, puuid.clone())
                                },
                                "{player.display_name}"
                            }
                        },
                        PlayerName::Plain => rsx! { span { class: "md-player-name", "{player.display_name}" } },
                    }
                    span { class: "md-player-sub", "{player.champion_name}" }
                    if let Some(placement) = player.placement.clone() {
                        span { class: "md-player-placement", "{placement}" }
                    }
                }
                if let Some(parts) = player.loadout.clone() {
                    Loadout { parts, aria: t("profile.loadout.aria") }
                }
                span { class: "md-player-kda", "{player.kda}" }
                span { class: "md-player-dmg", title: t("profile.match.damage"), "{player.damage}" }
            }
            if built {
                if let Some(id) = controls {
                    Strip { source: strips, player: index, id, hidden: !open, lang }
                }
            }
        }
    }
}

/// `.md-side`: the teams of the match. Only one player per panel has the rune
/// strip open, and a strip once built stays in the page, hidden.
#[component]
fn Teams(teams: Vec<TeamView>, strips: Rc<StripSource>, game_id: i64, lang: Lang) -> Element {
    let mut open: Signal<Option<usize>> = use_signal(|| None);
    let mut built: Signal<BTreeSet<usize>> = use_signal(BTreeSet::new);
    let on_toggle = move |index: usize| {
        if open() == Some(index) {
            open.set(None);
            return;
        }
        open.set(Some(index));
        built.write().insert(index);
    };
    rsx! {
        div { class: "md-side",
            for (team_index, team) in teams.into_iter().enumerate() {
                div {
                    key: "{team_index}",
                    class: "md-team",
                    div { class: "md-team-head",
                        span { class: if team.mine { "md-team-name mine" } else { "md-team-name" }, "{team.label}" }
                        if let Some((state, label)) = team.result.clone() {
                            span { class: "md-team-result result {state.class()}", "{label}" }
                        }
                    }
                    div { role: "list",
                        for player in team.players.into_iter() {
                            PlayerRow {
                                key: "{player.index}",
                                strips: strips.clone(),
                                open: open() == Some(player.index),
                                built: built.read().contains(&player.index),
                                player,
                                game_id,
                                on_toggle,
                                lang,
                            }
                        }
                    }
                }
            }
        }
    }
}
