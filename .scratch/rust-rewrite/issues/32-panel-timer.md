# 32 — Panel: Objektiv-, Todes- und Inhibitor-Timer
Status: resolved
Blocked by: 28, 16
Phase: P3
Type: task

## Ziel
Das Panel `#timers` zeigt die Zeitachse aus Drache, Baron, Herold, Todes- und Inhibitor-Timern wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/overlay.js` (`renderTimers`), `ui/minimap-timers.js:1-80`, `ui/inhibitor-timers.js`
- `ui/tests/inhibitor-timers.test.mjs`, `ui/tests/minimap-timers.test.mjs`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/timers.rs`, `tests/panel_timers.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Model: `companion_core::overlay::timers::timer_rows_data` und `overlay::inhibitors::model`.
2. Timer- und Inhibitorzeilen haben getrennte Schalter (`timers_v1`, `inhibitors_v1`) und getrennte Hold-Tasten; jede Zeilengruppe erscheint nach ihrem eigenen Gate.
3. Countdown-Format wie im JS (`companion_core::format`).

## Orakel
kittest für Szenarien mit Drache/Baron, mit totem Spieler, mit zerstörtem Inhibitor, mit nur einer der beiden Gruppen aktiv. Mutationsprobe an der 300-s-Konstante.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnung für die Zeitachsen-Fälle der beiden Node-Tests.
- Commit `feat(overlay): add the objective and inhibitor timer panel`.

## Grenzen
Inhibitor-Timer aus `EventTime + 300 s`; keine erfundenen Spawns.

## Answer

**Gebaut.** Das Panel `#timers` ist eine Zeitachse (1-px-Linie, „JETZT" unten, Zukunft nach oben) mit stillen Markern und geöffneten Zeilen für Ereignisse (Ziel ab 30 s, Todes-Timer, Inhibitor kurz vor Rückkehr). Der Vorgänger-Stand wurde geprüft (JS-Zeile für Zeile gegen `timeline.rs`, Orakel gegen das laufende JS, alle Tests und Mutationsproben neu gefahren) und übernommen; ergänzt wurde ein Shell-Test für den Leerzustand und die Dokumentation unten.

