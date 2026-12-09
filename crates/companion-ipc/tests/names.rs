//! Oracle for the wire names. The two enums must carry exactly the names
//! `contract.md` documents. Any spelling drift breaks one of these assertions
//! before it can break a window. (Ticket 63 deleted the shell whose
//! `generate_handler!` list this file also compared against; the command set is
//! `CommandName::ALL` now.)

use companion_ipc::{CommandName, EventName};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

/// Repository root, resolved from this crate's manifest dir so the test runs
/// regardless of the working directory cargo was invoked from.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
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
fn command_names_match_the_contract() {
    let contract = fs::read_to_string(repo_root().join(".scratch/rust-rewrite/contract.md"))
        .expect("contract.md readable");
    let listed = contract_names(contract_section(
        &contract,
        "## 1. Commands",
        "## 2. Events",
    ));
    assert_eq!(listed.len(), 63, "contract.md documents 63 commands");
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
    assert_eq!(listed.len(), 19, "contract.md documents 19 events");
    let documented = as_string_set(&listed);
    let contract_enums: HashSet<&str> = EventName::ALL.iter().map(|event| event.as_str()).collect();
    assert_eq!(
        documented, contract_enums,
        "EventName spelling must match contract.md"
    );
}

#[test]
fn name_counts_match_the_contract_headings() {
    assert_eq!(EventName::ALL.len(), 19);
    assert_eq!(CommandName::ALL.len(), 63);
}

/// Splits a markdown table row into cells; a `|` inside backticks (a cell
/// like `side:'blue'|'red'`) does not close the cell.
fn table_cells(line: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let mut start = 0;
    let mut in_code = false;
    for (index, ch) in line.char_indices() {
        match ch {
            '`' => in_code = !in_code,
            '|' if !in_code => {
                cells.push(&line[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    cells.push(&line[start..]);
    cells
}

/// Every backticked name in a README table row's first cell. A cell may list
/// several names (`set_overlay_move_mode` / `preview_overlay`) and a call
/// spelling (`get_overlay_control()`); both strip to the bare name.
fn readme_table_names(rows: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in rows.lines() {
        if !line.trim_start().starts_with('|') {
            continue;
        }
        let cells = table_cells(line);
        let Some(cell) = cells.get(1) else { continue };
        let mut rest = *cell;
        while let Some(open) = rest.find('`') {
            let after = &rest[open + 1..];
            let Some(close) = after.find('`') else { break };
            let name = after[..close].trim();
            let name = name.split('(').next().unwrap_or(name).trim();
            if !name.is_empty() && !name.contains(' ') {
                names.push(name.to_owned());
            }
            rest = &after[close + 1..];
        }
    }
    names
}

/// The README documents every command and event for users, and nothing checked
/// the tables against the enums: `match-history` was missing from the event
/// table and `mayhem-tiers` described the command payload. Both tables now
/// live under the same oracle as `contract.md`.
#[test]
fn readme_tables_match_the_enums() {
    let readme = fs::read_to_string(repo_root().join("README.md")).expect("README.md readable");
    let command_rows = contract_section(&readme, "## Commands", "## Entwickeln");
    let event_rows = contract_section(&readme, "## Backend-Events \u{2192} Frontend", "## Modus-");
    let command_names = readme_table_names(command_rows);
    let event_names = readme_table_names(event_rows);
    let readme_commands = as_string_set(&command_names);
    let readme_events = as_string_set(&event_names);
    let enum_commands: HashSet<&str> = CommandName::ALL.iter().map(|cmd| cmd.as_str()).collect();
    let enum_events: HashSet<&str> = EventName::ALL.iter().map(|event| event.as_str()).collect();
    assert_eq!(
        readme_commands, enum_commands,
        "the README command table must list exactly CommandName::ALL"
    );
    assert_eq!(
        readme_events, enum_events,
        "the README event table must list exactly EventName::ALL"
    );
}
