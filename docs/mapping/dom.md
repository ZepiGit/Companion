# dom.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `imgEl lässt bei fehlender URL das src-Attribut weg` | `crates/companion-app/src/image.rs:535::a_source_less_image_renders_no_src_hides_itself_and_keeps_the_alt` — quellenloses Bild ohne `src=`, mit `hidden`, ohne Broken-Glyph-Zustand, `alt` fällt auf `title` zurück, leere `class` lässt das Attribut weg. Der Modelltest `an_image_without_a_source_has_nothing_to_retry` bleibt der Beleg für `Shown::Empty`. |
| `imgEl blendet ein endgültig fehlgeschlagenes Bild statt Broken-Image-Glyph aus` | `crates/companion-app/src/image.rs:495::an_image_that_returns_to_a_failed_source_loads_it_again` — nach dem zweiten Fehler kein `src` und `img-missing` (Bild verborgen statt Glyph) |
| `ein alter Bild-Retry überschreibt keine neuere Quelle` | `crates/companion-app/src/image.rs:405::a_timer_of_a_replaced_source_never_overwrites_the_new_one` — Timer der alten Generation lässt die neue Quelle stehen |
| `imgEl wechselt nach dem begrenzten Primär-Retry auf die Bild-Fallbackquelle` | `crates/companion-app/src/image.rs:372::a_failed_retry_hands_over_to_the_fallback_and_then_hides` — nach einem Retry die Fallback-Quelle, erst danach `Missing` |
