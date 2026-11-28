# 79 — Der Sprachwechsel repaintet nicht alle Texte

Status: ready
Blocked by: —
Phase: P6
Type: bug

## Herkunft
Ticket 78, Gap 48: der Test `crates/companion-app/tests/overlay_ssr.rs::a_language_switch_repaints_the_cards_without_rebuilding_them` pinnt seit dem 2026-11-28 die Elementspur und die **per Render** berechneten Texte (13 Customize-Labels, `data-i18n`-Marker ohne Rohschlüssel). Ein Volltext-Snapshot fiel rot auf: nach einem Live-Wechsel von `en` auf `de` behalten einige Karten- und Feature-Texte die Sprache ihres Aufbaus.

## Befund
Im alten JS repaintet `I18N.apply()` jede Seite vollständig: jeder übersetzbare Knoten wird beim Sprachwechsel neu gesetzt. Im Dioxus-Port werden die Texte teils beim Aufbau der Karte ins View-Model gerechnet (Kartentitel, Beschreibungen, Statuszeilen) und bei einem reinen `uiLang_v1`-Wechsel nicht neu berechnet — sichtbar als gemischte Sprache, bis der Tab neu aufgebaut wird.

## Ziel
Ein Sprachwechsel im laufenden Fenster zeigt **jede** sichtbare Fläche in der neuen Sprache, ohne dass die Seite neu gebaut wird (die Elementspur bleibt, wie der Test sie heute pinnt).

## Lies zuerst
- `crates/companion-app/tests/overlay_ssr.rs::a_language_switch_repaints_the_cards_without_rebuilding_them` (der gepinnte Ist-Zustand)
- `crates/companion-app/src/settings/overlay/` (Kartenrenderer, `Disclosures`, Statuszeilen)
- `crates/companion-core/src/overlay_cards/model.rs` (`ViewCtx.lang`, `card_view`)
- `crates/companion-app/src/i18n_ctx.rs` und wo `tr(...)` beim Aufbau statt beim Rendern läuft

## Schritte
1. Je Karte und Feature-Text bestimmen, wo er berechnet wird: beim Aufbau (View-Model, `use_hook`, Memo ohne `lang`) oder beim Render (`tr(lang, …)` im `rsx!`).
2. Aufbau-Zeit-Texte auf Render-Zeit ziehen oder ihr Memo auf `lang` abonnieren, ohne die Elementstruktur zu ändern.
3. Den bestehenden Test um den Volltext-Vergleich erweitern (der heutige Soll-Zustand wird zum Rot-Beleg) — und ihn erst danach grün machen.
4. Prüfen, dass `?preview=`-Szenarien mit zwei Sprachen in der Preview-Suite (Familie `app`) weiter grün sind.

## Orakel
`cargo test -p companion-app --test overlay_ssr` mit dem verschärften Test: vor dem Fix rot (gemischte Sprache), nach dem Fix grün; die Elementspur und die Listener-Zahl bleiben unverändert.

## Gates
`scripts/gates.sh rust`, `next`

## Fertig, wenn
- Der Live-Wechsel en→de→es→ko lässt keinen Text in der alten Sprache zurück, bei unveränderter Knotenzahl.
- Der Test nennt den Volltext-Vergleich, nicht nur eine Stichprobe.

## Grenzen
Kein Neuaufbau der Seite als Lösung; die Elementidentität (und damit der Fokus) muss erhalten bleiben.
