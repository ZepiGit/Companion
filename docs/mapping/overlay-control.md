# overlay-control.test.mjs

Alle 9 Fälle. Neuer Test = `Datei:Zeile::Testname`; „Golden-Fall" nennt die `id` im Katalog `crates/companion-core/tests/golden/overlay_control.json`.

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `native overlay permission starts unknown and ignores malformed or older revisions` | `crates/companion-core/tests/profile.rs:408::overlay_control_reproduces_the_js_golden` — Golden `accept-revision-order` + `crates/companion-core/tests/profile.rs:1031::overlay_control_rejects_malformed_state` (null, fehlende Felder, `revision: 1.5`). |
| `listener registration precedes hydration and a newer off event beats a delayed on snapshot` | `crates/companion-core/tests/profile.rs:1060::overlay_control_snapshot_never_rolls_back` (älterer Snapshot nach neuerem Event wird verworfen) + `profile.rs:408` — Golden `event-beats-snapshot`. |
| `failed persistence preserves the latest authoritative state and reports an error` | `crates/companion-core/tests/profile.rs:408::overlay_control_reproduces_the_js_golden` — Golden `failed-save-keeps-state`; Dialogseite: `tests/preview/next/overlay.spec.js:47::a switch whose write fails keeps its confirmed state and shows the failure until the next good write`. |
| `late setter response cannot override a newer event` | `crates/companion-core/tests/profile.rs:408::overlay_control_reproduces_the_js_golden` — Golden `late-save-cannot-override`; Spec `tests/preview/next/overlay.spec.js:156::a delayed initial snapshot cannot overwrite a newer off event`. |
| `invalid hydration stays fail closed and exposes its failure` | `crates/companion-core/tests/profile.rs:408::overlay_control_reproduces_the_js_golden` — Golden `invalid-snapshot-fails-closed` + `profile.rs:1031::overlay_control_rejects_malformed_state`. |
| `a failed hydration cannot discredit a newer authoritative event` | `crates/companion-core/tests/profile.rs:408::overlay_control_reproduces_the_js_golden` — Golden `failed-hydration-after-event`. |
| `disposing during listener registration releases it and blocks late state` | `crates/companion-core/tests/profile.rs:408::overlay_control_reproduces_the_js_golden` — Golden `dispose-during-registration` (Snapshot wird nicht mehr geladen, spätes Event ändert nichts). |
| `a newer event prevents an old failed save from leaving an obsolete error` | `crates/companion-core/tests/profile.rs:408::overlay_control_reproduces_the_js_golden` — Golden `newer-event-prevents-stale-error`. |
| `a save failing after disposal cannot mutate or notify the consumer` | `crates/companion-core/tests/profile.rs:408::overlay_control_reproduces_the_js_golden` — Golden `save-failure-after-dispose` (Fehler bleibt leer, genau eine Meldung). |
