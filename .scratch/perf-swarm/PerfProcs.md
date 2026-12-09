# PerfProcs — CPU contention, threads, faults and I/O

## Evidence and scope

Read-only measurement; no windows activated, input sent, processes stopped, settings changed, builds or tests run. All times below UTC on 2026-12-08. CPU percentages are **percent of one logical processor**: 100% = one fully occupied logical processor, 1600% = all 16. Divide by 16 for Task Manager's total-machine CPU percentage.

- **Round 1:** 20:24:36.279–20:28:35.513, 120 snapshots / 119 CPU deltas; mean interval 2.01 s, p95 2.02 s, max 2.03 s. League PID 16496; Companion main 18288, overlay 15276; busiest WebView2 helper 21628 (renderer, child of Companion browser 34460).
- **New round:** explicitly waited for Live Client `gamestats.gameTime > 60`; ready at 20:31:42.643, gameTime 68.53. Sampling **20:32:09.879–20:35:07.755**, 89 snapshots / 88 CPU deltas; mean interval 2.02 s, max 2.42 s. Re-resolved League PID **9460**. Companion/WebView PIDs unchanged.
- 20:29:07–20:31:06 CIM fallback run overlaps the between-game transition and is **not used as representative in-game evidence**.
- Source artifacts: `PerfProcs-raw.jsonl`, `PerfProcs-round2-raw.jsonl`, `PerfProcs-meta.json`, `PerfProcs-round2-meta.json`, `PerfProcs-thread-names.json`, `PerfProcs-files.jsonl`; derived first-round process summary `PerfProcs-summary.json`. Scripts alongside these make the measurement reproducible. Metadata command lines may contain private application arguments; do not publish raw metadata indiscriminately.

### Measurement limits

`Get-Process.TotalProcessorTime` and `.Threads.TotalProcessorTime` deltas are observed CPU consumption, not scheduler wait or call stacks. Common accounting increments were 15.625 ms (~0.78 percentage points per 2 s), so tiny individual-thread values are quantized. `GetThreadDescription` returned no names for the queried target threads; roles below explicitly marked [INFERENCE] are not symbolized stacks. Two-second sampling cannot resolve individual 166.7 ms capture / 200 ms retry / 250 ms repaint ticks or align any one such tick to a 4 ms frame.

The English `Processor`/`Process` Get-Counter objects were unavailable on this German Windows installation (recorded error: specified object not found). Second-round core/fault/I/O measurements therefore use locale-independent `Win32_PerfFormattedData_PerfOS_Processor` / `PerfProc_Process`. Those are provider-formatted samples, not exactly the same interval as our CPU deltas. GPU counters returned status 0. Only GPU engine readings >=0.1% were retained; conditional averages for sparsely appearing engines are not whole-window averages. Process I/O includes pipes/network and cache I/O, **not just physical disk**; page faults include soft faults, **not just disk page-ins**. Protected/system process CPU may be inaccessible; zero reported for them cannot exonerate driver activity.

## 1. Companion and WebView threads

### Per-process CPU

|Process / PID|Round 1 mean / p95 / max|New round mean / p95 / max|
|---|---:|---:|
|Companion main 18288|4.09 / 7.76 / 10.09%|2.96 / 5.47 / 7.76%|
|Overlay 15276|1.30 / 3.88 / 5.45%|0.78 / 3.11 / 6.21%|
|WebView renderer 21628|2.59 / 8.54 / 17.11%|3.46 / 12.43 / 17.12%|
|WebView browser 34460|0.90 / 3.12 / 6.21%|0.67 / 2.03 / 5.43%|
|WebView GPU helper 16612|0.41 / 1.56 / 2.33%|0.43 / 1.56 / 5.43%|

Main + overlay averaged **5.39% of one core** in round 1 (~0.34% machine) and **3.74%** in the new round (~0.23% machine). Adding the three WebView rows gives ~9.29% / 8.30% of one core. This is small sustained CPU consumption; it does not exclude short blocking, GPU synchronization, or frame-sensitive wakeups.

