> Archived 2026-10-19. Paths and commands in this document describe an older repository layout.

# Performance- & Stabilitäts-Audit — LoL Companion

**Datum:** 2026-09-24 · **Audit-Umfang:** statische Vollanalyse Backend + Frontend + Mess-Lücken
**Stand:** `main` @ `e859d4d` („fix: restore item data and consolidate profile statistics“), remote `origin = https://github.com/ZepiGit/Companion.git`
**Lokale Änderungen (unverändert gelassen):** untracked `archive/repair-evidence/` (Reparatur-Logs/HTML-Proben vom 23.09.), untracked `src-tauri/src/fixtures/provider-blitz-mayhem-source-context.json` (wird von **keinem** Test/Code referenziert — reines Überbleibsel). Keine modifizierten tracked Dateien. Nichts überschrieben, nichts committet, nichts gepusht.

**Auftrag:** minimaler CPU-/GPU-/RAM-Verbrauch, wenig Komplexität, maximale Stabilität — ohne Änderung von Funktionen, UI, Interaktionen, Datenqualität oder Aktualität. Nur Audit, keine Implementierung.

---

## 1. Architekturüberblick

```
Tauri 2 (Windows, Rust)                    Vanilla-JS-Frontend (kein Bundler)
┌─────────────────────────────┐            ┌──────────────────────────────────┐
│ main::setup — 5 Dauersysteme│   Events   │ 3 WebViews: main / overlay /     │
│  · storage-init (blocking)  │ ─────────► │   loadscreen (eigene ENTRYPOINTS)│
│  · game_watcher::run        │            │ storage.js = Bootloader +        │
│     ├ data_dragon::load     │  status    │ AppStorage (SQLite-Spiegel)      │
│     ├ poll_live_client 1Hz  │  summoner  │ tab-router toggelt nur CSS       │
│     └ lcu_lifecycle (WS)    │  gameflow  │                                  │
│  · hold_keys (OS-Thread)    │  champ-    │ main.js 7225 Zeilen: Live-Tabs,  │
│  · augment_overlay::        │  select    │ Draft, Profil, Trends, Mayhem    │
│    spawn_observer (4Hz aktiv│  live      │ overlay.js: Gold/Timer/Badges    │
│    im Arena/Mayhem-Draft)   │  loading-  │ loadscreen.js: natives Fenster   │
│  · win_overlay: Foreground- │  screen …  │ pet.js: rAF-Animation (Opt-out)  │
│    Hook + 1Hz-Reassert      │            │                                  │
└─────────────────────────────┘            └──────────────────────────────────┘
        ▲ LCU REST/WS + Live-Client (127.0.0.1, read-only)     │ invoke() (Commands)
        ▼ Provider (op.gg, blitz.gg, mobalytics, lolalytics,   ▼ SQLite state.sqlite3
          probuildstats) + Riot-Web-API (optional)               + rec_cache.json
```

- **Bewusst getrennte Zustandsschichten** (state.rs Feld-Mutexes, settings.json, SQLite) sind durchgehend respektiert; die Generation/Revision-Muster in `loadscreen_manager` und `augment_selection` sind sauber.
- Der Beobachter-Thread für Augment-Karten nutzt Windows.Graphics.Capture + D3D11 + lokale WinRT-OCR (kein GDI, keine Cloud).
- Schließen des Hauptfensters = `app.exit(0)`; alle Loops enden mit dem Prozess.

## 2. Prüfungsumfang & Methodik

Modulweise mit Abdeckungsliste, vier parallele Read-only-Analysen (Backend-Core, Augment-Subsystem, Frontend, Daten-Pipeline) + eigene Erstprüfung der Orchestratoren (`main.rs`, `game_watcher.rs`, `lcu_client.rs`, `live_client.rs`, `loadscreen_manager.rs`, `hold_keys.rs`, `win_overlay.rs`, `augment_overlay.rs`, `augment_capture.rs`, `storage.rs`, `recommendations.rs`, `match_history.rs`, `local_http.rs`, `updates.rs`) und jedes übernommenen Befunds am tatsächlichen Code. Die jüngsten drei Commits (Augment-Serie baaf05b → e504353 → e859d4d) wurden vollständig in die Modulprüfung integriert, aber der Audit deckt die Gesamtcodebasis, nicht nur Diffs.

**Konfidenzstufen:** `statisch` = am Code belegt (Auswirkung teils rechnerisch hergeleitet); `gemessen` = hier ausgeführte Gates/Größen; keine Laufzeit-CPU/GPU/RAM-Messung (kein laufender League-Client in dieser Umgebung — Lücke siehe §5).

### Ausgeführte Gates / Baselines (gemessen, 2026-09-24)

| Gate | Ergebnis |
|---|---|
| `npm test` (node --check + 354 node:test) | ✅ 354/354 pass, ~14 s |
| `cargo check --all-targets --all-features` (MSVC) | ✅ clean, 23 s |
| `cargo clippy --all-targets --all-features -- -D warnings` | ✅ clean |
| `cargo fmt --all -- --check` | ✅ clean |
| `cargo test --all-targets --all-features` | ✅ 358 pass / 0 fail / 18 ignored (Provider-Netzwerktests) |
| `npm run test:hmr` | ✅ (HTML 221 ms / JS-Restore 263 ms; Repo-Quellen restauriert) |
| `npm audit --omit=dev` | ✅ 0 vulnerabilities |
| `npm run test:ui` (Playwright Live Suite) | ✅ 128/128 passed (4,3 min) |

