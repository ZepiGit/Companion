# 31 — Writes that change no value still notify every reader of the whole prefs store
Status: resolved
Severity: low
Kind: perf
Confidence: confirmed (traced)
Slice: AppShellState
Type: task

- Location: crates/companion-app/src/state.rs:166 (`prefs.write().write_succeeded(ticket)`), state.rs:614-616 (`prefs.write().apply_remote_change(&remote)`), crates/companion-app/src/live/board/mod.rs:278-281 (`LiveBoardHandle::call`)
- What: `prefs` is one `Signal<PrefStore>`. Every `state.lang()`, `state.mode()` or `prefs().read()` subscribes to the whole store: about 44 files, including `Topbar`, `Toast`, `ModeButton`, `Onboarding`, `PetHost`, and the `use_theme`/`use_body_mode`/`use_html_lang` effects, which each fire a `document::eval` again. Several paths take a notifying `write()` without changing any visible value:
  - **Successful write:** `write_succeeded` only drops a pending ticket.
  - **Own echo:** the `app-storage-changed` echo of our own write returns `None` (prefs.rs:405-412) but was still taken through `prefs.write()`.
  - **Board calls:** `LiveBoardHandle::call` always does `state.prefs().write()`. That includes calls whose closure ignores the store (`|board, _, _, _|` in `champion_tiers_arrived`/`_failed`/`ask_champion_tiers`) and every `selection`/`picks`/`after_draft` call.

  So each real write wakes all readers up to three times, and each board event also re-runs the theme, body-mode and html-lang evals.
- Trigger: any setting toggle, layout drag or draft pick. In Arena, every augment-selection or augment-picks event.
- Fix sketch:
  - Use `write_silent()` (or `peek` plus interior mutability) for `write_succeeded` and for own-source echoes.
  - In `LiveBoardHandle::call`, notify `prefs` only when `outcome.mutations` is non-empty, as `live()` already does at mod.rs:419-425.

## Comments

- 2026-12-03 — fixed: change_store notifies only on visible changes (write_succeeded, echoes, same-value sets, board calls without mutations).
