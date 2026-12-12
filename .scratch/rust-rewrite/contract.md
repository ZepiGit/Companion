# Contract — die Naht zwischen Backend und UI

Stand der Inventur: 2026-11-11, Commit `826fe93`, plus drei Commands aus Ticket 25. Quelle der Wahrheit ist heute der
Rust-Code: `crates/companion-ipc/src/commands.rs` und `src/events.rs` (geprüft von `crates/companion-ipc/tests/names.rs`);
die `Datei:Zeile`-Spalten der Tabellen benennen den zur Inventur gültigen Tauri-Baum (mit `1474460` gelöscht).

Pfade ohne Präfix liegen in `src-tauri/src/`. „State" nennt die `tauri::State`-Typen, die der Command liest.

## 1. Commands (65)

### Overlay und Fenster

| Command | Datei:Zeile | Art | Argumente | Rückgabe | Wirkung nach außen |
|---|---|---|---|---|---|
| `get_overlay_control` | main.rs:206 | sync | – | `OverlayControl` | – |
| `set_overlay_control` | main.rs:239 | sync | `enabled: bool` | `Result<OverlayControl, String>` | schreibt `settings.json` |
| `set_overlay_move_mode` | main.rs:169 | sync | `enable: bool` | `()` | – |
| `preview_overlay` | main.rs:191 | sync | `show: bool` | `()` | – |
| `set_monitored_keys` | hold_keys.rs:100 | sync | `keys: Vec<String>` | `()` | – |
| `publish_native_overlay_minimap` | native_overlay_bridge.rs:265 | sync | `frame: MinimapFrame` | `Result<(), String>` | – |
| `set_loadscreen_enabled` | main.rs:291 | sync | `enable: bool` | `Result<(), String>` | schreibt `settings.json` |
| `get_loadscreen_enabled` | main.rs:313 | sync | – | `bool` | – |
| `set_loadscreen_live_enabled` | main.rs:344 | sync | `enable: bool` | `Result<(), String>` | schreibt `settings.json` |
| `get_loadscreen_live_enabled` | main.rs:337 | sync | – | `bool` | – |
| `get_loadscreen_live_only_enabled` | main.rs:371 | sync | – | `bool` | – |
| `set_loadscreen_live_only_enabled` | main.rs:381 | sync | `enable: bool` | `Result<(), String>` | schreibt `settings.json` |
| `replay_runtime_snapshot` | main.rs:443 | sync | – | `Result<(), String>` | sendet die gecachten Events erneut |

### Spielkonfiguration (Vanguard-relevant, Opt-in)

| Command | Datei:Zeile | Art | Argumente | Rückgabe | Wirkung nach außen |
|---|---|---|---|---|---|
| `check_game_config` | main.rs:411 | sync | – | `Result<bool, String>` | – |
| `get_game_window_mode` | main.rs:417 | sync | – | `Result<u8, String>` (0 Fullscreen, 1 Windowed, 2 Borderless) | – |
| `set_borderless_windowed` | main.rs:426 | async | – | `Result<bool, String>` | **schreibt `game.cfg`** (mit Backup) |
| `restore_game_config` | main.rs:434 | sync | – | `Result<(), String>` | **schreibt `game.cfg`** |
| `import_runes` | game_watcher.rs:939 | async | `name: String, primary_style: i64, sub_style: i64, perks: Vec<i64>` | `Result<(), String>` | **LCU-Write** |
| `import_spells` | game_watcher.rs:964 | async | `spell1: i64, spell2: i64` | `Result<(), String>` | **LCU-Write** |

### Tracker

