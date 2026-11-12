# 15 — Core: Minimap-Geometrie
Status: resolved
Blocked by: 10
Phase: P1
Type: task

## Ziel
`companion_core::minimap` projiziert Weltkoordinaten und 280×280-Anker auf das Minimap-Rechteck wie `MinimapGeometry`.

## Lies zuerst
- `ui/minimap-geometry.js` (ganz, 211 Zeilen)
- `ui/tests/minimap-geometry.test.mjs` (18 Fälle)

## Ändere/Erzeuge
- `crates/companion-core/src/minimap.rs`, `tests/minimap.rs`, `tests/golden/minimap.json`, `tools/oracle/cases/minimap.mjs`, `CHANGELOG.md`

## Schritte
1. Fälle: `minimapRect`, `projectWorld`, `resolveGeometry` für Map 11 und 12, mit und ohne Kalibrierung (`minimapCalibration_v1`), bei DPI-Faktor 1, 1.25, 1.5, 2 und den Viewports 1920×1080, 2560×1440, 3840×2160.
2. Typen: `Rect`, `Point`, `Calibration` (serde, camelCase, Form wie der Storage-Wert), `Geometry`.
3. Rechne in `f64` in derselben Reihenfolge wie das JS, damit die Golden-Zahlen exakt treffen.

## Orakel
`tests/golden/minimap.json`. Mutationsprobe wie in Regel 3.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Zuordnungstabelle für alle 18 Fälle im Answer.
- Commit `feat(core): port minimap geometry`.

## Grenzen
Die JSON-Form von `minimapCalibration_v1` bleibt unverändert.

## Answer
Die Arbeit des Tickets ist vollständig und inhaltlich fertig (Orakel, Port, Tests, Mutationsprobe; Gates
`rust` und `js` grün). Blockiert ist nur das vom Auftrag zusätzlich geforderte Gate `win` — durch einen
Fehler, der dieses Ticket nicht berührt (Befund und verifizierter Einzeilen-Fix siehe unten). Kein Commit,
weil Regel 8 den Commit an grüne Gates bindet.

Orakel zuerst (Regel 2): Falldatei `tools/oracle/cases/minimap.mjs` (62 Fälle) → `node tools/oracle/run.mjs`
→ `tests/golden/minimap.json` → dann `src/minimap.rs` → dann `tests/minimap.rs` (Golden-Dispatch + Rust-native
Fail-closed-Matrix). Der erste Lauf der Falldatei zeigte sofort einen eigenen Fehler: `minimapRect` nimmt im JS
ein Options-Objekt, nicht vier Positionsargumente — alle 18 `rect-*`-Fälle kamen als `null` zurück und wurden
korrigiert, bevor der Port begann.

Zuordnungstabelle — die 18 Testfälle von `ui/tests/minimap-geometry.test.mjs`:

