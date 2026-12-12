//! Local HUD examples for settings. Only the two sample frames change;
//! placement and explanations use normal HTML so translations can wrap.

/// What a text shape says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    Literal(&'static str),
    /// A dictionary key; the node also carries it as `data-i18n`.
    Key(&'static str),
}

/// One node of the SVG.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        class: &'static str,
    },
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        class: &'static str,
    },
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
        class: &'static str,
    },
    Path {
        d: &'static str,
        class: &'static str,
    },
    Text {
        x: f64,
        y: f64,
        class: &'static str,
        anchor: &'static str,
        content: Content,
    },
}

/// The twelve graphics: the eleven cards and the fullscreen info card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Items,
    Skills,
    ItemDiff,
    Timers,
    Inhibitors,
    Augments,
    Loadscreen,
    Jungler,
    Wards,
    AramHeal,
    JungleRoute,
    Fullscreen,
}

impl Kind {
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub const ALL: [Kind; 12] = [
        Kind::Items,
        Kind::Skills,
        Kind::ItemDiff,
        Kind::Timers,
        Kind::Inhibitors,
        Kind::Augments,
        Kind::Loadscreen,
        Kind::Jungler,
        Kind::Wards,
        Kind::AramHeal,
        Kind::JungleRoute,
        Kind::Fullscreen,
    ];

    /// The id of the card the graphic belongs to (`data-overlay-card`).
    // Replay/test support kept out of the shipped build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn id(self) -> &'static str {
        match self {
            Kind::Items => "items",
            Kind::Skills => "skills",
            Kind::ItemDiff => "itemdiff",
            Kind::Timers => "timers",
            Kind::Inhibitors => "inhibitors",
            Kind::Augments => "augments",
            Kind::Loadscreen => "loadscreen",
            Kind::Jungler => "jungler",
            Kind::Wards => "wards",
            Kind::AramHeal => "aram-heal",
            Kind::JungleRoute => "jungle-route",
            Kind::Fullscreen => "fullscreen",
        }
    }

    /// The suffix of the anchor label key (`settings.preview.anchor.<name>`).
    pub fn anchor(self) -> &'static str {
        match self {
            Kind::Items => "settings.preview.anchor.items",
            Kind::Skills => "settings.preview.anchor.skills",
            Kind::ItemDiff => "settings.preview.anchor.itemdiff",
            Kind::Timers => "settings.preview.anchor.timers",
            Kind::Inhibitors => "settings.preview.anchor.inhibitors",
            Kind::Augments => "settings.preview.anchor.augments",
            Kind::Loadscreen => "settings.preview.anchor.loadscreen",
            Kind::Jungler => "settings.preview.anchor.jungler",
            Kind::Wards => "settings.preview.anchor.wards",
            Kind::AramHeal => "settings.preview.anchor.aramHeal",
            Kind::JungleRoute => "settings.preview.anchor.jungleRoute",
            Kind::Fullscreen => "settings.preview.anchor.fullscreen",
        }
    }
}

/// The SVG of one card: always `viewBox="0 0 280 88"`, class
/// `overlay-card-illustration`, `aria-hidden="true"` and `focusable="false"`.
#[derive(Clone, Debug, PartialEq)]
pub struct Illustration {
    pub shapes: Vec<Shape>,
}

pub const VIEW_BOX: &str = "0 0 280 88";
pub const SVG_CLASS: &str = "overlay-card-illustration";

#[derive(Default)]
struct Builder {
    shapes: Vec<Shape>,
}

