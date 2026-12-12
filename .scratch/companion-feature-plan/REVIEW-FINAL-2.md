# Final Plan Gate 2 — re-check after the B1–B3 fixes

Reviewer: FinalPlanGate · 2026-12-12 · scope: the current `00-integration-sequence.md` and `02-situational-buy-recommendations.md` after PlanFixer's edits, checked against `REVIEW-FINAL.md` (B1–B3) and the current Rust tree.

## Verdict: APPROVED

B1, B2 and B3 are closed. No unrelated plan text changed. The verdicts of `REVIEW-FINAL.md` for 01, 04, 05, 06, 07 and 10 stay valid; 00 and 02 move from PARTIAL to PASS. 04 → 01 → 02 → 10 are no longer blocked by the plan text.

| Plan | Before | Now |
|---|---|---|
| 00 Integration sequence | PARTIAL | **PASS** |
| 01 Adaptive overlay profiles | PASS (waiting on B2/B3) | PASS, dependency met |
| 02 Situational buy | PARTIAL | **PASS** |
| 04 Overlay editor | PASS (waiting on B2/B3) | PASS, dependency met |
| 05 Notebook · 06 Patch · 07 Sources · 10 Pet | PASS | PASS, unchanged |

How I checked: read both plans in full, opened every source range the new text cites, fetched the official `16.24.1/item.json` read-only for the item facts, and replayed PlanFixer's edit list backwards against its pre-edit read. I ran no build, test or gate and edited nothing except this file. Line numbers in `REVIEW-FINAL.md` have shifted: its `00:25` import sentence is now `00:26`, `00:32` is now `00:33-35`, `00:36` → `00:39`, `00:38` → `00:41`, `02:27` → `02:29`.

---

## B1 — enemy evidence definition: CONFIRMED

- **Rule (`02:11`):** an enemy item counts only if it is allowed for the mode and `is_final && !consumable && gold >= COMPLETE_MIN_GOLD`. The plan reuses the existing 2200 threshold from `crates/companion-core/src/items/import.rs:18,79-84` and forbids a duplicate. The table header (`02:13`) now reads "mindestens ein solches Item mit dem Tag", so all five rules inherit it.
- **Source matches:** `COMPLETE_MIN_GOLD: i64 = 2200` (`import.rs:18`); the empty-search filter is `!item.consumable` plus `item.is_final && item.gold >= COMPLETE_MIN_GOLD` (`import.rs:79-84`). The fields exist as named (`items/db.rs:80,92,96`).
- **Starter cases tested (`02:29`):** own target `3031`, two different enemies each holding only `1055`, then only `2140`, then only `3047` → no alternative in all three.
- **The cases bite** (official catalog 16.24.1):

| Item | Gold | Tags | Why it would have fired | Excluded by |
|---|---:|---|---|---|
| `1055` Doran's Blade | 450 | `LifeSteal` | no `into`, so `is_final` | gold |
| `2140` Elixir of Wrath | 500 | `LifeSteal`, `Consumable` | no `into` | consumable and gold |
| `3047` Plated Steelcaps | 1200 | `Armor`, `Boots` | boots ≥ 900 are `is_final` (`db.rs:20,358`) | gold |

- **Positive cases still pass the threshold:** `3072` 3400, `3153` 3200, `3143` 2700, `3075` 2450.
- The two smaller 02 corrections from `REVIEW-FINAL.md` are in as well: `is_final` instead of `finished` (`02:8`), and "Neuer Ausschnitt aus dem echten Katalog 16.24.1" (`02:29`).

Ticket notes, not blocking:
1. `COMPLETE_MIN_GOLD` is a private `const` today. "Gemeinsam nutzen" means widening its visibility or exposing one predicate; the worker must not copy the number.
2. The new catalog slice must contain `1055`, `2140` and `3047` besides the positive items. The current fixtures hold `1055` and `3047` only in 16.18.1 preview files.
3. No catalog item is a consumable at ≥ 2200 gold with these tags, so the `!consumable` clause cannot be isolated with real data. If the worker wants it pinned separately, a synthetic entry in a unit test is the only way.

## B2 — storage conflict contract: CONFIRMED

