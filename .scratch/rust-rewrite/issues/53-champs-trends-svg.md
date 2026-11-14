# 53 — Dioxus: Champion-Trends als SVG
Status: resolved
Blocked by: 52
Phase: P5
Type: task

## Ziel
Die Trends-Ansicht zeigt Win-, Pick- und Bannrate über die Patches als SVG-Diagramm samt Rang- und Delta-Karten; Chart.js wird für die neue UI nicht mehr gebraucht.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/trends.js` (ganz), `ui/index.html` (`#champion-trends-panel`)
- Tests: `ui/tests/trends.test.mjs` (11), Trends-Fälle in `tests/preview/champ-detail.spec.js`

## Ändere/Erzeuge
- `crates/companion-core/src/trends.rs` (erweitern: Reihen, Achsen, Skalen, Pfadpunkte, Delta-Karten — pur), Golden-Fälle
- `crates/companion-ipc/src/payloads.rs` (Trends)
- `crates/companion-app/src/champs/trends/{mod,chart,cards}.rs`, SSR-Tests, `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Model in core: aus dem `fetch_champion_trends`-Ergebnis die Datenreihen, Achsenbeschriftungen und die Punkte je Linie in Diagrammkoordinaten; Kontext-Vergleich über `same_context`, damit überholte Antworten nicht rendern.
2. `chart`: ein `<svg>` mit Achsen, Gitter, drei Linien, Punkten mit `<title>` für Werte; Farben über Tokens; `role="img"` mit Beschriftung. Der Container behält id und Klassen der alten Ansicht, damit die Specs ihn finden.
3. Rang- und Delta-Karten nach `trends.js`.
4. Prüfen die Specs auf ein `<canvas>` oder auf `Chart`, passe den betreffenden Spec-Fall an das SVG an und begründe die Änderung im Answer (ein Satz, alter und neuer Selektor).

## Orakel
Golden-Fälle für Skalen und Punkte; Trends-Fälle der Spec im Paritäts-Manifest. Mutationsprobe an der Y-Skala.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für alle 11 Node-Fälle.
- Commit `feat(app): render champion trends as svg`.

## Grenzen
`ui/chart.umd.js` bleibt für die alte UI liegen und entfällt am Cutover.

## Answer

**Ergebnis:** Der Trends-Tab der Champion-Seite steht in der Dioxus-App: Kopf mit Champion-Icon, Titel, Kontextzeile und Herkunfts-Tag, drei Zusammenfassungs-Karten mit Rang-Pfeil (`▲ n` / `▼ n` / `—`), je Kennzahl (Winrate, Pickrate, Bannrate) ein Diagramm-Karte mit Rang, Population und aktueller Rate, dazu die Winrate nach Spieldauer mit der 50-%-Linie. Die Diagramme sind `<svg class="trend-chart" role="img">` im alten Container `.trend-canvas-wrap` (ein `<canvas>` und Chart.js kommen in der neuen UI nicht mehr vor): Gitter, Achsenbeschriftung, Kurve mit Fläche, Punkte mit `<title>` (Beschriftung, Wert, Rang, Champion-Schnitt), Rang-Label über dem Punkt, Lücken bleiben Lücken. Zustände (Laden, leer, nicht gerankte Lane, nicht verfügbar, Fehler mit Retry und geschlossener Diagnose) tragen die Klassen und Rollen von `ui/trends.js`. Jede Ladung trägt eine Nummer und den Kontext, den sie gefragt hat; eine Antwort eines ersetzten Champions, einer Lane, eines Rangs, einer Region, einer geschlossenen Ansicht oder eines Fehlers danach rendert nie, `Ok` wie `Err`.

**Umfang**
- `companion_core::trends` (erweitert; Modulwurzel mit Kontext-Pipeline, `default_context_at`, `position_for` = `trendsPositionFor`): `route` (`routeFor`, `restoreRoute`-Parser, `encodeURIComponent`, `URLSearchParams`), `view` (`renderTrends`/`makeTrendChart`: Kopf, Karten, Reihen, Labels, Rang-Töne, Beschreibungsliste, Marker, Tooltips; Texte über einen Übersetzer, damit ein Sprachwechsel dieselbe Antwort neu malt), `chart` (`ChartSpec` = was `makeTrendChart` an die Bibliothek gibt; `Geometry` = SVG-Koordinaten: Y-Skala, Gitter, Achsen, Kurve nach `splineCurve` mit Tension 0,28, Punkte), `page` (`TrendsPage`: Zustandsautomat von `setContext`/`openTrends`/`load`/`showBuild`/`restoreRoute`, `Request { seq, context, args }`, `settled`).
- `companion-ipc::payloads::trends`: `ChampionTrendsPayload`, `TrendSummary`, `RankDelta`, `TrendMetrics`, `TrendPoint`, `LengthPoint`; jedes benannte Feld ist ein `Field<T>` (fehlt / `null` / Wert), der Rest in `extra`, damit ein geschriebenes `null` (Rang im Arena-Verlauf, Population, `average`) den Roundtrip übersteht.
- `companion-app::champs::trends::{mod, chart, cards}`: `TrendsHandle` (Backend-Kette, Route, Deep Link, Abgleich mit der Champion-Seite), `TrendsContent` (Inhalt in `Remount` über die Generation der Seite: jede neue Seite baut das Icon neu auf), `TrendChart` (SVG), `cards` (Kopf, Karten, Zustandsbox). `champs/detail/mod.rs` hängt es ein (`show_tab`: Trends öffnet und lädt, Build/Runen/Matchups schließen und scrollen; `select` mit Build-Ansicht schließt wie `showBuild`), `champs/mod.rs` (`ChampsState::trends`), `data/champion.rs` (`select_keeping_view` für den Deep Link), `dom_tests.rs` (`update_in_app`).
- `ui/tokens.css`: `--trend-win|pick|ban|length` (die Werte der alten Canvas-Farben), `ui/style.css`: Regeln der SVG-Teile; `.trend-canvas-wrap:has(> svg)` hebt die feste Höhe auf (die Canvas braucht sie).
- Orakel `tools/oracle/cases/trends_view.mjs` (neu, 64 Golden-Fälle `trends_view.json`) über `_trends_env.mjs` (der Harness von `ui/tests/trends.test.mjs`, jetzt von `trends.mjs` und `trends_view.mjs` geteilt; `trends.json` blieb byte-gleich): das echte `ui/trends.js` läuft mit dem echten `shared.js`; je Schritt wird `#champion-trends-content` als Baum gelesen (Tag, Klasse, Attribute, Text), und je Diagramm wird die aufgezeichnete Chart-Config **ausgewertet** statt abgeschrieben: Tick-Callback, Tooltip-Callbacks, beide Canvas-Plugins (Rang-Marker, 50-%-Linie) laufen gegen einen aufzeichnenden Kontext. Dazu Route, Aufrufe von `fetch_champion_trends`, Hand-offs des Deep Links (`switchTab`, `setRecPos`, `selectChampion`).

