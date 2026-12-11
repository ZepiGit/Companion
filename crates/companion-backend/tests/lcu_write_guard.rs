//! Guard against new LCU write paths.
//!
//! The app is strictly read-only towards the game client. The one exception
//! is the user-triggered import of a rune page and the summoner spells, and
//! that exception is exactly three write calls, defined and issued in
//! `game_watcher.rs` through the `LcuWriteApi` trait:
//!
//! - POST `/lol-perks/v1/pages` (`lcu_post`, via `api.post`)
//! - DELETE `/lol-perks/v1/pages/{id}` (`lcu_delete`, via `api.delete`)
//! - PATCH `/lol-champ-select/v1/session/my-selection` (`lcu_patch`, via `api.patch`)
//!
//! This test reads the Rust sources of this crate and, via `../`, of
//! `companion-win`, `companion-overlay`, `companion-ipc` and `companion-app`
//! from disk and fails as soon as a fourth write path appears, for example a
//! line `lcu_post(&lcu, "/lol-lobby/v2/lobby", &body)` in `lcu_client.rs`:
//! that names `lcu_post` outside `game_watcher.rs` and fails here. A new
//! write path needs an explicit product decision (docs/DECISIONS.md D-01),
//! never a silent test change.
//!
//! Plain line scanning only, by design. Lines inside `#[cfg(test)]` modules
//! are ignored: the mock in `game_watcher.rs` implements `LcuWriteApi`
//! without any network access, and test-only mentions must not count as
//! production write paths. The module body is located with a plain brace
//! count, which is sufficient for the `mod tests { ... }` shapes rustfmt
//! produces in this workspace. Only `src/` trees are scanned, never
//! `tests/`, so this guard file itself may name the forbidden identifiers.

use std::path::{Path, PathBuf};

/// The write helpers and the trait that dispatches them. They may be named
/// only in `game_watcher.rs` (definition, dispatch and import call sites).
const WRITE_NAMES: [&str; 4] = ["lcu_post", "lcu_delete", "lcu_patch", "LcuWriteApi"];

const KNOWN_POST_ENDPOINT: &str = "/lol-perks/v1/pages";
const KNOWN_DELETE_ENDPOINT: &str = "/lol-perks/v1/pages/{id}";
const KNOWN_PATCH_ENDPOINT: &str = "/lol-champ-select/v1/session/my-selection";

/// A backend file "talks to the local game client" when a production line
/// builds a loopback URL, reads the LCU port, uses the shared local client,
/// or names the Live Client endpoint. Provider code (for example the
/// GraphQL POST in `mobalytics_direct.rs`) carries none of these markers, so
/// it stays out of scope by this criterion instead of by a file allow-list
/// that would also hide a future LCU call in such a file.
const LOCAL_CLIENT_MARKERS: [&str; 6] = [
    "https://127.0.0.1:",
    "http://127.0.0.1:",
    "lcu.port",
    "local_client()",
    "127.0.0.1:2999",
    "liveclientdata",
];

/// HTTP write verbs on a request builder. `.request(` is included so a
/// builder switched to an explicit method cannot slip past the verb names.
const WRITE_VERBS: [&str; 9] = [
    ".post(",
    ".put(",
    ".patch(",
    ".delete(",
    "Method::POST",
    "Method::PUT",
    "Method::PATCH",
    "Method::DELETE",
    ".request(",
];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("companion-backend manifest dir has a parent (crates/)")
        .to_path_buf()
}

fn crate_src(crate_name: &str) -> PathBuf {
    crates_dir().join(crate_name).join("src")
}

