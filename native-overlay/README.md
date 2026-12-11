# Nativer DX11-Renderer

Dieser Prototyp zeichnet direkt vor `IDXGISwapChain::Present` in den Backbuffer eines eigenen DX11-Testprogramms. Die DLL verwendet keinen separaten Desktop-Overlaybereich. `ResizeBuffers` gibt ihre Backbuffer-Referenz vor dem Resize frei.

Es gibt zwei getrennte Pfade:

| Artefakt | Zweck |
| --- | --- |
| `CompanionOverlayInjector.exe` + `CompanionOverlay.dll` | Eigener Referenz-Harness; nimmt keine fremde PID an. |
| `CompanionNativeInjector.exe` + `CompanionNativeOverlay.dll` | Vollbildadapter mit ausdrücklich angegebenem und geprüftem Ziel. Standard ist ebenfalls der eigene Harness. Der League-Modus verlangt PID, ausführbare Datei und deren freigegebenen SHA-256. |

Der Native-Adapter zeichnet ausschließlich bei `GetFullscreenState(TRUE)` im Vordergrundfenster des geprüften Prozesses. Fenster- und Borderless-Modus bleiben beim vorhandenen Desktoprenderer. Verbindungsstatus ist diagnostisch; er schaltet keine WebView aus. Es gibt keine Treiber, Privilegänderungen, Tarnung oder Anti-Cheat-Umgehung. Fehler beim gewöhnlichen Windows-Zugriff werden zurückgegeben. **Der einzige normale League-Versuch am 10.10.2026 wurde bei einer Modulaufzählung mit WinError 5 verweigert. Hookstart und native Ausgabe wurden nicht bestätigt; Fullscreen in League ist derzeit nicht nutzbar.**

## Bauen und prüfen

Windows x64, Visual Studio 2022 Build Tools mit C++ und Windows SDK:

```powershell
./native-overlay/build.ps1
```

`./native-overlay/tools/build-harness.ps1` baut ausschließlich den eigenen Harness und seine sechs Display-Restore-Parametertests; der Hash der Produkt-DLL muss dabei unverändert bleiben.

Der Harness merkt sich vor dem ersten D3D-Device den aktuellen Modus des primären Monitors. Beim Beenden verlässt er Vollbild, gibt seine GPU-Referenzen frei und zerstört sein Fenster. Falls Auflösung, Bildwiederholrate oder Orientierung danach abweichen, stellt er ausschließlich diesen ursprünglichen Monitor mit `ChangeDisplaySettingsEx` und Flags `0` wieder her; die Registry wird nicht aktualisiert. `harness-state.json` enthält `desktopBefore`, `desktopAfter`, `desktopRestoreAttempted`, `desktopModeRestored` und `desktopRestoreHRESULT`. Das letzte Feld enthält den tatsächlichen `DISP_CHANGE_*`-Rückgabewert dieser API beziehungsweise null, wenn kein Restore notwendig war.

Lokaler Artefaktstand vom 10.10.2026: Die geprüfte Produkt-DLL hat SHA-256 `2DF56AB5AC8DA56843C5967FB980B535C2D0CC815250966815A17E260E5F08A4`. Der eigene Lauf PID 64220 belegt mit beiden Generation-BMP/JSON und gleichzeitigem Desktopbild echtes DXGI-Vollbild mit jeweils drei Badges und einem Timer vor und nach Device-/Swapchain-Recreate; 234.651 MRT-Prüfungen blieben erhalten. Die exakten Binärdateien und Belege liegen lokal unter `build/proof-native-product-fullscreen-pid64220/`. Daraus folgt kein League-Rendernachweis.

Der anschließende Cleanup-Lauf PID 38908 belegt die tatsächlich ausgeführte Wiederherstellung des primären Displays: davor und danach 2560×1440 bei 60 Hz, `desktopRestoreAttempted:true`, API-Rückgabe `0` und `desktopModeRestored:true`; 42.539 MRT-Prüfungen blieben erhalten. Sein JSON und Hashmanifest sind getrennt unter `build/proof-native-display-restore-pid38908/` archiviert. Die gemeinsam verwendeten Frame-Dateien waren beim Sichern bereits von einem anderen Lauf überschrieben; sie werden diesem Nachweis nicht zugeordnet. Die Produkt-DLL blieb unverändert, der Cleanup-Harness hat SHA-256 `CD21393C0F5592FC80F124E6045C691B18D76DC621CAE771905CB724A8577AB0`.

