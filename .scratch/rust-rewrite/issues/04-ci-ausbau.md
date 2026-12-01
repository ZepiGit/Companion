# 04 — CI: Linux-Core-Job, Native-Smoke-Job, Cache, Artefakte
Status: resolved
Blocked by: 03, 08, 09
Phase: P0
Type: task

## Ziel
`verify.yml` prüft die neuen Crates auf Linux, baut beide exe auf Windows, fährt deren Selbsttests und lädt sie als Artefakt hoch.

## Lies zuerst
- `.github/workflows/verify.yml`, `scripts/gates.sh`
- Die Selbsttest-Aufrufe aus den Answers der Tickets 08 und 09.
- Doku der Actions `Swatinem/rust-cache` und `actions/upload-artifact`: lies Tag und Commit-SHA über `https://api.github.com/repos/<owner>/<repo>/tags`.

## Ändere/Erzeuge
- `.github/workflows/verify.yml`, `CHANGELOG.md`

## Schritte
1. Neuer Job `linux-core` (ubuntu-latest, 30 min): checkout, `sudo apt-get install -y mesa-vulkan-drivers`, `rustup toolchain install 1.99.1 --profile minimal --component clippy,rustfmt`, `scripts/gates.sh rust`.
2. Neuer Job `native-smoke` (windows-latest, 40 min): checkout, Toolchain, `cargo build --locked --release -p companion-overlay -p companion-app`, dann die Selbsttests aus 08 und 09, dann `actions/upload-artifact` mit beiden exe (Name `companion-<sha>`).
3. Rust-Cache in allen cargo-Jobs.
4. Jede Action ist per Commit-SHA gepinnt, mit dem Tag als Kommentar — so wie die bestehenden Zeilen.
5. `permissions: contents: read` bleibt.

## Orakel
`python3 -c "import yaml; yaml.safe_load(open('.github/workflows/verify.yml'))"` läuft; jede `uses:`-Zeile trägt einen 40-stelligen SHA (`grep -n "uses:" .github/workflows/verify.yml`).

## Gates
`scripts/gates.sh rust`; YAML-Parse wie oben.

## Fertig, wenn
- Beide Jobs stehen im Workflow, alle Actions sind SHA-gepinnt.
- Unter `## Answer` steht „Offen bis Push: erster Lauf der Jobs `linux-core` und `native-smoke`".
- Commit `ci: add linux core gates and native smoke jobs`.

## Grenzen
Der bestehende Job `windows` behält seine Schritte.

## Answer

### Nachbesserung (Review-Fixes nach dem Rebase auf rewrite/p0-fundament @ f9d1973)

- **Mangel 1 (native-smoke baut companion-app nach dem falschen Layout):** Nach dem Merge von Ticket 09 waren exe-Name (`companion-app.exe`) und die Smoke-Aufrufe (`--smoke`, `--smoke --remote-debugging-port=9222` wie im Ticket-09-Answer) bereits passend; falsch waren die Pfade — ohne `--target` legt cargo beide exes nach `target/release/`, nicht nach `target/x86_64-pc-windows-msvc/release/`, und ein Build über `--manifest-path crates/companion-app/Cargo.toml` aus dem Repo-Root liest die crate-eigene `.cargo/config.toml` nicht (Cargo löst Config vom Arbeitsverzeichnis auf, nicht vom Manifest-Pfad; empirisch belegt mit cargo 1.99.1: der Root-Build erzeugte `crates/companion-app/target/`, der Crate-Dir-Build schreibt ins Root-`target/`), womit die Redirect-Config des Crates wirkungslos wäre und ein zweiter Target-Baum entstünde. Fix wie in gates.sh (`stage_rust`/`stage_win`, Ticket-09-Answer „aus seinem eigenen Verzeichnis"): Overlay-Build aus dem Root, Shell-Build mit `working-directory: crates/companion-app`, beide mit `--target x86_64-pc-windows-msvc` (Konvention wie `stage_win`/Ticket 08) — dann landen beide exes im Root-`target/x86_64-pc-windows-msvc/release/`, genau dort, wo die Smoke-Schritte und das Artefakt lesen; die falsche Kommentar-Begründung (target-dir-Umleitung beim Manifest-Path-Build) ist korrigiert.
- **Mangel 2 (supply-chain: Toolchain-Install und Rust-Cache):** Beide Schritte bleiben unverändert, sie sind korrekt ausgeprägt — Toolchain 1.99.1 entspricht dem Pin in `rust-toolchain.toml`, und `Swatinem/rust-cache` ohne `workspaces`-Input nutzt den Workspace `.`, dessen `Cargo.lock` laut Quelltext des gepinnten SHA d1527c8f (`src/config.ts`: `cargo_lock = path.join(workspace.root, "Cargo.lock")` geht in den Key ein) den Cache-Key bildet; `cargo deny check`/`cargo audit` laufen im Root-Workspace. Dabei verifiziert: rust-cache löst das Target im `workspaces`-Input relativ zum jeweiligen Workspace-Root auf (`target = path.join(root, target)`), daher ist auch der native-smoke-Eintrag `crates/companion-app -> ../../target` korrekt und zeigt wie die crate-eigene config auf den Root-`target/`.
- **Mangel 3 (CHANGELOG.md):** wie abgesprochen nicht angefasst — die Zeile trägt der Orchestrator ein.
- **Nebenbefund:** Der Rebase auf f9d1973 hob einen `cargo fmt`-Verstoß aus bfadac5 (Ticket-23-Fix, `crates/companion-ipc/tests/protocol.rs:315`) auf rewrite/t04, wodurch `gates.sh rust` am Base rot war; als eigener Commit `style: rustfmt the ipc window-message test` (f68d2ec) auf t04 behoben — p0-fundament ist an der Quelle weiterhin rot und sollte den Hunk dort ebenfalls bekommen.

### CHANGELOG-Zeile

- **CI-Ausbau (Ticket 04):** die Jobs `linux-core` und `native-smoke` laufen in `verify.yml`, native-smoke baut `companion-app` aus seinem eigenen Verzeichnis mit `--target x86_64-pc-windows-msvc` (die crate-eigene `.cargo/config.toml` greift sonst nicht) und smoke-testet die exe mit `--smoke` beziehungsweise `--smoke --remote-debugging-port=9222`; `supply-chain` bekommt Toolchain-Install und Rust-Cache. **Warum:** die Selbsttests aus Ticket 08/09 brauchen echte CI-Läufe. **Gates:** YAML-Validierung und `gates.sh rust`/`js` grün; die neuen Jobs laufen erst im ersten Windows/CI-Push (Offen bis Push).
