# PW-1 — Skills and Wards overlay panels: report

Result: **I found no confirmed defect, so I changed no code.** Both chains match the pre-rewrite JS
(`git show 1474460^:ui/overlay.js`, `ui/ward-counter.js` and `ui/shared.js`) and the pre-rewrite backend
(`6d676bd^:src-tauri/src/live_client.rs`). The backend diff shows that `player_summary`, `player_items` and
the `abilities` builder are byte-identical; only the plumbing (`app.emit` → `events.publish_sync`) changed.
I regenerated no snapshots.

## Data chain: Skills (`#skills`)

1. Live Client `allgamedata` provides `activePlayer.abilities.{Q,W,E,R}.abilityLevel`, `activePlayer.level`
   and `allPlayers[me].championName`.
2. `crates/companion-backend/src/live_client.rs:257-264` builds `abilities`.
   `live_client.rs:280-312` publishes `live` with `inGame`, `champion`, `queueId`, `gameMode`, `mapId` and
   `modeVariant` (`live_context_bound`, :550-596).
3. The main window writes the saved order. `companion-core/src/draft_board/session.rs:1306-1318` emits
   `Effect::SkillOrder {order, priority, context: effective_context().to_json()}`.
   `companion-app/src/live/draft/mod.rs:431-434` then calls `data/builds.rs:243` `set_skill_order` and
   writes `skillOrder_v1`. The change reaches the overlay through the write queue, the backend storage and
   `app-storage-changed`. The overlay's prefs source is `"overlay"` and main's is `"main"`, so no echo filter
   drops the change.
4. The overlay process receives events through the host forwarding allowlist (`companion-app/src/desktop/host.rs:866-881`):
   Live, Locale and AppStorageChanged pass. It receives storage through `storage_initialize` at startup
   (`backend_pipe.rs:55-80`). The `locale` event, also replayed by `host.rs:430`
   `replay_runtime_snapshot`, starts `get_static_meta` (`cli.rs:980-986`, `catalog.rs`), which yields
   `ChampionTable`.
5. Model: `companion-core/src/overlay/skills.rs:144-187`. The champion is resolved by its normalized
   name or slug. The saved entry must match `mode` and `modeVariant` (null vs absent, :233-264). The next
   skill is `order[Q+W+E+R]`, and "maxed" means `spent >= order.len()`.
6. Gate: `gate.rs`. `skills_v1 != "0"` (default on), the master switch and the hold (default: hold Tab,
   `prefs.rs:635-662`, same as JS `holdConfigFor`). Freshness is `None`. The monitored keys include
   `skills` (`overlay_cards/hold.rs:186`, `registry.rs` OVERLAY_PANELS).
7. Layout: `layout.rs:61` anchor (640/1920, 846/1080), identical to JS `PANEL_ANCHOR`, clamped by `place_panel`.
8. Painter: `companion-overlay/src/panels/skills.rs`.

## Data chain: Wards (`#wards`)

1. `allPlayers[].{riotId|riotIdGameName|summonerName, team, championName, rawChampionName, items[].itemID/count/slot}`.
2. `live_client.rs:768-847` (`player_summary` and `player_items`) builds `players[]` with
   `{key, team, champion, championKey, items:[{id,count,slot}]|null}`. The top-level `team` and
   `sessionKey` (`live:N`) come from :114 and :209.
3. The overlay store (`store.rs:602` → `observe_wards`, :1185) folds every `live` event before any gate,
   using `companion-core/src/overlay/wards.rs` `update`. The rules are: decreases of 2055 count; a support
   item (3865/3866/3867/3869/3870/3871/3876/3877) makes the player untrackable for the rest of the session;
   an unknown inventory is not counted as a sale; a new `sessionKey` resets the counts.
4. Model: `WardsModel::build` (`wards.rs` around :285). It is hidden unless `inGame === true` and the
   roster is non-empty. A portrait needs an exact champion-table slug; the 2055 icon needs a patch.
5. Gate: `wards_v1 == "1"` (opt-in), the master switch and the hold (default Tab). Freshness is `None`.
6. Layout: anchor (220/1920, 684/1080). Painter: `panels/wards.rs`.

## Checks against the typical suspects (all proven unless marked)

- **Live Client field names:** identical to pre-rewrite (empty diff for `player_summary`/`player_items`,
  same `abilityLevel` reads).
- **Champion/skill mapping:** `context::normalize` reproduces the JS regex. The ChampionTable index walk
  and the context comparison are identical to `getSkillOrder`.
