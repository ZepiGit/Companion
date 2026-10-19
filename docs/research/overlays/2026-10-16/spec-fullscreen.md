# Feature 9 — `fullscreen`: Ausgabe über exklusivem Vollbild

Stand: 2026-10-16. **Statische RE-Spec; kein League-Funktionsnachweis und keine Freigabe zum Umgehen von Zugriffsschutz.**

## 1. Zusammenfassung und Empfehlung

**Empfehlung:** Blitz als Architekturvorbild für Daten-/Darstellungstrennung, nicht als kopierbaren Anti-Cheat-Zugang verwenden. Blitz 3.0.9 startet einen eigenen Injector und rendert im Spielprozess an DXGI Present. Es besitzt zwei unterschiedliche Darstellungswege: klassisches Electron-OSR (`blitz-overlay.dll`) und Beta-Flutter (`blitz_league.dll` + erst nach Native-ACK gestartetes `game-shim.exe`). Es ist **nicht** lediglich ein besonders starkes TOPMOST-Fenster. Quellen: [B1–B6], [N1–N6] unten.

Companion soll produktiv den D-64-Fensterpfad mit ehrlichem Fullscreen-Hinweis/Borderless-Opt-in behalten. Der eigene DX11-Harness ist unter D-65 legitim, aber sein Erfolg beweist weder League-Zugriff noch Darstellung aller Companion-Overlays. Nach dem dokumentierten WinError 5 keine alternativen Zugriffs-/Injektionsmethoden an League ausprobieren. Für einen nativen League-Produktpfad ist eine belastbare Abstimmung mit Riot/gegebenenfalls einem unterstützten Middleware-Anbieter erforderlich; gültige Authenticode-Signatur allein ist keine Riot-Zulassung. Quellen: `docs/DECISIONS.md:488-509`, `native-overlay/README.md:11-13,73-102`, §8/§12.

## 2. Quellen, Methode und Identität

Abkürzungen für nachprüfbare Quellen:

- `B/` = `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/`.
- `N/` = `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/native-reports/`.
- `O/` = `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/`.
- `ON/` = entsprechendes `2026-10-10/native-reports/`.
- Native VA sind bevorzugte PE-Image-Adressen, **keine Laufzeitadressen**. EXE-Basis `0x140000000`, DLL-Basis `0x180000000`; RVA = VA minus Basis. `paddr` bezeichnet einen tatsächlichen Datei-Offset aus rabin2, nicht einen geratenen VA-Offset.
- Alle JS-Zeilen sind frisch aus `B/readable/` (Blitz 3.0.9), nicht aus 3.0.7. Statische Binaries wurden ausschließlich aus `original/` gelesen, weder ausgeführt noch mit Windows `LoadLibrary` geladen. Radare2 6.2.4 wurde isoliert ohne Schreib-/Debugmodus benutzt; `aaa`, `axt`, `pdf/pd/pdc`. `pdc` ist untypisierte, heuristische Pseudocode-Ausgabe; COM-/API-Namen aus VTable-Slots sind als Interpretation gekennzeichnet.
- REA `open_binary` auf die League-DLL scheiterte nach 30 s mit Transport-Timeout; anschließendes `binary_session` meldete `open:false`. Deshalb keine erfundenen Ghidra-Dossiers/Evidence-IDs. Target-freier REA-PE-Parser funktionierte: `ev_6284594d2b32fdd9b4a23bc3036af906818ac6c3a06c28a35c5e1790e812d17c` bindet den Injector-Hash und dessen RT_MANIFEST (Typ24/Name1/Sprache1033), Datei-Offset336480, Länge381. Kein nativer Target blieb offen.

### Native Identitäten

Quelle jeweils `B/reports/native-inventory.json` und `N/<SHA>/metadata.json`, `strings.json`.

| Kürzel | Kopie unter `B/original/resources/binaries/` | SHA-256 |
|---|---|---|
| N1 | `safe_x64_injector.exe` | `086a1fe291a017887c84f0da1caf3da68556d851b629785e3b70fa2c81868a41` |
| N2 | `blitz_league.dll` | `beaddc7d2959571cb44dcdcda9b23a3e205db161b165329c61d13bfb16e5d5c3` |
| N3 | `blitz-overlay.dll` | `f20f03f72727433d2a8870beb55545c605d39989337f5e81c80ffe6603ae0ddd` |
| N4 | `game-shim.exe` | `fccd40ac88b3e48bfa2db314fea0663077d0ff0bfb5ce3a7835b31c865d31d8f` |
| N5 | `graphics-utils.dll` | `834ff073163fe7d38461974d87926aef0bf88366936305c6039605b619c77e6b` |
| N6 | `flutter-worker.dll` | `42056ae0aa1ab119c385fa47adbd33f6793fcee8ad6a0ec92c2dc9eff165632c` |
| N7 | `blitz_core.node` | `b44f89d7261f3b1a197d944196f4c0cbdad254a6e7c8ad241d52d8bd71b78c60` |
| N8 | `index.node` | `4678889a45040a2af9df9d37b5e01aedb195d44e1aecf5971fe6b797a2508c47` |
| N9 | `safe_x64_injector_ui.exe` | `c9f565bb5763b69c8a82d9713c4e080ab131f5ac9ff716a3118734a12927daef` |
| N10 | `shared-native.dll` | `2c38d2a1c6c276d41871b1d4b60ee84ef698f6c26ccfc2af3fe389f3c3edd273` |

### JS-Quellenschlüssel

- **B1:** `B/readable/src/native.js:19-48`; `src/native-utils.js:16-43`.
- **B2:** `B/readable/src/gameHandlers/lol/index.js:83-107,190-211,279-285,326-429`.
- **B3:** `B/readable/src/gameHandlers/gameManager.js:173-270,340-446,464-609,731-779`.
- **B4:** `B/readable/src/injection-manager.js:9-20,54-69,97-157,210-364,450-585`.
- **B5:** `B/readable/src/overlay/internal/overlay-manager.js:34-35,157-222,357-359,425-444,483-506,540-564,572-578`.
- **B6:** `B/readable/src/overlay/internal/overlay-ipc-comm.js:15-64,92-113`; `src/constants/index.js:95-97,184-187`.

## 3. Blitz: belegte Start- und Injektionskette

### Beobachtung: Orchestrierung

1. `getBlitzCore()` lädt `blitz_core.node`; `native.js` registriert dort `RegisterGameEvtCallbacks`. Native Fenster-/Start-/Exit-Ereignisse werden in JS-Events umgesetzt [B1]. `index.node` ist separat bei App-Start für `init(LOCALAPPDATA,userData)` eingebunden (`B/readable/src/blitz-entry.js:219-225`); dieser Aufruf ist **kein belegter Injector**.
2. Der LoL-Handler wählt x64-DLL nach Spielversion und Beta-Opt-in: vor16.17 alte Variante, sonst Beta `blitz_league.dll`, Standard `blitz-overlay.dll`. Er verlangt `dxgi.dll` und `ws2_32.dll`, Modus `all`, aber `requireForeground:false`. Beta liefert `flutter_external.game_id = league_of_legends` [B2; B4:17-20].
3. Nach `onStart` initialisiert der Manager IPC, Heartbeat und Consumer **vor** der Injection. Standarddelay ist1ms, danach League-Fensterbereitschaft: sichtbar und größer1×1 für2000ms, anschließend responsive für1000ms; Poll500ms. Es wird auf ein bereits bestehendes Spielfenster gewartet, nicht vor dessen Erzeugung injiziert [B3:173-270,340-346,541-609].
4. Aktiver DLL-Pfad: `injectSafe` startet `safe_x64_injector.exe` als Kindprozess. Bei erhöhtem Ziel gibt es eine UIAccess-Variante unter Program Files; nach Fehlschlag bei erhöhtem Ziel einmal `sudo_injectSafe` über normales UAC `Start-Process -Verb RunAs`. Das historische `injectNative`/`injectDllAsync` ist in JS auskommentiert [B3:464-530; B4:97-157,210-364].
5. Ein 15s-JS-Retry ist einmal per `setTimeout` geplant. Native-ACK ist ein Buffer mit **Länge1**; die Wertprüfung auf1 ist auskommentiert. Erst ACK setzt `injectedDll`, beendet Retry, startet beim Beta-LoL-Weg `game-shim.exe`, sendet Hook-Konfiguration und ruft `onInject` auf. Nur bei `hasElectronOverlay()` startet zusätzlich der OSR-Browser. `onInject` sendet dynamische Offsets1000, Settings1001 und weitere Daten; ACK beweist Handshake, nicht sichtbare Pixel [B3:349-446,601-609; B2:335-429].

