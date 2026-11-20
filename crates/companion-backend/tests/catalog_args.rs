//! The arguments of the catalog commands: the overlay pipe dispatch binds them
//! through `command_args::catalog_args`, the in-process backend and the Tauri
//! wrapper through their typed parameters. All three must read the same values
//! and refuse the same wrong ones with the same text.

use companion_backend::command_args::{catalog_args, CatalogCall};
use companion_backend::inproc::InProcBackend;
use companion_ipc::backend::Backend;
use companion_ipc::CommandName;
use serde_json::json;
use std::path::PathBuf;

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

/// The body of the match arm for `command` in `dispatch_overlay`.
fn dispatch_arm(main_rs: &str, command: &str) -> String {
    let dispatch = &main_rs[main_rs
        .find("async fn dispatch_overlay(")
        .expect("dispatch_overlay in main.rs")..];
    let start = dispatch
        .find(&format!("\"{command}\" => {{"))
        .unwrap_or_else(|| panic!("an arm for {command}"));
    let arm = &dispatch[start..];
    let end = arm.find("\n        }").expect("the arm is closed");
    arm[..end].to_owned()
}

#[test]
fn the_overlay_pipe_binds_the_catalog_commands_through_the_typed_binding() {
    let main_rs = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/src/main.rs"),
    )
    .expect("main.rs readable");
    for (command, variant) in [
        ("get_item_db", "GetItemDb"),
        ("get_static_meta", "GetStaticMeta"),
    ] {
        let arm = dispatch_arm(&main_rs, command);
        assert!(
            arm.contains(&format!("catalog_args(CommandName::{variant}, &")),
            "{command} binds its arguments with command_args::catalog_args:\n{arm}"
        );
        for lenient in ["as_bool", "as_str", ".get(\""] {
            assert!(
                !arm.contains(lenient),
                "{command} reads an argument past the binding ({lenient}):\n{arm}"
            );
        }
    }
}
