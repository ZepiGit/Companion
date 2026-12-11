# Overlay-Auftrag 2026-10-16 — gemeinsamer Arbeitskontext

Dieser Ordner enthält Specs (`spec-<feature>.md`), Companion-Ist-Analysen (`ist-<feature>.md`),
Tickets (`tickets/`) und das Entscheidungslog (`DECISION-LOG.md`) für den Auftrag
„Blitz.GG-/OP.GG-Overlays analysieren und in LoL Companion umsetzen“.

**Status: abgeschlossen (2026-10-16/17).** Specs, Tickets und der VERIFY-LOG sind
der historische Arbeitsstand dieses Auftrags, kein aktiver Plan mehr. Ausnahme:
`ult-memory-read-plan.md` bleibt als referenziertes Planungsdokument bestehen
(verlinkt aus `README.md` und D-69 in `docs/DECISIONS.md`).

## Quellen (read-only)

| App | Installiert | RE-Snapshot | Hinweis |
|---|---|---|---|
| Blitz.GG | `C:\Users\miche\AppData\Local\Programs\Blitz` — **3.0.9.168** | `C:\Users\miche\ReverseEngineering\GameCompanions\2026-10-16\Blitz\{original,extracted,readable,reports}` (frisch, 3.0.9) | Alter Snapshot 3.0.7 unter `…\2026-10-10\Blitz\` nur noch für Diffs; `app.asar` hat sich geändert |
| OP.GG | `C:\Users\miche\AppData\Local\Programs\OP.GG` — **3.1.4.0** | `C:\Users\miche\ReverseEngineering\GameCompanions\2026-10-10\OP.GG\{original,extracted,decoded,readable,reports}` | `app.asar` bytegleich zum Snapshot → Snapshot gültig |
| Native Reports | — | `…\2026-10-10\native-reports\<sha256>\` und `…\2026-10-16\native-reports\<sha256>\` (rabin2 Metadaten/Strings) | Zuordnung über `reports/native-inventory.json` je App |

Blitz-Binaries u. a.: `resources\binaries\blitz_league.dll`, `blitz-overlay.dll`, `game-shim.exe`,
`graphics-utils.dll`, `shared-native.dll`, `safe_x64_injector.exe`, `resources\flutter\app.so`.
OP.GG: `owutility.dll`, `integrity.dll`, Einstieg `assets/main/main.js`.

Vorhandene RE-Vorarbeit (Stand 10.10., auf Aktualität prüfen): `docs/research/overlays/`
(`blitz.md`, `opgg.md`, `feature-matrix.md`, `technical-findings.md`, `companion-audit.md`,
`augment-*-deep-dive.md`, `validation.md`).

## Harte Grenzen

- Installationsordner nicht verändern, Fremd-Injektoren/Fremd-Binaries nicht ausführen, League nicht
  starten oder in den Vordergrund holen.
- Companion-Datenquellen: öffentliche Stats, Riot-Live-Daten (LCU, Live Client Data API
  `127.0.0.1:2999`), sichtbare Bildschirm-/Kartenaufnahme (WGC/OCR wie D-55). **Kein Memory-Read**,
  keine verborgenen Spieldaten, keine Umgehung von Vanguard/Signaturen. Injection nur im Rahmen von
  D-65 (eigener DX11-Testprozess zuerst; League nur autorisierte Custom Games).
- Ausdrücklich erlaubt: Logik, Konstanten, Koordinaten, SVG-/Bild-Assets, Algorithmen und
  UI-Struktur aus Blitz/OP.GG übernehmen; Herkunft (Pfad:Zeile) vermerken.
- Michels ~83 uncommittete Änderungen im Arbeitsbaum bleiben erhalten. Kein Commit, kein Push.

## Feature-Slugs

| # | Slug | Feature |
|---|---|---|
| 1 | `aram-heal` | ARAM Health-Relic-Timer auf der Minimap |
| 2 | `augments` | Augments-Stats-Overlay (ARAM Mayhem, Arena) |
| 3 | `item-diff` | Item Value Difference |
| 4 | `loadscreen` | Loading-Screen-Steuerung (Design bleibt) |
| 5 | `ult-timers` | Ultimate Timers |
| 6 | `jungle-route` | Jungle Pathing / effektivste Clear-Route |
| 7 | `inhib` | Inhibitor-Timer auf der Minimap |
| 8 | `wards` | Wardcounter |
| 9 | `fullscreen` | Overlays im exklusiven Vollbild |
| D | `overlay-tab` | Einstellungen → Overlay: Kartengrid mit Vorschau |

Diff 3.0.7 → 3.0.9: `…\2026-10-16\Blitz\reports\diff-vs-3.0.7.txt` (24 native/Originaldateien
geändert, u. a. `blitz_league.dll`, `blitz-overlay.dll`, `game-shim.exe`, `flutter/app.so`;
912 formatierte Dateien in `readable/` geändert).

## Spec-Template (`spec-<slug>.md`, Autor: re-analyst)

1. Zusammenfassung + Empfehlung Blitz vs. OP.GG (mit Begründung: Genauigkeit, Datenquelle erlaubt,
   Aufwand, UX-Nähe zur Vorgabe)
2. Blitz-Verhalten · 3. OP.GG-Verhalten
4. Datenquellen und Auslöser — je Quelle Einstufung-Vorschlag `erlaubt | erlaubt-mit-D-65 | verboten`
   gegen D-01/D-04/D-65 mit Begründung
5. Zustandsautomat (Zustände, Übergänge, Bedingungen; Mermaid oder Tabelle)
6. Konstanten/Timings (Wert + Quelle Pfad:Zeile bzw. Binär-Offset)
7. Geometrie (Minimap-Koordinaten, Normierung, Skalierung nach Auflösung/Minimap-Größe/-Seite/HUD-Scale)
8. Assets (Pfad, Format; was kopierbar ist)
9. UI/Animation (Darstellung, Ein-/Ausblenden, Interaktion)
10. Übernehmbare Code-Stellen (Pfad:Zeile im extrahierten/readable Code bzw. REA-Evidence-ID, wörtlich
    zitiert, wo sinnvoll)
11. Erlaubte Alternativen, falls die Fremd-App eine verbotene Quelle nutzt (mit Evidenz)
12. Beobachtung / [INFERENCE] / Unbekannt strikt getrennt
13. Offene Fragen an den Orchestrator

## Ist-Template (`ist-<slug>.md`, Autor: plan-analyst)

1. Ist-Stand bestätigt (per flash-scout, mit Pfad:Zeile)
2. Betroffene Dateien/Funktionen (Pfad:Zeile), Events (`app.emit`-Namen + Payload), Commands
   (`#[tauri::command]` + Registrierung `main.rs`), Settings-Keys (`settings.rs`/`AppState`/
   `OverlayPos`/AppStorage), i18n-Keys, CSS
3. Tests (`ui/tests/*.test.mjs`, `tests/preview/*.spec.js`, Rust-Tests), Interaktionsmanifest-Einträge,
   Preview-Fixtures (`tools/preview/fixtures.js`, `mock-bootstrap.js`, `tools/standalone/backend.js`)
4. Gemeinsam genutzte Dateien, die ein Feature-Ticket anfassen müsste (Konfliktliste)
5. Was beim Ersetzen/Erweitern wegfällt (Clean Cutover) und was erhalten bleiben muss
6. Risiken (Lock-/State-Regeln, Regressionen, Tests, die brechen werden)
7. Ticketentwurf-Skizze (Schritte grob; Endfassung schreibt der Orchestrator nach Synthese)