Hinweis: `cargo +stable-x86_64-pc-windows-gnu check` aus Git Bash scheitert hier in `tauri-winres`/`windres` (Ressourcen-Kompilierung, plausibel wegen Leerzeichen im Ordnerpfad `Companion - Kopie`); die MSVC-Default-Toolchain läuft ohne die Git-Bash-link.exe-Kollision durch, weil `check` nicht linkt. Für echte Builds bleibt die CLAUDE.md-Anleitung maßgeblich.
`src-tauri/target` belegt lokal 13 GB (nur Build-Artefakte, git-ignored — kein Produktbefund, ggf. Hinweis für Festplatte).

---

## 3. Befunde

Priorisierung: **P1** = klar belegter, wiederkehrender Verbrauch/Stabilitätsgewinn mit kleinem Risikorahmen · **P2** = belegter Gewinn, moderater Aufwand/Risiko · **P3** = real, aber klein, selten oder Randfall. Jeder Befund wurde von mir am Code verifiziert (Sichter oder direkter Read); „Konfidenz“ beschreibt die Auswirkungsgröße.

### P1

**P1-1 · Augment-Capture: neue GPU-Staging-Textur + synchrones Readback bei jedem 250-ms-Tick**
- **Datei:** `src-tauri/src/augment_capture.rs:301-344` (Aufrufer `augment_overlay.rs:731-760`)
- **Auslöser:** Augment-Overlay aktiv + Arena-/Mayhem-Partie im Vordergrund → `Vision::capture.latest(roi)` je Tick.
- **Ursache:** `copy_region` erzeugt pro Aufruf `CreateTexture2D(D3D11_USAGE_STAGING)`, `CopySubresourceRegion`, `Map(D3D11_MAP_READ)` und packt einen neuen `Vec<u8>`; nichts davon wird wiederverwendet.
- **Beleg:**
  ```rust
  desc.Usage = D3D11_USAGE_STAGING;
  desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
  self.device.CreateTexture2D(&desc, None, Some(&mut staging))?;
  self.context.CopySubregionRegion(...); self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
  packed_bgra(data, region.width as usize, region.height as usize, mapped.RowPitch as usize)
  ```
- **Auswirkung:** Rechnerisch bei 1080p ROI 1152×626 ≈ 2,75 MiB/Frame → ≈ 11 MiB/s CPU-Kopie + GPU-Allokatorlast (4 Hz); Treiber-Allokationen pro Tick. Konfidenz: statisch hoch (Kosten rechnerisch, nicht gemessen).
- **Minimalinvasive Lösung:** Staging-Textur und gepackten Host-Puffer in `Capture`/`Vision` pro Geometrie cachen, nur bei Größenwechsel neu anlegen; Map/Unmap/Close-Lebensdauer unverändert.

**P1-2 · Augment-Vision: vollflächiger ROI-Scan + Flood-Fill je Tick, auch ohne sichtbare Karten**
- **Datei:** `src-tauri/src/augment_vision.rs:116-159` (Aufrufer `augment_overlay.rs:760-775`)
- **Auslöser:** jeder neue Capture-Frame während der **gesamten** Augment-Modus-Partie (nicht nur im Draft).
- **Ursache:** pro Tick neue `vec![false; total]`-Maske, vollständige Helligkeitsschleife über alle Pixel, Flood-Fill-Stack neu.
- **Beleg:** `let mut mask = vec![false; total]; for y in 0..height { for x in 0..width { … mask[...] = … > 135; } }`
- **Auswirkung:** ~0,72 Mio. Pixel-Prüfungen/Tick (~2,9 Mio./s bei 1080p) + Maske/Stack-Allokationen, in einer Spielphase, in der die drei Karten meist gar nicht sichtbar sind. Konfidenz: statisch hoch, Laufzeit nicht gemessen.
- **Minimalinvasive Lösung:** Maske/Stack/Kandidaten-Vektoren an Geometrie gebunden wiederverwenden (reine Pufferwiederverwendung, Verhalten identisch); eine Sichtung nur bei verlässlicher Draft-Evidenz zu drosseln wäre Verhaltensänderung → nur optional nach Messung.

**P1-3 · Capture-Sitzung bleibt die ganze Partie bestehen, auch nach Alt-Tab**
- **Datei:** `src-tauri/src/augment_overlay.rs:676-685, 737-744`; `augment_capture.rs:192-205` (Drop korrekt)
- **Auslöser:** Augments aktiv, Partie läuft, League verliert Fokus — `tick()` steigt nur aus (`is_foreground` → `hide`), `vision_slot` bleibt offen.
- **Beleg:** `if !capture::is_foreground(window) { hide(...); return Ok(()); }` — kein `*vision_slot = None`.
- **Auswirkung:** Frame-Pool (2 BGRA-Frames, 1080p ≈ 15,8 MiB GPU) + Capture-Session bleiben aktiv und erfassen das Spielfenster weiter, obwohl nichts analysiert wird. Konfidenz: statisch hoch zur Lebensdauer; GPU-Last hypothetisch.
- **Minimalinvasive Lösung:** `Vision` beim Foreground-Verlust schließen und bei Rückkehr neu starten (Neustartkosten nur einmal pro Alt-Tab); Reroll-/Evidenzfristen bleiben unberührt, solange der Wiedereinstieg vor der 1,2-s-Frist erfolgt.

