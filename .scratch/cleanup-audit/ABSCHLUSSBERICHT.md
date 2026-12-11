# Abschlussbericht: Cleanup nach den Audits und dem Live-Test vom 10.12.2026

Stand 2026-12-11, Branch `cleanup/audit-2026-12` (16 Commits auf `ec8b485`), Windows-MSVC.

## Ergebnis

Die geprüften und freigegebenen Findings sind umgesetzt, alle Gates sind grün, die Reviews haben zugestimmt.
Die Item-Diff-Erkennung hat einen Fix, dessen Ursache aus Code und Messdaten abgeleitet ist; die Abnahme im
Spiel steht aus.

## Grundlage und Auswahl

- Quellen: `REPORT-ausfuehrlich.md` (Anhang A, 1 179 vom Audit-Lead am Code geprüfte Findings),
  `companion-audit/AUDIT-REPORT.md` (81 zusammengeführte Findings C-01…C-81), Live-Test-Bericht vom 10.12.
- Die 9 456 ungeprüften Findings (Anhang B und C) blieben draußen.
- Klassifikation der 1 260 Zeilen mit festem Raster vor dem Lesen: 139 vorab aussortiert (Urteil „offen“
  oder „verworfen“), 216 abgelehnt (kein umsetzbarer Rest, geschützte Naht), 905 weiter. Davon 92 durch
  Regeln ausgeschlossen (Shell-Fenster-Schicht, Native-Bridge, prüfpflichtige Dateien, LCU-Schreibpfad,
  offene Beobachtungen), der Rest ging als Tickets an die Implementer.
- Jeder Implementer musste jedes Finding erst am Code bestätigen. Etwa 210 Ticketpunkte wurden umgesetzt,
  etwa 190 mit Begründung übersprungen (Verhalten der Kopien weicht ab, von Tests benutzt, bereits weg).
  Die Berichte je Ticket liegen in `reports/`.

## Entfernte Codezeilen

| Bereich | hinzu | entfernt | netto |
|---|---|---|---|
| `companion-core/src` | 728 | 799 | −71 |
| `companion-backend/src` | 1 416 | 1 015 | +401 |
| `companion-app/src` | 581 | 944 | −363 |
| `companion-overlay/src` | 169 | 322 | −153 |
| `companion-ipc/src`, `companion-win/src` | 3 | 26 | −23 |
| CSS (`companion-app/assets`) | 15 | 183 | −168 |
| Rust-Tests (`crates/*/tests`) | 1 764 | 2 657 | −893 |
| `tests/preview`, `scripts` | 70 | 1 089 | −1 019 |
| **Gesamt ohne Doku und Lockfiles** | **4 791** | **7 057** | **−2 266** |

- Das Plus im Backend sind die drei Fixes mit ihren Tests (Scoreboard-Erkennung +530, Asset-Abruf, Guard-Test
  411 Zeilen) und `js_value.rs` im Core (366 Zeilen, davon gut die Hälfte Tabellentests).
- Zusätzlich liegen rund 1 700 Zeilen von `companion-core` hinter dem Feature `test-support` und fehlen im
  ausgelieferten Build, ohne gelöscht zu sein. `cargo tree` zeigt `companion-core` im normalen App-Build ohne
  Features.

## Entfernte Dateien

- `crates/companion-overlay/tests/fixtures/legacy-item-diff.css` (verwaiste Fixture, kein Leser)
- `scripts/cutover-check.mjs`, `scripts/merge-mapping.mjs` (Einmal-Skripte ohne Aufrufer)

Neu: `crates/companion-core/src/js_value.rs`, `crates/companion-overlay/src/panels/text.rs`,
`crates/companion-backend/tests/lcu_write_guard.rs`, `crates/companion-app/src/champs/test_support.rs`,
vier gemeinsame Testhelfer-Dateien unter `tests/common`.

## Entfernte Dependencies

- `rusqlite` aus `companion-app` (kein Gebrauch in `src` oder `tests`)
- `serde_json` aus `companion-win`
- Windows-Feature `Win32_System_JobObjects` aus `companion-backend` (die App aktiviert es selbst)
- `futures-core` im Overlay nur noch Dev-Dependency
- Lock: `serde_json` 1.0.157, `pin-project-lite` 0.2.19, `owned_ttf_parser` 0.25.3, `serde` 1.0.230 (App).
  `cargo audit` läuft für beide Lockfiles ohne Fund durch.

## Entfernte Tests

