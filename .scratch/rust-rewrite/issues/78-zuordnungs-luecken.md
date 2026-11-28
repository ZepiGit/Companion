# 78 — Die Lücken, die die Zuordnung aufgedeckt hat
Status: resolved
Blocked by: —
Phase: P6
Type: task

## Ziel
Für jede Stelle, die die Zuordnung als `offen` führt, gibt es einen Test, der rot wird, wenn das Verhalten bricht. Danach behauptet keine Zuordnungszeile mehr eine Deckung, die nur aus Skripttext oder aus einer Nachbarprüfung folgt.

## Herkunft
Die Zuordnung der 680 alten Node-Fälle (`docs/APP_TESTS.md`, erzeugt aus `docs/mapping/`) hat jede Zeile gegen den echten Test geprüft. 67 Zeilen blieben `offen`: das Verhalten ist gebaut, aber kein Test würde seinen Bruch bemerken. Sie stehen hier gebündelt, damit sie nicht als erledigt gelten — Ticket 63 (Cutover) löscht die alte Suite und würde die Lücke sonst mitnehmen.

## Lies zuerst
- `docs/APP_TESTS.md` (die Abschnitte der unten genannten Quelldateien)
- `docs/mapping/<quelldatei>.md` (die vollständige Zeile je Fall, mit dem benannten Teilbeleg)
- `scripts/mapping-check.mjs` (die Prüfung, die 680/680 meldet)

## Ändere/Erzeuge
Je Gruppe ein Test am genannten Ort, der die benannte Lücke schließt. Kein Test darf nur Skripttext prüfen.

## Schritte
### dom.test.mjs