### Hottest individual threads

All values one-core CPU; table gives mean / p95 / max across 2 s deltas.

|PID / TID|Round 1|New round|Observed pattern / role|
|---|---:|---:|---|
|18288 / **20404**|1.55 / 3.10 / 5.46%|1.19 / 2.33 / 2.70%|Steady low baseline; positive in 118/119 first-round bins. [INFERENCE] Main/UI/event work, not capture-exclusive.|
|18288 / **28132**|1.26 / 3.12 / 3.91%|0.82 / 3.23 / 3.88%|Capture-dependent, disappears completely when jungle capture off; strongest role attribution below.|
|18288 / 25112|0.18 / 0.78 / 2.34%|0.10 / 0.78 / 1.55%|Intermittent shared worker; no reliable task attribution.|
|18288 / 24128|0.12 / 0.78 / 1.56%|0.10 / 0.78 / 1.56%|Intermittent shared worker.|
|15276 / **7136**|0.72 / 2.31 / 3.12%|0.49 / 1.56 / 3.88%|Oldest overlay thread; [INFERENCE] eframe event/render main thread. Bursty low consumption.|
|15276 / 35772|0.22 / 1.55 / 2.34%|0.06 / 0.78 / 1.55%|Intermittent worker; no reliable pipe/retry identification.|
|15276 / 32504|0.20 / 0.78 / 1.56%|0.13 / 0.78 / 0.78%|Intermittent worker; no reliable task identification.|
|15276 / 26000|0.10 / 0.78 / 0.78%|0.05 / 0.78 / 0.78%|Low shared runtime work.|
|21628 / **7864**|1.42 / 3.11 / 12.44%|1.62 / 5.44 / 7.78%|Oldest renderer thread, bursty; [INFERENCE] renderer main thread.|
|21628 / 25992|0.18 / 0.78 / 2.33%|0.15 / 0.78 / 0.78%|Intermittent helper.|
|21628 / 22064|0.16 / 0.78 / 1.56%|0.27 / 0.78 / 3.10%|Intermittent helper.|

### Jungle capture attribution from the log + natural A/B changes

Companion log `companion.2026-12-08.log` records:
- 20:25:08.763 `waiting_foreground`; 20:25:15.642 `capturing`.
- **20:25:43.681 capture stopped**, `Beobachtung nicht angefordert`; 20:25:43.691 status `off`.
- **20:26:30.594 capture started**, 380×380 ROI, status `capturing`.

I did not cause these changes. First-round bins separated away from transitions:

|Segment UTC|Bins|Main CPU|TID 28132|TID 20404|Overlay CPU|Renderer CPU|
|---|---:|---:|---:|---:|---:|---:|
|Capture on 20:24:38–20:25:08|15|4.71%|1.45%|1.66%|0.98%|1.76%|
|Capture off 20:25:46–20:26:28|21|2.37%|**0.00%**|1.22%|1.15%|2.26%|
|Capture on 20:26:34–20:28:36|61|4.36%|1.58%|1.52%|1.18%|2.75%|

**[INFERENCE, strong] TID 28132 is the jungle-tracker capture/detection worker.** Its complete off-state silence and restart are a much better discriminator than guessing from CPU periodicity. Capture costs ~1.5% one core on that thread; observed total main-process on/off difference ~2.0–2.3 percentage points is not a controlled isolated causal estimate because other activity changed too.

Relevant current-code anchors (not claims that every symbol ran):
- `crates/companion-backend/src/jungle_tracker.rs:22`: `CV_TICK = 166_666_667 ns` (~6 Hz); named dedicated worker at :1305–1307; fresh-frame acquisition/detection :1713–1729; publication guard :1799; remaining-tick sleep :1888–1889.
- `crates/companion-overlay/src/app.rs:60,490–523`: visible idle repaint 250 ms, shortened by panel expiry/jungler wakes; pipe events request repaint separately. No proof of a high-frequency repaint loop from thread counters.
- `crates/companion-overlay/src/cli.rs:115,960,1053–1055`: 200 ms window retry applies window state. Overlay TID association cannot be isolated at 2 s resolution.
- `crates/companion-backend/src/live_client.rs:16,344`: active live poll starts ~1 s apart; invalid-clock branch :154 uses 250 ms. LCU websocket/live polling use async runtime workers, so assigning one OS worker TID exclusively to either would be incorrect without stacks.
- Image cache disk writes: `crates/companion-backend/src/image_cache.rs:80`; recommendation cache background persistence: `recommendations/cache.rs:64–67,115–144` (30 s minimum write interval, dirty/coalesced, blocking pool). SQLite and cache work cannot be separated from generic worker CPU with this evidence.

