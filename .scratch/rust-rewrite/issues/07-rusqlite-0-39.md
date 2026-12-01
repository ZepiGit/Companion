# 07 — rusqlite 0.32 → 0.39
Status: resolved
Blocked by: 02, 03
Phase: P0
Type: task

## Ziel
Das gebündelte SQLite ist frei von RUSTSEC-2026-0459; die Ignores für diesen Befund sind entfernt.

## Voraussetzung
`.scratch/rust-rewrite/baseline.md` enthält `backend-tests-lokal: ja`. Steht dort `nein`: setze `Status: deferred`, schreibe „wartet auf Ticket 40 (Storage nativ testbar)" unter `## Answer` und beende die Arbeit ohne Änderung.

## Lies zuerst
- `src-tauri/Cargo.toml` (Zeile `rusqlite`), `deny.toml` (Abschnitt `[advisories]`), `scripts/gates.sh` (`stage_supply`), `.github/workflows/verify.yml` (Schritt „Audit advisories")
- Changelog von rusqlite zwischen 0.32 und 0.39 (Doku lesen, Quelle nennen)
- `grep -rn "rusqlite::" src-tauri/src --include=*.rs -l`

## Ändere/Erzeuge
- `src-tauri/Cargo.toml`, `Cargo.lock`, betroffene `.rs`-Dateien, `deny.toml`, `scripts/gates.sh`, `.github/workflows/verify.yml`, `CHANGELOG.md`

## Schritte
1. Lies den Backend-Testbefehl aus `baseline.md` und führe ihn einmal aus; notiere die Zahlen (Vorher-Stand).
2. `rusqlite = { version = "0.39", features = ["bundled"] }`, dann `cargo update -p rusqlite`.
3. Behebe Kompilierfehler nach dem Changelog. Die Migrationen in `storage.rs` (`MIGRATIONS`) bleiben Zeichen für Zeichen gleich.
4. Entferne `RUSTSEC-2026-0459` aus `deny.toml` (Liste und Kommentar), aus `stage_supply` in `scripts/gates.sh` und aus dem Audit-Schritt in `verify.yml`.
5. Backend-Tests erneut; die Zahlen müssen dem Vorher-Stand entsprechen.

## Orakel
Der Backend-Testlauf (Storage-, Migrations- und Match-Historie-Tests) vor und nach dem Bump mit gleichen Zahlen; `cargo audit` ohne `--ignore` meldet 0 Vulnerabilities.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh supply`

## Fertig, wenn
- `cargo audit` (ohne Ignore) endet mit Exit 0.
- `grep -rn "RUSTSEC-2026-0459" deny.toml scripts/gates.sh .github/workflows/verify.yml` findet nichts.
- Commit `chore: bump rusqlite to 0.39 and drop the sqlite advisory ignore`.

## Grenzen
Keine Schemaänderung, keine neue Migration.

## Answer
**Umgesetzt, aber mit rusqlite 0.41 statt 0.39.** Das Advisory RUSTSEC-2026-0459 verlangt `libsqlite3-sys >= 0.39.0` (rustsec.org/advisories/RUSTSEC-2026-0459, Patch-Referenz: rusqlite-Release v0.41.0). rusqlite 0.39.0 hängt an `libsqlite3-sys ^0.37` und 0.40.0 an `^0.38`; erst rusqlite 0.41.0 zieht `libsqlite3-sys ^0.39` (crates.io-API, `/dependencies` je Version). Mit 0.39 blieb `cargo audit` ohne Ignore bei „1 vulnerability found" (libsqlite3-sys 0.37.0); mit 0.41 (Lock: rusqlite 0.41.1, libsqlite3-sys 0.39.1, hashlink 0.12.2) Exit 0. 0.41 ist die kleinste Version, die das Ziel des Tickets erfüllt; 0.42 (libsqlite3-sys 0.40) wurde bewusst nicht gewählt.

**Voraussetzung:** `baseline.md` steht auf `backend-tests-lokal: nein` (D1). Entscheidung des Orchestrators: STATE.md legt „Ticket 07 wartet auf Ticket 40" fest, und Ticket 40/41 sind gemergt; Storage, Migrationen und Match-Historie laufen nativ in `crates/companion-backend`. Backend-Testlauf für Vorher/Nachher ist daher `cargo test --locked -p companion-backend` (ohne Feature-Flag; die Tests nutzen `cfg(test)`, `test-util` ist nur für die src-tauri-Dev-Dependency nötig; `gates.sh rust` ruft `cargo test --locked -p companion-core -p companion-overlay -p companion-ipc -p companion-backend` ohne Features auf).

**Vorher (rusqlite 0.32.1, Basis 42b692f):** lib 292 passed / 0 failed / 19 ignored; `log_filter` 2/0/0; `paths` 1/0/0; `static_data` 13/0/0; `storage` 2/0/0; Doc-Tests 0.
**Nachher (rusqlite 0.41.1):** identisch — lib 292 / 0 / 19; log_filter 2; paths 1; static_data 13; storage 2; Doc-Tests 0.

**Changelog-Quelle:** `Changelog.md` im Repo endet bei 0.14 und verweist auf die GitHub-Releases; gelesen wurden die Release-Notes v0.33.0 bis v0.41.0 (https://github.com/rusqlite/rusqlite/releases, per `gh api repos/rusqlite/rusqlite/releases/tags/vX`). Relevant für dieses Repo:
- 0.35 (breaking): `Connection::execute` prüft auf Tail, `prepare` lehnt mehrere Statements ab. Geprüft: alle `execute`/`prepare`/`query_row`-Aufrufe in `companion-backend` und `src-tauri` übergeben genau ein Statement; Mehrfach-SQL (Trigger, Migrationen, Inhibitor-Ableitung) läuft über `execute_batch`. Die Tests (Migrationen, Match-Historie, Riot-Backfill mit Trigger-Fehlerinjektion) bleiben grün.
- 0.38 (breaking): `u64`/`usize` `ToSql`/`FromSql` standardmäßig aus (Feature `fallible_uint`). Das war der einzige Kompilierfehler: `run_migrations` las `PRAGMA user_version` als `usize`. Alle Parameter-Bindungen und Spaltenlesungen sonst nutzen `i64`/`i32`/`String`/`Option<_>` und kompilieren unverändert, auch das Windows-Ziel (gates win).
- 0.38 (breaking): Statement-Cache optional. Er bleibt über das Default-Feature `cache` an; das Repo ruft `prepare_cached` nirgends auf, es gibt keine Verhaltensänderung.
- 0.38 (breaking): Mindest-SQLite 3.34.1, 0.41: 3.45.3. Betrifft nur nicht-gebündelte Builds; das Repo nutzt `bundled`.
- 0.41: Edition 2024; die aufgelöste 0.41.1 verlangt MSRV 1.89 (Toolchain ist 1.99.1); „Check PRAGMA <name> is valid" betrifft nur die `pragma_*`-API, nicht `execute_batch("PRAGMA …")`; gebündeltes SQLite im Lock: 3.54.1 (`libsqlite3-sys` 0.39.1; Release-Notes 0.41.0 nennen 3.54.0).
- Übrige Einträge (VTab-, Hook-, Jiff-/chrono-, WASM-Änderungen, `query_one`) betreffen Funktionen, die das Repo nicht verwendet. `sqlite-wasm-rs` kommt nur als Ziel-abhängige Dependency von rusqlite ins Lock und wird auf Desktop-Zielen nicht kompiliert.

**Code-Anpassung:** `crates/companion-backend/src/storage.rs`, `run_migrations`: `user_version` wird als `i64` gelesen und per `usize::try_from` umgewandelt. Begründung: der frühere `usize`-FromSql-Weg lieferte bei negativem Wert einen Fehler; die explizite Umwandlung erhält diese Bereichsprüfung samt Fehlertext (siehe Nachbesserung), statt über das Feature `fallible_uint` ein neues Feature zu öffnen. `MIGRATIONS` unverändert (Zeichen für Zeichen), keine Schemaänderung, keine neue Migration.

**Übrige Änderungen:** `rusqlite = { version = "0.41", features = ["bundled"] }` in `crates/companion-backend/Cargo.toml:35` und `src-tauri/Cargo.toml:23`; `cargo update -p rusqlite` (Lock: rusqlite 0.32.1 → 0.41.1, libsqlite3-sys 0.30.1 → 0.39.1, hashlink 0.9.1 → 0.12.2, neu rsqlite-vfs 0.1.1 und sqlite-wasm-rs 0.5.5, hashbrown 0.14.5 entfällt; daneben schreibt Cargo vier Abhängigkeitskanten bestehender Pakete um (colored → windows-sys 0.59, dlib → libloading 0.8.9), ohne neue Versionen). `RUSTSEC-2026-0459` entfernt aus `deny.toml` (Liste und Kommentar), `stage_supply` in `scripts/gates.sh` (`cargo audit` ohne `--ignore`) und dem Audit-Schritt in `.github/workflows/verify.yml` (Kommentar ebenfalls). `crates/companion-app/Cargo.lock` unverändert (nutzt rusqlite nicht).

**Audit/Deny:** `cargo audit` (ohne `--ignore`): Exit 0, 0 Vulnerabilities, 11 allowed warnings (unmaintained/unsound, unverändert). `grep -rn "RUSTSEC-2026-0459" deny.toml scripts/gates.sh .github/workflows/verify.yml`: kein Treffer. `cargo deny check`: Exit 5 — advisories FAILED, licenses FAILED, bans ok, sources ok; das ist **kein Befund des Bumps**: dieselben Fehler liefert die Basis 42b692f unverändert (Vergleich per `git archive HEAD` in ein Temp-Verzeichnis): `RUSTSEC-2026-0192` (ttf-parser), `RUSTSEC-2026-0370/0371/0372` (zvariant, zbus_names, zvariant_derive, alle unmaintained, nach der letzten deny-Pflege veröffentlicht) und die Lizenz `OFL-1.1 AND Ubuntu-font-1.0` von `epaint_default_fonts 0.37.0`. Neue Lizenz-/Bans-Befunde durch den Bump: keine; die Warnung zu Duplikaten sinkt bei `hashbrown` von 5 auf 4 Einträge, sonst identische Warning-Menge (74 Zeilen vor und nach). Der RUSTSEC-2026-0459-Eintrag war vorher der einzige SQLite-Treffer; er entfällt.

**Gates:** `scripts/gates.sh rust` Exit 0, `scripts/gates.sh win` Exit 0 (clippy `-D warnings` auf `x86_64-pc-windows-gnu`, `--workspace --all-features`, kompiliert src-tauri gegen 0.41). `scripts/gates.sh supply` Exit 5 an `cargo deny check` (vorbestehend, s. o.); `cargo audit` allein Exit 0. Die vier unmaintained-IDs und die Font-Lizenz brauchen eine eigene Entscheidung (Ignore bzw. `licenses.exceptions`), sie gehören nicht in dieses Ticket.

**Status:** resolved (Ticket-Ziel erreicht: gebündeltes SQLite frei von RUSTSEC-2026-0459, Ignores entfernt, Testzahlen gleich). Offen außerhalb des Tickets: die vorbestehenden `cargo deny`-Fehler.

### Nachbesserung (Review, vom Orchestrator umgesetzt)

- **Fehlervertrag:** `run_migrations` wandelt den `i64` jetzt im `query_row`-Callback um und meldet einen negativen Wert als `rusqlite::Error::IntegralValueOutOfRange(0, value)`. Der Text bleibt damit wie unter 0.32 `Integer -1 out of range at index 0` (die erste Fassung meldete eine eigene Meldung). Neuer Test `a_negative_schema_version_keeps_the_range_error`; Mutationsprobe (Index 1 statt 0) rot, zurückgesetzt grün. Storage-Tests 32/32.
- **Versionsangaben:** MSRV der aufgelösten 0.41.1 ist 1.89, das gebündelte SQLite im Lock 3.54.1.
- **Supply-Gate:** Entscheidung des Orchestrators, die vorbestehenden `cargo deny`-Befunde in diesem Ticket zu schließen, weil sein Gate `supply` sonst nie grün wird. `deny.toml` ignoriert RUSTSEC-2026-0192/0370/0371/0372 mit Begründung (unmaintained, nur Linux/BSD-Ziele, nie Windows: `cargo tree --target x86_64-pc-windows-msvc -i <crate>` findet keine der Crates; sie kommen über winit/sctk-adwaita und accesskit_unix aus eframe 0.37). Eine `[[licenses.exceptions]]` erlaubt `OFL-1.1` und `Ubuntu-font-1.0` nur für `epaint_default_fonts` (eingebettete egui-Schriften). `cargo deny check`: advisories, bans, licenses, sources ok.

CHANGELOG-Zeile: - **rusqlite 0.41 (Ticket 07):** `rusqlite` 0.32 → 0.41 (gebündeltes SQLite 3.54.1, `libsqlite3-sys` 0.39.1) in `companion-backend` und `src-tauri`; **Warum:** RUSTSEC-2026-0459 verlangt `libsqlite3-sys >= 0.39`, das erst rusqlite 0.41 mitbringt (0.39 reichte nicht); die Ignores in `deny.toml`, `scripts/gates.sh` und `verify.yml` entfallen, `cargo audit` meldet ohne Ignore 0 Vulnerabilities. Einzige Code-Anpassung: `run_migrations` liest `user_version` als `i64` und meldet negative Werte mit demselben Fehler wie bisher; `MIGRATIONS` und Schema unverändert. `deny.toml` ignoriert vier unmaintained-Befunde aus eframe, die nur Linux/BSD-Ziele betreffen, und erlaubt die Font-Lizenzen der egui-Standardschriften, damit `cargo deny check` wieder grün ist. Gates: Backend-Tests vor/nach identisch, `rust`/`win`/`supply` grün.
