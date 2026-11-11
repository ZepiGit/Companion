# 03 — Cargo-Workspace an der Repo-Wurzel
Status: claimed
Blocked by: 01
Phase: P0
Type: task

## Ziel
Das Repo hat einen Cargo-Workspace an der Wurzel mit `src-tauri` als erstem Mitglied; Lockfile, Patch, Profil, Toolchain-Pin und `deny.toml` liegen dort.

## Lies zuerst
- `src-tauri/Cargo.toml`, `src-tauri/deny.toml`, `src-tauri/rust-toolchain.toml`
- `.github/workflows/verify.yml`, `scripts/launch-latest.ps1`, `.gitignore`
- `grep -rn "src-tauri/target\|src-tauri\\\\target\|Cargo.lock" --include=*.ps1 --include=*.mjs --include=*.cjs --include=*.js --include=*.yml --include=*.md --include=*.json . --exclude-dir=node_modules --exclude-dir=.scratch`

## Ändere/Erzeuge
- `Cargo.toml` (neu, Workspace-Wurzel)
- `git mv src-tauri/Cargo.lock Cargo.lock`, `git mv src-tauri/rust-toolchain.toml rust-toolchain.toml`, `git mv src-tauri/deny.toml deny.toml`
- `src-tauri/Cargo.toml` (`[patch.crates-io]` und `[profile.release]` entfernen; `repository` setzen)
- `.gitignore` (`/target/` ergänzen), `.github/workflows/verify.yml`, `scripts/launch-latest.ps1`, `CLAUDE.md` (nur Pfade), `CHANGELOG.md`

## Schritte
1. Wurzel-`Cargo.toml`:
```toml
[workspace]
resolver = "2"
members = ["src-tauri"]

[workspace.package]
edition = "2021"
license = "MIT"
repository = "https://github.com/ZepiGit/Companion"

# plist 1.9.0 pulls in quick-xml 0.39.x and therefore RUSTSEC-2026-0194/0195.
# Upstream 1.10.0 already uses quick-xml 0.41 but is not yet on crates.io. Pinning
# the exact upstream commit keeps the supply-chain pin reproducible.
[patch.crates-io]
plist = { git = "https://github.com/ebarnard/rust-plist.git", rev = "2881e175b61f159a8a958765168733c0d5abe641" }

[profile.release]
strip = true
lto = true
codegen-units = 1
opt-level = "s"   # I/O-bound: optimize for size over CPU throughput (smaller binary)
```
2. Verschiebe die drei Dateien mit `git mv`. Entferne `[patch.crates-io]` und `[profile.release]` aus `src-tauri/Cargo.toml` (Cargo liest beide nur an der Workspace-Wurzel). Setze dort `repository = "https://github.com/ZepiGit/Companion"`.
3. `cargo metadata --locked --format-version 1 > /dev/null` an der Wurzel muss ohne Änderung am Lockfile durchlaufen. Meldet Cargo, dass das Lockfile aktualisiert werden muss, lies die Meldung und halte an (`Status: blocked`).
4. `verify.yml`: Der Job `supply-chain` läuft an der Wurzel (`working-directory` entfernen). Die cargo-Schritte im Job `windows` laufen an der Wurzel mit `--workspace`. Der Kommentar zum Toolchain-Pin nennt `rust-toolchain.toml` an der Wurzel.
5. `scripts/launch-latest.ps1`: Das Skript sucht die exe unter `src-tauri\target\…`. Ergänze `target\…` an der Repo-Wurzel als ersten Suchort und behalte den alten Pfad als zweiten.
6. Passe jeden weiteren Treffer aus dem `grep` an, der auf `src-tauri/target` oder `src-tauri/Cargo.lock` zeigt. Dokumente unter `docs/archive/` bleiben, wie sie sind.
7. `.gitignore`: Zeile `/target/` unter „Rust / Cargo".

## Orakel
- `git diff -M --stat HEAD` zeigt die drei Dateien als Rename; `Cargo.lock` mit 100 % Ähnlichkeit.
- `scripts/gates.sh rust`, `win`, `supply` grün von der Wurzel aus.
- Mutationsprobe: setze in der Wurzel-`Cargo.toml` den `rev` des plist-Patches auf einen falschen Wert, sieh `cargo metadata --locked` scheitern, stelle den Wert wieder her.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh supply && scripts/gates.sh js`

## Fertig, wenn
- `cargo metadata --locked` läuft an der Wurzel und in `src-tauri/`.
- `python3 -c "import yaml; yaml.safe_load(open('.github/workflows/verify.yml'))"` läuft.
- Commit `chore: move to a cargo workspace at the repo root`, CHANGELOG ergänzt.

## Grenzen
Keine Versionsänderung an Dependencies. Kein Quellcode unter `src-tauri/src/`.

## Answer