| Test | Grund |
|---|---|
| 23 Playwright-Tests aus `preview.spec.js` (7), `interaction-contract.spec.js` (3), `profile-repair.spec.js` (10), `overlay-control.spec.js` (3) | standen als `omitted` in `next-parity.json` und liefen nie; Titel in `reports/W1-js-tooling.md` |
| `a_publish_right_after_subscribing_is_received` (`events.rs`) | körpergleich mit `subscriber_receives_the_event_with_untouched_payload` |
| 3 Tests zu `ReemitFilter` (`events.rs`) | prüften nur den entfernten Typ |
| 2 Tests zu `quit_sequence` (`startup.rs`) | prüften nur die entfernte Funktion; die gelebte Reihenfolge prüft `desktop_quit.rs` |
| `hold_and_hotkey_changes_ask_for_the_polled_keys_and_nothing_else_does` (Core) | prüfte nur den entfernten Rückgabewert `poll_keys`; der echte Weg `push_polled_keys` bleibt getestet |

Einzelne entfernte Assertions: zwei Zeilen auf `poll_keys`, eine auf `sanitized_for_write` (gleich
`normalized()`, dieselbe Aussage steht eine Zeile darüber). Zwei Integrationstests verloren nur die Zeilen,
die entfernte Felder beschrieben (`champion_scope`, `banner`).

Testanzahl (Attribute): Core 620 → 627, Backend 840 → 858, App 678 → 678, Overlay 872 → 872, ipc 120 → 120,
win 10 → 10. Playwright vorher und nachher 418 + 4 laufende Fälle.

## Vereinfachte Implementierungen

- **JS-Semantik-Helfer:** `truthy`, `Number`, `String`, Whitespace an einer Stelle (`js_value.rs`). Nur
  Kopien, die für jede Eingabe gleich antworten; vier abweichende Kopien bleiben mit Kommentar zur Abweichung.
- **Backend:** Loading-Enums sind die `companion-ipc`-Typen (gleiches JSON), ein Keyed-Lock, ein `tier_rank`,
  ein Timeline-Cache-Code für zwei Tabellen, eine Teilnehmerauflösung, ein Metadaten-Lader für Skins und
  CDragon, Transportvergleich über `Lcu ==`.
- **Core:** `role_key`, `normalize_role`, `replace_tokens`, Zeit-Buckets, Build-Auswahl im Next-Buy.
- **App:** ein `StateCell`, gecachtes `Rc<Assets>` im Live- und Draft-Board statt Katalogkopie je Tick,
  `DesktopBackend::subscribe` nutzt den Strom des In-Process-Backends.
- **Overlay:** ein Text-Layout, ein Bold-Fallback, eine Systemuhr; die ungenutzte `Backend`-Fassade der Pipe
  und der unerreichbare Panel-Fallback sind weg.
- **Tests:** DOM-Kanonisierung, Event-Fakes, Preview-Harness, Golden-Loader, Font-Installation, Roundtrip-Helfer
  je einmal in `tests/common`.

## Geänderte Komponenten

- **Scoreboard-Erkennung (`scoreboard_probe.rs`):** Patch-Fallback über den LCU (lesend), einmalige Warnung je
  blockiertem Grund, Info-Zeile beim Speichern, kein Überschreiben des Caches nach Lesefehler.
- **Sammlungsbilder (`game_watcher.rs`):** jede Weiterleitung wird vor dem Folgen geprüft, Abbruch ab 5 MiB.
- **LCU-Schreibschutz:** `tests/lcu_write_guard.rs`.
- Bereinigt: alle sechs Crates, CSS, Playwright-Specs, Skripte, Doku (CRATES, DEVELOPMENT, INGAME_OVERLAYS,
  GLOSSARY, README, design-sync, Mapping-Tabellen), Manifeste.
- Unverändert: IPC-Namen und Payloads, Storage-Keys, Migrationen, CLI-Flags, Goldens und Snapshots,
  `hold_keys.rs`, `game_config.rs`. In `lcu_client.rs`, `live_client.rs`, `win_overlay.rs` nur: zwei nur
  geschriebene Felder entfernt, `==` statt Feldvergleich, eine tote Funktion entfernt, Tests auf `tempfile`.

## Erfolgreiche Tests