/// Every `.rs` file below `dir`, recursively. Panics naming the directory
/// when it is missing, so a moved crate fails loudly instead of silently
/// removing files from the guard.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    assert!(
        dir.is_dir(),
        "LCU write guard: expected source directory {} to exist; \
         a new write path needs an explicit product decision (docs/DECISIONS.md D-01)",
        dir.display()
    );
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = std::fs::read_dir(&current)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", current.display()));
        for entry in entries {
            let entry =
                entry.unwrap_or_else(|error| panic!("cannot read {}: {error}", current.display()));
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn brace_delta(line: &str) -> i32 {
    line.bytes().fold(0, |delta, byte| match byte {
        b'{' => delta + 1,
        b'}' => delta - 1,
        _ => delta,
    })
}

/// Production lines of a source file as `(1-based line number, text)`,
/// with the body of a following `#[cfg(test)] mod ... { ... }` skipped
/// (see the module doc). A `#[cfg(test)]` on a single item (a function or
/// a `use`) skips only the attribute line itself.
fn production_lines(content: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut pending_cfg_test = false;
    let mut in_test_mod = false;
    let mut test_depth: i32 = 0;

    for (index, line) in content.lines().enumerate() {
        let line_no = index + 1;
        let trimmed = line.trim();

        if in_test_mod {
            test_depth += brace_delta(line);
            if test_depth <= 0 {
                in_test_mod = false;
                test_depth = 0;
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("#[cfg(test)]") {
            let rest = rest.trim();
            if rest.starts_with("mod ") || rest.starts_with("pub mod ") {
                let delta = brace_delta(rest);
                if delta > 0 {
                    in_test_mod = true;
                    test_depth = delta;
                }
                continue;
            }
            pending_cfg_test = true;
            continue;
        }

        if pending_cfg_test {
            if trimmed.is_empty() || trimmed.starts_with("//") {
                continue;
            }
            if trimmed.starts_with("mod ") || trimmed.starts_with("pub mod ") {
                let delta = brace_delta(line);
                if delta > 0 {
                    in_test_mod = true;
                    test_depth = delta;
                }
                pending_cfg_test = false;
                continue;
            }
            // The attribute belonged to a single item, not to a module.
            pending_cfg_test = false;
        }

        out.push((line_no, line.to_string()));
    }
    out
}

fn production_lines_of(path: &Path) -> Vec<(usize, String)> {
    let content = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    production_lines(&content)
}

fn is_game_watcher(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name == "game_watcher.rs")
        && path.parent() == Some(crate_src("companion-backend").as_path())
}

fn guard_message(context: &str, violations: &[String]) -> String {
    format!(
        "LCU write guard failed ({context}); a new write path needs an explicit \
         product decision (docs/DECISIONS.md D-01):\n{}",
        violations.join("\n")
    )
}

fn lines_containing<'a>(lines: &'a [(usize, String)], needle: &str) -> Vec<&'a (usize, String)> {
    lines
        .iter()
        .filter(|(_, text)| text.contains(needle))
        .collect()
}

