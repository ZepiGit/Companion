# Feature 9 — `fullscreen`: Companion-Ist

Datum: 2026-10-16 · Autor: plan-analyst. Statische Bestandsaufnahme des aktuellen Arbeitsbaums, keine Codeänderung, kein Build/Testlauf, kein League-Start. `BRIEF-IST.md`, Ordner-README, `CLAUDE.md`, D-28/D-64/D-65 und `native-overlay/README.md` wurden gelesen. Pfade sind repo-relativ. Historische Laufbelege sind keine neu ausgeführte Verifikation.

## 1. Ist-Stand bestätigt

**Kernbefund:** Zwei getrennte Ausgabepfade existieren, aber kein abgenommenes „alle Overlays in League-Fullscreen“. Der Desktoppfad bleibt Tauri/WebView + Win32-Topmost. Der native DX11-Adapter kann aus seinem Datenmodell nur Augment-Badges und Minimap-Textmarker zeichnen. Tauri startet den Pipe-Server, nicht den Injector. Der dokumentierte einzige League-Versuch endete mit `stage=module-enumeration WinError=5`; weder Hookstart noch native League-Ausgabe sind belegt (`src-tauri/src/main.rs:563-576`, `src-tauri/src/native_overlay_bridge.rs:459-470,545-626`, `native-overlay/src/game_hook.cpp:165-185,194-225`, `native-overlay/README.md:76-106`).

### 1.1 Entscheidungsgrenze

- D-28 beschreibt den externen Fenstermanagerpfad und den verworfenen alten Injection-Plan (`docs/DECISIONS.md:124-129`). D-64 präzisiert WindowMode und die bloß indizielle Vollbildwarnung (`docs/DECISIONS.md:488-497`). **D-65 ist die spätere, eng auftragsbezogene Ausnahme**: native Ausgabe mit unveränderten Datenquellen; zuerst eigener DX11-Harness, danach autorisierter Custom-Test; kein Umgehen einer Vanguard-/Signaturblockade (`docs/DECISIONS.md:499-510`).
- „Wie Blitz“ ist keine Erlaubnis zum Portieren fremden Injectors oder zum Umgehen des bestehenden AccessDenied. Die Fremd-App-Synthese steht separat in `spec-fullscreen.md`; diese Ist-Datei bewertet eigenen Code. Der vorhandene Adapter beansprucht ausdrücklich keine Riot-Freigabe (`native-overlay/README.md:99-106`).
- **Abgleich mit der vorliegenden RE-Spec:** Beide Analysen verlangen D-64 als ehrlichen Produktpfad, eigenen Harnessnachweis für alle Overlayarten und eine belegte zulässige Riot-/Middleware-Integration vor separat autorisiertem League-Test. Die Spec trennt Blitz' WH_GETMESSAGE-Loader vom Companion-RemoteThread-Pfad, erklärt die dokumentierte WinError5-Stage nicht zu einer bestimmten Einzelursache und autorisiert keinen Loaderwechsel als Ausweg (`spec-fullscreen.md:5-9,63-69,202-227,299-304`). Die Fremd-App-Details werden hier nicht als Companion-Ist ausgegeben.
- Graphify wurde als Architekturhinweis konsultiert; der Graph nennt den alten verworfenen Plan und ältere Funktionszeilen. Für den aktuellen nativen Stand gilt deshalb der gelesene Arbeitsbaum, nicht dieser veraltete Graph (`graphify-out/graph.json:27149-27150,27298-27303`, aktuelle Ausnahme `docs/DECISIONS.md:499-510`).

### 1.2 Externes Overlay / Fullscreen-Indizien

| Ort | Tatsächliche Funktion |
|---|---|
| `src-tauri/tauri.conf.json:25-57` | `overlay` und `loadscreen`: transparent, dekorationslos, alwaysOnTop, skipTaskbar, focus/focusable false, zunächst unsichtbar. Kein in-game Present-Renderer. |
| `src-tauri/src/win_overlay.rs:138-178` | **Nur `WS_EX_TOOLWINDOW` wird manuell ergänzt.** TOPMOST gehört zu tao `alwaysOnTop`, NOACTIVATE zu `focusable:false`, LAYERED/TRANSPARENT zur Cursor-Durchleitung. Manuelles Setzen aller Bits wäre falsch; tao überschreibt ExStyles bei Fenstermutationen. |
| `src-tauri/src/win_overlay.rs:180-194` | `reassert_hardening` für beide Fenster nach Mutation auf dem UI-Thread. |
| `src-tauri/src/overlay_window.rs:46-65,81-115` | Monitor des Spiels, sonst Primärmonitor; Overlay ist monitorfüllende Leinwand, Panels darin absolut positioniert. `on_ui_thread` führt Fensterarbeit aus und härtet anschließend nach. |
| `src-tauri/src/overlay_window.rs:117-159` | Hide respektiert aktuellen Sichtbarkeitszustand; Topmost-Reassert toggelt false/true; Move-Modus nimmt gezielt Fokus-/Cursor-Sperre zurück. |
| `src-tauri/src/state.rs:276-322` | Master + Move/Preview oder inGame+Foreground bestimmen externe Sichtbarkeit; Master-Aus beendet Move/Preview. |
| `src-tauri/src/win_overlay.rs:245-329` | Beim League-Foreground Overlay zeigen/reasserten, danach prüfen; Background versteckt Ingame-Overlay außer expliziter Vorschau/Move und versteckt Loadscreen. |
| `src-tauri/src/win_overlay.rs:331-365` | Kandidat muss Monitor mit 2 px Toleranz bedecken. Shellzustand QUNS_RUNNING_D3D_FULL_SCREEN oder Z-Order „Overlay unter Spiel“ sind **nur Konfliktindizien**, kein exklusiver Scanout-/Unsichtbarkeitsbeweis. |
| `src-tauri/src/win_overlay.rs:94-100,431-479` | `exclusive_fullscreen_signal = quns || reachable == Some(false)`; Hook `EVENT_SYSTEM_FOREGROUND`, `WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS`, Top-Level-Events. Sekundenpoll ergänzt Fokuswechsel-Hook (`src-tauri/src/live_client.rs:90-98`). |

**Hinweis-Lebenszyklus:** Backend emittiert einmal pro Latch `{kind:"exclusive_fullscreen"}` auf `overlay-hint` (`win_overlay.rs:356-364`); Reset beim ChampSelect-Eintritt (`lcu_client.rs:499-500`). Hauptfenster setzt Badge, aktualisiert Preflight, loggt und zeigt Modal einmal pro App-Session. Badge-Klick löscht Flag und öffnet Modal erneut; Close/Backdrop schließen Modal (`ui/main.js:48-110`). Preflight liest nur `overlayHintShown`, Modulanzahl und Master, nicht bestätigte native Zeichnung (`ui/main.js:6807-6856`). Der Kommentar „echtes exklusives Vollbild“ in `ui/main.js:48-50` ist gegenüber D-64 und aktueller Win32-Doku zu stark; maßgeblich ist indizielle Logik.

### 1.3 Spielkonfiguration: echter Datei-Opt-in, keine Fullscreen-Lösung

`get_game_window_mode` liest `game.cfg`, `set_borderless_windowed` schreibt nur auf Nutzeraktion, `restore_game_config` restauriert Backup (`src-tauri/src/main.rs:281-305`). Zuordnung **0 Fullscreen, 1 Windowed, 2 Borderless**, fehlender WindowMode ist Fehler (`game_config.rs:65-68,258-265,296-297`). `set_borderless_at` liest ohne 5-s-Cache, gibt bei 2 false zurück, legt einmal `game.cfg.backup` an, ändert nur `[General]` bzw. ergänzt Schlüssel/Sektion, schreibt 2 und invalidiert Cache (`game_config.rs:308-371`). Restore kopiert Backup zurück und invalidiert Cache (`game_config.rs:374-392`). Native Bridge ändert diesen Modus nicht.

## 2. Dateien, Datenverträge, Events, Commands, Settings und CSS

### 2.1 Rust → C++: produktiver Wire-Vertrag

