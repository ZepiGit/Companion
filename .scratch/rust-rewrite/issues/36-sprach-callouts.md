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

**Gebaut.** Das egui-Overlay spricht die Callouts des Gegner-Jungler-Trackers wie die Webview-Seite: dieselben Auslöser, dieselben Texte (en/es/fr, Rest Englisch), dieselbe Sprachwahl, dieselbe Lautstärke, kein Abbrechen, Warteschlange.

- **Was die Seite wirklich tut (gelesen und im Orakel aufgezeichnet):** `createSpeech().consider` läuft für jeden Snapshot, den der Controller annimmt (`controller.onSnapshot`, `ui/overlay.js:1187-1190`). Gesprochen wird nur `reason === "appeared"`, einmal je `sessionKey|timestamp` (Gedächtnis 64 Einträge, FIFO), nur bei `allowed` (= `overlaysAllowed()`), `config.enabled` und `config.calloutsEnabled` **des Snapshots** und nur, solange die Sichtung höchstens 10 000 ms alt ist (Wanduhr, `>` streng). Auch ein stummer Fall (aus, veraltet, `moved`) merkt sich den Schlüssel. Die Utterance bekommt Text und `lang` (`en-US`/`es-ES`/`fr-FR`, de/ko/de_DE → Englisch, fr = echtes Französisch, kein Baguette) und `onerror`, sonst nichts: kein `volume`, `rate`, `pitch`, `voice`. `speechSynthesis.cancel` wird nie gerufen. Nach `speak` und nach einem Fehler meldet die Seite den Zustand (`notify` → `renderJungle`).
- **`companion_core::overlay::callouts` (neu, pur):** `Callouts` (= `createSpeech`: Gedächtnis, Zustand `Speech`, Zähler), `consider(snapshot, source, allowed, lang, wall_ms, speak)` → `Outcome` (`none|duplicate|hydrated|silent|disabled|stale|unavailable|spoken|error`, `notifies()`), `engine_error(reason)` (`canceled`/`interrupted` sind kein Fehler, leer → `speech error`), `speech_text`/`lang_tag` mit der Ortstabelle (61 Orte × en/es/fr, aus der JS-Tabelle erzeugt, kein neuer Text), `MAX_AGE_MS`, `VOLUME = 1.0`. Dazu `matching_voice`: die Stimmenwahl, die der WebView traf (Chromium `TtsControllerImpl::GetMatchingVoice`: Sprache+Region 1024, Sprache ohne Region 512, andere Region 256, dann Anwendungssprache 8/4/2, erste beste Stimme gewinnt, ohne Treffer die erste Stimme, ohne Stimmen die Standardstimme). `jungler_page`: `Source` öffentlich, `Page::snapshot()`, `Page::hydrated` meldet, ob die Antwort angenommen wurde.
- **`companion-overlay/src/speech.rs` (neu):** `trait Speaker { fn say(&self, text, lang, volume) -> Result<(), String> }` (Fehler = synchrones Werfen von `speak`; spätere Fehler über eine `ErrorSink`), `Silent` (nimmt alles, sagt nichts), `system(errors)` und `selftest()`. Windows (`cfg(windows)`, Modul `winrt`): eigener Thread mit FIFO-Warteschlange (wie die `speechSynthesis`-Queue, nichts wird abgebrochen); je Utterance `SpeechSynthesizer::SetVoice` nach `matching_voice` über `AllVoices()` und `ApplicationLanguages::Languages()[0]`, `Options().SetAudioVolume(volume)`, `SynthesizeTextToStreamAsync(..).get()`, `MediaSource::CreateFromStream` → `MediaPlayer` (`CommandManager` aus, damit keine System-Mediensteuerung erscheint), Warten auf `MediaEnded`/`MediaFailed` (Grenze 30 s). Späte Fehler kommen als Web-Speech-Codes (`synthesis-failed`, `audio-hardware`) auf die Karte. Andere Plattformen: `system()` → `None` (kein Engine), `selftest()` → Fehler.
- **Store (`store.rs`):** `callouts` + `speaker` statt des Eingabefelds `speech` aus Ticket 35 (`set_speech` entfällt, `set_speaker(Option<Arc<dyn Speaker>>)` und `speech_error(reason)` sind neu; `Env.speech` ist jetzt der echte Zustand). Ein angenommenes `jungle-tracker`-Event ruft `consider_callout(Event)`, die angenommene Startantwort `consider_callout(Snapshot)`. Master-Schalter, `uiLang_v1` und Wanduhr werden in dem Moment gelesen, die Schalter des Trackers kommen aus dem Snapshot – eine Einstellungsänderung mitten im Spiel gilt ab dem nächsten Snapshot, wie in JS. Meldet `consider` den Zustand, rendert der Jungler. Standard eines neuen Stores ist `Silent` (Zustand „bereit“, Vorschau spricht nie).
- **Shell (`main.rs`):** der Pipe-Prozess setzt `speech::system(..)`, dessen Fehlersenke den geteilten Store sperrt und `speech_error` ruft (`say` läuft unter der Store-Sperre und legt nur in einen Kanal; der Sprach-Thread sperrt nur aus sich heraus – kein Zyklus). Neues Flag `--selftest-speech`: synthetisiert „Enemy jungler spotted, dragon pit.“ mit der Stimme, die ein englischer Callout bekäme, spielt nichts ab, druckt JSON (`ok`, Stimmen, gewählte Stimme, Text, `contentType`, Bytes), Exit 0/1; ohne Windows „selftest requires Windows“, Exit 0. CI-Schritt „Overlay speech self-test“ in `verify.yml` nach den beiden `--selftest`-Schritten.

