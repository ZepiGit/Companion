//! The arguments of the catalog commands: the pipe dispatch binds them through
//! `command_args::catalog_args`, the in-process backend through its typed
//! parameters. Both must read the same values and refuse the same wrong ones
//! with the same text.
//!
//! Ticket 63 deleted the shell whose `dispatch_overlay` this file also checked
//! (`generate_handler!` arms); the app asks the same two commands through
//! `crates/companion-app/src/data/static_data.rs`, whose argument tests cover it.

use companion_backend::command_args::{catalog_args, CatalogCall};
use companion_backend::inproc::InProcBackend;
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;
use serde_json::json;

const CATALOG_COMMANDS: [CommandName; 2] = [CommandName::GetItemDb, CommandName::GetStaticMeta];

fn call(
    locale: Option<&str>,
    with_status: Option<bool>,
    allow_fallback: Option<bool>,
) -> CatalogCall {
    CatalogCall {
        locale: locale.map(str::to_owned),
        with_status,
        allow_fallback,
        version: None,
        fallback_version: None,
    }
}

#[test]
fn the_status_flag_binds_omitted_null_false_and_true() {
    for cmd in CATALOG_COMMANDS {
        for (args, expected) in [
            (json!({}), call(None, None, None)),
            (json!({ "withStatus": null }), call(None, None, None)),
            (
                json!({ "withStatus": false }),
                call(None, Some(false), None),
            ),
            (json!({ "withStatus": true }), call(None, Some(true), None)),
            (
                json!({ "locale": "de_DE", "withStatus": true }),
                call(Some("de_DE"), Some(true), None),
            ),
            (json!({ "locale": null }), call(None, None, None)),
            (json!(null), call(None, None, None)),
            (
                json!({ "withStatus": true, "allowFallback": false }),
                call(None, Some(true), Some(false)),
            ),
            (json!({ "allowFallback": null }), call(None, None, None)),
            (
                json!({ "allowFallback": true }),
                call(None, None, Some(true)),
            ),
        ] {
            assert_eq!(catalog_args(cmd, &args), Ok(expected), "{cmd:?} {args}");
        }
    }
}

#[test]
fn the_fallback_flag_is_checked_after_the_status_flag() {
    for cmd in CATALOG_COMMANDS {
        let name = cmd.as_str();
        assert_eq!(
            catalog_args(cmd, &json!({ "withStatus": true, "allowFallback": "no" })),
            Err(format!(
                "invalid args `allowFallback` for command `{name}`: \
                 invalid type: string \"no\", expected a boolean"
            )),
        );
        assert_eq!(
            catalog_args(cmd, &json!({ "withStatus": 1, "allowFallback": "no" })),
            Err(format!(
                "invalid args `withStatus` for command `{name}`: \
                 invalid type: integer `1`, expected a boolean"
            )),
        );
    }
}

#[test]
fn a_status_flag_of_another_type_is_an_argument_error() {
    for cmd in CATALOG_COMMANDS {
        let name = cmd.as_str();
        for (value, wording) in [
            (json!("true"), "string \"true\""),
            (json!(1), "integer `1`"),
            (json!([]), "sequence"),
            (json!({}), "map"),
        ] {
            assert_eq!(
                catalog_args(cmd, &json!({ "withStatus": value })),
                Err(format!(
                    "invalid args `withStatus` for command `{name}`: \
                     invalid type: {wording}, expected a boolean"
                )),
            );
        }
    }
}

#[test]
fn a_wrong_locale_is_named_before_a_wrong_status_flag() {
    for cmd in CATALOG_COMMANDS {
        let name = cmd.as_str();
        assert_eq!(
            catalog_args(cmd, &json!({ "locale": 5, "withStatus": "yes" })),
            Err(format!(
                "invalid args `locale` for command `{name}`: \
                 invalid type: integer `5`, expected a string"
            )),
        );
        assert_eq!(
            catalog_args(cmd, &json!({ "locale": 5, "withStatus": true })),
            Err(format!(
                "invalid args `locale` for command `{name}`: \
                 invalid type: integer `5`, expected a string"
            )),
        );
    }
}

#[tokio::test]
async fn the_in_process_backend_refuses_the_same_arguments_with_the_same_text() {
    let dir = tempfile::tempdir().unwrap();
    let backend = InProcBackend::headless(
        dir.path().join("config"),
        dir.path().join("cache"),
        "0.0.0-test",
        tokio::runtime::Handle::current(),
    );
    for cmd in CATALOG_COMMANDS {
        for args in [
            json!({ "withStatus": "true" }),
            json!({ "withStatus": 1 }),
            json!({ "withStatus": [] }),
            json!({ "locale": 5, "withStatus": "yes" }),
            json!({ "locale": [], "withStatus": true }),
            json!({ "allowFallback": 0 }),
        ] {
            let expected = catalog_args(cmd, &args).unwrap_err();
            assert_eq!(
                backend.invoke(cmd, args.clone()).await.unwrap_err(),
                expected,
                "{cmd:?} {args}"
            );
        }
    }
}
