# Bug-/Performance-Hunt — main @ ccb2889 (2026-12-02)

Zehn read-only Hunter (Claude Opus 5.5, je ein Slice) haben das ganze Repo gelesen; nichts wurde gebaut,
geändert oder gefixt. Jeder Befund nennt `path:line` und ein Auslöseszenario. Alle Tickets stehen auf
`needs-triage`: nach CLAUDE.md Regel 6 / D-46 bleibt ein Befund ohne Live-Beleg Beobachtung, bis er
reproduziert oder per Test belegt ist.

Stichproben, die der Koordinator selbst am Code nachgeprüft hat: 01 (Topbar setzt `fullscreen_open` bei
jedem Render), 02 (`live-suite.fixture.js` importiert `@playwright/test`, der `windows`-Job hat kein
`npm ci`), 03 (kein Kopierschritt für `companion-overlay.exe` in `launch-latest.ps1`), Arena-Filter nur
1700, LP-Delta ohne Division, `is_initialized` ohne `lock_recover`, game.cfg-Backup nur beim ersten Mal,
`LIVE_TTL` 1200 ms gegen 1 s Sleep nach der Arbeit, Klon von `OverlayState` pro Frame, `?` in
`fetch_matches_window`.

## Querverbindungen
- **Live-TTL 1200 ms vs. Poll „1 s + Arbeit“** taucht dreimal auf: Jungle-/Relic-Tracker und Native-Minimap-Bridge.
  Ein gemeinsamer Fix (Intervall ab Request-Start oder TTL ≈ 2,5 s) trifft alle drei.
- **Overlay-Frame-Kosten**: Store-Klon pro Frame, Modelle aus Roh-JSON pro Frame, verstecktes Loadscreen-Fenster
  wird pro Frame gemalt — zusammen behandeln.
- **Katalog-Klone in der App** (Profil, Champion-Kette, Builds/Champs): ein `Rc<Assets>`/`Rc<ItemDb>` je Ladevorgang.
- **Pending-Queue im PrefStore**: Doppel-Entfernung (Echo + Erfolg) und Overlay-Timeout-Rollback hängen zusammen.

## Befunde (61)

