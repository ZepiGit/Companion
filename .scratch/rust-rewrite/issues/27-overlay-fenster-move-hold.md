# 27 — Overlay-Fenster, Move-Mode, Hold-Gating
Status: resolved
Blocked by: 26, 24
Phase: P3
Type: task

## Ziel
Der Overlay-Prozess wendet die `Window`-Nachrichten des Hosts auf seine Fenster an, härtet sie wie heute, lässt Panels im Move-Mode verschieben und zeigt Hold-Panels nur bei gehaltener Taste.

## Lies zuerst
- `porting-map.md` Abschnitt 8, `src-tauri/src/win_overlay.rs:300-340` und `src-tauri/src/overlay_window.rs:40-160` (nur lesen)
- `ui/overlay.js` (Move-Mode ab `:235` und `:919`, Panel-Positionen `:87-97`, `PANEL_ANCHOR`, Hold-Logik ab `:212`), `ui/shared.js:910-940`
- `crates/companion-overlay/src/selftest.rs` (Ticket 08)

## Ändere/Erzeuge
- `crates/companion-overlay/src/{window,layout,drag}.rs`, `src/app.rs`, `src/selftest.rs`
- `tests/{layout,drag}.rs`, `CHANGELOG.md`

## Schritte
1. `window` (`cfg(windows)`): je `Window`-Nachricht `SetWindowPos` auf das Rect, zeigen ohne Aktivierung (`SW_SHOWNOACTIVATE`) oder verstecken, Passthrough gemäß `interactive`; danach `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` und Topmost neu setzen (bei `interactive` ohne `NOACTIVATE`). Die HWNDs gehen im `Hello` an den Host.
2. `layout` (pur): Startposition je Panel aus den Ankern (`PANEL_ANCHOR` in `overlay.js`), überschrieben durch `overlayPanelPos_v1`, begrenzt durch `companion_core::overlay::panels::clamp_panel_pos`.
3. `drag` (pur): Zustandsmaschine für das Ziehen eines Panels (Start, Bewegung, Ende → neue Position); am Ende schreibt die Shell `overlayPanelPos_v1` über `storage_set`. Im Move-Mode zeigt jedes Panel einen Rahmen und seinen Namen; ein Knopf „Fertig" ruft `set_overlay_move_mode(false)`.
4. Hold: `global-key` setzt je Taste gedrückt/losgelassen; `PanelGate` bekommt den Hold-Zustand über `hold_config_for` (`overlayHold_v1`, Default `Tab` für Hold-Panels wie im JS).
5. Erweitere den Selbsttest: nach einer simulierten `Window`-Nachricht stimmen Rect, Sichtbarkeit und Ex-Styles.

## Orakel
`tests/layout.rs` (Anker, gespeicherte Position, Clamp an allen vier Rändern), `tests/drag.rs`. Mutationsprobe am Clamp. Windows: „Offen bis Push: erweiterter Selbsttest".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnungstabelle: Move-Mode- und Hold-Fälle aus `overlay-w3-integration.test.mjs` und `overlay-cards.test.mjs` → neue Tests.
- Commit `feat(overlay): apply host window control, move mode and hold gating`.

## Grenzen
Der Host bleibt Entscheider über Sichtbarkeit; der Overlay-Prozess installiert keinen eigenen Foreground-Hook.

## Answer

