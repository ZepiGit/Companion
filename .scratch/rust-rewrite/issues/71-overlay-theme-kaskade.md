# 71 — Overlay-Theme: Farben wie im Overlay-Dokument berechnet
Status: ready
Blocked by: 29, 30, 31, 32
Phase: P3
Type: bug

## Ziel
`companion_overlay::theme::Theme` trägt für jedes Token den Wert, den das Webview-Overlay tatsächlich berechnet, und der Theme-Test prüft gegen genau diese Werte statt gegen eine angenommene Kaskade.

## Herkunft
Fund des Orchestrators bei der Integration von Ticket 31: `ui/overlay.html:2` ist `<html lang="de">` ohne `data-theme`; kein Skript setzt das Attribut (`ui/theme.js:1–3`: nur `index.html` trägt es statisch, `ui/index.html:2`). Der Block `:root[data-theme="terminal"]` aus `ui/themes.css:6–13` greift im Overlay-Fenster also nicht. Gemessen mit Playwright an `ui/overlay.html` (`getComputedStyle(document.documentElement)`): `--bg #08080c`, `--bg2 #0f0f16`, `--card #16161f`, `--text #ededf2`, `--muted #a0a0b0`, `--off #868695`, `--accent #6e7bff`, `--accent2 #cfc0ff`, `--ok #52e39c`, `--warn #f5c451`, `--danger #ffb3b3`, `--gold #c8aa6e`, `--line #25252f`, `data-theme` = `null`. `Theme::terminal()` (`crates/companion-overlay/src/theme.rs:74–97`, seit Ticket 26) setzt dagegen `bg #000000`, `card #0A0A0A`, `text #FFFFFF`, `accent #FF4444`, `line #222222` aus dem Terminal-Block; Ticket 31 hat zusätzlich `muted` auf `#8c8c8c` und `bg2` auf `#000000` gestellt (Terminal-Block), obwohl das Overlay `#a0a0b0` bzw. `#0f0f16` zeigt. `tests/theme.rs` liest die CSS-Dateien und bildet die Kaskade unter der falschen Annahme nach, deshalb bleibt er grün.

## Lies zuerst
- `ui/overlay.html` (Kopf, `<style>`, Panel-Regeln), `ui/tokens.css`, `ui/themes.css`, `ui/loadscreen.html` (gleiche Frage für das Loadscreen-Fenster)
- `crates/companion-overlay/src/theme.rs`, `tests/theme.rs`, alle `panels/*.rs`, die `Theme` lesen; Snapshots unter `crates/companion-overlay/tests/snapshots/`
- Answers der Tickets 26, 28–32 und 38 (welche Farben dort als Terminal-Werte übernommen wurden)

## Schritte
1. Die erwarteten Werte aus dem echten Dokument gewinnen: ein Orakel-Fall (Playwright, wie `tools/oracle`) lädt `ui/overlay.html` und `ui/loadscreen.html` und schreibt die berechneten Tokens als Golden; `tests/theme.rs` vergleicht `Theme` (und ein eventuelles Loadscreen-Theme) mit diesem Golden statt eine Kaskade nachzubauen.
2. `Theme::terminal()` (Name ggf. anpassen, er beschreibt dann nicht mehr den Terminal-Block) auf die gemessenen Werte stellen; Kommentare in `theme.rs` und `tests/theme.rs` korrigieren.
3. Jedes Panel prüfen, das Farben direkt aus CSS-Regeln mit Hexwerten übernimmt (z. B. `next_buy::Colors::css()` in `tests/panel_next_buy.rs`): stimmen die Werte mit dem berechneten Stil des jeweiligen Elements überein.
4. Snapshots neu erzeugen und je Panel im Answer begründen, welche Farbe sich geändert hat.

## Orakel
Golden der berechneten Tokens aus dem laufenden Overlay-Dokument. Mutationsprobe: ein Token auf den Terminal-Wert zurück → Theme-Test rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- Jedes Token in `Theme` entspricht dem berechneten Wert des Overlay-Dokuments, belegt durch das Golden.
- Commit `fix(overlay): take the theme colours from the overlay document`.

## Grenzen
Keine Designänderung: das Ziel ist das Bild des heutigen Webview-Overlays, auch wo es vom Hauptfenster abweicht.

## Answer