- `companion_core::overlay::timeline` (neu): `build(&TimelineInput) -> Timeline` ist `timerRowsData` + `renderTimers` + `axisGeom`/`axisY`/`isEvent`/`placeEvents` des JS. Die Zeilen kommen unverändert aus `timers::timer_rows_data` (Ziele, Tote) und `inhibitors::model` (Inhibitoren, `EventTime + 300 s`); die Zusammenführung folgt `timerRowsData` (Ziele, Inhibitoren, Tote; der Trenner fällt in `renderTimers` weg). Dazu die Beleg- und Kartentore des Inhibitor-Zweigs (`liveEvidenceAllowed` ohne Schalter und Alter, `inhibContextAllowed`, `liveMapAllowed`) und `clock_ran_backwards` (Listener, overlay.js:746). `timers::SR_QUEUES`/`BRIDGE_QUEUES` sind `pub(crate)`, damit es nur eine Tabelle gibt.
- Zwei Zeilengruppen, je ein Tor: `OverlayApp::timeline(now, view_height)` fragt `PanelGate` getrennt für `Panel::Timers` (`timers_v1`, Hold `timers`) und `Panel::Inhibitors` (`inhibitors_v1`, Hold `inhibitors`). Move-Mode öffnet keine Gruppe (`renderTimers` kehrt dort zurück); Inhalt im Move-Mode bleibt Ticket 69.
- `OverlayState` hält `live_clock_backwards` zum Payload: Die Richtung der Spielzeit wird beim Event gegen den Vorgänger entschieden (JS-Listener), nicht beim Frame.
- `panels::timers::paint(ui, &Axis)` zeichnet nur: Maße und Farben aus `.tmx*` in `ui/overlay.html` (ein Test liest das CSS und vergleicht jede Farbe), Texte aus dem Modell. Die Panelgröße ist die der Achse (250 px × Fensterhöhen-Skalierung), die Zeilen hängen wie im JS außerhalb; Klemmung und Anker in `app.rs` nutzen sie.
- Orakel: `tools/oracle/cases/overlay_timeline.mjs` (127 Fälle, Gruppen-Entscheidungen vorgegeben) und `overlay_timeline_gates.mjs` (30 Fälle: echte Getter von `shared.js` für Schalter und Hold, Master, Evidenzalter) lassen das echte `renderTimers` gegen ein kleines Fake-DOM laufen (`_timeline.mjs` schneidet die Blöcke aus `ui/overlay.js` aus, rechnet nichts selbst). Die Goldens liegen in `crates/companion-core/tests/golden/`.
- Frische: `timeline()` fragt nur das Tor. Im JS hat `timerRowsData`/`renderTimers` keine Altersprüfung für Ziel- und Todes-Zeilen, `inhibitorTimers` prüft über `liveEvidenceAllowed` (Empfangs- und Unix-Alter). Im Worktree-Stand ersetzt `needs_evidence` (ohne `Timers`) diese Regel; beim Merge entfällt der Hunk zugunsten von `Panel::freshness()` aus Ticket 68 (Timers `None`, Inhibitors `Both`), `timeline()` bleibt unverändert, weil es `gate_input(panel, now)` benutzt und damit 68s `observed`/`live`-Stempel automatisch bekommt.
- Neuzeichnung zum Evidenzablauf: `PanelGate::next_expiry(panel, &GateInput) -> Option<Duration>` ist die Restzeit, die ein jetzt sichtbares Panel noch durch seine Evidenz hat (`None`: schon verborgen, ohne TTL, oder im Move-Mode erzwungen sichtbar). Sie liest `remaining(&GateInput)` neben `fresh`; `fresh` ist `remaining(..).is_some()`, es gibt genau eine Grenzregel (`age <= EVIDENCE_TTL`, Rest `TTL - age`). `OverlayApp::repaint_after(now)` fragt `next_expiry` für alle `Panel::ALL` (nicht nur die Zeitachse), nimmt das Minimum plus 1 ms (`floor(min) + 1` aus overlay.js:975) und höchstens den 250-ms-Takt; der Frame fordert genau das mit `request_repaint_after` an. Das Timeline-Modell prüft kein Alter. Andockstelle für 68: `remaining` bekommt den Parameter `Freshness` und die Arme von `fresh` (`None` → `None`; `Remaining` → kleinere der beiden `Deadlines` minus Alter; `Both(bound)` → Minimum aus monotoner und Unix-Hälfte, bei `Exclusive` ohne die Restzeit 0; `LiveAndOwn` → Minimum beider Ströme); `next_expiry` prüft dann `panel.freshness() != Freshness::None` statt `needs_evidence`. `repaint_after` und die Tests der Shell bleiben unverändert.

**Zuordnung `ui/tests/minimap-timers.test.mjs`** (Zeitachsen-Fälle; Frame-, Kalibrier- und Ansichtsfälle gehören dem Minimap-Layer, Ticket 33):

| Node-Test | Neuer Test |
|---|---|
| `:29` API-Oberfläche | JS-Modulform, kein Verhalten; entfällt |
| `:34` Inhibitoren verlassen die alte Zeitachse | `overlay_timers`-Golden `rows-inhibitors-leave-the-timeline(-rift)` (`timers_reproduce_the_js_golden`); Marker-Frame → 33 |
| `:44` Relikte nur Kalibrierziel | 33 |
| `:53` `mapNumber` numerisch und gleich `mapId` | `overlay_timers` `targets-map12/11-map-number-*`; Zeitachse: `gate-map-number-*-hides-the-inhibitors-and-keeps-the-dragon`, `gate-aram-needs-map-number-12` (`the_timeline_model_reproduces_the_js_golden`) |
| `:67` veraltete Evidenz, Master, Hold schließen | `stale_evidence_drops_the_inhibitors_and_keeps_the_timer_rows`, `the_inhibitor_rows_leave_with_their_evidence_and_the_timer_rows_stay`, `the_master_switch_hides_the_axis`, `the_gates_open_exactly_the_rows_the_js_shows`; Marker-Frame → 33 |
| `:80` Kalibrierung leckt nicht | 33 |
| `:91` Map-11-Formel | 33 |
| `:100` künftige/ungültige/unbekannte Ereignisse | `rows-future-invalid-unknown-events`; Zeitachse `future-and-junk-events-are-ignored`, `inhibitor-junk-events-are-ignored` |
| `:111` manuelle SR-Camps | 33 |
| `:127`/`:143` Elder-Drache, Zeitachse bleibt kompatibel | `rows-timeline-stays-compatible-with-soul-history`, `dragon-elder-360`; Marker → 33 |
| `:165`, `:183` echte Ansicht | 33 |

