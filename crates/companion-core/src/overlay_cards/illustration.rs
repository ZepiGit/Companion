//! The preview graphics of the overlay cards: the `illustration()` builder of
//! ui/overlay-cards.js as data. Every preview answers the same three
//! questions in the same order: where the module appears (a screen miniature
//! on the left), what it looks like (a magnifier on the right) and what the
//! colours mean (a legend at the bottom left). Colour and weight come only
//! from the `preview-*` classes, never from attributes, so the model carries
//! none.
//!
//! The model is a list of shapes in a fixed 280 x 120 viewBox; a component
//! paints it. Text shapes carry either a literal (a sample value such as
//! `1:24`) or a translation key.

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
    fn anchor(self) -> &'static str {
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

/// The SVG of one card: always `viewBox="0 0 280 120"`, class
/// `overlay-card-illustration`, `aria-hidden="true"` and `focusable="false"`.
#[derive(Clone, Debug, PartialEq)]
pub struct Illustration {
    pub shapes: Vec<Shape>,
}

pub const VIEW_BOX: &str = "0 0 280 120";
pub const SVG_CLASS: &str = "overlay-card-illustration";

macro_rules! legend_key {
    ($name:literal) => {
        concat!("settings.preview.legend.", $name)
    };
}

/// How a legend swatch is drawn. The swatch follows the shape it explains:
/// `Bar` is a line drawn as a fill so the timeline keeps its line count.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Swatch {
    Rect,
    Circle,
    Bar,
}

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

    /// The plain label of the grammar: start-anchored, label class.
    fn note(&mut self, x: f64, y: f64, key: &'static str) {
        self.keyed(x, y, key, "start", "preview-label");
    }

    /// Header row, screen miniature and the two in-game HUD landmarks. The
    /// loading screen and fullscreen are not in-game HUDs, so they skip the
    /// landmarks. The minimap landmark takes the class that tells whether the
    /// minimap is the main location.
    fn skeleton(&mut self, kind: Kind, hud: bool, minimap_class: &'static str) {
        self.note(4.0, 11.0, kind.anchor());
        self.keyed(
            276.0,
            11.0,
            "settings.preview.sampleTag",
            "end",
            "preview-label",
        );
        self.rect(4.0, 18.0, 72.0, 40.0, "preview-frame");
        if hud {
            self.rect(26.0, 53.0, 20.0, 5.0, "preview-outline");
            self.rect(65.0, 47.0, 11.0, 11.0, minimap_class);
        }
    }

    fn magnifier(&mut self) {
        self.rect(88.0, 18.0, 188.0, 98.0, "preview-guide");
    }

    /// Legend row `i` sits on baseline 74 + 12 * i.
    fn legend(&mut self, i: u32, key: &'static str, class: &'static str, swatch: Swatch) {
        let baseline = 74.0 + 12.0 * f64::from(i);
        match swatch {
            Swatch::Circle => self.circle(7.0, baseline - 3.0, 3.0, class),
            Swatch::Bar => self.rect(4.0, baseline - 5.0, 7.0, 1.5, class),
            Swatch::Rect => self.rect(4.0, baseline - 7.0, 7.0, 7.0, class),
        }
        self.note(14.0, baseline, key);
    }
}

/// The graphic of one card.
pub fn illustration(kind: Kind) -> Illustration {
    let mut b = Builder::default();
    match kind {
        Kind::Items => items(&mut b),
        Kind::Skills => skills(&mut b),
        Kind::ItemDiff => item_diff(&mut b),
        Kind::Timers => timers(&mut b),
        Kind::Inhibitors => inhibitors(&mut b),
        Kind::Augments => augments(&mut b),
        Kind::Loadscreen => loadscreen(&mut b),
        Kind::Jungler => jungler(&mut b),
        Kind::Wards => wards(&mut b),
        Kind::AramHeal => aram_heal(&mut b),
        Kind::JungleRoute => jungle_route(&mut b),
        Kind::Fullscreen => fullscreen(&mut b),
    }
    Illustration { shapes: b.shapes }
}