**P1-4 · `renderLiveMatchups()` baut Matchup-Zeilen + Champion-Icons bei jedem 1-Hz-Live-Tick neu — ohne Tab-Gating**
- **Datei:** `ui/main.js:6074-6078` (Handler), `3459-3470` (Renderer), `3434-3457` (`mountMatchupsCard`/`fillMatchupSide`); Kontrast: `ui/main.js:6090` (`renderLiveMayhem` ist mit `liveTabVisible()` gegated)
- **Auslöser:** jedes `live`-Event während einer Partie — auch wenn der Nutzer auf Champions/Profil/Einstellungen steht und sich die Matchup-Daten nicht geändert haben.
- **Ursache:** der Live-Handler ruft `renderLiveMatchups()` bedingungslos; der Renderer prüft nur `inGame`/`syn`/`recElementOn`, nicht `liveTabVisible()` und keine Änderungs-Signatur; `fillMatchupSide` leert Container (`textContent = ""`) und baut `el()`/`imgEl()`-Ketten neu.
- **Beleg:**
  ```js
  listen("live", (e) => { const p = e.payload; lastLive = p; renderLiveMatchups(); … });
  // renderLiveMatchups(): if ((activeMatchContext && mode!=="RIFT") || (!lastLive?.inGame && !draftOpen) || !syn || !recElementOn("matchups")) { … return; }
  //   → mountMatchupsCard → fillMatchupSide → host.textContent=""; el()/imgEl() je Zeile
  ```
- **Auswirkung:** DOM-/Bild-Element-Allokationen + Style-/Layout-/Decode-Arbeit jede Sekunde über bis zu 45+ Minuten Spielzeit — der größte eindeutig vermeidbare Frontend-Verbrauch. Kein zusätzlicher IPC. Konfidenz: statisch hoch.
- **Minimalinvasive Lösung:** (a) wie `renderLiveMayhem` hinter `liveTabVisible()` gate (mit Re-Render bei Tab-Rückkehr — `tab-router.js` hat dafür bereits das Muster), (b) zusätzlich stabile Signatur über Matchup-Daten + Rolle + Sprache; Render nur bei Änderung. `setDashboardCardRuntimeVisible("live-matchups", …)`-Verhalten erhalten.

### P2

**P2-1 · storage.rs nutzt poison-anfälliges `lock().map_err` statt `lock_recover()` (Konventionsverstoß)**
- **Datei:** `src-tauri/src/storage.rs:246-253` (`with_connection`), `:264-269` (`install`), `:316-338` (`set_and_notify`), `:344-359` (`remove_and_notify`)
- **Auslöser:** ein Panic in beliebiger Closure, die den Connection-Guard hält (z. B. Migration/Bulk-Insert-Bug).
- **Ursache:** nach Poisoning bleibt `self.connection.lock().map_err(…)?` dauerhaft fehlerhaft → **alle** Storage-Commands (App-State, Historie, Timelines) schlagen bis zum Neustart fehl. CLAUDE.md-Konvention: `lock_recover()`.
- **Beleg:** `let guard = self.connection.lock().map_err(|e| e.to_string())?;` (alle produktiven Zugriffspfade)
- **Auswirkung:** Vollausfall des lokalen Speichers nach einem einzelnen Panik-Zyklus. Wahrscheinlichkeit gering, Schaden groß. Konfidenz: statisch.
- **Minimalinvasive Lösung:** `LockExt::lock_recover()` an allen Connection-Zugriffen; DB-Fehlerbehandlung unverändert. Regressionstest: `with_connection(|_| panic!())` → anschließender Aufruf muss normal funktionieren.

**P2-2 · Match-History-Detail-Backfill fragt bis zu 25 dauerhaft nicht verfügbare Partien bei jedem Sync erneut**
- **Datei:** `src-tauri/src/match_history.rs:809-839` (`detail_backfill_candidates`), `:841-925` (Sync-Loop); Auslöser-Kette `game_watcher.rs:776-793` (EndOfGame: 3 gestaffelte Syncs) + `emit_summoner` (jeder Connect) + Sync-Button.
- **Auslöser:** historische Partien, deren Detail-Endpunkt `None` liefert (zu alt) oder Detail ohne `participants` zurückgibt.
- **Ursache:** beide Fälle `continue`n ohne Beobachtung — der Kandidat bleibt in der SQL-Auswahl (`participants < 2` bzw. `profile_icon_id IS NULL`) und wird bei jedem Sync wieder angefragt. Der vorhandene Sentinel-0 deckt nur „erfolgreich gelesen, kein Icon“ ab.
- **Beleg:** `let Some(detail) = …lcu_fetch(...).await else { continue; };` / `if !has_participants { continue; }`
- **Auswirkung:** bis zu 25 redundante LCU-Requests pro Sync-Lauf, bei jedem Client-Connect und bis zu 3× nach jedem Spielende — unnötige Last auf dem LCU (read-only, aber vermeidbar). Konfidenz: statisch für die Wiederholung; Häufigkeit hängt von Historienlage ab.
- **Minimalinvasive Lösung:** prozesslokale In-Memory-Beobachtung `game_id → last_failed_at` (kein Schema-Eingriff, kein Datenverlust); Wiederholung erst nach Cooling-Fenster (z. B. 24 h). Konvergenzverhalten (Connect/EOG/Button) unverändert.

