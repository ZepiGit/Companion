//! Helpers shared by the provider test modules.

use serde_json::Value;
use std::time::Duration;

/// Polls `condition` until it holds, then returns. Panics after about five
/// seconds so a stuck async state fails the test instead of hanging it. The
/// one wait loop shared by the cache and mayhem test modules.
pub(crate) async fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    for _ in 0..1000 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("timed out waiting for {what}");
}

/// Checks the structure every provider's normalized output must have.
pub(super) fn assert_rec(v: &Value, provider: &str) {
    assert!(
        !v["position"].as_str().unwrap_or("").is_empty() && v["position"] != "AUTO",
        "{provider}: Position nicht aufgelöst: {:?}",
        v["position"]
    );
    let pages = v["runePages"].as_array().expect("runePages fehlt");
    assert!(!pages.is_empty(), "{provider}: keine Runen-Seiten");
    let runes = pages[0]["runes"].as_array().unwrap();
    assert_eq!(runes.len(), 4, "{provider}: Primärrunen != 4: {runes:?}");
    assert_eq!(
        pages[0]["secondary"].as_array().unwrap().len(),
        2,
        "{provider}: Sekundärrunen != 2"
    );
    assert!(
        !v["spells"].as_array().unwrap().is_empty(),
        "{provider}: keine Spells"
    );
    let prio = v["skills"]["priority"].as_array().expect("skills fehlt");
    assert_eq!(prio.len(), 3, "{provider}: Skill-Priorität != 3: {prio:?}");
    assert!(
        !v["skills"]["order"].as_array().unwrap().is_empty(),
        "{provider}: keine Skill-Order"
    );
    let core = v["core"].as_array().unwrap();
    assert!(!core.is_empty(), "{provider}: kein Core-Build");
    assert!(
        core[0]["ids"].as_array().unwrap().len() >= 2,
        "{provider}: Core zu kurz"
    );
    assert!(
        !v["starter"].as_array().unwrap().is_empty(),
        "{provider}: keine Starter-Items"
    );
}
