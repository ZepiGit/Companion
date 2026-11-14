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