impl Builder {
    fn rect(&mut self, x: f64, y: f64, width: f64, height: f64, class: &'static str) {
        self.shapes.push(Shape::Rect {
            x,
            y,
            width,
            height,
            class,
        });
    }

    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, class: &'static str) {
        self.shapes.push(Shape::Line {
            x1,
            y1,
            x2,
            y2,
            class,
        });
    }

    fn circle(&mut self, cx: f64, cy: f64, r: f64, class: &'static str) {
        self.shapes.push(Shape::Circle { cx, cy, r, class });
    }

    fn path(&mut self, d: &'static str, class: &'static str) {
        self.shapes.push(Shape::Path { d, class });
    }

    /// A text with a literal value; `anchor` is the SVG `text-anchor`.
    fn label(
        &mut self,
        x: f64,
        y: f64,
        value: &'static str,
        class: &'static str,
        anchor: &'static str,
    ) {
        self.shapes.push(Shape::Text {
            x,
            y,
            class,
            anchor,
            content: Content::Literal(value),
        });
    }

    /// A text that shows a translation.
    fn keyed(
        &mut self,
        x: f64,
        y: f64,
        key: &'static str,
        anchor: &'static str,
        class: &'static str,
    ) {
        self.shapes.push(Shape::Text {
            x,
            y,
            class,
            anchor,
            content: Content::Key(key),
        });
    }

    fn note(&mut self, x: f64, y: f64, key: &'static str) {
        self.keyed(x, y, key, "start", "preview-muted");
    }

    fn map(&mut self) {
        self.rect(192., 4., 80., 80., "preview-surface");
        self.path("M199 77V11H265V77ZM199 77L265 11", "preview-stroke");
        self.path("M197 27L216 37L226 51L244 59L257 80", "preview-track");
        self.path("M204 72H214L204 62ZM260 16H250L260 26Z", "preview-light");
    }

    fn clock(&mut self, x: f64, y: f64, value: &'static str) {
        self.rect(x - 21., y - 10., 42., 20., "preview-selected");
        self.label(x, y + 4., value, "preview-text", "middle");
    }
}

