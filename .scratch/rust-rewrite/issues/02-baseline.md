# 02 — Baseline festhalten
Status: ready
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
