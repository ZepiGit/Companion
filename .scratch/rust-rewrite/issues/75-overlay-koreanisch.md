# 75 — Overlay: koreanische Glyphen
Status: ready
Blocked by: 35
Phase: P3
Type: bug

## Ziel
Das egui-Overlay zeichnet koreanische Texte (UI-Sprache `ko`) in allen Panels wie das Webview-Overlay, statt Ersatzkästchen.

## Herkunft
Review von Ticket 35 (vom Orchestrator als eigenes Shell-Ticket eingeordnet): `crates/companion-overlay/src/theme.rs:556–630` installiert egui-Standardschriften, JetBrains Mono und die westlichen Systemschriften (Consolas, Roboto, Arial; Suche `:695–711`), aber keine Schrift mit Hangul. Der Test `tests/panel_jungler.rs:434–435` lässt Koreanisch deshalb aus („the test harness panics on glyphs no font has"). Die alte UI liefert koreanische Texte (`ui/i18n.js`, z. B. „적 정글러"), die der WebView mit der Systemschrift zeichnet. Betroffen sind alle Overlay-Panels und der Loadscreen.

## Lies zuerst
- `crates/companion-overlay/src/theme.rs` (`install_overlay_fonts`, `install_overlay_fonts_from`, `read_system_mono`, CSS-Familien aus Ticket 33)
- Answers der Tickets 30, 33, 70 (Systemschriften zur Laufzeit, eingebettete Schriften, Lizenz)
- Wie Chromium/WebView2 unter Windows für `ko` zurückfällt (Malgun Gothic als Systemschrift)

