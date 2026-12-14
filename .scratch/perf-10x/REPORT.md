# Perf-10x: Release-Profil der Exe und optimierte Backend-Tests

Stand: 2026-12-14. Anlass: Michel hörte von einem „10× schneller“-Potenzial und bat um die
Suche. Ergebnis: Im ausgelieferten Programm gibt es kein einzelnes 10×. Zwei Build-Einstellungen
wurden geändert, auf Michels Freigabe vom 2026-12-14 gepusht, **aber nur unter Linux gemessen**.

> **Hinweis an alle Agents:** Bitte prüfen, ob die Änderungen und die Annahmen unten stimmen
> (vor allem unter Windows, siehe `issues/01-…`). Hält eine davon nicht, die betreffende
> Änderung zurücknehmen, einen CHANGELOG-Eintrag dazu schreiben und das Ticket mit der
> Begründung auf `resolved` setzen.

## Änderung A: `opt-level = 3` statt `"s"` für die ausgelieferte Exe

Datei: `crates/companion-app/Cargo.toml`, `[profile.release]` (LTO fat, 1 CGU, strip bleiben).
Vorher seit Commit 29f1f34 (2026-12-12) `opt-level = "s"`.

Annahmen:
1. Bei `opt-level = "s"` schaltet rustc die Schleifen- und SLP-Vektorisierung ab (nur bei 2/3 an).
2. Die Bildschleifen des Jungle-Trackers (`jungle_vision.rs`, `Detector::detect`, 6 Hz) laufen
   dadurch messbar langsamer; das Release-Profil der App erreicht sie, weil die Exe das Backend
   im Prozess enthält.
3. Die größere Exe ist den Preis wert (Größe unter Windows nicht gemessen; L5 im
   Perf-Hillclimb-Bericht: opt 3 + fat LTO = 46,25 MB).

Messung (Linux-VM, 4 Kerne, LTO fat, 1 CGU, beide Profile per `CARGO_PROFILE_RELEASE_*`,
Minimum aus 5 Läufen auf einem Kern; Harness `jungle_vision::tests::bench_detect`):

| Ausschnitt / Szene | `"s"` | `3` | Faktor |
|---|---|---|---|
| 280 px, 2 Ringe | 1113 µs | 487 µs | 2,28 |
| 280 px, 8 Ringe | 2208 µs | 1047 µs | 2,11 |
| 340 px, 8 Ringe + Rot | 3290 µs | 1638 µs | 2,01 |
| 420 px, 8 Ringe | 4917 µs | 2409 µs | 2,04 |
| ohne Rot (früher Ausstieg) | 42–65 µs | 37–57 µs | 1,13 |

Maske + Morphologie allein: 4–6× langsamer bei `"s"`. Callgrind (opt 3): die Ringsuche
(`annulus_centers`) ist ≈ 85 % von `detect()`, `score_and_assign` ≈ 3 %.
Overlay-Frame (egui headless, Harness `companion-overlay/tests/bench_frames.rs`): 15–60 µs je
Frame, `"s"` nur ≈ 10–15 % langsamer — dort entscheidet das Profil wenig.

Nicht gemessen: Exe-Größe, Frametime im Spiel, Windows-CPU (PresentMon/Prozessbaum).

## Änderung B: Backend im Dev-/Test-Build optimiert

Datei: Wurzel-`Cargo.toml`, `[profile.dev.package.companion-backend] opt-level = 3`.
Betrifft nur Dev- und Test-Builds des Wurzel-Workspace, nicht die Exe.

Annahmen:
1. Die Laufzeit von `cargo test --workspace` wird von zwei Tests im unoptimierten Build bestimmt:
   `ring_search_matches_frozen_reference_on_random_masks` (25,7 s → 0,8 s optimiert) und
   `…_on_fixtures` (11,7 s → 0,34 s).
2. Der langsamere inkrementelle Build des Backend-Crates und das schlechtere Debuggen darin
   sind den Gewinn wert.

Messung (Linux): Backend-Lib-Testbinary 29,75 s → 3,63 s (8,2×), ganzer
`cargo test --workspace`-Lauf 64 s → 33 s. Alle Tests grün bis auf
`companion-overlay/tests/callouts.rs::recorded_clips_answer_only_their_own_text_and_stay_in_their_folder`,
der unter Linux auch ohne die Änderung scheitert (Windows-Pfad `C:\evil.wav`).

## Nicht übernommen

Web-Vorschau und Playwright laufen gegen ein Debug-wasm (`scripts/next-build.mjs` ohne
`--release`); nativ ist das Rendern der ganzen App ≈ 6,3× langsamer im Debug-Build (31–35 ms gegen
5,0 ms). Michels Entscheidung: die Vorschau dient nur Tests, bleibt unverändert.
