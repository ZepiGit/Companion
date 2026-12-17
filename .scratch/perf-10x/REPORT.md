# Perf-10x: Release-Profil der Exe und optimierte Backend-Tests

Stand: 2026-12-15. Anlass: Michel hörte von einem „10× schneller“-Potenzial und bat um die
Suche. Ergebnis: Im ausgelieferten Programm gibt es kein einzelnes 10×. Zwei Build-Einstellungen
wurden geändert und auf Michels Freigabe vom 2026-12-14 gepusht, zunächst nur unter Linux
gemessen. Die Prüfung unter Windows vom 2026-12-15 steht unten: Änderung A bleibt, Änderung B
ist zurückgenommen (`issues/01-…`, `resolved`).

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

Nicht gemessen: Frametime im Spiel, Windows-CPU (PresentMon/Prozessbaum). Die Exe-Größe steht
unter „Prüfung unter Windows“.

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

## Prüfung unter Windows (2026-12-15)

Windows 11, Ryzen 7 7800X3D, rustc 1.99.1 (msvc). Ergebnis: Änderung A bleibt, Änderung B ist
zurückgenommen.

**A, `detect()`** (`bench_detect`, LTO fat, 1 CGU, 300 Bilder je Fall, Minimum aus vier Läufen
mit `"s"` und drei mit `3`, nicht auf einen Kern gebunden):

| Ausschnitt / Szene | `"s"` | `3` | Faktor |
|---|---|---|---|
| 280 px, 2 Ringe | 1135 µs | 505 µs | 2,25 |
| 280 px, 8 Ringe | 2291 µs | 1079 µs | 2,12 |
| 280 px, 8 Ringe + Rot | 2394 µs | 1122 µs | 2,13 |
| 340 px, 2 Ringe | 1796 µs | 749 µs | 2,40 |
| 340 px, 8 Ringe | 3124 µs | 1693 µs | 1,85 |
| 340 px, 8 Ringe + Rot | 3196 µs | 1771 µs | 1,80 |
| 420 px, 2 Ringe | 2581 µs | 1042 µs | 2,48 |
| 420 px, 8 Ringe | 5088 µs | 2315 µs | 2,20 |
| 420 px, 8 Ringe + Rot | 5282 µs | 2459 µs | 2,15 |
| ohne Rot (280 / 340 / 420 px) | 52 / 82 / 114 µs | 39 / 49 / 75 µs | 1,33–1,69 |

**A, Exe-Größe** (`target/release`, beide mit fat LTO, 1 CGU, strip): Build 54 mit `"s"`
37,13 MB, Build 55 mit `3` 50,04 MB (+35 %). Zwischen beiden Builds liegen auch
Quelltextänderungen; die Builds 52–54 mit `"s"` streuen aber nur zwischen 37,01 und 37,19 MB.
Build 50 (ohne LTO, `3`) hatte 55,28 MB. Nicht gemessen: CPU im Spiel, Frametime.

**B, Backend-Testbinary** (`cargo test -p companion-backend --lib`, 866 Tests; Neubau nach
`touch src/lib.rs`):

| `opt-level` des Backends | Neubau | Testlauf | Summe |
|---|---|---|---|
| `0` | 26,8 s | 28,85 s | 55,7 s |
| `1` | 44,9 s | 10,72 s | 55,6 s |
| `2` | 69 s | 1,92 s | 71 s |
| `3` | 70 s | 1,96 s | 72 s |

Der Testlauf gewinnt 27 s, der Neubau verliert 43 s. Wer einen einzelnen Test wiederholt, zahlt
nur den Neubau. Annahme B2 („der langsamere inkrementelle Build ist den Gewinn wert“) hält unter
Windows nicht; der Profil-Eintrag ist aus der Wurzel-`Cargo.toml` entfernt.

## Nicht übernommen

Web-Vorschau und Playwright laufen gegen ein Debug-wasm (`scripts/next-build.mjs` ohne
`--release`); nativ ist das Rendern der ganzen App ≈ 6,3× langsamer im Debug-Build (31–35 ms gegen
5,0 ms). Michels Entscheidung: die Vorschau dient nur Tests, bleibt unverändert.
