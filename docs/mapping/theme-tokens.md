# theme-tokens.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `tokens.css definiert die Zustands-Token, die Komponenten konsumieren` | `crates/companion-app/tests/theme_tokens.rs:121 tokens_css_defines_the_state_tokens_that_components_consume` — die drei Alias-Token zeigen auf ihre Basis, und jede wird von einem ausgelieferten Sheet gelesen. |
| `jedes Theme, das --accent-dim/--hover/--muted überschreibt, versorgt damit auch die Aliase` | `crates/companion-app/tests/theme_tokens.rs:147 every_theme_that_overrides_the_state_bases_supplies_all_of_them` — jeder Theme-Block bringt `--accent-dim`, `--hover` und `--muted` mit. |
| `Terminal (vormals EL Weather) hält die parser-flache rote Terminal-Palette fest` | `crates/companion-app/tests/theme_tokens.rs:161 the_terminal_theme_keeps_the_parser_flat_red_palette` — die 16 Werte des parser-flachen Blocks, Wert für Wert. |
| `--off erfüllt WCAG AA (4.5:1) auf allen Flächen — in jedem Theme` | `crates/companion-app/tests/theme_tokens.rs:200 off_meets_wcag_aa_on_every_surface_in_every_theme` — Kontrast ≥ 4.5:1 gegen jede Fläche, je Theme gerechnet. |
| `--muted erfüllt WCAG AA (4.5:1) auf allen Flächen — in jedem Theme` | `crates/companion-app/tests/theme_tokens.rs:224 muted_meets_wcag_aa_on_every_surface_in_every_theme` — dieselbe Rechnung für den sekundären Text. |
| `prefers-reduced-motion schaltet Dauern global ab, nicht nur scroll-behavior` | `crates/companion-app/tests/theme_tokens.rs:248 prefers_reduced_motion_switches_durations_off_globally` — animation-/transition-duration und scroll-behavior global aus, plus die Komponentenblöcke in style.css. |