#[test]
fn write_api_names_are_confined_to_game_watcher() {
    let backend_src = crate_src("companion-backend");
    let game_watcher = backend_src.join("game_watcher.rs");
    let definitions = production_lines_of(&game_watcher);

    // The inventory must still exist where it belongs; a renamed or moved
    // write helper is a decision too, not a quiet pass.
    let mut violations = Vec::new();
    for needle in [
        "fn lcu_post(",
        "fn lcu_delete(",
        "fn lcu_patch(",
        "trait LcuWriteApi",
    ] {
        if lines_containing(&definitions, needle).is_empty() {
            violations.push(format!(
                "{}:1: definition `{needle}` not found in game_watcher.rs",
                game_watcher.display()
            ));
        }
    }
    assert!(
        violations.is_empty(),
        "{}",
        guard_message("missing definitions", &violations)
    );

    // No other production line in any crate may name a write helper or the
    // trait. This covers companion-win, companion-overlay, companion-ipc
    // and companion-app as well as the rest of companion-backend.
    let mut violations = Vec::new();
    for crate_name in [
        "companion-backend",
        "companion-win",
        "companion-overlay",
        "companion-ipc",
        "companion-app",
    ] {
        for path in rust_files(&crate_src(crate_name)) {
            if is_game_watcher(&path) {
                continue;
            }
            for (line_no, text) in production_lines_of(&path) {
                for name in WRITE_NAMES {
                    if text.contains(name) {
                        violations
                            .push(format!("{}:{line_no}: `{name}` in {text}", path.display()));
                    }
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "{}",
        guard_message("write names outside game_watcher.rs", &violations)
    );
}

#[test]
fn game_watcher_calls_exactly_the_three_known_write_endpoints() {
    let game_watcher = crate_src("companion-backend").join("game_watcher.rs");
    let lines = production_lines_of(&game_watcher);

    let mut violations = Vec::new();

    // Exactly one trait call per write method, each carrying exactly its
    // known endpoint literal (quoted, so a longer path cannot borrow the
    // known prefix). The DELETE endpoint is the format string below.
    for (call, endpoint) in [
        ("api.post(", KNOWN_POST_ENDPOINT),
        ("api.delete(", KNOWN_DELETE_ENDPOINT),
        ("api.patch(", KNOWN_PATCH_ENDPOINT),
    ] {
        let hits = lines_containing(&lines, call);
        if hits.len() != 1 {
            let found = hits
                .iter()
                .map(|(line_no, text)| format!("{}:{line_no}: {text}", game_watcher.display()))
                .collect::<Vec<_>>()
                .join("\n");
            violations.push(format!(
                "{}: expected exactly one `{call}` call site with endpoint \
                 \"{endpoint}\", found {}\n{found}",
                game_watcher.display(),
                hits.len()
            ));
            continue;
        }
        let (line_no, text) = hits[0];
        if !text.contains(&format!("\"{endpoint}\"")) {
            violations.push(format!(
                "{}:{line_no}: write call without its known endpoint \
                 \"{endpoint}\": {text}",
                game_watcher.display()
            ));
        }
    }

    // No PUT path exists on the trait, and the reqwest builders behind the
    // helpers plus the trait dispatch are the only other verb mentions:
    // `.post(` appears on the `lcu_post` builder and on `api.post`, and
    // likewise for delete and patch. Each `lcu_*` helper is named exactly
    // twice, its definition and its single dispatch in `HttpLcuWriteApi`.
    for needle in [
        "api.put(",
        ".put(",
        "Method::POST",
        "Method::PUT",
        "Method::PATCH",
        "Method::DELETE",
    ] {
        for (line_no, text) in lines_containing(&lines, needle) {
            violations.push(format!(
                "{}:{line_no}: unexpected `{needle}`: {text}",
                game_watcher.display()
            ));
        }
    }
    for (needle, expected) in [
        (".post(", 2),
        (".delete(", 2),
        (".patch(", 2),
        ("lcu_post(", 2),
        ("lcu_delete(", 2),
        ("lcu_patch(", 2),
    ] {
        let hits = lines_containing(&lines, needle);
        if hits.len() != expected {
            let found = hits
                .iter()
                .map(|(line_no, text)| format!("{}:{line_no}: {text}", game_watcher.display()))
                .collect::<Vec<_>>()
                .join("\n");
            violations.push(format!(
                "{}: expected exactly {expected} lines containing `{needle}`, \
                 found {}\n{found}",
                game_watcher.display(),
                hits.len()
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "{}",
        guard_message("game_watcher.rs write call sites changed", &violations)
    );
}

#[test]
fn no_other_local_client_file_contains_a_write_verb() {
    // `game_watcher.rs` is excluded here only because the previous test
    // inventories its write verbs exactly; every other backend file that
    // talks to the local game client must stay free of write verbs.
    let mut violations = Vec::new();
    let mut local_client_files: Vec<String> = Vec::new();

    for path in rust_files(&crate_src("companion-backend")) {
        if is_game_watcher(&path) {
            continue;
        }
        let lines = production_lines_of(&path);
        let talks_to_local_client = lines.iter().any(|(_, text)| {
            LOCAL_CLIENT_MARKERS
                .iter()
                .any(|marker| text.contains(marker))
        });
        if !talks_to_local_client {
            continue;
        }
        local_client_files.push(
            path.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_string(),
        );
        for (line_no, text) in &lines {
            for verb in WRITE_VERBS {
                if text.contains(verb) {
                    violations.push(format!(
                        "{}:{line_no}: HTTP write verb `{verb}` in a file that \
                         talks to the local game client: {text}",
                        path.display()
                    ));
                }
            }
        }
    }

    // The criterion must demonstrably fire on the files that are known to
    // talk to the local client today, or the check above could pass by
    // classifying nothing at all.
    for known in ["lcu_client.rs", "live_client.rs", "local_http.rs"] {
        if !local_client_files.iter().any(|name| name == known) {
            violations.push(format!(
                "{}: known local-client file was not recognised as one \
                 (markers: {LOCAL_CLIENT_MARKERS:?})",
                crate_src("companion-backend").join(known).display()
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "{}",
        guard_message("write verb in a local-client file", &violations)
    );
}