Ein weiterer abgeschlossener Lauf PID 54568 bestätigt denselben Restore mit API-Rückgabe `0`, davor/danach 2560×1440 bei 60 Hz und 157.279 erhaltenen MRT-Prüfungen. `build/proof-native-display-restore-pid54568/` enthält sein JSON, die passenden Backbuffer-BMP/JSON mit drei Badges und einem Timer bei `GetFullscreenState(TRUE)`, den exakten Harness und ein Hashmanifest. Für diesen Lauf existiert kein gleichzeitiges Desktopbild; der sichtbare Ausgabenachweis bleibt PID 64220 zugeordnet.

Der Build lädt die offiziellen, festgelegten Quellen aus `dependencies.json`, prüft deren SHA-256 und erzeugt `native-overlay/build/`. Danach laufen 47 Modelltests, 13 native Grafik-/Identitäts-/Nebenläufigkeitstests und ein eigener Unterprozess mit vier Font-/Buffer-Fehlerprüfungen. Die Programme benötigen keine Game-Bar-, UWP-, WebView- oder WinRT-Laufzeit.

`tools/prepare-imgui.ps1` leitet den DX11-Backendcode reproduzierbar aus dem unveränderten ImGui-Archiv ab. Die lokale Anpassung prüft Fehler und Nullobjekte beim Font-Texture-/SRV-Upload, gibt den HRESULT weiter und räumt unvollständige GPU-Objekte auf. Ein fehlgeschlagenes Indexbuffer-Map gibt den bereits gemappten Vertexbuffer wieder frei. Das Original unter `.deps/` bleibt unverändert; die erzeugte Datei liegt unter `build/`. Der Fehlertest provoziert ausschließlich am eigenen D3D-Device eine ungültige Texturbreite und ein unzulässiges Read-Map am eigenen Write-only-Indexbuffer; er prüft Fehlerweitergabe, Freigabe und anschließende Erholung. Er führt keinen Device-Reset oder systemweiten GPU-Fehler aus.

Der eigene unsichtbare Testprozess eignet sich für IPC- und Pipelineprüfungen:

```powershell
./native-overlay/build/CompanionOverlayInjector.exe --hidden --fixture --mrt
./native-overlay/build/CompanionOverlayInjector.exe --hidden --fixture --mrt --uav
./native-overlay/build/CompanionNativeInjector.exe --harness --hidden --fixture --mrt
./native-overlay/build/CompanionNativeInjector.exe --harness --hidden --fixture --mrt --native-stop
```

Für die sichtbare Vollbildprüfung ausschließlich am eigenen Harness:

```powershell
./native-overlay/build/CompanionOverlayInjector.exe --fullscreen --fixture --mrt
./native-overlay/build/CompanionNativeInjector.exe --harness --fullscreen --fixture --mrt --long
./native-overlay/build/CompanionNativeInjector.exe --harness --fullscreen --fixture --mrt --long --recreate
```

Der Harness beendet sich nach zwölf Sekunden; `--long` verlängert auf sechzig. Escape beendet ihn, F11 schaltet seinen eigenen DXGI-Vollbildzustand um. Vollbild verwendet den aktuellen Monitormodus und wartet auf normalen Vordergrundfokus. Falls Windows den initialen Fokus ablehnt, genügt ein normaler Klick auf seinen Taskleistenbutton. Es werden keine Foreground-Locks umgangen. Nie erreichtes Vollbild führt zu Exit 9 und einem klaren `pendingCapture`-Beleg. `--fixture` aktiviert ausdrücklich künstliche **TEST**-Daten über eine separate, auf seine eigene PID begrenzte Pipe. `--fixture-reconnect` trennt diese nach acht Paketen einmal für den Erholungstest. Die Fixture behält ihre Epoch und steigende Sequenz beim Reconnect. Ohne die Fixtureoption kommen Daten ausschließlich aus dem Companion-Protokoll.