**P2-3 · In-Game-Reassert pro Sekunde: bedingungsloser Topmost-Toggle + Härtung + Loadscreen-Sync**
- **Datei:** `src-tauri/src/win_overlay.rs:240-284` (`on_league_foreground`), Aufrufkette `live_client.rs` (1-Hz-Tick) → `reassert_and_check` (`win_overlay.rs:408-424`)
- **Auslöser:** laufende Partie mit LoL im Vordergrund.
- **Ursache:** der Sekunden-Poll behandelt jeden Tick wie einen Foreground-Wechsel: `run_on_main_thread` → `set_always_on_top(false)`/`(true)` + `reassert_hardening` + `loadscreen_manager::sync_window` (weiterer Main-Thread-Einreihvorgang), ohne Prüfung, ob sich seit dem letzten Reassert etwas geändert hat.
- **Beleg:** `let _ = w.set_always_on_top(false); let _ = w.set_always_on_top(true); reassert_hardening(&handle); … crate::loadscreen_manager::sync_window(app);`
- **Auswirkung:** Window-Style-Mutationen (tao schreibt Ex-Styles neu) + Kompositionsimpulse ~1×/s über die ganze Partie; jedes davon ist klein, summiert aber konstant im UI-Thread. Konfidenz: statisch hoch zur Häufigkeit; UI-/GPU-Kosten nicht gemessen.
- **Minimalinvasive Lösung:** Reassert-Flanke beibehalten (Hook + erster Poll-Tick nach Wechsel), periodische Wiederholung nur bei erkannter Änderung (Sichtbarkeit/Geometrie) oder deutlich seltenerem Kontrolltakt. **Vorsicht:** robustester Befund im Stapel — manuelle Testmatrix (Windowed/Borderless/Exclusive-Fullscreen, Alt-Tab während Draft/In-Game) ist Pflicht, bevor das geändert wird.

**P2-4 · Loadscreen-Fenster wird während der Ladephase bis zu ~9×/s nicht-idempotent neu positioniert**
- **Datei:** `src-tauri/src/loadscreen_manager.rs:117-141` (`sync_window`), `:143-160` (`show_loadscreen`), `:342-385` (`supervise`, 200 ms) + `src-tauri/src/live_client.rs:50-55` (250 ms bei `game_time<=0`) + `win_overlay.rs:283` (aus `on_league_foreground`)
- **Auslöser:** Ladephase (Loading-Screen sichtbar).
- **Ursache:** `show_loadscreen` setzt bei **jedem** Aufruf `set_position`/`set_size`/`set_ignore_cursor_events`/`set_always_on_top` neu; nur `w.show()` ist idempotent. Drei Aufrufquellen (200-ms-Supervisor, 250-ms-Live-Poll, 1-Hz-Reassert) stapeln sich → ~9 UI-Thread-Durchläufe/s.
- **Beleg:** `let _ = w.set_position(…); let _ = w.set_size(…); let _ = w.set_ignore_cursor_events(true); if !w.is_visible()… { w.show() } let _ = w.set_always_on_top(true);`
- **Auswirkung:** redundante Fenster-/Kompositionsarbeit während des Ladens; gleichzeitige Beobachtung der Windows-Positionierung kann Mikro-Ruckler im sichtbaren Overlay erzeugen. Konfidenz: statisch.
- **Minimalinvasive Lösung:** letzten angewandten Zustand (Bounds + Sichtbarkeit) auf dem UI-Thread cachen und No-ops überspringen; die 200-ms-Erkennung für echte Spielfenster-Resizes bleibt erhalten.

**P2-5 · RecCache: komplette Cache-Map serialisieren + synchron schreiben bei **jedem** `cache_put`, keine Laufzeit-Eviction**
- **Datei:** `src-tauri/src/recommendations.rs:92-113` (`persist`), `:373-376` (`cache_put`), `:67-90` (nur Startup-Filter, kein Cap)
- **Auslöser:** jeder erfolgreiche Provider-Fetch (Builds, Trends, Tier-Listen, Probuilds, Mayhem-Championseite).
- **Ursache:** `cache_put → insert → persist()`; `persist` serialisiert die gesamte Map und `std::fs::write` überschreibt die Datei non-atomar; abgelaufene Einträge fliegen nur beim nächsten Start raus.
- **Beleg:** `let snapshot = { let map = self.map.lock_recover(); serde_json::to_string(&*map) }; if let Ok(s) = snapshot { let _ = std::fs::write(path, s); }`
- **Auswirkung:** O(Map)-CPU + Disk-Write pro Fetch; Datei wächst innerhalb der Session; non-atomarer Write kann bei Crash die Cache-Datei kappen (Selbstheilung beim Start, aber unnötig). Konfidenz: statisch.
- **Minimalinvasive Lösung:** persist koaleszieren (Dirty-Flag, Schreiben zeitvers/geballt) + abgelaufene Einträge vor Snapshot verwerfen + atomarer Ersatz (temp + rename). TTL-/Frische-Verträge bleiben exakt gleich.