| Command | Datei:Zeile | Art | Argumente | Rückgabe | Wirkung nach außen |
|---|---|---|---|---|---|
| `get_augment_selection_snapshot` | augment_overlay.rs:971 | sync | – | `Value` | – |
| `set_augment_overlay_enabled` | augment_overlay.rs:977 | sync | `enabled: bool` | `()` | – |
| `fetch_champion_augment_tiers` | augment_provider.rs:579 | async | `champion_id: i64, mode: String, mode_variant: Option<String>` | `Result<Value, String>` | Netz |
| `get_jungle_tracker_snapshot` | jungle_tracker.rs:255 | sync | – | `Snapshot` | – |
| `set_jungle_tracker_config` | jungle_tracker.rs:259 | sync | `config: Config` | `Result<Snapshot, String>` | – |
| `detect_jungle_tracker_calibration` | jungle_tracker.rs:327 | async | – | `Result<CalibrationProposal, String>` | – |
| `get_jungle_route` | main.rs:153 | async | `champion_key: String, side: JungleRouteSide` | `JungleRouteResponse` | Netz |
| `get_relic_timers_snapshot` | main.rs:126 | sync | – | `RelicTimersSnapshot` | – |
| `set_relic_tracker_enabled` | main.rs:135 | sync | `enabled: bool` | `Result<RelicTimersSnapshot, String>` | – |

### Profil und Historie

| Command | Datei:Zeile | Art | Argumente | Rückgabe | Wirkung nach außen |
|---|---|---|---|---|---|
| `get_profile` | game_watcher.rs:352 | async | – | `Option<Value>` | LCU lesen |
| `get_match_detail` | game_watcher.rs:391 | async | `game_id: i64` | `Option<Value>` | LCU lesen |
| `get_match_timeline` | game_watcher.rs:548 | async | `game_id: i64` | `Option<Value>` | LCU lesen |
| `search_summoner` | game_watcher.rs:680 | async | `query: String` | `Option<Value>` | LCU lesen |
| `get_profile_for` | game_watcher.rs:754 | async | `puuid: String` | `Option<Value>` | LCU lesen |
| `get_season_ranks` | game_watcher.rs:1144 | async | `puuid: Option<String>` | `Value` | LCU + op.gg |
| `get_collection` | game_watcher.rs:1608 | async | `puuid: Option<String>, catalog: Option<bool>` | `Value` | LCU lesen |
| `get_collection_asset` | game_watcher.rs:1718 | async | `url: String` | `Result<String, String>` (data-URI) | Netz (CommunityDragon) |
| `sync_match_history` | match_history.rs:980 | async | – | `Result<Value, String>` | LCU lesen |
| `get_match_history` | match_history.rs:993 | sync | `limit: u32, offset: u32, queue_id: Option<u32>` | `Result<Value, String>` | – |
| `get_match_details` | match_history.rs:1031 | sync | `game_id: i64` | `Result<Value, String>` | – |
| `get_profile_stats` | match_history.rs:1407 | sync | `puuid: Option<String>, limit: u32` | `Result<Value, String>` | – |
| `get_rank_history` | match_history.rs:1540 | sync | `puuid: String, queue: String, limit: u32` | `Result<Value, String>` | – |
| `riot_backfill` | riot_api.rs:366 | async | `region: String, count: Option<u32>` | `Result<Value, String>` | Netz (Riot-API) |
| `get_match_v5_timeline` | riot_api.rs:494 | async | `game_id: i64` | `Result<Option<Value>, String>` | Netz (Riot-API) |

### Empfehlungen und Draft