**Umsetzung.** `window.rs` (`cfg(windows)`) wendet je `Window`-Nachricht an: `SetWindowPos` auf das Rect (`SWP_NOZORDER | SWP_NOACTIVATE`), `SW_SHOWNOACTIVATE`/`SW_HIDE`, Click-through (`WS_EX_TRANSPARENT`) nach `interactive`, danach die Hardening-Bits `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` (bei `interactive` ohne `NOACTIVATE`) und der Topmost-Re-Assert (`HWND_TOPMOST`, immer `SWP_NOACTIVATE`) — Reihenfolge und Bits wie `win_overlay.rs:315-339` und `overlay_window.rs` (`set_overlay_interactive`, `assert_overlay_on_top`). Der Applier besitzt den nativen Fensterzustand allein und sendet keine egui-Viewport-Commands für diese Änderungen: winit 0.30 schreibt `GWL_EXSTYLE` bei jedem eigenen `set_*` vollständig neu (`window_state.rs`, `apply_diff` — dieselbe Ursache wie `reassert_hardening` in `src-tauri`). `layout.rs` (pur) portiert `applyPanelPositions` + `PANEL_ANCHOR` und geht durch `companion_core::overlay::panels::place_panel`/`clamp_panel_pos`; `drag.rs` (pur) portiert die Pointer-Handler. `app.rs` positioniert die Panels, zeigt im Move-Mode Rahmen + Namens-Platzhalter, verdrahtet den Drag und den „Fertig"-Knopf (`settings.moveSave` → `set_overlay_move_mode(false)`). Hold läuft wie im Ticket über `global-key`-Edges (`down_keys`) und `PanelGate::hold_for` → `hold_config_for` (`overlayHold_v1`, Default Tab; war in 26 angelegt, hier nativ per kittest/Rahmenfall mit dem JS-Fall verknüpft). Der Selbsttest hat drei neue Phasen: verstecken + Rect, zeigen ohne Aktivierung + alle Hardening-Styles, `interactive` ohne `TRANSPARENT`/`NOACTIVATE`.