CHANGELOG-Zeile: - **Overlay-Farben wie im Overlay-Fenster (Ticket 71):** das egui-Overlay malt mit den Farben, die das Webview-Overlay tatsächlich berechnet. `ui/overlay.html` trägt kein `data-theme`, der Terminal-Block aus `ui/themes.css` gilt dort also nicht; `Theme::terminal()` (jetzt `Theme::overlay()`) und das Item-Wert-Panel hatten ihn trotzdem übernommen (`bg #000000`, `card #0A0A0A`, `text #FFFFFF`, `accent #FF4444`, `line #222222`, `muted #8c8c8c`, `bg2 #000000`). Jetzt gelten `bg #08080c`, `bg2 #0f0f16`, `card #16161f`, `text #ededf2`, `muted #a0a0b0`, `off #868695`, `accent #6e7bff`, `accent2 #cfc0ff`, `line #25252f` (`ok`, `warn`, `danger`, `gold` waren schon richtig); sichtbar ist das an der Plattenfarbe des Item-Wert- und des Kontrollward-Panels und an der Gegnerseite des Item-Wert-Panels (blauviolett statt rot). Die erwarteten Werte stammen aus einem Browser-Orakel (`tools/oracle/export-overlay-theme.mjs`, Teil von `npm run oracle` und `oracle:check`): Chromium lädt `overlay.html` und `loadscreen.html` mit ihren eigenen Skripten und der Preview-Laufzeit, die echten Renderer zeichnen die Preview-Szenarien (Item-Namen und Item-Icons, Skills, Verschiebemodus, Timer mit allen Markern, Kontrollwards mit Zählung und unbekanntem Inventar, Item-Wert mit Vorsprung, Rückstand, Gleichstand und unvollständigem Team, Loadscreen mit und ohne Lane); das Golden `crates/companion-overlay/tests/golden/overlay_theme.json` hält die berechneten Tokens und 80 Elementfarben der Elemente, die die Rust-Panels malen, dazu 9 des Loadscreens; `tests/theme.rs` und die Panel-Tests vergleichen gegen dieses Golden, statt die Kaskade nachzubauen. Die Platte ist dort `rgba(2, 3, 5, 0,77)` (das Overlay-Skript setzt `--ov-plate` aus dem Deckkraft-Regler), nicht der Rückfall 0,82 des Stylesheets; `Theme::plate(55.0)` stimmt damit überein. Item-Fortschritt, Skills, Timer und Loadscreen waren schon richtig (feste Hexwerte, jetzt gegen den berechneten Stil belegt), ihre Snapshots bleiben; neu erzeugt sind die neun Item-Wert- und die fünf Wards-Snapshots. **Warum:** Ziel ist das Bild des heutigen Webview-Overlays, auch wo es vom Hauptfenster abweicht. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün.

### Befund (Nachmessung)

Mit Playwright/Chromium an `ui/overlay.html` nachgemessen (Seite aus dem Speicher unter fester Herkunft bedient): `data-theme` ist `null`, die berechneten Tokens sind exakt die des Tickets (`--bg #08080c`, `--bg2 #0f0f16`, `--card #16161f`, `--text #ededf2`, `--muted #a0a0b0`, `--off #868695`, `--accent #6e7bff`, `--accent2 #cfc0ff`, `--ok #52e39c`, `--warn #f5c451`, `--danger #ffb3b3`, `--gold #c8aa6e`, `--line #25252f`); dazu `--line-soft #1b1b23`, `--line-strong #34343f` und die `--state-*`-Aliase (`success #52e39c`, `warning #f5c451`, `danger #ffb3b3`, `disabled #868695`). `ui/loadscreen.html` lädt weder `tokens.css` noch `themes.css`; sein eigener Geltungsbereich hat nur die Ink-Variablen (`--ink` bis `--hot`).

### Was gebaut wurde