Transport ist UTF-8-JSON, genau ein Snapshot pro LF-Zeile, maximal **65.536 Bytes inklusive LF**. Rust begrenzt serialisierte Ausgabe, C++ zusätzlich JSON-Tiefe 64. Pipe-Tick 250 ms, Write-Timeout 750 ms, Evidenz-TTL 1200 ms (`native_overlay_bridge.rs:27-30,467-519`, `native-overlay/src/model.h:12-13,119-137`).

```text
WireSnapshot {
  protocol: 1, type: "snapshot",
  backendEpoch: string, sequence: u64, sentAtUnixMs: u64,
  overlayControl: { enabled: bool, revision: u64 },
  augmentSelection: AugmentSelectionSnapshot,
  minimapFrame: null | {
    evidenceBinding: {
      gameId: i64, sessionKey: string, observedAtUnixMs: u64,
      gameClientRectPx: { x:i32, y:i32, width:u32, height:u32 }
    },
    ttlMs: 1200,
    markers: [{ xPx:f64, yPx:f64, text:string, remainingSeconds:u32,
                source:"manual"|"live",
                kind:"jungle"|"heal"|"dragon"|"baron"|"inhibitor" }]
  }
}
```

Definitionen: `native_overlay_bridge.rs:54-143,459-470`; `OverlayControl` in `state.rs:33-46`. `minimapFrame` wird als Option immer serialisiert (bei None null), C++ akzeptiert auch fehlendes Feld als Löschen (`native_overlay_bridge.rs:459-470`, `native-overlay/src/model.h:243-249`). Kein HTML-/JS-/Befehlskanal, kein allgemeiner Draw-List-Transport.

**AugmentSelection wird unverändert typisiert übernommen**, nicht zu einer neuen Wahrheitsquelle umgeschrieben (`native_overlay_bridge.rs:490-507,531-551,582-614`). Vollständiger relevanter Typ:

- Schema/Ordnungsfelder: `schemaVersion,generation,revision,matchSessionId,offerId,offerRevision,ratingRevision,observationSequence`.
- Kontext: `mode,queueId,modeVariant,championId,championName,gamePatch,phase,dialogVisibility,gameForeground,gameMinimized,uncertaintyReason`.
- Frische: `freshnessAgeMs,visibilityAgeMs,identityAgeMs,evidenceTtlMs`.
- `geometry:{captureWidthPx,captureHeightPx,gameClientRectPx,coordinateSpace:"capture_px",scaleMilli}`.
- `choices[]:{slot,key,rawSourceKey,localizedName,rarity,actionKind,currentLevel,offeredLevel,cardRectPx,identityConfidence,rating}`.
- `rating` enthält Quellen-/Schema-/Population-/Patch-/Zeit-/TTL-Metadaten und Label, nicht bloß einen Tierbuchstaben.

Quellen: `src-tauri/src/augment_selection.rs:81-95,117-146,174-220`; TS-Verträge `ui/tauri-types.d.ts:83-107` und Augment-Typ `:388-432`.

**Empfängerseite:** `Model::accept` prüft Protokoll, Typ, Epoch, strikt steigende Sequenz, Transportalter <1200 ms und Zukunft höchstens 100 ms. Epoch-Wechsel nur nach Reconnect. Control-Revision darf nicht zurücklaufen; Master-Aus leert beide Primitive und sperrt alte Augmentgeneration auch über Reconnect (`native-overlay/src/model.h:117-159`). Augments: genau drei geordnete, geometrisch gültige Karten, pending_visible/visible, Foreground, nicht minimiert, mayhem/arena, frische Identitäts-/Sichtbarkeitsevidenz; gleiche observationSequence verlängert Frist nicht (`:197-241`). Rating wird beim Zeichnen erneut gegen Schema 3, provider blitz.gg, Quellen-URL, mode/champion-Population, major.minor-Patch und Quellenzeiten/TTL geprüft; ungültig ergibt `-` statt erfundener Bewertung (`:85-110,173-185`).

**Minimap-Grenzen:** max. 32 Marker, 16 Unicode-Codepoints, keine Kontrollzeichen, remainingSeconds ≤86400, Koordinaten im gebundenen physischen Clientbereich. Rust verlangt exakte Übereinstimmung mit vorherigem Live-Binding und aktueller Masterrevision; `ttlMs` setzt nur Backend, nie Frontend (`native_overlay_bridge.rs:54-143,222-283,319-370`). C++ prüft separat Binding/TTL/Enums, erneuert gleiche Evidenzzeit nicht und interpoliert Countdown nicht eigenständig (`native-overlay/src/model.h:243-275`). Rust-Code verbietet `char::is_control`; C++ verwirft auch C1-Steuerzeichen explizit (`:41-61`).

**Geometrie:** Badges von Capture-Pixeln in Backbuffer; Marker von Desktop-Pixeln über tatsächlichen physischen Clientursprung und -größe in Backbuffer. Clientrechteck muss mit tatsächlichem HWND bis 1 px übereinstimmen, auch bei negativen Monitorursprüngen (`native-overlay/src/model.h:161-193`). `physical_client` stellt nur eigenen Thread-DPI-Lesekontext um (`game_hook.cpp:185-192`). Keine CSS-Positionen/Panel-Layouts im Wire-Vertrag.

### 2.2 Produzenten und Sicherheits-/Startkette

1. Tauri verwaltet `NativeOverlayBridge::default`, startet in setup `start(app)` ohne separaten Native-Schalter (`main.rs:428-434,563-565`). `start` erzeugt **nur** asynchronen Pipe-Server, führt keinen Injector/Attach aus (`native_overlay_bridge.rs:545-626`).
2. Pipe `\\.\pipe\LoLCompanion.NativeOverlay.<CurrentUserSID>`, ACL `D:P(A;;GRGW;;;<SID>)`, outbound-only, reject_remote_clients, first_pipe_instance, max_instances 1; SID wird aus eigenem Token gelesen (`native_overlay_bridge.rs:390-453,554-574`). SID/Pipename nicht als Nutzerlog gedacht (`native-overlay/README.md:116`).
3. Client-PID kommt von `GetNamedPipeClientProcessId`. Live-Auswahl wird nur gelesen/geliefert, wenn PID ungleich null und gleich PID des aktuellen League-Spielfensters ist; vor/nach Lesen und vor Minimap-Lieferung erneut geprüft. Sonst idle selection + keine Minimap (`native_overlay_bridge.rs:298-319,450-453,531-551,582-607`). **ACL ist keine Riot-Autorisierung; `connected`/PID-Match ist kein Rendernachweis.**
4. `live_client` bindet genau den bestehenden `live`-Stand an gameId/sessionKey/observedAt/HUD-Clientrechteck. Frontend erhält dasselbe `evidenceBinding` im Event (`live_client.rs:175-229`). Overlay-Minimap sendet nur Marker aus bestehendem Controller, reicht Backend-Binding unverändert zurück und dedupliziert; fehlendes Binding erlaubt keine Veröffentlichung (`ui/overlay.js:902-920`).
5. `publish_native_overlay_minimap` erlaubt nur Fensterlabel `overlay`, prüft Ingame/Foreground/aktuellen Clientbereich und Masterrevision; kein freier Snapshot-Upload (`native_overlay_bridge.rs:306-370`).
6. C++ `NativeReceiver` öffnet Pipe `GENERIC_READ`, `SECURITY_IDENTIFICATION`, Overlapped-I/O. JSON läuft im Reader; Present übernimmt unveränderlichen Model-Snapshot mit try_lock. Reader verbindet nur nach frischem, erfolgreichem, nicht occluded Present; Reconnect verwirft Teilzeilen (`native-overlay/src/native_receiver.h:9-78`, `game_hook.cpp:246-255`). Harness-Fixture nutzt eigene PID-Suffix-Pipe (`native-overlay/src/platform.h:48-54`).
7. Master-Aus persistiert zuerst, stoppt Augment/Jungle, invalidiert Bridge, gibt Locks vor Emits frei, schließt Move und externe Fenster (`main.rs:96-146`). Neue Frames dürfen alten Off/On-Wechsel nicht überholen (`native_overlay_bridge.rs:239-253,872-904`).

### 2.3 Native Quellstruktur / Injector

