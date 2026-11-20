//! Roundtrip oracle for the load status of `get_item_db` and
//! `get_static_meta` (`withStatus`). The fixtures are what the real loader of
//! `companion-backend` writes (`the_ipc_status_fixtures_are_what_the_loader_writes`
//! keeps them together): a fallback item load of the preview catalog, a meta
//! fallback, and a failed load. A payload read and written again keeps exactly
//! those keys; an older host's answers (the bare table, the meta object without
//! the fields, a plain error text) read as "no status", and an explicit `null`
//! stays `null`.

#[allow(dead_code)]
mod common;

use common::assert_json_close;
use companion_core::item_status::ManifestNews;
use companion_core::meta_chain::MetaResult;
use companion_ipc::payloads::catalog::{
    status_args, ItemDbPayload, MetaStatus, StaticLoadFailure, WITH_STATUS,
};
use companion_ipc::payloads::Field;
use companion_ipc::StaticMetaPayload;
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).expect("fixture is readable"))
        .expect("fixture is JSON")
}

#[test]
fn the_item_envelope_of_the_real_loader_roundtrips_and_tells_the_fallback() {
    let reply = fixture("item_db_status_backend.json");
    let payload = ItemDbPayload::from_reply(reply.clone()).expect("an envelope");
    assert_json_close(&serde_json::to_value(&payload).expect("writes"), &reply);
    assert_eq!(payload.items.as_object().map(|items| items.len()), Some(76));
    let report = payload.report(|| panic!("the envelope carries the evidence flag"));
    assert_eq!(report.version.as_deref(), Some("16.18.1"));
    assert_eq!(
        report.manifest,
        Some(ManifestNews {
            version: Some("16.19.1".to_owned()),
            stale: false,
            recheck_after_ms: Some(6 * 3600 * 1000),
            previous: None,
        })
    );
    assert!(report.evidence_complete);
    assert!(report.is_fallback());
    assert_eq!(report.retry_after_ms, None);
    assert!(payload
        .fallback_error
        .as_deref()
        .is_some_and(|error| error.contains("16.19.1")));
}

#[test]
fn a_bare_table_is_an_envelope_without_status() {
    let reply = fixture("item_db_status_backend.json")["items"].clone();
    let payload = ItemDbPayload::from_reply(reply.clone()).expect("a table");
    assert_eq!(payload.items, reply, "the table is the answer of before");
    assert_eq!(payload.version, Field::Absent);
    assert_eq!(payload.evidence_complete, Field::Absent);
    let report = payload.report(|| true);
    assert_eq!(report.manifest, None, "nothing is known about the manifest");
    assert_eq!(report.version, None);
    assert!(report.evidence_complete, "the table's own evidence decides");
    assert!(!report.is_fallback());
    assert!(!payload.report(|| false).evidence_complete);
    // What an older reader wrote: the bare table again, no status keys.
    let written = serde_json::to_value(&payload).expect("writes");
    assert_eq!(written["items"], reply);
    assert_eq!(
        written.as_object().map(|object| object.len()),
        Some(1),
        "absent fields stay absent: {written}"
    );
    assert!(ItemDbPayload::from_reply(json!([])).is_err());
    assert!(ItemDbPayload::from_reply(Value::Null).is_err());
}

#[test]
fn an_explicit_null_manifest_patch_is_a_failed_manifest_not_an_older_host() {
    let reply = json!({
        "items": {}, "version": "16.18.1", "manifestVersion": null,
        "manifestStale": false, "manifestRecheckAfterMs": 60000, "evidenceComplete": false,
    });
    let payload = ItemDbPayload::from_reply(reply.clone()).expect("an envelope");
    assert_json_close(&serde_json::to_value(&payload).expect("writes"), &reply);
    assert_eq!(payload.manifest.manifest_version, Field::Null);
    assert_eq!(
        payload.report(|| true).manifest,
        Some(ManifestNews {
            version: None,
            stale: false,
            recheck_after_ms: Some(60_000),
            previous: None,
        })
    );
}

#[test]
fn the_failure_of_the_real_loader_roundtrips_and_names_the_manifest_patch() {
    let recorded = fixture("static_failure_backend.json");
    let text = serde_json::to_string(&recorded).expect("text");
    let failure = StaticLoadFailure::from_error_text(&text);
    assert_json_close(&serde_json::to_value(&failure).expect("writes"), &recorded);
    assert!(failure.error.contains("de_DE"), "{}", failure.error);
    let report = failure.report();
    assert_eq!(
        report.manifest.and_then(|news| news.version).as_deref(),
        Some("16.19.1")
    );
    let written: Value = serde_json::from_str(&failure.to_error_text()).expect("JSON");
    assert_json_close(&written, &recorded);
}

