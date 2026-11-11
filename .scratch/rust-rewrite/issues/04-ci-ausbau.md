# 04 — CI: Linux-Core-Job, Native-Smoke-Job, Cache, Artefakte
Status: ready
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
