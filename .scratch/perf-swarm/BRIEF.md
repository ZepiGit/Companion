# Perf swarm — shared brief (read fully)

Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion; `CLAUDE.md` at the root explains crates).
Windows 11, Ryzen 7 7800X3D, AMD RX 9060 XT, 2560x1440 @ 240 Hz, League in Borderless (`WindowMode=2`).
A **real 5v5 League game is running right now** (Michel is playing). Companion build 46 runs from
`%OUT%\lol-companion.exe` (main process + `lol-companion.exe overlay --pipe ...` child), started with
`--remote-debugging-port=9333` (CDP for its settings UI).

Michel still feels stutter ("Ruckler") that he attributes to the jungle tracker / Companion. Goal of this phase:
**measure and find causes**. Do NOT fix anything yet.

## Hard rules (violating them ruins Michel's game)
- Never bring any window to the foreground, never send keys/mouse to League, never close/kill/restart League,
  Companion or any other app, never change Windows settings, never run builds/formatters/tests (they eat CPU
  next to the game and skew everyone's numbers).
- Only the agent named `PerfAB` may change Companion settings (via CDP). Everyone else is read-only on Companion.
- Keep your own sampling light (no tight loops; ≥1 s between samples unless the tool samples itself). No screenshots
  unless your task says so.
- PresentMon: always set a unique session name: `PM_SESSION=<yourname> bash .scratch/perf-swarm/pm.sh <label> <secs>`.
  Raw CSVs land in `.scratch/perf-swarm/pm/`. PresentMon exe:
  `$LOCALAPPDATA/Microsoft/WinGet/Packages/Intel.PresentMon.Console_Microsoft.Winget.Source_8wekyb3d8bbwe/presentmon.exe`.
- Write your findings to `.scratch/perf-swarm/<YourName>.md` (evidence first: numbers, timestamps, file:line;
  mark guesses `[INFERENCE]`). Final answer: ≤15 lines summary.

## What is already known (from earlier today, verify don't trust)
- Steady state with overlay + tracker on: League 239-240 fps, p99 ≈ 5.3 ms, max ≈ 7 ms over 2 min, no spikes.
- Before build 46, every show/hide of the full-screen overlay window caused 18-32 ms `Present` stalls (DWM plane
  rebuild: `Hardware Composed: Independent Flip` ↔ `Hardware: Independent Flip`). Build 46 keeps the window shown
  during a game and only empties it; measured 0 spikes on 4 toggles.
- Companion CPU earlier: main ≈ 3.6 % of one core, overlay child ≈ 0.7 %, WebView2 helpers ≈ 3 % total.
- League frame time is very close to the 240 Hz budget (≈4.2 ms); any foreign hitch shows.

## Tools in `.scratch/perf-swarm/`
- `pm.sh <label> <secs>` — PresentMon on League + summary (avg/p99/p999/max, spikes, PresentMode, spike times).
- `perf.ps1 -Seconds N` — CPU % of one core + working set per process (Companion, WebView2, League, DWM) and GPU
  engine utilisation per process.
- `cdp.cjs` (`node .scratch/perf-swarm/cdp.cjs state|dump|toggle <id> on|off|click <css>`) — PerfAB only.
- `zorder.ps1` — top-level windows above League with ex-styles.
- Companion log (tracing, UTC): `$LOCALAPPDATA/dev.miche.lolcompanion/logs/companion.<UTC date>.log`
  (overlay decisions, jungle capture start/stop, overlay child stderr lines `overlay: ...`).
- League's own log: newest folder under `/c/Riot Games/League of Legends/Logs/GameLogs/`, `*r3dlog*` (Focus Lost/Gained, PresentMode).
