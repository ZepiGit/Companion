# Repository Guidelines

Alle Regeln, Befehle, Architektur- und Konventionshinweise stehen in **`CLAUDE.md`** (gilt für
jeden Coding-Agent, nicht nur Claude). Bitte dort lesen, bevor du etwas änderst.

Kurzfassung der nicht verhandelbaren Punkte:

- Strikt read-only gegenüber dem League-Client und dem Spiel (Vanguard-Sicherheit).
  Ausnahmen als nutzerausgelöste Opt-ins: `import_runes`/`import_spells` (LCU-Write) und
  `set_borderless_windowed` (schreibt `game.cfg`) — siehe `docs/DECISIONS.md` D-01.
- Jede Änderung wird verifiziert: `npm run verify` (Frontend) und `cargo check` / `cargo test` /
  `cargo clippy --all-targets --all-features -- -D warnings` / `cargo fmt --all -- --check`
  (Backend, beide Workspaces: erst der Wurzel-Workspace und
  `cd crates/companion-app && cargo fmt --all && cargo clippy --all-targets --all-features -- -D warnings && cargo test`).
- Nichts wird nach GitHub gepusht ohne Freigabe von Michel.