### Beobachtung: native Injection, nicht aus Imports geraten

| Schritt | Exakter statischer Anker |
|---|---|
| Debugprivileg | N1 `main` ruft VA`0x14000c887` → `0x14000e490`; dort `OpenProcessToken`(0x28), `LookupPrivilegeValueA("SeDebugPrivilege")`, `AdjustTokenPrivileges` bei`0x14000e52b` mit Attribut2. Dies belegt einen Versuch, nicht dessen Laufzeiterfolg. |
| Hook-Eintritt finden | N1 Funktion`0x14000f860`: `LoadLibraryW` bei`0x14000f890`, `GetProcAddress("msg_hook_proc_ov")` bei`0x14000f8c8`; String VA`0x14003a030`, paddr`0x39430`. Die analysierende Sitzung selbst hat diese Aufrufe nicht ausgeführt. |
| Zielthreads | N1 Funktion`0x14000e570`: Toolhelp-Thread-Snapshot (Flag4), `Thread32First/Next`, PID-Filter, `EnumThreadWindows` und sichtbares Fenster. |
| Methode | N1 VA`0x14000e70a`: `SetWindowsHookExA` mit `ecx=3` (`WH_GETMESSAGE`), DLL-HMODULE, aufgelöstem Export und Zielthread. Das ist der **belegte aktive Windows-Hook-Injektionsweg**, nicht CreateRemoteThread/manual map/APC. |
| Nachricht/ACK | N1`0x14000fb10` postet0x511 (`PostThreadMessageA`); N2 Export`0x18006ce60` prüft MSG.message0x511, entfernt den mitgesandten Hook und ruft `CallNextHookEx`. N3 Export`0x180072dc0` identisch strukturiert. |
| DLL-Start | N2 PE-Eintritt VA`0x1800fc26c`/paddr`0xfb66c`; Attach-Worker`0x18006cd70` wird aus CRT-Start aufgerufen, prüft `GetModuleHandleA("League of Legends.exe")`, pinnt sich mit eigenem `LoadLibraryW`, signalisiert `blitz-inj-event`, startet gewöhnlichen lokalen `CreateThread` nach`0x180047620`. |
| Zugriffsrechte | N1`0x14000f97d–0x14000f982`: `OpenProcess(0x101000)` = QUERY_LIMITED_INFORMATION+SYNCHRONIZE für Warten/Exitprüfung. Separater Modul-Wartepfad`0x14000e800`, `OpenProcess(0x408)` bei`0x14000ec03`, `VirtualQueryEx` bei`0x14000ed04`, `NtQueryVirtualMemory` bei`0x14000ed62/0x14000eda9`: QUERY_INFORMATION+VM_OPERATION. **Nicht** pauschal „Blitz braucht keine Prozesshandles“. |
| Privilegmanifest | N1 Manifest paddr`0x52260`: `asInvoker`, `uiAccess=false`; N9 paddr`0x52368`: `asInvoker`, `uiAccess=true`. Quelle: jeweilige `strings.json`; N1 Ressourcenbindung zusätzlich REA-Evidence aus§2. |

N7 enthält `CreateRemoteThread`, `VirtualAllocEx`, `WriteProcessMemory`, `injectDllAsync` sowie Windows-Hook-Strings. **Imports beweisen Existenz im Modul, nicht Nutzung durch den aktiven LoL-JS-Pfad**; dessen direkter native-Injektionsaufruf ist ausdrücklich auskommentiert [B4:210-232; N7 metadata/strings VA`0x180096200`, `0x1800977a8`]. Kein belegter manual-map/APC-/Treiberpfad in der untersuchten Kette. Das ist eine begrenzte Negativaussage, keine vollständige Abwesenheitsgarantie für jedes Blitz-Modul.

### Zeitpunkt relativ zu Vanguard

**Beobachtung:** Blitz wartet auf existierendes, sichtbares/responsives Spiel und DXGI/Winsock; im untersuchten JS ist kein `vgc`-/`vgk`-/Vanguard-Zweig vorhanden [B2/B3; §8 Suchgrenze]. **[INFERENCE]:** Dies passt nicht zur Hypothese „Blitz injiziert vorsorglich vor Vanguard-Initialisierung“. Riot erklärt am22.08.2024, dass die LoL-Anti-Cheat-Sitzung bereits beim Desktopclientstart entsteht; der Treiber beginnt beim Systemstart. **Unbekannt:** exakte relative Treiber-/Featureaktivierung im nicht ausgeführten Lauf. Keine Timing-Race als Lösung ableiten [W2/W3 in§8].

## 4. Blitz: Render-, Frame- und Inputkette

### DXGI-Ziel und Hooktechnik — Beobachtung

N2 Funktion VA`0x18009a580`/paddr`0x99980` liest die Swapchain-VTable-Slots `+0x40`, `+0x68`, optional`+0xb0`. Die zugehörigen Namen sind `DXGISwapChainPresent` VA`0x18014f8e0`/paddr`0x14ece0`, `DXGISwapChainResizeBuffer` VA`0x18014f910`/paddr`0x14ed10` und `DXGISwapChainPresent1` VA`0x18014f948`. **[INFERENCE] nach COM-ABI:** Slots8/13/22 entsprechen Present/ResizeBuffers/Present1. Registrierte Ersatzfunktionen: `0x180098670`, `0x1800986e0`, `0x1800985f0`.

Es existieren **zwei** Mechanismen in dieser Funktion:

- Inline-Zweig: `ApiHook`-Objekte mit Originalziel und Ersatzfunktion; Aktivierung über`0x180090360`. Dort führt die standardmäßig mit1 initialisierte Byteflag-Adresse`0x1801b430b` zum Aufruf`0x1800f50b0`/`0x1800f50d0`; Fehlerstring `DetourAttach failed: %d` VA`0x18014dfa0`/paddr`0x14d3a0`. **[INFERENCE]:** Detours-artiger statisch eingebundener Inline-Hook; genaue Upstream-Version/Urheberschaft nicht bestimmt. Ein zweiter Inline-Backend-Zweig ruft`0x18001e544/0x18001e8a0` auf. Kein verifizierter `MH_Initialize`-/`MH_CreateHook`-/MinHook-Name in den fokussiert gesichteten Strings; deshalb nicht pauschal „Blitz benutzt MinHook“ behaupten.
- VTable-Zweig: bei deaktivierter Inline-Flag`0x1801b4308` wird ab`0x18009a9bb` die Tabellenpage mit `VirtualProtect` beschreibbar, Originalzeiger gesichert und bei`0x18009aa06/0x18009aa1c/0x18009aa3d` die drei Slots ersetzt; Schutz wird danach restauriert. Das ist direkt disassembliert, nicht nur aus einem String abgeleitet. Welche Konfigurationsänderung zur Laufzeit welchen Zweig wählt, wurde nicht beobachtet.