**Zuordnung der 11 Node-Fälle** (`ui/tests/trends.test.mjs`)

| # | Node-Fall | Neue Abdeckung |
|---|---|---|
| 1 | AUTO waits for a resolved role and equal context does not refetch | Core: bestehender Golden `trends` (Kontext-Pipeline) und `trends_view` `auto-waits-for-a-role`, `loading-state`, `rift-adc-data`, `equal-context-keeps-the-answer-valid`, `late-ok-after-a-rank-change`; App: `remount_tests::the_context_follows_the_champion_page`, `an_open_panel_loads_again_when_the_rank_changes`; Browser: „a lane that is not resolved waits; an equal context does not ask again; a new rank asks once“, „an alternate mode asks for its own series“ |
| 2 | an unsupported context invalidates an older in-flight response | Golden `late-answer-after-an-unsupported-context`, `context-cleared-while-loading`; App `chain_tests::a_late_answer_of_an_older_load_is_dropped_ok_and_err`; Browser „a lane the page cannot resolve any more empties an older in-flight load“ |
| 3 | provider errors expose an accessible retry without hiding Build navigation | Golden `retry-after-a-failed-load`, `failed-load-shows-its-text-as-given`, `error-status-keeps-retry`; SSR `a_state_box_keeps_its_roles_and_its_retry` (Rolle, `aria-live`, geschlossene Diagnose, Text maskiert); Browser „a failed load names the failure, keeps the raw text closed and retries“ (Build bleibt erreichbar) |
| 4 | hash deep link restores Champions, champion, role, tier and Trends | Core `route::tests` (Parser, `URLSearchParams`, `encodeURIComponent`) und Golden `deep-link-*` (7: Start, ohne Query, unbekannter Champion, unbekannte Rolle, Großschreibung, Hashchange, fremder Hash); App `a_trends_link_opens_the_view_after_the_champion_it_names`, `a_link_waits_for_the_names_and_other_hashes_are_left_alone`; Browser „a trends link opens …“, „a hash that is no trends link …“ |
| 5 | Runes and Counters navigation stays keyboard-native and marks the real destination | Tab-Zustand (`aria-current`, `aria-controls`) gehört der Seite aus Ticket 52 (SSR `champs_detail_ssr`, Spec „the champion page is one continuous page …“); neu die Kopplung: Golden `tab-click-runes-leaves-trends`, `tab-click-matchups-leaves-trends` (Panel zu, Route zurück), Browser „the route follows the Trends tab and the build view“ |
| 6 | daily Arena series preserves null gaps and never invents ranks | Golden `daily-arena-null-gaps`; SSR `a_gap_draws_no_point_and_no_rank_is_invented`; Browser „a daily Arena series keeps its gaps and invents no rank“ |
| 7 | low pick-rate series uses readable data-scaled axis without negative rates | Golden `low-pickrate-axis`, `axis-near-the-bounds`, `all-null-rates-axis`; Core `chart::tests::the_grid_steps_in_one_two_or_five`; SSR `the_y_axis_shows_the_recorded_bounds`; Browser „a low pick rate is drawn on an axis that resolves it, without a negative rate“ |
| 8 | mode unavailability is not a network error and leaves build navigation usable | Golden `mayhem-unavailable`, `not-applicable-section-status`, `error-status-keeps-retry`, `no-series-at-all`; Browser „an unavailable mode is not a failure and an error status keeps its retry without a disclosure“ |
| 9 | wrong champion response cannot become visible trend data | Golden `wrong-champion-answer`, `right-champion-answer`, `champion-id-as-text-is-wrong`; Browser „an answer for another champion or another mode never becomes visible trend data“ |
| 10 | region change invalidates older results and foreign-mode data is rejected | Golden `late-ok-after-a-region-change`, `late-err-after-a-region-change`, `foreign-mode-answer`, `answer-without-mode-in-an-alternate-mode`, `foreign-position-answer`; App `chain_tests::a_late_answer_after_a_champion_change_is_dropped_ok_and_err`; Browser „a late answer after a region change never renders (ok / err)“ |
| 11 | Build/Runes/Matchups are scroll shortcuts of the continuous page (no view gate) | Die Seite aus Ticket 52 (Spec „the champion page is one continuous page …“, jetzt auch mit der Karte „nicht verfügbar“ im Trends-Panel); neu: Golden `reopening-after-build-asks-again`, `route-follows-open-and-back-to-build`, Browser „an answer that comes after the build view is back never renders (ok / err)“ |

