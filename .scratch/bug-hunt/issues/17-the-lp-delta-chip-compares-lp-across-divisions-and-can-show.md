# 17 — The LP delta chip compares LP across divisions and can show the wrong sign
Status: resolved
Severity: medium
Kind: bug
Confidence: confirmed (traced)
Slice: CoreDomain
Type: task

- Location: `crates/companion-core/src/profile_overview/lp_chart.rs:152-153`, shown via `companion-app/src/profile/lp_chart.rs:19`
- What: `comparable = !first.tier.is_empty() && first.tier == latest.tier` ignores `division`, although `LpPoint` has one (`profile.rs:263`). Raw LP resets with each division, so "same tier" is not enough for the two numbers to be comparable.
- Trigger: snapshots go from Gold IV 90 LP to Gold III 10 LP. The chip shows "−80 LP" with the red `lp-delta neg` class, although the player gained about 20 LP. The doc comment ("raw LP is comparable within one tier only") repeats the mistake.
- Fix sketch: also require `first.division == latest.division`. Master and above have no division (`None == None`), so the delta still shows there.

## Comments

- 2026-12-03 — fixed: LP delta needs the same tier and division. Regression test for promotion.
