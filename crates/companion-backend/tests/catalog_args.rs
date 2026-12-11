//! The catalog commands refuse wrongly typed arguments with the text of the
//! first failing parameter, and accept `null` or omitted flags as not set.
//! Production binds through `command_args::bind` and `CatalogArgs`; this
//! file pins the same texts end to end through the in-process backend.

use companion_backend::command_args;
use companion_backend::inproc::InProcBackend;
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;
use serde_json::json;

const CATALOG_COMMANDS: [CommandName; 2] = [CommandName::GetItemDb, CommandName::GetStaticMeta];

#[tokio::test]
async fn the_in_process_backend_refuses_the_same_arguments_with_the_same_text() {
    let dir = tempfile::tempdir().unwrap();
    let backend = InProcBackend::headless(
        dir.path().join("config"),
        dir.path().join("cache"),
        "0.0.0-test",
        tokio::runtime::Handle::current(),
    );
    // (args, field named first, serde wording of the wrong type, expected type)
    let cases = [
        (
            json!({ "withStatus": "true" }),
            "withStatus",
            "string \"true\"",
            "a boolean",
        ),
        (
            json!({ "withStatus": 1 }),
            "withStatus",
            "integer `1`",
            "a boolean",
        ),
        (
            json!({ "withStatus": [] }),
            "withStatus",
            "sequence",
            "a boolean",
        ),
        (
            json!({ "locale": 5, "withStatus": "yes" }),
            "locale",
            "integer `5`",
            "a string",
        ),
        (
            json!({ "locale": [], "withStatus": true }),
            "locale",
            "sequence",
            "a string",
        ),
        (
            json!({ "allowFallback": 0 }),
            "allowFallback",
            "integer `0`",
            "a boolean",
        ),
        // Both flags wrong: the first declared parameter is named.
        (
            json!({ "withStatus": 1, "allowFallback": "no" }),
            "withStatus",
            "integer `1`",
            "a boolean",
        ),
        (
            json!({ "withStatus": {} }),
            "withStatus",
            "map",
            "a boolean",
        ),
    ];
    for cmd in CATALOG_COMMANDS {
        let name = cmd.as_str();
        for (args, field, wording, expected_type) in &cases {
            let expected = format!(
                "invalid args `{field}` for command `{name}`: \
                 invalid type: {wording}, expected {expected_type}"
            );
            assert_eq!(
                backend.invoke(cmd, args.clone()).await.unwrap_err(),
                expected,
                "{cmd:?} {args}"
            );
        }
    }
    // A flag given as `null`, and `null` arguments as a whole, bind as not
    // set. Pinning that through `invoke` would run the catalog load behind
    // the binding, so it is pinned at the step `invoke` runs first,
    // `command_args::bind`, which has no effect beyond binding. The bound
    // call is opaque outside the crate, so its `Debug` rendering, which
    // names every bound field, is compared against the omitted-flags call.
    for cmd in CATALOG_COMMANDS {
        let omitted = command_args::bind(cmd, &json!({}))
            .unwrap_or_else(|error| panic!("{cmd:?} {{}} refused its arguments: {error}"));
        let omitted = format!("{omitted:?}");
        assert!(omitted.contains("with_status: None"), "{omitted}");
        assert!(omitted.contains("allow_fallback: None"), "{omitted}");
        for args in [
            json!(null),
            json!({ "withStatus": null }),
            json!({ "allowFallback": null }),
        ] {
            let bound = command_args::bind(cmd, &args)
                .unwrap_or_else(|error| panic!("{cmd:?} {args} refused its arguments: {error}"));
            assert_eq!(format!("{bound:?}"), omitted, "{cmd:?} {args}");
        }
    }
}
