# 36 — Sprach-Callouts des Jungle-Trackers
Status: ready
Blocked by: 35
Phase: P3
Type: task

## Ziel
Die Callouts des Jungle-Trackers werden im Overlay-Prozess gesprochen, mit denselben Auslösern, Texten und derselben Lautstärke-Einstellung wie heute.

## Lies zuerst
- `ui/jungle-tracker.js` (`grep -n "speech\|speak\|SpeechSynthesis\|volume\|alerts\|callout" ui/jungle-tracker.js`)
- `contract.md` (`jungleTracker_v1`: `alerts`, `speech`, `volume`)
- Doku zu `Windows.Media.SpeechSynthesis.SpeechSynthesizer` und `Windows.Media.Playback.MediaPlayer` in der `windows`-Crate 0.61 (Quelle im Answer nennen)

## Ändere/Erzeuge
- `crates/companion-core/src/overlay/callouts.rs` (pur: wann welcher Text), `tests/golden/overlay_callouts.json`, `tools/oracle/cases/overlay_callouts.mjs`
- `crates/companion-overlay/src/speech.rs` (`cfg(windows)`), `crates/companion-overlay/Cargo.toml` (windows-Features `Media_SpeechSynthesis`, `Media_Playback`, `Media_Core`, `Storage_Streams`, `Foundation`), `tests/callouts.rs`, `CHANGELOG.md`

## Schritte
1. Pur in core: aus der Folge der Tracker-Snapshots die Callout-Ereignisse `(i18n_key, params)` ableiten, inklusive Entprellung wie im JS. Golden-Fälle aus dem JS.
2. `trait Speaker { fn say(&self, text: &str, volume: f32) }`; Windows-Implementierung synthetisiert und spielt ab; auf anderen Plattformen ein No-op. Die Sprache folgt der UI-Sprache, sofern eine passende Stimme installiert ist, sonst die Standardstimme.
3. Die Shell ruft den Speaker nur, wenn `alerts` und `speech` an sind.

## Orakel
Golden-Fälle für die Callout-Logik; ein Test mit Fake-Speaker belegt Auslöser und Lautstärke. Mutationsprobe an der Entprellung. Windows: „Offen bis Push: `speech.rs` kompiliert und läuft im Selbsttest (`--selftest-speech` synthetisiert einen Satz ohne Abspielen)".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- Jeder Callout-Fall aus `jungle-tracker.test.mjs` ist zugeordnet.
- Commit `feat(overlay): speak jungle tracker callouts through winrt`.

## Grenzen
Keine neuen Callouts, keine neuen Texte.

## Answer
