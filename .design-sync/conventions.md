# LoLCompanion design conventions

Dark-first "esports instrument" look: dense, calm, precise. Red accent (`--accent` → `--accent2` in the fixed Terminal theme), semantic colors carry meaning (`--ok` good, `--warn`, `--danger` bad, `--gold` currency ONLY). Do not build a one-color UI — use the semantic tokens.

## Setup

No JS provider or wrapper component exists. Everything is CSS. Requirements:

1. Load `styles.css` — it imports tokens, component classes, themes and the grid overlay in the correct order. Designs receive only its `@import` closure.
2. Theme: fixed. The app renders with `data-theme="terminal"` and `data-tight="1"` on the root `<html>` element (Terminal × Tight); there is no theme switch. Set those attributes so the token rules apply. Every rule consumes tokens, so all components follow automatically.
3. Fonts: **Fira Sans** (UI) and **Fira Code** (numbers) are expected to be installed locally — the app's CSP forbids remote font loading, so this design system deliberately ships **no** `@font-face` and **no** Google Fonts `@import`. Where those families are absent the stack falls back to `system-ui` / `Segoe UI` / `Consolas`. Always write `font-family: var(--font-sans)` / `var(--font-mono)`, never a literal font name.

## Styling idiom — tokens, never hardcoded values

Style your own layout glue exclusively with `var(--*)` custom properties:

| Family | Tokens |
|---|---|
| Surfaces | `--bg` (app), `--bg2` (header/raised), `--card`, `--card-hi` (hover); aliases `--bg-1`/`--bg-2`/`--bg-3`, `--bg-rgb` (channels for `rgba()`) |
| Lines | `--line`, `--line-soft`, `--line-strong` |
| Text | `--text`, `--muted`, `--off` (tertiary/disabled), `--text-secondary` (alias of `--muted`) |
| Accent | `--accent`, `--accent2`, `--accent-dim` (fills), `--accent2-strong` (AA-safe accent for SMALL text on tinted rows), `--accent-soft`, `--accent-grad`, `--on-accent` |
| Semantic | `--ok`, `--warn`, `--danger`, `--gold` |
| States (prefer these over raw semantics) | `--state-success`, `--state-warning`, `--state-danger`, `--state-live`, `--state-heuristic`, `--state-stale` (cached/aged — knowably different from `--warn`), `--state-disabled` |
| Interaction | `--hover`, `--bg-hover`, `--bg-active`, `--rec-on` (recommended block), `--rec-fav` (saved favorite), `--live-accent`, `--expand-line`, `--expand-bg` |
| Spacing (4px base) | `--s-1` 4px, `--s-2` 8px, `--s-3` 12px, `--s-4` 16px, `--s-5` 24px, `--s-6` 32px |
| Radii | `--r-sm` 6px, `--r-md` 10px, `--r-lg` 14px, `--r-full` |
| Type scale | `--fs-xs` 11px, `--fs-sm` 12px, `--fs-md` 13px, `--fs-lg` 15px, `--fs-xl` 18px, `--fs-2xl` 22px; `--font-sans`, `--font-mono` |
| Shadows | `--sh-1` (subtle), `--sh-2` (card), `--sh-pop` (popover), `--sh-glow` (active accent ring) |
| Motion | durations `--dur-micro` 150ms, `--dur-state` 250ms, `--dur-trans` 350ms; easings `--ease-out`, `--ease-in`, `--ease-in-out`, `--ease-spring`; legacy aliases `--ease`, `--dur`, `--dur-slow` |
| Tiers | `--tier-s`…`--tier-d` (subtle scale), `--tier-mS`…`--tier-mD` (Mayhem badges) |
| Skin rarity | `--rarity-rare`, `--rarity-epic`, `--rarity-legendary`, `--rarity-ultimate`, `--rarity-mythic-*`, `--rarity-prestige-*` |
| Abilities | `--ability-q`, `--ability-w`, `--ability-e`, `--ability-r` |

## Class vocabulary (verified against the shipped CSS — use these, don't invent)

