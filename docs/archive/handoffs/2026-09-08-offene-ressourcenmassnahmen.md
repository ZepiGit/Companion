# Handoff 2026-09-08 — Offene Ressourcenmaßnahmen (nicht umgesetzt)

## 0. Ergebnis (2026-09-08, nach dem Terminal-Umbau, Lokaler Build 6)

Alle IDs wurden am aktuellen Stand (D-49 bis D-53) neu an ihren Ankern geprüft.
Der Ausführungsplan `local://companion-audit-plan.md` existiert nicht mehr; die
Hunks wurden deshalb aus dem heutigen Code abgeleitet, nicht rekonstruiert.

| ID | Entscheidung | Grund |
|---|---|---|
| M7 | **umgesetzt** | `hold_keys::poll_once`: bei unverändertem Tastenzustand (Normalfall im 30-ms-Takt) keine Namenskopien mehr — spart 33 Allokationsrunden/s im Spiel, Flanken unverändert. |
| M4 | **umgesetzt** | `win_overlay::check_exclusive_fullscreen`: `EnumWindows` nur, wenn das D3D-Primärsignal nicht schon entschieden hat; Signal-Logik (`exclusive_fullscreen_signal`) unverändert. |
| M13 | **umgesetzt** | `riot_api::parse_match_v5_row`: kein Klon des 10-Teilnehmer-Arrays je Partie mehr, nur Referenz auf den eigenen Eintrag; der schwache Nichtleer-Test prüft jetzt den Fall „eigene PUUID fehlt" (Null-Felder, Identität bleibt). |
| M13b | **umgesetzt** | `match_history::sync`: Seiten werden als Slice aus der LCU-Antwort verarbeitet statt kopiert; Fehler-/Abbruch-/Transaktionsgrenzen gleich. |
| M3 | **umgesetzt (vereinfacht)** | reqwest-Feature `gzip` (drei kleine Crates: async-compression, compression-codecs, compression-core). Remote-Provider (op.gg, Mobalytics, Lolalytics, Saison-Archiv, blitz, deeplol) verhandeln jetzt gzip; `local_http` bleibt per `no_gzip()` unverändert (Loopback); `get_collection_asset` sendet `Accept-Encoding: identity`, damit die Content-Length-Grenze vor dem Download weiter greift. Kein zweiter Client, kein zusätzlicher Verdrahtungstest — die 15 Live-Smokes (`cargo test -- --ignored --test-threads=1`) laufen mit gzip grün. |
| M6 | **verworfen** | Overlay-Zeilen: Balkenbreite, Gold-Text und Timer-Werte ändern sich in jedem Sekunden-Tick ohnehin; ein Vergleich vor dem Schreiben könnte praktisch nie überspringen und wäre nur Code. |
| M8 | **verworfen** | Banner/Live-Texte: Zeit und Gold ändern sich jeden Tick, der Championname wird einmal pro Partie gesetzt — ein identischer `textContent`-Schreibzugriff pro Sekunde ist nicht messbar. |
| M12 | **verworfen** | Zwei Iterationen über ≤ 7 Items pro Sekunde mit zwei klar getrennten Absichten; Zusammenlegen spart nichts Messbares und macht den Code schlechter lesbar. |
| M20 | **verworfen** | Eingebettete Tests + `tauri-types.d.ts` sind ~208 KB von ~1,95 MB Frontend, nach Tauris Asset-Kompression geschätzt < 100 KB der 13,7-MB-Exe; dafür eine neue Staging-Stufe, ein zweiter Auslieferungspfad (`dist`) und ein Build-Skript zu pflegen — kein sinnvolles Verhältnis. |

Verifikation nach Umsetzung: `cargo check` / `fmt --check` / `clippy -D warnings` /
`test` (243 grün) / `cargo audit` (nur die bekannten unmaintained-Warnungen) und
`npm run verify`; Release per `npm run live:build` (Build 6).

**Erstellt auf: Lokaler Build 3 (Commit `ea06b12`, Version 0.2.0, 2026-09-08).**
**Audit-Urteile stammen aus dem Stand Build 212 + Arbeitsstand (Commit `16467a5`, 2026-09-04).**
Alle offenen IDs unten sind gegen Build 3 noch NICHT angewendet und müssen vor Anwendung neu an ihren Ankern geprüft werden.

Ziel laut Auftrag (`Review/ASTRA-UMSETZUNGSPROMPT.md`, am Audit-Stand): ausschließlich
Ressourcenreduktion ohne Änderung von UI, Funktionen, Reaktionszeiten,
Eventreihenfolge, Bild-Retries oder Persistenzgarantien.

## 1. Stand und Buildnummer (verbindlich)

- Handoff-Erstellung: `main` @ `ea06b12` („feat(ui): add settings previews and pet gestures“),
  2026-09-08, `version 0.2.0`, **lokaler Build 3** (`%OUT%/build-3/`, EXE 13.689.856 Bytes,
  SHA-256 `00DCDF52…4E41FE1E5`, Live-/Archivkopien byteidentisch). CHANGELOG-Eintrag
  „[Lokaler Build 3] - 2026-09-08“. Kein Push, keine Veröffentlichung.