| Command | Datei:Zeile | Art | Argumente | Rückgabe | Wirkung nach außen |
|---|---|---|---|---|---|
| `fetch_recommendations` | recommendations.rs:1456 | async | `slug: String, champion_id: i64, position: String, tier: Option<String>, region: Option<String>, mode_variant: Option<String>` | `Result<Value, String>` | Netz |
| `fetch_synergies` | recommendations.rs:1624 | async | `slug: String, position: String, tier: Option<String>, region: Option<String>` | `Result<Value, String>` | Netz |
| `fetch_champion_trends` | recommendations.rs:1818 | async | `slug: String, position: String, tier: Option<String>, region: Option<String>, champion_id: Option<i64>` | `Result<Value, String>` | Netz |
| `fetch_tier_list` | recommendations.rs:1979 | async | `queue: String, role: Option<String>, tier: Option<String>, region: Option<String>` | `Result<Value, String>` | Netz |
| `fetch_probuilds` | recommendations.rs:1590 | async | `slug: String, champion_id: i64` | `Result<Value, String>` | Netz |
| `fetch_mayhem_augments` | recommendations.rs:2094 | async | `slug: String, champion_id: i64` | `Result<Value, String>` | Netz |
| `get_mayhem_tiers` | mayhem.rs:335 | async | – | `Result<Value, String>` | Netz bei abgelaufenem Cache |
| `get_draft_intel` | draft_intel.rs:278 | sync | `my_champion_id: i64, ally_ids: Vec<i64>, enemy_ids: Vec<i64>` | `DraftIntel` | – |
| `get_pick_suggestions` | pick_advisor.rs:165 | async | `enemy_ids: Vec<i64>, position: Option<String>, tier: Option<String>, region: Option<String>` | `Result<Value, String>` | Netz |

### App, Updates, Storage

| Command | Datei:Zeile | Art | Argumente | Rückgabe | Wirkung nach außen |
|---|---|---|---|---|---|
| `check_update` | updates.rs:57 | async | – | `Option<Value>` = `{current, latest, url, assetUrl?}` | Netz (GitHub) |
| `open_release` | updates.rs:130 | sync | `url: String` | `Result<(), String>` | öffnet den Browser |
| `storage_initialize` | storage.rs:717 | async | `legacy_entries: BTreeMap<String,String>, legacy_read_succeeded: bool` | `Result<BTreeMap<String,String>, String>` | – |
| `storage_set` | storage.rs:743 | sync | `key: String, value: String, source_id: String` (+ optional `expected: {value: string|null}`) | `Result<(), String>`; bei abweichendem `expected` exakt `Err("storage-conflict: <key>")` (Präfix `storage-conflict: ` in `companion-ipc`) | – |
| `storage_remove` | storage.rs:762 | sync | `key: String, source_id: String` | `Result<(), String>` | – |
| `export_settings` | storage.rs:797 | sync | – | `Result<String, String>` | – |
| `import_settings` | storage.rs:842 | sync | `json_str: String, mode: String` | `Result<Value, String>` | – |
| `get_item_db` | commands.rs | async | `locale: Option<String>, with_status: Option<bool>, allow_fallback: Option<bool>, version: Option<String>, fallback_version: Option<String>` | `Result<Value, String>` | Netz (Data Dragon, CommunityDragon), Platte `cache/static/` |
| `get_static_meta` | commands.rs | async | `locale: Option<String>, with_status: Option<bool>, allow_fallback: Option<bool>, version: Option<String>, fallback_version: Option<String>` | `Result<Value, String>` | Netz (Data Dragon), Platte `cache/static/` |
| `get_image` | static_data_cmd.rs | async | `url: String` | `Result<String, String>` (Base64) | Netz, nur Allowlist-Hosts, Platte `cache/img/` |
| `get_data_dragon_version` | commands.rs | async | — | `Result<Value, String>` (`{manifestVersion, manifestStale, manifestRecheckAfterMs, manifestPrevious?}`; Fehler JSON wie bei `get_item_db`) | Netz (Data Dragon `versions.json`), Speicher (Manifest-Fenster) |
| `get_patch_notes` | commands.rs | async | `family: String, lang: String` | `Result<Value, String>` (`PatchNotesPayload`: `{family, display, status, requestedLocale, languageFallback, unavailable?, indexPath, release?}`; `release` ist das typisierte `PatchRelease` mit Textblöcken) | Netz (nur `www.leagueoflegends.com`, HTTPS), Platte `cache/patch-notes/` |
| `open_patch_notes` | commands.rs | async | `family: String, lang: String, target: String` (`article`\|`index`) | `Result<(), String>` | öffnet den Systembrowser (nur offizieller Index-/Artikelpfad; Artikel nur mit geprüftem Cache-Eintrag) |