**Zuordnung `ui/tests/inhibitor-timers.test.mjs`:**

| Node-Test | Neuer Test |
|---|---|
| 1 API | entfällt (JS-Modulform) |
| 2 sechs Kills, Deadline 840, 4:00 | `model-six-kills-map11`; Zeitachse `inhibitors-sr`, `inhibitors-all-six`; kittest `the_dragon_baron_and_inhibitor_of_a_running_game_stand_on_the_axis` |
| 3 spätester Kill gewinnt | `latest-wins-a-then-b`, `latest-wins-b-then-a`, `higher-id-earlier-time-does-not-override` |
| 4 Respawn beendet, späterer Kill startet neu | `respawn-after-kill-ends`, `later-kill-restarts`, `other-lane-and-team-respawn-do-not-interfere`; Zeitachse `inhibitor-respawn-ends-the-row`, `inhibitor-later-kill-restarts-the-row`; kittest `a_returned_inhibitor_leaves_the_axis` |
| 5 gleiche Zeit: Respawn gewinnt | `equal-time-respawn-wins-*`, `identical-duplicate-kills`; kittest `a_returned_inhibitor_leaves_the_axis` (gleiche Zeit) |
| 6 Label-Grenzen, nie 0:00, abgelaufen weg | `label-boundary-kill-540-now-*`; Zeitachse `inhibitor-expires-at-300-s`, `inhibitor-one-second-before-expiry`, `inhibitor-just-killed-is-300-s`; kittest `a_destroyed_inhibitor_counts_down_from_three_hundred_seconds` (5:00, 0:01, weg bei 300 s) |
| 7 Map 12 nur Mitte, +300 | `map12-only-mid`; Zeitachse `inhibitors-aram-mid-only`, `inhibitors-kiwi-mid`; kittest `the_bridge_map_shows_the_middle_inhibitor_only` |
| 8 Kartentor | `map-gate-*`; Zeitachse `gate-map-number-*`, `gate-aram-*` |
| 9 ungültige Eingaben | `in-game-*`, `events-*`, `live-*`, `clock-*`, `junk-event-*`, `broken-event-does-not-stop-neighbours`, `respawn-for-unknown-target-ends-nothing`, `future-respawn-is-ignored`, `kill-at-time-zero`; Zeitachse `not-in-game`, `gate-in-game-true-is-strict-for-inhibitors`, `gate-game-time-*`, `inhibitors-raw-without-normalised-fields` |
| 10 rein und wiederholbar | `pure-history-*`, `empty-history` |
| 11–19 Platzierung, Stil, Geometrie, Leeren der Marker auf der Minimap | `render-*` (Platzierungsmathematik, schon im Core-Golden); Zeichnen → 33 |
| 20 Modell → Renderer, nächster Tick | `render-end-to-end-chaos-bot`; kittest `a_destroyed_inhibitor_counts_down_from_three_hundred_seconds` |

Weitere Orakel, aus denen Panel-Tests stammen: `overlay-w2-integration.test.mjs:226` (Drache/Baron/Inhibitor), `:243` (Sprache), `:291`/`:307` (getrennte Schalter), `:326`/`:344` (getrennte Hold-Tasten, Loslassen leert sofort), `overlay-w2.spec.js:59-81`.

**Rot-Belege und Mutationsproben** (je zurückgesetzt, danach grün; Läufe `cargo test -p companion-core -p companion-overlay --test …`):