| Datei | Verantwortung / begrenzter Umfang |
|---|---|
| `native-overlay/src/injector.cpp:49-76`, `hook.cpp:242-269`, `receiver.h:8-17` | Referenzpfad: `CompanionOverlayInjector.exe` erzeugt ausschließlich eigenen Harness-Kindprozess; `CompanionOverlay.dll` lehnt andere Host-EXE ab. Referenzrenderer/Receiver, kein League-Adapter. |
| `native-overlay/src/native_injector.cpp:105-145` | `CompanionNativeInjector.exe`: Standard/`--harness` erzeugt eigenen Harness; `--league` verlangt explizit `--pid --exe --sha256`; keine Harnessoption/Fixture im Leaguezweig. DLL-Pfad ist fester Sibling `CompanionNativeOverlay.dll`, kein freier DLL-Parameter, kein PID-Scan. |
| `native-overlay/src/native_injector.cpp:8-101` | Toolhelp-Modulauflösung, gewöhnlicher LoadLibraryW-/CreateRemoteThread-Bootstrap; Hash+Dateiidentität, x64, tatsächlicher Prozessimagepfad, Startzeit, eindeutiges Ziel-HWND. Verweigerung wird mit Stage/WinError ausgegeben, kein Privileg-Eskalationspfad. |
| `native-overlay/src/identity.h:9-29,35-80` | Rechte `CREATE_THREAD|QUERY_INFORMATION|VM_OPERATION|VM_WRITE|VM_READ|SYNCHRONIZE`; VM_READ als Rechtebit, kein ReadProcessMemory. Bootstrap magic/version/size/PID/kind/fixture/created_at/window/image, Dateiidentität Volume/File-ID/SHA-256. Zielname League nur in `Game/League of Legends.exe`. |
| `native-overlay/src/game_hook.cpp:287-310` | DLL validiert Bootstrap, eigenen Host/PID/Startzeit/Dateiidentität und HWND-Eigner erneut; Harness außerdem gleicher Siblingordner. Nur Harness löst Capture-Callback auf. Worker/Reader werden vor Hookstart gestartet. |
| `native-overlay/src/game_hook.cpp:270-285` | MinHook für Swapchain-vtable Present [8] und ResizeBuffers [13], aus eigenem DX11-Probe-Device ermittelt. |
| `native-overlay/src/game_hook.cpp:194-225` | Native Ausgabe nur bei DXGI GetFullscreenState(TRUE), geprüftem HWND, Foreground, nicht minimiert und gültigen GPU-/Snapshot-Gates. Borderless bleibt externer Renderer. |
| `native-overlay/src/game_hook.cpp:311-328` | `StopNativeOverlay`: Hooks deaktivieren, begrenztes Warten auf Callbacks/Worker, idempotenter Ergebniscode nach abgeschlossenem Stop; DLL/Core/Trampoline absichtlich resident, kein Hot-Unload. |
| `native-overlay/src/model.h:111-113,117-283` | Wire-Validierung und ausschließlich `Frame{badges,markers,enabled}`. |
| `native-overlay/src/render_gate.h:7-52`, `graphics_state.h:9-75`, `resource_binding.h:1-28` | Try-lock-Present, Resize-/Update-Leases, Pipeline-/COM-Sicherung und Device-/Swapchain-Identität. |
| `native-overlay/src/harness.cpp:184-251`, `harness_display.h:39-55` | Eigener DX11-Testprozess, Fixture/Vollbild/Resize/Recreate/MRT/UAV und Wiederherstellung des ursprünglichen primären Displaymodus; kein Spielcode. |
| `native-overlay/tools/prepare-imgui.ps1:1-20`, `build.ps1:22-24` | Gepinnter eigener DX11-Backendpatch als generierter Buildoutput; Shader-/Fontfehlerpfade. |

Unterstützt werden threadfähige FL11_0-D3D11-Devices, RGBA/BGRA ohne MSAA; Single-threaded Devices, HDR/MSAA, Present1 und DX12 nicht. OM-UAV oder Backbuffer-SRV/UAV-Alias führt zu sicherem Skip (`game_hook.cpp:149-150,210-218`, `graphics_state.h:12-31`, `native-overlay/README.md:110-112`). JSON/Fonts/Shadererstellung liegen in Reader/Worker, keine neue Datei-/Netzarbeit im Present (`game_hook.cpp:65-135`, `native_receiver.h:9-18`).

### 2.4 Abdeckungsmatrix Overlay → Bridge → native DLL

„Ja“ bedeutet vorhandener Daten-/Renderpfad, **nicht erfolgreiche League-Ausgabe**. Ausschluss ergibt sich aus dem vollständigen `WireSnapshot` mit nur zwei Featurefeldern (`src-tauri/src/native_overlay_bridge.rs:459-470`) und C++ `Frame`/`draw_frame` (`native-overlay/src/model.h:111-113`, `native-overlay/src/game_hook.cpp:165-185`).

| Oberfläche | Aktueller Produzent | An Bridge geliefert? | Native Ausgabe / fehlender Vertrag |
|---|---|---|---|
| Gold-/Itemprogress-Panel `#panel` | `ui/overlay.js:295-389`, Metadaten/LolData | **Nein** | Kein Gold-, Zielitem-, Komponenten-, Fortschritts-, Preis-/Icon- oder Panelrechteck-Feld; keine Panel-/Itemrenderer-Primitiven. |
| Item Value Difference `#itemdiff` | `ui/overlay.js:631-669` | **Nein** | Kein Team-/Spieler-Itemwert-/Differenzschema, keine Vergleichstabelle/Icons. |
| Skill-Empfehlung `#skills` | `ui/overlay.js:554-627` | **Nein** | Keine Skilllevel-/Empfehlungs-/Icons-Primitiven. Für „alle“ im Umfang mitzuführen. |
| Objektiv-/Death-Timer-Zeitachse `#timers` | `ui/overlay.js:394-550` | **Nein als Panel** | Derselbe Quelldatenhelfer speist teilweise Minimap, aber keine Achse/Ticks/Deathrows im Wire. Minimap-Zweig filtert automatische Reihen auf `kind === "obj"`, keine Todeszeilen (`ui/minimap-timers.js:162-165`). |
| Augment-Auswahlbadges `#augment-badges` | Backend `snapshot_typed`, `ui/overlay.js:775-864` extern | **Ja** über `augmentSelection` | Drei Badge-Rechtecke + Tier + Scope. Native Texte sind fest `Champion/Allgemein/Ohne Daten`, kein Championname/Blitz-Quellenlabel wie im WebView und kein kompakter CSS-Badgezweig (`model.h:173-185`, `game_hook.cpp:165-178` versus `ui/overlay.js:760-811`). Nicht gesamte Mayhem-Hub-/Details-UI. |
| Minimap-Timer Dragon/Baron/Inhibitor sowie manuelle Camp-/Healmarker | `ui/minimap-timers.js:145-180,308-327`, Callback `ui/overlay.js:902-920` | **Ja** über `minimapFrame` | Nur begrenzte Textmarker mit Hintergrund; Quelle/kind werden geprüft, danach als x/y/text gerendert. Keine automatische neue Camp-/Relikterkennung durch Bridge (`model.h:243-275`). |
| Jungle-Tracker: Panel, Heatmap, Last-seen, Respawn, Sprachhinweis | `ui/overlay.js:925-962`; eigene `JungleTracker` Views/Controller | **Nein** | Weder `jungle-tracker`-Snapshot noch Geometrie/Heatmap/Trackerstatus im Wire; `kind:"jungle"` ist lediglich ein **manueller Camp-Timer**, nicht gegnerischer Jungler. Native DLL hat keinen Heatmap-/Trackerrenderer. Speech bleibt eigener UI-Konsument. |
| Loadscreen | `src-tauri/src/loadscreen_manager.rs:31-44,125-195`, `ui/loadscreen.js` | **Nein** | Kein loading-screen-Datenfeld/Spielertabelle/Bilder/Loadscreen-Layout; derzeit eigenes externes HWND. Native Bridge-`active_rect` verlangt bereits `in_game`, während Loadscreen nur bis `!game_started` angezeigt wird (`native_overlay_bridge.rs:306-319`, `loadscreen_manager.rs:125-146`): **eigener Loading-Kontext erforderlich**, nicht alte Live-Evidenz umetikettieren. |