| # | Severity | Kind | Slice | Titel |
|---|---|---|---|---|
| 01 | high | bug | AppShellState | [The fullscreen warning modal can't be closed while the hint is active](issues/01-the-fullscreen-warning-modal-cant-be-closed-while-the-hint-i.md) |
| 02 | high | bug | JsTooling | [CI `windows` job: `npm test` fails on a clean checkout and skips every Rust step after it](issues/02-ci-windows-job-npm-test-fails-on-a-clean-checkout-and-skips.md) |
| 03 | high | bug | JsTooling | [`live:build` / `launch-latest.ps1 -Sync` never copies `companion-overlay.exe` into `%OUT%`](issues/03-live-build-launch-latest-ps1-sync-never-copies-companion-ove.md) |
| 04 | medium | perf | AppPages | [Profile tab copies the whole static catalog once per component, so up to 100 copies per match list](issues/04-profile-tab-copies-the-whole-static-catalog-once-per-compone.md) |
| 05 | medium | perf | AppPages | [Champion-page chain rebuilds `ItemDb` from the raw rows and deep-clones `Assets` many times on every champion pick](issues/05-champion-page-chain-rebuilds-itemdb-from-the-raw-rows-and-de.md) |
| 06 | medium | contract | AppPages | [Settings import leaves the app's storage mirror stale, and later edits overwrite the imported data](issues/06-settings-import-leaves-the-apps-storage-mirror-stale-and-lat.md) |
| 07 | medium | perf | AppShellState | [`PetHost` re-renders every second and rebuilds its ~24 KB JS script, even with the pet switched off; its two page timers keep messaging Rust ~9 times a second](issues/07-pethost-re-renders-every-second-and-rebuilds-its-24-kb-js-sc.md) |
| 08 | medium | bug | BackendCore | [Queue-mode refetch is thrown away because it runs before `current_lcu` is set](issues/08-queue-mode-refetch-is-thrown-away-because-it-runs-before-cur.md) |
| 09 | medium | bug / contract | BackendCore | [Any one failed history page empties the whole profile match list](issues/09-any-one-failed-history-page-empties-the-whole-profile-match.md) |
| 10 | medium | bug | BackendPersistence | [Restoring game.cfg brings back the first backup ever made and throws away later settings](issues/10-restoring-game-cfg-brings-back-the-first-backup-ever-made-an.md) |
| 11 | medium | bug | BackendPersistence | [The native minimap TTL (1200 ms) is shorter than a normal live-poll cycle, so markers drop out](issues/11-the-native-minimap-ttl-1200-ms-is-shorter-than-a-normal-live.md) |
| 12 | medium | contract | BackendProviders | [Mobalytics reports the rank in its own format, not the app's](issues/12-mobalytics-reports-the-rank-in-its-own-format-not-the-apps.md) |
| 13 | medium | bug / perf | BackendProviders | [The pick advisor loses op.gg matchups whenever the separate `/synergies` request fails](issues/13-the-pick-advisor-loses-op-gg-matchups-whenever-the-separate.md) |
| 14 | medium | bug | BackendVision | [Live-data freshness TTL is only 200 ms longer than the live poll's period, so one slow poll wipes the jungle and relic trackers](issues/14-live-data-freshness-ttl-is-only-200-ms-longer-than-the-live.md) |
| 15 | medium | bug (it matches the spec; the spec itself defeats the feature) | BackendVision | [The relic countdown cannot start when the picker is visible on the minimap, and a champion passing over the relic cancels a running one](issues/15-the-relic-countdown-cannot-start-when-the-picker-is-visible.md) |
| 16 | medium | bug | CoreDomain | [The Arena history filter misses Arena games from queues 1710 and 1740](issues/16-the-arena-history-filter-misses-arena-games-from-queues-1710.md) |
| 17 | medium | bug | CoreDomain | [The LP delta chip compares LP across divisions and can show the wrong sign](issues/17-the-lp-delta-chip-compares-lp-across-divisions-and-can-show.md) |
| 18 | medium | bug + perf | CoreOverlayModels | [Pet grid isn't limited to the viewport or to scroll containers, so the pet's target can be off-screen](issues/18-pet-grid-isnt-limited-to-the-viewport-or-to-scroll-container.md) |
| 19 | medium | bug | CoreOverlayModels | [The timeline shows a 5:00 dragon timer when soul point is already proven (real spawn is 6:00)](issues/19-the-timeline-shows-a-5-00-dragon-timer-when-soul-point-is-al.md) |
| 20 | medium | perf | CoreOverlayModels | [The overlay rebuilds every model from raw JSON on every egui frame, at 60 Hz while the jungler is MIA](issues/20-the-overlay-rebuilds-every-model-from-raw-json-on-every-egui.md) |
| 21 | medium | bug (a gate that passes without checking) | JsTooling | [The manifest-registration drift check cannot see single-quoted or template titles; 15 tests are silently left out of the gate](issues/21-the-manifest-registration-drift-check-cannot-see-single-quot.md) |
| 22 | medium | bug (a gate that passes without checking) | JsTooling | [`forbidOnly` is only on under `CI`, but the app family only runs locally](issues/22-forbidonly-is-only-on-under-ci-but-the-app-family-only-runs.md) |
| 23 | medium | contract (CI gap) | JsTooling | [CI never runs clippy or tests on the app's Windows-only code](issues/23-ci-never-runs-clippy-or-tests-on-the-apps-windows-only-code.md) |
| 24 | medium | perf | OverlayIpcWin | [Every frame deep-copies the whole overlay store and re-parses JSON prefs, at up to 60 fps](issues/24-every-frame-deep-copies-the-whole-overlay-store-and-re-parse.md) |
| 25 | medium | perf | OverlayIpcWin | [The hidden loadscreen window is fully painted and buffer-swapped on every overlay frame](issues/25-the-hidden-loadscreen-window-is-fully-painted-and-buffer-swa.md) |
| 26 | medium | contract | OverlayIpcWin | [The overlay's 5 s request timeout is shorter than the host's own budgets; item icons that time out fail for the rest of the session, and a slow storage write is wrongly rolled back](issues/26-the-overlays-5-s-request-timeout-is-shorter-than-the-hosts-o.md) |
| 27 | low-medium | perf / resource | BackendCore | [Jungle tracker publishes a fresh snapshot on every failed live poll, forever](issues/27-jungle-tracker-publishes-a-fresh-snapshot-on-every-failed-li.md) |
| 28 | low-medium | perf / resource | BackendCore | [`minimap_hud` does a registry lookup and path probes every second in game, and logs a warning every second when game.cfg is not found](issues/28-minimap-hud-does-a-registry-lookup-and-path-probes-every-sec.md) |
| 29 | low | bug | AppPages | [Collection cache keeps "client offline" and failed answers for the whole session](issues/29-collection-cache-keeps-client-offline-and-failed-answers-for.md) |
| 30 | low | perf | AppPages | [Whole-store subscriptions and per-render clones in the Builds and Champs tabs](issues/30-whole-store-subscriptions-and-per-render-clones-in-the-build.md) |
| 31 | low | perf | AppShellState | [Writes that change no value still notify every reader of the whole prefs store](issues/31-writes-that-change-no-value-still-notify-every-reader-of-the.md) |
| 32 | low | perf | BackendCore | [Collection metadata caches deep-clone multi-MB JSON on every call](issues/32-collection-metadata-caches-deep-clone-multi-mb-json-on-every.md) |
| 33 | low | bug | BackendCore | [`Retry-After` with a huge numeric value panics](issues/33-retry-after-with-a-huge-numeric-value-panics.md) |
| 34 | low | bug | BackendPersistence | [game.cfg is rewritten in place, and its line endings change](issues/34-game-cfg-is-rewritten-in-place-and-its-line-endings-change.md) |
| 35 | low | bug | BackendPersistence | [`Storage::is_initialized` reports false forever once the connection mutex is poisoned](issues/35-storage-is-initialized-reports-false-forever-once-the-connec.md) |
| 36 | low | concurrency | BackendPersistence | [Window jobs that assume the UI thread run concurrently on the blocking pool](issues/36-window-jobs-that-assume-the-ui-thread-run-concurrently-on-th.md) |
| 37 | low | contract | BackendPersistence | [Merge import silently replaces the local Riot API key](issues/37-merge-import-silently-replaces-the-local-riot-api-key.md) |
| 38 | low | bug | BackendPersistence | [Loading-screen stats that fail are never retried, and mastery requests use summoner id 0](issues/38-loading-screen-stats-that-fail-are-never-retried-and-mastery.md) |
| 39 | low | perf (redundant network I/O) | BackendProviders | [The Trends tab re-downloads the op.gg page the build view already fetched](issues/39-the-trends-tab-re-downloads-the-op-gg-page-the-build-view-al.md) |
| 40 | low | perf | BackendProviders | [Match history sync can stay in full 10-page mode forever after the v4 migration](issues/40-match-history-sync-can-stay-in-full-10-page-mode-forever-aft.md) |
| 41 | low | perf | BackendProviders | [Every item table load parses the large CommunityDragon files from disk twice, blocking an async worker](issues/41-every-item-table-load-parses-the-large-communitydragon-files.md) |
| 42 | low | bug (parsing robustness) | BackendProviders | [One malformed `"data":[` array anywhere on the op.gg Trends page fails the whole page](issues/42-one-malformed-data-array-anywhere-on-the-op-gg-trends-page-f.md) |
| 43 | low | concurrency / perf | BackendProviders | [Image cache: shared temp file for concurrent fetches, and a blocking directory scan after every download](issues/43-image-cache-shared-temp-file-for-concurrent-fetches-and-a-bl.md) |
| 44 | low | security (path traversal; the caller is the app's own trusted in-process UI) | BackendProviders | [The `version` argument of static-data loads is used as a path without validation](issues/44-the-version-argument-of-static-data-loads-is-used-as-a-path.md) |
| 45 | low | bug | BackendVision | [A loaded jungle asset set can be silently discarded, which produces a false "Icon-Lader beendet" and a 15 s delay](issues/45-a-loaded-jungle-asset-set-can-be-silently-discarded-which-pr.md) |
| 46 | low | bug | BackendVision | [A failed tier refresh replaces a good tier index with an empty one](issues/46-a-failed-tier-refresh-replaces-a-good-tier-index-with-an-emp.md) |
| 47 | low | perf | BackendVision | [WGC frame pool hands each tick a frame about one tick old](issues/47-wgc-frame-pool-hands-each-tick-a-frame-about-one-tick-old.md) |
| 48 | low | bug (i18n) | CoreDomain | [Stat shard names are hard-coded in German for every UI language](issues/48-stat-shard-names-are-hard-coded-in-german-for-every-ui-langu.md) |
| 49 | low | concurrency | CoreDomain | [`PrefStore` can drop a pending write twice: own echo and success both remove one](issues/49-prefstore-can-drop-a-pending-write-twice-own-echo-and-succes.md) |
| 50 | low | resource | CoreDomain | [`MetaChain` keeps every meta request that waited for the manifest, forever](issues/50-metachain-keeps-every-meta-request-that-waited-for-the-manif.md) |
| 51 | low | contract (i18n) | CoreOverlayModels | [Objective labels are hard-coded German and never translated](issues/51-objective-labels-are-hard-coded-german-and-never-translated.md) |
| 52 | low | bug (flaky) | JsTooling | [The runtime-replay test waits a fixed 350 ms instead of using the mock's own settle hook](issues/52-the-runtime-replay-test-waits-a-fixed-350-ms-instead-of-usin.md) |
| 53 | low | bug | JsTooling | [Exported `VITE_PORT` or `NEXT_PORT` puts the test server and Playwright on different ports](issues/53-exported-vite-port-or-next-port-puts-the-test-server-and-pla.md) |
| 54 | low | bug (a gate that passes without checking) | JsTooling | [On Windows CI the boundaries "no include from tools/" check only covers `tools/preview` and `tools/standalone`](issues/54-on-windows-ci-the-boundaries-no-include-from-tools-check-onl.md) |
| 55 | low | contract (CI gap) | JsTooling | [`gates.sh js` misses part of the tooling it claims to check](issues/55-gates-sh-js-misses-part-of-the-tooling-it-claims-to-check.md) |
| 56 | low | resource | JsTooling | [`test:standalone` needlessly starts the 5174 web server](issues/56-test-standalone-needlessly-starts-the-5174-web-server.md) |
| 57 | low | bug | JsTooling | [The standalone source hash depends on the platform](issues/57-the-standalone-source-hash-depends-on-the-platform.md) |
| 58 | low | resource | JsTooling | [Mount-gate responses leak in the dev/test server](issues/58-mount-gate-responses-leak-in-the-dev-test-server.md) |
| 59 | low | concurrency | OverlayIpcWin | [After a request times out, the overlay stays connected but every later command fails silently, and nothing restarts it](issues/59-after-a-request-times-out-the-overlay-stays-connected-but-ev.md) |
| 60 | low | perf | OverlayIpcWin | [Large pipe messages are scanned quadratically for the newline and parsed twice](issues/60-large-pipe-messages-are-scanned-quadratically-for-the-newlin.md) |
| 61 | low | security | OverlayIpcWin | [The overlay connects to whoever owns the pipe name, so a squatter can hijack or block the connection](issues/61-the-overlay-connects-to-whoever-owns-the-pipe-name-so-a-squa.md) |