| # | JS-Testfall | Abdeckung im Port |
|---|---|---|
| 1 | `1 surface` (6 Funktionen, 4 deep-frozen Tabellen) | alle 6 Funktionen als `pub fn` in `minimap.rs`; Tabellen als `INHIBITOR_ANCHORS_280`, `MAP12_MEASURED_PROFILE`, `OPGG_ARAM_HEAL_ANCHORS_280`, `MAP11_WORLD_SIZE`; `reference_tables_keep_the_raw_js_values` prüft die Rohwerte. Deep-freeze/window-Exposition sind DOM-Semantik ohne core-Äquivalent (Rust-`const` ist unveränderlich). |
| 2 | `1 purity` (frozen Inputs, frische Ergebnisse) | Rust: `&`-Parameter, Rückgabe neuer Werte, Anker-Tabellen werden geklont. Kein Golden-Fall nötig. |
| 3 | `2 formula` M0/M1/M3 rechts/links ohne Runden | Golden `rect-1920-m0-right/flip`, `rect-1920-m1-right/flip`, `rect-1920-m3-right/flip` (6 Fälle, exakt [1640,800,280,280] usw.). |
| 4 | `3 dpi` (physikalisch identisch, css teilt einmal, Ursprung nie addiert) | Golden `rect-1920-m1-dpi1-25/-dpi1-5/-dpi2`, `rect-moved-client-dpi2` (Client x=-1920, y=100). |
| 5 | `4 inhibitor anchors` (6 Rohwerte, left+12, top-Kante) | Golden `anchor-order-top`, `anchor-chaos-bot`, `anchor-non-square-rect`, `anchor-top-edge-280`, `anchor-off-label-null`; alle 6 Rohwerte in `reference_tables_keep_the_raw_js_values`. |
| 6 | `5 world projection` (nur Map 11, 14850, kein Spiegeln, kein Clamping) | Golden `world-origin/corner/center/fractional/flip-rect/map12-null/out-of-world-null/negative-null`; NaN/Inf/Overflow in `project_world_fails_closed_outside_the_world_area`. |
| 7 | `6 layout key` (exaktes Format, Ursprung-frei, sensitiv) | Golden `key-map11/-map12-measured/-moved-window/-flip/-terrain-null/-scale-zero/-client-too-small`; exakte Strings und Negativfälle (639/479, 0-Milli, NaN, Map 13/14) in `layout_key_rejects_and_formats_exactly`. |
| 8 | `7 measured profile` (381×383, 6 Anker, dpi einmal) | Golden `geo-map12-measured-dpi1/-dpi2`; Anker-Punkte (heal:2 = 2339/1267.5, inhib:T1:C = 2256/1326), Profilsperre bei verändertem Kontext in `resolve_geometry_priority…`; OPGG-Rohwerte in `reference_tables…`. |
| 9 | `8 user profile gewinnt, kaputte Einträge blocken, geerbte ignoriert` | Golden `geo-map12-user-dpi1/-dpi2`, `geo-map11-user-wins`, `geo-map12-user-flip-key`, `geo-map12-damaged-user-blocks`, `ref-valid-user-entry`, `ref-invalid-anchors-dropped`, `ref-rect-too-small-null`, `ref-rect-out-of-client-null`, `ref-bounds-1200-ok`; 64/1200-Grenzen in `valid_reference_bounds_match_the_js_contract`. |
| 10 | `9 map-11-Formel, Priorität, fail-closed` | Golden `geo-map11-formula-1920/2560/3840` × dpi 1/1.25/2, `-flip`, `-terrain-null`, `-global-scale-null`, `-scale-milli-0`, `geo-map12-no-key-no-formula`, `geo-map11-hud-null`; Priorität user>measured>formula und Negativfälle (Map 14, hud None, milli −1, Geister-Key) in `resolve_geometry_priority_and_fail_closed_branches`. |
| 11 | `10 fail-closed-Tabelle aller Funktionen` | aufgeteilt: JSON-darstellbare `null`-Fälle im Golden (16 Stück), NaN/Infinity-Fälle in den Rust-Native-Tests. |
| 12 | `11 fc-Matrix minimapRect` | `minimap_rect_fails_closed_on_nan_and_infinity` (NaN/±Inf über alle clientRect-Felder, scale, dpi) + `dpi_overflow_fails_closed_like_number_min_value` (MIN_VALUE). |
| 13 | `11 fc-Matrix projectAnchor280` | `project_anchor280_fails_closed_on_bad_bounds_and_nan` (Grenzen −1/281/257, NaN/Inf, 1.7e308-Overflow). |
| 14 | `11 fc-Matrix projectWorld` | `project_world_fails_closed_outside_the_world_area` (±0.001 außerhalb 14850, NaN/Inf, Overflow). |
| 15 | `11 fc-Matrix layoutKey` | NaN/Inf im Client-Rect in `layout_key_rejects…`; `Number.isInteger` wird vom `i64`-Typ getragen. |
| 16 | `11 fc-Matrix validReference` | Golden `ref-invalid-anchors-dropped` (1.01/−0.01 fliegen, 0/1 bleiben); NaN/Inf-Rect- und Client-Felder in `valid_reference_bounds…`. |
| 17 | `11 fc-Matrix resolveGeometry dpi (user/measured/formula)` | `resolve_geometry_priority…` prüft dpi 0/−1/NaN/Inf auf allen drei Zweigen; Golden `geo-dpi-zero-null`. |
| 18 | `11 dpi overflow` (Number.MIN_VALUE → css Infinity → null) | `dpi_overflow_fails_closed_like_number_min_value`: `f64::from_bits(1)` = 5e-324 = `Number.MIN_VALUE`, auf minimapRect (beide Flips) und user/measured/formula. |