Vorhandene DOM-Flächen einschließlich zusätzlicher Skills/Itemdiff und beider Jungle-Ansichten: `ui/overlay.html:329-341`; registrierte verschiebbare Panels: `ui/shared.js:947-953`.

### 2.5 Events und Commands beidseitig

| Vertrag | Payload / Konsument / Registrierung |
|---|---|
| `overlay-hint` | `{kind:"exclusive_fullscreen"}`; emit `win_overlay.rs:360-363`, Listener `ui/main.js:65-81`; keine verlässliche DXGI-Modusmeldung. |
| `native-overlay-status` | `{revision,state,connected,clientPid,gameClientMatched,lastError}`; Zustände starting/listening/connected/disconnected/unavailable. Emit `native_overlay_bridge.rs:32-52,211-219`. **Kein aktiver UI-Listener im untersuchten ui-Code**, nur TS-Deklaration `ui/tauri-types.d.ts:615`; heutige Preflight liest ihn nicht (`ui/main.js:6807-6856`). |
| `get_native_overlay_status()` | BridgeStatus-Snapshot, PID-Match wird neu berechnet; Definition `native_overlay_bridge.rs:285-296`, Handlerregistrierung `main.rs:433`. Kein Attach-Befehl. |
| `publish_native_overlay_minimap({frame})` | TS-Input ohne ttlMs; Label- und Evidenzprüfung; `native_overlay_bridge.rs:348-370`, `main.rs:434`, Typ `ui/tauri-types.d.ts:99-107,518-519`, Aufrufer `ui/overlay.js:909-919`. |
| `live` | Bereits vorhandenes Event mit Ingame/GameTime, gameId/sessionKey/observedAt/evidenceBinding/hud, Spielern/Items/Events/Abilities; `live_client.rs:199-229`. Nicht vollständig an native DLL gespiegelt. |
| `augment-selection` | AugmentSelectionSnapshot; Desktop nutzt Listener+Snapshot-Hydration (`ui/overlay.js:867-870`); Pipe liest dieselbe Backendquelle (`native_overlay_bridge.rs:582-590`). |
| `overlay-control`, `get/set_overlay_control` | `{enabled,revision}`; Persistenz-vor-State, Invalidierung-vor-Emit (`main.rs:90-146`). Handler `main.rs:432-435`. |
| `check_game_config`, `get_game_window_mode`, `set_borderless_windowed`, `restore_game_config` | bool, 0/1/2, Result<bool>, Result<void>; `main.rs:273-305`, Registrierung `:445-448`, UI `main.js:7411-7462`. |

### 2.6 Settings, i18n, CSS

- **Kein separater nativer Enable-/Attach-/Injector-/Rendererwahlschalter** in `OverlayPos` oder AppState; derzeit nur allgemeines `overlaysEnabled`, Default true. Persistenz `settings.json`, Runtime `AppState.overlay_control`; xPx/yPx sind ungenutzte Altpositionen, kein Native-Layout (`settings.rs:12-45`, `state.rs:158-160,276-322`). Loadscreen-Switches `loadscreen/loadscreenLive/loadscreenLiveOnly` sind eigene Gates (`settings.rs:22-32`).
- UI Master `#overlay-master-toggle`, Preflight `#overlay-preflight`, Move/Preview `#ov-move/#ov-preview`, Module `#overlay-module-toggles` (`ui/index.html:789-804`). Handler Master/Move/Preview `ui/main.js:6335-6389`; Hold-Einstellungen `:6633-6704`.
- AppStorage-Keys: `overlayPanelPos_v1` CSS-Panelkoordinaten (`ui/overlay.js:45-48`), `overlayHold_v1` (`:152-160`), `mayhemTier_v1`, `itemProgress_v1`, `timers_v1`, `skills_v1`, `itemdiff_v1` (`ui/shared.js:1006-1039`); `minimapCalibration_v1/minimapDuration_v1` (`ui/minimap-timers.js:185-187`). Native erhält diese Keys nicht als Settingsobjekt. Minimap-Hold/Master/Visibility sind bereits in erzeugten Markern angewendet (`ui/overlay.js:906-919`, `ui/minimap-timers.js:154-158,313-327`). Augment-Opt-in synchronisiert `set_augment_overlay_enabled` und stoppt Backendbeobachtung bei Aus (`ui/main.js:6541-6558`, `src-tauri/src/augment_overlay.rs:938-947`).
- i18n vorhanden: `overlay.hintBadge/hintTooltip` (`ui/i18n.js:346-351`), `overlay.fullscreenTitle/fullscreenDesc1/fullscreenDesc2` (`:316-318`), `settings.preflight.fullscreenWarn/fullscreenOk` (`:1118-1119`), `settings.gameConfigHint` (`:583`), `settings.overlay.checkConfig/applyBorderless/restoreConfig` (`:329-331`), `settings.windowMode.fullscreen/windowed/borderless` (`:1223-1225`). Alle sind en/de/es/ko. Neue Status-/Fehler-/Aktionskeys müssen diese vier Sprachen mitführen; Französisch ist kein regulärer Satz (`CLAUDE.md:172-174`).
- UI-Markup enthält alte zu starke Defaulttexte „Exklusives Vollbild erkannt / durch Windows blockiert“, während i18n tatsächlich „Möglicher Konflikt“ übersetzt; nicht Markup-Fallback als Laufzeitbefund ausgeben (`ui/index.html:1206-1210`, `ui/i18n.js:316-318`). Config-Handler enthält noch englische Alert-/Statusstrings statt i18n (`ui/main.js:7420-7460`); separate native UI sollte diese Konvention nicht wiederholen.
- Desktop-CSS: Badge `.aug-badge` und kompakter Zustand (`ui/overlay.html:268-302`), `.minimap-timer` (`:303-305`), Modal `.modal-backdrop` (`ui/style.css:4058-4072`). **Keine CSS-Vererbung in DLL**: native Farben/36-px-Badgehöhe/Typografie sind C++-Konstanten (`native-overlay/src/game_hook.cpp:160-184`). Designparität braucht expliziten nativen Layout-/Tokenvertrag, nicht nur ein weiteres Snapshotfeld.

## 3. Tests, Manifeste, Preview und Build-/Beleglandschaft

### 3.1 Unabhängige Suchbestätigung

Der erste unabhängige `flash-scout` (`IstFullscreen.FullscreenSearch`) durchsuchte Settings-/Tests-/Mock-/Artefaktbereiche, wurde aber ohne Abschlussbericht abgebrochen; seine erhaltenen Suchspuren allein werden nicht als Abschlussvotum gewertet (`history://IstFullscreen.FullscreenSearch`). Ein zweiter eng begrenzter Suchlauf (`IstFullscreen.ConfirmFullscreen`) **schloss erfolgreich ab** und bestätigte unabhängig: WireSnapshot besitzt nur Augment-/Minimap-Featurefelder und `start` betreibt ausschließlich den Pipe-Server (`src-tauri/src/native_overlay_bridge.rs:459-470,545-626`); `draw_frame` zeichnet nur Badges/Marker (`native-overlay/src/game_hook.cpp:165-185`); League-Fehler und fehlender Hook-/Ausgabebeweis sind dokumentiert (`native-overlay/README.md:76-106`); `OverlayPos` hat keinen eigenen Native-Attach-Schalter (`src-tauri/src/settings.rs:13-33`). Sein Glob fand `native-overlay/build/CompanionNativeInjector.exe` und `CompanionNativeOverlay.dll` (`history://IstFullscreen.ConfirmFullscreen`). Dies ist statische Gegenprüfung, kein Build-/Laufnachweis. Tests und Mocks wurden zusätzlich direkt für diese Bestandsaufnahme gelesen.

### 3.2 Vorhandene Tests (Quellbestand, hier nicht ausgeführt)