fn items(b: &mut Builder) {
    b.skeleton(Kind::Items, true, "preview-outline");
    b.rect(44.0, 43.0, 16.0, 8.0, "preview-accent-fill");
    b.magnifier();
    b.rect(100.0, 28.0, 164.0, 76.0, "preview-frame");
    b.rect(108.0, 36.0, 16.0, 16.0, "preview-outline");
    b.rect(130.0, 37.0, 60.0, 4.0, "preview-muted-fill");
    b.rect(130.0, 46.0, 80.0, 4.0, "preview-outline");
    b.rect(130.0, 46.0, 48.0, 4.0, "preview-value-fill");
    b.label(256.0, 50.0, "\u{2212}842 g", "preview-text", "end");
    b.rect(120.0, 60.0, 12.0, 12.0, "preview-outline");
    b.rect(138.0, 61.0, 44.0, 3.0, "preview-muted-fill");
    b.rect(138.0, 67.0, 72.0, 3.0, "preview-outline");
    b.rect(138.0, 67.0, 72.0, 3.0, "preview-value-fill");
    b.label(256.0, 71.0, "\u{2713}", "preview-text", "end");
    b.rect(120.0, 80.0, 12.0, 12.0, "preview-outline");
    b.rect(138.0, 81.0, 36.0, 3.0, "preview-muted-fill");
    b.rect(138.0, 87.0, 72.0, 3.0, "preview-outline");
    b.rect(138.0, 87.0, 29.0, 3.0, "preview-value-fill");
    b.label(256.0, 91.0, "\u{2212}575 g", "preview-text", "end");
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(
        1,
        legend_key!("progress"),
        "preview-value-fill",
        Swatch::Rect,
    );
}

fn skills(b: &mut Builder) {
    b.skeleton(Kind::Skills, true, "preview-outline");
    b.rect(28.0, 46.0, 18.0, 5.0, "preview-accent-fill");
    b.magnifier();
    b.rect(112.0, 30.0, 140.0, 72.0, "preview-frame");
    b.note(122.0, 44.0, "overlay.panel.skills");
    for (i, value) in ["Q", "W", "E", "R"].into_iter().enumerate() {
        let x = 122.0 + i as f64 * 32.0;
        let next = value == "E";
        b.rect(
            x,
            52.0,
            24.0,
            22.0,
            if next {
                "preview-accent"
            } else {
                "preview-outline"
            },
        );
        b.label(
            x + 12.0,
            67.0,
            value,
            if next {
                "preview-text"
            } else {
                "preview-muted-text"
            },
            "middle",
        );
    }
    b.note(122.0, 92.0, "settings.preview.next");
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(1, legend_key!("next"), "preview-accent", Swatch::Rect);
}

fn item_diff(b: &mut Builder) {
    b.skeleton(Kind::ItemDiff, true, "preview-outline");
    b.rect(6.0, 22.0, 16.0, 8.0, "preview-accent-fill");
    b.magnifier();
    b.rect(94.0, 22.0, 176.0, 90.0, "preview-frame");
    b.note(100.0, 33.0, "overlay.panel.itemdiff");
    b.label(100.0, 49.0, "12400", "preview-text", "start");
    b.path("M160 46L166 42L166 50Z", "preview-accent-fill");
    b.label(172.0, 49.0, "+2300", "preview-accent-text", "start");
    b.label(264.0, 49.0, "10100", "preview-text", "end");
    b.note(100.0, 61.0, "overlay.itemdiff.ally");
    b.keyed(
        264.0,
        61.0,
        "overlay.itemdiff.enemy",
        "end",
        "preview-label",
    );
    b.label(100.0, 74.0, "7", "preview-text", "start");
    b.keyed(
        182.0,
        74.0,
        "overlay.itemdiff.kills",
        "middle",
        "preview-label",
    );
    b.label(264.0, 74.0, "5", "preview-text", "end");
    // Five pair rows: portrait and item slots per side, placeholders only.
    for row in 0..5 {
        let y = 80.0 + f64::from(row) * 6.0;
        b.rect(100.0, y, 5.0, 5.0, "preview-outline");
        b.rect(108.0, y + 1.0, 50.0, 3.0, "preview-muted-fill");
        b.rect(206.0, y + 1.0, 50.0, 3.0, "preview-muted-fill");
        b.rect(259.0, y, 5.0, 5.0, "preview-outline");
    }
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(
        1,
        legend_key!("difference"),
        "preview-accent-fill",
        Swatch::Rect,
    );
}