| Asked | Plan text | Checked against |
|---|---|---|
| Exact error form | `00:34`: backend returns exactly `Err("storage-conflict: <key>")`, `<key>` is the requested key; prefix `storage-conflict: ` including the space is defined in `companion-ipc` | Commands answer `Result<Value, String>`; one string form works for in-process, pipe and mocks |
| Compared correctly on the pipe | `00:34`: compare the full message; on the pipe use the content of `SessionError::Command`, not the formatted error | `Display` prepends `command failed: ` (`crates/companion-ipc/src/protocol/session.rs:126`), so the caution is needed and correct |
| `MemoryOnly` skipped only for conflicts | `00:34`: "Nur dieser Konflikt überspringt `storage_error`/`MemoryOnly` und `write_failed`; echte Schreibfehler behalten den bisherigen Fehlerpfad" | Today every `Err` sets both (`crates/companion-app/src/state.rs:166-181`) and the overlay calls `write_failed` (`crates/companion-overlay/src/cli.rs:871-873`) |
| Loser reloads from a fresh snapshot | `00:35`: roll the ticket back, then "zwingend" adopt the document from a fresh `storage_initialize` snapshot; no blind retry; draft kept with a conflict notice | The reason given is real: a foreign event is dropped while a local write is pending (`crates/companion-core/src/prefs.rs:416-425`). The overlay may call `storage_initialize` (`crates/companion-app/src/desktop/host.rs:911`) |
| All writers pinned | `00:33`: `prefs.rs:196-203,243-247` (old value), `companion-ipc/src/commands.rs:319,367`, `companion-app/src/state.rs:394-416`, `companion-overlay/src/cli.rs:534-549`, `companion-backend/src/command_args.rs:274-278`, compare under the same SQLite lock at `storage.rs:402-417` | Every range holds what the plan says. Old writers omit the field; `value:null` means "no entry expected" |
| Both mocks pinned | `00:34`: both test mocks reject with the same text; `expected` and the error form go into README, contract and both mocks. `00:33`: `expected` in `valid_args` and the mock argument fixture. `00:24`: the existing tables, binding/round-trip tests and mocks mirror the change | `tools/preview/mock-bootstrap.js:465`, `tools/standalone/backend.js:177` are the two `storage_set` handlers |
| Counts | No new command or event; 65 / 19 / 58 unchanged | `00:11-18`, `00:24`, `00:34` agree |
| Test | `00:35`: both directions, same start value, exactly one concurrent change wins; the loser adopts the winner's state even when the event was dropped, without a storage warning; a later targeted save keeps both targets | — |

Ticket notes, not blocking:
1. `write_failed` is the only method that retires a ticket and rolls the value back, and it also records the failure (`prefs.rs:496-532`). Skipping it while still rolling back means one new `PrefStore` method that retires and rolls back without recording. The plan's wording allows nothing else, but the ticket should name it.
2. In the overlay, adopt only the conflicted key from the snapshot. `apply_storage_snapshot` (`crates/companion-overlay/src/store.rs:1044-1056`) replaces the whole `PrefStore`, which would drop other pending tickets.
3. In the app the snapshot goes through `adopt_snapshot` → `apply_remote_change` (`crates/companion-app/src/data/mod.rs:145-170`), which ignores keys with a pending write. The order "roll back, then adopt" in `00:35` is therefore required as written.
4. The web adapter passes `String(error?.message ?? error)` (`crates/companion-app/src/backend_web.rs:76-100`), so the mocks must reject with exactly the pinned text and no wrapper.
5. `StorageSetArgs` must leave `expected` out when absent, not send `null`, so old writers stay byte-identical. Optional arguments already bind this way (`command_args.rs:211-212`).

## B3 — import refreshes the running overlay: CONFIRMED