Present-Ersatz`0x180098670`/paddr`0x97a70`: Aufruf `before_present` (`0x180097ce0`) bei`0x180098687`, danach Original/Trampolin bei`0x1800986a8` oder`0x1800986b4`, danach `after_present` (`0x180097840`) bei`0x1800986bd`. Resize-Ersatz`0x1800986e0`/paddr`0x97ae0` referenziert explizit `swap_chain_resize_buffers` (String VA`0x18014f5a8`/paddr`0x14e9a8`). DX11-Grafikinitialisierung/-freigabe/-reset sind benannt bei VA`0x18014e850`, `0x18014e9c0`, `0x18014ea10`. Exakte vollständige DX11-Zustandserhaltung und jeder Recreate-Pfad wurden nicht rekonstruiert; keine Gleichsetzung mit dem getesteten Companion-Harness.

Standard-DLL N3: Hookregistrierung VA`0x1800a1230`/paddr`0xa0630`, liest dieselben Slots und registriert Present`0x1800aece0`/paddr`0xae0e0`; Present/Resize/Present1-Strings VA`0x180157590/0x1801575c0/0x1801575f8`, Inline-String VA`0x180157658`. DetourAttach-Fehlertext liegt VA`0x1801596ed` (rabin2 erkennt ein führendes Nicht-ASCII-Präfix). Damit ist auch der klassische Weg ein nativer Renderer, kein desktopseitiger TOPMOST-Trick.

### Klassischer Electron-Weg — Beobachtung

`BrowserWindow` ist `show:false`, transparent und `webPreferences.offscreen:true`, ohne Node-Integration, mit Context-Isolation/Sandbox; Framebudget30FPS [B5:157-222]. Bei `paint` entsteht `image.getBitmap()`, über `sendFrameBuffer` → `blitzCore.SendOSRFrameBuffer` wird der Pixelbuffer in die zuvor angeforderte Fixed-Size-Shared-Memory geschrieben; danach separate `update_framebuffer`-Nachricht mit Größe/Dirty-Rect [B5:357-359,425-444; B6:15-64,92-113]. **Nicht** mit der Flutter-Shared-GPU-Texture verwechseln: JS zeigt hier CPU-Bitmap/Shared Memory, keine zero-copy GPU-Texture.

Native Entsprechung N3: `update_framebuffer` VA`0x180154948`/paddr`0x153d48`, Xrefs`0x180082981` und`0x180087486`; `reset_osr_texture` Funktion`0x1800885c0`, threaded-Variante`0x180088700`; Fehlerstrings für dynamic/buffered texture bei VA`0x180154ce0/0x180154d50`. **[INFERENCE]:** der native Empfänger aktualisiert daraus die in-game gerenderte Textur. Vollständiges Pixelformat-/Stride-/Synchronisationsschema des C++-Buffers ist nicht als kompiliertes ABI rekonstruiert.

### Beta-Flutter-Weg — Beobachtung und begrenzte Inferenz

`hasElectronOverlay` liefert bei Beta-Opt-in false; stattdessen startet nach ACK der Flutter-Shim [B2:190-196; B3:392-405]. N4 importiert `FlutterOverlayEngine` und `FlutterWorkerTexture` aus N6 einschließlich `Init`, `OnResize`, `OnMouseEvent`, `OnKeyboardEvent`, `SetFrameRate`; keine Injektionsbehauptung aus dem Namen „shim“ [N4 metadata imports; B4:450-585].

N6 enthält D3D11/ANGLE-Shared-Texture-Compositor samt Meldungen: „direct shared-texture Flutter compositor initialized“ VA`0x1800b1268`/paddr`0xb0068`; „OpenSharedResource failed, falling back“ VA`0x1800b2010`/paddr`0xb0e10`; „ANGLE shared texture capture initialized“ VA`0x1800b2320`/paddr`0xb1120`. N4 besitzt `FrameRingProducer::Publish` VA`0x14007d570` (Namensstring VA`0x1400e9df8`/paddr`0xe89f8`). Sein Code rotiert durch **3 Slots**, fragt Slot-Mutex ab, führt COM-Texturkopie/Flush aus und veröffentlicht Handle/Slot-Metadaten; bei abandoned mutex wird der Ring neu angelegt. COM-Methodenbezeichnungen aus den Slots sind **[INFERENCE]**, Slotrotation und Funktionsaufrufe Beobachtung.

N2 empfängt Frames über `FlutterOverlayExState::on_frame_update_event` Funktion`0x1800a2a80`/paddr`0xa1e80`. Die beiden Zweige referenzieren „switching from shared memory to shared texture“ (VA`0x180150ab8`) und umgekehrt (VA`0x180150b28`); ein neues Shared-Memory-Handle leert den Texturecache (VA`0x180150b58`). N2 `SharedTexture2D::create_from_handle` Funktion`0x1800aa7f0`/paddr`0xa9bf0` ruft DX11-Device-COM-Slot`+0xe0` auf und prüft HRESULT; Fehlermeldung „device11->OpenSharedResource1 Failed“ VA`0x1801518f0`/paddr`0x150cf0`. **[INFERENCE] aus ABI+Meldung:** Öffnen des vom externen Worker veröffentlichten Shared-Texture-Handles und anschließendes SRV-Erzeugen. Frame-Ring-Consumer hat benannte Pfade `frame_ring_consumer.cpp`, `poll_mailbox`, Keyed-Mutex-Abbruchmeldungen VA`0x180151e90/0x180151f78/0x180151fb0` und Präfix `blitz-shared-frame-mailbox-` VA`0x180151df8`.

Der Shared-Memory-Fallback ist zusätzlich über identisches Präfix `blitz-flutter-sharemem-` in N2 (VA`0x180150860`/paddr`0x14fc60`) und N4 (VA`0x1400e9f18`/paddr`0xe8b18`) verbunden. N4 Funktion`0x14007da40` referenziert den Präfix bei`0x14007dd92`. **Wichtig:** Das sind Grafiktransport-/Recovery-Alternativen, kein nachgewiesener Vanguard-Fallback auf ein Borderless-Fenster.

N5 `graphics-utils.dll` exportiert `TextureColorConverter::Convert` VA`0x180002210`, `CreateSourceTexture` VA`0x180002390`, `CreateTargetTexture` VA`0x1800024f0` sowie Render/Readback-Helfer. N2 nennt das Laden über aufgelösten vollen Pfad (Strings VA`0x180145730–0x180145898`) und meldet bei Fehlen einen nicht verfügbaren Textureconverter (VA`0x180145970`). **Nicht belegt:** dass N5 der primäre OSR-IPC-Kanal wäre; belegte Rolle ist Farb-/Texturkonversion. N10 exportiert IPC Sender/Receiver, `CloseAllOpenHandles`; Verbindung jedes Exports zur konkreten Flutter-Publish-Strecke bleibt untypisiert.

### Input — Beobachtung

Klassisches IPC empfängt `game_overlay_input`, Hotkey-up/down, Click-outside und Close-Nachrichten [B3:270-330]; `sendInputEventToWeb` dividiert x/y durch DPI-Scale und ruft `webContents.sendInputEvent` [B5:572-578]. Darstellungskommando führt `visible`, `block_input`, `click_through_rects`, Anker und Offset [B5:483-506].

