# 68 — Overlay: Evidenzalter auf einer monotonen Uhr
Status: resolved
Blocked by: 28
Phase: P3
Type: bug

## Ziel
Gegatete Overlay-Panels gelten im echten Prozess als frisch, solange ihre Daten jünger als die Evidenz-TTL sind. Heute stempelt `crates/companion-overlay/src/main.rs` Events mit Unix-Millisekunden (`now_millis`, `state.apply(&event, Duration::from_millis(now_millis()))` bzw. `apply_event`), `app.rs` vergleicht mit egui `input.time` (Sekunden seit Prozessstart). In `gate.rs` (`fresh`) ergibt `now.checked_sub(received_at)` damit immer `None`: unter Windows ist kein gegatetes Panel je frisch. Die Tests merken es nicht, weil sie beide Zeiten konsistent injizieren.

## Herkunft
Fund aus Ticket 38 (Runde 4, OPEN), vom Orchestrator bestätigt: `main.rs:422` (Unix-ms) gegen `app.rs:392` (egui-Zeit) und `gate.rs:226`.

## Lies zuerst
- `crates/companion-overlay/src/gate.rs` (`fresh`, `EVIDENCE_TTL`), `app.rs` (`gate_input`, `ui`), `main.rs` (`now_millis`, Event-Loop), `store.rs` (`received_at`, `PageClock` aus Ticket 38), `catalog.rs` (`Clock` aus Ticket 28)
- `ui/overlay.js:943–948` (monotone und Unix-Hälfte der Frische-Prüfung)

## Schritte
1. Eine monotone Uhr (Prozessstart) für den Empfangsstempel und für `now` im Frame, injizierbar für Tests; vorhandene Uhren (`PageClock`, `catalog::Clock`) zusammenführen, wo es passt.
2. Die Unix-Hälfte aus `ui/overlay.js:943–948` nachbilden, falls der Payload eine Wanduhr trägt.
3. Regressionstest über den Produktionspfad: Event über den echten Stempelweg, Frame über den echten `now`-Weg → frisch; nach Ablauf der TTL → nicht frisch.

## Orakel
Der Regressionstest aus Schritt 3; Mutationsprobe: Stempel zurück auf Unix-Millisekunden → rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Commit `fix(overlay): judge evidence age on one monotonic clock`.

## Grenzen
Nur Overlay-Prozess; keine Änderung am Host oder an Payloads.

## Answer

**Ursache:** Der Empfangsstempel (`main.rs`, Unix-Millisekunden aus `SystemTime`) und das `now` des Frames (`app.rs`, egui `input.time` = Sekunden seit egui-Start) lagen auf zwei verschiedenen Zeitachsen. `gate.rs::fresh` rechnet `now.checked_sub(received_at)`; das ergibt bei Stempel ≈ 1,8e12 ms und `now` ≈ Sekunden immer `None`, also nie frisch. Die Tests merkten es nicht, weil sie beide Zeiten selbst und konsistent einspeisten.