**P2-6 · Frontend: Session-Caches für Match-Details/Timelines ohne Begrenzung; V5-`null` wird dauerhaft gecacht**
- **Datei:** `ui/main.js:912-924` (`timelineCache`), `:925-931` (`timelineV5Cache` — `.catch(() => null)` **wird** gespeichert), `ui/profile-view.js:524-526, 839-845` (`matchDetailCache`)
- **Auslöser:** viele unterschiedliche Match-Details in einer langen App-Sitzung öffnen.
- **Ursache:** drei `Map`-Caches ohne Eviction; In-flight-Dedup ist das Ziel, Wachstum der Nebeneffekt.
- **Beleg:** `const timelineV5Cache = new Map(); … const promise = invoke(...).catch(() => null); timelineV5Cache.set(gameId, promise);`
- **Auswirkung:** RAM proportional zu geöffneten Details (Timeline-Payloads sind die größten Objekte der App); fehlgeschlagene V5-Timelines bleiben für immer `null`. Konfidenz: statisch.
- **Minimalinvasive Lösung:** einfacher LRU-Cap (z. B. 50 Einträge) unter Erhalt der Promise-Dedup; `null`-Caching unverändert lassen (TTL wäre Datenaktualitätsänderung → nur optional mit Nutzerentscheid).

**P2-7 · Pet: MutationObserver vermisst bei fremden UI-Mutationen das ganze Hauptfenster — auch wenn der Begleiter aus ist oder eine Partie läuft**
- **Datei:** `ui/pet.js:901-918` (Observer `subtree/childList/characterData/attributes` über `document.body`), `:833-864` (`rebuild → measure`), `:183-229` (`measure`: DOM-Walk + `getComputedStyle` + `Range.getClientRects`), `:266-272` (`buildGrid`: vier TypedArrays ~0,34 MiB je Rebuild bei 1080×720)
- **Auslöser:** jeder Render-Burst der App (Gold-Ticks, Profil-Updates, Toasts…) im sichtbaren Hauptfenster; `paused` short-circuited nur `document.hidden`.
- **Ursache:** `rebuild()` prüft vor `measure()` weder `matchActive` noch `S.on`/`mode()==="off"`; der 120-ms-Debounce begrenzt, eliminiert aber nicht.
- **Beleg:** `function rebuild(why, opts = {}) { if (paused) return; … const wasBg = …; measure(); … }` — kein Mode-Gate.
- **Auswirkung:** forcierte Layout-/Style-Berechnungen + Raster-Neuallokationen in Spitzenzeiten (während Partien, in denen der Pet ohnehin „off“ ist). Konfidenz: statisch hoch zur Allokation; Häufigkeit abhängig von UI-Aktivität.
- **Minimalinvasive Lösung:** in `rebuild` bei `mode()==="off"` nur den Off-Zustand sichern (kein `measure()`), vollständige Vermessung über den bestehenden `applyMotion→start()`-Pfad bei Reaktivierung erzwingen. Kollisionssicherheit bei Übergängen durch bestehende Tests (`pet-bond.spec.js`, `pet-curiosity.test.mjs`, `ui/tests/*`) + manuellen Check absichern.

**P2-8 · Augment-Snapshot-Kaskade: 4 Hz Event an 2 Webviews + Overlay fragt je Snapshot Fensterposition/DPI via 2 IPC nach**
- **Datei:** `src-tauri/src/augment_overlay.rs:231-241, 814-821` (Emit je Tick bei sichtbaren Karten); `ui/overlay.js:755-771` (`refreshOverlayOrigin`: `innerPosition()` + `scaleFactor()`), `:830-845` (`augmentSelection.onChange(() => … refreshOverlayOrigin())`)
- **Auslöser:** sichtbare Augment-Karten (auch geometrisch/inhaltlich unverändert).
- **Ursache:** der Overlay-Origin hängt von Move/Resize/DPI ab, wird aber pro Snapshot (4 Hz) neu erfragt; beide Consumer kopieren Snapshots zusätzlich per `JSON.parse(JSON.stringify(…))`.
- **Beleg:** `const [position, scale] = await Promise.all([win?.innerPosition?.(), win?.scaleFactor?.()]);`
- **Auswirkung:** bis zu ~8 Fenster-IPC/s + Serialisierung während des Arena-Drafts. Badges selbst haben bereits `lastBadgeSig` — nur der Origin-Pfad ist unkritisch vermeidbar. Konfidenz: statisch.
- **Minimalinvasive Lösung:** `refreshOverlayOrigin` an Move/Resize/DPI-Events + erstmaliges Anzeigen koppeln; Snapshot-Kadenz NICHT dedupen (1,2-s-Evidenzfrist würde leiden).

### P3 (real, klein/selten — nur nach eigener Messung umsetzen)

