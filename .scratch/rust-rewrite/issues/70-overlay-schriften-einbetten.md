# 70 — Overlay: Schriften im Binary einbetten
Status: resolved
Blocked by: 29, 30, 31, 32
Phase: P3
Type: bug

## Ziel
Das ausgelieferte `companion-overlay.exe` zeichnet mit JetBrains Mono wie das Webview-Overlay, auch auf einem Rechner ohne Quellbaum.

## Herkunft
Fund aus der Nachbesserung von Ticket 30, vom Orchestrator bestätigt: `crates/companion-overlay/src/main.rs:569` (`install_fonts`, seit Ticket 26) liest die Schriftdateien zur Laufzeit von `env!("CARGO_MANIFEST_DIR")/../../ui/assets/fonts`. Im ausgelieferten Binary existiert dieser Pfad nicht; alle Panels fallen dann auf die egui-Standardschrift zurück. Tests und die Linux-Snapshots merken es nicht, weil sie im Quellbaum laufen.

## Lies zuerst
- `crates/companion-overlay/src/main.rs` (`install_fonts`), `src/theme.rs` (`install_fonts_with`, `FontFiles` aus Ticket 30)
- `ui/assets/fonts/` (Dateien, Lizenz), `ui/variants.css`, `ui/loadscreen.html` (@font-face)
- Ticket 30 Answer (Consolas als Systemschrift für das Item-Diff-Panel)

## Schritte
1. JetBrains-Mono-Dateien per `include_bytes!` einbetten; die Lizenzdatei der Schrift liegt dem Paket bei bzw. ist im About/Lizenzhinweis aufgeführt (wie es die alte UI handhabt prüfen).
2. Die Systemschrift (Consolas, Ticket 30) bleibt ein Laufzeit-Lesezugriff aus `%SystemRoot%\Fonts`, ohne Abhängigkeit vom Quellbaum.
3. Den Preview-Szenario-Pfad (`main.rs:188`) prüfen: nur für `--preview` relevant; wenn er im Paket gebraucht wird, ebenfalls einbetten oder dokumentieren.