| Schicht | Pfade / tatsächlich geprüfter Vertrag |
|---|---|
| Rust-Fenstermanager | `src-tauri/src/win_overlay.rs:484-602`: Monitorabdeckung/Toleranz, Fensterklasse, Z-Order/fehlende Fenster, OnceLatch/Reset, beide indiziellen Konfliktsignale und negative Fälle. `overlay_window.rs:161-186`: Master/Ingame/Foreground/Preview-Entscheidungsgründe. Keine DXGI-Sichtbarkeitsmessung. |
| Rust-Bridge | `native_overlay_bridge.rs:630-937`: unveränderter typisierter Snapshot und Originalalter, LF/UTF8-Framecap, Evidenz-/OffOn-Grenzen, alte/ungültige Marker, unknown fields/enums/Zukunft, enge ACL/Epoch/Statusrevision, PID-Match und Idle für fremde Peers, atomarer Control-/Selection-Snapshot, verspätete Live-Antwort, begrenzter blockierter Reader, eigene exklusive outbound Pipe und Reconnect. |
| Rust-Config | `game_config.rs:647-720`: temporärer Schreibpfad nach 2, einmaliges Backup, bereits 2 ohne Änderung/Backup, fehlender Wert bis ausdrücklicher Konvertierung unbekannt; Cachetests `:723-761`. Kein Test benötigt echte game.cfg. |
| Node-Config | `ui/tests/game-config.test.mjs:1-34`: Mode 0/1/2 korrekt beschriften, unbekannt statt Fullscreen raten, Fehler bei fehlendem Mode. |
| Node-Controller | `ui/tests/minimap-timers.test.mjs:22-118`: aktuelle Session, manuelle Relics/Camps, Evidenz-TTL, Master/Hold/Visibility, Calibration/HUD/Side, ungültige/future Events, objektivspezifische Evidenz. Ergänzend bestehende Augment-/Overlay-/Jungle-/Loadscreen-Dateien `ui/tests/augment-selection.test.mjs`, `augment-badge-layout.test.mjs`, `overlay-control.test.mjs`, `jungle-tracker.test.mjs`, `loadscreen.test.mjs`; ihre Dateiexistenz allein ist kein Native-Testnachweis. |
| Playwright | `tests/preview/overlay-control.spec.js:9-113`: Master synchronisiert Browseroberflächen, Module bleiben gespeichert, Reload, verspätete Antworten/OffOn, Fehlerpersistenz, Live-Loadscreen unabhängig. `tests/preview/minimap-timers.spec.js:3-84`: Timer-Move, manueller Relic/Hold/Master/Session, Calibration/Inhibitor. Das sind Browsertests, keine DXGI-/Pipe-/League-Tests. |
| Runtimevertrag | `tests/preview/runtime-contract.spec.js:9-23,44-63`: jeder UI-invoke braucht Mock, jedes listen-Event Fixture oder erklärtes native-only; overlay-hint ausdrücklich native-only. Neue Native-Status-UI muss dort klassifiziert/gespeist werden. |
| C++ Modell | `native-overlay/tests/model_tests.cpp:14-152`: valide Badges/Marker, Transport-/Evidenzablauf, unabhängige Updates, Master/Generation, Reconnect/Epoch, Out-of-order, Geometrie, Quellenprüfung/Ratingfallback, null-Minimap, Unicode/JSONgrenzen. Fixture `native-overlay/tests/fixtures/valid-snapshot.json:1-117`. |
| C++ GPU/Identität | `native-overlay/tests/native_tests.cpp:17-147`: reentrant/konkurrierender Draw/Resize, ResourceTicket-ABA, explizite Ziele/Hashes, eigene EXE-Identität, echte eigene D3D-MRT/Predication/GS-Instanzreferenzen, SRV-/UAV-Skip. |
| C++ Fehler/Display | `native-overlay/tests/font_failure_tests.cpp:46-71`: Fontuploadfehler, Mapfehler und Erholung auf eigenem D3D-Device; `harness_display_tests.cpp:13-46`: sechs Displayrestore-Parameterfälle, keine blinde Displaymutation. |

**Keine bestehende Browserprobe belegt „alle nativen Overlays“**: Testschnittstelle und Artefakte modellieren nur badges/markers (`native-overlay/tests/model_tests.cpp:21-26`, `native-overlay/src/model.h:111-113`).

### 3.3 Interaktionsmanifest und Mocks

- `tests/preview/interaction-manifest.js:2-6`: overlay-master, minimap-mode, status-actions einschließlich `#overlay-hint-badge`; `:29-33`: overlay-settings, jungle-settings, loadscreen-settings/calibration, general-settings einschließlich Config-Buttons; `:40`: `#close-fullscreen-warning`. Neues Native-Control darf nicht durch kleinere counts oder reduzierte Selektoren „passen“.
- Preview `tools/preview/mock-bootstrap.js:324-327` beantwortet `publish_native_overlay_minimap` ohne echte Pipe. Config: check false, mode 2, set Borderless false, restore null (`:450-453`). Standalone ebenso publizieren no-op (`tools/standalone/backend.js:368`), mode 2 (`:433`). Diese Antworten simulieren keinen nativen Rendering-Erfolg. `get_native_overlay_status` wird noch nicht aktiv von UI aufgerufen (`ui/tauri-types.d.ts:518`, tatsächliche Preflight `ui/main.js:6807-6856`).
- Preview-Fixtures sind außerhalb Release-UI: `tests/preview/boundaries.spec.js:9-17,29-58` erzwingt diese Trennung. `tools/preview/fixtures.js:481-516` enthält Jungle-Snapshotbeispiele, **keinen automatisch durchgereichten nativen Jungle-Vertrag**. Neue Native-Fälle in fixtures/mock-bootstrap/standalone same-shape halten; echte Pipe-/DXGI-Prüfung zusätzlich im Harness, nicht im Browser vortäuschen.

### 3.4 Build-/Artefaktlandschaft

**Buildquelle:** `native-overlay/build.ps1:1-24` lädt gepinnte Dependencies, prüft SHA-256, richtet VS2022-BuildTools x64 ein und erzeugt eigenen ImGui-DX11-Backendpatch. C++20, `/MT /O2 /W4 /WX /utf-8` (`:25`). Dependencies MinHook 1.3.4, ImGui 1.91.9b, nlohmann/json 3.12.0 samt Hashes/Lizenzen (`native-overlay/dependencies.json:1-26`, `build.ps1:45-48`).

- `build.ps1:37-43`: Referenz-DLL/Harness/Injector außer bei `-NativeOnly`; Produkt-DLL und Injector immer. Output: `CompanionOverlay.dll`, `CompanionOverlayHarness.exe`, `CompanionOverlayInjector.exe`, `CompanionNativeOverlay.dll`, `CompanionNativeInjector.exe`.
- `build.ps1:49-64`: ohne `-SkipTests` baut/läuft `NativeOverlayTests`, `NativeGraphicsTests`, `NativeFontFailureTests`, `HarnessDisplayTests`; es ist **nicht nur ein Build**. `-NativeOnly` ist kein Testskip und erzeugt keine fehlende Referenz-Harness-EXE; abschließende Hashauflistung nennt dennoch alle fünf Dateien (`:67`).
- `native-overlay/tools/build-harness.ps1:1-24`: verlangt vorhandenes json.hpp und Produkt-DLL, baut nur Harness+Displaytests und verlangt unveränderten Produkt-DLL-Hash.
- `package.json:10-21`: `live:build` und `verify` enthalten keinen nativen C++-Build; Tauri-Bundle definiert keine Native-Siblingresources (`src-tauri/tauri.conf.json:59-73`). **[INFERENCE]** Aktuelle Native-Artefakte sind gesonderter lokaler Build-/Diagnosepfad, kein automatisch durch `live:build` verteiltes Feature.

**Vorhandene lokale Artefakte wurden gelesen, nicht neu gehasht/ausgeführt:** `native-overlay/build/` enthält die fünf Binaries, vier Test-EXEs, generierten Backendcode, gültigen Snapshot und Proof-Unterordner. `native-overlay/.gitignore:1-2` ignoriert `.deps/` und `build/`; Quellencheckout allein garantiert diese lokalen Belege nicht.

