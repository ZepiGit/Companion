# Verifikationslog (sol-verify / Orchestrator)

## Gate A — Ticketprüfung (grok-review)

T1.1–T1.3, T1.5 und T2.1–T2.8: zunächst NO-GO wegen uneinheitlicher Mapquelle. Nach bindendem `mapNumber`-Gate mit `mapId === mapNumber` in PLAN §2.1 und T2.4/T2.5/T2.6: **GO**, Befund geschlossen (`GateATickets`). T1.2-Kalibrierkeys unverändert, kein LCU-Fallback. T2.9: **GO für den Ticketvertrag** nach Abgleich der exakten T2.8-Producer-/T2.9-Consumer-Signatur; kein Produkt-GO und keine Startfreigabe vor realem T2.8-PASS und allen weiteren Vorgängern. T3.1/T3.2/T3.4/T3.5 und T4.1: **GO für die Ticketverträge**, durch GateATickets gegen PLAN/Specs/T2.9 geprüft. Numerische Mapkonsistenz, native Maßfaktoren mit einmaliger DPI-Anwendung, Session-/Requestgenerationen, Fullscreen-Infokarte ohne Switch und sequenzieller Dateibesitz konsistent. Alle Vorbesitzer-PASS bleiben echte Ausführungsvoraussetzungen; kein Produkt-/Build-PASS daraus abgeleitet.

## Gate B (Gesamt-Diff)

| Datum | Reviewer | Urteil | Befund |
|---|---|---|---|
| 2026-10-17 | GateB (grok-review, grok-4.7 xhigh) | **go** | Vanguard-Grenze gehalten (nur WGC, Opt-in default aus, kein RPM/WPM/Toolhelp/SendInput/SetForeground, TOPMOST mit NOACTIVATE). Datenverträge Item/Wards/Inhib/Heal/Augment/Route korrekt. Locks vor await/SQLite freigegeben. Frontend-Disposal korrekt. Keine Findings. README/CHANGELOG/DECISIONS (T4.1) nicht bewertet. |

## E2E-Abnahme nach Welle 5 (2026-10-18)

| Reviewer | Urteil | Befund |
|---|---|---|
| VerifyE2E2 (claude-opus-5-5 high) | **ACCEPT-WITH-OPEN-ITEMS** | F1 Augment-Parität, F2 Routenvorschau-Farben, F3 eigene Inhibitor-Karte im Code geschlossen und getestet (Node 354/354 gezielt, `cargo test storage` 32/32, `augment_overlay` 35/35). Jede Anforderung geliefert, per Michel-Entscheid abgegrenzt (Ult L-15, Fullscreen L-13) oder nur live prüfbar. N1 (W5 nicht von Gate B abgedeckt) → wird durch das finale Gesamtreview (L-28, gpt-6.1-sol-subagent) über den Gesamt-Diff inkl. W5 geschlossen. N2 (Statuszeilen T2.7/T3.3) nachgetragen. |

## Finales Gesamtreview (L-28, 2026-10-19)

| Reviewer | Urteil | Befund |
|---|---|---|
| FinalReview (gpt-6.1-sol-subagent high, per JSONL verifiziert) | GO-WITH-FIXES → **GO** | Gesamt-Diff inkl. W5 (schließt E2E-N1). F1 Medium: `begin_hide(CardsNotVisible)` hielt OCR-Identität über beliebig viele Fehlframes → Signaturkollision Infinity Edge 1336 / Ravenous Hydra 2140 konnte nach 2 Fehlframes falsche Bewertung zeigen (durch W5 eingeführt). Fix FixFinal (deepseek): `consecutive_card_misses`, ab 2. Fehlframe `reset_cards()`, Reset per `note_visible_slots()`; 3 Regressionstests. F2 Low: README-250-ms-Zusage präzisiert. Re-Review: beide geschlossen, keine neuen Defekte. Gates: fmt (korrigiert), clippy sauber, cargo 133 + 494 (19 ignored), `augment_overlay` 38/38 |

