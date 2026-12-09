# PerfAB — Companion A/B frame pacing

Initial settings dumped at approximately 2026-12-08 20:24 UTC with `node .scratch/perf-swarm/cdp.cjs dump`. Initial values: jungle-enabled **on**, jungle-heatmap **on**, jungle-callouts **off**; overlay-master-toggle, item-progress-toggle, skills-toggle, itemdiff-toggle, timers-toggle, inhibitors-toggle, wards-toggle, jungle-route-toggle **on**. Other settings untouched: alpha 65; mayhem off; loadscreen on; relic off. Callouts-off condition is skipped because it was already off.

Each capture uses `PM_SESSION=PerfAB bash .scratch/perf-swarm/pm.sh ab_<label> 45`; raw data `.scratch/perf-swarm/pm/ab_<label>.csv`. UTC start is printed immediately before invoking the sampler (actual first present follows sampler startup). Spikes are the script's per-capture threshold, frame time >2.5 × that capture's mean; this changing threshold limits comparison of raw counts. PresentMode counts: HC = Hardware Composed: Independent Flip; HI = Hardware: Independent Flip.

| Condition | UTC start | Frames | Avg ms | p99 ms | p999 ms | Max ms | Spikes | PresentMode mix |
|---|---|---:|---:|---:|---:|---:|---:|---|
| Baseline (previous game) | 2026-12-08T20:24:27Z | 9817 | 4.58 | 14.12 | 17.26 | 19.56 | 269 | HC 8922; HI 895 |
| jungle-enabled off (previous game) | 2026-12-08T20:25:44Z | 10525 | 4.27 | 6.26 | 9.10 | 12.53 | 2 | HC 9825; HI 700 |
| jungle-heatmap off (previous game) | 2026-12-08T20:28:21Z | 10354 | 4.34 | 13.37 | 16.98 | 40.52 | 138 | HC 9627; HI 727 |
| overlay-master off (**excluded: intergame**) | 2026-12-08T20:29:14Z | 1224 | 9.16 | 15.41 | 16.38 | 16.50 | 0 | HC 561; HI 663 |
| Baseline (new game) | 2026-12-08T20:31:45Z | 10744 | 4.19 | 5.26 | 6.09 | 10.39 | 0 | HC 10362; HI 382 |
| jungle-enabled off, repeat | 2026-12-08T20:32:45Z | 10189 | 4.41 | 13.38 | 15.66 | 17.43 | 235 | HC 9647; HI 542 |
| jungle-heatmap off, repeat | 2026-12-08T20:33:43Z | 8199 | 5.48 | 14.86 | 16.47 | 25.86 | 307 | HC 6784; HI 1415 |
| overlay-master off (new game) | 2026-12-08T20:34:35Z | 6088 | 7.39 | 15.49 | 18.23 | 34.13 | 6 | HC 3535; HI 2553 |
| item-progress off | 2026-12-08T20:35:41Z | 10291 | 4.37 | 6.12 | 21.73 | 60.03 | 35 | HC 9503; HI 788 |
| skills off | 2026-12-08T20:36:29Z | 10116 | 4.45 | 6.29 | 7.53 | 8.87 | 0 | HC 9231; HI 885 |
| itemdiff off | 2026-12-08T20:37:17Z | 10655 | 4.22 | 5.46 | 10.60 | 27.47 | 11 | HC 9911; HI 744 |
| timers off | 2026-12-08T20:38:04Z | 10686 | 4.21 | 5.49 | 6.51 | 8.00 | 0 | HC 9932; HI 754 |
| inhibitors off | 2026-12-08T20:38:51Z | 8836 | 5.09 | 14.08 | 15.98 | 22.32 | 716 | HC 7662; HI 1174 |
| wards off | 2026-12-08T20:39:39Z | 10709 | 4.20 | 5.33 | 6.66 | 22.52 | 2 | HC 10206; HI 503 |
| jungle-route off | 2026-12-08T20:40:26Z | 10762 | 4.18 | 5.23 | 6.52 | 7.47 | 0 | HC 10419; HI 343 |
| Baseline end of requested sequence | 2026-12-08T20:41:36Z | 10733 | 4.19 | 5.32 | 6.52 | 10.80 | 1 | HC 10311; HI 422 |
| overlay-master off, repeat | 2026-12-08T20:42:39Z | 10761 | 4.18 | 5.24 | 5.93 | 6.93 | 0 | HC 10481; HI 280 |
| item-progress off, repeat | 2026-12-08T20:43:27Z | 10715 | 4.20 | 5.41 | 6.20 | 12.12 | 1 | HC 10096; HI 619 |
| skills off, repeat | 2026-12-08T20:44:14Z | 10684 | 4.21 | 5.49 | 6.80 | 8.36 | 0 | HC 10077; HI 607 |
| itemdiff off, repeat | 2026-12-08T20:45:01Z | 10760 | 4.18 | 5.24 | 6.35 | 8.02 | 0 | HC 10496; HI 264 |
| inhibitors off, repeat | 2026-12-08T20:45:49Z | 8778 | 5.12 | 15.15 | 17.12 | 26.77 | 758 | HC 7590; HI 1188 |
| Baseline after divergent repeats | 2026-12-08T20:46:35Z | 10443 | 4.31 | 12.65 | 14.48 | 22.04 | 110 | HC 9790; HI 653 |
| wards off, repeat | 2026-12-08T20:47:47Z | 10749 | 4.19 | 5.35 | 6.47 | 7.94 | 0 | HC 10337; HI 412 |
| Final restored baseline | 2026-12-08T20:48:33Z | 10665 | 4.22 | 5.57 | 6.97 | 19.70 | 3 | HC 10120; HI 545 |

