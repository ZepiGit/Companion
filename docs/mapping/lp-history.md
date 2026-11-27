# lp-history.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `leere Historie + ranked.solo mit tier+lp → genau ein Punkt` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-empty-plus-solo` (inkl. `capturedAt` aus der festen Uhr) |
| `null/fehlende Historie wird zu leeren Arrays normalisiert` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-null-history` |
| `letzter Snapshot identisch (tier, division, lp) → kein zweiter Punkt` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-identical-last` (bestehender `capturedAt` bleibt) |
| `LP-Änderung trotz gleichem Tier/Division → neuer Punkt` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-lp-change` |
| `Tier-/Divisions-Wechsel bei gleicher LP → neuer Punkt` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-tier-change` |
| `flex bleibt unberührt, wenn nur solo geseedet wird` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-flex-untouched` |
| `beide Queues mit unterschiedlichem Stand → je ein neuer Punkt` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-both-queues` |
| `ranked fehlt komplett → Historie unverändert` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-ranked-null` |
| `ranked-Eintrag ohne tier → Historie unverändert` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-ranked-no-tier` |
| `ranked-Eintrag null / kein Objekt → Queue übersprungen` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-broken-entries` |
| `LP wird 1:1 übernommen, nie geschätzt (auch bei wins/losses)` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-zero-lp` (echte 0 bleibt 0) |
| `fehlende LP im LCU-Rang → Punkt ohne LP, nichts Erfundenes` | `crates/companion-core/tests/profile.rs:96::profile_reproduces_the_js_golden` — Golden `seed-missing-lp` (Ergebnis trägt kein `lp`-Feld) |
| `Eingangs-Historie wird nicht mutiert (slice-Kopien)` | `crates/companion-core/tests/profile_overview.rs:325::seeding_leaves_the_input_series_untouched` (Eingabe vor/nach dem Seed gleich, Kopie wächst) |