- `tools/oracle/export-overlay-theme.mjs` (neu, Muster von `export-fixtures.mjs`: Schreiben, `--check`, Exit 1 bei Abweichung): Chromium über `@playwright/test`, die Seiten aus dem Speicher unter fester Herkunft bedient, mit der Preview-Laufzeit (`tools/preview/fixtures.js`, `mock-bootstrap.js`) davor, so dass die echten Skripte laufen; Szenen und Schritte, siehe „Nachbesserung (Review)“. Farben als `#rrggbb`, durchscheinende als `#rrggbbaa`. `package.json`: `oracle` und `oracle:check` rufen es als letzten Schritt auf.
- `crates/companion-overlay/tests/golden/overlay_theme.json` (neu): 19 Tokens, 80 Elementfarben des Overlay-Dokuments (`plate.*`, `move.*`, `next_buy.*`, `skills.*`, `timers.*`, `wards.*`, `item_diff.*`), 8 Inks und 9 Elementfarben des Loadscreens.
- `crates/companion-overlay/tests/common/mod.rs` (neu): liest das Golden (`overlay_token`, `overlay_element`, `loadscreen_ink`, `loadscreen_element`, `overlay_data_theme`).
- `src/theme.rs`: `Theme::terminal()` heißt `Theme::overlay()` (der Name beschrieb den Terminal-Block, der dort nicht gilt; alle Aufrufer in `app.rs`, `selftest.rs` und den Tests angepasst), Werte auf die berechneten gestellt, Kopf- und Typkommentar neu.
- `src/panels/item_diff.rs`: `Colors::css()` auf die berechneten Werte (`plate #0f0f16`, `line #25252f`, `line_soft #1b1b23`, `line_strong #34343f`, `text #ededf2`, `muted #a0a0b0`, `accent #6e7bff`, `background #08080c`, `disabled #868695`; `gold`, `warning`, `success`, `danger` unverändert); Kommentar korrigiert. `src/panels/wards.rs`: nur der Kommentar (die Farben kommen aus `Theme`).
- `tests/theme.rs` neu geschrieben: kein Nachbau der Kaskade mehr. Tests: `the_overlay_document_has_no_theme_attribute`, `every_token_of_the_theme_is_the_computed_value_of_the_overlay_document` (13 Felder), `the_plate_is_what_the_overlay_document_computes` (Plattenfarbe samt Rückfall-Alpha 0,82, Textfarbe, Rahmen), `the_move_chrome_uses_the_computed_accent_steps` (Umriss = `--accent` bei 80 %, Hinweis = `--accent2`); behalten: Plattenformel und Maße.
- Panel-Tests: `panel_item_diff.rs` (`token()`-Kaskade und `token_of` entfallen, 14 Felder gegen das Golden), `panel_wards.rs` (`terminal_token` entfällt, 10 Felder), `panel_next_buy.rs`, `panel_skills.rs`, `panel_timers.rs`, `panel_loadscreen.rs` vergleichen mit dem Golden statt mit Hexwerten, die aus dem CSS-Text gelesen wurden; die Maße (Padding, Mindestbreite) prüfen weiter gegen `overlay.html`.

### Prüfung je Panel gegen den berechneten Stil (Schritt 3)

- Item-Fortschritt (`next_buy::Colors::css()`, neun Felder inkl. Plattenrahmen): alle gleich dem berechneten Stil des Elements, auch `.orow.ready .fill` (`#e6e6e6`, wie das Rust-`bar_fill`) und `.orow.comp.ready .icon` (`#ffffff`). Die Regeln nennen feste Hexwerte, keine Tokens, und keine spätere Regel überschreibt sie. Keine Änderung.
- Skills (acht Felder plus Rahmen): gleich, feste Hexwerte (`.op-title` `#8c8c8c`/`#1c1c1c`, `.sk-key` `#181818`/`#8c8c8c`, `.sk-key.next` `#2a2a2a`/`#ffffff`, `.sk-next` `#8c8c8c`, `b` `#ffffff`). Keine Änderung.
- Timer (alle zwölf Felder plus Dringlichkeit): gleich, feste Hexwerte (`#4a4a4a`, `#5a5a5a`, `#8c8c8c`, `#6a6a6a`, `#b4b4b4`, `#ff4444`, Zeilenplatte `rgba(2,3,5,0.88)` = `#020305e0`). Keine Änderung. Das Rot `#FF4444` steht hier fest in der Regel; es ist nicht `--accent` und bleibt.
- Loadscreen: acht Inks und neun Elementfarben (Rolle, Rolle der Lane, Regel, Rang, Siegrate, Form, KDA, Lauf, Ecke) gleich. Keine Änderung.
- Kontrollwards (`wards::Colors::from_theme`): hing an `Theme` und damit an den falschen Werten: Platte `--bg2`, Feld `--card`, Rahmen `--line`, Text `--text`, Hinweis und nicht verfolgbare Felder `--muted`, Zählmarke `--bg`; jetzt die berechneten.
- Item-Wert (13 Felder): `plate` (`--bg2`), `line`, `line_soft`, `line_strong`, `text`, `muted`, `accent`, `background` (`--bg`) und `disabled` (`--state-disabled` = `--off`) waren Terminal-Werte; `gold`, `warning`, `success`, `danger` stimmten schon. Beim Probieren zeigte sich: `.item-diff__row:last-child { border-bottom: 0 }` setzt die Farbe der letzten Zeile zurück; die Sonde für `line_soft` nimmt deshalb eine Zeile, die nicht die letzte ist.
- Verschiebe-Chrome (`app.rs`): Umriss `#6e7bffcc` (`--accent` 80 %), Hinweis `#cfc0ff`; der Code rechnet schon aus `Theme`, damit folgt er den neuen Werten. Kein Snapshot deckt ihn ab, der Theme-Test schon.