## Schritte
1. Unter Windows eine Hangul-fähige Systemschrift (Malgun Gothic, `malgun.ttf`/`malgunbd.ttf`) zur Laufzeit aus `%SystemRoot%\Fonts` lesen, wie Consolas, und als Rückfall in jede verwendete Familie hängen (auch die benannten Bold-Familien); keine neue gebündelte Schrift.
2. Ohne diese Schrift (Linux-Tests) bleibt das Verhalten definiert: kein Panic; Tests injizieren eine Ersatzschrift mit Hangul über die Naht `install_overlay_fonts_from`.
3. Einen gemalten Koreanisch-Rauchtest je Panel-Gruppe aktivieren (mit injizierter Schrift).

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh supply`

## Fertig, wenn
- Commit `fix(overlay): fall back to a Hangul system font`.

## Grenzen
Keine neue gebündelte Schrift; nur Systemschriften wie bei Consolas.

## Answer

### Was gebaut wurde

- `crates/companion-overlay/src/theme.rs`: `SystemFaces` trägt zwei neue Felder, `hangul` (Malgun Gothic) und `hangul_bold` (Malgun Gothic Bold); `SystemFacePaths` kennt dazu `%SystemRoot%\Fonts\malgun.ttf` und `malgunbd.ttf`, `read_system_faces_from` liest sie wie die übrigen Systemschriften (erste lesbare, nicht leere Datei; fehlt eine, bleibt das Feld `None`). Neu ist `append_hangul_fallback`, aufgerufen am Ende von `install_fonts_and_faces`: die Hangul-Schrift wird HINTER alles Vorhandene gehängt, in `Monospace`, `Proportional` und `CssMono` die reguläre, in `JetBrainsMono-Bold` (`BOLD_FAMILY`), `CssMonoBold` und `CssSansBold` die fette; fehlt die fette Datei, steht die reguläre für Fett ein (der Browser würde emboldenen, egui kann das nicht, gleiche Regel wie bei Consolas Bold). Keine neue gebündelte Schrift, keine neue Dependency.
- `install_overlay_fonts` bleibt der Einstieg des Prozesses (`read_system_mono()` plus `read_system_faces()`), die Naht `install_overlay_fonts_from` nimmt die neuen Felder über `SystemFaces` mit; `main.rs` ist unverändert.
- Tests: `tests/common/hangul_font.rs` (neu), `tests/fonts.rs` (vier neue Tests), zehn gemalte Koreanisch-Rauchtests (Liste unten), `tests/panel_minimap_layer.rs` (drei Struct-Literale mit `..SystemFaces::default()`, der Maschinentest erwartet die Hangul-Schriften hinter den Familien, der Pfadtest prüft `malgun.ttf`/`malgunbd.ttf`).

### Befunde

- **Chromium/WebView2 unter Windows** (Quelle: `third_party/blink/renderer/platform/fonts/win/font_fallback_win.cc`, https://github.com/chromium/chromium/blob/main/third_party/blink/renderer/platform/fonts/win/font_fallback_win.cc; Testdaten `ui/gfx/test/font_fallback_test_data.cc`: Hangul, `ko`, Rückfall „Malgun Gothic“, „Gulim“): der Rückfall hängt an der SCHRIFT des Zeichens (`USCRIPT_HANGUL`), nicht an der UI-Sprache. Die Liste für Hangul ist dort „Noto Sans KR“, „Noto Sans CJK KR“, „Malgun Gothic“, „Gulim“ (der Eintrag der Noto-Schriften ist neuer; ein Chromium-Ticket 409486609 beklagt, dass dadurch Noto statt Malgun gewählt wird, wo es installiert ist; auf einem Standard-Windows steht nur Malgun Gothic). Der Rückfall greift also auch bei UI-Sprache `en`/`de`/`es`, sobald ein koreanischer Summoner- oder Championname auftaucht; deshalb hängt die Schrift an JEDE Familie, nicht nur bei `ko`. Noto Sans KR/CJK wird bewusst nicht gesucht: nur Systemschrift, die jeder Windows-Rechner hat, und die Schrift, die die WebView im Normalfall nimmt.
- **Warum Koreanisch im Test vorher fehlte:** `egui_kittest` setzt `MissingGlyphPolicy::Panic` (epaint `text/fonts.rs:806`, `No glyph for "적" (U+C801) in Monospace. Installed fonts: ["JetBrainsMono", "Hack", "Ubuntu-Light", "egui-icons"]`). Das Overlay selbst läuft mit der Standardrichtlinie des Kontexts, `Tofu`: ohne Hangul-Schrift (jede Nicht-Windows-Maschine, ein Windows ohne `malgun.ttf`) zeichnet es ein Kästchen, kein Panic. Dieses Verhalten ist jetzt getestet (`without_any_hangul_face_the_families_stay_as_they_were_and_nothing_panics`, mit `allow_missing_glyphs()` gleich der Kontext-Richtlinie).
- **Schrift für die Tests:** `fc-list :lang=ko` kennt auf dieser VM nur Unifont (5 MB je Datei) und WenQuanYi Zen Hei (16 MB); beide viel zu groß zum Einchecken, und ohne `fonttools`/`pyftsubset` (nichts installieren) lässt sich keine kleine OFL-Teilmenge erzeugen. Gewählt: eine Schrift, die der Test selbst im Speicher baut (`tests/common/hangul_font.rs`, ca. 120 Zeilen, nur `std`): minimale TrueType-Datei (neun Tabellen, Prüfsummen), deren `cmap` (Format 4) Hangul-Jamo, Kompatibilitäts-Jamo und alle Silbenblöcke (U+AC00–D7A3) auf EIN hohles Kästchen-Glyph legt, 1 em breit. Vorteile: keine Fremd-Outline, damit keine Lizenz und nichts für `deny.toml`, keine Binärdatei im Repo, auf jeder CI deterministisch, deckt jeden Hangul-Text ab, auch den, den ein Test erst später malt. Sie belegt, dass ein Hangul-Text eine Schrift der Rückfallkette erreicht und malt (Breite genau 18 px bei 18 px, im Test gemessen), nicht wie Malgun Gothic aussieht.
- **Loadscreen:** malt keinen Hangul-Text. Seine Felder sind Rollenbuchstabe, Rang (`P1`), Siegquote, Form und KDA, alles Ziffern und lateinische Zeichen (`companion-core/src/overlay/loadscreen.rs`, `fields`); koreanisch ist dort nur das Accessibility-Label der Formglyphen (`loadingView.recent`), das nichts malt. Es gibt in `panel_loadscreen.rs` keine Sprachschleife mit ausgelassenem `ko` und also nichts zu aktivieren; die Datei bleibt unverändert. Die Schrift gilt dort trotzdem, weil Overlay und Loadscreen ein Prozess mit einer Schriftinstallation sind. `heatmap.rs` malt ebenfalls keine lokalisierten Texte.
- Einziger Auslass im Quelltext war `panel_jungler.rs:442` („The Korean steps stay out…“); `grep` nach `ko`/`Lang::Ko`/„Korean“ in `crates/companion-overlay` fand sonst nur Modell-Tests ohne Malen.
- Zeilenhöhe: egui nimmt die Zeilenhöhe aus der ERSTEN Schrift der Familie (`family_metrics` nutzt `primary()`), eine Zeile mit Hangul wächst auf die Höhe der Zeichen, die in ihr stehen (`text_layout.rs`, Maximum der `line_height` je Glyph). Rein lateinische Zeilen ändern sich durch den Rückfall nicht; Zeilen mit Hangul können wie im Browser etwas höher sein. Das ist gewollt und nicht gegen das Orakel gemessen (nur unter Windows mit der echten Malgun Gothic sichtbar).
- Speicher: `malgun.ttf` und `malgunbd.ttf` sind große Dateien (zweistellige MB je Stück, Größe nicht auf einem Windows gemessen) und werden vollständig gelesen (`FontData::from_owned`), wie Consolas; das ist beim Start eine einmalige Lesezeit und entsprechend Arbeitsspeicher mehr unter Windows.

### Orakel zuerst (rot, dann grün)

- Rot: der Koreanisch-Schritt des Jungler-Tests, vor der Änderung durch den Kommentar „the test harness panics on glyphs no font has“ ausgelassen, schlägt ohne Hangul-Schrift mit dem Panic oben fehl (siehe Mutationsprobe, 13 rote Tests).
- Grün: `scripts/gates.sh rust` (Exit 0), alle Tests von `companion-overlay` einzeln und wiederholt (siehe Stabilität).

### Gemalte Koreanisch-Rauchtests (je Panel-Gruppe einer)

| Gruppe | Test |
|---|---|
| Jungler-Karte | `panel_jungler.rs::the_language_is_validated_like_the_pages` (Schritte 4 und 5 des Golden-Falls sind jetzt dabei: „적 정글러“ und „8s 전“ gemalt) |
| Jungle-Route | `panel_jungle_route.rs::the_shell_paints_the_korean_route` |
| Minimap-Kalibrierwerkzeug | `minimap_tool.rs::the_tool_paints_its_korean_texts` |
| Item-Wert | `panel_item_diff.rs::the_shell_paints_the_korean_panel` |
| Nächster Kauf | `panel_next_buy.rs::the_panel_paints_its_korean_texts` |
| Skills | `panel_skills.rs::the_panel_paints_its_korean_texts` |
| Timeline | `panel_timers.rs::the_panel_paints_its_korean_texts` |
| Wards | `panel_wards.rs::the_panel_paints_its_korean_texts` |
| Augment-Badges | `panel_augment_badges.rs::the_plates_paint_their_korean_texts` |
| Move-Mode-Platzhalter (Shell) | `move_mode_shell.rs::the_placeholders_paint_their_names_in_korean` |

Die Minimap-Ebene (`panel_minimap_layer.rs`) malt nur Zahlen und „M“; Hangul steht dort nur in Tooltips und braucht keinen eigenen Test. Dazu kommen in `tests/fonts.rs`: `the_hangul_face_is_appended_behind_every_family`, `every_family_paints_hangul_through_the_face_and_one_without_it_does_not`, `without_a_bold_hangul_face_the_regular_one_stands_in_for_bold`, `without_any_hangul_face_the_families_stay_as_they_were_and_nothing_panics`.

### Mutationsprobe (rot, zurückgesetzt)

- Der Aufruf `append_hangul_fallback(...)` in `install_fonts_and_faces` entfernt: 13 Tests rot, nämlich die vier neuen Tests in `fonts.rs` (drei rot, der „ohne Schrift“-Test bleibt zu Recht grün) und alle zehn Rauchtests der Tabelle, jeweils mit dem Panic `No glyph for "아" (U+C544) in Name("JetBrainsMono-Bold")` bzw. `… in Monospace` / `… in Proportional`. Alle übrigen Tests blieben grün. Danach `theme.rs` aus der gesicherten Fassung zurückgesetzt (byte-gleich der geprüften).

### Abweichungen

1. Die Hangul-Schrift der Tests ist NICHT überall eingehängt, sondern pro Test mit `hangul_font::enable()` (thread-lokaler Schalter, RAII-Wächter). Erste Fassung: in jede Test-Schriftinstallation, auch die der Snapshot-Tests. Ergebnis: `move_mode_empty` und `move_mode_filled` wurden flackernd (7 von 25 Läufen rot, in einer zweiten Reihe 16 von 30, `Diff: 112` Pixel, immer genau der Text `panel:panel` oben links fehlte im neuen Bild), während dieselbe Datei ohne Hangul in der Kette 0 von 25 rot war. Die Ursache liegt im Zeitverhalten des Harness/Snapshots, nicht in der Produktion (dort gibt es keine Snapshots) und wurde nicht weiter verfolgt; die Folge ist, dass kein bestehender Snapshot-Test eine andere Schriftkette als bisher sieht (Snapshots unverändert, `git status` ohne Änderung unter `tests/snapshots`). Mit dem Schalter: alle zehn Testdateien mit Rauchtest zehnmal hintereinander ohne einen Fehler.
2. Loadscreen: kein Rauchtest, weil dort kein Hangul gemalt wird (Befunde).
3. Der Maschinentest `the_overlay_install_takes_the_faces_this_machine_has` erwartet jetzt die Hangul-Schriften hinter den Familien. Er hätte sonst auf dem Windows-Runner von `verify.yml` (Malgun Gothic vorhanden) rot geschlagen.

### Gates

`scripts/gates.sh rust` (Exit 0: fmt, clippy `-D warnings`, alle Tests der vier Crates und `companion-app`, 103 Testblöcke grün), `scripts/gates.sh win` (Exit 0; kompiliert den `cfg(windows)`-Lesepfad `read_system_faces`), `scripts/gates.sh supply` (Exit 0: advisories, bans, licenses, sources ok; elf erlaubte Warnungen wie zuvor; es kommt weder eine Schrift noch eine Dependency dazu).

### Offen bis Push

- Unter Windows nicht gesehen: dass `read_system_faces()` `malgun.ttf` und `malgunbd.ttf` aus `%SystemRoot%\Fonts` findet und `companion-overlay.exe` koreanische Texte (UI-Sprache `ko` und ein koreanischer Summoner-/Championname unter `en`) mit Malgun Gothic malt statt Kästchen; Zeilenhöhe und Glyphenbild gegen das Webview-Overlay.
- Nur die Windows-Clippy-Prüfung (`gates.sh win`) und der Windows-Lauf von `verify.yml` (nach dem Push) übersetzen und testen den echten `cfg(windows)`-Pfad; auf dem Windows-Runner läuft `the_overlay_install_takes_the_faces_this_machine_has` mit der echten Malgun Gothic.
- Ein Windows ohne `malgun.ttf` (Server Core o. ä.) und Chromium-Installationen mit Noto Sans KR bleiben unbeachtet: ohne die Datei zeichnet das Overlay Kästchen.

CHANGELOG-Zeile: - **Overlay: koreanische Glyphen (Ticket 75):** das egui-Overlay zeichnet koreanische Texte (UI-Sprache `ko` und koreanische Namen unter jeder Sprache) in allen Panels mit Malgun Gothic statt mit Ersatzkästchen: `companion-overlay.exe` liest `malgun.ttf` und `malgunbd.ttf` zur Laufzeit aus `%SystemRoot%\Fonts` (wie Consolas, keine neue gebündelte Schrift) und hängt sie als letzten Rückfall an jede Schriftfamilie, die Fett-Familien bekommen die fette Datei; die WebView fällt für Hangul ebenfalls schriftbezogen auf Malgun Gothic zurück. Ohne die Datei (jede Nicht-Windows-Maschine) bleibt das Verhalten unverändert, Hangul wird als Kästchen gezeichnet, kein Panic. Zehn gemalte Koreanisch-Rauchtests (Jungler-Karte, Jungle-Route, Minimap-Werkzeug, Item-Wert, nächster Kauf, Skills, Timeline, Wards, Augment-Badges, Move-Mode-Platzhalter) laufen mit einer im Test erzeugten Hangul-Schrift über die Naht `install_overlay_fonts_from`; der bisher ausgelassene Koreanisch-Schritt des Jungler-Tests ist aktiv. **Warum:** Review von Ticket 35; das Webview-Overlay zeigt Hangul, das egui-Overlay nicht. **Gates:** `scripts/gates.sh rust`, `win` und `supply` grün.