Dazu Browser-Fälle ohne Node-Gegenstück: Antwort der Lane/des Rangs/der Region/des Champions (`ok`/`err`) nach dem Wechsel (je 2), Sprachwechsel, axe, Überlauf bei 1080x720 und 1568x1029, die Zeichnung (zwei Screenshots, Linux-Baseline des Projekts `next`, bewusst erzeugt) — `tests/preview/next/trends.spec.js`, 25 Fälle, im Manifest als „all“.

**Spec-Selektoren:** Keine Spec liest ein `<canvas>` oder `Chart`; es musste kein Spec-Fall angepasst werden. Der Trends-Fall von `champ-detail.spec.js` („Champs-Detailseite ist eine durchgehende Seite mit Scroll-Shortcuts“, klickt Trends) bleibt wie in Ticket 52 über den Port `next/champs-detail.spec.js` abgedeckt (ohne den alten Titel zu registrieren: seine Baseline gibt es nur für `win32`, und ohne `prefers-reduced-motion` ist der Screenshot nach dem smoothen Scroll nicht stabil); der Port prüft jetzt auch den Inhalt des Trends-Panels.

**Entscheidungen und Abweichungen**
1. **Sprachwechsel:** `ui/trends.js` malt nach einem Sprachwechsel nicht neu (kein `data-i18n`, kein Eintrag in `onI18nApply`): die alte Seite zeigt den Text der Sprache von damals, bis die nächste Ladung kommt. Die neue Ansicht hält die Antwort und malt die Texte in der aktuellen Sprache (`Lang` aus dem validierten Einstellungswert, Rückfall Englisch); die Zahlen bleiben, nichts wird neu gemountet. Browser „a language change repaints the page and keeps its numbers“, App `a_language_change_repaints_the_texts_and_rebuilds_nothing`.
2. **`<title>` je Punkt:** Dioxus kennt kein SVG-`title` (ein per DOM-API erzeugtes `title` landet im HTML-Namespace und gibt weder Tooltip noch Namen). Der Titel steht deshalb als Markup im `circle` (`dangerous_inner_html`, Text maskiert, Test `a_title_cannot_open_markup`), das der Browser im SVG-Kontext liest; der Browser-Test prüft den Namespace.
3. **Layout:** Chart.js legt zur Zeichenzeit aus; die Geometrie ist hier eigen (fester `viewBox` 560x205 mit Skalierung auf die Breite, Gitter in 1/2/5-Schritten, Beschriftung ausgedünnt ab dem letzten Punkt, erster und letzter Punkt 16 Einheiten vom Rand, damit das Rang-Label die Achsenbeschriftung nicht überdeckt). Golden und Tests pinnen, was die Bibliothek bekam (Labels, Raten mit Lücken, Y-Grenzen, Marker, Tooltips, 50-%-Linie), nicht die Pixel.
4. **Lane bei AUTO:** `syncChampionTrends` (Champion-Wahl, Rang, Region) und `setRecPos` nehmen `trendsPositionFor`; die Stelle bei der geladenen Empfehlung (`rec.position || recPos`) unterscheidet sich nur, wenn der Provider bei ausdrücklicher Lane eine andere liefert. Hier gilt überall `position_for`.
5. **Deep Link:** wie in der alten Seite überschreibt der Abgleich mit der Champion-Seite (`selectChampion`/`setRecPos` rufen `setContext` mit dem gespeicherten Rang) den Rang des Links; die erste Ladung fragt den Rang des Links, die zweite den gespeicherten. Der Link-Rang wird nicht gespeichert (wie dort).
6. **Redundante Prüfungen:** `isActive()` und der Kontextvergleich in `load()` sind durch `requestId += 1` in `showBuild`/`setContext` schon abgedeckt; sie stehen trotzdem im Automaten wie im JS (Mutationsprobe: ohne die Prüfung bleibt der Golden grün, ohne die Sequenznummer nicht).
7. **Dateien außerhalb der Liste:** `champs/mod.rs`, `champs/detail/mod.rs`, `data/champion.rs`, `dom_tests.rs`, `ui/tokens.css`, `ui/style.css`, `tools/oracle/cases/trends.mjs` (Harness ausgelagert), `tests/preview/next/champs-detail.spec.js`. `CHANGELOG.md` und `STATE.md` unberührt (Auftrag).
8. **Backend:** unverändert (`git diff` leer); die Fixtures der IPC-Tests sind Ausgaben des echten Produzenten (`checked_opgg_api_trends` über die Live-Capture von Diana in ARAM, auch durch den Rift-Zweig geschickt, `parse_opgg_trends` mit Rang-Deltas und Population wie `opgg_champion_trends`, die Cache-Variante mit `stale`, `normalize_trends` über die Lolalytics-Live-Capture der Arena, `unavailable_trends` für Mayhem und Fehler), erzeugt mit einem temporären Backend-Test, der danach wieder entfernt wurde.