**P3-1 · Loadscreen-Task kann bei LCU-Wechsel mitten in GameStart blockieren** — `loadscreen_manager.rs:169-195, 205-234`: `if loading.active { … return; }` blockiert einen Neustart; alter Task schleift (500 ms) endlos, solange Spielfenster existiert und der alte LCU-Pfad scheitert. Selten (Token-/Client-Wechsel genau in der Phase). Fix: Loadscreen-Session an LCU-Credential koppeln. *statisch*
**P3-2 · `emit_summoner` ohne Generations-Guard** — `lcu_client.rs:429-432, 708-760`: abgekoppelter Task kann nach Disconnect/Neu-Connect alte Identität + `own_puuid` schreiben und einen zusätzlichen History-Sync auslösen. Fix: Credential/Gewinn-Compare nach jedem `await`. *statisch*
**P3-3 · `loading-screen`-Roster wird je Spieler-Anreicherung komplett neu emittiert** — `loadscreen_manager.rs:17-37, 314-331` + `run_loading`-Enrich-Loop (`:289-320`): bis zu 10 volle Roster-Emits in kurzer Folge. Nur Ladephase; Fix nur mit Batch-Fenster, wenn Messung die Last zeigt (Gefahr der Verzögerung sichtbarer Werte). *statisch*
**P3-4 · Kein Single-Flight für Tier-Listen/Probuilds/Synergien** — `recommendations.rs:1469-1572, 1854-1904`; `source_lock` existiert nur für Builds (`:1254-1258`) und Trends (`:1710-1714, 1741-1745`). Gleichzeitige identische Commands können doppelt fetchen. Fix: vorhandenes `source_lock(&key)` übernehmen. *statisch*
**P3-5 · `season_archive`: 6-h-RAM-Cache unbegrenzt, parallele Miss-Koaleszenz fehlt, Fehler nicht gecacht** — `season_archive.rs:33, 225-258`. Bei vielen fremden Profilen RAM-Wachstum; identische parallele Abrufe doppelt. *statisch*
**P3-6 · `meta.rs`: Meraki-Cache ohne TTL/Single-Flight** — `meta.rs:9, 26-58`. RAM bis Champion-Obergrenze; Patchwechsel mid-Session bleibt alt (nur Single-Flight fixen — TTL wäre Datenqualitätsänderung). *statisch*
**P3-7 · Riot-Backfill: Commit je Match (bis 500), kein Coalescing mehrerer Backfill-Commands, 429 ohne Retry-After** — `riot_api.rs:34, 360-469, 490-539`. Nur bei explizitem Backfill. *statisch*
**P3-8 · Mayhem-Championseite über zwei getrennte Fetch-/Cache-Pfade** — `augment_provider.rs:55-155` (eigener 32-Entry-Cache) vs. `recommendations.rs:1966-1996` (`RecCache`, gleiches blitz.gg-URL-Muster); kein gemeinsames In-Flight. Duplikatnetzlast möglich, kein Dauerzustand. Fix erfordert Vertragsextraktion → erst nach Messung. *statisch*
**P3-9 · `augment_catalog`: Async-Mutex über HTTP-Download (10 s)** — `augment_catalog.rs:68-93`; serialisiert auch unterschiedliche Locales. *statisch*
**P3-10 · OCR-Fehler ohne Retry-Backoff** — `augment_overlay.rs:781-803`: `card.read` bleibt bei `Err` unverändert → stabile Karte triggert OCR je Tick weiter (bis 3 s Block je Aufruf, `augment_capture.rs:405-434`). Selten, aber teuer wenn es passiert. *statisch*
**P3-11 · `loading-view.js` rendert je Revision ohne Tab-Gate** — `loading-view.js:240-243` (`visible` = Feature an + `snapshot.active`, nicht `liveTabVisible`); Feature ist default aus. *statisch*
**P3-12 · `loadscreen.js` baut alle Spuren je Revision neu** — `loadscreen.js:110-155`; natives Fenster ist bei verborgenem Spiel ohnehin unsichtbar. *statisch*
**P3-13 · Draft-Sekundentimer läuft in Hintergrund-Tabs weiter** — `ui/main.js:580-581` (`setInterval(draftTimerTick, 1000)`), kein Stop in `tab-router.js`. Klein (1 Hz). *statisch*
**P3-14 · `setImgSrc` setzt `src` + Closures je Gold-Tick neu** — `ui/main.js:5851-5907` + `ui/dom.js:63-107`; Bild-Pipeline-Churn ohne visuellen Zweck. *statisch*
**P3-15 · Slider/Calibration: SQLite-Write je `input`-Event** — `ui/main.js:6215-6222` (Deckkraft), `ui/loading-view.js:343-353` (Kalibrierung + Doppel-`draw()` via synchrones Change-Event), `ui/storage.js:129-215` (serielle Queue). Fix nur mit garantiertem Final-Flush (`change`/`pointerup`/`pagehide`), sonst Verhaltensänderung. *statisch*
**P3-16 · Profil-Subview: Abschluss-Guards unvollständig** — `ui/main.js:1215-1259`: nur `session === profileSession`, kein `renderSeq`/`isConnected` (Kontrast: Saison-Pfad `:1119-1129` mit beiden). Kann veraltete Antworten in abgetrennte Subviews rendern + 3 frische IPC auslösen. *statisch*
**P3-17 · `refreshMayhemData` ohne In-Flight-/Generation-Guard** — `ui/main.js:4573-4599, 6315-6325`. *statisch*
**P3-18 · Doppel-Boot-Replay im Hauptfenster** — `ui/main.js:6936` und `ui/loading-view.js:280-282` rufen beide `replay_runtime_snapshot` → Backend replays alle Runtime-Events 2× pro Boot (Revision-Guards schlucken es). Entfernen eines Aufrufs nur nach Timing-Test (Reihenfolge Listener/Invoke). *statisch*
**P3-19 · Storage-Init-Race lässt Listener bei Timeout zurück** — `ui/storage.js:169-177, 247-262`: `init()` verwahrt kein `unlisten`; späte Completion nach degradiertem Modus kann in die falsche Map schreiben. *statisch*