Mutationsprobe (Regel 3): `(7.0 / 18.0)` → `(7.0 / 19.0)` in `minimap_rect`
(`crates/companion-core/src/minimap.rs`). `cargo test -p companion-core --test minimap` rot:
`minimap_reproduces_the_js_golden FAILED — number differs: 265.2631578947368 vs 280` (7 passed, 2 failed).
Konstante zurückgestellt → 9 passed, 0 failed.

Begründungen zu Abweichungen von der JS-1:1-Form (alle im Rahmen der Grenzen):
1. **Orakel-Brücke statt loadUi:** `tools/oracle/load-ui.mjs` (nicht in der Ticket-Dateiliste, daher
   unangetastet) kann `minimap-geometry.js` nicht laden — die Datei weist `window.MinimapGeometry` beim Laden
   zu, die loadUi-Sandbox hat kein `window` (empirisch: `ReferenceError: window is not defined`). Die
   Falldatei folgt dem bestehenden `export-fixtures.mjs`-Präzedenz für window-setzende Skripte: eigene Sandbox
   `{ window, console, Date: FixedDate }` mit dem echten `ui/minimap-geometry.js`, gepinnte Uhr aus
   `load-ui.mjs` wiederverwendet (keine zweite Uhr). Weil run.mjs die Fälle in SEINER Sandbox auswertet, hängt
   die Falldatei einen Host-Dispatcher an das exportierte `FixedDate` (steckt in jeder Oracle-Sandbox als
   `Date`); die Fälle zeichnen `fn: "Date.__minimapOracle"` und nennen die echte Funktion in `args[0]` — das
   Golden bleibt selbsterklärend, `tests/minimap.rs` dispatcht darauf. Jedes Ergebnis ist die echte Ausgabe
   des echten Skripts; `scripts: []` hält den loadUi-Aufruf von run.mjs als No-op.
2. **Typsystem statt `typeof`:** `'11'` (String), `11.5` als mapId, `flip: 0`, `'1'` als scale sind in Rust
   (i32/i64/bool/f64) nicht darstellbar; die JS-Prüfungen dazu trägt der Typ. Alle Wertebereichs-Checks
   (NaN, ±Infinity, Grenzen 640/480, 64/1200, 280, 14850) sind portiert und getestet.
3. **Geerbte Kalibrierungseinträge** (`Object.create({key: entry})`) sind ohne Prototyp-Kette nicht
   darstellbar; `BTreeMap::get` entspricht `hasOwn`. `geo-map12-damaged-user-blocks` pinnt die
   Blockier-Semantik; „geerbt ignoriert" kann in Rust nicht anders als „nicht enthalten" lauten.
4. **NaN/Infinity fehlen in JSON** (stringifizieren zu null): die Fail-closed-Matrizen der JS-Tests 10/11
   laufen als Rust-native Tests in `tests/minimap.rs`, der Rest über das Golden.
5. **`Live`-Modell:** nur die von der Geometrie gelesenen Felder (`mapId`, `mapTerrain`,
   `hud.gameClientRectPx/flipMinimap/minimapScaleMilli/globalScaleMilli`); weitere Feed-Felder (z. B.
   `gameForeground`) ignoriert serde wie das JS die übrigen Eigenschaften. Kein Storage-Vertrag, Form frei.
6. **Dependencies:** keine neuen — `serde`/`serde_json` standen aus Ticket 10 in `Cargo.toml`.
7. **`lib.rs` um eine Zeile ergänzt** (`pub mod minimap;`) — ohne Registrierung existiert das im Ticket
   geforderte Modul nicht; inhaltlich Teil von „Ändere/Erzeuge: crates/companion-core/src/minimap.rs".
8. **CHANGELOG.md bleibt gemäß Orchestrator-Vorgabe unberührt** (Abweichung von der Ticket-Dateiliste);
   die Zeile liefert der Worker-Report.