/// The second frame is another example, never a live observation or a command.
pub fn illustration(kind: Kind, testing: bool) -> Illustration {
    let mut b = Builder::default();
    match kind {
        Kind::Items => {
            b.rect(17., 15., 54., 54., "preview-selected");
            b.path(
                "M30 43L46 59M35 48L55 26L61 25L60 32L40 53M36 53L27 62M25 60L29 64",
                "preview-icon",
            );
            b.keyed(86., 29., "settings.preview.sword", "start", "preview-text");
            b.label(
                260.,
                29.,
                if testing { "0 g" } else { "−450 g" },
                "preview-emphasis",
                "end",
            );
            b.rect(86., 39., 174., 7., "preview-track");
            b.rect(
                86.,
                39.,
                if testing { 174. } else { 114. },
                7.,
                "preview-accent",
            );
            b.label(
                86.,
                65.,
                if testing {
                    "1 300 / 1 300 g"
                } else {
                    "850 / 1 300 g"
                },
                "preview-muted",
                "start",
            );
            if testing {
                b.path("M244 60L249 65L259 54", "preview-icon");
            }
        }
        Kind::Skills => {
            for (i, key) in ["Q", "W", "E", "R"].into_iter().enumerate() {
                let x = 56. + i as f64 * 56.;
                let next = if testing { key == "R" } else { key == "E" };
                b.rect(
                    x - 22.,
                    22.,
                    44.,
                    42.,
                    if next {
                        "preview-selected"
                    } else {
                        "preview-surface"
                    },
                );
                b.label(
                    x,
                    48.,
                    key,
                    if next {
                        "preview-emphasis"
                    } else {
                        "preview-value"
                    },
                    "middle",
                );
                if next {
                    b.path(
                        if testing {
                            "M217 10H231L224 17Z"
                        } else {
                            "M161 10H175L168 17Z"
                        },
                        "preview-accent",
                    );
                    b.rect(x - 22., 63., 44., 3., "preview-accent");
                }
            }
        }
        Kind::ItemDiff => {
            b.keyed(61., 22., "overlay.itemdiff.ally", "middle", "preview-muted");
            b.keyed(
                219.,
                22.,
                "overlay.itemdiff.enemy",
                "middle",
                "preview-muted",
            );
            b.label(140., 22., "Δ", "preview-muted", "middle");
            b.line(10., 31., 270., 31., "preview-stroke");
            b.label(
                61.,
                54.,
                if testing { "9 700" } else { "12 400" },
                "preview-value",
                "middle",
            );
            b.label(
                140.,
                54.,
                if testing { "−400" } else { "+2 300" },
                "preview-emphasis",
                "middle",
            );
            b.label(219., 54., "10 100", "preview-value", "middle");
            let split = if testing { 137. } else { 153. };
            b.rect(12., 66., split - 14., 5., "preview-light");
            b.rect(split + 2., 66., 266. - split, 5., "preview-track");
        }
        Kind::Timers => {
            b.line(30., 12., 30., 75., "preview-stroke");
            for (y, key, time) in [
                (18., "minimap.baron", if testing { "2:55" } else { "3:10" }),
                (44., "minimap.dragon", if testing { "1:09" } else { "1:24" }),
                (
                    70.,
                    "settings.preview.enemy",
                    if testing { "0:03" } else { "0:18" },
                ),
            ] {
                b.circle(
                    30.,
                    y,
                    4.,
                    if y == 70. {
                        "preview-accent"
                    } else {
                        "preview-light"
                    },
                );
                b.note(46., y + 4., key);
                b.label(
                    248.,
                    y + 5.,
                    time,
                    if y == 70. {
                        "preview-emphasis"
                    } else {
                        "preview-value"
                    },
                    "end",
                );
            }
        }
        Kind::Inhibitors => {
            b.map();
            let (top, bot) = if testing {
                ("3:44", "0:00")
            } else {
                ("4:12", "0:28")
            };
            b.note(16., 21., "minimap.inhibitor");
            b.note(16., 45., "overlay.timer.lane.top");
            b.label(158., 45., top, "preview-text", "end");
            b.clock(246., 24., top);
            if !testing {
                b.note(16., 69., "overlay.timer.lane.bot");
                b.label(158., 69., bot, "preview-text", "end");
                b.clock(218., 64., bot);
            }
        }
        Kind::Augments => {
            let tiers = if testing {
                ["A", "B", "S"]
            } else {
                ["S", "S", "A"]
            };
            for (i, tier) in tiers.into_iter().enumerate() {
                let x = 56. + i as f64 * 84.;
                b.rect(
                    x - 32.,
                    7.,
                    64.,
                    73.,
                    if tier == "S" {
                        "preview-selected"
                    } else {
                        "preview-surface"
                    },
                );
                b.line(x - 20., 49., x + 20., 49., "preview-stroke");
                b.label(
                    x,
                    69.,
                    tier,
                    if tier == "S" {
                        "preview-emphasis"
                    } else {
                        "preview-value"
                    },
                    "middle",
                );
            }
            b.path("M58 16L45 31H55L53 42L67 26H57ZM140 16L152 21V30Q150 37 140 42Q130 37 128 30V21ZM224 16L228 25L238 29L228 33L224 42L220 33L210 29L220 25Z", "preview-icon");
        }
        Kind::Loadscreen => {
            for (i, (rank, rate, kda)) in [
                ("E2", "54%", "3.4"),
                ("D4", "51%", "2.7"),
                ("P1", "56%", "4.1"),
            ]
            .into_iter()
            .enumerate()
            {
                let x = 14. + 86. * i as f64;
                b.rect(x, 7., 79., 74., "preview-surface");
                b.rect(x, 7., 38., 74., "preview-selected");
                b.circle(x + 58., 34., 9., "preview-stroke");
                b.path(
                    [
                        "M57 63Q72 37 87 63Z",
                        "M143 63Q158 37 173 63Z",
                        "M229 63Q244 37 259 63Z",
                    ][i],
                    "preview-track",
                );
                for (y, value) in [(27., rank), (48., rate), (69., kda)] {
                    b.label(
                        x + 19.,
                        y,
                        if testing && i == 1 { "—" } else { value },
                        "preview-text",
                        "middle",
                    );
                }
            }
        }
        Kind::Jungler => {
            b.map();
            b.note(14., 27., "jungle.panel.title");
            b.circle(32., 54., 13., "preview-stroke");
            b.path("M32 46V54L39 58", "preview-icon");
            b.label(
                56.,
                60.,
                if testing { "24 s" } else { "8 s" },
                "preview-value",
                "start",
            );
            b.path(
                if testing {
                    "M198 32L233 16L259 32L260 54L235 74L201 62Z"
                } else {
                    "M211 30L228 24L240 34L232 50L215 46Z"
                },
                "preview-estimate",
            );
        }
        Kind::Wards => {
            b.path(
                "M14 43Q38 13 62 43Q38 73 14 43ZM38 19V12M20 24L15 17M56 24L61 17",
                "preview-icon",
            );
            b.circle(38., 43., 7., "preview-accent");
            for (i, (name, n)) in [
                ("Jinx", if testing { "3" } else { "2" }),
                ("Lux", ""),
                ("Vi", "—"),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 19. + i as f64 * 25.;
                b.label(87., y + 4., name, "preview-muted", "start");
                b.rect(212., y - 10., 34., 20., "preview-surface");
                if !n.is_empty() {
                    b.label(
                        229.,
                        y + 4.,
                        n,
                        if i == 0 {
                            "preview-emphasis"
                        } else {
                            "preview-muted"
                        },
                        "middle",
                    );
                }
            }
        }
        Kind::AramHeal => {
            b.path("M47 78L204 10H236L79 78ZM61 78L220 10", "preview-stroke");
            for (x, y) in [(83., 69.), (118., 54.), (166., 34.), (198., 20.)] {
                b.circle(x, y, 7., "preview-surface");
                b.line(x - 3., y, x + 3., y, "preview-icon");
                b.line(x, y - 3., x, y + 3., "preview-icon");
            }
            if !testing {
                b.clock(82., 42., "0:29");
            }
            b.clock(202., 48., if testing { "0:43" } else { "1:12" });
        }
        Kind::JungleRoute => {
            b.map();
            let camps = if testing {
                ["minimap.redBuff", "minimap.raptors", "minimap.wolves"]
            } else {
                ["minimap.blueBuff", "minimap.gromp", "minimap.wolves"]
            };
            let points = if testing {
                [(251., 65.), (236., 45.), (211., 45.)]
            } else {
                [(227., 43.), (205., 28.), (211., 60.)]
            };
            b.path(
                if testing {
                    "M251 65L236 45L211 45"
                } else {
                    "M227 43L205 28L211 60"
                },
                "preview-path",
            );
            for (i, (x, y)) in points.into_iter().enumerate() {
                let number = ["1", "2", "3"][i];
                let row = 19. + i as f64 * 25.;
                for (cx, cy) in [(25., row), (x, y)] {
                    b.circle(
                        cx,
                        cy,
                        9.,
                        if i == 0 {
                            "preview-selected"
                        } else {
                            "preview-surface"
                        },
                    );
                    b.label(cx, cy + 4., number, "preview-text", "middle");
                }
                b.note(44., row + 4., camps[i]);
            }
        }
        Kind::Fullscreen => {
            for (x, key) in [
                (72., "settings.windowMode.borderless"),
                (208., "settings.windowMode.fullscreen"),
            ] {
                b.keyed(x, 17., key, "middle", "preview-muted");
                b.rect(x - 55., 25., 110., 51., "preview-surface");
                b.rect(
                    x - 5.,
                    35.,
                    48.,
                    25.,
                    if x == 72. {
                        "preview-selected"
                    } else {
                        "preview-estimate"
                    },
                );
                b.label(
                    x - 28.,
                    55.,
                    if x == 72. { "✓" } else { "?" },
                    "preview-value",
                    "middle",
                );
            }
        }
    }
    Illustration { shapes: b.shapes }
}