**Hydration (geprüft und getestet).** Die Startantwort (`get_jungle_tracker_snapshot` nach dem Abonnieren) spricht in JS **nie**: `accept(.., "snapshot")` → `consider` liefert `"hydrated"` und merkt sich den Schlüssel, sodass dieselbe Sichtung als späteres Event `"duplicate"` ist. Nur live Events sprechen. Eine Antwort mit älterer/gleicher Revision wird vom Controller verworfen und erreicht `consider` gar nicht (die Sichtung darin wird später noch gesprochen). Ein `speech.consider(controller.get(), {source:"snapshot"})` beim Laden trifft in JS immer `null` (die Antwort kommt asynchron) und entfällt. Belegt durch die Page-Fälle `the-start-snapshot-is-remembered-and-never-spoken`, `an-event-before-the-start-snapshot-speaks-and-the-older-answer-says-nothing`, `a-start-snapshot-newer-than-the-events-only-remembers`, `a-failed-start-snapshot-and-its-retry-say-nothing` und den Shell-Test `the_start_snapshot_is_remembered_and_never_spoken`.

**Orakel.** `tools/oracle/cases/overlay_callouts.mjs` → `crates/companion-core/tests/golden/overlay_callouts.json` (35 Fälle). Teil 1 aus `ui/jungle-tracker.js` in eigener Sandbox: Tabelle (`templates`, `langTags`, 10 000 ms), `speechText` für 61 Orte + unbekannt + leer in en/es/fr/de/ko/xx, und `createSpeech().consider` in 10 Folgen (110 Schritte) gegen eine aufzeichnende Engine (da / fehlt / `speak` wirft, `onerror` mit `interrupted`/`canceled`/`synthesis-failed`/ohne Grund), je Schritt Ergebnis, Engine-Aufrufe (Text, gesetzte Eigenschaften in Reihenfolge), `notify`-Anzahl und Zustand. Teil 2 die echte `overlay.html` mit `overlay.js`/`jungle-tracker.js` in jsdom (`_overlay_boot.mjs` hat die Option `speechLog`: ein Proxy zeichnet **jeden** Methodenaufruf auf `speechSynthesis` auf, jede Utterance merkt sich jede gesetzte Eigenschaft; `speech: "throws"`; die übrigen Goldens bleiben byte-gleich): 18 Fälle, 153 Ops, 98 `speak`-Aufrufe, 0 andere Aufrufe (kein `cancel`/`pause`/`resume`); je Op Engine-Aufrufe, Sprachhinweis der Karte, „Karte neu gebaut“, `hidden`. Fake-Timer: beide Uhren des Boots, Frischegrenze über `advance`, keine Wahrscheinlichkeitsframes, damit alle Timer auf ganzen Millisekunden liegen und die Wanduhr exakt mitläuft.
- Core `tests/overlay_callouts.rs` (10): `every_place_is_spoken_as_the_page_speaks_it`, `the_tags_and_the_window_are_the_pages`, `consider_reproduces_the_js_golden` (jeder Schritt: Ergebnis, `notify`, Aufrufe, gesetzte Eigenschaften = genau `lang`+`onerror`, Lautstärke = Standard, Zustand), `a_sighting_exactly_ten_seconds_old_is_spoken_and_one_a_millisecond_older_is_not`, sechs Tests zur Stimmenwahl gegen die Chromium-Regel.
- Overlay `tests/callouts.rs` (9, Fake-Speaker `Recorder`): `the_page_cases_reproduce_the_js_golden` (alle 18 Fälle über `receive_event`/`commit_jungler_snapshot`/`speech_error`/`run_jungler` auf den Uhren der Seite: Text, `lang`, Lautstärke 1.0, nur `speak`, Hinweis, Neubau, `hidden` – kein Op ausgenommen), `a_callout_reaches_the_speaker_with_the_pages_text_language_and_full_volume`, `a_settings_change_mid_game_applies_to_the_next_callout` (`uiLang_v1` es/fr, Master aus/an, `calloutsEnabled` im Snapshot), `the_stored_tracker_config_is_not_what_silences_a_callout`, `the_start_snapshot_is_remembered_and_never_spoken`, `an_engine_error_shows_on_the_card_until_a_callout_succeeds`, `without_a_speaker_nothing_is_said_and_the_card_says_why`, `a_store_starts_with_a_silent_speaker_and_a_ready_engine`, `the_system_has_no_speaker_off_windows`.
- `tests/jungler_replay/mod.rs`: `Clock::with_wall`, `Run::with_clock` (die Callout-Fälle laufen auf der Wanduhr der Seite, 1,7e12); „missing“ setzt jetzt `set_speaker(None)`. Die Replays aus Ticket 35 (`panel_jungler` 39, `heatmap` 15, `jungler_hydration` 5) bleiben grün.

