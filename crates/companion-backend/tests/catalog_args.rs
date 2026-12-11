//! The catalog commands refuse wrongly typed arguments with the text of the
//! first failing parameter. Production binds through `command_args::bind`
//! and `CatalogArgs`; this file pins the same texts end to end through the
//! in-process backend.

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
}