- **Real stored data** (read-only copy of `%APPDATA%\dev.miche.lolcompanion\state.sqlite3`): the Caitlyn
  entry (id 51) has an 18-entry order and context `{mode:"RIFT", modeVariant:null}`. A ranked live
  payload (`queueId 420`, CLASSIC, map 11, `modeVariant null`) normalizes to the same values, so the panel
  matches.
- **Level-up off-by-one:** none. `order[spent]` names the next point: level 1 with nothing spent gives
  `order[0]`, and 18 spent gives "maxed".
- **Item ids:** I checked them against the cached Data Dragon `16.24.1/en_US/item.json` (the current
  patch). 2055 is Control Ward. 3865/3866/3867 and 3869/3870/3871/3876/3877 are the whole World Atlas line
  (all `GoldPer` items on map 11 apart from 3400/4646). 3868 does not exist in 16.24.1.
- **Stale data after game end:** the backend publishes `{"inGame":false}` (`live_client.rs:335-340`).
  Both models hide, and the next game's `sessionKey` resets the counter.
- **Gate:** the defaults and the settings-card writes (`"1"`/`"0"`, `settings/overlay/runtime.rs:622`)
  are right. `set_monitored_keys` is pushed from the always-mounted settings overlay panel.
- **Off-screen at 1920×1080 / 2560×1440:** I ran a scratch full-shell probe (whole `OverlayApp`, kittest
  eframe, ranked-game payload, Michel's real `overlayHold_v1` and `overlayPanelPos_v1`), then deleted the
  probe. All placements are on screen:
  - At 1920×1080, skills sits at (640,846) and wards at (220,684). Michel's saved skills position
    (1162,1199) is clamped to y≈999.
  - At 2560×1440, skills sits at (853,1128) and wards at (293,912). Michel's skills position is used
    as saved.
  - With Tab up, nothing shows; with Tab down, both panels show; with hold "always", both show.
  - Wards field "Caitlyn, Control wards used: 1" after 2→1. Thresh with 3865 shows the untrackable dash.
  - Skills shows "Next: Q" for Q3/W1/E1/R1 (`order[6]` = Q).
  - PNGs and crops are in `.scratch/overlay-regression/pw1/`. I looked at them: plates, keys, badge
    and dash render as in the reviewed snapshots.
- **Translations:** all panel keys exist in en/de/es/ko (`i18n.json`).

## Observations (not fixed, no proof, CLAUDE.md rule 6)

- **Why Michel never saw the panels (proven from the store):** `skills_v1 = "0"` and `wards_v1 = "0"` in
  his `state.sqlite3`. Neither panel has an `overlayHold_v1` entry, so both are also hold-on-Tab by
  default. To test in game: switch both cards on, and either hold Tab or set the hold to "always".
- `[INFERENCE]` Champions whose R is ranked at level 1 (Karma, Jayce, Elise, Nidalee, Udyr) would show
  the skill one step too far ahead, because R counts as a spent point. This is pre-rewrite JS behaviour,
  not a regression, and has no Live Client sample.
- `[INFERENCE]` If the Live Client reports `rawChampionName` "FiddleSticks" while Data Dragon uses
  "Fiddlesticks", that champion gets no ward portrait. Only an exact slug matches, same as JS.
- `[INFERENCE]` The ward panel also shows in ARAM, where 2055 cannot be bought (item map 12 absent), so
  every field stays empty. Same as JS.
- `[INFERENCE]` The champion table only loads on a `locale` event (JS parity). After a failed
  `get_static_meta`, Skills stays hidden until the next `locale` event or a client restart.
- Many old `skillOrder_v1` entries carry no `context` (legacy writes) and deliberately never match.
  Each one is rewritten on its champion's next recommendation load.

## Changes

None. The scratch probe `crates/companion-overlay/tests/pw1_scratch.rs` was created, run and deleted.
The tree has no tracked modifications.

## Test commands and results (Windows, Git Bash)

- `cargo +stable-x86_64-pc-windows-gnu test -p companion-overlay --test panel_skills -j 6 -- --test-threads=1`
  → `test result: ok. 70 passed; 0 failed`
- `cargo +stable-x86_64-pc-windows-gnu test -p companion-overlay --test panel_wards -j 6 -- --test-threads=1`
  → `test result: ok. 51 passed; 0 failed`
- Scratch probe `--test pw1_scratch` → 1 passed, 8 PNGs written (then the file was removed).
- No fmt or clippy runs were needed: no source files changed.

## Snapshots

None regenerated, because no change was intended. I inspected the existing `skills_*` and `wards_*`
snapshots and `scenario_overlay-w2-wards_{1920x1080,2560x1440}`.