`hook-frame.bmp` liest einmalig den eigenen Backbuffer **nach** der Overlayzeichnung zurück. `hook-frame.json` enthält PID, Zeitpunkt, Hook-Framezahl, Karten-/Markerzahl und den von DXGI gemeldeten Vollbildzustand. `harness-state.json` prüft die unveränderten Render-Targets sowie bei `--uav` die View und ihren Counter. `native-overlay.log` enthält nur technische Zustände. Der GPU-Readback und die Dateiausgabe sind Harness-Diagnose und gehören nicht in einen späteren Spielrenderer. Ein Backbufferbild belegt die Zeichnung; die tatsächliche Bildschirmausgabe muss zusätzlich sichtbar geprüft werden. `GetFullscreenState` allein unterscheidet nicht alle Windows-Fullscreen-Optimierungen.

Beim Native-Adapter liegt der Readback ausschließlich im exportierten `CaptureNativeHarnessFrame` der eigenen Test-EXE. Er erzeugt `native-frame.bmp/json` nur bei tatsächlich erreichtem Vollbild und drei Kartenmarkern plus einem Timer. `--recreate` ersetzt vier Sekunden nach dem ersten Vollbild Device und Swapchain am selben HWND; `native-frame-generation-1/2.bmp/json` sichern die beiden tatsächlichen Renderbelege. `--native-stop` prüft zweimaliges Stoppen mit unverändertem Erfolgscode. Der Adapter löst den Capture-Callback nur im geprüften Harness-Modus auf. Der League-Pfad ruft ihn nicht auf und enthält keinen Frame-Readback. `native-product.log` wird ausschließlich außerhalb Present geschrieben; es enthält nur Zähler und Fehlercodes.

## Expliziter Spieladapter

Der League-Pfad ist implementiert, auf dem geprüften System jedoch blockiert.
Die folgende Syntax beschreibt die ausdrücklich geprüfte Diagnoseschnittstelle,
keine erfolgreich abgenommene League-Funktion. PID und EXE-Identität gehören
immer zur unmittelbar verifizierten Partie:

```powershell
./native-overlay/build/CompanionNativeInjector.exe --league --pid 12345 --exe 'C:\Riot Games\League of Legends\Game\League of Legends.exe' --sha256 F6FD49D6FB21C6CEC23E329CA8A9A7C0809393CB950DAF29CA62CF60A08455C6
```

Der Hash gehört zur am 10.10.2026 lesend verifizierten Version `16.20.824.8524` mit gültiger Riot-Signatur. Er ist kein allgemeiner Hash für spätere Updates. Der Injector prüft x64, den tatsächlichen Prozess-Imagepfad, Volume/File-ID, SHA-256 und Prozessstartzeit; die DLL prüft dieselbe Bindung erneut sowie den Besitzer des Ziel-HWND. Es gibt keinen beliebigen DLL-Pfad, keine beliebigen Prozesse und keinen automatischen PID-Scan. Der Spielmodus kann keine Harness-Fixture aktivieren. Es wird kein Debugprivileg angefordert und kein Spielprozess beendet.

Der erste `OpenProcess` verwendet die für [CreateRemoteThread dokumentierten Rechte](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createremotethread): `CREATE_THREAD`, `QUERY_INFORMATION`, `VM_OPERATION`, `VM_WRITE`, `VM_READ`, ergänzt um `SYNCHRONIZE` für die begrenzten Wartezeiten. Der eigene Harness verwendet für die Injection exakt dieselbe Maske. Das `VM_READ`-Rechtebit löst keinen Spieldaten-Leseaufruf aus; `ReadProcessMemory` wird nicht verwendet. Ein verweigerter Zugriff führt zu keinem Versuch mit erweiterten Rechten. Fehlerausgaben nennen API-Phase und WinError; daraus allein wird keine Riot-Ursache abgeleitet.

Zum Stoppen dient derselbe ausdrücklich geprüfte Zielaufruf mit zusätzlichem `--stop`. Stop deaktiviert die beiden Hooks, wartet außerhalb der Hooks auf laufende Callbacks und beendet Reader/Worker. DLL, Core und Trampoline bleiben bis zum normalen Prozessende geladen. Ein `FreeLibrary`-Hot-Unload ist nicht vorgesehen.

### Ergebnis des einzigen League-Versuchs