**Fix:**
- Eine monotone Uhr: die `PageClock` aus Ticket 38 (Sekunden seit dem ersten Lesen im Prozess, prozessweit gemeinsam, injizierbar) ist jetzt die Uhr für Empfangsstempel und Frame-`now`. `OverlayState::evidence_now()` liest sie; der geklonte Zustand im Frame teilt dieselbe Uhr. `catalog::Clock` bleibt unberührt: sie misst nur den Backoff gegen sich selbst (nie gegen Stempel) und hat eine eigene Test-Uhr.
- `app::receive_event` ist der extrahierte Stempelweg (stempelt mit `state.evidence_now()` und ruft `apply_event`); `main.rs` ruft ihn statt `now_millis()`, `now_millis` ist weg. `OverlayApp::ui` nimmt `now` aus `state.evidence_now()` statt aus `input.time`. Die Vorschau (`--preview`) stempelt ebenfalls auf dieser Uhr.
- Unix-Hälfte (`ui/overlay.js:952-956`): `GateInput.observed` (`WallObservation { observed_ms, now_ms }`); die Hälfte verlangt `0 <= now_ms - observed_ms <= 1200` (NaN fällt durch, Grenze inklusiv). Der Wert kommt aus `observedAtUnixMs` des Payloads, die Wanduhr aus `WallClock` im Store (`WallClock::system()`, injizierbar via `with_wall_clock`). Ein Payload ohne endliche Zahl in diesem Feld ist für ein Panel, das die Unix-Hälfte verlangt, kein Beleg (JS: `evidenceRemainingMs` gibt `null`).
- Welches Panel welche Regel hat, steht in `Panel::freshness` (Tabelle unter „Nachbesserung").

**Tests:** neu `tests/evidence_clock.rs` (kittest über `receive_event` + `OverlayApp::ui`, Hand-Uhren, Monotone und Wanduhr getrennt beweglich): frisch direkt nach dem Stempel; frisch genau bei 1200 ms, nicht frisch bei 1201 ms, wieder frisch nach neuem Event; Payload mit altem `observedAtUnixMs` bleibt trotz frischem Empfang unfrisch; Beobachtung aus der Zukunft ist kein Beleg; fehlende/`null`/String/Boolean/Array-Beobachtung ist kein Beleg; Relikt-Revisionen (siehe Nachbesserung); Szenario-Stempel der Vorschau. `tests/gate.rs`: Unix-Hälfte (0, 100, 1200 ms frisch; 1201 ms, 60 s, −1 ms, NaN nicht frisch; frische Beobachtung rettet keinen alten Empfang), Panel-Zuordnung je Regel. `tests/store.rs`: Relikt-Highwater und Formprüfung. `tests/panel_next_buy.rs`: `shell_rig` legt die Store-Uhr auf die Frame-Zeit des Harness, damit die dort von Hand gestempelten Zeiten weiter gelten; der frühere Test „stale evidence takes the panel off the screen" ist ersetzt, weil das JS Next Buy nicht nach Evidenzalter ausblendet.

**Rot-Beleg:** Mit dem bisherigen Verhalten (Stempel in Unix-ms, Frame-`now` aus egui) waren `a_gated_panel_is_fresh_for_an_event_the_loop_just_stamped` (Panik „an event stamped by the loop must count as fresh in the next frame") und `the_panel_leaves_the_screen_when_the_ttl_has_run_out` („an age of exactly the TTL is still fresh") rot.

**Mutationsprobe:** Stempel in `receive_event` zurück auf Unix-Millisekunden → 8 von 12 Tests in `evidence_clock` rot; Frame-`now` zurück auf `input.time` → 9 rot. Beide Mutationen zurückgesetzt, Tests wieder grün (Läufe im eigenen Zielverzeichnis des Worktrees). Mutationsproben der Nachbesserung unten.

**Offen bis Push:** Commit durch den Orchestrator (`fix(overlay): judge evidence age on one monotonic clock`), nichts gepusht. Die Vorschau stempelt weiter einmal beim Start, ihre Panels mit Evidenzalter veralten daher nach der Evidenz-TTL (wie zuvor).

### Nachbesserung (Review)

Welche Frische-Regel das JS je Panel anwendet (`Panel::freshness`, `crates/companion-overlay/src/gate.rs`):

| Panel | JS-Stelle | Regel |
|---|---|---|
| Items (Next Buy, `#panel`) | `render`, overlay.js:356–439: Master, `p.inGame`, Katalog, Schalter, Build; kein Evidenzalter, die monotone Hälfte gilt hier nicht | keine |
| Skills | `renderSkills`, :635 | keine |
| ItemDiff | `renderItemValue`, :697 | keine |
| Wards | `renderWards`, :715 | keine |
| Timers (Ziel- und Todes-Zeilen) | `timerRowsData`/`renderTimers`, :459–479, :533 (`MinimapTimers.timerRowsData`, ohne Alter) | keine |
| Inhibitors | `inhibitorTimers` :1003 → `liveEvidenceAllowed` :995–1000 → `liveRemainingMs` :960 | beides |
| JungleRoute | `renderJungleRoute` :1101–1103 (`liveEvidenceAllowed`), zusätzlich jungle-route.js:154 | beides |
| Minimap | Marker-Frame `fresh()` minimap-timers.js:116–117 (strikt `<` TTL für Empfangs- und Unix-Alter) | beides, strikt |
| Live (der Stream selbst) | `liveRemainingMs`, :960 | beides |
| Relics | Heal-Layer: `liveEvidenceAllowed` :1074 (Live) und `relicRemainingMs` :1084 (Relikt); Orakel overlay-w2-integration.test.mjs:504–506 | Live und Relikt, je beide Hälften, unabhängig |
| Augments | augment-selection.js:209/:237/:253–254: Restfristen aus den Altersangaben des Payloads, kein Wanduhrfeld | Restfristen |
| Jungler | jungle-tracker.js:528 `isGameLive`: eigenes Fenster auf dem Tracker-Snapshot | keine (eigene Regel, nicht dieses Gate) |

- **Befund 1 (fehlende Beobachtungszeit):** Für Panels mit der Unix-Hälfte ist ein fehlendes, `null`-, nichtnumerisches oder nicht endliches `observedAtUnixMs` kein Beleg (`gate.rs`, `observation_fresh`); der Preview-Lader stempelt `live`- und `relic-timers`-Objekte beim Abspielen mit der Wanduhr des Stores (`Scenario::play_into`), das Produktions-Gate bleibt streng; Negativtests fehlt/`null`/String/Boolean/Array über den Produktionspfad, NaN/unendlich im Gate-Test (NaN ist in JSON nicht schreibbar).
- **Befund 2 (Relikt-Revisionen):** `OverlayState` hält den Highwater (`relic_highwater`, nie zurückgesetzt wie `relicHighwater` im JS, das nur beim Neuladen der Seite beginnt); nur eine formgültige Revision über dem Highwater ersetzt Zustand und Empfangsstempel (`validRelicSnapshot` nachgebildet); Duplikate, ältere und formfalsche Snapshots erneuern nichts und heben den Highwater nicht; Regressionstest mit unabhängig bewegten Uhren (monoton abgelaufen, Unix frisch).
- **Befund 3 (Unix-Prüfung nur wo das JS sie anwendet):** `Panel::freshness` bildet die Tabelle ab (keine/monoton/beides), `PanelGate::visible` fragt nur noch danach; Next Buy, ItemDiff, Timers, Skills, Wards, Jungler haben keine Altersprüfung mehr, auch nicht monoton (das JS kennt sie dort nicht); Tests: Next Buy mit minutenaltem Beobachtungsstempel und über 1,5 s ohne Event bleibt sichtbar, ein Inhibitors-Panel mit altem Stempel verschwindet.

Mutationsproben der Nachbesserung (je zurückgesetzt): fehlende Beobachtung lässt das Gate passieren → `gate` und `evidence_clock` rot; Preview-Stempel entfernt → `a_scenario_is_stamped_…` rot; Highwater-Prüfung entfernt → 2 in `evidence_clock`, 2 in `store` rot; Formprüfung entfernt → `a_relic_snapshot_of_the_wrong_shape_…` rot; Next Buy auf „beides" → `gate` und `panel_next_buy` rot; Inhibitors nur monoton → 4 in `evidence_clock`, 2 in `gate` rot.

#### Runde 2

- **Befund 1 (Relikt-Layer braucht Live und Relikt):** `GateInput.live` (`Stamp { received_at, observed }`) trägt die Live-Evidenz unabhängig von der des Panels; `Freshness::LiveAndOwn` für `Panel::Relics` verlangt beide Hälften an beiden Streams, jeder Stream mit eigenem Stempel (kein Stream erneuert den anderen). Tests: `the_heal_relics_need_fresh_live_evidence_next_to_their_own` (frisches Relikt ohne bzw. mit abgelaufenem Live → weg, danach umgekehrt), `the_heal_relics_need_the_live_evidence_next_to_their_own` und `only_the_heal_relics_read_the_live_stamps_…` im Gate; die Relikt-Revisionstests halten Live frisch, damit allein der Relikt-Stempel entscheidet. Mutationsproben: Relics nur eigener Stream → je 1 Test in `evidence_clock` und `gate` rot; Relics nur Live-Stream → 4 in `evidence_clock`, 3 in `gate` rot; App füllt `live` nicht → 4 in `evidence_clock` rot.
- **Befund 2 (Augments: Restfristen):** `Deadlines::from_payload` bildet augment-selection.js:237/:253–254 nach (TTL `min(evidenceTtlMs ?? 1200, 1200)`, Evidenzfrist `ttl − freshnessAgeMs − transportAge`, Sichtbarkeitsfrist `ttl − max(visibilityAgeMs, identityAgeMs) − transportAge`, je auf 0 begrenzt; fehlt `freshnessAgeMs` oder ein Alter nicht als sicherer Integer ≥ 0 vor, ist der Snapshot kein Beleg, fehlt eines der beiden Sichtbarkeitsalter, gibt es keine Sichtbarkeitsfrist und die Karten bleiben weg); `Freshness::Remaining` verlangt `Alter seit Empfang < beide Fristen` (strikt wie `now() < deadline`, :209). Die Zeitbasis: Die Altersangaben sind relativ zum Payload, die Empfangsseite läuft auf der monotonen Uhr (`now − received_at`); `transportAge` ist im JS nur beim Hydrations-Getter (`now() − started`, :274) ungleich null und beim Event 0, der Overlay-Prozess kennt keinen Getter und nimmt 0. Tests: TTL 1200 mit `freshnessAgeMs`/Sichtbarkeits-/Identitätsalter 1000 → bei +199 ms sichtbar, bei +201 ms weg; zweite Frist aus dem älteren von Sichtbarkeits- und Identitätsalter; TTL-Kappe (5000 → 1200, 500 bleibt); Payload ohne brauchbare Zeitangaben nie sichtbar; Fristenrechnung und Gate-Entscheidung als Einzeltests. Mutationsproben: zurück auf Empfangs-TTL → 5 in `evidence_clock`, 1 in `gate` rot; Sichtbarkeitsfrist entfernt → 2 + 1 rot; Evidenzfrist entfernt bzw. inklusive → `gate` rot; `freshnessAgeMs` ignoriert → 2 in `gate` rot; TTL ungekappt → je 1 rot; `min` statt `max` bzw. Identitätsalter ignoriert → je 1 + 1 rot; `transportAge` ignoriert, Null-TTL zulässig, `null`-TTL unzulässig → je 1 in `gate` rot; App füllt `deadlines` nicht → 5 in `evidence_clock` rot.
- **Befund 3 (Minimap strikt):** `Bound::{Inclusive, Exclusive}` je Panel; `Panel::Minimap` ist `Both(Exclusive)` (`now − observed < TTL`, `wallNow − observedAtUnixMs < TTL`, minimap-timers.js:116–117), alle übrigen Panels bleiben inklusiv. Tests: `the_minimap_marker_frame_is_stale_at_exactly_the_ttl` (1199 ms beide Hälften sichtbar, genau 1200 ms Empfang bzw. Unix-Alter weg), `the_exact_ttl_is_fresh_on_every_panel_that_compares_inclusively`. Mutationsproben: Minimap inklusiv, Empfangsgrenze inklusiv, Unix-Grenze inklusiv → je 1 in `gate` rot; die übrigen Panels strikt → 2 in `evidence_clock`, 3 in `gate` rot.
- **Rot-Beleg Runde 2:** Gegen das alte Gate-Verhalten (neue Typen und Verdrahtung schon da, Entscheidung noch wie vorher) waren in `evidence_clock` 6 der neuen Tests rot, darunter „201 ms after the arrival, though 1201 ms would not have passed on a fresh TTL" (Augments) und „a fresh relic snapshot with no live evidence at all" (Relics); danach 17/17 und `gate` 29/29 grün. Die Gate-Tests belegen die Mutationsproben oben.

CHANGELOG-Zeile: - **Overlay-Evidenzalter (Ticket 68):** gegatete Overlay-Panels gelten im echten Prozess wieder als frisch, solange ihre Daten jünger als die Evidenz-TTL (1200 ms) sind: Empfangsstempel und Frame-`now` laufen auf einer monotonen Uhr statt auf Unix-Millisekunden gegen egui-Zeit, und der `observedAtUnixMs` des Payloads wird wie in `ui/overlay.js` als zweite Hälfte der Frische-Prüfung gegen die Wanduhr geprüft, aber nur für die Panels, für die das JS ihn prüft (Inhibitoren, Dschungelroute, Minimap, Heilrelikte); ein fehlender Beobachtungszeitpunkt ist dort kein Beleg, die Heilrelikte brauchen wie im JS frische Live- und frische Relikt-Evidenz, die Minimap-Marker gelten strikt unter der TTL, Augment-Karten leben von den Restfristen, die die Altersangaben ihres Snapshots lassen, Relikt-Snapshots erneuern den Empfangsstempel nur mit höherer Revision, und Next Buy bleibt wie im JS ohne Altersprüfung sichtbar; Regressionstests über den echten Stempelweg samt Mutationsproben.