| Mutation | Rot |
|---|---|
| `inhibitors::DURATION_S` 300 → 250 (300-s-Konstante) | `overlay_a::inhibitors_reproduce_the_js_golden`, `overlay_timeline::the_timeline_model_reproduces_the_js_golden`, 15 von 34 Tests in `panel_timers` (u. a. `a_destroyed_inhibitor_counts_down_from_three_hundred_seconds`, `the_shell_paints_the_axis_at_its_anchor`, 3 Snapshots) |
| `EVENT_S` 30 → 31 | Core-Golden, `an_objective_at_thirty_seconds_opens_into_a_row` |
| `HORIZON_S` 360 → 300 | Core-Golden, 7 in `panel_timers` (Anker, Höhenskalierung, Klemmung, 4 Snapshots) |
| Vordergrund-Prüfung immer wahr | Core-Golden |
| Spielzeit rückwärts mit `<=` statt `<` | Core-Golden, `the_clock_check_reads_the_two_payloads_like_the_listener` |
| `TIMER_MODES` ohne KIWI | Core-Golden |
| Abstand beim Stapeln der Ereigniszeilen entfernt | Core-Golden |
| `rows.is_empty()`-Prüfung entfernt | 6 in `panel_timers`, u. a. der neue `the_shell_paints_no_axis_without_a_row_to_show` |
| `timers_open` fragt das Inhibitor-Tor | 6 in `panel_timers` (Schalter, Hold, Evidenzalter, JS-Golden der Tore) |
| `live_clock_backwards` im Store immer `false` | `the_clock_direction_is_judged_between_consecutive_events`, `a_session_change_is_not_a_backwards_clock` |
| `ROW_LEFT` 12 → 10 | `the_texts_sit_where_the_model_puts_them`, 2 Snapshots |
| `Timers` wieder in `needs_evidence` | `gate::only_the_inhibitor_group_of_the_timeline_ages_out`, 3 in `panel_timers` |
| Move-Mode nicht aus den Gruppen-Toren ausblenden | `move_mode_does_not_open_a_row_group` |
| Sprache fest `Lang::En` | `the_labels_follow_the_ui_language`, `snapshot_german` |
| Rand von 1 ms auf 0 ms | `the_shell_draws_again_one_millisecond_after_the_evidence_expires`, `the_expiry_of_any_gated_panel_brings_the_next_frame` |
| `repaint_after` fragt nur `Panel::Inhibitors` | `the_expiry_of_any_gated_panel_brings_the_next_frame` |
| `next_expiry` ohne `needs_evidence`-Prüfung | `panels_without_an_evidence_ttl_never_expire` |
| Grenze `age == TTL` zählt als abgelaufen | `evidence_is_fresh_at_the_ttl_boundary_and_stale_one_millisecond_past_it`, `the_expiry_is_zero_on_the_boundary_where_the_panel_is_still_visible` |
| `next_expiry` ohne Move-Mode-Ausnahme | `move_mode_takes_the_evidence_out_of_the_movable_panels_only` |

Äquivalent (überlebt, bewusst): `gameTime >= 0` zu `>= -1` im Belegtor. Jedes Ereignis hat `time >= 0`, bei negativer Uhr ist es ohnehin „in der Zukunft" und fällt im Modell heraus; das Tor ändert keine sichtbare Ausgabe.

