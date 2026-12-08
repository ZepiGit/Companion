# Overlay unsichtbar im echten Spiel (build-39, 2026-12-07/08) — Diagnose

Rein lesende Diagnose. Nichts gebaut, nichts gestartet, kein Code geändert.
Herangezogen: Code auf HEAD (gleiche Overlay-Logik wie build-39 `8fe4504`; `wait_for_native` dort byte-gleich),
Companion-Logs (`logs/companion.2026-12-0{7,8}.log`, normalisiert in `l7.txt`/`l8.txt`),
eine **Kopie** von `%APPDATA%\dev.miche.lolcompanion\state.sqlite3`(+WAL) unter `dbcopy/`,
`C:\Riot Games\League of Legends\Config\game.cfg` sowie die eigenen League-Logs
`Logs\GameLogs\<datum>\*_r3dlog.txt` (Auszug: `r3d-ranked-tail.txt`).

## Zeitachse (UTC; League-Ordnernamen sind Lokalzeit = UTC+1)

Ranked 12-08, `GameLogs/2026-12-08T01-04-49`. T0 = 00:04:49.06 UTC, berechnet aus
„X3D: Focus Lost“ bei 62.297 s = Companion-Log `not_foreground` 00:05:51.358.

| League r3dlog (T0+s) | UTC | Companion-Entscheidung |
|---|---|---|
| 0.505 `PresentMode: Borderless` | 04:49.6 | – |
| (Live-API meldet gameTime>0) | 04:58.568 | `visible=true in_game_foreground` |
| 10.949 Focus Lost | 05:00.010 | `visible=false not_foreground` |
| 20.008 GAMESTATE_GAMELOOP (Ladebildschirm weg) | 05:09.07 | – |
| 20.081 Focus Gained / 21.229 Lost | 05:09.14 / 05:10.29 | `true foreground_hook` 05:09.670 / `false` 05:10.292 |
| 21.622 Gained / 22.506 Lost | 05:10.68 / 05:11.57 | `true` 05:10.688 / `false` 05:11.565 |
| 23.822 Gained / 28.812 Lost | 05:12.88 / 05:17.87 | `true` 05:12.883 / `false` 05:17.872 |
| 48.864 Gained / 62.297 Lost | 05:37.93 / 05:51.36 | `true` 05:37.931 / `false` 05:51.358 |
| 75.035 Gained | 06:04.10 | `true foreground_hook` 06:04.099 |
| **80.619 `PresentMode: FullscreenExclusive`** | **06:09.68** | – |
| (Live-API-Aussetzer beim Moduswechsel) | 06:12.36 / 06:12.40 | `false not_in_game` / `true in_game_foreground` |
| 161.953 Focus Lost | 07:31.01 | `false not_foreground` (letzte Zeile des Logs) |
| 171.168 `RemotingServer: Disconnect from socket 127.0.0.1:57453 … errno 10054` | 07:40.23 | – |
| 171.673 Focus Gained, danach bis 2285 s weitere Gained/Lost | 07:40.7 … | **keine Zeile mehr** |

Mayhem 12-07, `GameLogs/2026-12-07T23-19-41` (T0 ≈ 22:19:41.0): `PresentMode: FullscreenExclusive`
von 0.4 s bis 260.98 s (= 22:24:02), danach Borderless; Focus Gained/Lost bei 253.1/263.9/273.0/274.2/298.0/345.4 s
decken sich mit den `Augment-Aufnahmeentscheidung foreground/not_foreground`-Zeilen auf ±0,3 s.
Overlay-Entscheidungen dort: `move_mode` 22:20:43–22:24:18, `master_off` 22:24:18,
`not_foreground` 22:24:19/22:24:21, `move_mode` 22:24:20 und ab 22:24:36.
Die zweite Mayhem-Runde `2026-12-07T23-26-41` (22:26:41, ganz Borderless) hat **keine einzige** Companion-Logzeile
(auch keine `Augment-Sitzung gestartet`, die je Runde geloggt würde) → Companion lief da sehr wahrscheinlich nicht [INFERENCE].

