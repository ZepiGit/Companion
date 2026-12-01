# customize.test.mjs

2 Fälle. Pfade relativ zu `/home/Companion`; Zeilen sind die `fn`-Zeilen der Rust-Tests. „Golden `<id>`" ist der Fall in `crates/companion-core/tests/golden/live_board.json`.

| Alter Fall | Neuer Test oder Grund |
|---|---|
| Customize-Zyklus öffnet, versteckt, fügt zurück, sortiert, schließt und setzt zurück | `crates/companion-core/tests/live_board.rs:98::the_live_board_reproduces_the_old_page_after_every_step` — Golden `customize-open-hide-restore-close`, `customize-keyboard-moves`, `customize-moves-only-in-edit-mode`, `customize-drag-across-columns`, `customize-escape-from-outside-and-tab-trap`, `customize-reset-from-the-settings`: je Schritt `state` (`editMode`, Spalten, `hidden`, `drawer`, `focus`, `tab`), `writes` (`liveLayout_v1`/`liveHidden_v1`) und `logs`; dazu `crates/companion-app/tests/live_board_ssr.rs:79::the_live_board_renders_the_dom_of_the_old_page_after_every_step` (Drawer-, Toast- und Button-HTML inkl. `aria-pressed` und Label-Key `customize.done`/`customize.button`) und der reine Storage-Vertrag `crates/companion-core/tests/profile.rs:513::layout_reproduces_the_js_golden` — Golden `customize-cycle` (Anwenden, Zurücksetzen, Storage-Schlüssel) |
| Customize initialisiert Handler idempotent und referenziert keine tote populateLayout-Funktion | entfällt: prüft JS-Quelltext (`mainSource.includes("populateLayout()")`, Regex-Zählungen auf `function setupDashboard(`/`const customizeBtn`) und die Idempotenz der `setupDashboard`-Verdrahtung; beides verschwindet mit `ui/main.js` |