Tauri wandelt Argumentnamen: Rust `champion_id` heißt im JSON `championId`. Diese camelCase-Form ist Teil des Vertrags.

`get_static_meta` trägt seit Ticket 72 additiv `runeTrees`: die `runesReforged.json` der Locale unverändert (Array von Bäumen, je `slots[].runes[]` in Dateireihenfolge; Felder `id`, `key`, `icon`, `name`, `shortDesc`, `longDesc`), neben dem flachen Index `runes`. Ein älteres Backend lässt den Schlüssel weg, der Preview-Mock schreibt ihn ohne Beschreibungen; ein Leser behandelt fehlend, `null` und Nicht-Liste gleich als „keine Bäume“ (kompaktes Runen-Board), ein Schreiber (`companion-ipc::StaticMetaPayload`) hält fehlend und `null` getrennt. Die alte JS-UI liest das Feld nicht.

`get_item_db` und `get_static_meta` nehmen seit Ticket 67 additiv `withStatus: Option<bool>` (JSON `withStatus`). Ohne das Argument sind Antwort und Fehlertext Byte für Byte die von vorher; ein älterer Host ignoriert es. Mit `withStatus: true` trägt die Antwort den Ladezustand, den `LolData` kennt (Typen: `companion-ipc::payloads::catalog`, Fixtures aus dem echten Loader):

- `get_item_db` antwortet mit einem Umschlag `{ items, version, manifestVersion, manifestStale, manifestRecheckAfterMs, evidenceComplete, evidenceRecheckAfterMs, fallbackError?, retryAfterMs? }`: `items` ist die Tabelle von vorher, `version` der geladene Patch (`itemVersion`), `manifestVersion` der neueste Patch des Manifests, nach dem der Abruf fragte (`LolData.version`; bei `version ≠ manifestVersion` ist die Tabelle die des Vorgänger-Patches, also `stale`), `manifestStale` eine gescheiterte Manifest-Prüfung mit der letzten Liste, `manifestRecheckAfterMs` die Zeit bis zur nächsten Manifest-Prüfung des Hosts, `evidenceComplete` beide Teile der CommunityDragon-Evidenz brauchbar, `evidenceRecheckAfterMs` die Zeit bis zum Ende der Evidenzprüfung des Patches (eine Prüfung je Patch für alle Sprachen, `evidence.revalidateAt`; der Leser setzt seine nächste Prüfung darauf statt auf „jetzt + Fenster“), `fallbackError` der Grund des Vorgänger-Patches, `retryAfterMs` die Server-Wartezeit des neuesten Patches.
- `get_static_meta` antwortet mit dem Objekt von vorher plus `manifestVersion`, `manifestStale`, `manifestRecheckAfterMs` und bei einem Vorgänger-Patch `fallbackError`, `retryAfterMs` (`version` bleibt der Patch des Katalogs, `metaVersion`).
- Ein gescheiterter Abruf bleibt ein Fehler (`Err(String)`, die Naht kennt nur Texte); sein Text ist ein JSON-Objekt `{ error, manifestVersion, manifestStale, manifestRecheckAfterMs, retryAfterMs? }`. `error` ist der Fehlertext von vorher, `manifestVersion` der angefragte Manifest-Patch oder `null`, wenn das Manifest selbst scheiterte. Ein Leser nimmt jeden anderen Text (älterer Host, Transport, Argumentfehler) als bloßen Fehler ohne Zustand.

Leser lesen beide Formen: fehlt ein Feld, ist der Zustand unbekannt (die Evidenz der Tabelle entscheidet, Schlüssel ohne Patch), `null` bleibt `null` (`Field<T>`). Die alte JS-UI ruft die Commands nicht auf; der Preview-Mock beantwortet `withStatus` wie das Backend.