`game.cfg` (mtime 12-08 01:43 lokal): `WindowMode=0` (Fullscreen).

## Antwort auf die Hypothese aus dem Auftrag

**Widerlegt.** Jede `not_foreground`/`foreground_hook`-Flanke fällt auf die Millisekunde mit Leagues eigenem
„X3D: Focus Lost/Gained“ zusammen. Der Vordergrund-Probe (`win_overlay.rs:580`
`FindWindowW("RiotWindowClass") == GetForegroundWindow()`) erkennt das Spielfenster richtig, und League hat den Fokus
**wirklich** verloren. Das Gate macht, was es soll. „Erholt sich nie“ stimmt auch nicht: Es gab fünf Erholungen.
Nach 07:31 kam keine mehr, weil um 07:40.23 ein lokaler Live-API-Client die Verbindung zu League hart schloss
(errno 10054 = Gegenseite weg) und danach nichts mehr geloggt wurde → die App wurde um 07:40 beendet [INFERENCE, stark].
Wer den Fokus genommen hat, lässt sich nicht belegen, weil `on_league_background` die Identität des neuen
Vordergrundfensters nicht loggt (siehe U3).

## Ursachen, nach Gewicht

### U1 — Gespeicherter Renderer `overlayRenderer_v1 = "webview"`: Ab dem nächsten Start gibt es gar kein Overlay mehr. Konfidenz: **hoch** (Code + DB belegt)

- Beleg DB: Die Kopie von `state.sqlite3` enthält `overlayRenderer_v1 = webview` (Hauptdatei Seite 151 sowie alle gültigen WAL-Frames 133–150; nie ein anderer Wert).
- Beleg Code: `crates/companion-app/src/desktop/host.rs:611-621` (`supervise`): Bei `!native` folgt `return`, der Overlay-Prozess wird **nie** gestartet.
  `host.rs:639-656` (`wait_for_native`): `value != Some("webview")`. Danach bleibt `NativeWindows` inaktiv,
  `Handle::overlay_window()` (`companion-backend/src/host.rs:212`) liefert über `NoShellWindow::exists()=false`
  (`host.rs:184-187`) `None`, und alle `show()`/`hide()` laufen ins Leere.
  Trotzdem loggt `overlay_window.rs:96-99` (`show_overlay`) `visible=true`. Das Log täuscht also ein sichtbares Overlay vor.
- Der Schalter steht weiter in der UI: „Natives Overlay (Beta)“ (`companion-app/src/settings/overlay/globals.rs:253-279`,
  Texte `companion-core/src/settings_model.rs:601-611`). Seine Aus-Stellung bedeutet seit Ticket 63
  (`companion-core/src/overlay_cards/native.rs:1-18`) „kein Overlay, keine Jungle-Stimme“. Wer Probleme hat, schaltet eine Beta ab.
- Log-Korrelation: Für die 12-08-Runde **nicht** die Ursache, denn der Kindprozess lief. Belege: `foreground_hook`-Zeilen
  sind nur mit aktivem `NativeWindows` möglich (`win_overlay.rs:396-416`), und die Jungle-Stimme entsteht nur im
  Overlay-Prozess (`companion-overlay/src/speech.rs`; `companion-app/src/settings/overlay/speech.rs` ist nur ein Probe).
  Offen ist ein Widerspruch: Der Wert steht schon im 22:25-UTC-Checkpoint vom 12-07 (mtime der Hauptdatei),
  der Prozess vom 12-08 hatte aber den Kindprozess. Wann genau umgeschaltet wurde, lässt sich aus der WAL nicht
  rekonstruieren. Sicher ist: **Jeder Start ab jetzt zeichnet nichts.**
