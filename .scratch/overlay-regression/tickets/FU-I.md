# Fix-up I — self-contained exe is proven in CI; dead shutdown path removed

# Rules
- Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust + Playwright specs, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (English comments that explain why, no new dependencies).
- The working tree holds uncommitted fixes on top of commit `d4fb1e8`. Read `.scratch/overlay-regression/rereview-app.md` (new minors n1, n3, n4 with path:line) before editing.
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- Do NOT run cargo, npm, playwright, builds, tests, formatters or gates; do NOT launch anything (a League client is running); do NOT touch `CHANGELOG.md`/`README.md`/`CLAUDE.md`; do NOT commit. Edit only; everything is compiled and run centrally afterwards.
- You may spawn agent `m4` as a read-only scout.

# Background
The desktop exe now serves `assets/brand-mark.svg`, `assets/ranks/*.svg` and the JetBrains Mono fonts from an embedded table (`crates/companion-app/src/desktop/embedded_assets.rs`, handler registered in `crates/companion-app/src/app.rs` via `use_asset_handler("assets", …)`), so no `assets` folder beside the exe is needed. `scripts/launch-latest.ps1` no longer copies one.

# Target
- `.github/workflows/verify.yml` — job `native-smoke`, step "Stage the assets next to the exe" (~lines 230-238)
- `tests/preview/next/native-smoke.spec.js` — the desktop CDP smoke spec
- `crates/companion-app/tests/desktop_assets.rs`
- `crates/companion-backend/src/inproc.rs` (and the one test that calls `InProcBackend::shutdown`, wherever the review places it)

# Change
1. **n1** — CI still stages `assets/` beside the exe, so a broken embedded handler would stay green. Remove that workflow step (and its comment), so the smoke run exercises the bare exe. In `native-smoke.spec.js` add an assertion that proves the handler serves real bytes in the running desktop window: the brand mark image the titlebar renders (`img` with `src="assets/brand-mark.svg"`) is `complete` with `naturalWidth > 0`, and a `fetch('assets/fonts/<one font file referenced in crates/companion-app/assets/variants.css>')` from the page answers 200 with a non-empty body. Follow the spec's existing style and timeouts; do not weaken existing assertions. If the spec is registered in a parity/contract list (`tests/preview/next-parity.json`, `tests/preview/interaction-manifest.js`) that counts its cases, report what must change instead of editing those files.
2. **n3** — `tests/desktop_assets.rs` scans the app crate's sources for asset URLs but misses the rank-image URL that `companion-core` builds. Extend the inventory so every rank image URL the core can produce (find the builder in `crates/companion-core/src`, e.g. the rank/tier list it formats into `assets/ranks/{…}.svg`) resolves through `embedded_asset`.
3. **n4** — `InProcBackend::shutdown` (`inproc.rs` ~277) lost its last production caller when quit moved to `startup::quit_sequence`; the review says only a test calls it now. Verify with a repo-wide search (`rg "\.shutdown\("` over `crates/`), and if confirmed delete the method and that test (clean cutover, no dead code). If a production caller exists after all, leave it and say where.

# Acceptance
- The `native-smoke` job no longer copies assets; the spec fails if the embedded handler does not serve the brand mark or a font.
- Final answer: per item one line (done how, path:line), anything outside your Target files that must change, anything you are unsure about.