Nur ein Kaltstart darf den Vorgänger-Patch übernehmen (`!this.itemVersion` / `!this.metaVersion`, ui/shared.js:354-355, 500-501). Dafür nehmen beide Commands additiv `allowFallback: Option<bool>`: fehlt es (ältere Leser, die alte JS-UI), versucht das Backend wie bisher nach einem Fehlschlag des neuesten Patches dessen Vorgänger; mit `allowFallback: false`, das App und Overlay senden, sobald sie einen Katalog halten, ist der Fehlschlag des neuesten Patches sofort die Antwort, ohne Vorgänger-Abruf davor (die 60-s-Sperre beginnt ohne Wartezeit). Die Leser (`companion_core::item_status::ItemLoads::installed`, `companion_core::meta_chain::MetaChain::complete_result`) werten einen Fallback bei schon gehaltenem Katalog als Fehlschlag des neuesten Patches mit `fallbackError` und `retryAfterMs`: der gehaltene Katalog bleibt (`stale`), der neueste Schlüssel ist für den Backoff bzw. die längere Server-Wartezeit gesperrt. Ein Kaltstart-Fallback der Meta wird unter seinem eigenen Patch gehalten und sperrt den neuesten Schlüssel ebenso; innerhalb der Sperre erfüllt er die Anfrage seiner Sprache, danach wird der neueste Patch erneut gefragt. Eine neue Item-Tabelle behält die Zeilen der alten, die ihr fehlen, mit deren Patch (`this.items = { ...this.items, ...next.items }`); die Regeln der neuen Tabelle verkaufen sie nie (Patch-Wächter, ui/shared.js:700-701).

Der Manifest-Schritt ist eine eigene Naht (Ticket 67, Runde 4): `LolData.load()` und `loadMeta()` warten zuerst auf `loadVersion()` und bilden erst danach ihren Schlüssel, entscheiden „frisch / gesperrt / läuft schon“ und lesen den Kaltstart (`!this.itemVersion`, `!this.metaVersion`). App und Overlay fragen deshalb `get_data_dragon_version` (ein Aufruf für alle wartenden Anfragen, `_versionLoading`; im Fenster `manifestRecheckAfterMs` gar keiner), entscheiden die wartenden Anfragen in ihrer Startreihenfolge und rufen die Catalog-Commands dann mit additivem `version: Option<String>` (der Patch des Schlüssels) und `allowFallback`. Mit `version` lädt der Host genau diesen Patch, auch wenn sein Manifest inzwischen weiter ist oder scheitert; ohne `version` (ältere Leser, die alte JS-UI) wie bisher den neuesten des Manifests. Ein gescheiterter Manifest-Aufruf mit bekanntem Manifest antwortet dieses mit `manifestStale: true` (`loadVersion` gibt `this.version` zurück), ohne eines mit dem JSON-Fehlertext; die wartenden Anfragen scheitern dann mit dessen `error`. Seit Runde 5 nennt `get_data_dragon_version` additiv `manifestPrevious` (den ersten anderen gültigen Patch der Liste, `this.versions.find(c => c !== version)`, fehlt ohne einen), und die Catalog-Commands nehmen additiv `fallbackVersion`: eine kalte Ladung nennt damit den Vorgänger, den ihr Manifest-Aufruf nannte (ui/shared.js:354-356, 500-502). Mit `version` fragt der Host das Manifest nicht erneut: die Ladung nimmt genau `version` und höchstens `fallbackVersion` (bei `allowFallback` nicht `false`), ohne `fallbackVersion` keinen Vorgänger; was sie über das Manifest meldet, ist die Liste des Hosts, wie sie gerade steht, ohne Abruf. Ohne `version` bleibt alles wie vorher.

Die Overlay-Pipe (`dispatch_overlay` in `src-tauri/src/main.rs`) bindet `locale`, `withStatus`, `allowFallback`, `version` und `fallbackVersion` der beiden Catalog-Commands über `companion_backend::command_args::catalog_args`, dieselbe typisierte Bindung wie der Tauri-Wrapper und das In-Process-Backend: ein falscher Typ ist derselbe Argumentfehler (`invalid args \`withStatus\` for command \`get_item_db\`: …`, Parameter in Deklarationsreihenfolge), nie ein still weggelassener Parameter.