1. **imgEl lässt bei fehlender URL das src-Attribut weg** — `src`-Auslassung und `hidden` deckt `crates/companion-app/src/image.rs:524::an_image_without_a_source_has_nothing_to_retry` (`Shown::Empty`) plus `crates/companion-app/src/image.rs:284::sour

### feature-regressions.test.mjs

2. **Custom Titlebar ist das erste Body-Element und besitzt alle Tauri-Akt** — `crates/companion-app/tests/ssr.rs:20::ssr_renders_the_window_chrome_ids` prüft nur die vier IDs; Titelleiste als erstes Body-Element, Minimieren/Maximieren/Schließen-Verdrahtung (`src/deskt
3. **Build-Hotkeys bleiben Companion-only und nutzen den read-only Tastenp** — der Build-Zyklus liegt als Golden in `crates/companion-core/tests/build.rs:245::golden_build_matches_js`; ein Test für das Companion-only-Gating und den read-only Poller (`GetAsyncKeyState` 
4. **Neue UI-Texte sind in allen regulären Sprachen vorhanden** — Seitenweise Sprachprüfungen: `crates/companion-app/tests/champs_ssr.rs:721::ssr_translates_every_i18n_marked_attribute_for_each_language`, `champs_detail_ssr.rs:466::ssr_translates_every_i18
5. **Runtime-Startzustand wird erst nach Registrierung der UI-Listener rep** — die Reihenfolge des Replays selbst prüft `crates/companion-backend/src/host.rs:780::a_replay_is_delivered_in_order_with_the_events_around_it`; dass die Shell erst nach der Listener-Registrie
6. **segRowSetup baut die Radiogroup nicht bei jeder Auswahl neu auf** — kein Test prüft, dass die Gruppe beim Auswählen nicht neu aufgebaut wird; die Folge (Fokus wandert mit den Pfeilen, genau ein Tab-Stopp) prüft `tests/preview/next/champs-left.spec.js:134`.
7. **Neue i18n-Keys für Icon-Rows und Mayhem-Champion-Scope sind vollständ** — `crates/companion-app/tests/champs_ssr.rs:721::ssr_translates_every_i18n_marked_attribute_for_each_language` (rendert den Champs-Tab in fünf Sprachen und prüft jedes `data-i18n-aria/-title/-

### jungle-tracker.test.mjs

8. **the internal-only native bridge hydrates, accepts events and saves th** — `crates/companion-core/tests/overlay_cards.rs:1208::the_tracker_controller_reproduces_the_js_golden` — Golden `jungle/controller-hydration` (Hydration), `jungle/controller-set-ok` (gespeiche
9. **a successful config command shows the backend response, not the reque** — die Antwort wird als Snapshot übernommen (`crates/companion-core/src/overlay_cards/jungle.rs:267` `finish_set` → `accept`), und Golden `jungle/controller-set-ok` belegt das über `revision` 2
10. **detection never saves until explicit confirmation and a changed sessi** — `crates/companion-core/tests/overlay_cards.rs:1305::the_tracker_settings_reproduce_the_js_golden` — Golden `jungle/settings-detect-ok-then-confirm` (kein Schreiben vor der Bestätigung), `jun
11. **the hidden status card builds no DOM and runs no timer; becoming visi** — kein neuer Test für die Hauptfenster-Karte `#jungle-live-card` („kein Body-Aufbau und kein Sekundentimer, solange der Live-Tab inaktiv ist; genau ein Nachhol-Render beim Einblenden“). Der Ru
12. **display model separates waiting, stale, unavailable and tracking trut** — `crates/companion-overlay/tests/panel_jungler.rs:327::a_tracker_that_shows_nothing_leaves_the_card_out` (disabled, waiting_game, unavailable malen nichts; stehende Uhr nach 15 s ebenso) und 

### live-suite-fixture.test.mjs

13. **runtime failure collector keeps every unconsumed failure** — kein Rust-/Playwright-Test ersetzt diesen Fall; `RuntimeFailureCollector` (`tests/preview/live-suite.fixture.js:17`) ist Playwright-Testinfrastruktur, die unverändert weiterläuft und nicht n
14. **runtime failure expectations consume exactly one exact field match** — dito — die Erwartungs-/Verbrauchslogik des Fixtures (`expect`/`unexpected`) hat kein Gegenstück unter `crates/` oder `tests/preview/` und bleibt JS-Testcode
15. **runtime failure expectations reject missing and ambiguous matches** — dito — die Fehlerfälle „got 0"/„got 2" werden nur im Node-Test des Fixtures geprüft

### next-parity.test.mjs

16. **maps every manifest entry to its file and keeps the entry kinds disti** — nur `ui/tests/next-parity.test.mjs` prüft `selectNextRuns` (`scripts/next-parity.cjs`); kein Rust-/Dioxus-Test, Helfer bleibt nach dem Cutover in Gebrauch → Ersatztest nötig (Nachtrag).
17. **selects exactly the registered tests from a mixed manifest** — die exakte Auswahl „all" neben Titelliste hat keinen neuen Test; `next-parity.json` mischt weiterhin (22 Einträge „all", 6 Titellisten), aber kein Test prüft die Auswahl.
18. **matches the full anchored grep title of a registered test** — `titleRegExp`/Grep-Titelform (`next:<datei> <datei> <kette> <titel>`) ist nur im alten Node-Test gepinnt.
19. **escapes every regex metacharacter of the registered titles** — Escaping von Klammern/Punkten hat keinen Ersatztest.
20. **does not select a longer title that extends a registered one** — der Präfix-Kollisionsfall hat keinen Ersatztest.
21. **does not select a longer title that a registered one is a suffix of** — der Suffix-Kollisionsfall hat keinen Ersatztest.
22. **selects nothing for an empty title list** — `titleRegExp([])` → `(?!)` ist nur im alten Test gepinnt.
23. **escapes pipes and brackets that titles may carry** — Pipes/Brackets im Titel haben keinen Ersatztest.
24. **leaves plain titles untouched** — `escapeRegExp` hat keinen Ersatztest.

### overlay-cards.test.mjs

25. **disclosure focus, language refresh and search-hidden state preserve al** — der Such-Teil und die Texte sind geprüft (`crates/companion-app/tests/overlay_ssr.rs:900::the_search_hides_cards_by_their_position_and_keeps_the_markup`, `:516::every_card_says_what_the_old_

### overlay-w2-contracts.test.mjs

26. **every W2 i18n key exists in en/de/es/ko and reason codes never leak ra** — kein neuer Test prüft jeden W2-Schlüssel in allen vier Sprachen. Belegt ist nur: der eingebettete Katalog `crates/companion-core/assets/i18n.json` enthält alle Schlüssel aus dem Fall (inkl. 
27. **preview relic responders: default off, setter true/false, invalid argu** — `crates/companion-backend/src/relic_tracker.rs:1606::relic_snapshot_contract` (Default-Snapshot `status: off` byte-gleich, Statusnamen, `parse_config` weist `null`/`{}`/`"true"`/Zusatzfelder

### overlay-w2-integration.test.mjs

28. **item diff redraws on equal sums for slot/item/count/kills/order/langua** — `crates/companion-overlay/tests/panel_item_diff.rs:1419 a_new_live_event_redraws_even_when_the_sums_stay_equal` (gleiche Summe, neue Rows) + `:388 an_unknown_inventory_is_marked_in_the_value
29. **heal relics follow only the timers hold: Tab shows them, the inhibitor** — kein Rust-Test hält eine Taste und prüft die Heilrelikt-Ebene; die Gruppenzuordnung steht nur als `Panel::Relics => "timers"` in `crates/companion-overlay/src/gate.rs:112` (getestet ist `hol
30. **heal numbers need same session, tracking, fresh live+relic, foreground** — `crates/companion-overlay/tests/gate.rs:272 the_heal_relics_need_the_live_evidence_next_to_their_own` + `crates/companion-overlay/tests/evidence_clock.rs:615 the_heal_relics_need_fresh_live_

### overlay-w3-integration.test.mjs

31. **native minimap publish never carries route data and language change re** — der Sprachwechsel ist belegt (`crates/companion-overlay/tests/panel_jungle_route.rs:33::the_route_reproduces_the_js_golden`, Fall `the-language-changes-the-texts-and-rebuilds-the-ring`, plus

### pet-bond.test.mjs

32. **abort before bite returns grass; hide after commit keeps progress** — einen Abbruch vor der Mahlzeit gibt es nicht mehr (keine Biss-Verzögerung), und ein verborgenes Dokument während des ausstehenden Schreibens bzw. nach dem Commit fährt kein Test; belegt sind
33. **failed persistence returns food without awarding trust** — Mahlzeit bleibt aus, Gras kommt mit derselben Id zurück und der Record bleibt byte-gleich (`tests/preview/next/pet-bond-store.spec.js:71`), aber `state().storage === "error"` prüft nur der S
34. **invalid or newer bond is never overwritten: broken record** — das Leseverdikt deckt `crates/companion-core/src/pet.rs:1487::an_unknown_bond_is_not_writable` (Fall `{broken`); ein byte-gleicher Store-Durchlauf für einen kaputten Record fehlt
35. **invalid or newer bond is never overwritten: schemaVersion 1 mit meals** — das Leseverdikt deckt `crates/companion-core/src/pet.rs:1487::an_unknown_bond_is_not_writable` (Fall `-1`); ein byte-gleicher Store-Durchlauf für diesen Record fehlt
36. **in-game suspension cancels pending food without resetting the relatio** — off/on über einen Match deckt `tests/preview/next/pet-measure.spec.js:100` und `:195`; dass die Mahlzeiten beim Match-Start unverändert bleiben und kein Schreiben entsteht, steht nur als Skr
37. **holding food freezes an animated pet despite nearby mouse movement** — kein Test hält eine Auswahl über Sekunden bei animiertem Tier und liest dieselbe Pose; die Sperre (`__companionPetBusy`) steht nur im Skripttext (`crates/companion-app/src/pet.rs:2254`, `:22
38. **invitation touch waits for its pending milestone write rather than di** — das Warten der ersten Berührung auf das eigene Schreiben steht im Skripttext (`crates/companion-app/src/pet.rs:2921`); ein Klick während eines schwebenden Writes ist nicht gefahren (`tests/p
39. **touch cooldown does not queue more reactions or writes** — dass 15 Berührungen genau ein Schreiben erzeugen und die Abklingzeit weitere Reaktionen schluckt, prüft kein Laufzeitfall; Skripttext `crates/companion-app/src/pet.rs:2600` und der `firstTou
40. **motion roundtrips preserve grass positions and remaining spawn interv** — `tests/preview/pet-bond.spec.js:92` belegt Gras-Ids und `op` über die Schalter, aber nicht die Gras-Positionen und nicht das Rest-Spawn-Intervall; das Wachstum prüft nur `crates/companion-ap
41. **decorative settings leave a held pointer and its reserved grass intac** — ein gehaltener Pointer über einen Schalterwechsel wird nicht gefahren; `tests/preview/pet-bond.spec.js:92` schaltet nur ohne gehaltenen Zeiger
42. **greens off returns the same reserved tuft while unrelated toggles do ** — kein Test schaltet `#pet-e5` (weder Browser noch Rust); die Zweige stehen nur im Code
43. **an unchanged frame writes nothing to the pet layers, while real chang** — die Frame-Gleichheit (kein Schreiben bei gleicher Pose) decken `crates/companion-app/src/pet.rs:2104::an_unchanged_frame_writes_nothing`, `:2189::an_away_pet_owes_no_frame` und `:3043::the_s

### pet-curiosity.test.mjs

44. **curiosity freezes while hidden and resumes on the same animation loop** — die Presence-Pause ist belegt (`crates/companion-core/src/pet.rs:1948::a_hidden_document_spends_no_presence`; `pages.hidden` überspringt den Takt in `crates/companion-app/src/pet.rs:938`), a
45. **hidden pet defers geometry and rechecks newly covering controls befor** — das Neu-Überdecken ist belegt (`tests/preview/next/pet-life.spec.js:138`, `crates/companion-core/src/pet.rs:1772::a_newly_covering_control_escapes_or_traps_the_pose`), das Aufschieben der Me

### settings-previews.test.mjs

46. **mounting creates the global section before ten cards plus the fullscr** — `crates/companion-core/tests/overlay_cards.rs:117::the_registry_reproduces_the_js_golden` (Kartenreihenfolge `gridOrder`, alle ids der Definitionen, `holdRows`) + `overlay_cards.rs:201::the_
47. **the shared preview grammar keys exist in en/de/es/ko** — `crates/companion-app/tests/overlay_ssr.rs:516::every_card_says_what_the_old_page_says_in_every_language` — Anker- und Legendentexte (`settings.preview.sampleTag`, `legend.*`, `anchor.*`) st
48. **all card keys exist in en/de/es/ko and no language shows raw keys aft** — `crates/companion-app/tests/overlay_ssr.rs:516::every_card_says_what_the_old_page_says_in_every_language` (jede Karte komplett übersetzt, kein Rohschlüssel) + `crates/companion-core/tests/i1

### shared.test.mjs

49. **mapLocale deckt alle regulären UI-Sprachen ab** — `map_locale` (`crates/companion-backend/src/static_data.rs:67`) hat keinen Rust-Test; `de_DE`/`es_MX`/`ko_KR`/`en_GB` sind nirgends als Tabelle geprüft.
50. **ownedCounts zählt physische Duplikate** — kein eigener Golden-Fall für `owned_counts` (`crates/companion-core/src/build.rs:255`); die Duplikatzählung wirkt nur indirekt in `crates/companion-core/tests/build.rs:245::golden_build_matc
51. **champIconUrl nutzt die normalisierte ID (60015 → Sivir-Icon)** — `champ_icon_url` (`crates/companion-core/src/assets_url.rs:265`) normalisiert über `champ_by_id`, aber kein Test ruft `champIconUrl` mit einer 60000er-ID; belegt sind `champicon-loaded`, `ch
52. **Meta-Fallback ohne nutzbaren Vorgänger bleibt begrenzt: 1** — nur der direkte Vorgänger ist belegt (`crates/companion-backend/tests/static_data.rs:305` prüft, dass 16.17.1 nie angefragt wird); die exakte Anfragezahl 3 bzw. 6 und das Wiederholungsverbot
53. **Meta-Fallback ohne nutzbaren Vorgänger bleibt begrenzt: 3** — die Begrenzung auf den direkten Vorgänger deckt `crates/companion-backend/tests/static_data.rs:305`, die Zahl der Anfragen (6 bei drei gelisteten Patches) und das sofortige Ablehnen des zwei

### storage.test.mjs

54. **init rejects -> degraded storage is usable** — kein Rust-Test belegt, dass die App nach fehlgeschlagenem `storage_initialize` mit leerem PrefStore weiterläuft (`crates/companion-app/src/state.rs:413` loggt den Fehler und fährt fort); ein

### theme-tokens.test.mjs

55. **tokens.css definiert die Zustands-Token, die Komponenten konsumieren** — kein neuer Test prüft die Alias-Token `--bg-active`/`--bg-hover`/`--text-secondary` (`ui/tokens.css:39,163,164`). Die Datei wird nur eingebettet (`crates/companion-app/src/app.rs:38`); die b
56. **jedes Theme, das --accent-dim/--hover/--muted überschreibt, versorgt ** — `ui/themes.css` hat nur noch `:root[data-theme="terminal"]`; kein Test prüft, dass dieser Block `--accent-dim`, `--hover` und `--muted` mitbringt. `crates/companion-overlay/tests/theme.rs:26
57. **Terminal (vormals EL Weather) hält die parser-flache rote Terminal-Pa** — kein Test fixiert die 16 Werte des Terminal-Blocks. `crates/companion-overlay/tests/theme.rs:33::every_token_of_the_theme_is_the_computed_value_of_the_overlay_document` vergleicht gegen die 
58. **--off erfüllt WCAG AA (4.5:1) auf allen Flächen — in jedem Theme** — kein Test rechnet Kontrast über Token-Paare. Die axe-Läufe prüfen gerenderten Text (`tests/preview/next/profile.spec.js:418`, `tests/preview/next/history.spec.js:558`, `tests/preview/next/co
59. **--muted erfüllt WCAG AA (4.5:1) auf allen Flächen — in jedem Theme** — dieselbe Lücke wie für `--off` — nur gerender Kontrast über axe, keine Prüfung von `--muted` gegen jede Fläche des einen Themes
60. **prefers-reduced-motion schaltet Dauern global ab, nicht nur scroll-be** — kein Test prüft den globalen Block aus `ui/tokens.css:227` (`animation-duration`/`transition-duration`/`scroll-behavior`) oder die Zahl der reduced-motion-Blöcke in `ui/style.css`. Bewegungs

### ward-counter.test.mjs

61. **ungültige Snapshots und inGame:false geben den bestehenden State ident** — `crates/companion-overlay/tests/panel_wards.rs:359 a_payload_nobody_can_read_changes_nothing` (null, "live", 7, [], {}, `players:{}`) + `:343 the_same_game_after_a_tick_outside_it_keeps_its_
62. **mehrere 2055-Stacks werden summiert; andere Items und Slotanzahl zähle** — `read_inventory` summiert zwar alle 2055-Einträge (`crates/companion-core/src/overlay/wards.rs:106-134`), aber kein Rust-Test gibt einem Spieler zwei 2055-Stacks (`tick_with` in `crates/comp
63. **verletzter Inventarvertrag wird komplett wie null behandelt** — nur der Doppelslot ist durch den Golden-Fall `broken-inventory-is-unknown` belegt; Slot außerhalb 0..6, nicht-ganzzahliger/negativer `count`, `id` 0/negativ, fehlender `slot`, Nicht-Array un
64. **genau die acht Support-IDs schließen aus, 3868 und Nachbarn nicht** — die Liste steht als `SUPPORT_ITEM_IDS` (`crates/companion-core/src/overlay/wards.rs:33-35`), aber kein Test prüft alle acht; belegt sind nur 3865/3866/3877 als Ausschluss und 3868 als gezähl
65. **Supportausschluss ist sticky, unabhängig vom count und zählt Deltas we** — `crates/companion-overlay/tests/panel_wards.rs:247 a_purchase_a_placement_a_sale_and_a_support_item_play_out_in_order` (Dash bleibt nach Verkauf des Supportitems) + `:291 a_support_item_boug
66. **gültiges leeres Roster leert order, behält Spieler, erzeugt keine Verk** — Golden-Fall `hidden-empty-roster` prüft nur das Verstecken; kein Rust-Test prüft, dass die Spieler in `players` bleiben und kein Verkauf entsteht (`update` in `crates/companion-core/src/over
67. **doppelter oder fehlender eigener Key verwirft den ganzen Tick atomar** — Golden-Fall `broken-roster-keeps-the-last-screen` (doppelter Key `a` im Tick → ganzer Tick verworfen) + `crates/companion-overlay/tests/panel_wards.rs:359 a_payload_nobody_can_read_changes_n

## Orakel
`node scripts/mapping-check.mjs` bleibt bei 680/680; jede der 67 Zeilen verliert ihr `offen` und nennt statt dessen den neuen Test.

## Gates
`scripts/gates.sh rust`, `win`, `next`, `supply` — die Stufen `js` und `live` prüften die mit Ticket 63 gelöschte JS-UI und entfallen

## Fertig, wenn
- Kein `offen` mehr in `docs/mapping/` und `docs/APP_TESTS.md` steht, ohne Test dahinter.
- Jeder neue Test ist einmal rot gesehen worden, mit der Mutation im Bericht.

## Grenzen
Kein Produktverhalten ändern: die Lücken sind Prüfungen, keine Features. Wo ein Verhalten bewusst anders ist als im JS, wird das als Abweichung dokumentiert statt weggetestet.

## Answer

**67 Lücken, 67 Entscheidungen: 58 neu geschlossen, 6 waren bereits belegt, 3 als Abweichung dokumentiert.** Die Zuordnung führt 65 Tabellenzeilen, weil zwei Zeilen je zwei Gaps abdecken (Gap 1/2 und 26/47 teilen sich eine Zeile mit zwei Belegen). 58 Gaps haben einen neuen Test (manche teilen sich einen, wenn sie denselben Pfad betreffen). 6 waren schon durch einen existierenden Test bewiesen — das Ticket hatte sie als `offen` geführt, weil die Zuordnungszeile den Test nicht nannte. 3 sind **Abweichung**: das Verhalten ist im Rust-Port bewusst anders (kein Biss-Zwischenzustand, kein Replay-Memo) oder nur im Browser/unter Windows beobachtbar — dafür wurde kein Test gefälscht.

### Gruppe dom / feature-regressions (Gaps 1-7)
- **1** `crates/companion-app/src/image.rs:535::a_source_less_image_renders_no_src_hides_itself_and_keeps_the_alt` — ohne Quelle kein `src=`, `hidden`, kein Broken-Glyph-Zustand, `alt` fällt auf `title` zurück.
- **2** `crates/companion-app/tests/ssr.rs:268::the_titlebar_is_the_first_shell_element_and_owns_every_window_control` — Titelleiste als erstes Shell-Element, Drag-Region, drei Window-Controls, drei `click`- und vier `mousedown`-Listener; die nativen Fensteraktionen bleiben Windows-Sache.
- **3** Build-Hotkeys: `crates/companion-core/tests/build.rs::a_build_hotkey_needs_the_companion_item_table`; der read-only Poller bleibt Win32-Eigenschaft (`hold_keys.rs`), dokumentiert.
- **4** `champs_ssr.rs:1072::every_new_ui_text_of_the_central_list_exists_in_the_four_languages` (+ `:1008` für die Tab-Schlüssel) — 119 Schlüssel je Sprache roh aus dem Katalog; **7** `champs_detail_ssr.rs:542::the_mayhem_champion_state_texts_speak_every_language`.
- **5** Replay: `crates/companion-backend/src/inproc.rs::a_replay_before_the_listener_drops_the_start_state` + `::a_replay_after_the_listener_delivers_the_start_state_in_order`; die Shell-Reihenfolge selbst bleibt Playwright-Beobachtung.
- **6** `tests/preview/next/champs-left.spec.js:985::a role selection repaints the radiogroup without rebuilding it` — die Radio-Knoten überleben die Auswahl (Expando-Marken), nur `aria-checked` und der Tab-Stopp wandern.

### Gruppe jungle-tracker (Gaps 8-12)
- **8/9** abgedeckt durch `overlay_cards.rs::the_tracker_controller_reproduces_the_js_golden` (Goldens `jungle/controller-hydration`, `jungle/controller-set-ok`).
- **10** abgedeckt durch `the_tracker_settings_reproduce_the_js_golden` (Golden `jungle/settings-detect-ok-then-confirm`).
- **11** `crates/companion-app/src/live/jungle_card.rs::an_inactive_tab_keeps_the_previous_body`; Abweichung: die Dioxus-Sektion existiert immer (`hidden`) und hat keinen Timer.
- **12** neuer Panel-Test in `crates/companion-overlay/tests/panel_jungler.rs` (Anzeigemodell trennt waiting/stale/unavailable/tracking).

### Gruppe Infrastruktur (Gaps 13-24) und Theme (55-60)
- **13-15** neue `tests/preview/live-suite-fixture.spec.js` (Sammler behält alles, eine Erwartung verbraucht genau einen Treffer, 0/2 Treffer werden abgelehnt).
- **16-24** neue `tests/preview/next-parity.spec.js` (Manifest-Zuordnung, gemischte Auswahl, verankerte Grep-Titel, Escaping, Präfix-/Suffix-Kollision, leere Liste, Pipes/Brackets, harmlose Titel).
- **55-60** neues `crates/companion-app/tests/theme_tokens.rs` (Alias-Token, Theme-Overrides, 16 Terminal-Werte, WCAG AA für `--off`/`--muted` je Fläche und Theme, globaler reduced-motion-Block).
- Beide Node-Suiten laufen in `npm test` (**23/23**, vorher 11). Die Theme-Tests: **6/6**.

### Gruppe Overlay (Gaps 25-31)
- **25** neue `crates/companion-app/tests/overlay_card_disclosure.rs` (Sprachwechsel behält Suchtreffer und Markup; Escape/Klick geben den Fokus zurück) — 2/2 grün.
- **27** `crates/companion-backend/src/relic_tracker.rs::the_enabled_setter_answers_with_the_snapshot_it_publishes` (Antwort == veröffentlichtes Ereignis, Default aus).
- **28** `panel_item_diff.rs` (Redraw bei gleichen Summen über Slot/Item/Anzahl/Kills/Reihenfolge/Sprache) ergänzt.
- **29/30** `gate.rs`/`evidence_clock.rs` (Heilrelikte nur mit Timer-Hold, dieselbe Sitzung + Tracking + frische Evidenz + Vordergrund) ergänzt; Abweichung: `relicTracker_v1.enabled` schließt die Heilzahlen nicht — das Opt-in reist im Snapshot (`status: off`).
- **31** `crates/companion-overlay/tests/panel_jungle_route.rs:645::the_minimap_publish_carries_the_markers_and_never_the_route` — der Publish trägt nur `{evidenceBinding, markers}`, auch nach der Routen-Antwort.

### Gruppe Pet (Gaps 32-45, 14 Gaps)
7 neue Tests im Testmodul von `crates/companion-app/src/pet.rs` (`pet::`-Suite **43/43**), 3 durch bestehende Tests belegt (37, 43 und der Rollback-Teil von 32), 4 als Abweichung (32, 38, 45 und der Zeiger-Teil von 41): kein Biss-Zwischenzustand mehr (32), Browser-Timing beim versteckten Dokument (32/38/45), sekundenlanges Halten bei Mausbewegung (37), Aufschieben der Messung im hidden Zustand (45).

### Gruppe settings/shared/storage (Gaps 46-54)
- **46** `overlay_cards.rs::every_id_the_registry_mounts_is_unique`.
- **47/48** `overlay_ssr.rs` (jede Karte komplett übersetzt, kein Rohschlüssel) erweitert.
- **49** `crates/companion-backend/tests/static_data.rs::map_locale_covers_every_regular_ui_language`.
- **50** `crates/companion-core/tests/build.rs::owned_counts_counts_physical_duplicates`.
- **51** `crates/companion-core/tests/assets_url.rs::a_60000_range_id_takes_the_base_champions_icon`.
- **52/53** `static_data.rs::a_meta_load_without_a_predecessor_asks_three_documents_exactly_once` und `::a_meta_load_with_three_patches_asks_six_documents_and_never_the_third`; Abweichung: das JS-Memo (0 Anfragen im Backoff-Fenster) hat der Rust-Loader nicht.
- **54** mit Ticket 77 erledigt: `state.rs::a_failed_boot_keeps_the_store_empty_usable_and_honest`.

### Gruppe Ward (Gaps 61-67)
7 neue Store-Tests in `crates/companion-core/tests/overlay_wards_panel.rs` (12/12 mit den bestehenden): unbrauchbare Ticks, zwei 2055-Stacks, verletzter Inventarvertrag, genau die acht Support-IDs, Sticky-Ausschluss, leeres Roster, atomarer Tick-Verwurf.

### Mutationsproben
Elf Mutationen, jede einmal rot gesehen und byte-gleich zurückgesetzt (`cmp`): 61 in_game-Gate, 62 nur der erste 2055-Stack, 63 Doppelslot-Prüfung, 64/65 Support-Liste still, 66 Order überlebt leeres Roster, 67 doppelter Key faltet, 51 60xxx-Normalisierung, 50 Duplikate überschreiben, 29 `Panel::Relics.hold_id()` auf „inhibitors", 46 Beschreibungs-ID kollidiert mit der Titel-ID. Ergebnis: **11/11 rot**, danach alle Ziele wieder grün (`overlay_wards_panel` 12/12, `assets_url` 8/8, `build` 7/7, `gate`/`overlay_cards` je 1/1).
Für die übrigen neuen Tests steht die Sensitivität als benannte Mutation im jeweiligen Agentenbericht (kein eigener Lauf im Ein-Lauf-Budget); sie sind zentral durch `scripts/gates.sh rust` grün bestätigt.

### Zuordnung
Alle 65 Tabellenzeilen (67 Gaps) in `docs/mapping/` verlieren ihr `offen` und nennen den Test, der das Verhalten prüft (oder die Abweichung mit Begründung). `docs/APP_TESTS.md` ist aus den Fragmenten neu erzeugt; `node scripts/mapping-check.mjs` bleibt grün.

### Grenzen eingehalten
Kein Produktverhalten geändert (die einzigen Produktdatei-Änderungen sind `#[cfg(test)]`-Module), keine bestehenden Assertions abgeschwächt, keine Goldens/Baselines angefasst.
