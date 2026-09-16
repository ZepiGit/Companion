# LoLCompanion Superdesign Project Handoff

## Objective

Create a dedicated LoLCompanion project in the local superdesign.dev-compatible `sdclone` plugin, ground it in the repository design system, produce one complete solo dashboard draft, and expose it on the Superdesign canvas.

## Decisions

- Project: `p-999f9984`, title `LoLCompanion Desktop & In-Game UI`.
- Active draft: `d-9b04ab9b`, model label `solo`.
- Direction: dense, calm esports instrument UI matching `ui/tokens.css`; portrait 477×848; no product-code integration.
- The final draft was authored solo. Abandoned generated/empty drafts were removed from this project.
- The local plugin source was restored to its pre-task state; only project artifacts and the regenerated canvas remain outside this repository.

## Changed files

- `.superdesign/init/components.md`
- `.superdesign/init/layouts.md`
- `.superdesign/init/routes.md`
- `.superdesign/init/theme.md`
- `.superdesign/init/pages.md`
- `.superdesign/init/extractable-components.md`
- `.superdesign/design-system.md`
- `.agents/TASKS.md`
- `docs/agent-handoffs/2026-08-21-superdesign-lolcompanion-project.md`

External local artifacts:

- `C:/UltraServer/superdesign-clone/projects/p-999f9984/project.json`
- `C:/UltraServer/superdesign-clone/projects/p-999f9984/drafts/d-9b04ab9b/meta.json`
- `C:/UltraServer/superdesign-clone/projects/p-999f9984/drafts/d-9b04ab9b/v0.html`
- `C:/UltraServer/superdesign-clone/canvas/index.html`

## Verification

- Six `.superdesign/init/*.md` files exist and are non-empty (1.0–1.7 KB each).
- `.superdesign/design-system.md` is 72,458 bytes and includes `--bg`, `--card`, `--accent`, and `--state-success`.
- `sdclone list-drafts --project p-999f9984` returns exactly one draft: `d-9b04ab9b`, model `solo`.
- Draft is a complete 21,610-byte HTML document and loads Tailwind CDN plus all six DDragon images.
- Browser smoke at 477×848: shell is exactly 477×848; tabs and quick actions update live-region toast text.
- Browser runtime: no console/page errors; no unnamed or sub-24×24 controls; all images have alt text; two live regions present.
- Canvas contains the project, draft ID, and `solo` label.
- No LoLCompanion product source changed, so `npm run verify` and Rust gates do not apply under `docs/WORKFLOW_POLICY.md`.

## Limits

- This is a standalone design artifact, not wired into `ui/` or Tauri.
- DDragon images require network access when the draft is viewed.
- Other pre-existing `smoke` projects remain visible on the global canvas and were not modified.

## Integration notes

Open the canvas at `file:///C:/UltraServer/superdesign-clone/canvas/index.html`. The first card is the LoLCompanion project. The direct draft is `file:///C:/UltraServer/superdesign-clone/projects/p-999f9984/drafts/d-9b04ab9b/v0.html`.

## Reviewer checklist

- Confirm the first canvas card is titled `LoLCompanion Desktop & In-Game UI` and labeled `solo`.
- Confirm the 477×848 draft shows status strip, seven tabs, Ahri recommendation, runes, item progression, live matchup, and quick actions.
- Confirm keyboard focus is visible and action feedback appears in the live-region toast.