- Fix (minimal, saubere Ablösung): Schalter und Schlüsselauswertung entfernen, das Overlay läuft immer nativ.
  - `host.rs` `supervise`/`wait_for_native`: Die DB-Abfrage entfällt. Es bleibt nur `COMPANION_OVERLAY` (Wert `webview` = aus, für Diagnose).
  - `globals.rs:253-279` (Switch-Zeile), `runtime.rs:832-846` `change_native`, `overlay_cards/native.rs` (`is_native`, `value`, `NativeSwitch`) und die i18n-Schlüssel `settings.overlay.native*` entfernen.
  - Der Persistenzschlüssel `overlayRenderer_v1` bleibt in `prefs.rs:55/139` als toter Schlüssel liegen (Keys nie umbenennen) und wird nicht mehr gelesen.
  - Tests nachziehen: `companion-app/tests/overlay_chains.rs:1160-1180`, `overlay_ssr.rs:658,691`,
    `companion-core/tests/overlay_cards.rs:1730,1769`, `tests/preview/interaction-manifest.js:7` (count 3 auf 2),
    `tests/preview/next/overlay.spec.js:31`.
  - Neuer Test: `wait_for_native` bzw. die Nachfolgefunktion liefert für `Some("webview")` native.
  - Sofortmaßnahme ohne Build: In den Einstellungen „Natives Overlay (Beta)“ wieder einschalten und Companion neu starten.

### U2 — Exklusives Vollbild: Topmost-Fenster sind dort grundsätzlich unsichtbar, und der Hinweis darauf ist im Rewrite geschwächt. Konfidenz: **hoch** (League-eigene Logs)

- Beleg: r3dlog 12-08 Zeile 148, `PresentMode: FullscreenExclusive` ab 06:09.68 UTC bis Spielende (T0+2286 s ≈ 00:42:55).
  Damit lief die Ranked-Runde **~35 von 36 Minuten in exklusivem Vollbild**.
  12-07 Mayhem: bis 22:24:02 FullscreenExclusive. `game.cfg` steht jetzt auf `WindowMode=0`.
- Absicht laut Code und Doku: `overlay_window.rs:89-93` („works in borderless and windowed modes, not in exclusive fullscreen“),
  `DECISIONS.md` D-70 (externes Fensteroverlay plus ehrliche Fullscreen-Infokarte, **keine** native FSE-Unterstützung;
  D-65 nur als Historie im eigenen DX11-Harness). Ein topmost/layered Fenster wird über einer exklusiven
  DXGI-Swapchain nicht komponiert. Das ist erwartetes Verhalten und kein Defekt.
- Verlust im Rewrite: `check_exclusive_fullscreen` (`win_overlay.rs:475-499`) bekommt über
  `NativeWindow::hwnd` (`overlay_windows.rs:221-223`) immer `None`. Das zweite Signal (Z-Order) fällt weg, und der Hinweis
  hängt allein an `SHQueryUserNotificationState == QUNS_RUNNING_D3D_FULL_SCREEN`.
  Der Hinweis wird außerdem nur bei `GetForegroundWindow()==game && game_started && in_game && visible` geprüft
  (`win_overlay.rs:421-431`) und nur im Hauptfenster angezeigt (`companion-app/src/topbar.rs:232`, `settings/overlay/events.rs:127`),
  nicht im Spiel. Ob er am 12-08 kam, ist unbekannt, denn `overlay-hint` wird nicht geloggt.
- Fix:
  1. `publish_fullscreen_hint` (`win_overlay.rs:505-529`): `tracing::info!` mit `quns_d3d`, `reachable` und dem Ergebnis.
  2. Ein verlässliches drittes Signal ohne Spielzugriff: `game_config::parse_game_config(cached_lol_config_path())`
     (`companion-backend/src/game_config.rs:229,290`) mit `window_mode == 0` → Hinweis. Lesen beim Wechsel zu `in_game`
     **und** bei jedem `on_league_foreground`, denn League hat am 12-08 mitten im Spiel umgeschaltet.
     Test: `publish_fullscreen_hint`-Unit-Test um den Fall „quns=false, hwnd=None, window_mode=0 ⇒ Hinweis“ erweitern
     (die bestehenden Tests stehen im `#[cfg(test)]`-Block von `win_overlay.rs`).
  3. Optional: Der Overlay-Prozess zeigt bei aktivem Hinweis nichts Neues. Bleibt bei D-70 (Infokarte), also kein In-Game-Rendering.