## 2. System-wide contenders

### Material sustained CPU (one-core percentages)

|Process / PID|Round 1 mean / max|New round mean / max|
|---|---:|---:|
|League game 16496 → 9460|150.17 / 193.04%|99.19 / 176.76%|
|**python 1996 (headroom-ai proxy)**|**141.23 / 705.85%**|**55.82 / 609.10%**|
|**LeagueClient 5408**|**62.58 / 70.66%**|**62.26 / 69.14%**|
|**LeagueClientUx 25208**|**34.89 / 49.69%**|**33.69 / 50.35%**|
|**LeagueClientUxRender 16452**|**28.02 / 42.92%**|**26.62 / 42.80%**|
|OMP 30664|9.18 / 30.24%|6.51 / 30.26%|
|Herdr app 2504 (window class Zed::Window)|7.38 / 17.10%|7.78 / 13.25%|
|Discord 29428|5.86 / 21.74%|4.89 / 9.35%|
|audiodg 26820|2.30 / 10.10%|2.42 / 9.35%|
|**This sampler PowerShell** 25716 → 35116|11.51 / 38.01%|11.06 / 33.57%|

Sampler overhead ~0.7% of the machine is a real measurement confound; do not attribute it to Companion. The auxiliary 2 s file watcher averaged 0.13% one core. No busy loops were used.

Python command inventory identifies `uv/tools/headroom-ai/Scripts/python.exe` → `headroom.exe`; parent PID 4112. Main independently identified this as the agents' token proxy on port 8787. **External agent traffic, not Companion.** Round-1 p95 **609.35% one core**, round-2 p95 **326.48%**. Individual high-proxy bins: 20:24:44.322 705.85%; :46.327 687.48%; 20:26:30.836 657.99%; 20:27:25.103 632.17%.

Other processes crossing 1% in at least one 2 s bin are retained in the raw/summary artifacts. First-round additional peaks: RiotClientServices 23.27%, AMDRSServ 13.18%, python 35132 25.63%, OMP 5372 6.98%, Herdr-core 29116 5.44%, node 26912 6.24%, node 23400 3.90%, MSIAfterburner 3.12%, explorer 3.89%, OMP 22328 3.12%, OMP 28300 2.34%, esrv 3.12%, Brave 13176/25564 2.33% each; PresentMon instances 1.55–3.12%. Remaining threshold-crossers (max <4%): Riot Client 27736/35384, RustDesk, lghub_agent, Discord 4132/11632/DiscordSystemHelper, Herdr-core 4116/27020, pythonw 23796, Brave 23780/33152, OpenConsole, LeagueClientUxRender 25768/29228, syncthing, RadeonSoftware, OMP 32340, ssh 8624/32664, svchost 8856. These were individually low-mean; see `PerfProcs-summary.json` for exact PID mean/p95/max.

New round additionally saw **brief agent CLI bursts near 20:35:05–20:35:08**: codex 21152 max 91.86%, codex 31260 max 74.98% (only two observed deltas each), claude 16552 61.18%, claude 26728 50.39%, python 17800 32.39%, python 15892 29.51% (one delta each). These are not sustained whole-window means; no exact tool attribution beyond process names. AMDRSServ peaked 19.33%, RadeonSoftware 6.19%, Brave 23780 6.23%. Node 33616/27612 max 5.45/4.67%. Full all-process deltas are in round-2 raw artifact.