28 Commands liefern untypisiertes `Value`; sie bekommen in `companion-ipc` Structs, sobald ein UI-Ticket sie braucht.
Sechs Commands bleiben `Option<T>`: `null` bedeutet „Client getrennt" (DECISIONS D-27).

## 2. Events (19)

`app.emit(...)` sendet heute an alle Fenster. Die Spalte „Hört" nennt die Fenster mit Listener.

| Event | Sendestellen | Payload | Hört | Auslöser, Takt |
|---|---|---|---|---|
| `status` | data_dragon.rs:44,61,68 · game_watcher.rs:64,68 · main.rs:449,639 | `{source, state}` | main | Lebenszyklus der Quellen; DD-Retry alle 15 s |
| `gameflow` | lcu_client.rs:47 (447, 754) · main.rs:462 | `{phase}` | main | Phasenwechsel |
| `locale` | lcu_client.rs:47 (470) · main.rs:462 | `{locale}` | main, overlay | Client-Sprache |
| `summoner` | lcu_client.rs:47 (829) · main.rs:462 | `{puuid, gameName, tagLine, level, profileIconId}` | main | Login oder Wechsel |
| `champ-select` | lcu_client.rs:35 (614, 781), 949 · main.rs:462 | `ChampSelectSnapshot` | main | Draft-Änderung |
| `match-history` | lcu_client.rs:851 · game_watcher.rs:795,800 | `{synced, …}` oder `{error}` | main | Sync fertig; Retry 5/15/30 s nach Spielende |
| `augment-picks` | lcu_client.rs:555 | `{mode, picks}` | main | Spielende Arena/Mayhem |
| `live` | live_client.rs:268,326 | `ActiveLiveSnapshot` oder `{inGame: false}` | main, overlay | 1 s im Spiel |
| `loading-screen` | loadscreen_manager.rs:83,116,512,1603 | `LoadingScreenSnapshot` | main, loadscreen | Ladebildschirm-Zustand |
| `relic-timers` | main.rs:54 (92,140,268,652) · live_client.rs:559 | `RelicTimersSnapshot` | main, overlay | bis 4 Hz im Spiel |
| `scoreboard-geometry` | scoreboard_probe.rs | optionale flache `ScoreboardGeometry` plus `gameClientRectPx`, `globalScaleMilli:number|null`, `cacheKey:string|null`; fehlende Geometrie löscht die Platzierung | overlay | Cache je Clientgröße/HUD-Skalierung/Patch (major.minor), erst nach zwei passenden Tastendrücken; Spielbeginn, HUD-Wechsel, Spielende, Lernen, Replay |
| `jungle-tracker` | jungle_tracker.rs:248,294,459,500,584,1350,1431,1639 · main.rs:265 | `JungleTrackerSnapshot` | main, overlay | bis 4 Hz im Spiel |
| `augment-selection` | augment_overlay.rs:619,776,820,985,1278,1436 · main.rs:272 | `AugmentSelectionSnapshot` | main, overlay | 4 Hz in Arena/Mayhem |
| `move-mode` | main.rs:175,178,275 | `{on}` | main, overlay | Move-Mode an/aus |
| `overlay-control` | main.rs:270 | `OverlayControl {enabled, revision}` | alle drei | Master-Schalter |
| `overlay-hint` | win_overlay.rs:509 | `{kind: "exclusive_fullscreen"}` | main | einmal je Match |
| `global-key` | hold_keys.rs:149 | `{key, down}` | main, overlay | Tastenflanke; Poll 16–100 ms |
| `mayhem-tiers` | mayhem.rs:351 | `{ready, cached, status, error}` | main | Start und Refresh |
| `app-storage-changed` | storage.rs:333,756,774 | `{key, value, sourceId}` | alle drei | jede Storage-Änderung |

## 3. Was das Overlay braucht

