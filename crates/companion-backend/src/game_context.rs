//! Thin forwarding layer: the context logic moved to `companion_core::context`,
//! where it is golden-tested against `ui/shared.js`
//! (`crates/companion-core/tests/golden/context.json`). The public names and
//! signatures stay so no caller changes; the fixture test moved along to
//! `crates/companion-core/tests/context.rs`.
use serde_json::Value;

pub fn mode(queue: Option<i64>, raw: &str) -> &'static str {
    companion_core::context::mode(queue, raw)
}

pub fn mode_with_map(queue: Option<i64>, raw: &str, map: Option<i64>) -> &'static str {
    companion_core::context::mode_with_map(queue, raw, map)
}

pub fn role(raw: &str) -> Option<&'static str> {
    companion_core::context::canonical_role(raw)
}

pub fn normalize(input: &Value) -> Value {
    serde_json::to_value(companion_core::context::normalize_context(input))
        .expect("GameContext serializes to JSON")
}
