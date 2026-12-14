# Release-Profil `opt-level = 3` und optimierte Backend-Tests unter Windows prüfen

Status: ready-for-agent
Type: task

Zwei Build-Änderungen vom 2026-12-14 sind nur unter Linux gemessen (Bericht:
`.scratch/perf-10x/REPORT.md`). Prüfe, ob die Änderungen und ihre Annahmen stimmen.
**Hält eine davon nicht, nimm die betreffende Änderung zurück**, schreib einen
CHANGELOG-Eintrag (Was/Warum, Gates) und trag die Begründung unter `## Answer` ein.

## Zu prüfen

1. `crates/companion-app/Cargo.toml`, `[profile.release] opt-level = 3`:
   - Bauen beide Profile unter Windows (`npm run live:build` bzw. `cargo build --release`) und
     ist `detect()` mit `3` wirklich schneller? Harness:
     `cargo test --release -p companion-backend --lib bench_detect -- --ignored --nocapture`,
     Profile per `CARGO_PROFILE_RELEASE_OPT_LEVEL=s|3`, `CARGO_PROFILE_RELEASE_LTO=fat`,
     `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`.
   - Exe-Größe beider Profile vergleichen; ist der Zuwachs vertretbar?
   - Optional: CPU des Prozessbaums im Spiel mit Jungle-Tracker (`scripts/perf/desktop.mjs`,
     `docs/MEASURING.md`).
   - Zurücknehmen, wenn der Gewinn unter Windows nicht messbar ist oder die Exe unverhältnismäßig
     wächst. Mögliche Mitte: `"s"` behalten und nur `[profile.release.package.companion-backend]
     opt-level = 3`.
2. Wurzel-`Cargo.toml`, `[profile.dev.package.companion-backend] opt-level = 3`:
   - Wird `cargo test --workspace` (CI-Job `windows`) spürbar schneller, ohne dass der
     inkrementelle Build zu sehr leidet? Zurücknehmen, wenn nicht.

## Comments