**Zuordnung `ui/tests/jungle-tracker.test.mjs` (Callouts):**

| Node-Test | Neuer Test |
|---|---|
| :564 `speechHarness` (Hilfsgerät) | aufzeichnende Engine des Orakels, `Recorder` |
| :573 nur `appeared`, einmal je Sitzung und Stempel | Golden `consider-only-an-appeared-event-speaks-once-per-session-and-stamp`, Page `an-appeared-sighting-is-spoken-once`, `two-sightings-at-once-queue-and-nothing-is-cancelled`; `a_callout_reaches_the_speaker_…` |
| :584 hydrierte Alarme (Getter/Command) gemerkt, nie gesprochen | Golden `consider-a-hydrated-alert-is-remembered-and-never-spoken` (inkl. `command`), Page `the-start-snapshot-…`, `an-event-before-the-start-snapshot-…`, `a-start-snapshot-newer-…`, `a-failed-start-snapshot-…`; `the_start_snapshot_is_remembered_and_never_spoken` |
| :591 Config, Master-Schalter, 10-s-Fenster | Golden `consider-callouts-follow-the-config-and-the-master-switch`, `consider-the-freshness-window-is-ten-seconds`, Page `the-switches-in-the-snapshot-apply-at-once`, `the-master-switch-silences-and-restores`, `the-freshness-window-is-ten-seconds-of-the-wall-clock`, `an-old-observation-with-a-fresh-sighting-still-speaks`, `the-hold-key-move-mode-and-a-hidden-window-do-not-silence`; `a_sighting_exactly_ten_seconds_old_…`, `a_settings_change_mid_game_…`, `the_stored_tracker_config_is_not_what_silences_a_callout` |
| :603 alle Orte in drei Sprachen, Fallback Englisch, unbekannt wörtlich | Golden `speech-text-{en,es,fr,de,ko,xx}`, `the-table`, `consider-the-language-picks-the-template-and-the-tag`, Page `the-language-is-read-at-each-callout`; `every_place_is_spoken_…`, `the_tags_and_the_window_are_the_pages` |
| :618 fehlende Sprachausgabe gemeldet, nie als Erfolg | Golden `consider-a-missing-engine-is-unavailable-and-says-nothing`, `consider-a-throwing-engine-is-an-error-until-it-speaks-again`, `consider-engine-errors-and-the-ones-that-are-no-failure`, Page `a-missing-engine-says-nothing-and-the-card-says-so`, `a-throwing-engine-reports-its-error-on-the-card`, `an-engine-error-shows-until-the-next-callout-succeeds`, `an-engine-error-while-the-card-is-hidden-shows-when-it-is-back`; `without_a_speaker_…`, `an_engine_error_shows_on_the_card_…` |
| (ohne Node-Test) Gedächtnis 64, leere/fehlende Sitzung, Status ohne Mitnahme | Golden `consider-the-memory-holds-the-last-64-alerts`, `consider-nothing-to-say-without-a-sighting-or-a-session`, Page `the-memory-holds-the-last-64-sightings`, `nothing-to-say-without-a-session` |
| :628ff. `speechAvailable`-Wächter der Settings, `jungle.speech.unavailableMain`; `overlay-cards.test.mjs:85` (Settings sprechen nie) | Hauptfenster (Ticket 49), nicht Overlay |

