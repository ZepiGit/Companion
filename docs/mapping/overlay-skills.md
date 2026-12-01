# overlay-skills.test.mjs

1 Fall. Pfade relativ zu `/home/Companion`; Zeilen sind die `fn`-Zeilen der Rust-Tests.

| Alter Fall | Neuer Test oder Grund |
|---|---|
| a changed recommendation redraws at identical skill points and storage events need no live tick | `crates/companion-overlay/tests/panel_skills.rs:250::a_new_recommendation_changes_the_next_skill_at_identical_points` (Q→W→E bei unveränderten Ability-Punkten) und `crates/companion-overlay/tests/panel_skills.rs:854::a_storage_event_alone_moves_the_lit_key_at_unchanged_points` (nur `app-storage-changed` auf `skillOrder_v1`, kein neuer `live`-Tick: „Next: E", E lit, Q nicht) |