N2 stellt am Spiel-HWND bei VA`0x18008094b` `GWLP_WNDPROC` (-4) auf`0x18009c630` um, speichert alten Zeiger`0x1801c2ef0`. Zusätzlich existiert ein internes Hilfsfenster mit anderer WndProc`0x18008eda0` (`0x18008f050`); **das ist nicht dieselbe Spiel-Subclass**. Strings `SetCursor`/`ShowCursor` samt Unhook-Fehlern in `input_hooks.cpp` VA`0x18014ca68,0x18014cc00–0x18014ce10`. N6 exportiert `OnMouseEvent` VA`0x18000fef0`, `OnKeyboardEvent` VA`0x18000fee0`, `OnResize` VA`0x18000ff00`. **Unbekannt:** alle Message-IDs/Filter, IME-/RawInput-Vertrag und vollständiger Fokus-/Alt-Tab-Zustandsautomat; nicht durch Desktop-Automation überprüft.

## 5. OP.GG-Verhalten: drei Dinge nicht gleichsetzen

1. **Overwolf-Plattform/GEP:** `O/readable/assets/main/main.js:28482-28496,28850-28968` verwendet `app.overwolf.packages.gep`, game-detected und elevated-privileges-required. Das ist belegte Middleware-Integration, nicht automatisch der Overlayrenderer.
2. **`owutility.dll`:** SHA`8a209e4a0381171f621166284beb0a726cb44a0c6969cc6cba750134438a891f`; Ressourcenstrings bei VA`0x1802f4298` „Overwolf Ltd.“, VA`0x1802f42dc` „Overwolf Electron Utility“, Version0.0.0.56 bei`0x1802f4330`; Konfigurations-URL `content.overwolf.com/ow-electron/config/utility-setting.json` bei VA`0x180274790`/paddr`0x273390`. Exporte umfassen `RunSync/RunSync2` (VA`0x180159c70/0x180159ce0`, aus Exporttabelle) und sehr viele Json-Helfer. Das belegt **Utility-/Plattformzugehörigkeit**, keinen Present-Hook in genau dieser DLL. Import `ReadProcessMemory` allein belegt weder League-Featurequelle noch Fullscreenrendering.
3. **Konkrete OP.GG-Rendererwahl:** `O/readable/assets/main/main.js:13004-13121,19418-19458` unterscheidet ausdrücklich „stratum (window tracking)“ und „legacy (dll injection)“. Stratum lädt `stratum-rs-overlay`, verwendet externes transparentes BrowserWindow, screen-saver TOPMOST, `showInactive`, HWND-/Bounds-Tracking (`:53743-53867,54603-54644,55202-55215`). **Kein echter-FSE-Nachweis** für diesen Fensterpfad. Legacy verwendet `electron-overlay.getTopWindows()/injectProcess` beim League-Titelfund (`:13090-13121`), und `paint` → `overlayNative.sendFrameBuffer` (`:91363-91383`).

Legacy-Binary `O/original/resources/app.asar.unpacked/node_modules/electron-overlay/n_overlay.x64.dll`, SHA`de1aa907c2562cdecaebf57cc528702fe79d1a918b976f45b1884e9ccf526dfc`: r2-Funktion VA`0x1800243d0` liest VTable`+0x40/+0x68/+0x70`, installiert Hookobjekte mit Ersatzfunktionen`0x1800232f0` (Present),`0x180023330` (ResizeBuffers),`0x180023520` (ResizeTarget), optional Present1`0x1800232a0` aus`+0xb0`. Namen `DXGIHook::Present_hook` VA`0x180095da0`/paddr`0x94fa0`, `ResizeBuffers_hook` VA`0x180095f40`/paddr`0x95140`. Damit ist nativer Swapchain-Zugang **im konkreten Legacy-Paket belegt**; ein erfolgreicher League-Lauf dieser Version wurde nicht beobachtet.

**[INFERENCE]:** Legacy ist technisch FSE-fähig, weil es im Spiel-Framepfad zeichnet; Stratum-Fenster bleiben von DWM/FSO abhängig. Offizielle Overwolf-Release-Notes300.0.11 nennen explizit Darstellung in Fullscreen Exclusive (z.B. BF6/CS2) mit Einschränkung fehlender Maus-/Tastaturinteraktion [W6]. Das ist Plattformfähigkeit, **kein Beleg**, dass OP.GG3.1.4 denselben Overlaypfad oder dieselbe Freigabe für League nutzt. Overwolfs „Exclusive overlay mode“ ist außerdem ein **Input-Takeover-Modus** und nicht synonym mit DXGI Fullscreen Exclusive [W5].

## 6. Datenquellen und Auslöser — Einstufungsvorschlag

| Quelle/Aktion | Einstufung | Grund und Evidenz |
|---|---|---|
| Riot-Live-Daten, öffentliche Stats, sichtbare Kartenaufnahme → begrenzter Darstellungs-Snapshot | erlaubt | D-65 hält diese Datenquellen ausdrücklich bei; Renderer darf keine verborgenen Zustände beschaffen (`docs/DECISIONS.md:503-505`). |
| Eigener DX11-Prozess, In-Process-Present-/Resize-Hook und Pixel-Ausgabe | erlaubt-mit-D-65 | ausdrücklich geforderter Harness-Nachweis; keine Riot-Prozess-/Schutzgrenze (`:506-508`). |
| Nativer League-Renderer mit normalen APIs nach ausdrücklicher Freigabe und bestätigtem zulässigem Integrationsweg | erlaubt-mit-D-65, derzeit nicht produktionsfähig belegt | D-65 öffnet nur Darstellungszweck, keine Freigabe zur Umgehung. WinError5 bleibt Stopbedingung. |
| Blitzs gelieferte dynamische Spieloffsets1000 oder interne Spielobjekte in Companion übernehmen | verboten | Datenquellen bleiben laut D-65 begrenzt; die Rendererfreigabe ist keine Memory-/Spielzustandsfreigabe [B2:346-357; D-01/D-65]. |
| Fremde DLLs/Injector übernehmen oder Riot-/Signaturprüfung umgehen | verboten | Explizite Analysegrenze und D-65; insbesondere kein Nachahmen von Signierer/Partneridentität. |
| UI-Eingaben nur für eigenes Overlay verarbeiten | erlaubt-mit-D-65 für nativen Pfad | Keine Spielautomation; nativer Fremdcode-Inputfilter ist nicht ungeprüft zu übernehmen [B5; D-01]. |

## 7. Zustandsautomat und Konstanten

### Blitz, statisch belegte Zustände

| Zustand | Übergang/Bedingung | Quelle |
|---|---|---|
| Idle | Native GameWindow-Ereignis/Handler `isReady` → Start | B1; B3:660-693 |
| Preparing | `onStart`, IPC anlegen, Heartbeat starten, DLL wählen | B2/B3 |
| WaitingWindow | League sichtbar/stabil, danach responsive | B3:541-589 |
| InjectRequested | Injector beendet; noch **kein** Render-Erfolg | B3:464-530 |
| AwaitingAck | 1-Byte-Nachricht → injectedDll; einmaliger Retry nach15s, soweit Spiel noch existiert | B3:349-409,601-609 |
| RendererPreparing | Flutter-Shim oder OSR-Browser starten; Settings/Hookconfig senden | B2:335-429; B3:392-424 |
| Rendering | DXGI-Present vor Original, Frameupdates/IPC/Input | §4 native Anker; B5/B6 |
| GraphicsChanged | Resize-/GraphicsLost und Frame-Transportwechsel vorhanden; exakte komplette Reihenfolge unbekannt | N2`0x1800986e0`, `0x1800a2a80`; §4 |
| Exit | Retry abbrechen, IPC/OSR zerstören, Visibilityfalse, Handlerexit/reset | B3:731-779 |

