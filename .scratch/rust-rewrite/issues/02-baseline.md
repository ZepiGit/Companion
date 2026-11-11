# 02 — Baseline festhalten
Status: resolved
Blocked by: 01
Phase: P0
Type: task

## Ziel
`.scratch/rust-rewrite/baseline.md` hält fest, welche Gates auf dieser VM vor dem Umbau grün oder rot sind, und beantwortet Entscheidungspunkt D1 (Backend-Tests lokal lauffähig?).

## Lies zuerst
- `.scratch/rust-rewrite/STATE.md` (Entscheidungspunkte)
- `playwright.config.js`, `docs/LIVE_SUITE.md`, `CHANGELOG.md:1-20` (bekannte rote Specs)

## Ändere/Erzeuge
- `.scratch/rust-rewrite/baseline.md` (neu)
- `CHANGELOG.md` (ein Bullet im Phase-0-Block)

## Schritte
1. `scripts/gates.sh js` — notiere die Zahl der Tests.
2. `scripts/gates.sh live` — notiere je rotem Test Spec-Datei, Zeile, Titel und die erste Fehlerzeile. Laufe die roten Tests einzeln ein zweites Mal (`npx playwright test <datei>:<zeile> --retries=0`) und markiere sie als „stabil rot" oder „flaky".
3. `npm run standalone` — Exit-Code notieren.
4. **D1, Zeitbox 45 Minuten:** Versuche, die Backend-Tests lokal zu starten.
   a. `sudo apt-get install -y wine64` (falls das Paket anders heißt: `wine`).
   b. In `src-tauri/`: `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --locked --target x86_64-pc-windows-gnu --all-targets --all-features` — notiere, ob das Test-Binary linkt, startet, und die Zahlen bestanden/fehlgeschlagen/ignoriert.
   c. Linkt oder startet es nicht: notiere die erste Fehlermeldung wörtlich und höre auf. Ändere keinen Quellcode, um es zum Laufen zu bringen.
5. Schreibe `baseline.md` mit diesen Abschnitten: `## Umgebung` (Versionen von rustc, node, Playwright, gcc, mingw), `## Gates` (Tabelle Stufe | Ergebnis | Zahl), `## Rote Live-Suite-Tests` (Tabelle Spec:Zeile | Titel | stabil/flaky | Fehlerzeile), `## Backend-Tests lokal` mit der Zeile `backend-tests-lokal: ja` oder `backend-tests-lokal: nein` und dem Befehl bzw. Grund.

## Orakel
`baseline.md` nennt für jede Stufe aus `scripts/gates.sh` ein Ergebnis, und jede rote Zeile trägt eine wörtliche Fehlermeldung.

## Gates
`scripts/gates.sh js` (die übrigen Stufen sind Gegenstand der Messung, nicht Bedingung).

## Fertig, wenn
- `baseline.md` existiert mit allen vier Abschnitten.
- Die Zeile `backend-tests-lokal:` ist gesetzt und belegt.
- Commit `docs: record the pre-rewrite gate baseline`.

## Grenzen
Reine Messung. Kein Fix an roten Tests, keine Snapshot-Updates.

## Answer

Messung abgeschlossen, `baseline.md` liegt vor. Kernbefunde:

- **Gates:** `rust`, `win`, `supply` je Exit 0; `js` Exit 0 mit 709/709; `live` Exit 1 — HMR-Smoke grün, Playwright Lauf 1: 174/183 (9 rot), Lauf 2: 180/183 (3 rot). `npm run standalone` Exit 0.
- **Rote Live-Suite-Tests:** Alle 9 roten Tests aus Lauf 1 bestehen im Einzelllauf (`npx playwright test <datei>:<zeile> --retries=0`) → alles „flaky", nichts „stabil rot". Wiederkehrend rot in beiden vollen Läufen sind nur die drei langen settings-previews-Tests (29:7 in beiden Viewport-Varianten, 315:5), erster Fehler jeweils `Test timeout of 30000ms exceeded` (Details und wörtliche Fehlerzeilen in baseline.md). Für die fünf preview.spec.js/champ-detail-Roten aus Lauf 1 war die wörtliche Fehlerzeile nicht mehr beschaffbar (die Ausgabe des ersten Laufs war auf die letzten 80 Zeilen gekürzt, die Playwright-Artefakte wurden von den Nachläufen überschrieben); champ-detail.spec.js:63 reproduzierte im kombinierten Nachlauf als Screenshot-Diff (`35 pixels (ratio 0.01 of all image pixels) are different`).
- **D1 (backend-tests-lokal): nein.** wine64 9.0 installiert; `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --locked --target x86_64-pc-windows-gnu --all-targets --all-features` linkt (225 Crates), die Lib-Unit-Tests laufen und bestehen unter wine (133/0/0, 34,10 s), aber das Bin-Test-Binary startet nicht: `err:module:import_dll Library WebView2Loader.dll ... not found`, `err:module:loader_init ... failed, status c0000135` (STATUS_DLL_NOT_FOUND) → Exit 53, `cargo test` bricht ab, die Integrationstests liefen nicht. Zeitbox nach ~5 min am ersten harten Fehler verlassen; kein Quellcode geändert.

Abweichungen von den Schritten:

- Schritt 2 verlangte nur den Einzelllauf der roten Tests. Zusätzlich ausgeführt: ein zweiter voller `npm run test:ui`-Lauf (13,2 min), um die in Lauf 1 verlorenen wörtlichen Fehlerzeilen zu gewinnen (fand 3 statt 9 rote Tests — belegt die Flakiness), und ein kombinierter Nachlauf der sechs Lauf-1-Roten (1 rot: champ-detail Screenshot-Diff). Beide Messungen sind in baseline.md ausgewiesen.
- Für die Umgebungs-Tabelle wurde `scripts/gates.sh rust|win|supply` erneut ausgeführt (Ticket-01-Logbuch bestätigt), damit jede Stufe der Gates-Tabelle auf eigener Messung dieses Tickets beruht.

Mutationsprobe: entfällt — das Ticket erzeugt Mess- und Dokumentationsartefakte, keinen Produktcode.

Abhängigkeiten: keine neuen (wine64 ist ein Systempaket, kein Crate/npm-Dependency).

Offen bis Push: nichts Windows-Laufzeitkritisches; D1 ist bewusst vor CI durch wine beantwortet. Die definitive Bestätigung des fehlenden `WebView2Loader.dll`-Verhaltens auf echtem Windows (wo die DLL geladen wird) holt der erste CI-Lauf.
