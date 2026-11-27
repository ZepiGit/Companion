# augment-source.test.mjs

8 Fälle. Pfade relativ zu `/home/Companion`; Zeilen sind die `fn`-Zeilen der Rust-Tests. Die Fälle 1–6 sind in `crates/companion-core/tests/champs_model_rules.rs` wörtlich als „Node case N"-Zwillinge nachgebaut; der Port selbst ist `companion_core::champs_model::augment_source`.

| Alter Fall | Neuer Test oder Grund |
|---|---|
| champion-mode basis tiers bind unknown and named live variants without inventing a source variant | `crates/companion-core/tests/champs_model_rules.rs:1038::champion_mode_basis_tiers_bind_unknown_and_named_live_variants` (Varianten `null`/`bravery`/`custom`: `source_matches` true, `tier_label` = `S`) |
| source binding rejects wrong champion, missing population, patch mismatch, fabricated variants | `crates/companion-core/tests/champs_model_rules.rs:1056::source_binding_rejects_wrong_champion_population_patch_and_fabricated_variants` (alle neun Overrides abgelehnt) |
| source URLs bind the exact mode, population and champion query | `crates/companion-core/tests/champs_model_rules.rs:1078::source_urls_bind_the_exact_mode_population_and_champion_query` (vier fremde/erweiterte URLs abgelehnt) |
| source freshness uses provider generation and retrieval rather than a renewed evaluation clock | `crates/companion-core/tests/champs_model_rules.rs:1101::source_freshness_uses_generation_and_retrieval_not_a_renewed_evaluation` (sechs Fälle, inkl. `evaluatedAtUnixSeconds`/`ttlSeconds`/`sourceMaxAgeSeconds`) |
| pick rate and numeric tier id never replace missing provenance, freshness, population or patch | `crates/companion-core/tests/champs_model_rules.rs:1124::pick_rate_and_tier_id_never_replace_missing_provenance` (Extras ändern nichts, elf Overrides abgelehnt, `tierId` ersetzt kein Label, `S+`/`tierId` ohne Tier = `–`) |
| mode fallback is explicitly mode scope and unknown or missing tiers stay unrated | `crates/companion-core/tests/champs_model_rules.rs:1189::the_mode_fallback_is_mode_scope_and_unknown_tiers_stay_unrated` (Arena-Modus-Scope, Champion-URL wird abgelehnt, `null`/`6`/`none`/`E`/`S+` = `–`, Eintrag ohne `id` = `–`) |
| the real Live renderer fetches champion basis tiers when the live variant is unknown | `crates/companion-app/src/live/board/lifecycle_tests.rs:384::an_unknown_variant_still_asks_for_the_champion_basis` (genau eine Anfrage `championId 103`/`mayhem`/`modeVariant null`, danach Tier `S` und Panel sichtbar) |
| a late champion source cannot replace the next Live context or its explicit unknown tier | `crates/companion-app/src/live/board/lifecycle_tests.rs:410::a_late_champion_source_cannot_replace_the_current_unrated_row` (zwei Anfragen, die späte Antwort des ersten Kontexts ändert weder Tier `–` noch Name) |