**Mutationsproben** (Entprellung/Dedupe und Verdrahtung; je eine Stelle per Skript ersetzt, Core- und Overlay-Callout-Tests gelaufen, Original per `cmp` zurückgeprüft):

| Mutation | Rot |
|---|---|
| Frische 10 s → 11 s | `consider_reproduces_the_js_golden`, `the_tags_and_the_window_are_the_pages` (die Page-Fälle haben 1 s Abstand und überleben diese eine) |
| Frische `>` → `>=` | `a_sighting_exactly_ten_seconds_old_…`, `consider_…`, `the_page_cases_…` |
| Gedächtnis 64 → 63 | `consider_…`, `the_page_cases_…` |
| Gedächtnis 64 → 65 | `consider_…`, `the_page_cases_…` |
| Schlüssel ohne Sitzung | `consider_…`, `the_page_cases_…` |
| Startantwort nicht gemerkt | `consider_…`, `the_page_cases_…`, `the_start_snapshot_…` |
| Startantwort spricht | `consider_…`, `the_page_cases_…`, `the_start_snapshot_…` |
| `moved` spricht | `consider_…`, `the_page_cases_…` |
| `interrupted` ist ein Fehler | `consider_…`, `the_page_cases_…`, `an_engine_error_shows_…` |
| Lautstärke 0,5 | `a_callout_reaches_the_speaker_…_full_volume` |
| Frische auf der Monotonuhr statt Wanduhr | `the_page_cases_…` |
| Sprache nicht live (immer `en`) | `a_settings_change_mid_game_…`, `the_page_cases_…` |
| Master-Schalter ignoriert | `a_settings_change_mid_game_…`, `the_page_cases_…` |
| kein Render nach `notify` | `an_engine_error_shows_…`, `the_page_cases_…` |
| später Engine-Fehler rendert nicht | `an_engine_error_shows_…`, `the_page_cases_…` |

Keine Probe überlebte alle Tests.

**Gates** (Worktree-Wurzel): `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings`, 2413 Tests, 0 fehlgeschlagen; davon 10 in `overlay_callouts`, 9 in `callouts`), `scripts/gates.sh win` Exit 0 (Cross-Clippy `x86_64-pc-windows-gnu` baut `speech.rs`/`winrt` und `main.rs`), `scripts/gates.sh js` Exit 0 (720/720 Node-Tests, `overlay_callouts.json ok (35 cases)`, `overlay_jungler_panel.json ok (88 cases)`, `overlay_theme.json ok`), `scripts/gates.sh supply` Exit 0 (`advisories ok, bans ok, licenses ok, sources ok`, `cargo audit` nur die 11 erlaubten Warnungen).

