# Release-Profil `opt-level = 3` und optimierte Backend-Tests unter Windows prüfen

Status: resolved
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

## Answer

Geprüft am 2026-12-15 unter Windows 11 (Ryzen 7 7800X3D, rustc 1.99.1 msvc). Zahlen und
Verfahren stehen in `.scratch/perf-10x/REPORT.md`, Abschnitt „Prüfung unter Windows“.

1. **Release-Profil `opt-level = 3`: bleibt.** `detect()` ist mit `"s"` in allen neun Fällen mit
   Ringen 1,8–2,5× langsamer (ohne Rot 1,3–1,7×). Die Exe wächst von 37,1 MB (Build 54, `"s"`)
   auf 50,0 MB (Build 55, `3`) und bleibt damit unter den 55,3 MB von Build 50 (ohne LTO).
   Nicht gemessen: CPU des Prozessbaums im Spiel. Die Mitte (`"s"` und nur das Backend auf `3`)
   wurde nicht gebaut.
2. **`[profile.dev.package.companion-backend] opt-level = 3`: zurückgenommen.** Das
   Backend-Testbinary läuft 1,96 statt 28,85 s, aber sein Neubau nach einer Änderung dauert
   70 statt 27 s. Ein Durchlauf aus Bauen und Testen wird damit langsamer (72 statt 56 s), ein
   gezielter Einzeltest um 43 s je Änderung. `opt-level = 1` (45 s + 10,7 s) und `2`
   (69 s + 1,9 s) sind in der Summe ebenfalls nicht schneller als `0`.

## Comments
