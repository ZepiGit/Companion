# 03 — Cargo-Workspace an der Repo-Wurzel
Status: resolved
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

Abgeschlossen vom Orchestrator, nachdem der Worker zweimal an der Concurrency-Grenze starb. Die Dateiänderungen stammen vom ersten Worker-Lauf und wurden hier nur verifiziert und um die CLAUDE.md-Pfadkorrekturen ergänzt.

### Geprüft

- `cargo metadata --locked` an der Worktree-Wurzel und in `src-tauri/`: beide ohne Änderung am Lockfile (Exit 0).
- `git diff -M --stat HEAD`: `src-tauri/Cargo.lock => Cargo.lock` und `src-tauri/rust-toolchain.toml => rust-toolchain.toml` als Rename mit 0 geänderten Zeilen (100 % Ähnlichkeit), `src-tauri/deny.toml => deny.toml` als Rename mit 2 geänderten Zeilen (nur der Pfadkommentar).
- `python3 -c "import yaml; yaml.safe_load(open('.github/workflows/verify.yml'))"` → `YAML_OK`.
- grep-Schritt 6: `docs/reference/TESTING_STRATEGY.md` und `tools/augment-probe/run.ps1` nannten `src-tauri\target`; beide auf `target\` an der Wurzel umgestellt, alter Pfad als Fallback behalten (`launch-latest.ps1`). `docs/archive/` unangetastet.

### CLAUDE.md, nur Pfade (grep-Belege)

- `CLAUDE.md:40` lautete `# Backend (src-tauri/)` über den cargo-Befehlen; cargo läuft seit dem Workspace an der Wurzel → `# Backend (Cargo-Workspace an der Repo-Wurzel; Quellcode in src-tauri/src/)`.
- `CLAUDE.md:51` lautete `` `cargo test <name>` aus `src-tauri/` `` → `` `cargo test <name>` an der Repo-Wurzel ``.

### Gates (Worktree, Exit-Codes)

- `scripts/gates.sh rust` → 0
- `scripts/gates.sh win` → 0 (clippy `--target x86_64-pc-windows-gnu --workspace`, 7,74 s, warm)
- `scripts/gates.sh supply` → 0 (`advisories ok, bans ok, licenses ok, sources ok`; `cargo audit`: 7 erlaubte Warnungen, 0 Fehler)
- `scripts/gates.sh js` → 0 (`tests 709, pass 709, fail 0`)

### Mutationsprobe

`rev` des plist-Patches in der Wurzel-`Cargo.toml` auf `1111111111111111111111111111111111111111` gesetzt, `CARGO_NET_OFFLINE=true cargo metadata --locked` → Exit 101, `revspec '…' not found`. Wert wiederhergestellt, `git diff Cargo.toml` leer. Der erste Versuch mit `000…0` scheiterte ebenfalls, aber an einem Netzwerkfehler beim Fetch; der Offline-Lauf belegt die Lockfile-Prüfung selbst.

### Abweichungen

Keine inhaltlichen. `CHANGELOG.md` bleibt unberührt (Parallelbetrieb: Eintrag steht hier als CHANGELOG-Zeile, der Orchestrator trägt ihn beim Mergen ein).

CHANGELOG-Zeile: - **Cargo-Workspace an der Repo-Wurzel:** Lockfile, deny.toml, Toolchain-Pin und der plist-Patch liegen an der Wurzel, `src-tauri` ist das erste Mitglied; cargo-Befehle laufen an der Wurzel, `src-tauri\target` bleibt als Fallback in den Start-Skripten. Warum: die neuen Crates brauchen einen gemeinsamen Workspace. Gates: `scripts/gates.sh rust`, `win`, `supply`, `js` grün.
