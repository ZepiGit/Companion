# 37 — Augment-Badges über den Auswahlkarten
Status: ready
Blocked by: 28, 17
Phase: P3
Type: task

## Ziel
`#augment-badges` legt Tier-Platten an die drei Augment-Karten in Arena und Mayhem wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/augment-selection.js` (Controller und Renderer), `ui/overlay.js` (`:885-920`), `ui/overlay.html` (`#augment-badges`)
- `CHANGELOG.md` Abschnitt „Build 34" (Plattenanker, Skalierung, Ausblenden beim ersten Frame mit weniger als drei Karten)
- Tests: `augment-selection.test.mjs` (36), `augment-badge-layout.test.mjs`, Augment-Fälle in `tests/preview/preview.spec.js`

## Ändere/Erzeuge
- `crates/companion-core/src/overlay/augments.rs` (Controller-Zustand ergänzen), `crates/companion-overlay/src/panels/augment_badges.rs`, `tests/panel_augment_badges.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Zustand in core (pur): aus der Folge der `augment-selection`-Snapshots die anzuzeigenden Badges; Ausblenden beim ersten Frame mit weniger als drei gültigen Karten; Karten-Identität wie im JS.
2. Geometrie: `badge_layout` und `card_anchor` aus Ticket 17.
3. Unbewertete Angebote bekommen kein Badge; die Arena-Pickrate ist optional und zeigt zwei Dezimalstellen.

## Orakel
Golden-Fälle für den Controller; kittest für drei Karten, zwei Karten (nichts), unbewertete Karte, 1080p und 4K. Mutationsprobe an der Drei-Karten-Regel.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für alle 36 Fälle aus `augment-selection.test.mjs`.
- Commit `feat(overlay): add augment tier badges`.

## Grenzen
Keine neuen Datenquellen. Arena-PR bleibt nullable (DECISIONS D-67).

## Answer

**Gebaut:** Die Augment-Badges (`#augment-badges`) als egui-Panel über den drei Auswahlkarten. Zustand, Auswahl und Geometrie liegen pur in `companion-core`, das Panel zeichnet nur.