### U3 — Focus-Pingpong in Borderless: Die Ursache des Fokusverlusts ist unbelegt, weil das Diagnose-Log fehlt. Konfidenz: **mittel** (Muster belegt, Ursache [INFERENCE])

- Muster am 12-08 in Borderless: Nach jedem Einblenden verliert League den Fokus nach 1.44 / 0.62 / 0.88 / 4.99 / 13.4 s
  (Tabelle oben). In der exklusiven Phase (06:09–07:31) behielt League bei „sichtbarem“ Overlay 81 s lang den Fokus.
  Insgesamt war das Overlay in Borderless während laufender Partie (ab 05:09.07) nur **~26 s** auf „sichtbar“.
- Statisch kann das Overlay keine Aktivierung nehmen:
  - Builder `with_active(false)`, `with_visible(false)`, `with_mouse_passthrough(true)` (`companion-overlay/src/cli.rs:1017-1030`)
  - Anwenden mit `SWP_NOZORDER|SWP_NOACTIVATE` (`companion-overlay/src/window.rs:138`), `SW_SHOWNOACTIVATE` (`:143`), Ex-Style mit
    `WS_EX_TRANSPARENT|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW` (`:83-93`), Topmost mit `SWP_NOACTIVATE` (`:171`)
  - Retry-Tick mit `SW_SHOWNOACTIVATE` (`cli.rs:634-647`)

  Laufzeitbelege dafür fehlen [INFERENCE].
- Schwachstelle: Der Hook überspringt nur den **App-Prozess** (`WINEVENT_SKIPOWNPROCESS`, `win_overlay.rs:651`). Das Overlay ist
  jetzt ein eigener Prozess derselben Exe. Wird eines seiner Fenster Vordergrund (z. B. nach Klick im Move-Mode, in dem
  `NOACTIVATE` bewusst fehlt), wertet `win_event_proc` (`:624`) das als „nicht League“ und `on_league_background` (`:437-464`)
  blendet aus. Im Tauri-Original lag das Overlay im selben Prozess wie der Hook.
- Fix:
  1. Diagnose zuerst (kein Fix auf Verdacht, D-46): In `on_league_background` vor `log_decision` Klasse und PID von
     `GetForegroundWindow()` mitloggen (nur bei Änderung, wie `log_decision`) und markieren, ob die PID die des
     Overlay-Kindes ist. Die PID ist in `host.rs:672-675` bekannt und z. B. in einem `AtomicU32` im `AppState` ablegbar.
  2. Erst wenn das Log „Vordergrund = Overlay-Kind“ zeigt: In `win_event_proc`/`reassert_and_check` die Fenster des
     Overlay-PIDs wie „League bleibt vorn“ behandeln (kein Hide), und `league_game_is_foreground` entsprechend erweitern.
     Test: Unit-Test einer reinen Entscheidungsfunktion `foreground_owner(fg_pid, game_pid, overlay_pid)` neben `select_loading_target`.

### U4 — Wiedereinblenden hängt an `game_started`, und ein Hook-Show setzt kein Rechteck. Konfidenz: **mittel/niedrig** (Codepfad belegt, am 12-08 nicht ausgelöst)

- `on_league_foreground` blendet nur bei `game_started && in_game && !visible` ein (`win_overlay.rs:408-416`).
  `game_started` setzt allein die Ladebildschirm-Bindung (`loadscreen_manager.rs:244`). Fehlt sie (Late-Attach, Start mitten
  in der Partie, Ladebildschirm-Bindung gescheitert), blendet nur noch `live_client.rs:159-165` beim **einmaligen**
  `in_game`-Übergang ein, und das nur, wenn League genau in diesem Tick vorn ist. Ein einziger Alt-Tab macht das
  Overlay dann für den Rest der Partie unsichtbar. (Identisch im Tauri-Original, also keine Regression, aber dieselbe Symptomklasse.)