### Snapshots (Schritt 4), je Panel was sich geändert hat

Neu erzeugt mit `UPDATE_SNAPSHOTS=1` für `panel_item_diff` und `panel_wards`, danach Sichtprüfung von `item_diff_w2-base` und `wards_running-game` gegen die alten Bilder und Pixelvergleich (alle Größen unverändert). Alle anderen Snapshots (Item-Fortschritt 8, Skills 4, Timer 4, Loadscreen 2, `empty_panel`) bleiben byte-gleich, weil dort keine Farbe geändert wurde.

- Item-Wert, alle neun (`behind`, `big-delta`, `fewer-than-five`, `icons-loaded`, `incomplete-team`, `tie`, `w2-base`, `w2-german`, `w2-unknown-enemy`): Platte `#000000` → `#0f0f16` (`--bg2`, rund 180 000 bis 195 000 Pixel), Slots, Portrait ohne Bild und Zählmarke `#000000` → `#08080c` (`--bg`), Plattenrahmen und Zeilentrenner `#222222` → `#25252f`, `#181818` → `#1b1b23`, Trinket-Rand `#2a2a2a` → `#34343f`, Text `#ffffff` → `#ededf2` (Titel, Teamname links, Namen), Gegnerseite (Teamname, Portraitrahmen) `#ff4444` → `#6e7bff`, Kills-Label `#8c8c8c` → `#a0a0b0`, unbekannte Werte und gestrichelte Slots (`w2-unknown-enemy`, `incomplete-team`) `#848484` → `#868695`. Gold, Warngelb, Grün und Rosa der Differenz sind gleich.
- Kontrollwards, alle fünf (`first-sight`, `german`, `images-pending`, `running-game`, `unknown-and-excluded`): Platte `#000000` → `#0f0f16`, Felder `#0a0a0a` → `#16161f` (`--card`), Rahmen `#222222` → `#25252f`, Zählmarke `#000000` → `#08080c`, Titel und Zählung `#ffffff` → `#ededf2`, Hinweis `#8c8c8c` → `#a0a0b0`. Die Porträts und das Gold der Felder bleiben.

### Orakel und Mutationsproben

- Rot zuerst: mit den alten Terminal-Werten in `Theme::overlay()` (`bg`, `bg2`, `card`, `text`, `muted`, `accent`, `line`) schlugen `every_token_of_the_theme_is_the_computed_value_of_the_overlay_document` (`--bg differs from the computed overlay document`) und `the_move_chrome_uses_the_computed_accent_steps` an (Theme-Test: 2 rot, 4 grün). Der alte Theme-Test blieb auf diesen Werten grün; das war der Fehler. Die Item-Wert- und Wards-Snapshot-Tests wurden mit den neuen Werten und dem alten Bild rot (neun und fünf).
- Mutationsprobe aus dem Ticket: `muted` zurück auf `#8c8c8c` → `every_token_…` rot (`--muted differs from the computed overlay document`), zurückgesetzt. Zweite Probe: `line_strong` des Item-Wert-Panels zurück auf `#2A2A2A` → `the_panel_colours_are_the_computed_styles_of_the_overlay_document` rot (`item_diff.line_strong differs`), zurückgesetzt.
- `npm run oracle:check` (Teil des `js`-Gates) prüft das Golden gegen den Browser: ändert jemand `overlay.html`, `tokens.css`, `themes.css` oder eine Regel, wird `overlay_theme.json diverges` rot, bis das Golden bewusst neu geschrieben ist.

### Abweichungen

