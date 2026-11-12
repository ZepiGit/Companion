//! Oracle for the wire names. The two enums must carry exactly the names the
//! backend registers in `tauri::generate_handler!` (source of truth) and the
//! names `contract.md` documents. Any spelling drift breaks one of these
//! assertions before it can break a window.

use companion_ipc::{CommandName, EventName};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

/// Repository root, resolved from this crate's manifest dir so the test runs
/// regardless of the working directory cargo was invoked from.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Extracts the command names from `generate_handler![…]` in `main.rs`.
/// Entries are plain names or module paths (`storage::storage_set`); the wire
/// name is the last path segment.
fn handler_command_names(main_rs: &str) -> Vec<String> {
    let start = main_rs
        .find("generate_handler![")
        .expect("generate_handler! block present in src-tauri/src/main.rs")
        + "generate_handler![".len();
    let rest = &main_rs[start..];
    let end = rest.find(']').expect("generate_handler! block is closed");
    rest[..end]
        .split(',')
        .map(|entry| entry.trim().rsplit("::").next().unwrap_or("").to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// The contract section between two headings.
fn contract_section<'a>(contract: &'a str, start_marker: &str, end_marker: &str) -> &'a str {
    let start = contract
        .find(start_marker)
        .unwrap_or_else(|| panic!("contract.md section {start_marker:?} present"));
    let rest = &contract[start..];
    let end = rest
        .find(end_marker)
        .unwrap_or_else(|| panic!("contract.md section after {start_marker:?} present"));
    &rest[..end]
}

/// The first backticked cell of every table row: `| \`name\` | … |`.
fn contract_names(section: &str) -> Vec<String> {
    section
        .lines()
        .filter_map(|line| {
            let rest = line.trim_start().strip_prefix("| `")?;
            let name = &rest[..rest.find('`').expect("table cell is closed")];
            Some(name.to_owned())
        })
        .collect()
}

fn as_string_set(names: &[String]) -> HashSet<&str> {
    names.iter().map(String::as_str).collect()
}

#[test]
fn command_names_match_the_registered_handler() {
    let main_rs =
        fs::read_to_string(repo_root().join("src-tauri/src/main.rs")).expect("main.rs readable");
    let handler = handler_command_names(&main_rs);
    assert_eq!(handler.len(), 62, "generate_handler! registers 62 commands");
    let wired = as_string_set(&handler);
    let contract: HashSet<&str> = CommandName::ALL.iter().map(|cmd| cmd.as_str()).collect();
    assert_eq!(
        wired, contract,
        "CommandName must match generate_handler! exactly"
    );
}

#[test]
fn command_names_match_the_contract() {
    let contract = fs::read_to_string(repo_root().join(".scratch/rust-rewrite/contract.md"))
        .expect("contract.md readable");
    let listed = contract_names(contract_section(
        &contract,
        "## 1. Commands",
        "## 2. Events",
    ));
    assert_eq!(listed.len(), 62, "contract.md documents 62 commands");
    let documented = as_string_set(&listed);
    let contract_enums: HashSet<&str> = CommandName::ALL.iter().map(|cmd| cmd.as_str()).collect();
    assert_eq!(
        documented, contract_enums,
        "CommandName spelling must match contract.md"
    );
}

#[test]
fn event_names_match_the_contract() {
    let contract = fs::read_to_string(repo_root().join(".scratch/rust-rewrite/contract.md"))
        .expect("contract.md readable");
    let listed = contract_names(contract_section(&contract, "## 2. Events", "## 3. "));
    assert_eq!(listed.len(), 18, "contract.md documents 18 events");
    let documented = as_string_set(&listed);
    let contract_enums: HashSet<&str> = EventName::ALL.iter().map(|event| event.as_str()).collect();
    assert_eq!(
        documented, contract_enums,
        "EventName spelling must match contract.md"
    );
}

#[test]
fn name_counts_match_the_contract_headings() {
    assert_eq!(EventName::ALL.len(), 18);
    assert_eq!(CommandName::ALL.len(), 62);
}
