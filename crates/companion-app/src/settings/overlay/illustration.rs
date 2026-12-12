//! The preview graphics of the overlay cards, painted from
//! `companion_core::overlay_cards::illustration`. Every node carries exactly
//! one `preview-` class and no colour attribute: the colours live in
//! `overlay-cards.css`. The SVG itself is decorative (`aria-hidden`, not
//! focusable).

use companion_core::i18n::Lang;
use companion_core::overlay_cards::illustration::{
    illustration, Content, Kind, Shape, SVG_CLASS, VIEW_BOX,
};
use dioxus::prelude::*;

use crate::settings::text;

fn node(index: usize, shape: Shape, lang: Lang) -> Element {
    match shape {
        Shape::Rect {
            x,
            y,
            width,
            height,
            class,
        } => rsx! {
            rect { key: "{index}", x: "{x}", y: "{y}", width: "{width}", height: "{height}", class }
        },
        Shape::Line {
            x1,
            y1,
            x2,
            y2,
            class,
        } => rsx! {
            line { key: "{index}", x1: "{x1}", y1: "{y1}", x2: "{x2}", y2: "{y2}", class }
        },
        Shape::Circle { cx, cy, r, class } => rsx! {
            circle { key: "{index}", cx: "{cx}", cy: "{cy}", r: "{r}", class }
        },
        Shape::Path { d, class } => rsx! {
            path { key: "{index}", d, class }
        },
        Shape::Text {
            x,
            y,
            class,
            anchor,
            content,
        } => match content {
            Content::Literal(text) => rsx! {
                text { key: "{index}", x: "{x}", y: "{y}", class, "text-anchor": anchor, {text} }
            },
            Content::Key(key) => rsx! {
                text { key: "{index}", x: "{x}", y: "{y}", class, "text-anchor": anchor, "data-i18n": key,
                    {text(lang, key).into_owned()}
                }
            },
        },
    }
}

/// The SVG of one card.
#[component]
pub fn Illustration(kind: Kind, lang: Lang, testing: bool) -> Element {
    rsx! {
        svg { view_box: VIEW_BOX, class: SVG_CLASS, "aria-hidden": "true", "focusable": "false",
            for (index, shape) in illustration(kind, testing).shapes.into_iter().enumerate() {
                {node(index, shape, lang)}
            }
        }
    }
}
