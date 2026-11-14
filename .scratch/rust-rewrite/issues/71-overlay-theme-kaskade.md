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
