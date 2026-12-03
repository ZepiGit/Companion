# 03 — `live:build` / `launch-latest.ps1 -Sync` never copies `companion-overlay.exe` into `%OUT%`
Status: resolved
Severity: high
Kind: bug
Confidence: confirmed (traced)
Slice: JsTooling
Type: task

- Location: scripts/launch-latest.ps1:42, 143-144, 165-172; scripts/live-build.mjs:214-216; crates/companion-app/src/desktop/host.rs:664-668, 614-640
- What: `live-build.mjs` builds `companion-overlay` in release mode, then calls `launch-latest.ps1 -Sync`. `Sync-LiveBuild` only handles `lol-companion*.exe` (`Find-AllCompanionExes` filter), the `assets/` folder and `WebView2Loader.dll`. Nothing copies `companion-overlay.exe`. The app spawns the overlay only from `current_exe().parent().join("companion-overlay.exe")`. CLAUDE.md:199 says `%OUT%\companion-overlay.exe` sits beside the live exe.
- Trigger: Run `npm run live:build`, then start `%OUT%\lol-companion.exe` with the default settings (a missing `overlayRenderer_v1` means native). `run_child` fails with NotFound and `supervise` retries every 5 s forever, logging a warn each time, and no overlay ever appears. If an older overlay exe was left in `%OUT%` by hand, it never gets updated and runs against a newer app protocol.
- Fix sketch: In `Sync-LiveBuild`, copy `companion-overlay.exe` from the same release directory into `$outDir` and `$buildDir` with `Copy-LockedSafe`. Include its mtime in the "already current" decision.

## Comments

- 2026-12-03 — fixed: launch-latest.ps1 -Sync also synced companion-overlay.exe; superseded by the single-exe change (the overlay now runs from lol-companion.exe).