**Begründungspflichtige Dateien außerhalb der Ticketliste.**
- `crates/companion-ipc/src/protocol/session.rs` — laut Auftrag: `ClientSession` beendet die Sitzung bei `Window` (`Ok(other)` → `Unexpected`). Neu: `WindowMessage`-Struct, der Reader routet `Message::Window` in einen eigenen Kanal (bei abgebrochenem Consumer wie bei Events: Session-Ende), `windows()` nach dem Muster von `events()`, dazu `WindowStream` (inkl. `from_receiver`). Mehr als nötig für den Empfang passiert dort nicht.
- `crates/companion-ipc/src/protocol/mod.rs` — 2 Zeilen Re-Export der neuen Stream-Typen.
- `crates/companion-ipc/tests/protocol.rs` — neuer Client-Test `the_client_yields_windows_and_stays_alive` (Orakel für die Session-Fix) + zwei veraltete Kommentare im Bestandstest korrigiert.
- `crates/companion-overlay/src/backend_pipe.rs` — `PipeBackend::windows()` als Delegation (Auftrag: „im Overlay-Prozess liest `backend_pipe.rs` sie").
- `crates/companion-overlay/src/main.rs` — konsumiert `events()` und `windows()` in einer `select!`-Schleife (beide Streams gehören zu derselben Session; ein unbehandelter Stream würde die Session beim ersten Message killen), pendelt Overlay-`Window`-Nachrichten und retried alle 200 ms bis das eframe-Fenster existiert, und implementiert `Shell` (`storage_set` mit `source_id: "overlay"` + Ticket-Bestätigung `write_succeeded`/`write_failed`, `set_overlay_move_mode`).
- `crates/companion-overlay/src/store.rs` — ein Accessor `prefs_mut()` (4 Zeilen): das Pref-Store ignoriert Echos der eigenen Source, deshalb muss die Position aus dem Drag durch den lokalen Store geschrieben werden, nicht über das Event; der Shell-Trait bestätigt das Ticket danach.
- `crates/companion-overlay/src/lib.rs` — 3 Modul-Zeilen (`layout`, `drag`, `window`).

**Neue Dependencies:** keine.

**Abweichungen.**
- *HWNDs im `Hello`:* nicht umgesetzt. Die Handshake-Zeit liegt vor der eframe-Fenster-Erstellung (connect läuft im Spawn-Thread vor `run_native`), es gibt keine echten HWNDs zum Senden, und der Host liest `hwnds` heute nicht (`AnchorState`-Spiegel kommt aus den Tauri-Fenstern). Ein Umbau des Connect-Zeitpunkts wäre unverifizierbar (nur Windows-CI) und gehört strukturell zu Ticket 38 (zweites Viewport). Unter „Offen bis Push“ nachgetragen.
- *Drag-Handle-Glyph:* Das JS-Platzhalter-Präfix `⠿` (overlay.js:257) wird als gemaltes 2×3-Punktraster dargestellt statt als Text-Glyph: die mitgelieferten Fonts (nur JetBrains Mono, per `fc-query` geprüft) haben kein Braille-Zeichen U+283F; als Text-Glyph würde egui Tofu zeichnen. Das zugängliche Label trägt den Panel-Namen allein — genau das matcht der JS-Test (`assert.match(textContent, I18N.t(nameKey))`, overlay-w3-integration.test.mjs:354).
- *`settings.moveSave` als Knopf-Label im Overlay:* Das JS hat den „Fertig"-Zustand auf dem Settings-Knopf des Hauptfensters (`overlay-cards.js:779`); der Overlay-Prozess malt seinen eigenen Knopf mit demselben i18n-Schlüssel — das ist die von Schritt 3 geforderte „Fertig"-Schaltfläche.
- *Status-Flip in der Review-Runde:* Die Ticketdatei stand seit der ersten Runde auf `resolved`; zu Beginn der Review-Nachbesserung wurde sie nicht zurück auf `claimed` gesetzt. Endzustand identisch, der Verzug ist rein prozessual.
- *Live-Suite auf `VITE_PORT=6273`:* Port 5173 war während des Laufs von einem fremden Prozess belegt; die Spec („Parallelbetrieb“) nennt genau diesen Ausweg.
- *Gelöschte Laufartefakte:* die acht `*-chromium-linux.png`-Vergleichsbilder der Baseline-Flakys und `test-results/` sind Laufprodukte, kein Ticketartefakt; sie wurden nach der Auswertung entfernt statt committet.
- *Release-Frame-Test ohne kittest:* kittest liefert ein Event pro Frame und kann Bewegung und Loslassen nicht in denselben Frame legen; der Test fährt deshalb `egui::Context::run_ui` mit echtem `RawInput`, also die reale egui-Semantik. `wire_drag` ist dafür `pub`.

**Mutationsprobe (nativ).**
1. `drag.rs`: Grab-Offset im `clamp_panel_pos`-Aufruf weggelassen (`pointer.0` statt `pointer.0 - grab`) → `cargo test --test drag`: 2 FAILED (`the_panel_follows_the_pointer_minus_the_grab_offset`, `end_returns_the_final_position_and_resets_the_machine`) → wiederhergestellt, 8/8 ok.
2. `layout.rs`: Anker-Konstante `1054.0/1920.0` → `1055.0/1920.0` → `cargo test --test layout`: 2 FAILED (`the_anchor_fractions_match_overlay_js`, `anchored_panels_start_at_their_hud_anchor`) → wiederhergestellt, 9/9 ok.

**Zuordnungstabelle: Move-Mode- und Hold-Fälle → neue Tests.**

| JS-Fall | Quelle | Rust-Test |
|---|---|---|
| Hold key up (Default Tab) → cleared | overlay-w3-integration.test.mjs:330-332 | `tests/gate.rs::hold_mode_hides_a_panel_until_its_key_is_down` (26, Bestand) |
| `global-key` Tab down → shown | :330-333 | Bestand `hold_mode_hides…` + `tests/store.rs::down_keys_follow_global_key_edges_and_reset_when_the_hold_config_changes` |
| `global-key` Tab up → cleared | :333-334 | Bestand wie oben |
| `overlayHold_v1` „always" → shown ohne Taste | :335-336 | Bestand `tests/gate.rs::always_mode_shows_the_panel_with_no_key_held`, `::hold_config_comes_from_the_overlay_hold_map` |
| Hold-Config-Änderung resetet downKeys | :232-237 | Bestand `tests/store.rs::down_keys_follow_global_key_edges…` |
| move-mode on → Panel sichtbar trotz Hold/Evidence | :351-352, overlay.js:172-174 | Bestand `tests/gate.rs::move_mode_shows_a_movable_panel_past_hold_and_evidence_gates` |
| move-mode on → Platzhalter mit Panel-Name (`⠿` + Title) | :354 | NEU `tests/drag.rs::move_mode_shows_the_panel_name_in_its_placeholder` (kittest, `settings.moveSave`-Analog über i18n) |
| move-mode off → Gating kehrt zurück | :361-363 | Bestand `tests/gate.rs::move_mode_does_not_reveal_a_panel_while_the_master_switch_is_off` + Gate-Standardpfad |
| „Fertig"/moveSave-Knopf → `set_overlay_move_mode(false)` | overlay-cards.test.mjs:671, overlay.js:1127 | NEU `tests/drag.rs::the_finish_button_clicks_the_shell` (kittest-Klick auf den i18n-Label ruft `Shell::finish_move_mode`) |
| Drag: Panel folgt Pointer mit Grab-Offset, Clamp, Speichern | overlay.js:159-193 | NEU `tests/drag.rs` (6 Maschinenfälle) + `tests/layout.rs` (9 Positions-/Clamp-Fälle) |
| Windows-Fenstermechanik je `Window`-Nachricht | porting-map.md §8 | NEU Selbsttest-Phasen `window_apply` (Rect, Sichtbarkeit, Ex-Styles mit/ohne interaktiv) — nur Windows-CI |

**Offen bis Push: erweiterter Selbsttest.** `companion-overlay.exe --selftest` (Windows-CI) muss die drei neuen `window_apply`-Phasen auf echtem Win32 laufen sehen: Rect bei sichtbar und versteckt, `SW_SHOWNOACTIVATE` ohne Fokusraub, `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST` bei nicht-interaktiv, Clear von `TRANSPARENT`/`NOACTIVATE` bei interaktiv. Annahme: 100 % Display-Skalierung (wie beim Helper-Fenster). Des weiteren die Hello-HWNDs (s. o.).

### Nachbesserung (Review)

- **[blocker] interactive löscht NOACTIVATE nicht:** die Ex-Style-Berechnung liegt jetzt als purer `window::hardened_ex_style` (Raw-Bits, per `const _`-Assert gegen die windows-crate-Flags gepinnt); der interaktive Pfad löscht `WS_EX_TRANSPARENT | WS_EX_NOACTIVATE` gemeinsam — Übergang nicht-interaktiv → interaktiv rot-seitig gepinnt in `tests/window.rs` (4 Fälle, nativ), Win32-Seite bleibt im Selbsttest (Offen bis Push).
- **[blocker] Window-Consumer nicht am echten Host:** `overlay_host.rs` `serve_session` nutzt jetzt `serve_with_windows(handler, tapped_events, MirrorStream)`; der Mirror-Kanal fließt als `Message`-Stream in den dritten Parameter, `window_event`/die MoveMode-Verpackung und das `MergedEvents`-Merge sind entfernt (Tap-Events bleiben der zweite Stream über `TappedEvents`). Regression durch den echten Sendepfad: neuer Protokolltest `the_host_mirror_channel_reaches_the_client_window_stream` (mpsc-Spiegel → `serve_with_windows` → `ClientSession::windows()`, Session bleibt am Leben; nativ über duplex).
- **[blocker] Selbsttest hing:** `Phase::WindowFinalCheck` wechselt nach der letzten Prüfung jetzt immer nach `Done` — JSON-Report und Exit-Code kommen auch bei fehlgeschlagenen Checks. Nur Windows-verifizierbar (Bin-Target, D1); der Übergang ist die einzige Änderung.
- **[major] Positionsschreibvorgänge unordnet:** neue `crates/companion-overlay/src/writes.rs` — `WriteChain` als FIFO (`ui/storage.js:133-160`): ein Schreibvorgang draußen, in Einreihereihenfolge, der nächste erst nach Bestätigung; `main.rs` fährt die Kette über `SessionWriteHost` (Live-Session) und bestätigt Tickets im Confirm-Callback. Rot-seitig gepinnt in `tests/writes.rs`: zwei ausstehende Schreibvorgänge mit verzögerter Antwort (zweiter bleibt in der Queue bis zum Confirm des ersten), Log-Reihenfolge `invoke → confirm → invoke → confirm`, plus Rollback-Fall.
- **[major] letzte Pointer-Bewegung verloren:** `wire_drag` übernimmt vor `end()` die finale `interact_pointer_pos` des Release-Frames. Rot-Seitig belegt: Bewegung + Release im selben egui-Frame (`Context::run_ui` mit echtem RawInput) speicherte `(50,50)` statt `(230,130)`; nach dem Fix grün, Stub `RecordingShell::save_panel_pos` ist real (zeichnet die Map), Probe am Fix: Zeile entfernt → Test rot → restauriert.
- **[minor] CHANGELOG-Zeile:** steht jetzt in der Ticketdatei (dieser Answer, Block `CHANGELOG-Zeile:`).

**Mutationsproben der Nachbesserung (nativ).** 1. Release-Frame-Fix entfernt (`interact_pointer_pos`-Take vor `end()`) → `tests/drag.rs::a_release_frame_saves_the_final_pointer_position` rot mit `(50,50)` statt `(230,130)` → restauriert, 9/9 ok. 2. `hardened_ex_style`: interaktiver Zweig löscht nur `TRANSPARENT` → `tests/window.rs`: 2 FAILED (`the_interactive_transition_clears_transparent_and_noactivate`, `a_stale_noactivate_…`) → restauriert, 4/4 ok.

**CHANGELOG-Zeile:** - **Overlay-Fenster, Move-Mode, Hold (Ticket 27, Nachbesserung):** Der echte Host spiegelt die Anker jetzt über `serve_with_windows` als echte `Window`-Nachricht (die MoveMode-Verpackung entfällt; Regressionstest durch den realen Sendepfad mpsc → serve_with_windows → `ClientSession::windows()`), der interaktive Pfad löscht `WS_EX_TRANSPARENT` und `WS_EX_NOACTIVATE` gemeinsam (pure `hardened_ex_style`, nativ getestet; Selbsttest endet immer mit JSON/Exit-Code statt zu hängen), Panels speichern Positionen über eine FIFO-Schreibkette wie `ui/storage.js` (kein Reihenfolgen-Rennen mehr, nativ getestet) und ein Release-Frame übernimmt die finale Pointer-Position, bevor gespeichert wird (Bewegung+Release im selben Frame gepinnt). Warum: Review-Nacharbeit zu Ticket 27 — die Fenstersteuerung ist nur nutzbar, wenn der echte Sendepfad, die Interaktivitäts-Härtung und die Schreibreihenfolge stimmen. Gates: `scripts/gates.sh rust` (Exit 0, 37 Suiten inkl. neuer `tests/window.rs` 4/4 und `tests/writes.rs` 2/2), `scripts/gates.sh win` (Exit 0), live gegen die aktualisierte Baseline (jungle-pulse.spec.js:57 zentral flaky, siehe Baseline-Eintrag des Orchestrators). Zuordnung: Move-Mode- und Hold-Fälle wie oben; neu: Ex-Style-Übergang (`tests/window.rs`), Write-Chain-FIFO (`tests/writes.rs`), Release-Frame (`tests/drag.rs::a_release_frame_saves_the_final_pointer_position`), Mirror-Sendepfad (`tests/protocol.rs::the_host_mirror_channel_reaches_the_client_window_stream`).

### Nachbesserung (Runde 2)
- Write-Chain-Orakel beweist die Reihenfolge, nicht nur die Serialisierung: der Fake-Host protokolliert je Invoke den gespeicherten Wert und speichert, was eine erfolgreiche Antwort persistiert; der Confirm-Callback protokolliert das Label des bestätigten Tickets. `two_pending_writes_settle_in_issue_order` verlangt jetzt erste Position → Confirm „first“ → zweite Position → Confirm „second“ und den Endstand des speichernden Fakes (die zweite Map). Rotnachweis: `WriteChain::run` auf vertauschte Reihenfolge der ersten beiden Writes mutiert → beide Write-Tests FAILED (`left: [Invoke(… x:30 …)]`, `right: [Invoke(… x:10 …)]`), wiederhergestellt → 2/2 ok, `src/writes.rs` identisch mit dem Commit.
- Ablaufabweichungen (Status-Flip, `VITE_PORT=6273`, gelöschte Laufartefakte, RawInput statt kittest) unter „Abweichungen“ nachgetragen.