## Finaler Release — Build 34 (Orchestrator, 2026-10-19)

| Prüfung | Ergebnis |
|---|---|
| `npm run verify` | exit 0: Node 708/708, HMR, Playwright 183/183, Standalone |
| cargo | fmt ok (nach `cargo fmt`), clippy sauber, test 133 + 494 (19 ignored) |
| `npm run live:build` | Build **34**, `%OUT%\lol-companion.exe` = `build-34` (SHA-256 f56ff5e8e1195883…), DLL beide, `.lnk` |
| CDP-Smoke (isoliert, ohne League) | 12 Gridkinder/Fullscreen zuletzt, Registry 11, Holds 8, Disclosures 11, Inhibitor-Schalter, kein `#inhibitors`-Panel, Relikt off, Route unavailable/Rejection, Augment-Snapshot 25 Keys = Build 33 (Formvergleich beider Exes, `augment_selection.rs` unverändert) |

## Gesamtgates und Release nach Welle 5 (Orchestrator, 2026-10-18)

| Prüfung | Ergebnis |
|---|---|
| `npm run verify` | exit 0: Node 708/708, HMR-Smoke, Playwright 183/183, Standalone |
| cargo (MSVC) | fmt --check ok; clippy `--all-targets --all-features -D warnings` ok; test 133 + 491 pass, 19 ignored |
| `npm run live:build` | exit 0, Build **33**; `%OUT%\lol-companion.exe` = `%OUT%\build-33\lol-companion.exe` (SHA-256 983804d2369b1ba5…), `WebView2Loader.dll` beide (8427b1fc58ec7078…), `.lnk` vorhanden |
| Isolierter CDP-Smoke | WebView2-UserData temp + `--remote-debugging-port=9334`, League nicht laufend. URL `http://tauri.localhost/`, kein Preview-Runtime; Grid 12 Kinder (… timers, **inhibitors**, augments …, fullscreen zuletzt), Registry 11, Holds 8, Disclosures 11; `#inhibitors-toggle` an; Relikt `off`/rev 0; Route unbekannt → `unavailable`, `championKey:7` → Rejection; `get_augment_selection_snapshot` vollständige Form; Overlay: `AugmentSelection.badgeLayout` vorhanden, kein `#inhibitors`-Panel. Instanz beendet, Temp-Ordner gelöscht |
| Seiteneffekt (Grenze) | WebView2-Isolation trennt die Tauri-SQLite **nicht**: Migration v11 lief auf dem echten Profil und leitete `inhibitors_v1="1"` aus `timers_v1="1"` ab — identisch zum ersten regulären Start von Build 33 |
| Nicht belegt | HWND/Z-Order, Loadscreen-Timing, WGC/Relikt-Pixel, Map12-Anker, InhibRespawned, Augment-Hover-Blink/Reroll-Latenz/85-%-Kante, Live-Route |

## Gesamtgates und Release (Orchestrator, 2026-10-17)

| Prüfung | Ergebnis |
|---|---|
| `npm run verify` | exit 0: Node 696/696, HMR-Smoke (isolierter Port), Playwright 183/183, Standalone |
| cargo (MSVC) | fmt --check ok; check ok; clippy `--all-targets --all-features -D warnings` ok; test `--all-targets --all-features` 133 + 473 pass, 19 ignored |
| `npm run live:build` | exit 0, Build **32**; `%OUT%\lol-companion.exe` = `%OUT%\build-32\lol-companion.exe` (SHA-256 c200411021472747…), `WebView2Loader.dll` beide (8427b1fc58ec7078…), `.lnk` vorhanden |
| Isolierter CDP-Smoke | `WEBVIEW2_USER_DATA_FOLDER` temp + `--remote-debugging-port=9333`, League nicht laufend/nicht gestartet. URL `http://tauri.localhost/`, Preview-Runtime fehlt, Grid 11 Kinder (Fullscreen zuletzt), Registry 10, Relikt `off`/rev 0 mit vollständigen Keys, Route unbekannt → `unavailable`, `side:"Blue"` und `championKey:7` → Rejection, `wards_v1`/`jungleRoute_v1` null. Instanz beendet, Temp-Ordner gelöscht. Nur Getter |
| Nicht belegt | sichtbares HWND/Z-Order, Loadscreen-Timing, WGC/Relikt-Pixel, Map12-Anker, InhibRespawned, Live-Route — Live-Abnahme offen |

