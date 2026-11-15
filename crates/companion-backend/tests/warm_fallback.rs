//! Only a cold start tries the manifest's predecessor (`!this.itemVersion`,
//! `!this.metaVersion`, ui/shared.js:354-355, 500-501). A caller that holds a
//! catalog asks with `allowFallback: false`: a failure of the newest patch is
//! its answer at once, with no predecessor work in front of it, so the
//! surface settles and the lock starts without waiting. Without the argument
//! the old behaviour stands and the predecessor is tried.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use companion_backend::fetch::{Fetch, FetchError};
use companion_backend::static_data;
use serde_json::{json, Value};

const NEW: &str = "16.19.1";
const OLD: &str = "16.18.1";

/// The newest patch fails at once; every document of the predecessor is
/// held back for good.
#[derive(Default)]
struct Rollout {
    fetched: Mutex<Vec<String>>,
}

impl Rollout {
    fn asked_the_predecessor(&self) -> bool {
        self.fetched
            .lock()
            .expect("fetched")
            .iter()
            .any(|url| url.contains(&format!("/cdn/{OLD}/")))
    }
}

impl Fetch for Rollout {
    async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.fetched.lock().expect("fetched").push(url.to_owned());
        if url.ends_with("/api/versions.json") {
            return Ok(serde_json::to_vec(&json!([NEW, OLD])).expect("json"));
        }
        if url.contains(&format!("/cdn/{OLD}/")) {
            std::future::pending::<()>().await;
        }
        Err(FetchError::Status {
            status: 404,
            url: url.to_owned(),
            retry_after: None,
        })
    }
}

fn fresh_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "companion-warm-fallback-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

const SETTLES: Duration = Duration::from_secs(10);
const HELD: Duration = Duration::from_millis(300);

#[tokio::test]
async fn a_warm_request_settles_with_the_newest_failure_without_the_predecessor() {
    static_data::clear_version_cache();
    static_data::clear_evidence_cache();
    let dir = fresh_dir("answers");

    let items = Rollout::default();
    let answer = tokio::time::timeout(
        SETTLES,
        static_data::item_db_answer(&items, &dir, "en_US", Instant::now, true, false, None),
    )
    .await
    .expect("the warm item request settles at once")
    .expect_err("the newest patch failed");
    let failure: Value = serde_json::from_str(&answer).expect("the JSON error");
    assert_eq!(failure["manifestVersion"], NEW);
    assert!(failure["error"]
        .as_str()
        .is_some_and(|error| error.contains(NEW)));
    assert!(!items.asked_the_predecessor(), "no predecessor work");

    let meta = Rollout::default();
    let answer = tokio::time::timeout(
        SETTLES,
        static_data::static_meta_answer(&meta, &dir, "en_US", Instant::now, true, false, None),
    )
    .await
    .expect("the warm meta request settles at once")
    .expect_err("the newest patch failed");
    let failure: Value = serde_json::from_str(&answer).expect("the JSON error");
    assert_eq!(failure["manifestVersion"], NEW);
    assert!(!meta.asked_the_predecessor(), "no predecessor work");

    // The legacy request (no argument, a cold start) still tries the
    // predecessor, and so waits for it.
    let cold = Rollout::default();
    let waited = tokio::time::timeout(
        HELD,
        static_data::item_db_answer(&cold, &dir, "en_US", Instant::now, true, true, None),
    )
    .await;
    assert!(
        waited.is_err(),
        "the cold request waits for the predecessor"
    );
    assert!(cold.asked_the_predecessor());
    let cold = Rollout::default();
    let waited = tokio::time::timeout(
        HELD,
        static_data::static_meta_answer(&cold, &dir, "en_US", Instant::now, true, true, None),
    )
    .await;
    assert!(
        waited.is_err(),
        "the cold request waits for the predecessor"
    );
    assert!(cold.asked_the_predecessor());
    let _ = std::fs::remove_dir_all(&dir);
}