**windows-Crate und Quellen.** `Cargo.lock`: `windows` 0.61.3 (daneben 0.62.2 transitiv), `windows-future` 0.2.1, `windows-collections` 0.2.0. Features (Namen in `windows-0.61.3/Cargo.toml` geprüft): `Foundation`, `Globalization`, `Media_Core`, `Media_Playback`, `Media_SpeechSynthesis`, `Storage_Streams` (keine neue Dependency, nur Namensräume derselben gesperrten Version; `Globalization` zusätzlich zur Ticketliste für die Anwendungssprache; `Foundation_Collections` ist nicht nötig, `IVectorView` kommt aus `windows-collections`). Signaturen gegen die Quelle der gesperrten Version gelesen (`~/.cargo/registry/src/…/windows-0.61.3/src/Windows/Media/{SpeechSynthesis,Playback,Core}/mod.rs`; `SynthesizeTextToStreamAsync` und `MediaSource::CreateFromStream` hängen an `Media_Core`+`Storage_Streams`; `IAsyncOperation::get` aus `windows-future` 0.2.1). Doku: https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesizer.html, https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesizerOptions.html, https://microsoft.github.io/windows-docs-rs/doc/windows/Media/Playback/struct.MediaPlayer.html (die Seite zeigt 0.62.2; die verwendeten Methoden sind in 0.61.3 gleich), https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizer (Standardstimme, `Options` ab 1703). Stimmenwahl: https://chromium.googlesource.com/chromium/src/+/main/content/browser/speech/tts_controller_impl.cc (`GetMatchingVoice`, `GetLocaleMatchLevel`). Lautstärke-Bereich/Standard: https://developer.mozilla.org/en-US/docs/Web/API/SpeechSynthesisUtterance (volume 0..1, Standard 1).

**Abweichungen und Klarstellungen.**
1. **`alerts`/`speech`/`volume` gibt es in `jungleTracker_v1` nicht.** Die Config (Backend `Config`, `ui/jungle-tracker.js:21`) hat `enabled`, `heatmapEnabled`, `calloutsEnabled`, `lostAfterSeconds`. „alerts && speech“ ist hier `config.enabled && config.calloutsEnabled` des Snapshots plus `overlaysAllowed()`, wie in JS. Eine Lautstärke-Einstellung existiert nicht; die Seite setzt `volume` nie, also gilt der Web-Speech-Standard 1,0 (Bereich 0..1). Der Speaker bekommt `VOLUME = 1.0` und gibt ihn als `SpeechSynthesizerOptions.AudioVolume` (ebenfalls 0..1, Standard 1) weiter; `MediaPlayer.Volume` bleibt 1. Der gespeicherte `jungleTracker_v1` wird bewusst nicht gelesen (Test `the_stored_tracker_config_is_not_what_silences_a_callout`).
2. **Trait-Signatur:** `say(&self, text, lang, volume) -> Result<(), String>` statt `say(&self, text, volume)`: die Sprache ist Teil dessen, was die Seite übergibt, und ein Werfen von `speak` ist in JS ein eigener Ausgang (`"error"`).
3. **Stimmenliste:** WebView2 wählt unter den SAPI-Desktopstimmen (`tts_win.cc`), WinRT unter den OneCore-Stimmen (`AllVoices`); die Wahlregel ist dieselbe, die Menge kann sich unterscheiden. Die Anwendungssprache ist `ApplicationLanguages.Languages()[0]` statt Chromiums Anwendungs-Locale. Ohne jede Stimme spricht die Standardstimme des Synthesizers.
4. **Fehlertexte später Fehler:** WinRT liefert keine Web-Speech-Codes; Synthesefehler → `synthesis-failed`, Abspielfehler/Zeitüberschreitung → `audio-hardware`. Die Karte zeigt sie im selben Text („Sprachansage fehlgeschlagen: {error}“).
5. **Render-Reihenfolge:** In JS rendert `notify` vor dem Render des Events, hier danach – beide im selben Moment, Endzustand und Neubau-Zählung gleich (Golden `rebuilt`/`note` stimmen in allen 153 Ops).
6. **Vorschau/sonstige Stores:** Standard-Speaker `Silent` (Zustand „bereit“, wie der Stub der Seite); nur der Pipe-Prozess spricht. `set_speech` aus Ticket 35 ist durch `set_speaker`/`speech_error` ersetzt.
7. **System-Mediensteuerung aus** (`CommandManager.IsEnabled = false`): die Webview-Sprachausgabe erschien dort nicht.
8. **Nicht nachgebaut:** `speechText` sucht in JS über die Prototypkette (`"constructor"` als Ort ergäbe „function Object() …“); hier ist ein unbekannter Ort immer wörtlich. Das Backend sendet nur die 61 Namen.
9. **Dateien über „Ändere/Erzeuge“ hinaus:** `companion-core/src/overlay/{mod,jungler_page}.rs`, `companion-core/tests/overlay_callouts.rs`, `companion-overlay/src/{lib,store,main}.rs`, `tests/jungler_replay/mod.rs`, `tools/oracle/cases/_overlay_boot.mjs`, `.github/workflows/verify.yml` (Selbsttest-Schritt). `CHANGELOG.md` unberührt (Zeile unten). Kein Zugriff auf League-Client oder Spiel; die Sprachausgabe liest nur den Tracker-Snapshot.
10. **Fund am Rand (nicht geändert):** `sighting_strip`/`Tracker::note_sighting` aus Ticket 14/35 behandeln `sessionKey: ""` als Sitzung, `ui/jungle-tracker.js:416,433` (`!snapshot.sessionKey`) nicht – ein Streifen bei leerem Schlüssel wäre hier sichtbar, in der Seite nicht. Die Callouts folgen der Seite (Golden `nothing-to-say-without-a-session`).