### Beobachtungen ohne Handlungsbedarf (bewusst so gebaut / belegt unkritisch)

- `storage.rs` emittiert `app-storage-changed` **unter** dem Connection-Lock (`:333-337`) — ausdrücklich kommentierte Event-Ordnungsgarantie über Fenster hinweg. Verletzt nicht die AppState-Konvention (die gilt für `AppState`-Locks); Änderung würde Ordering verletzen → **keine Maßnahme**.
- `set_borderless_windowed`/`restore_game_config` schreiben `game.cfg` — dokumentierter, nutzungsgesteuerter Opt-in (DECISIONS D-01), kein Audit-Befund.
- `live`-Event enthält kumulative Event-Liste neu gefiltert je Tick (`live_client.rs:190-220`) — Iterationskosten über die Riot-Events-Liste sind µs-Bereich/s; Payload enthält nur 3 Event-Typen.
- `hold_keys` (30/250 ms OS-Thread, Flanken-only), Capture-RAII (`Drop` schließt Session+Pool, Frames `Close()`d), Chart.js (`destroy()` vor Neubau, kein Leak), Seq-Guards (recSeq/historySeq/profileSession/Trends/Loading-Revisionen/Overlay-Origin) — geprüft, sauber.
- `expect("reqwest client")` bei statischen Clients (`mayhem.rs:382`, `recommendations.rs:137`) — nur bei TLS-Backend-Init-Fehler erreichbar, codebase-weites Muster; kein Hot-Path-Panikrisiko.
- Keine toten Dependencies gefunden: `windows`-Crate = Capture/OCR, `native-tls`/`tokio-tungstenite` = LCU-WS, `rusqlite/bundled` = Storage; keine Regex-/Image-Crates im Manifest. `reqwest` gzip-Feature: nur externer Client, `local_http` setzt `.no_gzip()` explizit.
- Status-Events dedupliziert, LCU-/Live-Polls mit getesteten Backoffs (5→30 s, 1→5 s), Lockfile-Discovery seriell, kein Doppel-Spawn von Watcher/Live-Poll/Dragon-Load bei Reconnect, Tray/Quit/Cleanup korrekt.

## 4. Szenario-Abdeckung

| Szenario | Ergebnis |
|---|---|
| Start | storage-init `spawn_blocking` ✅; Doppel-Replay P3-18; Data-Dragon 1× + 15-s-Fehlerretry ✅ |
| Idle (kein Client) | Live-Poll ≤5 s, LCU ≤30 s (getestet), hold_keys 250 ms, Augment-Observer 500 ms ✅ |
| Hintergrund / Close | kein Tray-Dauerbetrieb, `exit(0)` räumt alle Tasks/Fenster ✅ |
| Tab-/Fensterwechsel | Mayhem gegated ✅; Matchups **nicht** (P1-4); Draft-Timer (P3-13); Charts bleiben im DOM (kein Leak, kein Tick) |
| Spielphasen | Champ-Select dedupliziert per Snapshot-Vergleich ✅; Loading: P2-4/P3-3; In-Game: P2-3/P1-4 |
| Overlays | Foreground-Hook ereignisbasiert ✅; periodisches Reassert = P2-3; Capture-Lifetime = P1-3 |
| Verbindungsabbruch/Wiederverbindung | Backoffs + serialer Kandidatenloop ✅; P3-1/P3-2 als Randfälle |
| Beenden | keine Timer-Loops nach `exit(0)`; WinEventHook absichtlich prozesslebenslang ✅ |

## 5. Verbleibende Lücken (offen benannt)

1. **Keine Laufzeitmessungen:** kein laufender League-Client/LCU in dieser Umgebung → alle CPU-/GPU-/RAM-Auswirkungen sind statisch bzw. rechnerisch hergeleitet. Vorher/Nachher-Messungen (§6) müssen auf Michels Rechner mit echter Partie erfolgen.
2. **Playwright Live Suite:** ✅ 128/128 passed (4,3 min, chromium, workers=1) — alle Page-/Overlay-/Loadscreen-Szenarien grün gegen den audit Stand.
3. **WebView2-Verhalten** (rAF-Throttling versteckter Fenster, img-Decode-Cache bei `display:none`) nicht nachgestellt — betrifft die Auswirkungsgröße von P1-4/P3-11.
4. **Release-Build nicht ausgeführt** (`cargo build --release`, `npm run live:build`) — Binärgröße/Startup-Baseline fehlt; für die Befunde ohne Belang.
5. **Provider-Integrationstests** (18 ignored) ohne Netzwerk/Key nicht ausgeführt.
6. **GPU-Speicher** der Capture-Session nur rechnerisch (~15,8 MiB Pool bei 1080p); tatsächliche Treiberbelegung ungemessen.

## 6. Umsetzungsreihenfolge (Nutzen ↓, Aufwand, Regressionsrisiko)

Jede Maßnahme: erst Messung (Vorher), Umsetzung, Messung (Nachher), dann Regression. Mess-Apparate sind bewusst simpel (Zähler + tracing) und bleiben nicht im Code.