| Historischer Beleg | Beobachtete Dateiwerte / Aussagegrenze |
|---|---|
| `native-overlay/build/proof-native-final-hidden-pid27592/build-and-test.json:1-12` | testHarness true, bootstrapWinError 0, injectorExitCode 0; gespeicherte Zähler model 47/native 13/fontAndMapFaultAndRecovery 4. Hashliste bindet damalige Quellen/Binaries (`:13-71`). Nicht heute ausgeführt und keine League-Ausgabe. |
| `native-overlay/build/proof-native-product-fullscreen-pid64220/native-frame-generation-1.json:1` | PID64220, testHarness true, nativeAdapter true, swapchainFullscreen true, badges 3, marker 1, 1440×576, Generation1. |
| `.../native-frame-generation-2.json:1` | Gleicher eigener Prozess, Generation2, 2560×1440, badges 3/marker 1, nativeDrawFrames14298. |
| `.../harness-state.json:1` | deviceRecreated true, statePreserved true, stateChecks234651, fixtureConnections2, everFullscreen true. `nativeStopTest:false`: Stopwerte21 hier **kein fehlgeschlagener Stoptest**, sondern in diesem Lauf kein Stoptest. |
| `.../manifest.json:1-60` | Separat gespeicherte Hashbindungen u.a. Produkt-DLL `2DF56AB5…`, Injector `C2FAAA4C…`, Bilder/JSON; Desktop-PNG `native-product-fullscreen-recreated.png` existiert (Metadaten 2560×1440). Dessen Bildinhalt wurde in dieser Analyse nicht visuell bewertet; README berichtet sichtbaren eigenen Harnessnachweis (`native-overlay/README.md:26`). |
| `native-overlay/build/proof-native-display-restore-pid54568/harness-state.json:1` | Display vorher/nachher2560×1440@60, attempted true, API0, restored true, stateChecks157279, Harness true. `manifest.json:1-45` unterscheidet Produkt-DLL-Hash2DF56… von **Harness-EXE** CD213…; nicht zwei Produkt-DLL-Stände verwechseln. |
| `native-overlay/build/proof-native-stop.json:1` | Eigener PID56552, nativeStopTest true, beide Stoprückgaben0; everFullscreen false, keine Renderframes. Belegt Stoptest, nicht Fullscreen. |
| `native-overlay/README.md:76-106` | Nur dokumentierter League-Versuch10.10.2026: Modulauflösung WinError5, genaue Teilphase unbestimmt. Kein Beweis für geladen/ungeladen, kein Hook-/Bildnachweis; kein erweiterter zweiter Versuch. Kein Neubewerten als Erfolg wegen erfolgreichem OpenProcess. |

### 3.5 Gezielte spätere Checks (hier ausdrücklich NICHT ausgeführt)

- Rust-Implementer: aus `src-tauri/` gezielt `cargo test native_overlay_bridge`, `cargo test win_overlay`, `cargo test game_config`, anschließend Orchestrator-Gate mit cargo check/test/clippy/fmt gemäß Repo. Nicht erneut alte AccessDenied-Beobachtung provozieren.
- Frontend-Implementer: `node --test ui/tests/game-config.test.mjs ui/tests/minimap-timers.test.mjs ui/tests/overlay-control.test.mjs`; Live-Suite `npx playwright test tests/preview/overlay-control.spec.js tests/preview/minimap-timers.spec.js tests/preview/runtime-contract.spec.js`; umfassend `npm run verify` durch Integrationsowner (`package.json:13-21`).
- Native-Implementer: `pwsh -File native-overlay/build.ps1` baut und führt genannte **eigene** Tests aus (`build.ps1:49-64`); sichtbarer eigener Vollbild-Harness erst mit Display-/Fokus-Sicherheitsfenster und dokumentiertem Restore, Syntax `native-overlay/README.md:38-57`. Kein League-/Vanguard-Smoke im automatischen Gate, keine Rechteerweiterung, kein Start/Foreground-Stehlen bei laufendem Spiel. Neuer Leagueversuch nur nach expliziter Orchestratorfreigabe innerhalb D-65, nie als Nebenwirkung eines Buildchecks.

## 4. Gemeinsam genutzte Dateien / Konfliktliste

Integrationsberührungen für spätere Umsetzung, nicht bereits geänderte Dateien. Außerhalb der Ticket-Ownership bleibt Code tabu.

| Gemeinsame Datei | Exakter betroffener Bereich / Integrationsgrund |
|---|---|
| `ui/overlay.js` | `render`295-389, Timer394-550, Skills554-627, Itemdiff631-669, `renderAllPanels`673-679, Livehandler681-710, Augment775-870, Minimap902-920, Jungle925-962. Datenadapter brauchen dieselben Werte und Modul-/Hold-/Position-Gates; keine separate zweite Berechnung des Goldwerts. |
| `ui/overlay.html` | CSS268-305 und Flächen329-341. Nur notwendig bei neuer Route-/Statusdarstellung oder Moduladapter-Bootstrap; nicht für jede C++-Primitive umbauen. |
| `ui/main.js` | Hint48-110; Master6335-6389; Augment-Opt-in6541-6558; Hold6633-6704; Preflight6807-6856; Config7411-7462. Native Status/Opt-in ausschließlich hier integrieren, nicht mit Overlay-Tab-Redesign konkurrierend editieren. |
| `ui/index.html` | Master/Preflight789-804, Config1109-1122, Modal1197-1216; zusätzliche Controls mit Overlay-Tab-Ticket abstimmen. |
| `ui/i18n.js` | Fullscreen316-318,329-351,583,1118-1119,1223-1225; neue Native-Keys zusammen en/de/es/ko integrieren. |
| `src-tauri/src/main.rs` | Master96-146, Config273-305, Managed-State428-429, Handler432-448, Start563-576. Neuer Lifecycle darf Bridge-Serverstart nicht mit erfolgreichem Attach verwechseln. |
| `src-tauri/src/live_client.rs` | Kontext/Evidenz175-229 und Invalidierung238-254. Fehlende Paneldaten nicht unter neuen Quellen erfinden; Loading nicht in Live-Game-Kontext pressen. |
| `src-tauri/src/state.rs` | OverlayControl33-46, Master158-160, Hint221, Gates276-322. Ein Mutex pro Statebereich, keine Globalschattenquelle. |
| `src-tauri/src/settings.rs` | OverlayPos12-45. Nur falls eigener bestätigter Native-Opt-in beschlossen; bestehende Modulpräferenzen erhalten. |
| `tests/preview/interaction-manifest.js` | Einträge2-6,29-40, neue Controls explizit klassifizieren. |
| `tools/preview/fixtures.js` | Neue Status-/Snapshotfälle neben bestehenden Jungle-Beispielen481-516; Browserfixture bleibt außerhalb Release. |
| `tools/preview/mock-bootstrap.js` | Commanddispatch324-327/450-453; Native Status-/Fehlerantworten und Events explizit ergänzen. |
| `tools/standalone/backend.js` | Commanddispatch368/433ff; same-shape zu Preview, keine echten Injectoraufrufe. |
| `ui/tauri-types.d.ts` | NativeStatus/Evidence/Frame83-107, Commands518-519, Event615; bidirektionale Vertragsdoku synchron halten. |

**Auslagerbar:** Eigene typisierte Native-Panel-/Loading-Adapter und nativer Renderer können in dedizierten neuen Blattmodulen liegen; **[INFERENCE/Vorschlag]** nur ein Integrationsowner verdrahtet obige gemeinsame Dateien. Heutiger Minimapadapter ist eng in overlay.js eingebaut (`:902-920`); bestehende Modul-Ladekette muss einen zusätzlichen Adapter explizit laden, keine ES-Module-Parallelkonvention (`CLAUDE.md:141-146`). Native-exklusive Ownership: `native_overlay_bridge.rs`, `native-overlay/src/{model.h,game_hook.cpp,native_receiver.h}`, zugehörige C++-/Rusttests und fixtures; Loadscreen-Datenaufbereitung mit dessen eigener Lane abstimmen (`loadscreen_manager.rs:125-146`).

## 5. Erweiterungslücken und Clean Cutover

### 5.1 Was für alle Overlays tatsächlich fehlt

Aus vollständigem Wire-/Frame-Vertrag folgt: zusätzliche Felder allein reichen nicht (`native_overlay_bridge.rs:459-470`, `native-overlay/src/model.h:111-113`). Folgende Schritte sind **abgeleitete Umsetzungsvoraussetzungen**, kein behaupteter Ist-Code:

1. **Begrenztes versioniertes Panelschema** für Gold/Itemprogress, Itemwertdiff, Skills und Timerachse: geprüfte Viewmodelwerte, IDs, Rechtecke, Text-/Zeilen-/Bildlimits, Frische, Kontext und Master-/Modul-/Holdrevision. Bestehende Datenberechnung wiederverwenden; keine freie HTML-/JS-/Draw-Befehlsfläche. Aktuell gibt es nur badges/markers.
2. **Jungle-Snapshotadapter** mit Status, Kalibrier-/Clientgeometrie, Heatmap-/Last-seen-/Respawn-Viewmodel und TTL. Manuelle `kind:jungle`-Marker sind nicht der Tracker. Speech bleibt genau einmal im heutigen UI-Konsumenten, keine doppelte native Sprachausgabe (`ui/overlay.js:925-962`).
3. **Separater Loading-Vertrag** mit generation/revision/active, Teilnehmerdaten, Kalibrierung/Clientgeometrie und Ende-/Opt-out-Gates. Aktuelles Ingame-Evidenzgate würde den Loadscreen vor Spielstart ausschließen (`native_overlay_bridge.rs:306-319`, `loadscreen_manager.rs:125-146`). Alte Live-Evidenz nicht verlängern.
4. **Rendererprimitiven in der DLL**: beschränkte Text-/Panel-/Tabellen-/Fortschritts-/Icon-/Linien-/Heatmapausgabe und Layout/Clipping, zusätzliche Bilder-/Texture-Caches außerhalb Present, lokalisierte Texte/Schriften. Heute zeichnet `draw_frame` nur Badge-Rechteck/-Text und Markerhintergrund/-Text (`game_hook.cpp:165-185`); keine Item-/Championbilder, keine Zeitachse, kein Loadscreen.
5. **Ausgabezustand statt Pipe-Heuristik**: heutiger Status ist einseitiger Transportstatus, kein Hook-/DXGI-/Frame-ACK (`native_overlay_bridge.rs:32-52,459-470`). Falls Desktoproute anhand nativer Bereitschaft abgeschaltet werden soll, braucht sie ein bestätigtes, zeitlich begrenztes Render-/Target-/Modussignal; sonst bleiben bei connected-aber-nicht-gerendert alle Overlays unsichtbar. Protokoll-/Rückkanaldesign ist eine offene Orchestratorentscheidung, nicht vorhandener Vertrag.
6. **Autorisierter Lifecycle/Distribution** fehlen als Produktbedienung: eigener Rendereropt-in, geprüfte Zielbindung pro Partie/Update, Start-/Stop-/Fehlerstatus, Artefaktverteilung. Tauri startet derzeit nur Pipe, Injector ist separates Diagnoseprogramm (`main.rs:563-565`, `native_injector.cpp:105-145`). AccessDenied bleibt endgültiger Fehler ohne Ausweichpfad.

### 5.2 Erhalten / entfernen

- Erhalten: Desktoprenderer für Windowed/Borderless, Win32-Fokus-/Topmost-/AltTab-Härtung, explizite Move/Preview-Interaktion; Native-only heißt nicht Desktoppfad global löschen (`overlay_window.rs:68-79`, `win_overlay.rs:138-194`).
- Erhalten: Master und gespeicherte Modulwahl, Live-/Augment-Originalfristen, PID-/Datei-/HWND-Bindung, Quellenvalidierung, fail-closed Clear bei Disconnect/Off/Session-/Geometriewechsel, eigener Harness (`main.rs:96-146`, `native_overlay_bridge.rs:222-283,531-607`, `model.h:117-275`).
- Beim tatsächlich beschlossenen Cutover entfernen: nur überflüssigen alten Producer-/Status-/Renderzweig nach Migration sämtlicher Konsumenten. Kein gleichzeitig unabhängiger Legacy-Panelsnapshot neben neuem Vertrag. Referenz-Harness nicht als angeblich überflüssigen League-Code löschen: er bleibt isolierter Prüfpfad (`hook.cpp:242-269`).
- Borderless-Opt-in nicht automatisch ausführen und nicht still durch Injection ersetzen. Native Verfügbarkeit ist nicht belegt; Hinweis bleibt „möglicher Konflikt“, nicht „exklusiv nachgewiesen“ (`docs/DECISIONS.md:488-510`).

## 6. Risiken, Regressionen und offene Fragen

### 6.1 Konkrete Risiken

- **Blockierende Produktgrenze:** Historisch WinError5, kein League-Renderbeweis. Mehr Overlayprimitiven lösen diese Zugriffsgrenze nicht. D-65 erlaubt keinen Treiber-/Privileg-/Stealth-/Anti-Cheat-Ausweichpfad (`native-overlay/README.md:89-106`, `docs/DECISIONS.md:499-510`).
- **Unsichtbarer Producer:** Minimap hängt an WebView-`document.hidden`. `createView.render` gibt dann leere Marker aus, Native-TTL läuft ab (`ui/minimap-timers.js:154-158,313-327`, `ui/overlay.js:909-919`). **[INFERENCE]** Vor Desktopfenster-Hide zugunsten Native muss Producer von Dokument-Sichtbarkeit entkoppelt werden, ohne gewünschtes Hold-/Opt-out-/AltTab-Gating zu verlieren. Ein heute gelesener Codepfad beweist nicht, wie WebView sich unter echtem League-FSE verhält; dafür fehlt Laufbeleg.
- **Transport ≠ Ausgabe:** Verbindung und gleiche PID beweisen weder erfolgreichen Hook noch unterstütztes Device/Fullscreen/Zeichnung. Status als Ready zu verwenden wäre falsch (`native_overlay_bridge.rs:32-52,180-207`, `game_hook.cpp:194-225`).
- **Lock-/State-Regeln:** Keine Locks über await oder Emits; `OverlayControl`-Guard schützt kohärenten Snapshot und OffOn-Invalidierung. Neue Loader-/Panelstates getrennt halten; Originalbeobachtungszeiten nie mit Versandzeit erneuern (`native_overlay_bridge.rs:239-253,527-530,582-607`, `main.rs:117-136`, `CLAUDE.md:104-120`).
- **Presentkosten:** Aktueller Model::frame baut Vektoren/Textwerte und C++ draw_frame benutzt ImGui; größere Panels verschärfen Arbeit im Hook (`model.h:161-193`, `game_hook.cpp:165-185`). Kein Decoding/HTTP/JSON/Dateizugriff/Fontupload im Present hinzufügen; neue immutable Renderdaten/Caches vorher vorbereiten (`native_receiver.h:9-18`, `game_hook.cpp:65-135`).
- **Design-/Localeabweichung:** Native Scope deutsch/fest, keine Quellenlabel-/Championname-/Compactparität; Mapmarker ohne CSSstyle. Native Text/Glyph-/Tokenvertrag explizit festlegen, statt heutige CSS-Parität zu behaupten (`model.h:181-185`, `ui/overlay.js:775-811`).
- **Geometrie/Device:** Capture-Pixel, physische Desktopkoordinaten, CSS-Pixel und Backbuffer strikt unterscheiden. Negative Monitorursprünge, DPI, Resize und Device-/Swapchain-Recreate müssen neue Primitive ebenso verwerfen/neu projizieren (`model.h:161-193`, `game_hook.cpp:185-192,237-267`, `resource_binding.h:9-25`).
- **Tests, die mitgezogen werden müssen:** Rust/C++ Fixture und Parser müssen denselben Protokollstand akzeptieren; Schemawechsel ohne Migration beider Seiten verliert Frames. Neue UI-invokes/listen brechen Runtimevertrag ohne Mocks/Eventklassifikation; neue Controls ohne Manifest brechen Interactioncontract (`runtime-contract.spec.js:44-63`, `interaction-manifest.js:2-40`). Keine Testverengung auf nur bereits funktionierende Badges.

### 6.2 Offene Fragen an den Orchestrator

