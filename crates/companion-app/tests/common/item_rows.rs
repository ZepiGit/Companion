//! The item rows the backend answers for the 16.18.1 item fixture: the
//! fixture through `normalizeItemData`. Included as a module by the test
//! crates that load the builds and preview catalogs from it.

use companion_core::items::ItemDb;
use serde_json::Value;

/// The patch of the item fixture.
pub const VERSION: &str = "16.18.1";

pub fn item_rows() -> Value {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../companion-core/tests/fixtures/items-16.18.1.json"
    ))
    .expect("the item fixture parses");
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        VERSION,
        "en_US",
    )
    .expect("the fixture normalizes");
    serde_json::to_value(db.items()).expect("rows serialize")
}