- `on_league_foreground` ruft nur `w.show()` (`:416`) ohne `set_position/set_size`. War der erste Show der Hook-Pfad, bleibt das
  Fenster auf `WindowState::hidden(1920, 1080)` bei (0,0) (`overlay_windows.rs:244`). Bei 2560×1440 liegen dann `panel` (1785,1321),
  `skills` (1162,1199) und `jungler` (2306,761) aus `overlayPanelPos_v1` außerhalb des Fensters. Am 12-08 kam der erste Show über
  `show_overlay` mit Monitorrechteck, daher hier nicht ausgelöst.
- Fix: In `on_league_foreground` statt `w.show()` dieselbe Platzierung wie `show_overlay` nutzen
  (`target_monitor_bounds` → `set_position`/`set_size`, dann `show`). Am einfachsten: `overlay_window::show_overlay` öffentlich
  so schneiden, dass der Hook den Inhalt von `on_ui_thread` direkt aufruft. Die Bedingung `game_started` durch
  `in_game` ersetzen (der Live-Poll ist die Quelle der Wahrheit für „Partie läuft“). Tests: die Fake-Shell-Tests in
  `overlay_windows.rs` (`shell_with`, ab `:510`) um „Hook-Show ohne vorherigen show_overlay setzt Monitorrechteck“ und
  „game_started=false, in_game=true, League kommt nach vorn ⇒ sichtbar“ erweitern.

### U5 — Leere Panels bei sichtbarem Fenster. Konfidenz: **niedrig** (nichts davon belegt)

- Hold: In der DB stehen `panel`, `timers`, `jungler` und `inhibitors` auf `always` (`overlayHold_v1`). Der Default „Hold auf Tab“
  (`prefs.rs:634-660`) greift also nicht. `wards`/`skills`/`itemdiff`/`mayhemTier` sind aus. Die Positionen liegen alle
  im Bildschirm (2560×1440). Die Monitorgröße deckt sich mit `Augment-Aufnahme client_width=2560 client_height=1440`.
- Inhalt: In den ~26 s Borderless (Minute 0–1) gibt es fachlich kaum Inhalt. Timer erscheinen erst nach Objective-Events,
  der Jungler-Strip erst nach einer Sichtung (`Freshness::None`, `gate.rs:118-127`). Leere Panels sind dann korrekt [INFERENCE].
- Rendering (glow, per-pixel Alpha, eframe-Erstframe-Show) ist durch `--selftest` am 2026-12-03 auf dieser Maschine grün
  (Memory). Ein Laufzeitbeleg im Spiel fehlt.
  Offen bleibt das 12-07-Fenster Borderless + Move-Mode `visible=true` 22:24:39–22:25:26 mit League im Vordergrund:
  Wenn der Kindprozess lief, hätten Move-Platzhalter sichtbar sein müssen. Das ist nicht entscheidbar, weil weder Kindprozess
  noch Renderer geloggt werden.
- Fix (Diagnose): Der Overlay-Prozess schreibt keine Logs. Minimal: `tracing` im Kind auf dieselbe Logdatei bzw. eine
  `overlay.<datum>.log` im selben Ordner leiten (`companion-overlay/src/cli.rs` Start des `--pipe`-Pfads). Je angewandter
  `Window`-Nachricht `visible/rect/interactive` loggen (nur bei Änderung), dazu einmalig den gewählten Renderer (glow/wgpu).
  Außerdem in `host.rs` `supervise` bei `!native` ein `tracing::warn!("overlay process disabled by overlayRenderer_v1")`.
  Das hätte U1 sofort sichtbar gemacht.

## Kette „Spiel vorn“ → Pixel (Frage 1), mit Bruchstellen

1. Der Live-Poll (`live_client.rs:159-170`) setzt bei gameTime>0 einmalig `in_game` und ruft `show_overlay`, wenn League vorn ist.
   Danach läuft jede Runde `reassert_and_check` (`win_overlay.rs:598`) → `on_league_foreground`/`on_league_background`.
   Parallel feuert der WinEvent-Hook (`win_overlay.rs:610-651`). **Bruch:** U3, U4.