| Gate | Baseline (`ec8b485`) | Nachher |
|---|---|---|
| `cargo fmt --check` (beide Workspaces) | ok | ok |
| Clippy `-D warnings`, alle Targets | ok | ok |
| Clippy `-D warnings` ohne `test-support` (lib, bins) | – | ok |
| `cargo check` wasm32 (App-Lib) | – | ok |
| Wurzel-Tests (core, ipc, backend, win) | 1 570, 19 ignoriert | 1 595, 19 ignoriert |
| Overlay-Tests (ein Thread) | 924 | 924 |
| App-Tests | 678 | 678 |
| `npm test` inkl. `mapping-check` | ok (mapping-check: 12 Probleme, nicht im Gate) | ok, 0 Probleme |
| `npm run design` | – | ok |
| Playwright `test:next` | 409 bestanden, 8 fehlgeschlagen, 1 flaky | 417 bestanden, 1 flaky (im Wiederholungslauf grün), 0 fehlgeschlagen |
| Playwright `test:standalone` | 4 | 4 |
| Coverage Wurzel (Zeilen / Funktionen) | 84,78 % / 83,49 % | 85,04 % / 83,83 % |
| Coverage App (Zeilen / Funktionen) | 74,66 % / 73,76 % | 74,81 % / 73,75 % |
| `cargo audit` (beide Lockfiles) | 3 Advisories | 0 |

Playwright lief unter Windows in einem zweiten Worktree auf dem jeweiligen Commit. Die Baseline dort legte für drei Screenshot-Tests die fehlenden Windows-Bilder an; die Läufe danach vergleichen gegen diese Bilder und bestehen, die CSS-Bereinigung hat dort also nichts sichtbar verändert. Zwischenstand `f332b81`: 418 bestanden. Endstand `325cfb9`: 417 bestanden, `history.spec.js:504` (kein horizontaler Überlauf bei 1080×720) erst im Wiederholungslauf. Die übrigen Baseline-Fehler traten nicht mehr auf; sie fielen in die Zeit, in der 21 Agenten und die Baseline-Builds parallel liefen [INFERENCE: Zeitüberschreitungen unter Last].

Release-Build 50 (`npm run live:build`) gebaut; `overlay --selftest` mit wgpu und glow sowie `--smoke` enden mit 0.

Reviews: sechs Abschnitts-Reviews (GPT-6.1 Sol) nach Welle 1, eines nach Welle 2, drei Gesamt-Reviews
(Opus 5.5 high). Ein echter Fund: `RelicGeometry.source` war als „nie gelesen“ entfernt worden, nimmt aber
über `PartialEq` an der Tracker-Invalidierung teil; wiederhergestellt und mit Test belegt. Alle weiteren
Funde waren klein und sind behoben. Endurteile: APPROVED.

## Verbleibende Risiken

1. **Item-Diff im Spiel nicht abgenommen.** Dass der fehlende Patch die Ursache war, ist abgeleitet. Das
   nächste Spiel zeigt es: entweder erscheint `scoreboardGeometry_v1`, oder das Log nennt den Grund.
2. **Verhalten nur im Spiel sichtbar:** gemeinsame `Rc<Assets>` nach einem Patchwechsel, Text-Layout der
   Jungle-Panels im Move-Mode, `owned_ttf_parser` 0.25.3 als Schrift-Parser des Overlays (Snapshots gleich).
3. **Zurückgestellt, weil ein Test es festhält oder die Dateien lokal liegen:** `data-tauri-drag-region`
   (ein SSR-Test prüft das Attribut), drei `.gitignore`-Muster (die alten HTML-Dateien liegen im Ordner).
4. **Nicht umgesetzt (keine Freigabe oder offene Beobachtung):** Shell-Fenster-Schicht (C-71), Native-Bridge
   (C-72), HTML-Fallback der Trends (E7), `js_round`-Varianten (O3), Stiefel-Listen (O4), LCU-Request-Builder
   (C-58), Win32-Zwillingstypen (C-64), Archivierung der Tickets (C-48), Herkunftskommentare (C-47),
   tautologische Tests, Workspace-Zusammenlegung (C-43).
5. **Test-only-API, die öffentlich bleibt:** Backend (`catalog_args`, `init_storage`, Static-Data-Wrapper),
   Overlay (`finish_load`, `load_item_db`, Uhr-Seams, `demo_panel`), ipc (`ServerSession::serve`), App
   (`manifest_told`, `live_page_peek`). Sie werden von Integrationstests benutzt; das Feature `test-support`
   deckt bisher nur `companion-core` ab.
6. **Linux-CI:** Der Job `linux-core` war vor dem Cleanup rot (C-01) und wurde auf deine Ansage nicht
   bearbeitet.
7. **Modelle:** `ember-impl` und `sol-review` liegen als Agent-Dateien unter `~/.omp/agent/agents/`. Die
   OpenRouter-Variante von Ember löst nur über den Modellparameter je Aufruf auf, nicht über das Frontmatter.