- Containers: `.card`. **A card title is a plain `h2`** (11–12px, uppercase, letter-spaced, `--muted`) — there is no card-header class. Card controls: `.card-drag-handle`, `.card-remove-btn`, `.card-move-btn`.
- Chips: `.chip` (+ `.chip.active`, `.chip.fav` gold-highlighted favorite, `.chip-count`)
- Badges: `.badge` (status dot built in) + `.badge.on` (active/accent); `.tag` small accent label
- Tabs: `.tabs` > `.tab` (+ `.tab.active`), panels `.tab-panel` (+ `.tab-panel.active`); sub-navigation `.subtab`, position filters `.pos-tab`
- Verdicts: `.verdict-chip` with exactly one of `.verdict-favored` (green) / `.verdict-even` (gray) / `.verdict-unfavored` (red)
- Tier badges: `.tier-badge` + `.t-S` / `.t-A` / `.t-B` / `.t-C` / `.t-D`
- Small stats text: `.stat`; skeleton loading: `.skel-block`
- Dropdown: `.icon-dd` > `.dd-btn` + `.dd-list` > `.dd-opt`
- Tile grid: `.qp-grid` > `.qp-tile` (+ `.qp-tile-icon`, `.qp-tile-name`)

## Alignment grid (review aid — do NOT ship it in a design)

`grid-overlay.css` provides a toggleable raster for checking that edges line up. Put `data-grid` on `<html>` to switch it on:

- `data-grid` — columns *and* rows
- `data-grid="columns"` — vertical lines only (card edges, bars)
- `data-grid="baseline"` — horizontal lines only (row rhythm, list spacing)

It follows the 4px spacing base: `--grid-step` 8px fine, every 4th line stronger (32px). Tune with `--grid-step` / `--grid-major-every`; it inherits `--accent`, so it follows the theme. The overlay is `pointer-events: none` and changes no layout.

**This is a tool for a human reviewing alignment. Remove `data-grid` before delivering a design — never leave it enabled in finished work.**

## Where the truth lives

Read before styling: `styles.css` (entry) → then the app stylesheets in `SHELL_CSS` order (`crates/companion-app/src/app.rs`), all sourced from `crates/companion-app/assets/`: `tokens/tokens.css` (all tokens + `.tier-badge`), `_ds_bundle.css` (main component classes, from `style.css`), `tokens/themes.css` (the fixed Terminal theme), `variants.css`, `settings.css`, `profile.css` (largest — the profile view), `terminal.css`, `draft.css`, `loading-view.css`, `jungle-tracker.css`, `overlay-cards.css`. `grid-overlay.css` is a review aid, not app CSS. The class vocabulary above was verified against `_ds_bundle.css`; classes defined only in `profile.css` or `variants.css` exist too but are not enumerated here — read those files when working on those surfaces.

## Idiomatic snippet

```html
<div class="card">
  <h2>Lane Matchup</h2>
  <div style="display:flex; gap:var(--s-2); flex-wrap:wrap; align-items:center;">
    <span class="chip active">Ahri <span class="chip-count">62%</span></span>
    <span class="badge on">Live</span>
    <span class="tier-badge t-S">S</span>
    <span class="verdict-chip verdict-favored">Favored</span>
  </div>
  <p class="stat">Win rate last 20 games</p>
</div>
```

---

## About this sync

Tokens/theme-only import from the LoLCompanion repo — a Rust app (Dioxus main window, egui overlay) with no React, no `dist/` and no compiled components. There is therefore an intentionally empty `_ds_bundle.js` (`components: []`) and no per-component API docs. What IS here is the complete, real design language:

The design system carries **every stylesheet the app itself loads** — all eleven, in
the app's `SHELL_CSS` cascade order (`crates/companion-app/src/app.rs`), so the cascade here matches the real product:

| File | Source in the repo |
|---|---|
| `tokens/tokens.css` | `crates/companion-app/assets/tokens.css` — all design tokens + `.tier-badge` |
| `_ds_bundle.css` | `crates/companion-app/assets/style.css` — main-window component styles |
| `tokens/themes.css` | `crates/companion-app/assets/themes.css` — the fixed Terminal theme |
| `variants.css` | `crates/companion-app/assets/variants.css` — component variants |
| `settings.css` | `crates/companion-app/assets/settings.css` — settings surface |
| `profile.css` | `crates/companion-app/assets/profile.css` — profile view (the largest single sheet) |
| `terminal.css` | `crates/companion-app/assets/terminal.css` — Terminal × Tight portrait |
| `draft.css` | `crates/companion-app/assets/draft.css` — draft/champion-select surface |
| `loading-view.css` | `crates/companion-app/assets/loading-view.css` — loading screen surface |
| `jungle-tracker.css` | `crates/companion-app/assets/jungle-tracker.css` — enemy jungler tracker card |
| `overlay-cards.css` | `crates/companion-app/assets/overlay-cards.css` — overlay cards in the main window |

Plus `styles.css` (entry point — its `@import` closure is everything designs
receive) and `grid-overlay.css` (alignment overlay; design-system-only, with no
counterpart in the app).

Build UIs with generic HTML/React elements carrying the class vocabulary above, styled exclusively through the tokens.