1. Das Golden liegt unter `crates/companion-overlay/tests/golden/` (nicht bei `companion-core`), weil nur das Overlay-Crate es liest. `package.json` ist über die Ticketliste hinaus geändert (zwei Skriptzeilen), damit `oracle` und `oracle:check` das Skript ausführen.
2. (Ersetzt in der Nachbesserung: die Elementfarben stammen jetzt aus den echten Renderern, nicht aus von Hand gebautem Markup.)
3. `Theme::terminal()` ist umbenannt (`overlay()`), ohne Alias; das berührt je eine Zeile in `app.rs` und `selftest.rs`.
4. Tests des Panels Item-Fortschritt, Skills und Timer verlieren ihre CSS-Text-Prüfung (Regel suchen, Hex lesen) zugunsten des berechneten Stils; die Maßprüfungen bleiben.

### Offen

- `oracle:check` braucht ab jetzt Chromium (wie `test:ui`); das `js`-Gate lief hier grün.
- Nicht unter Windows gesehen: das echte WebView2-Overlay gegen die Snapshots (nur Chromium; Windows-Clippy-Lauf `gates.sh win` grün).
- `--line-soft`, `--line-strong` und die `--state-*`-Tokens liegen nur im Item-Wert-Panel als Rust-Konstanten (`Colors::css()`), nicht in `Theme`; `Theme` hat sie nie geführt.
- Die Farben `#8c8c8c`, `#ffffff` usw. der Panels Item-Fortschritt, Skills, Timer und Loadscreen sind feste Hexwerte; sie sind im Golden über die berechneten Elemente der echten Renderer mit dem Dokument verbunden, nicht über Tokens.

### Nachbesserung (Review)

1. Handgebaute Sonden ersetzt (Review 1 und 2). Das Orakel baut kein Markup mehr nach: `tools/oracle/export-overlay-theme.mjs` bedient `overlay.html` und `loadscreen.html` aus dem Speicher und setzt die Preview-Laufzeit davor (`tools/preview/fixtures.js` und `mock-bootstrap.js`, dasselbe Paar, das der Vite-Server einfügt), also laufen die echten Skripte (`overlay.js`, `item-diff.js`, `ward-counter.js`, `loadscreen.js`) und bauen das DOM aus den Preview-Fixtures. Eine Szene ist eine Seite in einem Zustand; ihre Schritte treiben sie wie die Live-Suite (`previewRuntime.emit`, `AppStorage`), warten auf das Element, das der Zustand erzeugt, und lesen die berechnete Farbe an echten Elementen über volle Selektorpfade der Renderer-Struktur (`#itemdiff .item-diff__row[data-index="0"] .item-diff__inv > .item-diff__slot--trinket`, `#wards .ward-counter__list > .ward-counter__row[data-player-key=…] > .ward-counter__cell`, `#stage > .trk.lane > .trk-tick`). Ein Selektor ohne Treffer bricht den Lauf ab, ein Renderer, der einen Zustand verliert, schrumpft das Golden also nicht stillschweigend.
   - Szenen: Item-Namen (`ingame-early`: Ziel, Komponente, bereit und nicht bereit), Item-Icons (`overlayItemMode_v1 = icon`: `.orow.icon-mode > img.icon`, Ziel, Komponente, bereit; Bildanfragen beantwortet ein Ein-Pixel-PNG), Skills (gespeicherte Reihenfolge, nachdem `LolData.loadMeta()` den Champion-Katalog geladen hat; ohne ihn bleibt das Panel versteckt), Verschiebemodus (`move-mode`-Ereignis, `body.moving`, leeres Panel mit `data-placeholder="1"` und `.op-move-hint`), Timer (`ingame-mid` mit Drache unter 30 s, zwei Toten und zwei Inhibitoren: ruhige, verbündete, gegnerische und dringende Marker und Zeilen), Kontrollwards (zwei benutzte Wards, danach unbekanntes Inventar: `.ward-counter__count` mit Symbol, `.is-untrackable > span`, `.is-unknown > span`), Item-Wert (`overlay-w2-items` mit Vorsprung, Rückstand, Gleichstand und unvollständigem Team: Summen unter `.item-diff__totals`, Seiten `--left`/`--right`, Slots `[data-slot]` mit `--filled`/`--unknown`, Zähler, Portraits), Loadscreen (`loading-live` mit einer Lane- und neun gewöhnlichen Tracks: `span.f.f-*`, `span.f.rule`, `span.trk-tick` nur unter `.trk.lane`; die frühere Messung an einem Tick außerhalb von `.lane` entfällt).
   - Zusätzliche Schlüssel im Golden (80 statt 61 Elementfarben), die die Rust-Panels malen: `next_buy.border`, `next_buy.component_icon_border`, `skills.border` (statt der Platte von `#panel` zu leihen), `item_diff.title`, `team_left`, `kills_left`, `kills_right`, `kills_rule`, `name_left`, `name_right`, `value`, `portrait_left`, `portrait_right`, `portrait_empty`, `slot_border`, `count_background`, `count_text`, `delta_equal`, `delta_incomplete`; `tests/panel_item_diff.rs`, `panel_next_buy.rs` und `panel_skills.rs` prüfen sie gegen die `Colors` des jeweiligen Panels.
   - Ein Wert hat sich gegenüber den handgebauten Sonden geändert: `plate.background` ist `#020305c4` (`rgba(2, 3, 5, 0,77)`), nicht `#020305d1` (0,82). Das Overlay-Skript setzt `--ov-plate` aus dem Deckkraft-Regler (`overlayOpacity_v1`, Standard 55), der Rückfall im Stylesheet gilt nur vor dem Skript. `Theme::plate(55.0)` liefert genau diesen Wert, `tests/theme.rs` (`the_plate_is_what_the_overlay_document_computes`) vergleicht jetzt damit statt mit der 0,82; die Farbe des egui-Panels ändert das nicht, denn `plate()` rechnete schon mit der Regler-Formel. Alle übrigen 79 Elementfarben und alle Tokens sind unverändert; `Theme`, die Panels und alle Snapshots bleiben deshalb byte-gleich (`git status` ohne Änderung unter `tests/snapshots`).
   - Warum die Szenen nicht sofort emittieren: die Preview-Laufzeit spielt das Szenario zweimal im Abstand von 250 ms, sobald das Fenster lauscht, und der zweite Lauf überschrieb ein zu früh gesendetes Ereignis (eine Zeile der ersten Läufe war deshalb zufällig rot). Das Orakel wartet auf `#panel` mit gesetzter Position (letzter Startschritt von `overlay.js`) und danach 700 ms; fünf Läufe hintereinander und drei parallele `--check`-Läufe lieferten byte-gleiche Ergebnisse. Animationen und Übergänge sind abgeschaltet, Farben ändern sie nicht.
   - Mutationsproben (zurückgesetzt, `ui/` danach ohne Diff): ein Renderer, der die Klasse `sk-key` verliert → Orakel bricht ab (`scene "skills" … Timeout`); ein Hexwert im Stylesheet (`.orow.comp .name`) geändert → `--check` rot (`overlay_theme.json diverges`).
   - Nicht in einem echten Renderer, mit Grund: die Farb-Tokens (Stylesheet-Kaskade, abgefragt über `color: var(--x)` an einem losgelösten Element; kein Renderer malt sie allein) und die Bilder des Item-Katalogs (Ein-Pixel-PNG, keine Farbe hängt daran). Der Champion-Katalog wird im Skills-Szenario von Hand über `LolData.loadMeta()` geladen, weil das Overlay im Preview ihn sonst nicht abruft.