#[test]
fn a_plain_error_text_is_the_error_and_says_nothing_more() {
    for text in [
        "CDN HTTP 404",
        "",
        "invalid args `locale` for command `get_item_db`",
        "{ not json",
        "[1, 2]",
        "\"quoted\"",
        r#"{"message": "an object without an error key"}"#,
    ] {
        let failure = StaticLoadFailure::from_error_text(text);
        assert_eq!(failure.error, text);
        assert_eq!(failure.manifest.manifest_version, Field::Absent, "{text}");
        assert_eq!(failure.report().manifest, None, "{text}");
        assert_eq!(failure.report().retry_after_ms, None, "{text}");
    }
}

#[test]
fn a_failed_manifest_is_told_as_null() {
    let text = r#"{"error":"Data-Dragon-Version nicht verfuegbar","manifestVersion":null,"manifestStale":false,"manifestRecheckAfterMs":60000,"retryAfterMs":300000}"#;
    let failure = StaticLoadFailure::from_error_text(text);
    assert_eq!(failure.manifest.manifest_version, Field::Null);
    let report = failure.report();
    assert_eq!(
        report.manifest,
        Some(ManifestNews {
            version: None,
            stale: false,
            recheck_after_ms: Some(60_000),
            previous: None,
        })
    );
    assert_eq!(report.retry_after_ms, Some(300_000));
    assert_eq!(failure.to_error_text(), text, "written back byte for byte");
}

#[test]
fn the_meta_with_status_of_the_real_loader_roundtrips() {
    let reply = fixture("static_meta_status_backend.json");
    let typed: StaticMetaPayload = serde_json::from_value(reply.clone()).expect("reads");
    assert_json_close(&serde_json::to_value(&typed).expect("writes"), &reply);
    assert_eq!(typed.version, "16.18.1");
    assert_eq!(
        typed
            .manifest
            .news()
            .and_then(|news| news.version)
            .as_deref(),
        Some("16.19.1")
    );
    assert!(typed.fallback_error.value().is_some());
    assert_eq!(typed.retry_after_ms, Field::Absent);

    // The answer of before carries none of the keys and keeps them out.
    let plain = fixture("static_meta_backend.json");
    let typed: StaticMetaPayload = serde_json::from_value(plain.clone()).expect("reads");
    assert_eq!(typed.manifest.news(), None);
    let written = serde_json::to_value(&typed).expect("writes");
    for key in [
        "manifestVersion",
        "manifestStale",
        "manifestRecheckAfterMs",
        "fallbackError",
        "retryAfterMs",
    ] {
        assert!(written.get(key).is_none(), "{key}");
    }
}

#[test]
fn the_status_is_asked_for_with_one_argument_next_to_the_locale() {
    assert_eq!(WITH_STATUS, "withStatus");
    assert_eq!(
        status_args(Some("de_DE")),
        json!({ "locale": "de_DE", "withStatus": true })
    );
    assert_eq!(status_args(None), json!({ "withStatus": true }));
}

#[test]
fn the_envelope_names_when_the_evidence_check_ends() {
    let reply = fixture("item_db_status_backend.json");
    let report = ItemDbPayload::from_reply(reply)
        .expect("an envelope")
        .report(|| true);
    assert_eq!(report.evidence_recheck_after_ms, Some(21_600_000));
    let bare = ItemDbPayload::from_reply(json!({ "1001": { "name": "Boots" } }))
        .expect("a bare table")
        .report(|| false);
    assert_eq!(
        bare.evidence_recheck_after_ms, None,
        "an older host does not say"
    );
}

#[test]
fn the_meta_of_the_real_loader_reads_as_the_fallback_it_is() {
    let reply = fixture("static_meta_status_backend.json");
    let status = MetaStatus::of_reply(&reply);
    assert_eq!(
        status.result(),
        MetaResult::Fallback {
            version: reply["version"].as_str().expect("a patch").to_owned(),
            error: reply["fallbackError"].as_str().expect("why").to_owned(),
            retry_after_ms: reply["retryAfterMs"].as_u64(),
        }
    );
    assert_eq!(
        status.manifest.news().and_then(|news| news.version),
        reply["manifestVersion"].as_str().map(str::to_owned)
    );
    let mut loaded = reply.clone();
    loaded
        .as_object_mut()
        .expect("an object")
        .remove("fallbackError");
    assert_eq!(MetaStatus::of_reply(&loaded).result(), MetaResult::Loaded);
    assert_eq!(
        MetaStatus::of_reply(&json!({ "version": "16.18.1", "champions": {} })).result(),
        MetaResult::Loaded,
        "an older host's meta is the patch it was asked for"
    );
}