fn timers(b: &mut Builder) {
    b.skeleton(Kind::Timers, true, "preview-accent");
    b.rect(6.0, 26.0, 4.0, 21.0, "preview-accent-fill");
    b.magnifier();
    b.line(104.0, 26.0, 104.0, 96.0, "preview-frame");
    b.line(98.0, 96.0, 112.0, 96.0, "preview-frame");
    b.rect(104.0, 79.0, 11.0, 1.0, "preview-outline");
    b.label(122.0, 83.0, "1:24", "preview-label", "start");
    b.note(150.0, 83.0, "minimap.dragon");
    b.rect(104.0, 59.0, 11.0, 1.0, "preview-outline");
    b.label(122.0, 63.0, "3:10", "preview-label", "start");
    b.note(150.0, 63.0, "minimap.baron");
    b.line(104.0, 93.0, 116.0, 93.0, "preview-accent");
    b.rect(116.0, 86.0, 150.0, 14.0, "preview-frame");
    b.rect(122.0, 91.0, 56.0, 4.0, "preview-muted-fill");
    b.label(260.0, 97.0, "0:18", "preview-accent-text", "end");
    b.note(104.0, 108.0, "overlay.timers.now");
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(1, legend_key!("alsoHere"), "preview-accent", Swatch::Rect);
    b.legend(2, legend_key!("enemy"), "preview-accent-fill", Swatch::Bar);
}

/// The overlay draws only the number on the minimap, so there are no building
/// or destroyed symbols. Both times stay neutral because only the timeline
/// row is coloured in the real overlay.
fn inhibitors(b: &mut Builder) {
    b.skeleton(Kind::Inhibitors, true, "preview-accent-fill");
    b.rect(6.0, 26.0, 4.0, 21.0, "preview-accent");
    b.magnifier();
    b.rect(140.0, 24.0, 84.0, 84.0, "preview-outline");
    b.rect(142.0, 96.0, 10.0, 10.0, "preview-outline");
    b.rect(212.0, 26.0, 10.0, 10.0, "preview-outline");
    b.label(160.0, 94.0, "0:28", "preview-text", "middle");
    // x 198 instead of the label anchor 200 keeps the time clear of the red
    // base square.
    b.label(198.0, 40.0, "4:12", "preview-text", "middle");
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(1, legend_key!("alsoHere"), "preview-accent", Swatch::Rect);
}