- Events: `live`, `locale`, `relic-timers`, `jungle-tracker`, `augment-selection`, `move-mode`,
  `overlay-control`, `global-key`, `app-storage-changed`; das Loadscreen-Fenster zusätzlich `loading-screen`.
- Commands: `get_overlay_control`, `set_overlay_move_mode`, `publish_native_overlay_minimap`,
  `get_jungle_route`, `get_relic_timers_snapshot`, `get_jungle_tracker_snapshot`,
  `set_jungle_tracker_config`, `get_augment_selection_snapshot`, `storage_initialize`,
  `storage_set`, `storage_remove`, `replay_runtime_snapshot`.
- Neu (Ticket 25), weil das JS heute selbst per `fetch` lädt: `get_item_db`, `get_static_meta`, `get_image`; dazu (Ticket 67) `get_data_dragon_version`, der Manifest-Schritt (`loadVersion`) vor jeder Katalog-Ladung.

## 4. Storage-Keys (58)

Keys werden nie umbenannt. Werte sind Strings; JSON steht als String darin. „R" = Rust liest/schreibt den Key.

| Gruppe | Keys (Form) |
|---|---|
| Overlay-Schalter (`"1"`/`"0"`) | `timers_v1`, `inhibitors_v1`, `skills_v1`, `itemdiff_v1`, `wards_v1`, `jungleRoute_v1`, `mayhemTier_v1`, `itemProgress_v1` |
| Overlay-Darstellung | `overlayOpacity_v1` (`"0"`–`"100"`, Default `"55"`), `overlayHold_v1` (JSON `{panelId: key}`, R), `overlayItemMode_v1` (`name`/`gold`), `targetMode_v1` (`build`/`item`), `buildHotkeys_v1` (JSON `{previous, next}`), `overlayPanelPos_v1` (JSON `{panelId: {x, y}}`), `overlayRenderer_v1` (`webview`/`native`, Default `native` (fehlender Wert ⇒ native), R) |
| Minimap und Loadscreen | `minimapCalibration_v1` (JSON `{enabled, x, y, size, mode}`), `minimapDuration_v1` (Zahl-String), `loadingCalibration_v1` (JSON `{enabled, scale, x, y}`, R; scale 25–200, x/y ±50, wie `LolData.loadingCalibration()` liest und `ui/loading-view.js` schreibt), `lsField_<field>` (`"1"`/`"0"`) |
| Tracker | `jungleTracker_v1` (JSON `Config`, R), `relicTracker_v1` (JSON `{enabled}`, R) |
| Geheimnisse | `riotApiKey_v1` (R, nie exportiert), `parsebotApiKey_v1` (Legacy, R) |
| Sprache, Region | `uiLang_v1` (R), `recRegion_v1` (R), `recTier_v1`, `recProvider_v1`, `mode_v1`, `locale_v1` |
| Builds | `builds_v2` (JSON `{champId: BuildData}`), `skips_v1`, `skillOrder_v1`, `flexTarget_v1`, `currentChamp`, `lastChamp_v1`, `favChamps_v1`, `quickPickOpen_v1` |
| Layout und UI | `liveLayout_v1`, `liveHidden_v1`, `settingsSubtab_v3`, `recElem_<elem>_v1`, `onboarded_v1`, `uiAnim_v1`, `uiAutoscale_v1` |
| Legacy, nur Aufräumen | `uiTheme_v1`, `uiVariant_v1`, `themeTight_v1` |
| Profil | `profile_own_account_v1`, `profile_favorites_v1`, `profile_recent_accounts_v1`, `profile_cache_v1_<puuid>` |
| Haustier | `petSettings_v1`, `petBond_v1` |
| Desktop-Shell (`"1"`/`"0"`, Default `"0"`; neu im Rewrite, Wirkung in der Desktop-Shell) | `minimizeTray_v1`, `autoStart_v1` |
| Patch und Notizen (installationslokal: nie exportiert, Import überspringt sie) | `patchSeen_v1` (Familie `"16.24"`), `championNotes_v1` (JSON) |
| Overlay-Profile | `overlayProfiles_v1` (JSON `{automatic, defaultLayout, byContext}`) |