**Mutationsproben** (je eine Änderung, rot, danach zurückgesetzt und byte-gleich geprüft)
1. Y-Skala: `max + 2` → `max + 3` in den Grenzen → Golden `trends_view` rot; `min - 2` → `min - 1` → `trends_view` und der bestehende Golden `trends` rot; die Umrechnung Wert → Höhe (`plot.bottom - …` → `plot.top + …`) → `a_point_sits_at_the_height_of_its_rate`, `the_y_axis_runs_from_the_bottom_bound_to_the_top_bound` rot; Punkte ohne Einrückung → `a_point_sits_at_the_height_of_its_rate` rot.
2. Sequenznummer: die Prüfung `request.seq != self.seq` entfernt → Golden (`late-*`) und `chain_tests` (zwei) rot.
3. Neuaufbau: `Remount` um den Inhalt entfernt → `a_new_page_gives_the_champion_icon_a_fresh_attempt` rot.
4. Sprache: der Übersetzer des Inhalts fest Englisch → `a_language_change_repaints_…` (App und SSR) rot.
5. `<title>` als `data`-Attribut statt Markup → `every_point_has_a_title_that_names_its_values` rot; Farbe als Hex statt `var(--trend-…)` → `the_colours_come_from_tokens_and_equal_the_old_canvas` rot; Klassen `trend-rank` / `sr-only` umbenannt → `the_markup_has_what_the_recorded_page_has` rot.
6. IPC: `Field::Null` als `false` serialisiert → vier Roundtrip-Tests rot.
7. Route: Region statt Tier in `routeFor` → Golden rot; `position_for` ohne Champion-Vergleich → `auto_takes_the_lane_…` rot; Deep Link über `select` statt `select_keeping_view` → `a_trends_link_opens_…` und `a_link_waits_…` rot.

