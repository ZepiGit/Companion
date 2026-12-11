//! The ProBuilds rows of the champion page are built when the answer renders,
//! with the catalog of that moment; the detail of a row is built on its first
//! opening, with the catalog of that later moment (`buildProDetail` in
//! ui/probuilds.js reads `LolData` when the row opens first).

use dioxus::prelude::*;

use super::remount_tests::{seeded_page, static_meta};
use crate::data::static_data::CatalogState;

/// The `<img ...>` tag that carries `needle`.
fn img_tag<'a>(html: &'a str, needle: &str) -> &'a str {
    let at = html
        .find(needle)
        .unwrap_or_else(|| panic!("{needle} is missing in the output: {html}"));
    let open = html[..at].rfind("<img").expect("an img tag in front");
    let close = at + html[at..].find('>').expect("a closing bracket");
    &html[open..=close]
}

/// The markup of the pro list.
fn pro_list(html: &str) -> &str {
    let start = html.find(r#"id="rec-probuilds""#).expect("the list");
    let end = start
        + html[start..]
            .find(r#"id="rec-probuilds-toggle""#)
            .expect("the toggle");
    &html[start..end]
}

#[test]
fn a_pro_detail_on_the_champion_page_takes_the_catalog_of_its_first_opening() {
    let (mut page, slot) = seeded_page();
    let state = slot.borrow().as_ref().expect("the page seeded").0.clone();

    // The names change after the rows were built and before a row opens.
    page.update(|| {
        let mut meta = static_meta();
        if let Some(rune) = meta.runes.get_mut(&8112) {
            rune.name = "Renamed keystone".to_owned();
        }
        if let Some(champ) = meta.champions.get_mut(&222) {
            champ.name = "Renamed opponent".to_owned();
        }
        let mut data = state.data.static_data.state;
        data.write().meta = CatalogState::Ready(meta);
    });
    let mut open = state.data.champs.detail.pro_open;
    page.update(|| open.set(Some(0)));
    let html = page.html();
    let list = pro_list(&html);
    assert!(
        img_tag(list, "rune-icon keystone").contains(r#"title="Renamed keystone""#),
        "the detail reads the catalog of its first opening: {list}"
    );
    assert!(
        img_tag(list, "pb-vs-icon").contains(r#"title="Jinx""#),
        "the row header keeps the catalog the rows were built with: {list}"
    );

    // Collapsed, the detail stays in the document.
    page.update(|| open.set(None));
    let closed = page.html();
    assert!(
        pro_list(&closed).contains("rune-icon keystone"),
        "a collapsed detail is hidden, not removed: {closed}"
    );
}