1. Ist „alle Overlays“ verbindlich inklusive Itemdiff, Skills, Jungle-Heatmap und **Loading vor Live-API**, oder nur die im Auftrag aufgezählten Ingame-Flächen? Matrix führt alle vorhandenen Oberflächen auf, keine stillschweigende Verkleinerung.
2. Welche nach D-65 zulässige reale Integrationsvoraussetzung kann nach dem dokumentierten AccessDenied überhaupt erreicht werden? Ohne neue autorisierte/unblockierte Voraussetzung keine League-Fullscreen-Abnahme versprechen.
3. Welcher **explizite Native-Opt-in-/Targetfreigabe-/Status-/Verteilungsablauf** soll Produkt werden? Aktuell nur CLI-Diagnose und immer startender Pipe-Server; keine UIentscheidung aus Pipeconnection ableiten.
4. Welche Rendererstatus-Rückmeldung/Capabilities sind erforderlich, bevor eine einzelne Desktopfläche verborgen werden darf? Heutiger ausgehender Snapshotkanal liefert kein ACK.
5. Muss die native Augmentdarstellung die Desktoptexte/Quelle/Compactvariante pixelnah übernehmen? Diese unterscheiden sich heute; alle vier UI-Sprachen und Korea-Glyphs separat berücksichtigen.
6. Native-Protokollversionserweiterung versus versionierte Featurefelder: Endvertrag nach Synthese festlegen, gemeinsame Fixtures/Parser nicht unabhängig pro Feature entwerfen.

## 7. Ticketentwurf-Skizze für die Synthese

Keine Implementierungstickets finalisiert: Vorgabe des Ist-Templates ist eine grobe Skizze; exakte Feldnamen/IDs werden erst nach Orchestratorentscheidung bindend. **Fünf Arbeitspakete**, klare Ownership und beobachtbare Abnahme:

### FS-1 — Vertragsdesign/Parser und begrenzte Render-Viewmodels

- Ownership: `src-tauri/src/native_overlay_bridge.rs`, dedizierte neue Native-Vertragsmodule nach Orchestratorbenennung, `native-overlay/src/model.h`, `native-overlay/tests/model_tests.cpp`, `native-overlay/tests/fixtures/valid-snapshot.json`, `ui/tauri-types.d.ts`. Gemeinsame main/live/UI-Dateien nicht durch diesen Worker editieren.
- Ändern: WireSnapshot459-470, Snapshotserialization480-510, Publish/Evidenz222-283 und348-370; C++ Frame111-113/accept117-159/frame161-193. Bestehende Augment-/Minimapverträge und Sicherheitslimits erhalten.
- Datenvertrag: zusätzliche begrenzte Features Gold/Items/Skills/Timer und Jungle plus **separate Loading-Evidenz**, Versions-/Capabilitiesentscheidung aus Frage6; keine beliebigen HTML-, Bildpfad- oder Befehlskanäle. Typen beidseitig mit identischen optional/null/clear-Semantiken und harten Höchstzahlen spezifizieren.
- Akzeptanz: (1) jede Matrixzeile besitzt expliziten Vertrag oder bestätigten Ausschluss; (2) Rust/C++ gemeinsame Fixture gleich verstanden; (3) Off/alte Session/TTL/ungültige Geometrie/zu große Frames fail-closed; (4) kein erneuerter Quellenzeitpunkt. Checks: gezielte Rust-Bridge-/C++-Modeltests aus §3.5. Nicht-Ziel: Injector-/Policyänderung.

### FS-2 — Native Rendererprimitiven für sämtliche beschlossenen Flächen

- Ownership: `native-overlay/src/game_hook.cpp`, `native-overlay/src/model.h` nur nach FS-1-Vertragsübergabe, neue Render-/Texture-Blattmodule nach festgelegtem Namen, `native-overlay/tests/native_tests.cpp`, `font_failure_tests.cpp`; GPUgate-/Resource-/Graphicsdateien nur falls nachweislich notwendig und explizit übernommen.
- Ändern: draw_frame165-185, Prepared/Worker30-135, native_present194-255. Producer/Parser nicht unabhängig redefinieren.
- Akzeptanz: (1) Gold-/Item-/Skills-/Timer-/Jungle-/Loading-Flächen aus freigegebener Fixture sichtbar; (2) Lokalisierung und Schrift-/Iconcaches ohne IO im Present; (3) Pipeline/MRT/Predication/COM/Resize unverändert; (4) jeder unsupported Pfad skippt ohne Hostmutation; (5) ursprüngliche Badges/Marker regressionsfrei. Checks: eigener C++ Build/tests/Harness, nie League. Nicht-Ziel: Datenquellen/Sprachausgabe neu erfinden.

### FS-3 — Gemeinsame Producer- und Lebenszyklusintegration (ein Owner)

- Ownership: `ui/overlay.js`, `ui/overlay.html`/Bootstrap nur falls erforderlich, `src-tauri/src/main.rs`, `live_client.rs`, `state.rs`, mit Loadscreenowner vereinbarter Adapter in `loadscreen_manager.rs`, `ui/tauri-types.d.ts`. FS-1-Typen nur importieren, nicht divergierend kopieren.
- Ändern: Bereiche §4, insbesondere renderAllPanels673-679/Minimap902-920/Jungle925-962, Liveevidenz175-229, Master96-146. Read-only Quellgrenzen erhalten.
- Akzeptanz: (1) gleiche Viewmodelwerte extern/nativ, keine doppelte Berechnung; (2) Master/Hold/Modul/Session/Geometry/TTL stimmen beidseitig; (3) Datenproduktion funktioniert unabhängig von zu verbergender Desktopfläche; (4) Loading läuft ohne Live-API und endet bei Spielstart/Abbruch; (5) Speech genau einmal. Tests: bestehende Node/Playwright/Rust plus neue gezielte Producer-/Routefälle, Mocks durch FS-4.

### FS-4 — Ehrlicher Status, Settings, Mocks, Manifeste und Distribution

- Ownership: `ui/main.js`, `ui/index.html`, `ui/i18n.js`, `ui/style.css` nur betroffene Status-/Modalregeln, `settings.rs`, `main.rs` ausschließlich durch gemeinsamen Integrationsowner, `tests/preview/interaction-manifest.js`, `tools/preview/{fixtures.js,mock-bootstrap.js}`, `tools/standalone/backend.js`, gezielte UI-/Previewtests; neue Produktdistributionsdateien erst nach Lifecycleentscheidung benennen.
- Akzeptanz: (1) pipeconnected/PIDmatch/hookready/rendering/error unterscheidbar, kein fiktives Ready; (2) en/de/es/ko vollständig; (3) gespeicherte Modulpräferenzen bleiben; (4) Status-/Fehler-/Versionsfälle same-shape in Mocks; (5) alle Controls im Manifest; (6) kein automatischer Attach/game.cfg-Write. Checks: gezielte Config-/Overlay-/Runtime-/Interactiontests, final npm run verify durch Integrationsowner. Nicht-Ziel: Overlay-Tab-Neudesign vorwegnehmen.

### FS-5 — Eigener Harness-Abnahmebeleg und getrennte League-Voraussetzung

- Ownership: `native-overlay/src/harness.cpp`, `tests`/Fixture nur autorisierte Harnessfälle, `native-overlay/README.md`, dauerhafte Release-/Event-/Commanddoku und Changelog nach tatsächlicher Implementierung; lokale Proofausgabe in ignoriertem build/. Kein fremder Prozess als Testziel.
- Akzeptanz: (1) Build/Testprotokoll + Binärhashbindung; (2) echter eigener Fullscreen-Frame/gleichzeitige sichtbare Ausgabe mit allen freigegebenen Flächen; (3) Resize/Recreate, AltTab, Master, stale/Disconnect, Stop und Displayrestore getrennt beweisen; (4) Browser/Harness/League-Belege sauber getrennt; (5) ohne neue zulässige Integrationsvoraussetzung Status ausdrücklich „League blockiert/nicht abgenommen“. League-Abnahme ist **kein automatisch ausführbarer Implementercheck**.

## Ergebnis / Evidenzgrenze

Geschriebene Datei: `docs/research/overlays/2026-10-16/ist-fullscreen.md`. Finale Tickets: **0**, Skizzen: **5**. Bridge-Datenvertrag, Abdeckungsmatrix, vorhandene native Artefakte und Testlandschaft sind kartiert. Es wurde kein Build/Test/Smoke ausgeführt und kein alter Leaguefehler erneut provoziert. Die vorliegende Fremd-App-RE bleibt separate Spec; ihr Entscheidungs-/Abnahmeabgleich steht in §1.1. Der zweite unabhängige Suchlauf hat die eng begrenzten Kernbefunde abgeschlossen bestätigt (§3.1). Offene Orchestratorentscheidungen stehen in §6.2.