**Tests:** core `tests/trends_view.rs` (64 Sequenzen gegen das laufende JS), `trends::{chart,route}::tests` und `trends::tests` (14 + 2), ipc `tests/trends.rs` (7, Fixtures aus dem Produzenten), app `champs::trends::{chain_tests (7), remount_tests (6), chart::tests (1)}`, SSR `tests/champs_trends_ssr.rs` (8; vergleicht für jede wiederspielbare Golden-Sequenz Klassen-Zahlen und die Reihenfolge der Daten-Texte mit dem aufgezeichneten Baum), Browser `next/trends.spec.js` (25).

**Gates (alle Exit 0, im Worktree nacheinander, `df -h /home` vor jedem Build):** `scripts/gates.sh rust`, `scripts/gates.sh win`, `NEXT_PORT=5253 NEXT_BASE_URL=http://127.0.0.1:5253 scripts/gates.sh next` (323 Fälle, davon 25 neu in `next/trends.spec.js`; der erste Lauf fiel allein im bekannten lastempfindlichen Fall `next/history.spec.js:461` „wheel and keyboard scrolling at 1080x720“ — Ticket 74, auf dieser Basis noch ohne `test.slow` —, den Wheel-Schritt nach 5 s; isoliert fünfmal grün, der zweite volle Lauf Exit 0), `scripts/gates.sh js` (`npm test`, `oracle:check`: `golden/trends_view.json ok (64 cases)`, `golden/trends.json` unverändert). Die Zeichnungs-Baselines (`tests/preview/next/trends.spec.js-snapshots/trends-win-rate-…`, `trends-game-length-…`) sind bewusst erzeugt und in drei Läufen ohne Update grün.

CHANGELOG-Zeile: - **Champs-Tab, Champion-Trends (Ticket 53):** Der Trends-Tab der Champion-Seite zeigt in der Dioxus-App Win-, Pick- und Bannrate über die Patches und die Winrate nach Spieldauer als SVG-Diagramme (Achsen, Gitter, Kurve, Punkte mit Tooltip, Rang-Labels, Lücken bleiben Lücken) samt Rang- und Delta-Karten; Chart.js wird dafür nicht mehr gebraucht. Die reine Logik liegt in `companion_core::trends` (64 Golden-Sequenzen aus dem laufenden `ui/trends.js`), jede Ladung trägt eine Nummer und ihren Kontext, eine Antwort eines ersetzten Champions, einer Lane, eines Rangs, einer Region oder einer geschlossenen Ansicht rendert nie (`Ok` wie `Err`); der Trends-Link `#/champions/<id>/trends/<lane>` öffnet Champion, Lane und Ansicht. Gates: rust, win, next (323 Fälle), js grün.