Fundstellen: `ui/shared.js:866-1127`, `ui/overlay.js:70-97`, `ui/overlay-cards.js:748-1136`,
`ui/main.js:1267-6262`, `ui/profile-view.js:23-245`, `ui/theme.js:7-47`, `ui/pet.js:12-13`,
`storage.rs:24,545,789`.

**Sync:** Jedes Fenster ruft `storage_initialize` und hält eine synchrone Map. Schreiben ändert die
Map sofort und ruft `storage_set`/`storage_remove`; Rust schreibt `app_state` in `state.sqlite3`
und sendet `app-storage-changed`; andere Fenster übernehmen den Wert, das schreibende ignoriert
seine eigene `sourceId`. Ein Settings-Import sendet nach dem Commit je geändertem Schlüssel ein `app-storage-changed` mit Quelle `settings-import` (`null` bei Löschung), damit auch das laufende Overlay den Import ohne Neustart übernimmt. `settings.json` hält nur die vier Start-Schalter (`overlays_enabled`,
`loadscreen`, `loadscreen_live`, `loadscreen_live_only`).

## 5. Verwalteter Zustand und Hintergrundaufgaben

Zustand (`main.rs:555-566`): `Settings` (settings.rs:45), `Storage` (storage.rs:219), `AppState`
(state.rs:231), `RecCache` (recommendations.rs:57), `MayhemTiers` (mayhem.rs:93), `AugmentTierCache`
(augment_provider.rs:131), `AugmentOverlay` (augment_overlay.rs:296), `JungleTracker`
(jungle_tracker.rs:163), `JungleRouteCache` (jungle_route.rs:191), `RelicTracker`
(relic_tracker.rs:368), `NativeOverlayBridge` (native_overlay_bridge.rs:129), `ChampMap` (data_dragon.rs:30).

Aufgaben aus dem `setup`-Hook (`main.rs:628-763`):

| Aufgabe | Start | Takt |
|---|---|---|
| SQLite-Init + Tracker-Config | main.rs:637, `spawn_blocking` | einmal |
| Gameflow-Listener (Relikt-Reset am Spielende) | main.rs:661 | je `gameflow` |
| Mayhem-Preload | main.rs:707 | einmal, 24 h TTL |
| Game-Watcher: Data-Dragon-Loader, Live-Client-Poller, LCU-Client | main.rs:713 → game_watcher.rs:1779 | 1 s im Spiel; Backoff 1–5 s bzw. 5–30 s |
| Hold-Key-Poller (eigener Thread) | main.rs:718 → hold_keys.rs:142 | 16/50/100 ms |
| Augment-Observer (eigener Thread) | main.rs:722 → augment_overlay.rs:1178 | 250/500 ms |
| Native-Overlay-Bridge | main.rs:723 → native_overlay_bridge.rs:461 | 250 ms bei verbundenem Client |
| Foreground-Hook | main.rs:735 → win_overlay.rs:625 | ereignisgetrieben |

## 6. Bekannte Abweichungen in `ui/tauri-types.d.ts`

Die Datei ist Doku ohne Build-Schritt und driftet. Der getypte Vertrag in `companion-ipc` ersetzt sie.

- Fehlende Commands: `set_monitored_keys`, `get_season_ranks`, `get_collection`, `get_collection_asset`, `get_profile_stats`, `get_rank_history`.
- Falsche Signaturen: `import_runes`, `get_draft_intel`, `storage_initialize`, `storage_set`, `storage_remove`, `fetch_tier_list`, `fetch_synergies`, `fetch_probuilds`, `fetch_mayhem_augments`, `get_match_history`, `check_update`.
- Fehlende Events: `match-history`, `augment-picks`, `overlay-hint`. Falsche Payloads: `locale` (ist `{locale}`), `mayhem-tiers`.
