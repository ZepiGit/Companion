# Baseline — Gates vor dem Umbau

Stand: 2026-11-11 · Branch `rewrite/p0-fundament` (Commit `25e1064 chore: add local gates script`) · gemessen in Ticket 02, vor der ersten Quellcode-Änderung des Rewrites.

## Umgebung

| Werkzeug | Version |
|---|---|
| rustc | 1.99.1 (58cf8f9c3 2026-10-13) — kein globales rustup-Default; Auflösung über `src-tauri/rust-toolchain.toml` (channel `1.99.1`) |
| cargo | 1.99.1 (5f94df478 2026-08-27) |
| Rust-Targets installiert | `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-gnu`, `wasm32-unknown-unknown` |
| node | v26.7.0 (npm 11.19.0) |
| Playwright | 1.62.1 (`@playwright/test`, gebündeltes Chromium) |
| gcc | gcc (Ubuntu 13.3.0-6ubuntu2~24.04.1) 13.3.0 |
| mingw | x86_64-w64-mingw32-gcc (GCC) 13-win32 |
| wine | 9.0~repack-4build3 (Pakete `wine` + `wine64`, für Ticket 02/D1 nachinstalliert; kein wine32/i386 — 64-bit-Prefix) |

VM: Ubuntu 24.04 (GCP, Kernel 7.0.0-1014-gcp), headless.

## Gates

Ergebnisse von `scripts/gates.sh <stufe>`, gemessen am 2026-11-11:

| Stufe | Ergebnis | Zahl |
|---|---|---|
| `rust` | grün (Exit 0) | `cargo fmt --all -- --check`; `NEUTRAL_CRATES` noch leer → 0 Crates, 0 Tests |
| `win` | grün (Exit 0) | clippy `-D warnings`, `--target x86_64-pc-windows-gnu`, `--all-targets --all-features`; 1 Workspace-Crate (`lol-companion`), 0 Warnungen |
| `js` | grün (Exit 0) | 709/709 bestanden (`node --test ui/tests/*.test.mjs`, inkl. `check:js`) |
| `live` | rot (Exit 1) | HMR-Smoke grün (einzeln Exit 0); Playwright-Lauf 1: 174/183, 9 rot; Lauf 2: 180/183, 3 rot — Details unter „Rote Live-Suite-Tests" |
| `supply` | grün (Exit 0) | `cargo deny check` + `cargo audit --ignore RUSTSEC-2026-0459`; 7 allowed warnings (die in `deny.toml` dokumentierten Ignores) |

Zusatzmessung (Ticket-Schritt 3): `npm run standalone` — Exit 0; drei Artefakte gebaut (`lolcompanion_app.html` 2 314 682 B, `lolcompanion_overlay.html` 935 076 B, `lolcompanion_loadscreen.html` 975 666 B, Hash `fb65f3ce56e5f809`).

## Rote Live-Suite-Tests

Methodik: Lauf 1 = `scripts/gates.sh live` (HMR-Smoke + volle Playwright-Suite, 1 Worker, `--retries=0` lokal). Jeder rote Test wurde danach einzeln ein zweites Mal gestartet (`npx playwright test <datei>:<zeile> --retries=0`) und zusätzlich in einem zweiten vollen Lauf (`npm run test:ui`) beobachtet. Bewertung „stabil/flaky" folgt der Ticket-Vorgabe (Ergebnis des Einzelllaufs).

| Spec:Zeile | Titel | Verdict | Fehlerzeile |
|---|---|---|---|
| tests/preview/champ-detail.spec.js:63:5 | Champs-Detailseite ist eine durchgehende Seite mit Scroll-Shortcuts | flaky | Lauf 1 nicht protokolliert (Ausgabe war gekürzt); reproduziert im kombinierten Nachlauf: `Error: expect(page).toHaveScreenshot(expected) failed` — `35 pixels (ratio 0.01 of all image pixels) are different.` (Snapshot `champs-continuous-ahri.png`) |
| tests/preview/preview.spec.js:15:5 | main preview boots without Tauri and exposes navigation | flaky | keine wörtliche Fehlerzeile aus Lauf 1 erhalten (Log gekürzt); Einzelllauf grün, Lauf 2 grün |
| tests/preview/preview.spec.js:267:5 | champion-select fixtures render Ahri and Jinx recommendations | flaky | wie oben: aus Lauf 1 nichts erhalten; Einzelllauf grün, Lauf 2 grün |
| tests/preview/preview.spec.js:365:5 | in-game Jinx fixture renders the live tab in the tight Terminal look | flaky | wie oben |
| tests/preview/preview.spec.js:443:5 | loadscreen fixture renders both teams | flaky | wie oben |
| tests/preview/preview.spec.js:456:5 | overlay fixtures render visible, gold-short, full-build, and hidden states | flaky | wie oben |
| tests/preview/settings-previews.spec.js:29:7 | Settings graphics fit and retain toggle behavior at 1080 | flaky (in beiden vollen Läufen rot) | Lauf 2, erster Fehler: `Error: Test timeout of 30000ms exceeded` bei `settings-previews.spec.js:112` (`expect.poll(... AppStorage.getItem("relicTracker_v1")) ... toBe('{"enabled":true}')`) |
| tests/preview/settings-previews.spec.js:29:7 | Settings graphics fit and retain toggle behavior at 1568 | flaky (in beiden vollen Läufen rot) | Lauf 2, erster Fehler: `Error: locator.click: Test timeout of 30000ms exceeded.` — Click auf `#overlay-card-wards-customize` scheitert an „waiting for element to be visible, enabled and stable" (`openDetails`, settings-previews.spec.js:23) |
| tests/preview/settings-previews.spec.js:315:5 | Settings preview captions and card texts follow every existing language, closed and opened | flaky (in beiden vollen Läufen rot) | Lauf 1: `Error: expect(locator).toContainText(expected) failed` — Expected `"Illustrative preview"`, Received `""` — danach `Protocol error (Runtime.callFunctionOn): Internal server error, session closed.`; Lauf 2: `Error: locator.evaluate: Test timeout of 30000ms exceeded` bei settings-previews.spec.js:322 |
| tests/preview/preview.spec.js:621 | (Titel: preview-Case bei :621) | flaky | Nachträglich aufgetaucht im Ticket-40-Lauf (2026-11-13): im vollen live-Lauf rot, im Einzellauf nach Ticket-02-Methodik grün (1 passed, 4,6 s, --retries=0). Zentral vom Orchestrator als flaky eingestuft; zählt damit zur Baseline. |