**Abweichungen.**
1. Der Countdown läuft wie im JS gegen die `gameTime` des `live`-Payloads (`renderTimers(lastLive)`), nicht gegen die Frame-Uhr; die Zeilen rücken mit den `live`-Events (1 s), es wird nichts extrapoliert (D-04). Die monotone Uhr entscheidet nur über das Alter der Evidenz der Inhibitor-Gruppe.
2. Dateien außerhalb von „Ändere/Erzeuge": `companion-core/src/overlay/timeline.rs` und `mod.rs` (Modell nach Spec-Muster 2, Golden-Fall dort), `timers.rs` (`pub(crate)` auf zwei Konstanten), `app.rs`, `store.rs`, `gate.rs`, `panels/mod.rs`, `tests/gate.rs` (Verdrahtung), Orakel `tools/oracle/cases/_timeline.mjs`, `overlay_timeline.mjs`, `overlay_timeline_gates.mjs`, Goldens und `tests/overlay_timeline.rs`. `CHANGELOG.md`/`STATE.md` unberührt.
3. Das Ticketziel nennt den Herold, das JS kennt aber keine Herold-Zeile (`timerRowsData` liest nur `DragonKill`, `BaronKill`; die Live-Client-API liefert keinen Herold-Spawn). Es gibt keine erfundene Zeile (Grenzen, D-04).
4. Der Inhibitor-Zweig hat im JS zusätzlich die Ebene des Minimap-Layers (`#inhibitor-timers`); sie bleibt Ticket 33. Bis dahin malt die Platzhalterschleife der Shell für `Panel::Inhibitors` weiter ihr Platzhalterlabel in den Fluss (Bestand, nicht neu).