- **Core** (`crates/companion-core/src/overlay/augments.rs`, die Geometrie aus Ticket 17 bleibt):
  - `Controller` ist `AugmentSelection.create` von `ui/augment-selection.js`: `accept` (Reihenfolge nach Generation und Revision, Master-Sperre, `blockedGeneration`, Gültigkeit des Snapshots inklusive der Drei-Karten-Regel, Fristen aus den Altersangaben, Placeholder bei ungültigem Snapshot), `set_enabled`, `get`, `is_open`, `is_visible` (Phase, Dialog, Vordergrund, nicht minimiert, Client-Rect, beide Fristen), `choice`/`rating` (Kartenidentität: eine `ChoiceRef` gilt nur für das Angebot, aus dem sie stammt, wie `current.choices.includes(choice)`; gleicher Anbieter und gleiche Skala über alle Karten, `sourceMatches`, Identität und Konfidenz ≥ 0,99). Die Zeit ist ein Parameter in Millisekunden auf einer monotonen Linie; der Timer des Skripts (`expire`/`obscure`) ist der Vergleich `now >= Ablauf` beim Lesen (`get` liefert dann die verdeckte Fassung: Phase `pending_hidden`, Geometrie `null`, `cardRectPx` `null`).
  - `badges(controller, env)` ist `renderAugmentBadges` samt `renderBadge`: keine Platten ohne Master, bei verstecktem Fenster, im Move-Mode, ohne bekannten Ursprung, ohne `mayhemTier_v1 == "1"`, ohne sichtbares Angebot; danach je bewertete Karte eine Platte (Tier, Modus, kompakt, Platz über `layout`, das ist `badge_layout` aus Ticket 17 mit Zahlen statt JSON, Kontextzeile, zweite Zeile). Unbewertete Karten geben keine Platte. Die Arena-Pickrate ist nullable (D-67), hat zwei Dezimalstellen (`to_fixed_2`: exakter Dezimalwert, Gleichstand nach oben wie `toFixed`; `{:.2}` rundet 0,125 auf 0,12, das Skript auf 0,13) und färbt nur den Wert nach der numerischen Tier-ID (`PickRateColor`). Der Champion-Name wird wie `trim()` und `replace("{champion}", name)` des Skripts behandelt (`$&`, `$$`, `` $` ``, `$'` im Namen sind Muster; U+FEFF wird gekürzt, U+0085 nicht).
- **Orakel** (`tools/oracle`): `cases/overlay_augment_selection.mjs` (79 Fälle) treibt den echten Controller in `node:vm` mit Handuhr wie `augment-selection.test.mjs`; `cases/overlay_augment_badges.mjs` (48 Fälle) bootet die echte Overlay-Seite (`cases/_overlay_boot.mjs`: `overlay.html`, `shared.js`, `i18n.js`, `overlay-control.js`, `augment-selection.js`, `overlay.js` in jsdom, nur Tauri-Events, Storage, Uhren, Fensterursprung und -größe von außen) und zeichnet den Layer nach jedem Op auf; `overlay_augments.mjs` bekam zwei Ankerfälle (Zweitmonitor mit 1,5-facher Skalierung, Skalierung 0). Goldens: `overlay_augment_selection.json`, `overlay_augment_badges.json`, `overlay_augments.json`; Replay in `crates/companion-core/tests/overlay_augment_selection.rs`.
- **Overlay-Prozess:**
  - `store.rs` füttert den `Controller` in Ereignisreihenfolge: `augment-selection` geht beim Eintreffen hinein, der Empfangsstempel (`augment_selection`) erneuert sich nur, wenn der Controller den Snapshot nimmt (ein verworfener ändert die Fristen im JS nicht); jede Meldung des Master-Schalters ruft `set_enabled(allowed, snapshot bekannt)` (`overlay.js:910-922`).
  - `panels/augment_badges.rs`: `paint(ui, badges, ctx)`, `plate_width`/`plate_rect` (gemessen: `width: max-content` unter `max-width`, Kopien mit Auslassungspunkten in der Kontextzeile, zweite Zeile abgeschnitten), `origin_of` (Fensterposition aus `ViewportInfo::inner_rect` mal der UI-Skalierung, Skalierung = `pixels_per_point`; ohne gemeldete Position keine Platten wie `!overlayOrigin`), `plates` (Env aus Store und Frame). Farben aus dem `Theme`; Schrift über `css_mono`/`BOLD_FAMILY`; keine Eingabe (`selectable(false)`).
  - `theme.rs`: neue Felder `line_strong`, `tier`, `tier_mayhem`; Werte des Overlay-Dokuments (siehe Nachbesserung).
  - `app.rs` (klein und lokal): kein Platzhalter mehr für `Panel::Augments`, ein Block, der Platten berechnet und zeichnet; für `Panel::Augments` gilt im Gate immer `HoldMode::Always` (das JS liest für den Layer keinen Hold; ein fehlender Eintrag würde sonst auf Tab fallen).
  - `Panel::freshness()` (Ticket 68, `Remaining`) bleibt die Zeitentscheidung der Shell und plant den Frame zum Fristende (`repaint_after`); der Controller prüft dieselben Fristen noch einmal, weil sein Orakel sie braucht. Beide rechnen auf `OverlayState::evidence_now()`.

**Zuordnung `ui/tests/augment-selection.test.mjs` (36 Fälle, Datei `overlay_augment_selection` = Controller-Golden, `overlay_augment_badges` = Seiten-Golden, `panel_augment_badges` = kittest):**

| # | Fall (Zeile) | Neuer Test |
|---|---|---|
| 1 | native master clears choices … (32) | Controller `master-off-clears-and-needs-a-fresh-generation`; `store` `the_master_switch_tells_the_augment_consumer_in_event_order`; Panel `the_master_switch_the_tier_switch_and_move_mode_each_hide_the_plates` |
| 2 | new visible generation before master-on (47) | Controller `generation-before-master-on-accepts-its-next-revision` |
| 3 | idle from a newly started session (62) | Controller `idle-of-a-new-session-is-not-the-stopped-session` |
| 4 | uncertain collapse retains offer (73) | Controller `uncertain-collapse-retains-the-offer-through-the-ttl` |
| 5 | unknown live variant admits champion-mode (86) | Controller `unknown-live-variant-admits-a-champion-mode-population` |
| 6 | Arena, Bravery, Custom Mayhem mode-wide (97) | Controller `mode-wide-basis-tiers-without-invented-variants-queue-{1700,1710,1740,2400,3270}` |
| 7 | mode-wide scope stays distinct (116) | Controller `mode-wide-scope-stays-distinct-and-foreign-variants-are-unrated` |
| 8 | unknown scale labels, expired sources (127) | Controller `unknown-scale-label-or-expired-source-*` (5 Fälle), dazu `source-ages-out-while-the-snapshot-stays-fresh`, `source-fields-are-all-required` |
| 9 | reroll cannot render through a saved choice (133) | Controller `reroll-cannot-render-a-rating-through-a-saved-choice`, `a-saved-choice-of-the-same-offer-stays-rated` (Identität über `ChoiceRef`) |
| 10 | same generation cannot switch champion or session (141) | Controller `same-generation-cannot-silently-switch-champion-or-session`, `…-mode-variant-or-session` |
| 11 | capture coordinates convert … (149) | `overlay_augments` `anchor-second-monitor-dpi-1.5`, `anchor-zero-scale` |
| 12 | renderBadge: two slot-correct plates, nothing for unrated (185) | Seite `unrated-slot-yields-no-plate-and-mode-wide-card-says-general` (Slot, Tier, Zeilen, Platz, Metriken); Panel `an_unrated_card_has_no_plate_in_the_shell`, `the_plates_take_no_input` (Klick-Durchlass: keine Eingabe; das Fenster ist ohnehin durchklickbar, Ticket 27) |
| 13 | renderBadge returns null when the label is unusable (220) | Seite `every-card-unrated-leaves-the-layer-hidden`, `a-card-without-identity-or-with-low-confidence-has-no-plate`, `badges-need-room-above-the-viewport-bottom`; ein fremder `ratingLabel` entfällt: das Rust-Modell hat genau eine Bewertungsquelle |
| 14 | Arena champion rating: scope line and two-decimal PR (250) | Seite `arena-champion-rating-shows-the-two-decimal-pick-rate` (inkl. Gleichstand 0,125 → 0,13); Panel `the_arena_pick_rate_has_two_decimals_and_a_missing_one_none`, `the_shell_paints_three_plates_with_their_tiers_and_two_lines` |
| 15 | missing, invalid, out-of-range pick rates (279) | Seite `missing-invalid-and-out-of-range-pick-rates-keep-a-plain-plate`, `mayhem-never-shows-a-pick-rate-and-a-crossed-rating-is-dropped` (NaN und Infinity gibt es in JSON nicht, sie lesen als `null`) |
| 16 | only the pick-rate value is coloured (310) | Seite `pick-rate-colour-follows-the-numeric-tier-id-only`; Panel `the_pick_rate_value_is_the_only_coloured_text` |
| 17 | compact plates are tier-only (346) | Seite `narrow-cards-give-compact-tier-only-plates`; Panel `a_compact_plate_is_the_tier_letter_alone_in_its_minimum_width`, Snapshot `augment_badges_compact` |
| 18 | four translation sets, text never HTML (367) | Seite `four-languages-and-the-text-never-becomes-markup` (en/de/es/ko/fr, `<img>`, Leerraum, `$&`); Panel `the_texts_follow_the_ui_language_and_only_a_language_code_counts` (`de_DE` ist kein Sprachcode), Snapshot `augment_badges_german` |
| 19 | renderBadge falls back to I18N and to keys (390) | entfällt in dieser Form: es gibt kein DOM; `i18n::t` (Rückfall Sprache → en → Schlüssel) hat sein Golden in `i18n` |
| 20–21 | long-lived overlay retries … backoff (409, 2 Läufe) | kein Augment-Fall: Katalog-Retry von `overlay.js`; Tests `a_failed_load_is_tried_again_by_an_event_for_the_same_locale_after_the_backoff`, `a_live_tick_retries_a_failed_load_only_after_the_backoff` in `catalog.rs` (Ticket 28) |
| 22 | previous item key cooldown does not block a new patch (449) | ebenso Katalog (Tickets 28/67), kein Augment-Fall; Backoff je Anfrage: `a_failed_retry_waits_for_a_whole_backoff_from_its_own_failure`, `an_outdated_failure_leaves_no_backoff_for_the_newest_load` in `catalog.rs` |
| 23 | no current selection before a confirmed snapshot (481) | Controller `no-current-selection-before-a-confirmed-snapshot` |
| 24 | visible and hidden preserve order, not visibility (482) | Controller `dialog-hidden-keeps-the-order-but-not-the-visibility` |
| 25 | alt tab hides without ending the selection (487) | Controller `alt-tab-hides-the-overlay-without-ending-the-live-selection`, `minimised-or-unknown-foreground-never-shows-the-cards`; Seite `alt-tab-minimise-and-hidden-dialog-hide-the-layer`; Panel `the_phase_the_dialog_and_the_foreground_decide_whether_the_plates_show` |
| 26 | expired transport hides the badges, invents no pick (488) | Controller `expired-transport-hides-the-badges-and-invents-no-pick` (offen, gleiche Karte, Geometrie `null`), `the-ttl-boundary-is-strict`; Panel `the_plates_leave_with_the_evidence_and_a_newer_revision_renews_it` |
| 27 | same content higher revision renews (489) | Controller `same-content-higher-revision-renews-the-evidence`; Panel (derselbe Test) |
| 28 | higher rating revision cannot renew old ages (490) | Controller `higher-rating-revision-cannot-renew-old-observation-ages`, `visibility-and-identity-ages-have-their-own-deadline`; Panel `the_ages_in_the_snapshot_shorten_its_life` |
| 29 | terminal snapshot overrules late hydration (491) | Controller `terminal-snapshot-overrules-late-hydration-and-events` |
| 30 | new generation accepts a low revision (492) | Controller `new-generation-accepts-a-low-revision-and-rejects-an-older-session` |
| 31 | invalid slots and rectangles fail closed (493) | Controller `invalid-snapshot-fails-closed-*` (31 Fälle: Slot, Rect außerhalb, Capture zu klein, Alter `null`, Überlappung, …), `fewer-than-three-cards-is-no-offer`, `more-than-three-cards-is-no-offer`, `two-cards-as-the-first-snapshot-show-nothing` |
| 32 | listener registration before hydration, newer event wins (499) | Reihenfolge: Controller `events-and-hydration-race-newer-event-wins`; die Registrierung ist die Pipe-Sitzung, der Store wendet Ereignisse der Reihe nach an |
| 33 | slow hydration discounts request time (507) | Controller `a-hydration-reply-pays-for-the-time-it-took` (`transport_age` bleibt im Port; der Overlay-Prozess hydriert nicht und übergibt 0, wie in Ticket 68 festgehalten) |
| 34 | concurrent connect registers once (508) | entfällt: Transport (Pipe-Sitzung, Tickets 23/24), kein Zustand des Controllers |
| 35 | wrong patch and mixed provider scales (520) | Controller `live-game-patch-must-match-the-source-patch`, `ratings-of-one-offer-need-one-provider-and-one-scale`; Seite `a-rating-of-another-patch-or-provider-has-no-plate` |
| 36 | dispose cancels timers and registration (526) | entfällt als Aufruf (der Prozess endet); Aufräumen bei Master aus: Controller `master-off-clears-and-needs-a-fresh-generation` (Angebot und Fristen weg) |

**`ui/tests/augment-badge-layout.test.mjs` (7 Fälle):** unverändert in `overlay_augments.json` (Ticket 17): `layout-{1280x720,1920x1080,2560x1440,3840x2160}` (Metriken, Höhe, Platz in der Karte), `layout-1920x1080` (Plattenanker), `layout-dpi-2`, `layout-client-shifted`, `layout-flat-viewport`, `layout-card-near-edge`, `layout-no-vertical-room`, `layout-nan-viewport`, `layout-zero-scale`, `layout-no-geometry`, `layout-card-too-narrow`, `layout-compact`. Neu auf der Seitenebene: `client-{1080p,4k-dpr-2,4k-dpr-1,second-monitor,1440p-dpr-1.25}`, `window-moves-and-rescales-under-the-cards`.

**`tests/preview/preview.spec.js` (Augment-Fälle) und verwandte Specs:**

| Spec | Neuer Test |
|---|---|
| „three readable augment badges stay separated inside client viewport" (1080 und 1568, en/de) | Seite `preview-client-1080x720-dpr-1.25-{en,de}`, `preview-client-1568x1029-dpr-1.5-{en,de}`; Panel `a_plate_hangs_centred_from_its_top_and_stays_inside_its_maximum_width` (Mitte, Oberkante, Höhe, Breite, getrennt) |
| „augment tiers sit inside three detected cards and stale evidence hides badges" | Seite `preview-three-cards-1920x1080` (605,5/958,5/1315,5, Oberkante 620,99, 307 px), `preview-stages-unrated-reroll-hidden-reopened`, `preview-evidence-ends-without-new-evidence`; Panel `three_valid_cards_make_three_plates_at_the_places_of_the_preview`, `the_plates_sit_over_the_cards_in_the_window`, `an_unrated_card_has_no_plate_in_the_shell`, `the_plates_leave_with_the_evidence_…` |
| „live augment offers require a positive matching current game identity" und „live retains hidden augment choices …" | kein Overlay-Fall: Karte `#live-mayhem` des Hauptfensters (Live-Tab, Phase 5) |
| `augment-source.spec.js` (drei Flächen, Plattenlayout, Pickrate-Zeile je Sprache) | Seite `source-spec-plates-*` (Mayhem, de, langer Name, 220 px nach oben verschobener Client), `source-spec-pick-rate-row-*`; Panel `a_long_champion_name_ends_in_an_ellipsis_…` |
| `overlay-w2-integration.test.mjs` „augment badges redraw on PR-only, tier-id-only, mode and language changes" | Seite `arena-champion-rating-…`, `pick-rate-colour-…`, `mayhem-never-shows-…`, `four-languages-…`, `a-hidden-window-hides-…` |

**kittest** (`crates/companion-overlay/tests/panel_augment_badges.rs`, 35 Tests): drei Karten (Platten an den Orten des Previews), zwei Karten (nichts, auch als erster Frame und nach drei), eine unbewertete Karte, 1080p und 4K bei Skalierung 2, kompakt, Deutsch; Snapshots `augment_badges_{1080p-three-cards,4k-three-cards,unrated-card,two-cards,german,compact}.png` (zwei Läufe ohne Abweichung). Dazu Gate-Bedingungen im Frame: Phase/Dialog/Vordergrund/minimiert, TTL und Erneuerung, verworfener Snapshot erneuert nichts, Alter aus dem Snapshot, Master/Mayhem-Schalter/Move-Mode, kein Hold, Sprache, Fensterursprung und fehlender Ursprung, Folgeframe zum Fristende. In `evidence_clock.rs` beobachten die fünf Augment-Tests jetzt die echte Platte („General") statt des Platzhalters, mit gültigen Angeboten; `store.rs` bekam drei Tests (verworfener Snapshot, Master unbekannt, Master aus).

**Rot-Beleg (vor der Umsetzung):** Core-Orakel gegen den Rumpf (`accept` gibt `false`, `badges` leer): beide Tests rot, „case master-off-clears-and-needs-a-fresh-generation diverges from the golden" und „case preview-three-cards-1920x1080 diverges from the golden". Panel-Tests ohne den Zeichenaufruf in `app.rs` (`if false && …`): 19 von 33 rot, darunter `the_shell_paints_three_plates_with_their_tiers_and_two_lines`, `two_cards_paint_nothing_and_a_third_brings_the_plates_back`, `the_plates_need_no_hold_key`, `the_master_switch_the_tier_switch_and_move_mode_each_hide_the_plates` und alle sechs Snapshots; danach 33/33 grün (jetzt 35).

**Mutationsproben** (je zurückgesetzt, Läufe im Ziel-Verzeichnis des Worktrees):
- Drei-Karten-Regel (`choices.len() >= 2`): Controller- und Seiten-Golden rot (`fewer-than-three-cards-is-no-offer`, `fewer-than-three-cards-hide-at-the-first-frame`).
- Zwei Dezimalstellen (`{:.2}` statt `to_fixed_2`): Seiten-Golden rot (`arena-champion-rating-shows-the-two-decimal-pick-rate`, der Gleichstand 0,125).
- Vordergrund-Bedingung weg: beide Goldens rot (`alt-tab-hides-…`, `alt-tab-minimise-and-hidden-dialog-hide-the-layer`); Minimiert-Bedingung weg: rot (`minimised-or-unknown-foreground-…`); Phase und Dialog zusammen weg: Controller-Golden rot (`hidden-snapshot-needs-no-geometry-and-visible-one-does`). Die Dialog-Bedingung allein ist ein äquivalenter Mutant: `accept` lässt `pending_visible` nur mit `dialogVisibility == "visible"` zu und `obscure` setzt die Phase mit, also trägt die Phase-Bedingung dieselbe Entscheidung.
- Move-Mode, verstecktes Fenster, Mayhem-Schalter, unbekannter Ursprung (auf 0/0 gesetzt): je ein Seiten-Fall rot (`move-mode-hides-the-layer`, `a-hidden-window-hides-the-layer-and-shows-it-again`, `the-mayhem-tier-switch-decides-…`, `origin-unknown-until-the-window-reports-it`).
- Hold des Gates gilt auch für die Platten: 18 von 33 Panel-Tests rot (`the_plates_need_no_hold_key`). Verworfener Snapshot erneuert den Empfangsstempel: 3 `store`-Tests rot. Master erreicht den Controller nicht: 18 Panel-Tests rot. Mayhem mit der Arena-Skala: `the_panel_takes_its_colours_from_the_theme_it_is_given` rot. Kein Ursprungsversatz: `a_window_away_from_the_desktop_origin_shifts_the_plates_with_it` rot.

**Gates (Worktree-Wurzel, Endstand des Baums, alle Exit 0):** `cargo fmt --all -- --check` Exit 0; `scripts/gates.sh rust` Exit 0 (1576 Rust-Tests ohne Fehlschlag, darunter 2 Core-Goldens dieses Tickets, 35 Panel-Tests, 19 Store-, 17 Evidenz-Tests; clippy `-D warnings` auf den neutralen Crates und auf `companion-app`); `scripts/gates.sh win` Exit 0; `scripts/gates.sh js` Exit 0 (720 Node-Tests, `oracle:check` ohne Abweichung: `overlay_augment_selection` 79, `overlay_augment_badges` 48, `overlay_augments` 23 Fälle, zweiter Lauf byte-gleich).

**Abweichungen:**
- Kein Timer: das Verdecken am Fristende ist ein Vergleich beim Lesen (`get(now)`), im Ergebnis gleich (Orakel `expired-transport-…`, `the-ttl-boundary-is-strict`). Die Identität einer gehaltenen Karte ändert das Verdecken nicht (der Timer erzeugt im JS neue Objekte, das Angebot ist dann aber nie sichtbar).
- Ein TTL, der keine Zahl ist, gilt als unbrauchbar (das JS würde `"500"` per Umwandlung annehmen; der Strom sendet Zahlen); wie die Frist in `gate.rs`.
- Ablauf einer Bewertung ohne neues Ereignis: überholt durch die Nachbesserung (Review), der Frame hält die Entscheidung des letzten Zeichnens.
- Move-Mode: der Store bildet `moving()` als `allowed && on` ab (bestand schon); das JS setzt `moving` bei Master aus auf `false` zurück und kennt kein „wieder an" ohne neues Ereignis. Die Orakel-Wiedergabe folgt dem JS, die App dem Store.
- Neue `Theme`-Felder (`line_strong` ist seit der Nachbesserung `#34343f`, der berechnete Wert des Overlay-Dokuments); die Tier-Töne und die Plattenfarben validiert das Browser-Golden `overlay_theme.json`. Die Pickraten-Farben (`#24E8CC` …) stehen als Zahlen in `PickRateColor`, weil sie im Skript literal stehen und keine Theme-Tokens sind.
- Die Pickraten-Farben (`#24E8CC`, `#BCC1C5`, `#FC5C5C`) stehen als Zahlen in `PickRateColor` im Core, weil sie im Skript literal stehen und keine Theme-Tokens sind.
- Kein Neuaufbau des Vorschau-Ladeverfahrens: `--preview` setzt weder Master-Schalter noch `mayhemTier_v1` und stempelt die Bewertungszeiten des Szenarios nicht neu (die Datei ist von 2023-11); die Vorschau zeigt daher keine Platten. Das betrifft alle Panels (der Store kennt den Master-Schalter dort nie) und ist hier nicht angefasst.

**Offen bis Push:** Windows-Laufzeit: `ViewportInfo::inner_rect` des echten Overlay-Fensters (winit liefert die Client-Position; hier nur über das Test-Harness eingespeist) und die Skalierung bei Windows-Zoom; JetBrains Mono/Consolas im ausgelieferten Binary (Ticket 70); Snapshots unter Windows (hier Software-Renderer); Zusammenspiel mit der vom Host gespiegelten Fenster-Position (Ticket 27) bei Mehrmonitor-Setups; die Platten gegen ein echtes Spiel (Live-Abnahme).


### Nachbesserung (Review)

Nach dem Merge der Tickets 70/71 (`Theme::terminal()` heißt `Theme::overlay()`, Werte aus dem Overlay-Dokument, Browser-Golden `crates/companion-overlay/tests/golden/overlay_theme.json`, Hilfen in `tests/common/mod.rs`) trug der Baum noch `Theme::terminal()` im Panel-Test und die Terminal-Wert `line_strong`; beides ist behoben. Je Befund erst rot, dann grün.

1. **Plattenfarben (minor).** `line_strong` ist `#34343f`, der berechnete Wert des Overlay-Dokuments (`tokens.css:29`; `overlay.html` trägt kein `data-theme`). `tools/oracle/export-overlay-theme.mjs` hat eine Szene „augment plates": die echte Seite zeichnet über die Preview-Laufzeit (`previewRuntime.emit` eines `augment-selection`-Snapshots aus `fixtures.js`: Arena S/B/A, reopened C, D, und dieselben fünf Stufen in Mayhem mit neuer Generation) und liest Hintergrund (`#16161ff5`), Rand oben und rechts, Tier-Buchstabe, Kontext-, Quellen-, Pickrate-Beschriftung und Pickrate-Wert (`#24e8cc`) sowie die Randfarbe links je Tier und Skala (`augment.*`, 19 neue Einträge, sonst keine Änderung am Golden). `tests/panel_augment_badges.rs::the_colours_are_what_the_overlay_document_computes_for_the_plates` vergleicht `Colors::from_theme`, `tone` und alle zehn Tier-Töne damit; der alte Vergleich mit dem Terminal-Block entfällt. Rot: derselbe Test mit `#2A2A2A` („left: #2A_2A_2A_FF right: #34_34_3F_FF").
2. **Textzeilen (major).** `augment_badges.rs`: der Kopierblock setzt beide Zeilen selbst: gleicher linker Rand (`tier.right() + gap`), Zeilenabstand null (`item_spacing` null), zweite Zeile direkt unter der ersten auf den CSS-Zeilenhöhen (`context_line`, `source_line`), der Block senkrecht in der Platte zentriert; vorher zentrierte `add_sized` jede Zeile und der Elternabstand schob sie auseinander. Neue Tests: `both_copy_lines_start_at_the_left_edge_of_the_copy_block_without_a_gap` (kurze Anbieterzeile „Blitz" unter „General": gleicher x, eine Zeilenhöhe Abstand, Block zentriert), `a_long_provider_row_is_cut_at_the_plate_and_the_context_line_ends_in_an_ellipsis` (Karte von 130 px: erste Zeile mit Auslassungspunkten, zweite Zeile breiter als der Block und am Innenrand der Platte abgeschnitten, gleicher linker Rand), `the_shell_places_both_lines_of_every_plate_at_one_left_edge` (durch die Shell; Tier-Buchstabe, Lücke, beide Zeilen). Rot vor der Änderung: alle drei („the same left edge, left: 974.5469 right: 974.53125", „no gap"); danach grün, Snapshots (neu erzeugt, zweiter Lauf ohne Abweichung) zeigen beide Zeilen links bündig.
3. **Bewertung beim Zeichnen (major).** Das DOM entscheidet eine Bewertung, wenn `renderAugmentBadges` läuft: bei einem Ereignis des Stroms, beim Master-Schalter, bei Mayhem-Schalter und Sprache, beim Move-Mode und bei Änderungen des Fensters; der Timer des Controllers beobachtet die Evidenz, nicht den Ablauf der Bewertungsquelle. Der Core bleibt unverändert (`Env::wall_now_s` ist die Wanduhr des letzten Zeichnens), der Aufrufer reicht diese Zeit statt der aktuellen. Overlay: `OverlayState::augment_redraw_wall_ms` (neu) hält die Wanduhr des letzten Zeichnens durch ein Ereignis (angenommener Snapshot, Meldung des Master-Schalters, Move-Mode, geänderter Wert von `mayhemTier_v1` oder `uiLang_v1`; wie `applyRemoteChange` meldet ein unveränderter Wert nichts), `panels::augment_badges::Redraw` die des Fensters (Ursprung oder Größe geändert); der Frame bewertet mit der jüngeren. Das Ende der Evidenz nimmt die Platten wie bisher im Frame weg (`Panel::freshness()` und `is_visible`). Orakel: die vorher `quiet` geschalteten Schritte sind aufgezeichnet (`quiet` entfällt in `overlay_augment_badges.mjs` und in der Wiedergabe), der Fall `ratings-age-out-of-their-source-window` hält bei +2000 ms die Platten (JS-DOM), blendet sie bei +2200 ms aus und bewertet beim nächsten Snapshot neu; neu `a-rating-keeps-its-decision-until-the-page-draws-again` (Fensterbewegung zeichnet neu) und `a-language-change-draws-with-the-rating-of-that-moment` (50 Fälle im Seiten-Golden). Durch die Shell: `a_rating_is_decided_when_the_page_draws_and_not_when_it_expires` (Bewertung 2 s, Evidenz bei +1 s erneuert: bei +2 s und +2,199 s noch da, bei +2,2 s weg) und `an_event_a_switch_the_language_or_the_window_rate_the_cards_anew` (Fensterbewegung, Sprache, Mayhem-Schalter aus und an, Move-Mode, neuer Snapshot zeichnen neu; ein verworfener Snapshot und ein nicht gelesener Schlüssel nicht); dafür bewegt der Rig Wanduhr und monotone Uhr gemeinsam. Rot vorher: Core-Golden (`case ratings-age-out-of-their-source-window diverges from the golden`, die Wiedergabe mit der aktuellen Wanduhr) und beide Shell-Tests.

**Mutationsproben (je zurückgesetzt):** Rand `#2A2A2A` → Farbtest und alle fünf Snapshots rot. Zweite Zeile mit 3 px Abstand bzw. ohne Nullabstand → die drei Zeilentests und vier Snapshots rot; zweite Zeile zentriert statt links → zwei Zeilentests und vier Snapshots rot. Frame bewertet mit der aktuellen Wanduhr → beide Zeichenzeit-Tests rot. Store notiert kein Zeichnen für den Strom → `an_event_…` rot; Fensteränderung zeichnet nicht → `an_event_…` rot; Sprachwechsel zeichnet nicht → `an_event_…` rot, Wiedergabe `a-language-change-draws-with-the-rating-of-that-moment` rot.

**Gates (Worktree-Wurzel):** siehe Bericht; alle Exit 0.

**Abweichungen:** Wie der Store für `apply_remote_change` meldet auch das Overlay einen unveränderten Schlüsselwert nicht als Änderung (die Seite tut das ebenso, `ui/storage.js:96`). Fensteränderungen erfasst der Frame beim Zeichnen der Platten; ändert sich das Fenster, während keine Platten sichtbar sind, ist der nächste Auslöser ohnehin ein Snapshot. Das verborgene Fenster (`document.hidden`) kennt der Prozess nicht (`window_hidden` ist immer `false`).

**Offen bis Push:** unverändert (Windows-Laufzeit von `inner_rect`, Skalierung, Schriften, Snapshots unter Windows).

CHANGELOG-Zeile: - **Augment-Badges (Ticket 37):** Das Overlay legt die Tier-Platten der Augment-Auswahl wieder über die drei Karten (Arena und Mayhem): Der Zustand folgt wie `ui/augment-selection.js` den Snapshots in Ereignisreihenfolge (Drei-Karten-Regel, Generation/Revision, Master-Sperre, Fristen aus den Altersangaben, Kartenidentität, `sourceMatches`) und liegt pur in `companion-core`, mit Goldens aus dem laufenden JS (Controller 79 Fälle, Seite mit echtem `overlay.js` 50 Fälle); die Platten erscheinen nur bei sichtbarem Dialog, Vordergrund, nicht minimiert, ohne Move-Mode, mit bekanntem Fensterursprung und eingeschaltetem Mayhem-Schalter, ohne Hold; unbewertete Karten bekommen keine Platte, die nullbare Arena-Pickrate hat zwei Dezimalstellen (Gleichstand wie `toFixed` nach oben); wie die Seite bewertet das Overlay die Karten beim Zeichnen (Ereignis des Stroms, Schalter, Sprache, Move-Mode, Fensteränderung) und nicht beim bloßen Ablauf der Bewertungsfrist, nur das Ende der Evidenz nimmt die Platten weg; beide Textzeilen stehen ohne Zeilenabstand am selben linken Rand; Farben aus dem berechneten Overlay-Dokument (Rand `#34343f`), gegen das Browser-Golden `overlay_theme.json` mit einer Augment-Szene geprüft; kittest für drei Karten, zwei Karten, unbewertete Karte, 1080p und 4K, Mutationsproben an Drei-Karten-Regel, Pickrate, Bedingungen, Textzeilen und Zeichenzeitpunkt.