| Konstante | Wert | Quelle |
|---|---|---|
| JS Standarddelay | 1ms, vor Bereitschaftsgate | B3:241 |
| Sichtbarkeitsstabilität / Responsivität | 2000ms /1000ms | B3:568-580 |
| Bereitschaftspoll | 500ms | B3:587 |
| JS Retry | einmal15s | B3:601-609 |
| Heartbeat | 2000ms; Payload1 Byte | B6 constants:187; B3:343-346 |
| ACK-Erkennung | Bufferlänge1, keine aktive Wertprüfung | B3:368-370 |
| Injector-Handshake | Nachricht0x511; `blitz-inj-event`; bis10 äußere Versuche, Eventwait1000ms | N1`0x14000f9e1–0x14000fa6d`, `0x14000fb10`; N2 Export/Attach |
| OSR | 30FPS; Max3840×2400; `3840*2400*4+8 = 36.864.008` Shared-Memory-Bytes | B5:34,222; B6 constants:95-97 |
| Flutter Frame-Ring | 3 Slots; kein belegtes universelles FPS-Limit | N4`0x14007d570`; N6 besitzt konfigurierbares SetFrameRate |
| Shim-Restart | Exit0 normal;0xb007b007 Restart;0xc0dec0de bereits aktiv; Mindestpause1s bei schnellem Restart | B4:507-585 |

## 8. Authenticode und Riot-Freigabe/Whitelist

### Signaturbefund — tatsächlich gelesen

Auf allen zehn in§2 genannten **Kopien** wurde PowerShell `Get-AuthenticodeSignature -LiteralPath` ausgeführt. Ergebnis jeweils **Status Valid**, Signer **Swift Media Entertainment, Inc.**, Issuer **DigiCert Trusted G4 Code Signing RSA4096 SHA384 2021 CA1**, Signerthumbprint **E150A0AF61A0C8C29982005D574DD1F1230961D9**, Gültigkeit2024-02-05 bis2027-04-06. Separat wurde eine `X509Chain` mit `RevocationMode=NoCheck` und `DisableCertificateDownloads=true` gebaut: jeweils true, ChainStatus leer, Kette Swift → DigiCert CA1 → **DigiCert Trusted Root G4**. Timestamp-Signer für N7/N8: DigiCert SHA256 RSA4096 Timestamp Responder2025 1; übrige acht: Responder2026 1.

**Beweisgrenze:** Dies ist eine Windows-Authenticode-/Trust-Beobachtung am Analysezeitpunkt und eine zusätzliche Offline-Kettenprüfung **ohne Widerrufsprüfung**, kein Beweis künftiger Sperrfreiheit. Kein Riot-Signer/„Partner-Zertifikat“ in dieser Kette. Ein gewöhnlicher Unternehmens-Code-Signer beweist weder Vanguard-Pinning noch eine Ausnahme. Reproduktionsform (nur lesend):

```powershell
$s = Get-AuthenticodeSignature -LiteralPath '<exakte Snapshot-Kopie>'
$c = [System.Security.Cryptography.X509Certificates.X509Chain]::new()
$c.ChainPolicy.RevocationMode = 'NoCheck'
$c.ChainPolicy.DisableCertificateDownloads = $true
$c.Build($s.SignerCertificate)
$c.ChainElements | ForEach-Object { $_.Certificate.Subject }
```

Quelle: direkte PowerShell-Ausgabe dieser Untersuchung; Input-Hashes§2, vollständige Sitzungs-Ausgabe `artifact://54` (kein dauerhaftes Repo-Artefakt). rabin2s `signedFlag` wurde **nicht** als Kettennachweis verwendet.

### Bounded negative Befunde

Alle zehn `N/<Hash>/strings.json` wurden gezielt nach `vanguard`, ganzen Wörtern`vgc/vgk`, `approved overlay`, allowlist/whitelist, Riot-Domains und Partner-/Pinning-Markern durchsucht: **kein Treffer im genannten Suchumfang**. Importtabellen derselben zehn Dateien zeigten keine `OpenSCManager/OpenService/QueryService/CreateService/DeviceIoControl/NtLoadDriver/WinVerifyTrust/CertFindCertificate`-Einträge. JS unter`B/readable/src` zeigte für Vanguard/vgc/vgk keinen Treffer; Riot-Domain-Treffer war der Spectator-Host (`gameHandlers/lol/spectator.js:6-9`), kein Freigabe-Endpunkt. Zertifikatshashabfrage in Manager`getProcessCertHash(pid)` [B3:352-366] ist beobachtet, aber **kein belegtes Riot-Pinning/Autorisierungshandshake**.

**Nicht daraus schließen:** dass dynamische Auflösung, verschlüsselte Konfiguration, andere Pakete oder Riot-seitige Erkennung unmöglich wären. Die Untersuchung hat weder Riot/Vanguard-Code analysiert noch Netzwerkverkehr beobachtet. Whitelist/Grace-Period-Mitgliedschaft von Blitz3.0.9: **unbelegt**. Exakter Vorteil der Swift-Signatur im Riot-Schutz: **unbekannt**. Kein belegter `if Vanguard then Electron/borderless`-Fallback; die beobachteten Fallbacks betreffen Beta/Legacy-Auswahl, Admin/UIAccess und Grafiktransport.

### Öffentliche Quellen und zeitliche Einordnung (abgerufen2026-10-16)