Der Versuch erfolgte am 10.10.2026 um 18:33:55 UTC in einer frischen Solo-Custom-Partie mit Zac,
Queue 3270, `isCustom=true`, einem Spieler, Game-ID 8009571193, PID 62456 und
HWND 18682280. DLL `2DF56AB5…` und Injector
`C2FAAA4C46A176D0AE0E05953F473230E305A98E44072C474E7D586FCF3FE970`
entsprachen dem geprüften Stand. `%TEMP%/companion-native-league-probe.log`
enthält den Ablauf und folgende Ausgabe mit Exitcode 4:

```text
native League operation stage=module-enumeration WinError=5 (DLL remains resident after stop)
```

`OpenProcess` war erfolgreich; danach wurde ein Zugriff im Abschnitt
`module-enumeration` verweigert. Das Stage-Label wird bei mehreren Aufrufen
von `module_base` verwendet, sowohl vor als auch nach dem möglichen
`LoadLibraryW`-Aufruf sowie bei der Exportauflösung. Das vorliegende Log
lokalisiert den konkreten Teilaufruf nicht eindeutig und beweist weder
DLL-Laden noch dessen Ausbleiben. Hookstart und native Ausgabe wurden nicht
bestätigt. Der Konsolenzusatz zur residenten DLL beschreibt das allgemeine
Stopverhalten und ist kein Laufzeitnachweis einer geladenen DLL.
Es gab keinen zweiten Versuch und keine Erweiterung der Rechte. Der externe
Build-27-Renderer zeigte anschließend weiterhin Zac-Badges B/C/S im
Borderless-Modus; der eigene Fullscreen-Harness bleibt ein getrennter Nachweis.