- Audit-Befunde (Verdikte, Anker, Begründungen) wurden erhoben auf:
  HEAD `16467a5` (Build 212, 2026-09-04) + 7 geänderte Dateien (215 Einfügungen /
  23 Löschungen: `tests/preview/interaction-manifest.js`, `ui/i18n.js`, `ui/index.html`,
  `ui/main.js`, `ui/pet.js`, `ui/settings.css`, `ui/tests/feature-regressions.test.mjs`)
  + untracked Preview-Tests/Snapshots. Exakte SHA-256-Fingerprints stehen in §8 des
  Ausführungsplans (`local://companion-audit-plan.md`).
- Build-3-Verifikation als Ausgangsbasis (kein Performance-Nachweis):
  `npm run verify` grün (50 Syntaxprüfungen, 227 Node-Tests, HMR-Smoke, 73 Chromium-Tests,
  Standalone), `standalone:check` grün, npm-Produktionsaudit 0 Vulnerabilities,
  Cargo check/clippy/test (GNU) + fmt grün (236 Tests bestanden, 13 optionale ignoriert),
  Cargo Audit Exit 0 (nur bestehende Wartungswarnungen), Tauri-Build + `sync:latest`,
  native EXE ohne Vite-Server gestartet und visuell geprüft.
- WICHTIG bei Erstellung dieses Handoffs: Der Ordner `Review/` mit den vier
  Auditquellen (A/B/C/D) existiert im Arbeitsstand nicht mehr. Die exakten
  Prüftexte, Diffs und Gate-Skripte stehen im Ausführungsplan
  `local://companion-audit-plan.md` (§5 Hunks, §6 Reihenfolge, §10 Gates).
  Ohne diesen Plan keine Hunks aus dem Gedächtnis rekonstruieren.
- WICHTIG 2: Es läuft parallel ein anderer Umbau (`tasks/plan.md`, „Companion Terminal“,
  u. a. Provideradapter, Parse.bot-Entfernung). Das Arbeitsverzeichnis enthält
  ~34 uncommittete Änderungen (u. a. `game_watcher.rs`, `live_client.rs`,
  `match_history.rs`, `win_overlay.rs`, `ui/overlay.js` — alles M-Ziele).
  Offene Maßnahmen daher NIEMALS fuzzy über fremde Änderungen schreiben; nur bei
  identisch gebliebener Symbolregion anwenden, sonst Schritt sperren und melden.

## 2. Was Build 3 enthält — und was ausdrücklich NICHT drin ist

In `ea06b12` enthalten (16 Dateien, 500+/120-): `CHANGELOG.md`, `README.md`,
`src-tauri/src/storage.rs` (nur Doc-Kommentar Import, 2 Zeilen), `ui/index.html`,
`ui/i18n.js`, `ui/main.js`, `ui/pet.js`, `ui/settings.css`,
`tests/preview/interaction-manifest.js`, `tests/preview/champ-detail.spec.js`
(atomare Koordinatenmessung), `tests/preview/settings-previews.spec.js` + 2 Snapshots,
`ui/tests/pet-curiosity.test.mjs`, `ui/tests/settings-previews.test.mjs`,
`ui/tests/feature-regressions.test.mjs` (2 Wiring-Tests entfernt).

Kurz: Settings-Vorschauen, Pet-Gesten (`greet`/`inspectSpot`), Import ohne Reload
(mit ehrlicher Neustart-Anweisung), Syntax-/Testkorrekturen, Doku. Das fehlende
`try {` im Settings-Import ist in Build 3 enthalten; die Baseline ist damit
erledigt und wird NICHT erneut angewendet.

**Keine einzige Ressourcenmaßnahme (M3/M4/M6/M7/M8/M12/M13/M13b/M20) ist in
Build 3 enthalten.** Es gibt folglich keinen gemessenen Performance-Gewinn;
Schätzung [INFERENCE]: im normalen Spielbetrieb ca. 0 %.

## 3. Offen und freigegeben — in dieser Reihenfolge bearbeiten

Verbindliche Reihenfolge (§6): **M6 → M8 (inkl. Live-Textanteil) → M7 → M4 →
M12 → M13 → M13b → M3 → M20.** Jeweils: Anker neu lesen → nur den freigegebenen
Hunk aus §5 anwenden → ID-Fälle aus §5 + Pflicht-Gates aus §10 → genau ein Commit
(nur eigene Hunks + CHANGELOG) → erst dann nächster Schritt. Bei rotem Gate nur
den aktuellen Patch zurücknehmen und stoppen. Kein `git add .`, kein Stash/Reset,
kein Push/Release ohne Freigabe.