**Gate `win` — Befund, Versuche, verifizierter Fix (Grund für `Status: blocked`):**

- Drei Läufe von `scripts/gates.sh win` im Worktree, alle Exit 101 mit denselben 10 Fehlern in
  `wgpu-hal v30.0.1` (E0308/E0277, u. a. „expected
  `windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC`, found `D3D12_RESOURCE_DESC`"):
  Lauf 1 (Basis), Lauf 2 nach gezielter Löschung der gpu_allocator-*/wgpu_hal-* Artefakte,
  Lauf 3 nach `rm -rf target/x86_64-pc-windows-gnu`. Der Fehler ist deterministisch, kein Artefakt-Schaden.
- `companion-core` (dieses Ticket) besteht den Cross-Check fehlerfrei; die Fehler entstehen beim Prüflauf von
  `gpu-allocator`/`wgpu-hal`, Abhängigkeiten von `companion-overlay` (Ticket 08).
- Wurzel im committeden `Cargo.lock` (Zeile 2304, unverändert seit `0ec6692`, also nicht durch den Merge
  dieses Branches entstanden): `gpu-allocator 0.28.0` hängt an `windows 0.61.3`, während `wgpu-hal 30.0.1`
  laut Manifest zwingend `windows = "0.62"` (0.62.2) nutzt und seine 0.62-Typen an die gegen 0.61.3
  kompilierte gpu-allocator-API reicht. gpu-allocators Range (`>=0.53, <=0.62`) macht 0.61.3 legal;
  `src-tauri` und `companion-overlay` verlagen selbst `windows = "0.61"` und behalten ihre eigene Instanz.
- **Verifizierter Einzeilen-Fix** (in einer Wegwerf-Kopie unter `/tmp/win-fix-probe` angewendet, die echten
  Dateien unberührt): in `Cargo.lock` ausschließlich in gpu-allocators Abhängigkeitsliste
  `"windows 0.61.3"` → `"windows 0.62.2"` (Diff gegen den Worktree-Lock: exakt eine Zeile). Danach läuft
  `scripts/gates.sh win` (inkl. `--locked`) komplett grün: Exit 0, 0 Fehlerzeilen, `gpu-allocator`,
  `wgpu-hal`, `companion-core`, `companion-overlay` und der Rest des Graphen passen. Zwei Instanzen
  (0.61.3 für src-tauri/overlay, 0.62.2 für den wgpu-Graph) koexistieren legal; keine Manifest- oder
  Code-Änderung nötig.
- Der Fix liegt außerhalb meiner Dateigrenzen (`Cargo.lock` steht nicht in „Ändere/Erzeuge"), deshalb ist er
  hier NICHT angewendet. Dem Orchestrator bleibt: die eine Lockfix-Zeile ziehen (z. B. via
  `cargo update -p windows@0.61.3`-Äquivalent oder direkte Zeile), `win` neu laufen lassen und Ticket 15 dann
  committen. STATE.md (Ticket 08) notiert, dass nach der Orchestrator-Auflösung des Lock-Konflikts nur das
  `rust`-Gate neu geprüft wurde — das `win`-Gate von `rewrite/p0-fundament` war auf dieser Maschine mit
  diesem Lock vermutlich nie grün.

Offen bis Push: nichts (kein Windows-Laufzeitverhalten in diesem Ticket; core ist plattformneutral).
Offen im Worktree: der oben benannte Einzeilen-Lockfix für das `win`-Gate; danach ist dieser Worker-Lauf
commit-fertig (alle Dateien liegen uncommitted im Worktree `rewrite/t15`).

### Nachtrag des Orchestrators

Das `win`-Gate war rot durch einen Lockfile-Fehler aus Ticket 08 (gpu-allocator 0.28.0 auf windows 0.61.3, wgpu-hal 30.0.1 verlangt 0.62.2), den Ticket 20 behoben hat. Nach `git merge --ff-only rewrite/p0-fundament` läuft `scripts/gates.sh win` mit Exit 0 (58,6 s). Deshalb hier committet statt blocked.