| # | Maßnahme (Befund) | Nutzen | Aufwand | Risiko | Regressionssicherung | Vorher/Nachher-Messung |
|---|---|---|---|---|---|---|
| 1 | P2-1 `lock_recover()` in storage.rs | Stabilität (Vollausschutz) | sehr klein | sehr gering | Neuer Unit-Test: Panic in `with_connection` → Recovery; `cargo test` | Vorher: nach künstlichem Poison bleiben alle Storage-Calls fehlerhaft; Nachher: funktionsfähig |
| 2 | P2-6 LRU-Cap für die 3 Frontend-Caches | RAM bei langen Sitzungen | klein | gering | `ui/tests/*.test.mjs`: Cache-Eviction + In-flight-Dedup unverändert | Map-Größen über 30-min-Sitzung loggen (Temp-Konsole), Vorher monoton wachend, Nachher ≤ Cap |
| 3 | P2-5 RecCache-Persist koaleszieren + atomar | CPU/Disk je Fetch | klein | gering | Unit-Test: 2×`cache_put` → 1 Write; nach Start laden unverändert; `cargo test recommendations` | Write-Zähler (Temp-tracing) pro Session; Datei-Inhalt vor/nach Restart identisch nutzbar |
| 4 | P1-1 Staging-Textur + Host-Buffer reuse | GPU/CPU im Arena-Betrieb | mittel | gering (lokal in Capture) | bestehende `augment_vision`-Fixture-Tests + `augment_probe`-Example gegen Fixture | Zähler `CreateTexture2D`/Tick (Temp-tracing): Vorher 4/s, Nachher ~0 (nur bei Resize) |
| 5 | P2-4 Loadscreen-No-op-Skip | UI-Thread während Laden | klein | gering | Unit-Test Bounds-Vergleich (pure fn) + `npm run test:ui` (Loadscreen-Szenarien) | Zähler `set_position`/s während Loadscreen-Preview: Vorher ~9, Nachher ~0 bei unverändertem Fenster |
| 6 | P1-4 Matchup-Gating + Signatur | Frontend-CPU/GPU in Partie | mittel | mittel (Dashboard-Sichtbarkeit) | Playwright: `?preview=dashboard`-Interaktions-Contract + Live-Suite; manuell Tab-Wechsel mit laufendem Fixture | DOM-Mutationszähler im Preview bei 10 Live-Ticks: Vorher ~10×Vollaufbau, Nachher 1 |
| 7 | P2-7 Pet-Observer-Gating | CPU bei Partie/„Pet aus“ | klein | mittel (Kollisionssicherheit) | `pet-bond.spec.js` + `ui/tests/pet-*.test.mjs` + manuell: Modal/Tab/Match-Übergänge | `measure()`-Zähler (LoLPet-Debug-HUD existiert): Vorher je UI-Burst, Nachher 0 im Off-Modus |
| 8 | P2-2 Detail-Backfill-Cooling | LCU-Last je Sync | klein | gering | Unit-Test: Kandidat nach Cooling-Fenster erneut; Sentinel-0-Logik unverändert | LCU-Request-Zähler je Sync (Temp-tracing): Vorher bis 25, Nachher 0 nach erster Beobachtung |
| 9 | P1-3 Capture-Lifetime an Foreground | GPU-Speicher außerhalb Draft | klein | mittel (Reacquire-Timing) | `augment_probe` + manueller Alt-Tab-Test in Arena (1,2-s-Evidenzfrist) | Task-Manager GPU-Abschnitt: Session offen vs. geschlossen; OCR-Verfügbarkeit nach Alt-Tab-Rückkehr |
| 10 | P1-2 Vision-Buffer reuse | CPU je Tick | klein | gering (Pufferonly) | Fixture-Tests `augment_vision` (Ausgaben byte-identisch) | Tick-Dauer-Messung (tracing) im Probe-Example |
| 11 | P2-8 Overlay-Origin-IPC an Events | IPC im Arena-Draft | klein | gering | Playwright Overlay-Szenarien + manuell DPI-/Move-Test | IPC-Zähler (Temp): Vorher ~8/s, Nachher event-getrieben |
| 12 | P2-3 Reassert-Reduktion | UI-Thread in Partie | mittel | **hoch** (Robustheit!) | manuelle Matrix: Windowed/Borderless/Fullscreen × Alt-Tab × Draft/In-Game; bestehende win_overlay-Tests | Zähler Fenstermutationen/s; Overlay-Sichtbarkeit in jedem Szenario visuell verifiziert |
| 13 | P3-Stapel (P3-4 … P3-19) | je Einzelmaßnahme klein | klein je | gering je | je Maßnahme Fokus-Tests (siehe Einzelfunde) | nur nach individueller Messung |

Bewusst **nicht** vorgeschlagen (Verhaltens-/Vertragsänderung): TTL auf V5-`null`-Cache oder `meta.rs`, Snapshot-Dedup der 4-Hz-Augment-Emission (Evidenzfrist), Umstellung des Storage-Event-Lock-Designs (Ordnungsgarantie), Entfernen der Config-Schreib-Commands (D-01), Pruning der Match-Historie (Datenqualität).

## 7. Rahmen der Audit-Durchführung

- Vier parallele Read-only-Analysen (Backend-Core, Augment, Frontend, Daten-Pipeline) + eigene Verifikation jedes Befunds; der Bericht enthält nur Befunde, die ich am Code selbst gesichtet habe (direkter Read oder Zeilen-verifiziert per grep/sed). Alle Zeilenangaben wurden gegen den Stand `e859d4d` geprüft.
- Keine Produktcodeänderungen, keine Commits, keine Pushes. Untracked-Dateien unberührt.