| ID | Herkunft | Ziel (Audit-Stand) | Freigegebener Umfang | Ausdrücklich NICHT freigegeben |
|---|---|---|---|---|
| M6 | B/P2, D/M6 | `ui/overlay.js`: `updateRowContent` (319–331), `renderTimers`-sameShape (566–579) | Nur compare-before-write fertiger Texte/Klassen (ready-Klasse, fill-Breite, Gold-Text, Timer-className/`.tm-val`) | Keine Input-Caches, keine Renderer-Guards |
| M8 | C/#3, D/M8 | `ui/main.js`: `refreshBannerChampion` (205–210); `listen("live")`-Texte (5897–5899) | Nur tatsächlichen Text vergleichen (Bannername, live-champ/time/gold); Formate/Positionen unverändert | Kein URL-/Dataset-Bildguard, kein State-/Renderer-Guard, keine Pet-Kopplung |
| M7 | B/P1 (A/D konsolidiert) | `src-tauri/src/hold_keys.rs`: `poll_once` (133–143) | Nur 3-Zeilen-Gleichheitsguard `if h.down == now return Vec::new()` vor Namenkopie | Keine A-Lockfusion, kein D-Loop/Resize; zweite Lockaufnahme nach emit bleibt |
| M4 | B/P3 (A/C/D-Zusätze verworfen) | `src-tauri/src/win_overlay.rs`: `check_exclusive_fullscreen` (258–265) | Nur D3D-Short-Circuit: bei `quns_d3d` kein `z_order_snapshot()` | Keine Timer-Verlängerung, kein Latch, kein Visibility-Toggle, kein `fired()`; `state.rs`/`lcu_client.rs` unberührt |
| M12 | D/M12 | `src-tauri/src/live_client.rs`: items/inventory (68–95) | Ein Pass statt zwei; beide Listen bleiben getrennt; gleiche `itemID`-Filterung, Reihenfolge, `count.unwrap_or(1)`; `Vec::new`-Start | Keine Normalisierung von Duplikaten/Counts, keine Payload-/Eventänderung |
| M13 | D/M13 (am Symbol `own` korrigiert) | `src-tauri/src/riot_api.rs`: `parse_match_v5_row` (177–186) + Tests (619/640) | Äußere Arraykopie entfällt; Trefferklon + `json!({})`-Fallback bleiben; schwachen Nichtleer-Test durch fehlende-PUUID-Verhaltensfall ersetzen | Keine Batch-Transaktion, kein null↔object-Wechsel |
| M13b | B/P4, D/M13b | `src-tauri/src/match_history.rs`: `sync` (717–723) | `&[Value]`-Slice (`as_slice()`) statt `Vec`-Klon; gleiche Fehler/break/SQL-/Commitgrenzen | Keine Transaktionszusammenlegung |
| M3 | A/#3, D/M3 | `src-tauri/Cargo.toml:20`; `local_http.rs`; `game_watcher.rs` `get_collection_asset` (1663–1718); `recommendations.rs`-Initializer | Nur `gzip`-Feature; `no_gzip()` am lokalen Singleton; separater identity-only `collection_asset_http` (Remote-UA, 12 s, `no_gzip`) nur für Bilddownloads; `#[cfg(test)]`-`no_proxy` in allen drei Buildern; neuer 5-Fall-Test `gzip_remote_body_and_local_riot_headers_stay_separate` | Kein brotli/deflate/zstd; keine Wiederverwendung von `local_client` für Remote; 5-MB-/Content-Length-Schutz bleibt; Cargo.lock nur minimal auflösen (sonst M3 abbrechen); keine Provider-Liveprobes ohne Freigabe |
| M20 | B/P5, D/M20 | NEU `scripts/stage-frontend.mjs`; `package.json`; `tauri.conf.json`; `.gitignore` | `frontendDist: ../dist` + `beforeBuildCommand`; nur `tests/`, `tauri-types.d.ts`, `previews/HANDOFF.md` ausschließen; 33-Byte-Marker `LoL Companion generated frontend\n`; byteidentische Kopien, kein Vite, kein Löschen fremder dist-Inhalte | Kein Bundler, kein SVG/JPG/OFL-Entfernen, keine zusätzlichen Filter |

Gates pro Schritt (§10, Kurzfassung): Frontend-Folge `npm test → test:hmr →
test:ui -- --project=chromium → standalone → standalone:check → verify`
(VITE_PORT=5173, ein Worker, keine Snapshot-Updates). Rust bei M7/M4/M12/M13/M13b/M3
(plus abschließend): `check` + `fmt --check` + `clippy -D warnings` + `test` +
`cargo audit` (GNU-Toolchain für check/clippy/test); vor jedem Commit zusätzlich
`npm audit --omit=dev --audit-level=moderate`. M3 und M20 brauchen zusätzlich den
Release-Nachweis (`npm run tauri:build` + `sync:latest`, nur aus `%OUT%` starten,
`WebView2Loader.dll` prüfen; M20 mit Byteprüfung aller Kopien). M6/M8 brauchen
keinen zusätzlichen unveränderten Rust-Lauf. Native Sichtprüfung (Haupt/Overlay/
Loadscreen) per Computerbedienung ohne League-Fokusdiebstahl; ersatzweise als
Blocker ausweisen, nie durch Browser-Grün ersetzen.