2. Die Entscheidung trifft `AppState::overlay_visible` bzw. die Bedingungen in `on_league_*`, auf dem „Main-Thread“ des Hosts
   (`DesktopHost::run_on_main_thread_boxed` = `spawn_blocking`, `host.rs:118-121`).
3. Die Wirkung läuft über `Handle::overlay_window()` → `OverlaySwitch` → `NativeWindow` (`overlay_windows.rs:136-224`).
   Das ist nur ein `watch`-Zustand. **Bruch:** U1 (kein Kind, `NoShellWindow`, alles ein No-op).
4. Transport: `NativeWindows::messages()` (`overlay_windows.rs:280-310`) → `ServerSession::serve_with_windows` (`host.rs:690-696`) → Pipe.
5. Im Kind: `cli.rs:870-895` bekommt `WindowMessage`, setzt `set_window_visible` und `desired_visible` und ruft
   `apply_pending_window` → `window::apply` (`window.rs:125-175`). Der Retry-Tick alle 200 ms (`cli.rs:910-925`) prüft die Sichtbarkeit erneut.
6. Zeichnen: Das eframe/glow-Frame (`app.rs:1135ff`) baut je Panel eine `GateInput` (`app.rs:840-870`) und prüft
   `PanelGate::visible` (`gate.rs:336-357`): Master, `window_hidden`, Move, Schalter, Hold, Frische. **Bruch:** U5.
7. Darstellung: DWM-komponiertes Topmost-Fenster. **Bruch:** U2 (exklusives Vollbild).

## Was das Tauri-Original anders machte (Frage 6)

Verglichen mit `380229c:src-tauri/src/{win_overlay,overlay_window}.rs` (letzter Main-Stand vor dem Rewrite; Auszüge in `old/`).
- Die Gate- und Hook-Logik ist 1:1 portiert (`diff` von `on_league_foreground` und `show_overlay`/`hide_overlay` zeigt
  nur Typ- und Pfadänderungen). Die `not_foreground`-Flanken sind also **keine** Regression.
- Verloren gegangen sind:
  - Das Overlay war ein Webview-Fenster **im App-Prozess**: kein Renderer-Schalter, kein Kindprozess, der fehlen kann (→ U1).
    Zudem übersprang `WINEVENT_SKIPOWNPROCESS` das Overlay selbst (→ U3).
  - Die Overlay-HWND war bekannt, deshalb hatte der Vollbild-Hinweis das Z-Order-Signal. Jetzt `hwnd()=None` (→ U2).
  - `reassert_topmost` war `set_always_on_top(false)` + `(true)` (ein echter Z-Order-Toggle). Jetzt geht ein erneut gesendeter
    Zustand ans Kind, das `SetWindowPos(HWND_TOPMOST, …NOACTIVATE)` ruft (`window.rs:171`). Das ist funktional gleichwertig, aber nicht belegt.
  - Die Fehler des Webview-Overlays landeten über den Webview im App-Prozess. Das Kind loggt nichts, und ein Absturz
    erscheint nur als `overlay child failed` im Host (`host.rs:624`; am 12-07/08 nicht im Log) (→ U5-Diagnose).
- Das Tauri-Overlay startete ebenfalls 1920×1080 (`tauri.conf.json`, Fenster `overlay`), und der Hook-Show setzte dort ebenfalls kein Rechteck (U4 ist alt).

## Empfohlene Reihenfolge

1. U1 sofort: Schalter wieder einschalten (Nutzer) bzw. Schalter entfernen (Code).
2. U2: Spiel auf Borderless stellen **und dort lassen**. League hat am 12-08 nach 80 s selbst auf exklusiv gewechselt
   (Alt+Enter bzw. In-Game-Einstellung). Dazu den Hinweis per `game.cfg`-Signal härten und loggen.
3. Die Diagnose-Logs (U3-Fix 1, U5-Fix) vor jeder weiteren Verhaltensänderung, dann eine echte Borderless-Partie erneut prüfen.
4. U4 als Robustheitsfix mit Tests.