## Ticketabnahme

| Ticket | Runde | Urteil | Befunde | Abschluss |
|---|---|---|---|---|
| T1.2 | 1 | PARTIAL | B1 Fail-closed-Matrix unvollständig (−Infinity, DPI-Überlauf) | Fix-Ticket T1.2-F1 (sonnet-impl) |
| T1.2 | 2 | PARTIAL → **PASS (Orchestrator)** | B1 geschlossen (149 Fälle, 18/18 Tests). B2 `minimap-geometry.test.mjs:296` übergibt `confirmedFormulaKey` — Orchestrator-Bewertung: Negativtest „unbekannte Option wird ignoriert, Quelle bleibt `formula`“, kein ausgeschlossenes Feature → kein Fix | PASS |
| T1.1 | 1 | **CHANGES_REQUIRED** | 21/21 Card-/Theme-Tests nach Timingkorrektur grün. VerifyCards11X: F1 verlorene Remote-Updates bei Writefehler, F2 alter Bind-Kontext führt deferred Arbeit aus, F3 Jungle-Motiv, F4 geerbte Select-Radien. | FixCards11R1 scheiterte (429); Orchestrator behob F1–F4 direkt, zusätzlich native Ablehnung der Augment-Aufnahme rollt eigene Präferenz zurück. 23/23 Tests. Review VerifyCards11R2 (grok-4.7 xhigh) aktiv |
| T1.1 | 2–3 | CHANGES_REQUIRED → **PASS (Orchestrator)** | VerifyCards11R2: F1–F4 PASS; N1 Live-Write des entsorgten Owners sperrt Nachfolger, N2 Hydrationsfehler vor Guard, N3 Augment-Rollback überschreibt gleichwertige Fremdbestätigung. Alle behoben; Restbefund N1-Erfolgspfad exakt nach Prüfer-Minimalfix (kein `hydrated=false` im verspäteten Erfolg) + Test für späten Erfolg. 19/19 Kartentests | PASS → T1.5 frei |
| T1.5 | 1 | PARTIAL → **PASS (Orchestrator)** | VerifyT15 (grok-4.7): Kriterien 1–12 PASS, i18n bytegleich. F1 `style.css` Profil-/Rec-CSS: nicht im ImplT15-Transcript → vorbestehende Nutzeränderung, bleibt. F2 Standalone-/Overlay-Ketten über Ticket hinaus: korrekt (spiegeln `storage.js`, alte Kette warf beim Boot); T2.9 übernimmt sie als Basis. F3 Quelltext-Pins (Boot-/Standalone-Regex, `builtin("items")`) entfernt; Verhalten via vm-Boot/DOM-Tests gedeckt. Orchestrator: Harness `released-interactions` spiegelt synchronen Mount. `npm test` 497/497 | PASS |
| T1.3 | 1 | FAIL → **PASS (Orchestrator)** | VerifyLoad13 (grok-4.7): L1–L5, L7–L11 PASS; L6 High: nie gebundenes Ziel (`remembered_target=None`) konnte nach 3× Absent `ProcessExited` auslösen. Fix: `next_missing_process_checks(prev, bound, probe)` zählt nur bei gebundenem Ziel; Test um Ungebunden-Fall erweitert. Low: Quellzeilen für L8-Pulsabweichung ergänzt. `cargo test loadscreen` 31/31, Node 9/9 | PASS → T2.1 frei |
| T2.5 | 1 | **CHANGES_REQUIRED** | VerifyRelic25X F1/F2: Framecommit prüfte vergangene Empfangszeit; Livefrische begann erst nach SQLitevorbereitung/Lockwarten. FixRelicFreshX erhält ausschließlich relic_tracker.rs. | Runde 2 **PASS** (VerifyRelic25R2, grok-4.7). Orchestrator: Clippy `needless_range_loop` (relic_vision), `derivable_impls`, `chunks_exact_to_as_chunks` behoben; `too_many_arguments` an `frame` begründet erlaubt. `cargo test relic` 24/24. `dead_code` bleibt bis T2.9-Verdrahtung | PASS |
| T2.7 | 2 | Testkorrektur → **PASS** | `cargo test augment`: 2 Fehler um 1 ULP – Literal `0.09594457988939763` vs. serde_json-Parsing ohne `float_roundtrip`. Erwartung gegen geparsten Fixture-Quellwert (keine Abschwächung: exakte Gleichheit bleibt). 115/115. Abschluss 2026-10-18 nach W5: statisch ohne Produktfindings (VerifyAug27X), `cargo test augment` 59 + 60 grün (3 ignored), E2E nach W5 bestätigt Pickrate/Tier-ID (VerifyE2E2) | **PASS** |
| T3.3 | – | Planungsdokument | Kein Produktcode (L-12/L-15). Abnahme als Dokument: `ult-memory-read-plan.md` mit D-69 *proposed*; E2E nach W5 (VerifyE2E2) als „Descoped-by-decision“ bestätigt | **PASS (Dokument)** |
| T2.1 | 1–2 | FAIL → **PASS (Orchestrator)** | VerifyT21 verglich gegen HEAD (2026-09-24). F1 Zeitfilter/`id`/`killerTeam` und F3/F4 (mock-bootstrap, Pollloop-Hooks) vorbestehend: bereits in `ist-inhib.md:28`/`ist-wards.md:50` vor jeder Implementierung dokumentiert bzw. T1.3. F2 Preview-Eventshape (`liveEvents`, Barracks_T1_C1→ORDER/mid, Dragon/Baron null) und F5 Item-ID 0 vor Slotprüfung + mapId-ohne-mapNumber-Test behoben. `cargo test live_client` 36/36 | PASS → T2.2/T2.3/T2.4 frei |
| T5.2 | 1 | **PASS** | ImplT52 (deepseek-v4.1-flash-1017). VerifyT52 (claude-opus-5-5 high): AK 1–12 PASS, alle Pins mit dem echten Modul in JS-Doubles nachgerechnet; 2 LOW-Testlücken (L1 Kartenrand-Klemmung, L2 Mittelpin nur Karte 1) nachgearbeitet — Fixture-Abstände 353/357 statt 355, daher pro Index gepinnt. Orchestrator: npm 707/707, cargo fmt/clippy sauber, cargo test 133 + 491 (19 ignored), Augment-/Preview-Specs 44/45 + Einzel-Rerun grün (1× Windows `ERR_NO_BUFFER_SPACE`, nicht augmentbezogen), nach Fix Node 44/44 + Augment-Specs 7/7 | PASS |
| T5.2 Ticket | Gate A | NO-GO → **GO** | Autor TixT52 (deepseek-v4.1-flash-1017, Effort high = höchste Stufe des Modells). GateAT52 (claude-opus-5-5 high): 12 Befunde (u. a. +2 px Rahmen in Höhe, IEEE-Rundung 0.7·16.45→11.51, Flicker-Asymmetrie, `width:max-content`, `begin_hide`-Reset) → alle geschlossen; neuer LOW (Seitenrand 3 px in minWidth) ebenfalls nachgearbeitet. Orchestrator rechnete Pins in JS nach (D2 top 620.99/bottom 668.53) | Umsetzung frei |
| T5.1 | 1 | **PASS** | Gate A (GateAT51, gpt-6.1-sol-subagent): NO-GO → NO-GO → GO (Importpfade, Merge-Carry, zeilengruppenweiser Hold, README:638). ImplT51 (claude-sonnet-5-5). VerifyT51: AK 1–9 PASS, keine Funktionsfindings. Orchestrator: `cargo fmt` storage.rs, Cross-Realm-Array in `overlay-w2-contracts.test.mjs:151`, `getInhibitorsEnabled` in zwei Augment-Teststubs. npm 705/705, `cargo test --bin lol-companion storage` 32/32, betroffene Playwright-Specs 69/71 → Grid-Baselines 1080/1568 bewusst regeneriert (neue Inhibitor-Karte, Timers-Text ohne Inhibitor) und visuell geprüft, danach 10/10 | PASS |
| T4.1 | 1–2 | CHANGES REQUIRED → **PASS (Orchestrator)** | Implementer: ImplT41 (Opus, 429) → ImplT41GPT (gpt-6.1-sol, 429; Teiländerungen) → ImplT41Sonnet (claude-sonnet-5-5 high). VerifyT41 (gpt-6.1-sol-subagent high): AK 3–5, 8–12, 15 PASS; F1 `get_jungle_route`-Mocks lösten nicht-stringförmigen `championKey` auf statt abzuweisen; F2 Quelltext-Pins in `settings-previews.test.mjs`. FixT41 behob beide (Node 8/8, runtime-contract 6/6). Orchestrator: `boundaries.spec.js` ohne `ui/tests/` (L-26). Settings-Snapshot: Elementaufnahme scrollte im inneren `#main` (overflow:auto, Zoom 1,44) → Baselines 1568 bis y≈3600 **schwarz** (ungerasterte Kacheln) plus eingestempelte Titelleiste, daher instabil. Aufnahme jetzt über Dokument-Scroll (nur Testlayout), Baselines 1080/1568 neu, visuell geprüft, 2× 10/10 stabil | PASS |
| T3.5 | 1 | **PASS** | VerifyT35 (grok-4.7): 1–10 PASS, keine Findings. Abweichung `get_jungle_route(app: AppHandle, …)` statt `State<'_>` (Tauri 2.11.2: async+Referenz verlangt Result) akzeptiert, Frontendvertrag unverändert. Implementer: npm 697/697, cargo 606 (19 ignored), clippy/fmt sauber, Playwright 67/69 (2 Grid-Baselines). Orchestrator regenerierte `settings-graphics-1080/1568` (10 Karten + Fullscreen-Info) und prüfte visuell | PASS |
| T3.4 | 1 | **PASS** | VerifyT34 (grok-4.7): 1–6 PASS, keine Findings; 4 Mutationen (als Modul gezählt, Autoapply, Proxy ohne Recheck, Observer ohne disconnect) rot. Implementer sol-impl (gpt-6.1-sol-subagent high). 24/24 | PASS → T3.5 frei |
| T2.9 | 1–2 | **PASS** | VerifyT29 (grok-4.7): Kriterien 1–17 PASS inkl. Map-Gate, TTL je Strom, Ward-Update vor hidden-Return, kein 250-s-Inhib, kein manueller Heal, keine lokale Badgekopie, Native ohne neue Zahlen, i18n zeichengenau; `relic_reset_settled` akzeptiert. Fixrunde: Fokus-Test mit echter Tastaturmodalität (2 CSS-px gerastet), `overlay-visible`-Inventare auf Katalog-IDs, Kartenanzahl 7→9 in `preview.spec.js` (Orchestrator). Baselines bewusst regeneriert + visuell geprüft: `settings-graphics-1080/1568` (9 Karten), `overlay-visible` (neuer Itemvergleich), `live-ingame-jinx` (volles Bot-Duo aus 10er-Roster). `cargo fmt` (Orchestrator) auf 9 Fremddateien. Gates: npm 667/667, cargo 566 (19 ignored), clippy/fmt sauber | PASS |
| T3.2 | 1 | FAIL → **PASS (Orchestrator)** | VerifyT32 (grok-4.7): Kriterien 1–6 PASS, Testgruppen 1–3,5–7 PASS; 10 Mutationen rot. Gruppe 4: Off→On-Replay-Regel (Ankunft nicht erneuern) ungetestet, weil Tests Unix+Mono gemeinsam schoben. Neuer Test schiebt nur Mono; Mutation „Replay erneuert Ankunft“ jetzt rot. 46/46 | PASS |
| T3.1 | 1 | **PASS** | VerifyT31 (grok-4.7): 1–5 PASS; Scratch-Crate 20/20, clippy sauber (dead_code nur Scratch-Artefakt). Registrierung/Command/managed State/`dead_code` erst T3.5 | PASS; In-Repo-cargo nach T3.5 |
| T2.2 | 1 | FAIL → **PASS (Orchestrator)** | VerifyT22 (grok-4.7): 1,3–7 PASS. F1 High: Test fing `price`-Fallback nicht → Fall `gold:{total}` + widersprüchliche Preisfelder ⇒ `null`; Mutation (price-Fallback) jetzt rot (33/34). F2 Titel-Fallback „Item difference“ = Bestand `i18n.js:660`; Ticketwortlaut liegt korrekt bei `overlay.itemdiff.difference` → kein Fix. F3 Unvollständig-Zeilenhöhe 14→16px. 34/34 | PASS |
| T2.3 | 1 | CHANGES_REQUIRED → **PASS (Orchestrator)** | VerifyT23 (grok-4.7): 2–7 PASS; Portrait-Fallback (Katalogschlüssel statt fehlendem `champ.id`) und ARIA-Rollen akzeptiert. F1 Quelltext-Scan im Test entfernt (Laufzeit-Traps bleiben). F2 CSS-Vertrag steht verbindlich in `T2.3.md:74-91` für T2.9. 44/44 | PASS |
| T2.4 | 1 | **PASS** | VerifyT24 (grok-4.7): 1–7 PASS; Geometrie gegen T1.2 nachgerechnet; 12 Mutationen (250 s, L0/L2, ORDER/CHAOS, Tie, Date.now, 0:00, Map12-Lane, mapId-Fallback, +12, Roh-ID) rot. 20/20 | PASS; `InhibRespawned`-Auslieferung/OP.GG-Pixel live offen |
| T2.8 | 1 | FAIL → **PASS (Orchestrator)** | VerifyT28: 1–3,5,6,8 PASS. High: `renderBadge` warf bei gültigem Label ohne `choice.rating` → Guard `if (!rating) return null` vor jedem Zugriff + Test (null/undefined). 49/49. Übergabe an T2.9: `fixtures.js` Arena `tierId`/`pickRate` setzen; Alt-Tab-/Hide-Integration am echten Overlay neu belegen | PASS |
| T2.6 | 1 | **PASS** | VerifyT26 (grok-4.7): Kriterien 1–7 PASS; 23 Mutationen (u. a. +12, Erstspawn, 90 statt 92.5, mapId-Fallback, Date.now, floor, Gold ≤30) rot. 9/9 Tests | PASS; Pixel-/Map12-/2,5-s-Livebeleg offen |
| T2.7 | 1 | **Statisch ohne Produktfindings** | VerifyAug27X: Arena-PR/Tier-ID, Null-/Duplikatsemantik und Snapshottransport erfüllt. Vorherstand der umfangreichen Nutzeränderungen verhindert globale Diffzuordnung; kein Scopeverstoß belegt. | Cargo-Prüfungen nach stabiler Welle noch ausstehend; kein Laufzeit-PASS |