- **Mechanism (`00:26`, new point 5):** for merge and replace, compute the real before/after difference inside the transaction. After a successful commit, send exactly one existing `app-storage-changed` per changed key through `publish_change`, in write order: the new value for a created or changed key, `null` for a deleted one, source `settings-import`.
- **Exclusions:** no event for unchanged values, for protected values, or on rollback.
- **`overlayPanelPos_v1` included:** the acceptance line names `overlayProfiles_v1` **and** `overlayPanelPos_v1`, changes and deletions, without restart or context switch.
- **Still 19 events.** The comment at `storage.rs:552-557` ("There is no event") and both mocks are to be updated; the app keeps reloading its mirror.
- **It works with the current code:** `publish_change` builds `{key,value,sourceId}` (`storage.rs:242-251`). The overlay applies every `app-storage-changed` whose source is not `overlay` (`store.rs:642,1221-1228`; `prefs.rs:411-415`) and reads panel positions from prefs on each use (`store.rs:1100-1102`). No code compares the source against a fixed list, so `settings-import` is safe; preview specs already use free source names.
- **Consistent with B2:** an import that lands while an overlay drop is pending is dropped as an event, the drop then fails on `expected`, and the snapshot step repairs it. The vague "bestehenden Snapshot-/Neustartpfad" sentence is gone.

Ticket notes, not blocking:
1. Publish while the connection lock is still held, after the commit. That keeps event order equal to commit order, the invariant stated at `storage.rs:413-415`.
2. `import_entries` has no event bus parameter today; its one production caller is `inproc.rs:580`. Both files belong to the integration owner.
3. README:292 says backend-owned keys carry `sourceId:'backend'`; add `settings-import` there and in `contract.md:149`.
4. The app now gets the import twice, as events and through `reload_storage`. Both go through `apply_remote_change`, so the second is a no-op [INFERENCE from the code path, not run].

---

## No unrelated plan changes: CONFIRMED

- PlanFixer made eight replacements in total, four per file. Reversing them on the current files reproduces the text PlanFixer read before editing, line for line, with zero mismatches. Lines longer than about 700 characters could only be compared up to that point, because the recorded read was clipped there.
- `02` changes: `is_final` wording (`02:8`); the evidence sentence and table header (`02:11,13`); fixture wording and the three negative tests (`02:29`).
- `00` changes: point 3 now mentions the conflict error next to the arguments (`00:24`); the old import sentence became point 5 (`00:26`); the conflict tail of the race bullet became two bullets (`00:34-35`); one trailing space removed (`00:25`).
- The step table, counts, owner list, gate list, six-tab pins and the Rust-only rule in `00` are untouched.
- `01`, `04`, `05`, `06`, `07`, `10` were last written between 03:25 and 03:28, before `REVIEW-FINAL.md` (04:12); the two fixed files at 04:13. The whole plan folder is untracked, so there is no git diff to consult.
- None of the files in the tree that B1–B3 will touch (`storage.rs`, `prefs.rs`, `items/`, `companion-ipc`, `cli.rs`, `state.rs`, `command_args.rs`, `inproc.rs`) has uncommitted changes, so the cited line ranges are current.

## Other verdicts remain valid

- **01:** `01:15` ("auch im bereits laufenden Overlay nach importiertem/entferntem Dokument") now has its mechanism in `00:26`. `01:22` ("Kollisionsregel in 00 gilt auch für Reset und Import") is consistent with `00:33-35`.
- **04:** `04:23` defers the write and conflict order to 00, which now defines it completely.
- **05 / 06:** `championNotes_v1` and `patchSeen_v1` are protected local values, so an import sends no event for them (`00:25-26`).
- **10:** `petBond_v1` stays a normal exportable document; an import now also mirrors it as an event, which does not change the plan's rules.
- **07:** not touched by any of the three fixes.
- **Counts:** 63 / 19 / 55 → 65 / 19 / 58, identical in `00` and in every feature plan.

## Still open from REVIEW-FINAL (non-blocking, unchanged)

1. **D1** — the season mapping for the first new patch (06) still needs Michel's choice between option A and B.
2. `00` corrections 1–3 were outside the fixer's brief and are not in the text: the 4 s budget is justified with the pipe deadline, which does not apply to the in-process main window; digit shortcuts are web-target only; `CLAUDE.md` (five tabs, 408 cases) is missing from the owner's doc list. Fold them into the 06 ticket.
3. The per-plan ticket corrections for 01, 04, 05, 06 and 10 in `REVIEW-FINAL.md` still apply as written.