fn augments(b: &mut Builder) {
    b.skeleton(Kind::Augments, true, "preview-outline");
    for x in [25.0, 33.0, 41.0] {
        b.rect(x, 26.0, 6.0, 14.0, "preview-accent-fill");
    }
    b.magnifier();
    for x in [100.0, 158.0, 216.0] {
        b.rect(x, 24.0, 50.0, 86.0, "preview-outline");
        b.circle(x + 25.0, 46.0, 10.0, "preview-outline");
        b.rect(x + 8.0, 64.0, 34.0, 3.0, "preview-muted-fill");
    }
    // The tier edge is a filled 2-unit rect like the real left border, so no
    // outline class is needed for the badges.
    for (i, (tier, tone)) in [
        ("S", "preview-tier-s"),
        ("S", "preview-tier-s"),
        ("A", "preview-tier-a"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 104.0 + i as f64 * 58.0;
        b.rect(x, 88.0, 42.0, 14.0, "preview-frame");
        b.rect(x, 88.0, 2.0, 14.0, tone);
        b.label(x + 10.0, 99.0, tier, tone, "middle");
        b.rect(x + 18.0, 93.0, 20.0, 3.0, "preview-muted-fill");
    }
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(1, legend_key!("tier"), "preview-tier-s", Swatch::Rect);
}

/// Own window over the loading screen, so there is no HUD. The card grid
/// follows the real card geometry; the own team is always the top row.
fn loadscreen(b: &mut Builder) {
    b.skeleton(Kind::Loadscreen, false, "preview-outline");
    let columns = [13.0, 24.0, 35.0, 46.0, 57.0];
    for y in [20.5, 40.0] {
        for x in columns {
            b.rect(x, y, 9.5, 14.0, "preview-outline");
        }
    }
    for y1 in [21.5, 41.0] {
        for x in columns {
            b.line(x + 1.0, y1, x + 1.0, y1 + 12.0, "preview-accent");
        }
    }
    b.magnifier();
    b.rect(150.0, 24.0, 64.0, 86.0, "preview-outline");
    b.circle(198.0, 52.0, 12.0, "preview-outline");
    b.rect(188.0, 96.0, 20.0, 3.0, "preview-muted-fill");
    b.rect(150.0, 24.0, 32.0, 86.0, "preview-frame");
    b.label(166.0, 38.0, "M", "preview-text", "middle");
    b.label(166.0, 52.0, "E2", "preview-text", "middle");
    b.label(166.0, 66.0, "54%", "preview-text", "middle");
    b.label(166.0, 80.0, "3/5", "preview-text", "middle");
    b.label(166.0, 94.0, "3.4", "preview-text", "middle");
    b.label(166.0, 106.0, "+.++.", "preview-label", "middle");
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
}

fn jungler(b: &mut Builder) {
    b.skeleton(Kind::Jungler, true, "preview-accent");
    b.rect(31.0, 24.0, 16.0, 6.0, "preview-accent-fill");
    b.magnifier();
    // The title is a full-width heading above the panel/minimap split, so the
    // long German title cannot run from the panel into the minimap.
    b.note(94.0, 30.0, "jungle.panel.title");
    b.rect(94.0, 34.0, 104.0, 40.0, "preview-frame");
    b.rect(100.0, 40.0, 14.0, 14.0, "preview-outline");
    b.rect(120.0, 43.0, 36.0, 4.0, "preview-muted-fill");
    b.rect(160.0, 41.0, 32.0, 10.0, "preview-outline");
    b.label(176.0, 49.0, "24s", "preview-label", "middle");
    b.rect(100.0, 61.0, 70.0, 3.0, "preview-muted-fill");
    b.rect(206.0, 34.0, 64.0, 64.0, "preview-outline");
    // A dashed outline marks an estimate. The real heatmap layer paints only
    // probability cells, so there is no discrete observed position on the
    // minimap.
    b.path(
        "M214 62L232 50L252 58L254 76L236 88L216 80Z",
        "preview-estimate",
    );
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(1, legend_key!("alsoHere"), "preview-accent", Swatch::Rect);
    b.legend(2, legend_key!("estimate"), "preview-estimate", Swatch::Rect);
}

fn wards(b: &mut Builder) {
    b.skeleton(Kind::Wards, true, "preview-outline");
    b.rect(12.0, 40.0, 8.0, 12.0, "preview-accent-fill");
    b.magnifier();
    b.rect(120.0, 22.0, 140.0, 90.0, "preview-frame");
    b.rect(128.0, 29.0, 72.0, 4.0, "preview-muted-fill");
    b.rect(128.0, 40.0, 100.0, 3.0, "preview-muted-fill");
    // A zero count is an empty cell in the real panel, so only 2 and the dash
    // show.
    b.rect(160.0, 52.0, 16.0, 16.0, "preview-outline");
    b.rect(182.0, 52.0, 16.0, 16.0, "preview-outline");
    b.label(197.0, 66.0, "2", "preview-text", "end");
    b.rect(160.0, 72.0, 16.0, 16.0, "preview-outline");
    b.rect(182.0, 72.0, 16.0, 16.0, "preview-outline");
    b.rect(160.0, 92.0, 16.0, 16.0, "preview-outline");
    b.rect(182.0, 92.0, 16.0, 16.0, "preview-outline");
    b.label(190.0, 104.0, "\u{2014}", "preview-muted-text", "middle");
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(1, legend_key!("decreases"), "preview-outline", Swatch::Rect);
}

fn aram_heal(b: &mut Builder) {
    b.skeleton(Kind::AramHeal, true, "preview-accent-fill");
    b.magnifier();
    b.rect(140.0, 24.0, 84.0, 84.0, "preview-outline");
    b.line(146.0, 102.0, 194.0, 54.0, "preview-outline");
    // Relic points follow the measured ARAM profile; the accent ones have an
    // observed pickup.
    b.circle(171.0, 82.0, 3.0, "preview-outline");
    b.circle(179.0, 74.0, 3.0, "preview-accent");
    b.circle(189.0, 63.0, 3.0, "preview-outline");
    b.circle(198.0, 56.0, 3.0, "preview-accent");
    b.label(160.0, 72.0, "29", "preview-text", "end");
    b.label(222.0, 50.0, "1:12", "preview-text", "end");
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(1, legend_key!("relic"), "preview-accent", Swatch::Circle);
}

/// Static schema: no clock, source, percent or done values, so camp names and
/// expected times stay placeholders.
fn jungle_route(b: &mut Builder) {
    b.skeleton(Kind::JungleRoute, true, "preview-accent-fill");
    b.rect(49.0, 19.0, 14.0, 6.0, "preview-accent-fill");
    b.magnifier();
    b.rect(94.0, 24.0, 82.0, 82.0, "preview-frame");
    b.rect(100.0, 31.0, 56.0, 4.0, "preview-muted-fill");
    let steps: [(f64, f64, f64, f64, &'static str); 3] = [
        (52.0, 46.0, 40.0, 51.0, "1"),
        (70.0, 64.0, 34.0, 69.0, "2"),
        (88.0, 82.0, 30.0, 87.0, "3"),
    ];
    for (text_y, name_y, name_width, time_y, number) in steps {
        b.label(104.0, text_y, number, "preview-text", "middle");
        b.rect(114.0, name_y, name_width, 3.0, "preview-muted-fill");
        b.rect(114.0, time_y, 24.0, 2.0, "preview-muted-fill");
    }
    b.rect(100.0, 97.0, 64.0, 2.0, "preview-muted-fill");
    b.rect(182.0, 24.0, 88.0, 88.0, "preview-outline");
    b.line(210.0, 69.0, 217.0, 75.0, "preview-outline");
    b.line(225.0, 84.0, 229.0, 91.0, "preview-outline");
    let points: [(f64, f64, &'static str, &'static str); 3] = [
        (205.0, 65.0, "preview-accent", "1"),
        (222.0, 79.0, "preview-outline", "2"),
        (232.0, 96.0, "preview-outline", "3"),
    ];
    for (cx, cy, class, number) in points {
        b.circle(cx, cy, 6.0, class);
        b.label(cx, cy + 4.0, number, "preview-text", "middle");
    }
    b.legend(
        0,
        legend_key!("location"),
        "preview-accent-fill",
        Swatch::Rect,
    );
    b.legend(1, legend_key!("start"), "preview-accent", Swatch::Rect);
}

/// Own windows on top of the game, not part of it. Dashed means not
/// guaranteed.
fn fullscreen(b: &mut Builder) {
    b.skeleton(Kind::Fullscreen, false, "preview-outline");
    b.line(40.0, 58.0, 40.0, 62.0, "preview-outline");
    b.rect(8.0, 22.0, 64.0, 32.0, "preview-outline");
    b.rect(40.0, 26.0, 28.0, 18.0, "preview-window");
    b.rect(40.0, 26.0, 28.0, 4.0, "preview-accent-fill");
    b.magnifier();
    b.note(94.0, 30.0, "settings.windowMode.borderless");
    b.rect(94.0, 36.0, 84.0, 52.0, "preview-outline");
    b.rect(132.0, 44.0, 40.0, 26.0, "preview-window");
    b.rect(132.0, 44.0, 40.0, 5.0, "preview-accent-fill");
    b.keyed(
        270.0,
        30.0,
        "settings.windowMode.fullscreen",
        "end",
        "preview-label",
    );
    b.rect(186.0, 36.0, 84.0, 52.0, "preview-frame");
    b.rect(224.0, 44.0, 40.0, 26.0, "preview-estimate");
    b.label(136.0, 104.0, "\u{2713}", "preview-text", "middle");
    b.label(228.0, 104.0, "?", "preview-muted-text", "middle");
    b.legend(0, legend_key!("ownWindow"), "preview-window", Swatch::Rect);
    b.legend(1, legend_key!("game"), "preview-outline", Swatch::Rect);
    b.legend(2, legend_key!("mayHide"), "preview-estimate", Swatch::Rect);
}