**Offen bis Push.**
- Windows-Laufzeit von `speech.rs`: `--selftest-speech` auf dem CI-Runner (neuer Schritt; ob `windows-latest` OneCore-Stimmen hat, ist unbelegt – ohne Stimme meldet der Selbsttest `ok: false`), echtes Abspielen über `MediaPlayer` auf dem MTA-Thread ohne Fenster, `MediaEnded`/`MediaFailed`, Warteschlange bei zwei Sichtungen kurz hintereinander, Stimmenwahl auf deutschem/spanischem/französischem System, Lautstärke im Verhältnis zur Webview-Ausgabe, `Options()` erst ab Windows 10 1703.
- Die Verdrahtung in `main.rs` (Fehlersenke → `speech_error`) ist nur per Cross-Clippy gebaut, nicht ausgeführt.

CHANGELOG-Zeile: - **Sprach-Callouts des Jungle-Trackers (Ticket 36):** das egui-Overlay spricht „Gegner-Jungler gesichtet“ wie das Webview-Overlay – nur für neu aufgetauchte Sichtungen, einmal je Sitzung und Sensorstempel (Gedächtnis 64), nur bei eingeschaltetem Tracker, Ansagen und Overlays und höchstens 10 s nach der Sichtung; der Startsnapshot wird gemerkt, aber nie gesprochen; Texte en/es/fr (sonst Englisch) und Sprachwahl wie im WebView (Chromiums Stimmenregel), Lautstärke der Web-Speech-Standard, nichts wird abgebrochen. Die Entscheidung liegt pur in `companion-core` (`overlay::callouts`), gepinnt an 35 Orakelfälle aus `ui/jungle-tracker.js` und der echten Overlay-Seite in jsdom (153 Ops, 98 aufgezeichnete `speak`-Aufrufe, kein `cancel`); unter Windows synthetisiert WinRT (`SpeechSynthesizer`) und spielt über `MediaPlayer` auf einem eigenen Thread ab, Fehler erscheinen auf der Karte; `--selftest-speech` synthetisiert einen Satz ohne Abspielen. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win`, `js` und `supply` grün.