**Offen bis Push.**
- Merge mit Ticket 68: (a) `gate.rs`: den Hunk in `needs_evidence` verwerfen, 68s `Panel::freshness()` gilt (Timers `None`, Inhibitors `Both`), und `remaining`/`next_expiry` wie unter „Neuzeichnung zum Evidenzablauf" an `Freshness` anschließen (die Tests in `tests/gate.rs` zu `next_expiry` auf 68s `base()`/Stempel umstellen; `AGING` auf die Panels mit `freshness() != None`); (b) `tests/gate.rs`: `only_the_inhibitor_group_of_the_timeline_ages_out` auf 68s Hilfsfunktionen (`base()`, `decide()`, Stempel) umstellen, die Aussage bleibt: Timers sichtbar mit altem/fehlendem Stempel, Inhibitors nicht; (c) `store.rs`: Der `EventName::Live`-Zweig berechnet `live_clock_backwards` vor dem Ersetzen, 68s Stempel dort danebensetzen; (d) `panel_timers.rs` spielt Szenarien mit `play_into(received)` und fragt `timeline(now, …)` mit eigener Zeit; nach dem Merge laufen die Tests gegen die Uhren aus 68 (Unix-Hälfte des Inhibitor-Tors), dort ggf. den Wanduhr-Stempel der Szenarien beachten.
- Ansicht auf echtem Windows mit dem ausgelieferten JetBrains Mono gegen das Tauri-Overlay vergleichen (Textbreiten der Zeilenplatten, „JETZT"-Label); die Snapshots entstanden auf Linux.

### Nachbesserung (Review)
Die Shell zeichnet zum Evidenzablauf aller sichtbaren gegateten Panels (nicht nur der Zeitachse) gezielt neu (`request_repaint_after(Restzeit + 1 ms)` aus `PanelGate::next_expiry`), die Inhibitor-Zeilen verschwinden also im Frame direkt nach der Frischegrenze statt bis zu 250 ms später; die Abweichung dazu entfällt.

CHANGELOG-Zeile: - **Overlay-Zeitachse (Ticket 32):** das Panel `#timers` des Rust-Overlays zeigt Drache, Baron, Todes- und Inhibitor-Timer wie das Webview-Overlay auf einer Zeitachse: Ziele und Tote nach `timers_v1` und ihrem Hold, Inhibitoren (`EventTime + 300 s`) nach `inhibitors_v1`, eigenem Hold und frischer Evidenz, je Gruppe nach eigenem Tor, die Zeilen verschwinden mit dem Ablauf der Evidenz im nächsten Frame (die Shell zeichnet dafür 1 ms nach der Frischegrenze neu); Auswahl, Texte und Positionen stehen als Modell in `companion-core` und sind gegen das laufende `renderTimers` (127 + 30 Orakelfälle) gepinnt, das Panel zeichnet nur; kittest-Szenarien mit Drache/Baron, totem Spieler, zerstörtem Inhibitor und je einer aktiven Gruppe, vier Snapshots, Mutationsproben an 300-s-Konstante, 30-s-Schwelle und Horizont.

#### Runde 2 (bei der Integration)
- [major] Ablauf-Neuzeichnung auf 68s Regeln: `PanelGate::remaining(Freshness, &GateInput)` ersetzt `needs_evidence`; `fresh` ist für `Freshness::None` wahr (Timers, Next Buy, Skills, Item-Diff, Wards, Jungler bleiben sichtbar und planen keinen Ablauf), für alle anderen Regeln `remaining(..).is_some()`; `Remaining` ist die kleinere der beiden `Deadlines` minus Alter und bei Restzeit 0 `None` (strikt `<`), `Both(Inclusive)` das Minimum aus monotoner und Unix-Hälfte mit Restzeit 0 noch frisch, `Both(Exclusive)` (Minimap) mit Restzeit 0 abgelaufen, `LiveAndOwn` das Minimum beider Ströme; die Grenze steht nur in `Bound::left`/`left_ms`.
- [major] Tests je `Freshness`-Variante in `tests/gate.rs` (Grenze bei Restzeit 0 und 1 ms danach, Minimum der Hälften und Ströme, Bruchteil einer Millisekunde in der Unix-Hälfte, Panel ohne Altersprüfung bleibt auf altem, fehlendem und unbeobachtetem Beleg sichtbar); der Move-Mode-Test nimmt `JungleRoute` als bewegliches Panel mit Altersregel, weil Items und Item-Diff seit 68 keine haben.
- [minor] Repaint-Frist wie overlay.js:976 `Math.floor(Math.min(...pending)) + 1`: `whole_ms(left) + EXPIRY_MARGIN` rundet die Restzeit auf ganze Millisekunden ab, dann +1 ms, höchstens der 250-ms-Takt; Test `a_fraction_of_a_millisecond_left_is_rounded_down_before_the_margin` (199,5 ms → 200 ms, unter 1 ms → 1 ms) über `viewport_output[ROOT].repaint_delay`.
- Mutationsproben (je zurückgesetzt, danach grün): 19, jede rot. `Freshness::None`-Kurzschluss entfernt (24 rot), `None` plant einen Ablauf (5), `Remaining` mit `max` statt `min` (2), nur die Evidenzfrist (2), Restzeit 0 frisch (2); `Exclusive` mit Restzeit 0 frisch monoton (2) und Unix (2), Minimap auf `Inclusive` (2); `Inclusive` mit Restzeit 0 abgelaufen monoton (6) und Unix (3); `Both` ohne Unix-Rest (5) und ohne monotonen Rest (7); `LiveAndOwn` nur eigener (1) und nur Live-Strom (2); `next_expiry` ohne Move-Mode-Ausnahme (1) und ohne Sichtbarkeitsprüfung (2); Restzeit nicht abgerundet (1), aufgerundet (1), Rand 0 ms (3).

### Integration (Orchestrator-Auftrag)
Merge `rewrite/p0-fundament` (Tickets 68, 29, 30, 43) nach `rewrite/t32`, Commit `d5e1955`. Konflikte: `companion-core/src/overlay/mod.rs` und `panels/mod.rs` (beide Modullisten: `skills` und `timeline`/`timers` bleiben), `app.rs` (Importe, Größenmessung und Zeichnen von Zeitachse, Item-Diff und Skills nebeneinander; 68s `observation`/`evidence` ersetzt `evidence_at`, `timeline()` und `repaint_after()` bleiben), `gate.rs` (der `needs_evidence`-Hunk entfällt, 68s `Panel::freshness()` gilt: Timers `None`, Inhibitors `Both(Inclusive)`; `next_expiry` fragt `freshness()`). `store.rs` und `tests/gate.rs` mergten ohne Konflikt (`live_clock_backwards` steht neben 68s Stempeln); `tests/gate.rs` und `tests/panel_timers.rs` sind auf 68s Uhren umgestellt: die Zeitachsen-Tests laufen auf einer stehenden Wanduhr (`observedAtUnixMs` im Payload), die Shell-Tests bewegen die monotone Uhr des Stores von Hand (`PageClock`), weil der Frame sein Alter dort liest. Die Befunde der Runde 2 liegen danach uncommittet im Worktree.
