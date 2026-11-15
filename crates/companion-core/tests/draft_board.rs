//! Golden test for the `draft_board` module: every case of
//! `tests/golden/draft_board.json` (recorded from the running ui/main.js in
//! jsdom, see `tools/oracle/cases/draft_board.mjs`) is replayed step by step
//! through the session, and after each step the board and the topbar must be
//! the DOM the old page held — line for line in the oracle's canonical form —
//! and the commands, storage writes, log lines, tab switches and selections
//! of the step must be the ones the old page made.

#[allow(dead_code)]
mod common;

use common::{load_golden, GoldenCase};
use companion_core::draft_board::banner::{BannerView, MatchupChip, MatchupView};
use companion_core::draft_board::script::{oracle_assets, run, ScriptStep};
use companion_core::draft_board::view::{
    AdvisorView, BoardView, ImgView, LaneSide, Square, Tagged, TeamCell, WrCell,
};
use companion_core::i18n::{t, Lang};
use serde_json::Value;

// ---- canonical lines ----------------------------------------------------------------------

/// A DOM node in the oracle's canonical form: attributes in name order, a
/// boolean attribute without a value, the children of a hidden element (other
/// than the root) left out, whitespace-only text dropped.
enum Node {
    El(&'static str, Vec<(&'static str, Option<String>)>, Vec<Node>),
    Text(String),
}

fn el(name: &'static str, attrs: Vec<(&'static str, Option<String>)>, children: Vec<Node>) -> Node {
    Node::El(name, attrs, children)
}

fn text(value: impl Into<String>) -> Node {
    Node::Text(value.into())
}

fn a(name: &'static str, value: impl Into<String>) -> (&'static str, Option<String>) {
    (name, Some(value.into()))
}

fn flag(name: &'static str) -> (&'static str, Option<String>) {
    (name, None)
}

fn hidden_if(hidden: bool) -> Vec<(&'static str, Option<String>)> {
    if hidden {
        vec![flag("hidden")]
    } else {
        Vec::new()
    }
}