Each completed condition was immediately restored, with CDP readback true. Heatmap's initial toggle failed because the card details were collapsed; no capture ran and dump confirmed heatmap still true. Expanding only that card made the toggle available.

At 20:29 UTC Main reported the previous game had ended and a new game was starting. At 2026-12-08T20:29:48.829Z the live-client gamestats endpoint returned ECONNREFUSED. The overlay-master-off capture started at 20:29:14Z overlaps the between-game interval and is **not representative**; it will be repeated after live-client gameTime >60. All prior rows are retained as observations, not proof of causality. [INFERENCE] Their game phase is uncontrolled, and the tracker-off improvement needs replication against a same-game baseline.

Known external confound reported by Main: python headroom-ai proxy PID 1996 can peak at up to seven CPU cores with agent traffic. It is not changed by this experiment.

## Final restoration

After the final restored baseline, `cdp.cjs dump` was run successfully. All settings match the initial dump: tracker and heatmap on, callouts off, master and all seven tested panel switches on; alpha 65, F9/F10 build hotkeys, original always/hold modes and Tab bindings, loadscreen flags and calibration 100/0/0, lost-after 20, mayhem/relic off unchanged. Individual switches were restored directly after each capture. No product files were changed, no build/tests run, and no apps restarted.

## Interpretation limits

- New-game readiness was confirmed at 2026-12-08T20:31:40.383Z, gameTime 66.2749, CLASSIC. Every following row uses that game; no game interaction or focus change was performed.
- The first tracker-off apparent improvement did not reproduce: p99 was 6.26 ms in the previous-game off capture but 13.38 ms in the new-game off capture. It does not establish a tracker cause.
- Overlay-master-off likewise varied from 7.39 ms average / 15.49 ms p99 to 4.18 / 5.24. Item-progress and itemdiff outliers disappeared in repeats. [INFERENCE] This is consistent with uncontrolled game/load variation, not evidence that disabling those features worsens or cures pacing.
- Inhibitors-off repeated high tails (14.08 then 15.15 ms p99), but the restored baseline itself later reached p99 12.65 ms. No causal claim is supported by this sequential, uncontrolled experiment.
- PerfFrames reported 13–16 ms display spikes near several A/B start anchors. A toggle occurs before each anchor, and each anchor starts another ETW session. Toggle click milliseconds were not logged. The timestamps cannot distinguish a settings-change effect from ETW session overhead. This sampling interference is a further confound.
- The CDP script opens Settings → Overlay and may scroll its own WebView; it does not change Windows foreground. The disclosure expansion is UI-only, not a feature setting. No hold modes/hotkeys/ranges were edited.