- **W1 — Riot Developer Relations,18.04.2024:** [Vanguard](https://support-developer.riotgames.com/hc/en-us/articles/28021427366163-Vanguard): „**There is absolutely no allow list for Vanguard.**“ API-/Client-/In-game-API-Overlays sollen weiter funktionieren; externe Memory-Reader nicht. Auch keine DevRel-Ausnahmen; Beziehungen anderer Riot-Teams werden ausdrücklich nicht kommentiert. Daher **keine belastbare Riot-Quelle für die pauschale Behauptung „2024 approved third-party overlays = jeder signierte Injector freigegeben“**.
- **W2 — Riot,11.04.2024:** [/dev: Vanguard x LoL](https://www.leagueoflegends.com/en-us/news/dev/dev-vanguard-x-lol/): Treiber startet beim Boot, Session bei Spiel-/Clientnutzung; API-Nutzung bevorzugt, client memory wird nicht garantiert und absichtlich gebrochen. Die Seite ist keine Blitz-/Overwolf-Ausnahmebescheinigung.
- **W3 — Riot,22.08.2024:** [Retrospective](https://www.leagueoflegends.com/en-us/news/dev/dev-vanguard-x-lol-retrospective/): LoL-Anti-Cheat-Session entsteht beim Desktopclientstart; read handles und Notification-Hooks mancher Drittapps werden absichtlich verweigert. Keine Empfehlung, schneller oder mit anderen Rechten zuzugreifen.
- **W4 — Riot Support,29.09.2026:** [Game Memory Access Removed for Third Party Apps](https://support.riotgames.com/en-us/riot/performance/game-memory-access-removed-for-third-party-apps): ab06.10.2026 Defaultblock für unbekannte Drittapps; „**known and currently approved tools**“ erhalten Übergang bisApril2027 und müssen zu offiziellen APIs migrieren. Blockierung allein bedeutet laut Seite keinen Ban. **Diese neuere Quelle beschreibt eine Übergangsgruppe, benennt aber weder Blitz noch OP.GG/Overwolf und verspricht keine native Overlay-Whitelist für Companion.** 2024-DevRel-Aussage nicht zeitlos auf2026 übertragen, umgekehrt2026-Grace nicht rückwirkend als 2024-Whitelist ausgeben.
- **W5 — Overwolf:** [Exclusive Mode Overlay](https://dev.overwolf.com/ow-native/guides/product-guidelines/app-screen-behavior/exclusive-mode-overlay/) erklärt Input-Takeover (Ctrl+Tab) und Spiel-/Moduseinschränkungen, nicht pauschal DXGI-FSE.
- **W6 — Overwolf:** [Release Notes](https://support.overwolf.com/support/solutions/articles/9000199444-overwolf-release-notes),300.0.11: FSE-Anzeige explizit unterstützt, ohne Maus-/Tastaturinteraktion bei Beispielen BF6/CS2; aktueller Seitenstand311.0.6 vom04.10.2026. Keine League-Binary-Freigabe.
- **W7 — Overwolf:** [Riot Games compliance](https://dev.overwolf.com/ow-native/guides/game-compliance/riot-games/) verlangt Riot-Drittapp-Zulassung auch ohne API; Overwolf-Veröffentlichung verlangt diese ebenfalls. App-Zulassung ist **nicht** gleich Besitz eines Vanguard-Bypasses. [Offizielles OP.GG-Listing](https://www.overwolf.com/app/opgg-electron-app) bestätigt Standalone-Overwolf-Electron-Einbettung; eigener Overwolf-Client nicht nötig. [Electron FAQ](https://dev.overwolf.com/ow-electron/getting-started/onboarding-resources/ow-electron-faq/) bestätigt proprietäre OS-/Chromium-Integration und Overlay-Injection-API. Für ein exakt Riot-seitig publiziertes Partner-/Zertifikatsprivileg von OP.GG3.1.4 wurde hier kein Beleg gefunden.

## 9. Vergleich mit Companions vorhandenem DX11-Prototyp

**Beobachtung aus aktuellem Quellcode:** `native-overlay/src/native_injector.cpp:8-18` setzt `last_stage=module-enumeration` und benutzt `CreateToolhelp32Snapshot(TH32CS_SNAPMODULE,pid)`, `Module32FirstW/NextW`. `load_dll` ermittelt vor dem möglichen Remoteaufruf das entfernte Systemmodul, schreibt ausschließlich DLL-Pfad in Remoteallokation und verwendet CreateRemoteThread/LoadLibraryW (`:20-36,51-65`). `remote_export` zählt nochmals Module auf und berechnet Export-RVA (`:29-36`); später folgt Bootstrap/Start (`:67-100`). `native-overlay/src/identity.h:11-14` fordert CREATE_THREAD|QUERY_INFORMATION|VM_OPERATION|VM_WRITE|VM_READ|SYNCHRONIZE. `ReadProcessMemory` wird in dieser Routine nicht aufgerufen.

**Ground truth, kein neuer Versuch:** `native-overlay/README.md:73-102` dokumentiert den einzigen League-Versuch10.10.2026: OpenProcess erfolgreich, danach Stage`module-enumeration` WinError5. Der Abschnitt wird mehrfach vor/nach möglichem DLL-Laden und Exportauflösung verwendet. Folglich ist **nicht bewiesen**, welcher Einzelaufruf abgewiesen wurde oder ob die DLL bereits geladen war. Keine bestätigten Hookstarts/Pixels. Der Text „DLL remains resident after stop“ ist generische Ausgabe, kein geladene-DLL-Nachweis. Diese Untersuchung hat den Fehler ausdrücklich **nicht reproduziert**.

### Was Blitz tatsächlich anders macht

| Punkt | Companion | Blitz3.0.9 | Aussagegrenze |
|---|---|---|---|
| Injektionsmethode | Remoteallokation/WriteProcessMemory/RemoteThread mit explizitem Bootstrap | threadgebundener WH_GETMESSAGE-Loader; DLL-Attach startet eigenen Worker | Statisch belegt; eine andere API ist keine Riot-Genehmigung. Quellen§3 und native_injector.cpp. |
| Modulfindung | Toolhelp-Modulsnapshot | optionaler Modulwartepfad mit VirtualQueryEx/NtQueryVirtualMemory | Andere Abhängigkeit, **kein Nachweis**, dass Zugriffsschutz damit legitim überwunden würde. N1`0x14000e800`; Quellcode`:8-18`. |
| Prozessrechte | Maske oben, einschließlich VM_READ/WRITE/CREATE_THREAD | in fokussierter Kette0x101000 und0x408; Thread-Hook statt RemoteThread | Nicht bloß „FullAccess zu groß“: Companion nutzt dokumentierte Einzelbits; sein initiales OpenProcess war erfolgreich. |
| Privilegien | keine Privilegänderung, kein Retry mit erweiterten Rechten | Debugprivileg-Routine, UIAccess-Variante/UAC-Pfade vorhanden | Ob diese Privilegien in realem Blitz-Lauf vergeben sind, unbekannt; D-65 erlaubt keine daraus abgeleitete Schutzumgehung. |
| Timing | explizit an PID/EXE/Hash/Startzeit gebunden | vorhandenes stabiles Spielfenster + DXGI/Winsock | Kein bewiesener Pre-Vanguard-Race. |
| Signatur | vorliegender README beansprucht keine Riot-Freigabe; aktuelle Produktbinärsignatur hier nicht erhoben | zehn Swift/DigiCert-Signaturen Valid | Keine belegte kausale Erklärung für den Unterschied. Companion nicht ohne Prüfung „unsigniert“ nennen. |
| Game data | begrenzte Darstellungssnapshots | Handler sendet dynamische Offsetdaten1000 und zusätzliche Feature-Payloads | Blitz-Datenbeschaffung ist nicht im Scope von D-65 freigegeben. |
| Ergebnis | eigener Harness dokumentiert; League Ausgabe unbestätigt | aktive Architektur statisch nachvollziehbar | Kein eigener Laufzeitvergleich/FSE-Beweis in dieser Untersuchung. |

**[INFERENCE]:** Vanguard-Schutz ist angesichts Riots aktueller W4-Regel eine plausible Ursache für die beobachtete Verweigerung. **Nicht belegt:** dass genau Vanguard, genau eine Signaturentscheidung oder die fehlende Debugprivilegierung WinError5 verursacht hat. Windows-Zugriffskontrolle, Prozess-/Architekturdetails und die unpräzise Stage-Zuordnung bleiben andere mögliche Einflussgrößen. Aus dem Fehler folgt kein sicherer technischer Fix.

### Legitim versus Schutzumgehung

- Legitim: in einem eigenen Prozess das Renderdesign testen; Produktionsrenderer auf erlaubte Snapshots begrenzen; korrekt signierte eigene Artefakte ausliefern; über Riot/Middleware ausdrücklich unterstützte Integration abstimmen; gewöhnliche verweigerte APIs als Fehler behandeln [D-65; W1/W4/W7].
- **Nicht im Auftrag erlaubt:** nach AccessDenied andere Loader/Handlewege gezielt suchen, um die Verweigerung zu vermeiden; Debugprivileg/elevierten oder fremd-signierten Prozess als Zugangstrick verwenden; Riot/Signaturprüfung patchen, Vanguard-Dienst/Treiber deaktivieren/umgehen, Treiber-/Kernelzugriff einsetzen, fremde Partneridentität übernehmen, Pre-Init-Race anstreben. Eine Beobachtung, dass Blitz WH_GETMESSAGE oder Debugprivileg nutzt, autorisiert diese Transposition **nicht** [D-65:508; Untersuchungsgrenzen].
- Normale Code-Signatur und korrekt behandelte UAC sind keine Umgehung an sich. Sie als garantierte „Vanguard-Freischaltung“ zu verkaufen oder eine bereits beobachtete Schutzblockierung damit gezielt zu unterlaufen, wäre eine unzulässige Schlussfolgerung. Projektfreigabe ≠ Riot-Freigabe.

## 10. Geometrie, Assets und UI/Animation

### Beobachtung

- Electron-OSR erstellt ein unsichtbares BrowserWindow an0,0; DIP-Abmessungen sind `floor(nativeWidth/scaleFactor)`/`floor(nativeHeight/scaleFactor)` [B5:157-178,540-564]. IPC meldet native `game_graphics_info.size`; Manager speichert diese und aktualisiert Anker/Dimensions/Hotkeys [B3:275-311]. Das ist die Overlayfläche, keine feste Minimap- oder Badge-Koordinate.
- `overlay_window` trägt Rechteck `{x:0,y:0,width,height}`, `anchor`, `anchor_offset`, `visible`, `block_input`, `click_through_rects` [B5:483-506]. Inputpositionen werden DPI-korrigiert [B5:572-578]. Die Fullscreen-Trägerschicht kann so mehrere Overlays transportieren; die individuellen Featurekoordinaten gehören in deren Specs.
- Flutter-Transport liefert neue Textur-/Framegrößen und Grafikzustände, `OnResize` im Worker ist exportiert; exakte DPR-/HUD-/Monitor-Transformation ist hier nicht vollständig rekonstruiert [§4]. Keine universelle1920×1080-Geometrie behaupten.
- Assets dieses Features sind technische Träger (DLLs/EXEs/IPC), **keine kopierbaren UI-/Artwork-Assets**. Standardwebfläche lädt `resources/overlay/index.html` [B5:208-216]. DLLs/Signer/Blitz-Logos werden nicht übernommen; Lizenzen dieser Fremdartefakte sind nicht zur Nutzung nachgewiesen.
- Visibility/Close und Inputblockierung sind explizit im IPC vorhanden [B3/B5]. Keine Fullscreen-spezifische Ein-/Ausblendanimation im gesichteten Manager. Frame-Transport-Recovery ist nicht gleich UX-Animation. Vollständiges Alt-Tab-/Cursor-/Focus-Verhalten bleibt unbekannt; keine Video-/Laufzeitbeobachtung.

### [INFERENCE] für Companion

Ein gemeinsamer FSE-Renderer könnte vorhandene Features nur dann ersetzen, wenn **alle** ihre Darstellungssnapshots und Input-/Layer-Regeln vollständig auf den nativen Träger abgebildet sind. Der derzeitige Prototyp zeichnet laut `native-overlay/README.md:103-121` begrenzte Augment-/Minimap-Daten; er ist nicht schon ein Transport aller WebViews. DWM-/OSR-Fenster verstecken, nur weil ein IPC-ACK vorliegt, wäre falsch: ACK ist kein Sichtbarkeitsbeweis.

## 11. Übernehmbare Code-Stellen — nur als Architekturbelege

Die folgenden kleinen JS-Ausschnitte sind wörtliche Belege, **kein Auftrag**, Blitz-Injektor oder Clientoffsets zu kopieren.

**DLL-Vorbedingungen**, `B/readable/src/gameHandlers/lol/index.js:97-101`:

```js
      bitness: "x64",
      waitModules: ["dxgi.dll", "ws2_32.dll"],
      waitModulesMode: "all",
      requireForeground: false,
```

**ACK ist Längenprüfung**, `B/readable/src/gameHandlers/gameManager.js:368-370`:

```js
        if (buff.byteLength === 1) {
          //&& buffView[0] === 1) {
          cancelInjectRetryTimer();
```

**OSR-Pixelweitergabe**, `B/readable/src/overlay/internal/overlay-manager.js:425-428`:

```js
  updateFrameBuffer = async (dirty, image) => {
    let { width, height } = image.getSize();
    const frameBuffer = image.getBitmap();
    const res = await getOverlayIpcManager().sendFrameBuffer(frameBuffer, width, height, dirty);
```

**Projekt-Sicherheitsgrenze**, `docs/DECISIONS.md:506-508`:

> Ein eigener DirectX-11-Testprozess muss Hook, Resize, Zustandserhaltung und
> Vollbildausgabe belegen, bevor ein autorisierter Custom-Test erfolgt. Eine
> Blockierung durch Vanguard oder Signaturprüfungen wird nicht umgangen.

Übernehmbar ist das Prinzip „Darstellung vom Datenkanal trennen, Resize/Lifecycle/echte Pixel getrennt belegen“. Konkrete Shared-Texture-ABI, Speicheroffsets, Hook-/Privilegsetup und geschlossene Binärartefakte sind **nicht** als übernehmbarer Produktcode freigegeben.

## 12. Erlaubte Alternativen und Bewertung

Grundlage: **W8** [Microsoft: Demystifying Fullscreen Optimizations](https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations/),17.12.2019, unterscheidet echtes FSE von Windows' optimiertem Borderlesspfad: Spiel kann glauben, FSE zu verwenden, während DWM Overlaykomposition ermöglicht. **W9** [Microsoft: DXGI flip model](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model) erklärt DirectFlip/Independent Flip/MPO; bei fremdem Desktopinhalt kann DWM komponieren, reverse-composition oder MPO einsetzen. Das ist hardware-/Windows-/Swapchainabhängig, keine garantierte Umgehung echten FSE.

Aufwände/Latenzbewertungen unten sind **[INFERENCE]/Empfehlung**, keine hier gemessenen Benchmarks. Erlaubt meint Projektgrenzen, nicht rechtlich garantierte Riot-Zulassung.

| Alternative | Einstufung | Genauigkeit/Abdeckung | Latenz/Fehlerbilder | Aufwand / Empfehlung |
|---|---|---|---|---|
| D-64 Fullscreen-Hinweis, Benutzer stellt im Videomenü Borderless ein | **erlaubt** | erhält vorhandene UI/Datengenauigkeit; kein echtes FSE | Sichtbarkeit durch DWM; Hinweis kann bei unpräziser Exklusivheuristik falschpositiv sein | niedrig; **primäre ehrliche Produktlösung**. WindowMode2=Borderless,0=Fullscreen, fehlende Werte Fehler [D-64]. |
| Bestehender ausdrücklicher Backup-/Restore-Datei-Opt-in | **erlaubt**, nur im bestehenden D-64-Opt-in | gleiche externe Ausgabe, Modeänderung bewusst | falsches Mapping/alte Config/Versionswechsel; keine stille Änderung während Partie | niedrig–mittel; alte Referenznotiz mit WindowMode1 nicht wiederverwenden [D-64; altes Referenzdokument]. |
| TOPMOST/NOACTIVATE-Fenster, Reassert, optional vorhandene Fullscreen Optimizations nutzen | **erlaubt** | unter DWM/FSO sichtbar möglich, **keine Garantie für echtes FSE** | Independent-Flip/MPO/DPI/Focus/Monitor/Driver beeinflussen Komposition; Performanceunterschiede messen statt versprechen | niedrig–mittel; externe Lösung verbessern, Modus nicht falsch etikettieren [D-28/D-64; W8/W9]. |
| Eigenen DX11-Harness für Hook/Resize/State/Mehrfachoverlay ausbauen | **erlaubt-mit-D-65** | genaue eigene Pixelbelege möglich, keine Aussage über League-Zugriff | DeviceLost/Recreate/HDR/DPI/Stateleaks und Input getrennt nachweisen | mittel–hoch; sinnvoller technischer Forschungsnachweis [D-65; nativeREADME]. |
| Eigener begrenzter nativer League-Renderer über explizit unterstützten Integrationsweg | **erlaubt-mit-D-65**, an Bedingungen gebunden | potentiell echte FSE-Ausgabe, Featureparität noch offen | aktueller normaler League-Zugang verweigert; ACK genügt nicht; kein Autoattach/Retry nach Schutzfehler | hoch; erst Riot-Abstimmung und eindeutige Zulässigkeit, dann eigens autorisierter Test. **Keine gegenwärtige Lieferzusage.** |
| Offizielle Riot-/Overwolf-artige Zusammenarbeit/Middleware-Lizenz | **erlaubt-mit-D-65** für nativen Träger; Kontaktanfrage erlaubt | Plattform kann FSE, aber konkrete League-/Feature-/Inputfreigabe separat | API-/Policy-/Versionänderungen und FSE-Inputgrenzen; Gracebis2027 ist keine dauerhafte Zusage | hoch, externer Vertrag/Zulassung; strategische Alternative [W4/W6/W7]. Kein Overwolf-Client aus `owutility.dll` nachbauen. |
| Zweitmonitor-/Companionfenster bei unverändertem echtem FSE | **erlaubt** | volle erlaubte Datenanzeige außerhalb des Spiels; **nicht** Erfüllung „über Spiel sichtbar“ | Blickwechsel, Fokus-/Monitorposition | niedrig; transparenter Fallback, nicht als Fullscreenoverlay verkaufen. |
| Game Bar | historisch OS-gestützter Weg, **im Projekt verworfen** | hier keine Empfehlung/Neuimplementierung | D-65 sagt explizit verworfen/entfernt | nicht wieder aufnehmen ohne neue Produktentscheidung. |
| Nach WinError5 Loader wechseln, Zugriffs-/Signaturblock gezielt aushebeln; Treiber/Stealth/APC/manualmap/PreInit-Race als Ausweichzugang | **verboten** | keine legitime Abnahme | Schutzverletzung/Instabilität; keine Ban-Sicherheitsgarantie | nicht implementieren [D-65]. Eine normale API ist nicht schon per se Umgehung, ihr gezielter Einsatz gegen die beobachtete Blockgrenze ist hier nicht autorisiert. |

### Konkrete Empfehlung und Abnahmekriterien für Folgearbeit

1. D-64 als nutzbaren Produktpfad bewahren; Meldung sagt „möglicher Vollbildkonflikt“, nicht „Vanguard blockiert“ aus bloßer Heuristik. Keine automatische Spielmodusänderung ohne Opt-in [D-64].
2. Native Forschung nur im eigenen Harness weiterführen. Alle Overlayarten, Ebenen, Snapshots, Resize/Device-Recreate, Stateerhalt, Click-through/Interaktivität und sichtbare Pixel müssen abgenommen sein; vorhandene Augment-/Marker-Ausgabe allein genügt nicht für „alle Overlays“ [D-65; nativeREADME].
3. Riot/Middleware um klaren aktuellen Render-Integrationsweg für **einen eigenen signierten, display-only Renderer** bitten. Weder geheimen Whitelistzugang voraussetzen noch bestehende Signatur als Beleg benutzen [W1/W4/W7].
4. Erst nach belegter Zulässigkeit und separater expliziter Custom-Testfreigabe native League-Pixel beurteilen. AccessDenied bleibt terminal; keine Rechteeskalation/Tarnung/Umgehung. Bis dahin Featurestatus: **FSE-Parität technisch verstanden, für Companion in League nicht nachgewiesen/nicht lieferbar zugesichert**.

## 13. Beobachtung / Inferenz / Unbekannt und offene Fragen

| Analysefrage | Status | Beleg / Restlücke |
|---|---|---|
| Wer injiziert, welche Methode? | **beantwortet für aktiven JS-Pfad** | safe_x64_injector → WH_GETMESSAGE → msg_hook_proc_ov; alternative historische Core-Imports nicht fälschlich aktiv. §3. |
| Zeitpunkt vor Vanguard? | **teilweise** | nach Spielfensterbereitschaft; kein Vanguard-Timing-Zweig; exakter Laufzeitzeitpunkt unbekannt. §3/W2/W3. |
| Present/Resize, Hooktechnik? | **beantwortet statisch** | Inline und VTable vorhanden; Standardflags ausgewertet, konkrete Runtimekonfiguration nicht beobachtet. §4. |
| Frameübertragung? | **beantwortet auf Architektur-/Callsite-Ebene** | Electron Bitmap/shmem vs Flutter Worker/Ring/Shared Texture mit shmem-Fallback; vollständiges binäres Mailbox-ABI untypisiert. §4. |
| Input/Geometrie? | **teilweise** | JS-Vertrag/DPI und native WndProc-Slot belegt; alle RawInput/IME/AltTab-/HUD-Transformationen offen. §4/§10. |
| Signaturen? | **beantwortet** | Authenticode Valid, Swift/DigiCert und Offline-Chain; keine Riot-Bescheinigung. §8. |
| Whitelist und Vanguard-Fallback? | **unbelegt als App-spezifische Behauptung** | bounded negative Suche, öffentliche zeitabhängige Regeln; keine konkrete Mitgliedschaft/kein Vanguard-Borderless-Zweig. §8. |
| OP.GG Fullscreenweg? | **teilweise** | Legacy nativer DXGI-Hook plus externer Stratum-Fensterpfad und Overwolf-Plattformbelege; tatsächlicher OP.GG3.1.4-League-FSE-Lauf offen. §5. |
| Warum Companion WinError5? | **kausal unbekannt**, Abbruchbefund gesichert | Stage mehrdeutig, OpenProcess erfolgreich; nicht erneut getestet. §9. |
| Erlaubte Alternativen/Empfehlung? | **beantwortet** | §12; echtes FSE nicht durch TOPMOST versprochen. |

**Offene Fragen an den Orchestrator (keine stillen Annahmen):**

- Soll strategisch ein offizieller Render-Integrationsdialog mit Riot/Middleware verfolgt werden, oder bleibt D-64 der Produktumfang? Dafür gibt es keinen Code-/Repo-Beleg, den ein Analyst selbst beschaffen könnte.
- Welche konkreten Overlayarten/Inputs sollen in einem zulässigen zukünftigen nativen Träger erscheinen? Der vorhandene Snapshotvertrag bildet nicht sämtliche WebViews ab; die Umsetzung muss die Feature-Ist-Specs einbeziehen.
- Vollständige Mailbox-/Pixel-/IME-ABI wäre bei tatsächlicher lizenzierter Integration relevant; ohne solche Entscheidung ist sie nicht Grundlage zum Nachbauen des fremden Loaders. Statische Restfragen könnten weiter an Kopien bearbeitet werden, Livefragen nur nach neuem autorisiertem Scope.

**Methodische Schlussgrenze:** Keine Fremdprogramme oder League gestartet/fokussiert, keine DLL geladen, kein Prozessattach, keine neue League-Probe, keine Snapshotänderung. Geschrieben wurde ausschließlich diese Spec. Arbeitsordner waren die bestehenden read-only Snapshots unter`GameCompanions/2026-10-16` und`2026-10-10`; keine neue Extraktion. Checks/Builds/Tests waren für diese Untersuchung nicht erforderlich und wurden nicht ausgeführt.


