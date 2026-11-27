//! The item table the preview mock answers `get_item_db` with
//! (`crates/companion-core/tests/fixtures/item-db-preview-16.18.1.json`) is what the backend
//! answers for the same documents: `ItemDb::from_data_dragon` over the Data
//! Dragon items and the CommunityDragon evidence of the preview fixture, the
//! rows serialized like the backend command serializes them. The narrow rows
//! the mock derived before carried no evidence, so no item could be proven
//! for Mayhem or Arena there.
//!
//! `COMPANION_WRITE_FIXTURES=1 cargo test --test preview_item_db` writes the
//! file anew; otherwise the test fails when it drifted from the parser.

use std::path::PathBuf;

use companion_core::items::ItemDb;
use serde_json::Value;

const VERSION: &str = "16.18.1";

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/companion-core/tests/fixtures")
}

#[test]
fn the_preview_item_table_is_what_the_backend_parser_writes() {
    let source: Value = serde_json::from_str(
        &std::fs::read_to_string(fixture_dir().join("items-preview-16.18.1.json"))
            .expect("the preview fixture is readable"),
    )
    .expect("the preview fixture parses");
    let db = ItemDb::from_data_dragon(
        &source["dataDragon"],
        Some(&source["evidence"]),
        VERSION,
        "en_US",
    )
    .expect("the preview fixture normalizes");
    let rows = serde_json::to_string_pretty(db.items()).expect("the rows serialize") + "\n";
    let path = fixture_dir().join("item-db-preview-16.18.1.json");
    if std::env::var_os("COMPANION_WRITE_FIXTURES").is_some() {
        std::fs::write(&path, &rows).expect("the fixture is writable");
    }
    let stored = std::fs::read_to_string(&path).expect("the backend rows are committed");
    assert_eq!(
        stored, rows,
        "the fixture drifted from the parser; rerun with COMPANION_WRITE_FIXTURES=1"
    );
}
