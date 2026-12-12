//! The overlay process keeps only the storage keys it reads (Q-OVSECRETS):
//! the API keys and the other main-window settings stay in the main process.
//!
//! The allow-list is `store::READ_STORAGE_KEYS`. The scan below derives the
//! reads from the sources instead of trusting the list: every `keys::NAME`
//! and every quoted `*_vN` key in the overlay crate (cfg(windows) code
//! included) and in the core helpers the overlay hands its `PrefStore` to
//! must be allowed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use companion_core::prefs::keys;
use companion_ipc::events::{AppEvent, EventName};
use companion_overlay::store::{reads_storage_key, OverlayState, READ_STORAGE_KEYS};
use serde_json::value::RawValue;

/// The core files whose functions the overlay calls with its `PrefStore`.
const CORE_HELPERS: [&str; 8] = [
    "src/i18n.rs",
    "src/overlay/next_buy.rs",
    "src/overlay/profiles.rs",
    "src/overlay/skills.rs",
    "src/overlay/item_diff/view.rs",
    "src/overlay/loadscreen.rs",
    "src/overlay/minimap_tool.rs",
    "src/overlay/minimap_layer.rs",
];

const SECRETS: [&str; 2] = [keys::RIOT_API_KEY_V1, keys::PARSEBOT_API_KEY_V1];

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("source dir readable") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// `NAME` -> value of every `pub const NAME: &str = "value";` in prefs.rs.
fn key_constants() -> BTreeMap<String, String> {
    let prefs = std::fs::read_to_string(crate_dir().join("../companion-core/src/prefs.rs"))
        .expect("prefs.rs readable");
    prefs
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("pub const ")?;
            let (name, rest) = rest.split_once(": &str = \"")?;
            let (value, _) = rest.split_once('"')?;
            Some((name.to_owned(), value.to_owned()))
        })
        .collect()
}

/// Identifiers after `keys::` that are constants (upper case).
fn key_references(text: &str) -> Vec<String> {
    text.split("keys::")
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
                .collect::<String>()
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// Quoted literals shaped like a storage key: `"word_v<digit>"`.
fn quoted_keys(text: &str) -> Vec<String> {
    text.split('"')
        .skip(1)
        .step_by(2)
        .filter(|literal| {
            literal
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
                && literal.rsplit_once("_v").is_some_and(|(head, tail)| {
                    !head.is_empty() && !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit())
                })
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn every_key_the_overlay_reads_is_allowed() {
    let constants = key_constants();
    let mut files = Vec::new();
    rust_files(&crate_dir().join("src"), &mut files);
    let core = crate_dir().join("../companion-core");
    files.extend(CORE_HELPERS.iter().map(|file| core.join(file)));

    let mut missing = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).expect("source readable");
        for name in key_references(&text) {
            let value = constants
                .get(&name)
                .unwrap_or_else(|| panic!("keys::{name} in {} is no constant", file.display()));
            if !reads_storage_key(value) && !SECRETS.contains(&value.as_str()) {
                missing.push(format!("{} ({name})", file.display()));
            }
        }
        for key in quoted_keys(&text) {
            if !reads_storage_key(&key) && !SECRETS.contains(&key.as_str()) {
                missing.push(format!("{} ({key})", file.display()));
            }
        }
    }
    assert!(missing.is_empty(), "read but not allowed: {missing:?}");
}

#[test]
fn the_overlay_reads_no_secret() {
    for secret in SECRETS {
        assert!(!reads_storage_key(secret), "{secret}");
    }
}

fn storage_event(key: &str, value: &str) -> AppEvent {
    let payload = serde_json::json!({ "key": key, "value": value, "sourceId": "main" });
    AppEvent {
        name: EventName::AppStorageChanged,
        payload: RawValue::from_string(payload.to_string()).expect("valid JSON"),
    }
}

#[test]
fn the_snapshot_keeps_the_read_keys_and_drops_the_secrets() {
    let mut snapshot: Vec<(String, String)> = READ_STORAGE_KEYS
        .iter()
        .map(|key| (key.to_string(), "1".to_owned()))
        .collect();
    snapshot.push(("lsField_role".to_owned(), "0".to_owned()));
    snapshot.extend(
        SECRETS
            .iter()
            .map(|key| (key.to_string(), "secret".to_owned())),
    );
    snapshot.push((keys::REC_REGION_V1.to_owned(), "euw".to_owned()));

    let mut state = OverlayState::new();
    state.apply_storage_snapshot(snapshot);

    for key in READ_STORAGE_KEYS {
        assert_eq!(state.prefs().get(key), Some("1"), "{key}");
    }
    assert_eq!(state.prefs().get("lsField_role"), Some("0"));
    for key in SECRETS.iter().chain([&keys::REC_REGION_V1]) {
        assert_eq!(state.prefs().get(key), None, "{key}");
    }
}

#[test]
fn a_storage_change_reaches_the_store_only_for_a_read_key() {
    let mut state = OverlayState::new();
    let now = Duration::from_millis(1_000);
    for key in READ_STORAGE_KEYS {
        state.apply(&storage_event(key, "1"), now);
        assert_eq!(state.prefs().get(key), Some("1"), "{key}");
    }
    state.apply(&storage_event("lsField_role", "0"), now);
    assert_eq!(state.prefs().get("lsField_role"), Some("0"));
    for secret in SECRETS {
        state.apply(&storage_event(secret, "secret"), now);
        assert_eq!(state.prefs().get(secret), None, "{secret}");
    }
}