Riot blockiert laut der [aktuellen Mitteilung](https://support.riotgames.com/en-us/riot/performance/game-memory-access-removed-for-third-party-apps)
seit dem 6. Oktober 2026 Spielspeicherzugriffe unbekannter Anwendungen.
Die Regel passt zur beobachteten Zugriffsverweigerung; der Fehlercode allein
beweist ihre konkrete Ursache nicht. Dieser Prototyp beansprucht keine
Riot-Freigabe. Der normale API-Versuch endete bei `AccessDenied`; es gibt keinen
Ausweichpfad oder Eingriff in Vanguard.

## Pipelinegrenzen

ImGui sichert die von seinem DX11-Backend geänderten üblichen Renderzustände. Der Native-Adapter erhält zusätzlich alle acht Render-Targets, den Depth-Stencil-Target, Geometry-/Hull-/Domain-/Compute-Shader samt Klasseninstanzen und die Host-Predication. Geometry-Shader wird vor ImGui auf null gesetzt, weil das gepinnte Backend seine gesicherten GS-Klasseninstanzen nicht freigibt; der Adapter stellt den eigenen vollständigen Zustand anschließend mit ausgeglichenen COM-Referenzen wieder her. Predication ist während des eigenen Draws deaktiviert und wird danach exakt wiederhergestellt. Zusätzliche Backbuffer-/RTV-Referenzen existieren nur innerhalb eines Frames. Present verwendet `try_lock`; ein Resizezähler sperrt neue Draws, während Resizethreads nur auf einen bereits laufenden eigenen Draw warten. Kein eigener Lock bleibt über dem Original-Resizeaufruf gehalten; dessen HRESULT bleibt unverändert.

Fonts, Shader und Fonttextur werden im Worker vorbereitet. JSON wird im Reader verarbeitet und als unveränderlicher Snapshot veröffentlicht. Device-Removed/Reset und neue Swapchain-Cookies verwerfen den alten GPU-Kontext; alte Vorbereitungsergebnisse dürfen nicht eine neue Anforderung ersetzen. Der aktuelle Pfad unterstützt FL11_0, threadfähige D3D11-Devices und einfache RGBA/BGRA-Backbuffer ohne MSAA. Bei OM-UAVs und Backbuffer-SRV/UAV-Kollisionen wird sicher ausgelassen. Single-Threaded-Devices, HDR/MSAA, `Present1` und DX12 sind zunächst nicht unterstützt. Direkt rekursiver Resize während eines eigenen Draws wird erkannt und deaktiviert den Renderer; dieser ungewöhnliche Hostpfad ist kein zugesicherter Betriebsfall.

## Datenkanal

Der Client öffnet `\\.\pipe\LoLCompanion.NativeOverlay.<CurrentUserSID>` ausschließlich mit `GENERIC_READ` und eingeschränkter Server-Impersonation. Er liest weder League-Speicher noch andere Prozesse. Der Backendserver ist für die ACL nur des aktuellen Benutzers und `PIPE_REJECT_REMOTE_CLIENTS` zuständig. Er wird nur erstellt, wenn die App mit `COMPANION_NATIVE_BRIDGE=1` (exakt `1`) gestartet wurde; ohne diese Variable läuft kein Server auf dieser Pipe. Die Harness-Fixture ergänzt `.Harness.<eigenePID>` und erstellt selbst dieselbe enge Benutzer-ACL; diese Fixture-Pipes erstellt der Harness selbst und brauchen die Variable nicht. SID und Pipename werden nicht geloggt.

UTF-8-JSON, genau eine Nachricht pro LF-Zeile, höchstens 65.536 Bytes einschließlich LF, maximale JSON-Verschachtelung 64. Kein HTML-, Script- oder Befehlskanal. Unvollständige Zeilen werden beim Disconnect verworfen. Die Felder sind `protocol:1`, `type:"snapshot"`, `backendEpoch`, `sequence`, `sentAtUnixMs`, `overlayControl:{enabled,revision}`, die unveränderte `augmentSelection` und optional `minimapFrame`.

Transportalter ist auf 1.200 ms begrenzt; mehr als 100 ms Zukunft wird abgelehnt. Revisionen und Generationen dürfen nicht zurücklaufen. Master-Aus löscht alle Primitiven und sperrt die bisherige Auswahlgeneration auch bei einem Reconnect derselben Backend-Epoch. Eine neue Backend-Epoch ist nur nach einer neuen Pipeverbindung zulässig. Wiederholte Beobachtungssequenzen verlängern die Kartenfrist nicht. Originale Quellenzeiten, Schema 3, Patch, Champion-/Moduspopulation, Quellen-URL und Quellen-TTL werden beim Zeichnen erneut geprüft. Unbewertete Karten zeigen einen Strich.

Timer haben eine separate Evidenzbindung aus Partie, Session, beobachtetem Zeitpunkt und physischen Desktop-Clientgrenzen. Es sind höchstens 32 Marker mit jeweils 16 Unicodezeichen ohne Steuerzeichen erlaubt. Gleiche Timer-Evidenz verlängert ihre 1.200-ms-Frist nicht. Kartenrevisionen unterdrücken Timerupdates nicht. Fehlendes/null `minimapFrame` entfernt Timer. Beide Primitivearten müssen zur tatsächlichen eigenen Clientgeometrie passen. Karten werden vom Capture-Raum in den Backbuffer projiziert, Desktop-Timer über Clientursprung und physischen Clientmaßstab. Negative Monitorursprünge sind unterstützt.

## Quellen und Lizenzen

Es wurde kein proprietärer Blitz-, OP.GG- oder U.GG-Code übernommen. Die untersuchten Provider zeigen, warum Desktopfenster und native Present-Renderer getrennt behandelt werden müssen; die lokalen Belege stehen unter `docs/research/overlays/`, insbesondere `augment-blitz-deep-dive.md` und `ugg.md`. Dieser Adapter ist eine eigene Implementierung auf öffentlichen Schnittstellen.

- [MinHook 1.3.4](https://github.com/TsudaKageyu/minhook/releases/tag/v1.3.4), BSD-2-Clause plus HDE-Lizenz; vollständige Hinweise in `licenses/MinHook.txt`.
- [Dear ImGui 1.91.9b](https://github.com/ocornut/imgui/tree/v1.91.9b), MIT; `licenses/DearImGui.txt`.
- [nlohmann/json 3.12.0](https://github.com/nlohmann/json/tree/v3.12.0), MIT; `licenses/nlohmann-json.txt`.
- Microsoft: [DXGI Present](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-present), [SetFullscreenState](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-setfullscreenstate), [OM-Ressourcenbindung](https://learn.microsoft.com/en-us/windows/win32/api/d3d11/nf-d3d11-id3d11devicecontext-omsetrendertargetsandunorderedaccessviews).