Nachtrag (Ticket 39): Die Zeile `tests/preview/jungle-pulse.spec.js:57` ist entfernt. Der Fall war kein Umgebungs-Flake, sondern dasselbe Rennen wie `:29` und `:46`: `pulse()` las `getComputedStyle` per `locator.evaluate` an einem Knoten, den `renderJungle` schon ersetzt hatte, und bekam `""`. In der Spec behoben (`page.evaluate` holt den Knoten und liest die Styles in derselben Aufgabe). Gemessen auf `rewrite/t39` (Chromium-Projekt, `VITE_PORT=6239`, `--repeat-each=20`, `--retries=0`): die geänderte Spec 60/60 grün (je 20 für `:35`, `:52`, `:63`, 4,9 min). Die unveränderte `pulse()` aus `deaf7ed`, als Wegwerf-Spec gegen denselben Server: 25/60 rot, davon `:29` 8/20, `:46` 6/20, `:57` 11/20; alle 25 mit leerem Empfangswert (`""`), also dasselbe Rennen. Die Zeile bleibt draußen.

Befund: Kein Test ist stabil rot im Einzelllauf — alle neun roten Tests aus Lauf 1 bestehen einzeln und (bis auf die drei unten) auch im zweiten Vollauf. Rot konzentriert sich im Gesamtkontext auf die drei langen settings-previews-Tests (30-s-Test-Timeout, 29 s/36 s/30 s im Einzelllauf), dazu Camera-basierte Screenshot-Diffs (`champ-detail`) als zweite, seltener Klasse. Für „Live Suite grün" nach dem Umbau gilt damit: die drei settings-previews-Zeilen (29 ×2, 315) sind die belastbaren Referenzroten; alles darüber hinaus ist neu und zu untersuchen.

## Backend-Tests lokal (Entscheidungspunkt D1)

backend-tests-lokal: nein

Befehl (Ticket-Schritt 4b):

```bash
cd src-tauri && CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --locked --target x86_64-pc-windows-gnu --all-targets --all-features
```

Ablauf (Zeitbox 45 min, bei ~5 min erreicht):

1. `sudo apt-get install -y wine64` — Exit 0, wine 9.0~repack-4build3 installiert.
2. Das Test-Binary **linkt**: 225 Crates kompiliert, Linker (x86_64-w64-mingw32) erzeugt die `*.exe`-Test-Binaries.
3. Das **Lib-Unit-Test-Binary startet** unter wine und besteht vollständig: `test result: ok. 133 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 34.10s` (nebenbei nicht-fatale wine-Meldungen: `err:ole:apartment_createwindowifneeded CreateWindow failed`, headless).
4. Das **Bin-Test-Binary (`--bin lol-companion`) startet nicht**: `process didn't exit successfully: 'wine .../deps/lol_companion-0fd92fef0237849d.exe' (exit status: 53)`, `note: test exited abnormally`. `cargo test` bricht dort ab; die übrigen Test-Targets (Integrationstests) liefen deshalb nicht.

Erste Fehlermeldung wörtlich (direkter Start des Binaries unter wine):

```text
0024:err:module:import_dll Library WebView2Loader.dll (which is needed by L"Z:\\home\\Companion\\src-tauri\\target\\x86_64-pc-windows-gnu\\debug\\deps\\lol_companion-0fd92fef0237849d.exe") not found
0024:err:module:loader_init Importing dlls for L"Z:\\home\\Companion\\src-tauri\\target\\x86_64-pc-windows-gnu\\debug\\deps\\lol_companion-0fd92fef0237849d.exe" failed, status c0000135
```

`c0000135` = STATUS_DLL_NOT_FOUND: das von tauri/wry gelinkte `WebView2Loader.dll` existiert nicht im wine-Prefix. Kein Quellcode wurde geändert, um das zu beheben (Ticket-Grenze).

Bewertung: „ja" wäre nur vertretbar für `cargo test --lib` (133/0/0 unter wine). Der geforderte Befehl mit `--all-targets` endet mit Exit != 0, weil das Bin-Target nicht lädt — daher „nein".