2. Quellwächter in `tests/fonts.rs` (Review 3, Ticket 70): die Rückwärtssuche hielt Klammern und Makronamen in Zeichenketten für Syntax, `const LABEL: &str = "include_bytes!("; fn f() { let _ = std::fs::read("../ui/assets/fonts/a.ttf"); }` galt als eingebettet. Jetzt zerlegt `skeleton` den Quelltext in Kommentare, normale, rohe (`r#"…"#`, `br#"…"#`) und Byte-Zeichenketten sowie Zeichen-Literale (Lebenszeiten sind keine), blendet deren Inhalt aus und sucht Makronamen und Klammern nur im Rest; geprüft werden die Zeichenketten, die den Fontordner nennen, und die mehrzeilige Einbettung bleibt zulässig. Neuer Test `the_guard_reads_strings_as_strings`: das Beispiel des Reviews (meldet Zeile 2), dasselbe mit roher Zeichenkette und mit maskiertem Anführungszeichen, eine rohe Zeichenkette mit Fontpfad, ein `'"'`-Zeichen und eine Lebenszeit vor einer echten Einbettung (zulässig) und `my_include_bytes!` (kein Include). Rot zuerst: derselbe Fall gegen den Stand `8e3fd86` lieferte `left: []`, erwartet `[2]`.

### Gates

`scripts/gates.sh rust` (Exit 0), `scripts/gates.sh win` (Exit 0), `scripts/gates.sh js` (Exit 0, inkl. `npm test` und `npm run oracle:check` mit `overlay_theme.json ok`); nach der Nachbesserung alle drei erneut.