No cargo/rustc process observed in either inventory/sample window. MsMpEng 5520 and vgc 20624 returned zero CPU deltas; that does not measure Vanguard/Defender driver CPU. No separate Zed process observed; the logged `Zed::Window` owner 2504 is `herdr-app.exe`.

### Logical-processor load, second round

|Logical CPU|Mean / max busy|Logical CPU|Mean / max busy|
|---|---:|---|---:|
|0|54.45 / 100%|8|30.79 / 100%|
|1|57.08 / 100%|9|32.06 / 93%|
|2|52.55 / 100%|10|21.04 / 100%|
|3|60.12 / 100%|11|19.45 / 100%|
|4|40.19 / 100%|12|6.80 / 100%|
|5|44.11 / 100%|13|6.31 / 93%|
|6|7.82 / 100%|14|6.45 / 100%|
|7|8.91 / 93%|15|6.72 / 93%|

Total mean **27.91%**, p95 **65%**, max **98%** (20:35:05.584). At that time the process delta includes codex 21152 91.9%, codex 31260 75.0%, League 150.6%; next sample includes both Claude starts. Counter-provider windows and process deltas differ; do not equate the 98% exactly to those deltas.

League's round-1 hottest TID 23176 alone averaged **85.37%** of one core (max 95.48%); next threads 22964 19.61%, 28644 12.33%. The game is strongly single-thread sensitive. Companion and League affinity masks were all **65535 (all 16 logical CPUs)**. **[INFERENCE] External workloads are eligible to share League's busy logical processors. Actual per-process core residency / same-core overlap is NOT proven**: aggregate per-core counters plus affinity do not identify which task ran there; ETW context-switch tracing would be needed. No affinity/settings were altered.

### GPU

League engine 3D round 1 mean/max **29.49/56.89%**, new round **17.09/40.28%**. Separate `Timer 0` engine mean/max 42.75/58.58% and 36.28/58.12%; do not sum overlapping engine utilization. DWM 3D mean/max 0.52/0.80%, then 0.38/0.83%; Herdr 3D 0.14/0.20%, then 0.16/0.28%. Companion overlay was recorded above 0.1% only 4/119 and 2/89 samples, max 0.14/0.115%. System Copy engine max 0.48/0.78%. No non-game engine exceeded 1% in recorded data. These counters do not exclude capture synchronization costs or unreported hardware/driver effects.

### Correlation with League frame spikes

`PerfProcs-correlate.cjs` joins our CPU intervals to `pm/frames_1.csv`, `frames_2.csv`, `frames_3.csv` using PerfFrames UTC anchors. Excluding the 20:25:08–20:25:16 focus transition, comparing >12 ms present OR display intervals:
- Proxy >=100% one-core: **42 bins, 19,058 frames, 5 qualifying rows** (~0.026%).
- Proxy <100% one-core: **68 bins, 31,812 frames, 6 qualifying rows** (~0.019%).
- Seven of the eight highest proxy bins had **zero** >12 ms rows; top bin 705.85% had max present interval 9.58 ms. One high-proxy bin had a >12 ms display interval while its max present interval was 8.98 ms.

**No clear temporal proof that the proxy caused these hitches.** The rate difference is tiny and uncontrolled; its heavy CPU bursts remain a credible *contention suspect*, not a confirmed hitch cause. PerfFrames anchors have unmeasured startup offset; 2 s CPU bins cannot establish sub-frame causality. One low-proxy max present interval was 141.11 ms; this alone is not attributable to proxy or Companion.

## 3. Page faults and I/O during the new active game

CIM samples 20:32:09–20:35:07:

|Counter|Main 18288 mean / p95 / max|Overlay 15276 mean / p95 / max|
|---|---:|---:|
|Page faults/s|0.43 / 0 / 28|113.93 / 1,984 / 2,097|
|I/O data B/s|6,043 / 5,739 / 441,210|1,008 / 5,541 / 18,013|
|I/O read B/s|4,980 / 359 / 438,937|1,004 / 5,541 / 18,013|
|I/O write B/s|1,063 / 5,541 / 19,430|4 / 0 / 359|