fn with(
    mut attrs: Vec<(&'static str, Option<String>)>,
    more: Vec<(&'static str, Option<String>)>,
) -> Vec<(&'static str, Option<String>)> {
    attrs.extend(more);
    attrs
}

fn lines(node: &Node, depth: usize, root: bool, out: &mut Vec<String>) {
    let pad = "  ".repeat(depth);
    match node {
        Node::Text(value) => {
            if !value.trim().is_empty() {
                out.push(format!("{pad}{}", serde_json::to_string(value).unwrap()));
            }
        }
        Node::El(name, attrs, children) => {
            let mut sorted: Vec<&(&'static str, Option<String>)> = attrs.iter().collect();
            sorted.sort_by(|x, y| x.0.cmp(y.0));
            let rendered: String = sorted
                .iter()
                .map(|(key, value)| match value {
                    None => format!(" {key}"),
                    Some(value) => format!(" {key}={}", serde_json::to_string(value).unwrap()),
                })
                .collect();
            out.push(format!("{pad}<{name}{rendered}>"));
            let hidden = attrs.iter().any(|(key, _)| *key == "hidden");
            if hidden && !root {
                return;
            }
            // Adjacent text nodes are one text node.
            let mut pending: Option<String> = None;
            for child in children {
                match child {
                    Node::Text(value) => pending.get_or_insert_with(String::new).push_str(value),
                    other => {
                        if let Some(value) = pending.take() {
                            lines(&Node::Text(value), depth + 1, false, out);
                        }
                        lines(other, depth + 1, false, out);
                    }
                }
            }
            if let Some(value) = pending.take() {
                lines(&Node::Text(value), depth + 1, false, out);
            }
        }
    }
}

// ---- the board as the old markup builds it --------------------------------------------------

fn img(view: &ImgView) -> Node {
    let mut attrs = vec![a("alt", view.title.clone())];
    if let Some(class) = &view.class {
        attrs.push(a("class", class.clone()));
    }
    if !view.title.is_empty() {
        attrs.push(a("title", view.title.clone()));
    }
    match &view.src {
        Some(src) => attrs.push(a("src", src.clone())),
        None => attrs.push(flag("hidden")),
    }
    el("img", attrs, Vec::new())
}

fn tagged(name: &'static str, value: &Tagged) -> Node {
    el(
        name,
        vec![a("class", value.class.clone())],
        vec![text(value.text.clone())],
    )
}

fn square(view: &Square) -> Node {
    let mut attrs = vec![a("class", view.class.clone())];
    if let Some(title) = &view.title {
        attrs.push(a("title", title.clone()));
    }
    if let Some(label) = &view.aria_label {
        attrs.push(a("aria-label", label.clone()));
    }
    let mut children = Vec::new();
    if let Some(value) = &view.text {
        children.push(text(value.clone()));
    }
    if let Some(image) = &view.img {
        children.push(img(image));
    }
    if let Some(state) = &view.state {
        children.push(tagged("span", state));
    }
    el("div", attrs, children)
}

fn team_cell(cell: &TeamCell) -> Node {
    let mut line = Vec::new();
    if let Some(role) = &cell.role {
        line.push(el(
            "span",
            vec![a("class", "draft-lane-role")],
            vec![text(role.clone())],
        ));
    }
    line.push(tagged("span", &cell.name));
    let mut children = vec![
        square(&cell.square),
        el("div", vec![a("class", cell.name_class.clone())], line),
    ];
    if let Some(summoner) = &cell.summoner {
        children.push(el(
            "div",
            vec![
                a("class", "draft-team-summoner"),
                a("title", summoner.clone()),
            ],
            vec![text(summoner.clone())],
        ));
    }
    el("div", vec![a("class", cell.class.clone())], children)
}

fn card_head(key: &'static str, lang: Lang) -> Node {
    el(
        "div",
        vec![a("class", "draft-card-head")],
        vec![
            el(
                "span",
                vec![
                    a("aria-hidden", "true"),
                    a("class", "draft-card-head-prompt"),
                ],
                vec![text(">")],
            ),
            el(
                "span",
                vec![a("class", "rec-sub"), a("data-i18n", key)],
                vec![text(t(key, lang))],
            ),
        ],
    )
}

fn block_head(title: &'static str, badge: &'static str, lang: Lang) -> Node {
    el(
        "div",
        vec![a("class", "draft-block-head")],
        vec![
            el(
                "span",
                vec![a("class", "rec-sub"), a("data-i18n", title)],
                vec![text(t(title, lang))],
            ),
            el(
                "span",
                vec![a("class", "draft-badge"), a("data-i18n", badge)],
                vec![text(t(badge, lang))],
            ),
        ],
    )
}

fn wr_cell(cell: &WrCell) -> Node {
    let mut children = vec![el(
        "strong",
        vec![a("class", "draft-wr-pct")],
        vec![text(cell.pct.clone())],
    )];
    if let Some(games) = &cell.games {
        children.push(el(
            "span",
            vec![a("class", "draft-wr-games")],
            vec![text(games.clone())],
        ));
    }
    el("span", vec![a("class", cell.class.clone())], children)
}

fn lane_side(side: &LaneSide) -> Node {
    let mut copy = vec![el(
        "strong",
        vec![a("class", "draft-lane-name")],
        vec![text(side.name.clone())],
    )];
    if let Some(role) = &side.role {
        copy.push(el(
            "span",
            vec![a("class", "draft-lane-role")],
            vec![text(role.clone())],
        ));
    }
    let mut children = vec![
        img(&side.icon),
        el("div", vec![a("class", "draft-lane-copy")], copy),
    ];
    if let Some(wr) = &side.wr {
        children.push(wr_cell(wr));
    }
    if let Some(verdict) = &side.verdict {
        let mut parts = vec![el(
            "span",
            vec![
                a("class", verdict.chip.class.clone()),
                a("title", verdict.chip_title.clone()),
            ],
            vec![text(verdict.chip.text.clone())],
        )];
        parts.extend(verdict.phases.iter().map(|phase| tagged("span", phase)));
        children.push(el("span", vec![a("class", "draft-verdict")], parts));
    }
    let class = if side.opponent {
        "draft-lane-side opp"
    } else {
        "draft-lane-side"
    };
    el("div", vec![a("class", class)], children)
}

fn board(view: &BoardView, lang: Lang) -> Vec<String> {
    let l = &view.labels;
    let timer = match &view.timer {
        Some(timer) => el(
            "span",
            vec![a("class", "draft-timer"), a("id", "draft-timer")],
            vec![
                el(
                    "span",
                    vec![a("class", "draft-timer-phase")],
                    vec![text(timer.phase.clone())],
                ),
                el(
                    "span",
                    vec![a(
                        "class",
                        if timer.low {
                            "draft-timer-clock low"
                        } else {
                            "draft-timer-clock"
                        },
                    )],
                    vec![text(timer.clock.clone())],
                ),
            ],
        ),
        None => el(
            "span",
            vec![
                a("class", "draft-timer"),
                flag("hidden"),
                a("id", "draft-timer"),
            ],
            Vec::new(),
        ),
    };
    let unknown = el(
        "span",
        with(
            vec![a("class", "draft-unknown"), a("id", "draft-unknown")],
            hidden_if(view.unknown.is_none()),
        ),
        view.unknown
            .iter()
            .map(|value| text(value.clone()))
            .collect(),
    );
    let title_row = el(
        "div",
        vec![a("class", "live-card-title-row")],
        vec![
            el(
                "h2",
                Vec::new(),
                vec![
                    el(
                        "span",
                        vec![a("data-i18n", "draft.board")],
                        vec![text(l.board.clone())],
                    ),
                    text(" "),
                    el(
                        "span",
                        vec![a("class", "tag"), a("id", "draft-board-tag")],
                        vec![text(view.tag.clone())],
                    ),
                ],
            ),
            timer,
            unknown,
        ],
    );
    let waiting = el(
        "div",
        with(
            vec![a("id", "draft-waiting")],
            hidden_if(view.waiting.is_none()),
        ),
        view.waiting
            .iter()
            .map(|value| text(value.clone()))
            .collect(),
    );
    let pick = match &view.pick {
        Some(pick) => {
            let wr = match &pick.wr {
                Some(wr) => el(
                    "div",
                    vec![a("class", "draft-pick-wr"), a("id", "draft-pick-wr")],
                    vec![
                        el(
                            "span",
                            vec![
                                a("class", "draft-pick-wr-label"),
                                a("data-i18n", "draft.wrVs"),
                            ],
                            vec![text(l.wr_vs.clone())],
                        ),
                        el(
                            "span",
                            vec![
                                a("class", wr.value_class.clone()),
                                a("id", "draft-pick-wr-value"),
                            ],
                            vec![text(wr.value.clone())],
                        ),
                        el(
                            "span",
                            vec![
                                a("class", "draft-pick-wr-sub"),
                                a("id", "draft-pick-wr-sub"),
                            ],
                            vec![text(wr.sub.clone())],
                        ),
                    ],
                ),
                None => el(
                    "div",
                    vec![
                        a("class", "draft-pick-wr"),
                        flag("hidden"),
                        a("id", "draft-pick-wr"),
                    ],
                    Vec::new(),
                ),
            };
            el(
                "div",
                vec![a("class", "draft-block"), a("id", "draft-pick-card")],
                vec![
                    card_head("draft.pick.title", lang),
                    el(
                        "div",
                        vec![a("class", "draft-pick-main")],
                        vec![
                            el(
                                "div",
                                vec![
                                    a("class", "draft-pick-square-row"),
                                    a("id", "draft-pick-square-row"),
                                ],
                                pick.squares.iter().map(square).collect(),
                            ),
                            el(
                                "p",
                                vec![a("class", "draft-pick-sub"), a("id", "draft-pick-sub")],
                                vec![text(pick.sub.clone())],
                            ),
                        ],
                    ),
                    wr,
                ],
            )
        }
        None => el(
            "div",
            vec![
                a("class", "draft-block"),
                flag("hidden"),
                a("id", "draft-pick-card"),
            ],
            Vec::new(),
        ),
    };
    let team = |id: &'static str,
                grid: &'static str,
                key: &'static str,
                cells: &Option<Vec<TeamCell>>| match cells {
        Some(cells) => el(
            "div",
            vec![a("class", "draft-block"), a("id", id)],
            vec![
                card_head(key, lang),
                el(
                    "div",
                    vec![a("class", "draft-team-grid"), a("id", grid)],
                    cells.iter().map(team_cell).collect(),
                ),
            ],
        ),
        None => el(
            "div",
            vec![a("class", "draft-block"), flag("hidden"), a("id", id)],
            Vec::new(),
        ),
    };
    let bans = match &view.bans {
        Some(bans) => {
            let row = |id: &'static str, key: &'static str, label: &str, squares: &[Square]| {
                let mut children = vec![el(
                    "span",
                    vec![a("class", "draft-bans-label"), a("data-i18n", key)],
                    vec![text(label.to_owned())],
                )];
                children.extend(squares.iter().map(square));
                el(
                    "div",
                    with(
                        vec![a("class", "draft-bans-row"), a("id", id)],
                        hidden_if(squares.is_empty()),
                    ),
                    children,
                )
            };
            el(
                "div",
                vec![a("class", "draft-block"), a("id", "draft-bans")],
                vec![
                    row(
                        "draft-bans-mine",
                        "draft.bans.mine",
                        &l.bans_mine,
                        &bans.mine,
                    ),
                    row(
                        "draft-bans-theirs",
                        "draft.bans.theirs",
                        &l.bans_theirs,
                        &bans.theirs,
                    ),
                ],
            )
        }
        None => el(
            "div",
            vec![
                a("class", "draft-block"),
                flag("hidden"),
                a("id", "draft-bans"),
            ],
            Vec::new(),
        ),
    };
    let spells = match &view.spells {
        Some(spells) => {
            let mut children = vec![el(
                "span",
                vec![a("class", "draft-spells-hint")],
                vec![text(spells.hint.clone())],
            )];
            children.extend(spells.icons.iter().map(img));
            el(
                "div",
                vec![a("class", "draft-block"), a("id", "draft-spells")],
                children,
            )
        }
        None => el(
            "div",
            vec![
                a("class", "draft-block"),
                flag("hidden"),
                a("id", "draft-spells"),
            ],
            Vec::new(),
        ),
    };
    let advisor = match &view.advisor {
        Some(advisor) => {
            let list = match advisor {
                AdvisorView::Loading => vec![el(
                    "div",
                    vec![
                        a("class", "state-card state-card--loading"),
                        a("role", "status"),
                    ],
                    vec![
                        el(
                            "span",
                            vec![
                                a("class", "state-card-label"),
                                a("data-i18n", "state.loading"),
                            ],
                            vec![text(l.loading_title.clone())],
                        ),
                        el(
                            "p",
                            vec![
                                a("class", "state-card-body"),
                                a("data-i18n", "advisor.loading"),
                            ],
                            vec![text(l.loading_body.clone())],
                        ),
                    ],
                )],
                AdvisorView::Rows(rows) => rows
                    .iter()
                    .map(|row| {
                        let mut children = vec![
                            img(&row.icon),
                            el(
                                "span",
                                vec![a("class", "pick-advisor-name")],
                                vec![text(row.name.clone())],
                            ),
                            el(
                                "span",
                                vec![a("class", "pick-advisor-bar")],
                                vec![el(
                                    "span",
                                    vec![
                                        a("class", "pick-advisor-fill"),
                                        a("style", format!("width: {};", row.fill)),
                                    ],
                                    Vec::new(),
                                )],
                            ),
                        ];
                        children.extend(row.stats.iter().map(|stat| tagged("span", stat)));
                        if let Some(chip) = &row.chip {
                            children.push(tagged("span", chip));
                        }
                        el(
                            "div",
                            vec![
                                a("class", "pick-advisor-row"),
                                a("role", "button"),
                                a("tabindex", "0"),
                            ],
                            children,
                        )
                    })
                    .collect(),
            };
            el(
                "div",
                vec![a("class", "draft-block"), a("id", "sec-pick-advisor")],
                vec![
                    block_head("advisor.title", "advisor.badge", lang),
                    el(
                        "p",
                        vec![a("class", "settings-hint"), a("data-i18n", "advisor.hint")],
                        vec![text(l.advisor_hint.clone())],
                    ),
                    el(
                        "div",
                        vec![
                            a("class", "pick-advisor-list"),
                            a("id", "pick-advisor-list"),
                        ],
                        list,
                    ),
                ],
            )
        }
        None => el(
            "div",
            vec![
                a("class", "draft-block"),
                flag("hidden"),
                a("id", "sec-pick-advisor"),
            ],
            Vec::new(),
        ),
    };
    let lane = match &view.lane {
        Some(lane) => {
            let mut children = vec![
                lane_side(&lane.me),
                el(
                    "span",
                    vec![a("class", "draft-lane-vs")],
                    vec![text(lane.vs.clone())],
                ),
            ];
            children.extend(lane.opponents.iter().map(lane_side));
            el(
                "div",
                vec![a("class", "draft-lane"), a("id", "draft-lane")],
                children,
            )
        }
        None => el(
            "div",
            vec![
                a("class", "draft-lane"),
                flag("hidden"),
                a("id", "draft-lane"),
            ],
            Vec::new(),
        ),
    };
    let enemies = match &view.enemies {
        Some(chips) => el(
            "div",
            vec![a("class", "draft-block"), a("id", "draft-enemies-wrap")],
            vec![
                el(
                    "span",
                    vec![a("class", "rec-sub"), a("data-i18n", "rec.enemies")],
                    vec![text(l.enemies.clone())],
                ),
                el(
                    "div",
                    vec![a("class", "draft-enemies"), a("id", "draft-enemies")],
                    chips
                        .iter()
                        .map(|chip| {
                            let mut children = vec![
                                img(&chip.icon),
                                el(
                                    "span",
                                    vec![a("class", "draft-enemy-name")],
                                    vec![text(chip.name.clone())],
                                ),
                            ];
                            if let Some(wr) = &chip.wr {
                                children.push(wr_cell(wr));
                            }
                            el("div", vec![a("class", chip.class.clone())], children)
                        })
                        .collect(),
                ),
            ],
        ),
        None => el(
            "div",
            vec![
                a("class", "draft-block"),
                flag("hidden"),
                a("id", "draft-enemies-wrap"),
            ],
            Vec::new(),
        ),
    };
    let comp = match &view.comp {
        Some(comp) => {
            let prediction = match &comp.prediction {
                Some(prediction) => el(
                    "div",
                    vec![a("class", "draft-pred"), a("id", "draft-prediction")],
                    vec![
                        el(
                            "div",
                            vec![
                                a("class", "draft-pred-row"),
                                a("id", "draft-prediction-row"),
                            ],
                            prediction
                                .chips
                                .iter()
                                .map(|chip| tagged("span", chip))
                                .collect(),
                        ),
                        el(
                            "div",
                            vec![
                                a("class", "draft-pred-tip"),
                                a("id", "draft-prediction-tip"),
                            ],
                            vec![text(prediction.tip.clone())],
                        ),
                    ],
                ),
                None => el(
                    "div",
                    vec![
                        a("class", "draft-pred"),
                        flag("hidden"),
                        a("id", "draft-prediction"),
                    ],
                    Vec::new(),
                ),
            };
            let traits = match &comp.traits {
                Some(cells) => el(
                    "div",
                    vec![a("class", "draft-trait-compare"), a("id", "draft-traits")],
                    cells
                        .iter()
                        .map(|cell| {
                            el(
                                "div",
                                vec![
                                    a("class", "draft-trait-cell"),
                                    a("title", cell.title.clone()),
                                ],
                                vec![
                                    tagged("span", &cell.ally),
                                    el(
                                        "span",
                                        vec![a("class", "draft-trait-name")],
                                        vec![text(cell.name.clone())],
                                    ),
                                    tagged("span", &cell.enemy),
                                ],
                            )
                        })
                        .collect(),
                ),
                None => el(
                    "div",
                    vec![
                        a("class", "draft-trait-compare"),
                        flag("hidden"),
                        a("id", "draft-traits"),
                    ],
                    Vec::new(),
                ),
            };
            el(
                "div",
                vec![a("class", "draft-block"), a("id", "draft-comp")],
                vec![
                    block_head("draft.teamTraits", "draft.heuristic", lang),
                    el(
                        "div",
                        vec![
                            a("class", "comp-warning-list"),
                            a("id", "draft-comp-warnings"),
                        ],
                        comp.warnings
                            .iter()
                            .map(|w| {
                                el(
                                    "div",
                                    vec![a("class", "comp-warning")],
                                    vec![text(w.clone())],
                                )
                            })
                            .collect(),
                    ),
                    prediction,
                    traits,
                ],
            )
        }
        None => el(
            "div",
            vec![
                a("class", "draft-block"),
                flag("hidden"),
                a("id", "draft-comp"),
            ],
            Vec::new(),
        ),
    };
    let trinket = match &view.trinket {
        Some(trinket) => el(
            "div",
            vec![a("class", "draft-block"), a("id", "draft-trinket")],
            vec![
                el(
                    "span",
                    vec![a("class", "rec-sub"), a("data-i18n", "draft.trinket.title")],
                    vec![text(l.trinket_title.clone())],
                ),
                el(
                    "div",
                    with(
                        vec![
                            a("class", "draft-trinket-advice"),
                            a("id", "draft-trinket-advice"),
                        ],
                        hidden_if(trinket.advice.is_none()),
                    ),
                    trinket
                        .advice
                        .iter()
                        .flat_map(|(name, reason)| {
                            [
                                el(
                                    "span",
                                    vec![a("class", "draft-trinket-name")],
                                    vec![text(name.clone())],
                                ),
                                el(
                                    "span",
                                    vec![a("class", "draft-trinket-reason")],
                                    vec![text(reason.clone())],
                                ),
                            ]
                        })
                        .collect(),
                ),
                el(
                    "ul",
                    with(
                        vec![a("class", "draft-ward-tips"), a("id", "draft-ward-tips")],
                        hidden_if(trinket.tips.is_empty()),
                    ),
                    trinket
                        .tips
                        .iter()
                        .map(|tip| {
                            el(
                                "li",
                                vec![a("class", "draft-ward-tip")],
                                vec![text(tip.clone())],
                            )
                        })
                        .collect(),
                ),
            ],
        ),
        None => el(
            "div",
            vec![
                a("class", "draft-block"),
                flag("hidden"),
                a("id", "draft-trinket"),
            ],
            Vec::new(),
        ),
    };
    let plan = match &view.plan {
        Some(cells) => el(
            "div",
            vec![a("class", "draft-block"), a("id", "draft-level-plan")],
            vec![
                block_head("draft.plan.title", "draft.plan.heuristic", lang),
                el(
                    "div",
                    vec![
                        a("class", "draft-plan-row"),
                        a("id", "draft-level-plan-row"),
                    ],
                    cells
                        .iter()
                        .map(|cell| {
                            el(
                                "div",
                                vec![
                                    a("class", cell.class.clone()),
                                    a("title", cell.title.clone()),
                                ],
                                vec![el(
                                    "span",
                                    vec![a("class", "draft-plan-lvl")],
                                    vec![text(cell.level.to_string())],
                                )],
                            )
                        })
                        .collect(),
                ),
            ],
        ),
        None => el(
            "div",
            vec![
                a("class", "draft-block"),
                flag("hidden"),
                a("id", "draft-level-plan"),
            ],
            Vec::new(),
        ),
    };
    let columns = el(
        "div",
        vec![a("class", "draft-columns")],
        vec![
            comp,
            el(
                "div",
                with(
                    vec![a("class", "draft-column"), a("id", "draft-lane-plan-col")],
                    hidden_if(!view.lane_plan_column),
                ),
                vec![trinket, plan],
            ),
        ],
    );
    let scout = match &view.scout {
        Some(rows) => el(
            "div",
            vec![a("class", "draft-block"), a("id", "sec-lobby-scout")],
            vec![
                block_head("scout.title", "scout.live", lang),
                el(
                    "div",
                    vec![a("class", "scout-list"), a("id", "lobby-scout-list")],
                    rows.iter()
                        .map(|row| {
                            let mut children = vec![
                                img(&row.icon),
                                el(
                                    "strong",
                                    vec![a("class", "scout-name")],
                                    vec![text(row.name.clone())],
                                ),
                                el(
                                    "span",
                                    vec![a(
                                        "class",
                                        if row.muted {
                                            "scout-stat muted"
                                        } else {
                                            "scout-stat"
                                        },
                                    )],
                                    vec![text(row.stat.clone())],
                                ),
                            ];
                            if let Some(mastery) = &row.mastery {
                                children.push(el(
                                    "span",
                                    vec![a("class", "scout-mastery")],
                                    vec![text(mastery.clone())],
                                ));
                            }
                            el("div", vec![a("class", "scout-row")], children)
                        })
                        .collect(),
                ),
            ],
        ),
        None => el(
            "div",
            vec![
                a("class", "draft-block"),
                flag("hidden"),
                a("id", "sec-lobby-scout"),
            ],
            Vec::new(),
        ),
    };
    let root = el(
        "section",
        with(
            vec![
                a("class", "card full-width draft-board"),
                a("id", "live-draft"),
            ],
            hidden_if(!view.visible),
        ),
        vec![
            title_row,
            waiting,
            pick,
            team(
                "draft-their-team",
                "draft-their-team-grid",
                "draft.enemy",
                &view.their_team,
            ),
            team(
                "draft-my-team",
                "draft-my-team-grid",
                "draft.ally",
                &view.my_team,
            ),
            bans,
            spells,
            advisor,
            lane,
            enemies,
            columns,
            scout,
        ],
    );
    let mut out = Vec::new();
    lines(&root, 0, true, &mut out);
    out
}

fn chip(chip: &MatchupChip) -> Node {
    let mut copy = vec![el(
        "span",
        vec![a("class", "mu-name")],
        vec![text(chip.name.clone())],
    )];
    if let Some(role) = &chip.role {
        copy.push(el(
            "span",
            vec![a("class", "mu-role")],
            vec![text(role.clone())],
        ));
    }
    if let Some(wr) = &chip.wr {
        copy.push(el(
            "span",
            vec![
                a("class", wr.class.clone()),
                a("title", chip.wr_title.clone()),
            ],
            vec![text(wr.text.clone())],
        ));
    }
    el(
        "div",
        vec![a("class", "mu-chip")],
        vec![
            img(&chip.icon),
            el("div", vec![a("class", "mu-chip-text")], copy),
        ],
    )
}

fn matchup(view: &MatchupView) -> Vec<Node> {
    let mut own = vec![chip(&view.own)];
    if let Some(partner) = &view.partner {
        own.push(el("span", vec![a("class", "mu-plus")], vec![text("+")]));
        own.push(chip(partner));
    }
    vec![
        el("div", vec![a("class", "mu-side")], own),
        el(
            "span",
            vec![a("class", "mu-vs")],
            vec![text(view.vs.clone())],
        ),
        el(
            "div",
            vec![a("class", "mu-side")],
            view.opponents.iter().map(chip).collect(),
        ),
    ]
}

fn banner(view: &BannerView) -> Vec<String> {
    let nodes = [
        el(
            "strong",
            vec![a("id", "champ")],
            vec![text(view.champ.clone())],
        ),
        el(
            "span",
            with(
                vec![a("class", "champ-vs"), a("id", "champ-vs")],
                hidden_if(view.vs.is_none()),
            ),
            view.vs.iter().map(|value| text(value.clone())).collect(),
        ),
        el(
            "span",
            with(
                vec![a("class", "topbar-matchup"), a("id", "banner-matchup")],
                hidden_if(view.matchup.is_none()),
            ),
            view.matchup.as_ref().map(matchup).unwrap_or_default(),
        ),
        el(
            "span",
            with(
                vec![a("class", "banner-sub"), a("id", "phase")],
                hidden_if(view.phase.is_empty()),
            ),
            vec![text(view.phase.clone())],
        ),
    ];
    let mut out = Vec::new();
    for node in &nodes {
        lines(node, 0, true, &mut out);
    }
    out
}

// ---- comparison ----------------------------------------------------------------------------

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("an array")
        .iter()
        .map(|line| line.as_str().expect("a string").to_owned())
        .collect()
}

fn compare_lines(case: &str, step: &str, what: &str, actual: &[String], expected: &[String]) {
    if let Some(index) = actual
        .iter()
        .zip(expected)
        .position(|(got, want)| got != want)
    {
        let from = index.saturating_sub(4);
        panic!(
            "{case} {step} {what}: line {index} differs\n  actual:   {}\n  expected: {}\n  before:   {:#?}",
            actual[index],
            expected[index],
            &expected[from..index]
        );
    }
    assert_eq!(
        actual.len(),
        expected.len(),
        "{case} {step} {what}: number of lines\n  actual:   {actual:#?}\n  expected: {expected:#?}"
    );
}

fn check_step(case: &GoldenCase, recorded: &Value, step: &ScriptStep) {
    let label = recorded["step"].as_str().expect("a step label");
    let id = case.id.as_str();
    compare_lines(
        id,
        label,
        "board",
        &board(&step.board, step.lang),
        &strings(&recorded["board"]),
    );
    compare_lines(
        id,
        label,
        "banner",
        &banner(&step.banner),
        &strings(&recorded["banner"]),
    );
    // `activeMatchContext` after the step: the match the window shares, with
    // the asset version it really has.
    assert_eq!(
        step.session
            .effective_context()
            .map_or(Value::Null, |context| context.to_json()),
        recorded["context"],
        "{id} {label}: match context"
    );
    let invokes: Vec<Value> = step
        .invokes
        .iter()
        .map(|(command, args)| serde_json::json!({ "command": command, "args": args }))
        .collect();
    assert_eq!(
        Value::from(invokes),
        recorded["invokes"],
        "{id} {label}: invokes"
    );
    let writes: Vec<Value> = step
        .writes
        .iter()
        .map(|(key, value)| serde_json::json!({ "key": key, "value": value }))
        .collect();
    assert_eq!(
        Value::from(writes),
        recorded["writes"],
        "{id} {label}: writes"
    );
    assert_eq!(
        Value::from(step.logs.clone()),
        recorded["logs"],
        "{id} {label}: logs"
    );
    assert_eq!(
        Value::from(step.switched.clone()),
        recorded["switched"],
        "{id} {label}: switched"
    );
    let selected: Vec<Value> = step
        .selected
        .iter()
        .map(|(champion, name)| serde_json::json!({ "id": champion, "name": name }))
        .collect();
    assert_eq!(
        Value::from(selected),
        recorded["selected"],
        "{id} {label}: selected"
    );
    assert_eq!(
        serde_json::json!({ "meta": step.waits.0, "items": step.waits.1 }),
        recorded["waits"],
        "{id} {label}: catalog waits"
    );
}

#[test]
fn the_draft_board_reproduces_the_js_golden() {
    let cases = load_golden("draft_board");
    assert!(cases.len() >= 45, "the golden holds every scenario");
    let assets = oracle_assets();
    for case in &cases {
        let spec = &case.args[0];
        let steps = run(spec, &assets);
        let recorded = case.result.as_array().expect("recorded steps");
        assert_eq!(steps.len(), recorded.len(), "{}: number of steps", case.id);
        for (step, record) in steps.iter().zip(recorded) {
            check_step(case, record, step);
        }
    }
}