## Orakel
Test, der `install_fonts` ohne Zugriff auf `ui/assets/fonts` aufruft (z. B. Arbeitsverzeichnis und `CARGO_MANIFEST_DIR`-Pfad unerreichbar) und die Familie `JetBrains Mono` installiert vorfindet. Mutationsprobe: Laufzeit-Lesen zurück → rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh supply`

## Fertig, wenn
- Commit `fix(overlay): embed the overlay fonts in the binary`.

## Grenzen
Keine neuen Schriften; nur die, die die alte UI ausliefert.

## Answer

CHANGELOG-Zeile: - **Overlay-Schriften eingebettet (Ticket 70):** `companion-overlay.exe` trägt JetBrains Mono Regular und Bold (die beiden Gewichte, die die alte UI per `@font-face` ausliefert) per `include_bytes!` im Binary und zeichnet damit auch auf einem Rechner ohne Quellbaum wie das Webview-Overlay; bisher las `install_fonts` die Dateien zur Laufzeit aus `CARGO_MANIFEST_DIR/../../ui/assets/fonts`, im ausgelieferten Binary fielen alle Panels auf die egui-Schrift zurück. Die OFL-Lizenz der Schrift ist im selben Binary eingebettet und wird mit `companion-overlay --licenses` ausgegeben; Consolas für das Item-Wert-Panel bleibt ein Laufzeit-Lesezugriff auf `%SystemRoot%\Fonts`. Die Snapshots bleiben unverändert (dieselben Schriftbytes). **Warum:** das Webview-Overlay wird mit dem Cutover abgelöst, das Binary muss ohne Quellbaum lauffähig sein. **Gates:** `scripts/gates.sh rust`, `win` und `supply` grün.

### Was gebaut wurde

- `crates/companion-overlay/src/theme.rs`: `JETBRAINS_MONO_REGULAR` und `JETBRAINS_MONO_BOLD` (`include_bytes!` auf `ui/assets/fonts/JetBrainsMono-{Regular,Bold}.ttf`, Pfad relativ zur Quelldatei), `bundled_font_files(system_mono)` (ersetzt `read_font_files(dir, …)`; nimmt keinen Pfad, also kann keine Fläche vom Quellbaum abhängen) und `install_overlay_fonts(ctx)` (`install_fonts_with` mit den eingebetteten Dateien plus `read_system_mono()`). `FONT_LICENSE` bettet `JetBrainsMono-OFL.txt` per `include_str!` ein.
- `crates/companion-overlay/src/main.rs`: `install_fonts` mit dem Lesen aus `CARGO_MANIFEST_DIR` entfällt, der Aufruf geht auf `theme::install_overlay_fonts`; neues Flag `--licenses` gibt die Lizenz aus und beendet den Prozess (vor Fenster und Pipe). `CARGO_MANIFEST_DIR` bleibt im Quelltext nur noch an einer Stelle, dem Standardordner von `--preview`.
- `crates/companion-overlay/tests/fonts.rs` (neu, sechs Tests) und `tests/panel_item_diff.rs` (ein Test umgebaut, siehe Abweichungen).

### Befunde

- Schriften der alten UI: `ui/assets/fonts/` enthält genau `JetBrainsMono-Regular.ttf`, `JetBrainsMono-Bold.ttf` und `JetBrainsMono-OFL.txt`. `@font-face` steht in `ui/variants.css` und `ui/loadscreen.html`, beide je Regular und Bold (kein anderes Gewicht, keine andere Familie); `overlay.html` hat keine eigene Regel. Eingebettet ist daher nur dieses Paar, nichts Neues.
- Lizenz in der alten UI: die OFL-Datei liegt neben den Schriften im Ordner `ui`, den Tauri als `frontendDist` (`../ui`) ins Binary der App einbettet; einen About-Dialog oder Lizenzhinweis gibt es nicht, `bundle` in `tauri.conf.json` listet keine Lizenzdateien, und `deny.toml` kennt nur `epaint_default_fonts` (egui-Standardschriften, OFL-1.1 und Ubuntu-font-1.0), nichts zu JetBrains Mono (keine Crate). Umsetzung für das Overlay gleichwertig: der OFL-Text steckt im selben Binary wie die Schrift (die OFL verlangt Copyright-Hinweis und Lizenz bei jeder Kopie, als eigene Datei oder eingebettet), und `--licenses` macht ihn lesbar, damit er nicht nur als Bytes im Binary liegt. `deny.toml` bleibt unverändert.
- Consolas (Ticket 30): unverändert ein Laufzeit-Lesezugriff auf `%SystemRoot%\Fonts\consola.ttf` (`read_system_mono`, nur unter Windows), kein Quellbaum, keine Einbettung (proprietäre Microsoft-Schrift).
- Preview-Pfad (`preview_app`): nur für Entwicklung. Der Standardordner `companion-core/tests/fixtures/scenarios` sind Testdaten und kein Teil des Pakets; der Startweg des Pakets ist `--pipe`. Nicht eingebettet; dokumentiert am Code (Doc-Kommentar von `preview_app`), `--fixtures <dir>` erlaubt eine Vorschau auch ohne Quellbaum.
- Snapshots: unverändert (`git status` ohne Änderung unter `tests/snapshots`), weil die eingebetteten Bytes dieselben Dateien sind, die die Tests bisher aus `ui/assets/fonts` lasen.

### Orakel zuerst (rot, dann grün)

- Rot auf dem alten Laufzeit-Lesen: ein Test, der `read_font_files` mit einem Ordner aufruft, den es auf dem Zielrechner nicht gibt (`/nonexistent-build-machine/…/ui/assets/fonts`, so sieht das ausgelieferte Binary seinen `CARGO_MANIFEST_DIR`), schlug fehl: `regular face missing` (`test result: FAILED. 0 passed; 1 failed`). Der Test wurde danach durch `tests/fonts.rs` ersetzt.
- Grün: `tests/fonts.rs`: `the_bundled_faces_are_the_two_weights_the_old_ui_ships`, `the_system_face_is_taken_from_the_caller_and_an_empty_file_is_no_face`, `the_install_registers_jetbrains_mono_without_reading_any_file` (installiert über `install_overlay_fonts`, liest die `FontDefinitions` zurück: `JetBrainsMono` und `JetBrainsMono-Bold` sind TrueType-Daten, `Monospace` und `Proportional` beginnen mit `JetBrainsMono`, die Bold-Familie und `CssMono` existieren), `the_bold_family_exists_after_the_install`, `the_license_of_the_font_ships_inside_the_binary` (startet das Binary mit `--licenses` aus `/tmp`), `no_source_reads_the_font_folder_at_run_time` (Quellwächter: jede Codezeile in `src/*.rs`, die `assets/fonts` nennt, muss ein `include_bytes!`/`include_str!` sein). Die egui-Familie heißt nicht „JetBrains Mono“; was „installiert“ heißt, sind die Font-Daten `JetBrainsMono`/`JetBrainsMono-Bold` und ihre Einträge in den Familien, so wie `install_fonts_with` sie schon vorher anlegte.
- Ohne Quellbaum: die gebauten Test-Binaries liefen mit umbenanntem Ordner `ui/assets/fonts` und Arbeitsverzeichnis `/tmp` grün (6 von 6).

### Mutationsproben (jeweils rot, zurückgesetzt)

- `bundled_font_files` liest die beiden Dateien wieder per `std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/assets/fonts/…"))`: bei vorhandenem Quellbaum rot im Quellwächter (`theme.rs:216 reads the font folder at run time`), die Verhaltenstests bleiben dort grün (der Pfad existiert ja); bei umbenanntem Ordner rot in vier Tests (Gewichte, Installation, Bold-Familie, Wächter).
- Zurückgesetzt, `theme.rs` danach byte-gleich der geprüften Fassung.

### Abweichungen

1. `theme::read_font_files(dir, system_mono)` ist entfernt (kein Aufrufer mehr im Binary, sonst totes Produktionsprogramm); der Ticket-30-Test `a_missing_font_folder_leaves_the_files_absent_and_the_rest_installable` in `tests/panel_item_diff.rs` prüfte genau diesen Leser und ist ersetzt durch `the_bundled_faces_and_the_system_face_install_together` (eingebettete Dateien plus Systemschrift, Systemschrift führt `CssMono`, Bold-Familie da). Die übrigen Ticket-30-Tests nutzen `FontFiles` und `install_fonts_with` weiter unverändert.
2. Das Flag `--licenses` ist über die Ticket-Schritte hinaus: ohne einen Verweis aus dem Binary selbst würde der Linker einen unbenutzten Lizenztext nicht ins Binary übernehmen; das Flag hält ihn dort und macht ihn lesbar.
3. Die Tests lesen weiter `ui/assets/fonts` aus dem Quellbaum (`install_test_fonts` in den Panel-Tests über `theme::install_fonts`); das sind Tests im Quellbaum, nicht das ausgelieferte Binary, und ändern nichts an den Snapshots.

### Offen

- Unter Windows nicht gesehen: `companion-overlay.exe` auf einem Rechner ohne Quellbaum (nur der Windows-Clippy-Lauf, `gates.sh win`, kompiliert den Pfad).
- `include_bytes!` verweist aus dem Crate hinaus auf `ui/assets/fonts` (Workspace-Wurzel); ein `cargo package` des Crates allein ginge nicht, das Crate wird aber nicht veröffentlicht.
- Ein About- oder Lizenzdialog der neuen App (Dioxus-Shell) steht aus; der OFL-Text ist dort bei Bedarf über `theme::FONT_LICENSE` oder die Datei in `ui/assets/fonts` verfügbar.

### Nachbesserung (Review)

Der Quellwächter `no_source_reads_the_font_folder_at_run_time` prüfte zeilenweise und hätte eine mehrzeilige Einbettung (`include_bytes!(` und Pfad in der nächsten Zeile) abgelehnt; jetzt entfernt `font_folder_reads` Kommentare und verlangt für jede Nennung von `assets/fonts` (auch als `assets\fonts` und als `assets\\fonts` in gewöhnlichen Zeichenketten), dass sie in der Argumentliste eines `include_bytes!`/`include_str!` steht, gleich über wie viele Zeilen; drei Tests des Wächters selbst (`the_guard_accepts_an_include_however_it_is_laid_out`, `the_guard_ignores_comments_but_not_strings_that_look_like_them`, `the_guard_rejects_the_old_runtime_reader`) belegen, dass die mehrzeilige Einbettung besteht und der alte Laufzeit-Leser (ein- und mehrzeilig) durchfällt; Mutationsprobe: Laufzeit-Lesen in `theme.rs` zurück → Wächter rot (`theme.rs … on line(s) [223]`), zurückgesetzt.

### Gates

`scripts/gates.sh rust` (Exit 0, inkl. fmt, clippy `-D warnings`, alle Tests der vier Crates und `companion-app`), `scripts/gates.sh win` (Exit 0), `scripts/gates.sh supply` (Exit 0, `cargo deny check` und `cargo audit`, elf erlaubte Warnungen wie zuvor).