Overlay faults clustered at **20:32:12.300, :14.312, :16.327 (2,039/2,097/2,010 faults/s)** and **20:32:32.414, :34.430 (1,984/2,010)**. Associated I/O reads only ~4.4–5.3 KB/s, writes zero. **[INFERENCE] Soft allocation/mapping/touch faults are more plausible than heavy disk paging**, but hard-fault counters were not acquired, so this is not proven. There is no evidence here of a sustained high-throughput disk bottleneck.

File timestamp watcher covers **20:32:44–20:35:14**, with canonical SQLite under `%APPDATA%/dev.miche.lolcompanion` (source `crates/companion-backend/src/paths.rs:20–28`; startup opens `state.sqlite3`, `startup.rs:174`; WAL mode `storage.rs:282`). This corrects the initial LocalAppData-only file watch, which did not include the canonical database.

- `state.sqlite3-wal`: size stayed **4,120,032 B**, last-write time advanced at **20:32:44.824**, **20:33:31.022**, **20:33:42.967**, **20:34:29.176**. SQLite writes therefore **did occur during the game**, irregularly (46.2 / 11.9 / 46.2 s apart), not a demonstrated 6 Hz disk-write loop. Base SQLite 901,120 B and SHM 32,768 B metadata unchanged. WAL modifications can occur without size growth.
- `settings.json`: 132 → 133 B at **20:34:34.598**; possibly PerfAB's authorized settings experiments [INFERENCE], not assigned to a specific writer.
- `rec_cache.json`: first-round **732,914 → 755,526 B at 20:26:28.078**. By new round 763,630 B, last-write **20:30:38.870**; **no changes during file-watch window**. This cache did write in the first running game but not periodically throughout the observed new round.
- `mayhem_tiers.json`: 169,874 B, last-write **2026-12-07 22:18:50.882**; unchanged in both windows.
- Companion log first round **79,749 → 81,709 B** (+1,960 B), three observed flush/metadata changes around 20:25:36, 20:26:06, 20:26:38. Logged event times precede visible file metadata, consistent with buffered tracing [INFERENCE]. This is tiny throughput, not continuous per-frame logging.

## Ranked contention suspects

1. **External agents / headroom-ai proxy**, then transient agent CLI starts. Observed up to **7.06 cores** from one Python process; new-round total per-core counter reaches 98%. Highest scalable non-game burst load, vastly larger than Companion. **Not a confirmed hitch cause**; coarse PM correlation above is weak.
2. **League client background trio**, sustained **~1.22–1.25 cores while game runs**, far more CPU than Companion's entire measured process family. Especially LeagueClient 5408 ~0.62 core continuously. Credible background scheduling/cache competitor; no action taken.
3. **League's own near-one-core main thread + mixed foreground/compositor transitions.** Main game TID ~85% one core, making scheduling delay relevant even when total CPU is not saturated. Busy logical CPUs 0–5 but exact per-process residency unmeasured. Focus changes are a separate large confound per PerfFrames.
4. **Companion jungle capture/detection**, measurable **~1.5% one core dedicated thread** plus other downstream work. Very clear on/off attribution, but low absolute CPU; 2 s sampling does not expose per-tick latency or GPU capture waits. More plausible synchronization/frame-timing candidate than CPU-capacity bottleneck.
5. **WebView renderer + overlay updates**, renderer bursts to 17.1% one core per 2 s; native overlay ~0.8–1.3% average. Could affect timing, but no proof of a render/retry runaway or GPU saturation.
6. **SQLite/cache/log disk contention**, lower priority on current evidence: irregular WAL writes, one recommendation-cache rewrite, tiny logs, low I/O, soft-fault-like overlay clusters. No evidence of sustained physical-disk thrashing; no physical disk latency/hard-fault trace acquired.

**Bottom line:** Companion has measurable jungle-dependent CPU, but the measured CPU-budget pressure is dominated by unrelated agent traffic and the still-running League client. This report does not establish a causal culprit for Michel's stutter and makes no fixes.
