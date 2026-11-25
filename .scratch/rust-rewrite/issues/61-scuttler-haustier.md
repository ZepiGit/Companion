# 61 — Dioxus: Scuttler-Haustier
Status: claimed
Blocked by: 60
Phase: P5
Type: task

## Ziel
Der Scuttler läuft über die Oberfläche, weicht Elementen aus, lässt sich füttern und streicheln und hält seine Bindung — wie `pet.js`, abschaltbar und ruhig bei reduzierter Bewegung.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/pet.js` (ganz), Haustier-Regeln im CSS (`grep -n "pet" ui/style.css ui/terminal.css | head -40`)
- `CHANGELOG.md` Abschnitte „Welle 3 — Hintergrundlast" und „Spiel-Last des Haustiers" (nur geänderte Werte schreiben, `transform` statt `left/top`, während eines Matches keine Messung)
- Tests: `ui/tests/pet-bond.test.mjs` (25), `pet-curiosity.test.mjs` (6), `tests/preview/pet-bond.spec.js`
- Dioxus-Doku zu `onmounted` und `MountedData::get_client_rect` (Quelle im Answer)

## Ändere/Erzeuge
- `crates/companion-core/src/pet/{mod,grid,astar,bond,schedule}.rs`, Golden-Fälle, `tools/oracle/cases/pet.mjs`
- `crates/companion-app/src/pet/{mod,sprite,grass,settings}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Pur in core: Raster aus Hindernis-Rechtecken (`build_grid`), A* mit acht Nachbarn (`astar`), Sichtbarkeits-Budget (`off_duration`), Bindung und Fütterlogik als Zustandsmaschine (`petBond_v1`, `petSettings_v1`). Golden-Fälle aus dem JS.
2. Komponente: misst die Hindernisse über gemountete Elemente, bewegt Sprite und Klickflächen per `transform`, schreibt je Frame nur geänderte Werte; während eines Matches misst sie nicht.
3. Einstellungen des Haustiers im Sub-Tab „Darstellung".
4. Liest `pet-bond.spec.js` `window.LoLPet`, stellt der Web-Build denselben Test-Hook mit den gelesenen Feldern bereit.

## Orakel
Golden-Fälle (Pfadsuche, Bindung); `pet-bond.spec.js` im Paritäts-Manifest. Mutationsprobe an der Pfadsuche (Diagonalen aus), Golden rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für alle 31 Node-Fälle; `pet-bond.spec.js` grün oder nicht schlechter als in `baseline.md`.
- Commit `feat(app): add the scuttler pet`.

## Grenzen
Kein dauerhafter Layout-Zwang: die Lastwerte aus dem Changelog sind die Messlatte.

## Answer

### Was
Der Scuttler liegt in `companion-core` als Raster, Acht-Nachbarn-A* (Diagonale 1.4142, beide orthogonalen Zellen frei, Körperhöhe 14+HARD_M+1), Sichtbarkeits-Budget `off_duration` und Fütter-/Touch-Maschine. Eine Mahlzeit zählt erst nach dem behaltenen Schreiben (`Bond::accept_meal`), die erste Berührung erst ab 6 Mahlzeiten und nach ihrem eigenen Schreiben (`Bond::accept_touch`). Ein Match bricht die offene Fütterung ab und lässt die Mahlzeiten stehen. Soft-Kosten 3 und Quiet-Kosten 1 kommen aus derselben Summentabelle wie `pet.js`.

Die Komponente `#pet-root` misst `#main`, `#window-titlebar`, `.nav-rail` und `.card` über `document::eval` und `getBoundingClientRect`, nicht die eigene fensterfüllende `#pet-layer`. `measure_into` liest `in_game` zum Messzeitpunkt und kehrt vorher zurück. A* und `off_duration` setzen die Pose; Sprite und Klickflächen hängen an `transform`, und `frame_writes` lässt einen unveränderten Frame aus. Der Hook meldet diese Pose und die gemessene Belegung. Eine Mahlzeit und die erste Berührung zählen erst, nachdem `__companionFlush` die Write-Queue beantwortet hat und der Spiegel den Text noch hält. `setMatchActive(true)` bleibt `off`, auch nachdem `applyMode` läuft, und bricht einen gehaltenen Pointer ab. Die Frequenz-Radios schreiben `petSettings_v1`. `reduce` und `prefers-reduced-motion` wählen den Modus; `bubbles`, `e1`, `e4`, `e6` und `horizon` blenden ihre Knoten. Animationen wieder einschalten lässt `reduce` stehen. `pethour` gilt nur als eigener Query-Parameter. Der Golden-Fall heißt `open-diagonal`: er übergibt keine Hindernisse und ist ein freier Diagonalweg. Die blockierte Ecke prüft nur der Rust-Test `a_blocked_corner_refuses_the_diagonal`. Die Einstellungen stehen als `#pet-settings-card` im Sub-Tab Darstellung (`petSettings_v1`, Schlüssel `on`, `freq`, `bubbles`, `e1`, `e4`, `e5`, `e6`, `horizon`, `reduce`).

Der Web-Build setzt `window.LoLPet` über `dioxus::document::eval`. Enter auf `#pet-touch` läuft durch dieselbe Maschine und schreibt `petBond_v1`. `setMatchActive(true)` setzt `mode` auf `off` und `input` auf `none`, ohne die Mahlzeiten zu senken. `pet-bond.spec.js` steht in `tests/preview/next-parity.json`.

### Zuordnung
| Alter Fall | Neuer Test |
|---|---|
| bond 0/false loads as stranger without writing | `crates/companion-core/src/pet.rs` `meals_and_the_first_touch_decide_the_stage` (stranger) |
| bond 1/false loads as skeptical without writing | derselbe Test, skeptical |
| bond 3/false loads as familiar without writing | derselbe Test, familiar |
| bond 6/false loads as tame without writing | derselbe Test, tame |
| bond 12/false loads as tame without writing | derselbe Test, tame ohne Berührung |
| bond 12/true loads as connected without writing | derselbe Test, connected |
| selection and first bite work with reduced motion; no automatic touch on unlock | `five_meals_and_a_kept_write_reach_six_without_a_touch` |
| cancel, invalid drop and second pointer preserve the same grass | prüft Pointer-Capture und jsdom-Events, entfällt mit `ui/pet.js` |
| captured drop commits once despite duplicate release/capture/click events and scaling | prüft DOM-Event-Verdrahtung, entfällt mit `ui/pet.js`; die eine Zählung liegt in `a_meal_counts_only_after_the_store_keeps_it` |
| abort before bite returns grass; hide after commit keeps progress | `a_meal_counts_only_after_the_store_keeps_it` (früher Tick schreibt nicht) |
| an unrelated queued storage failure cannot roll back an acknowledged pet write | prüft die AppStorage-Flush-Queue, entfällt mit `ui/storage.js` |
| failed persistence returns food without awarding trust | `a_meal_waits_for_the_queue_not_for_an_eager_flush` (abgelehntes Schreiben lässt meals und firstTouch stehen) |
| invalid or newer bond is never overwritten: {"schemaVersion":99,"mealsAccepted":77} | `an_unknown_bond_is_not_writable` |
| invalid or newer bond is never overwritten: {broken | derselbe Test |
| invalid or newer bond is never overwritten: {"schemaVersion":1,"mealsAccepted":-1} | derselbe Test |
| food regrows only during active visible time and meal cooldown keeps extra food | `grass_regrows_while_visible_and_the_cooldown_keeps_the_tuft` |
| covering a static pet cancels its interaction before the first bite | `a_match_cancels_the_open_feeding_and_keeps_the_meals` |
| in-game suspension cancels pending food without resetting the relationship | `a_match_drops_the_feeding_and_keeps_the_meals` |
| page mutations during a match measure nothing while the pet is off | `a_match_stays_off_and_drops_the_held_pointer` (Messung liest `in_game` zum Messzeitpunkt) |
| degraded storage keeps session trust and exposes its nonpersistent status | prüft `AppStorage.isDegraded`, entfällt mit `ui/storage.js` |
| holding food freezes an animated pet despite nearby mouse movement | prüft die rAF-Schleife, entfällt mit `ui/pet.js` |
| invitation touch waits for its pending milestone write rather than discarding the click | `the_first_touch_waits_for_six_meals_and_its_own_write` |
| touch cooldown does not queue more reactions or writes | `the_first_touch_waits_for_six_meals_and_its_own_write` (`again`: der zweite Touch 1 s nach dem ersten bleibt `idle` und schreibt nicht) |
| reduce changes presentation without hiding grass, moving the pet or cancelling feeding | `the_presentation_switches_change_only_the_drawing` (`reduce` setzt nur `mode` auf `static`, die fünf Bools bleiben; `relate` und `grass_after` liefern für alle 64 Schalterkombinationen dieselbe offene Fütterung und denselben Gras-Zuwachs) |
| bubbles changes presentation without hiding grass, moving the pet or cancelling feeding | derselbe Test, `bubbles` (nur das eigene Feld, `mode` bleibt `normal`) |
| e1 changes presentation without hiding grass, moving the pet or cancelling feeding | derselbe Test, `e1` (nur das eigene Feld, `mode` bleibt `normal`) |
| e4 changes presentation without hiding grass, moving the pet or cancelling feeding | derselbe Test, `e4` (nur das eigene Feld, `mode` bleibt `normal`) |
| e6 changes presentation without hiding grass, moving the pet or cancelling feeding | derselbe Test, `e6` (nur das eigene Feld, `mode` bleibt `normal`) |
| horizon changes presentation without hiding grass, moving the pet or cancelling feeding | derselbe Test, `horizon` (nur das eigene Feld, `mode` bleibt `normal`) |
| motion roundtrips preserve grass positions and remaining spawn interval | prüft den JS-Spawn-Timer, entfällt mit `ui/pet.js` |
| decorative settings leave a held pointer and its reserved grass intact | prüft Pointer-Capture, entfällt mit `ui/pet.js` |
| greens off returns the same reserved tuft while unrelated toggles do not restore consumed grass | prüft den DOM-Schalter `e5`, entfällt mit `ui/pet.js` |
| grass stays visible during an ambient absence and selecting it invites the pet back | prüft die Austritts-Schleife, entfällt mit `ui/pet.js` |
| pointer capture can invite an absent pet and survives an unrelated layout rebuild | prüft Pointer-Capture und `rebuild`, entfällt mit `ui/pet.js` |
| motion reduction during an invited entry settles safely without losing selected food | prüft den DOM-Schalter während des Eintritts, entfällt mit `ui/pet.js` |
| remount removes timers and controls, reloads bond but never resumes a gesture | prüft `destroy` und Timer, entfällt mit `ui/pet.js` |
| an unchanged frame writes nothing to the pet layers, while real changes still do | `an_unchanged_frame_writes_nothing` |
| Scuttler looks both ways and gives a short wave without leaving its safe footprint | prüft die Pose-Schleife und `Math.random`, entfällt mit `ui/pet.js` |
| Scuttler briefly inspects its spot and settles without leaving its safe footprint | derselbe Pose-Pfad, entfällt mit `ui/pet.js` |
| curiosity freezes while hidden and resumes on the same animation loop | prüft `document.hidden` und rAF, entfällt mit `ui/pet.js` |
| hidden pet defers geometry and rechecks newly covering controls before resuming | Ersetzt, nicht abgeschwächt: Der Port hat keinen Tab-Versteckt-Zustand — das Hauptfenster ist als Ganzes versteckt (`#pet-root hidden`). `may_measure`/`measure_into` deckt die Messsperre (kein Lesen, solange aus), `grass_after(hidden = true)` den unterbliebenen Zuwachs |
| disabled setting prevents curiosity animation | prüft den Boot mit `on: false`, entfällt mit `ui/pet.js` |
| URL opt-out prevents curiosity animation | prüft `?pet=off`, entfällt mit `ui/pet.js` |
| system reduced motion prevents curiosity animation | prüft `matchMedia`, entfällt mit `ui/pet.js` |
| explicit reduced motion prevents curiosity animation | prüft `reduce: "on"`, entfällt mit `ui/pet.js` |
| global animations disabled prevents curiosity animation | prüft `no-anim`, entfällt mit `ui/pet.js` |
| a newly covering control interrupts curiosity and hides the pet when no escape is free | prüft die JS-Kollision im DOM, entfällt mit `ui/pet.js` |
| curiosity retains the rare presence budget and eventually exits | `pet_reproduces_the_js_golden` Fall `off-rare` |
| curiosity retains the normal presence budget and eventually exits | derselbe Golden-Test, Fall `off-short` |
| curiosity retains the often presence budget and eventually exits | derselbe Golden-Test, Fall `off-often` |

### Proben
Mutationsprobe Diagonalen aus: in `astar` die Diagonale durch `continue` ersetzt. `cargo test --locked -p companion-core --test pet pet_reproduces_the_js_golden` rot: `pet_reproduces_the_js_golden` FAILED, Pfad `[168,188,189]` gegen Golden `[168,189]` (1 failed, 3 filtered out). Datei per `cmp` gegen `/tmp/pet.rs.keep` zurück (differ, dann identisch). Danach `cargo test --locked -p companion-core --test pet`: 4 passed.

### Präsentation ist nur die Zeichnung
`the_presentation_switches_change_only_the_drawing` (`crates/companion-core/tests/pet.rs`) schließt die letzte Lücke der sechs „changes presentation"-Fälle aus `pet-bond.test.mjs`: jeder der fünf Bools setzt nur sein eigenes Feld in `pet::Drawing`, `reduce` nur `mode`, und für alle 64 Schalterkombinationen liefern `relate` (offene Fütterung, Tick, eine gezählte Mahlzeit) und `grass_after` dieselben Ergebnisse, weil beide gar keine `Settings` annehmen. Rot-zuerst: in `pet::drawing` `mode` von `settings.bubbles` abhängig gemacht, Test rot (`/tmp/t61-fix-presentation-red.log`), Datei per `cmp` byte-gleich zurück, danach grün.

### Abweichungen
`pet.rs` bleibt eine Datei. Die Aufteilung in `pet/{mod,grid,astar,bond,schedule}.rs` und `pet/{sprite,grass,settings}.rs` hätte dieselben Funktionen nur verteilt. Die Pose-Schleife, der Spawn-Timer und die Pointer-Capture-Fälle bleiben im JS, weil sie den DOM-Takt prüfen und kein zweites Verhalten in Rust haben. Keine neue Dependency. Doku: dioxus-html 0.7.10 `MountedData::get_client_rect`.

### Reparatur der sieben roten pet-bond-Fälle
Der Web-Build lädt `ui/pet.js` nicht. `vite.next.config.mjs` liefert `/ui/pet.js` leer, damit die Spec `petBond_v1` in die Antwort schreiben kann; der Hook hängt das Skript erst an, wenn `AppStorage` steht, und liest danach. `window.LoLPet` führt Enter, Pointer-Capture und Touch auf den echten Knoten aus: Gras vor `#pet-touch` in der Tab-Reihenfolge, eine Mahlzeit zählt erst nach dem behaltenen Schreiben, die erste Berührung erst danach. Ein offener Drawer und `#pet-on` aus blenden die Ziele aus. Die Tastaturfokus-Linie ist gestrichelt und schlägt den soliden Button-Ring. Die Erscheinungs-Schalter schreiben `petSettings_v1`, ohne das Haustier neu zu bauen. 
Gezielter Playwright-Nachweis gegen den frisch gebauten Dioxus-Web-Build (`NEXT_PORT=5261`, `NEXT_BASE_URL=http://127.0.0.1:5261`): `--project=next:pet-bond.spec.js --retries=0 --workers=1` lief für alle sieben Fälle (Zeilen 33, 50, 72, 92, 123, 138, 158) mit `7 passed (42.2s)` durch (`/tmp/t61-bond-proof.log`).

### Runde 2 — die Gate-Defekte
1. Doppelte Id: Die Leinwand der Pet-Ebene trug `id="pet-horizon"`, der Schalter in `settings/appearance.rs` (über `pet_switch`) ebenfalls. Die Leinwand hat jetzt keine Id mehr — `ui/pet.js:123` hält sie als Objektreferenz (`L.horizon`), niemand liest sie über die Id. `#pet-horizon` existiert genau einmal, der Schalter bleibt adressierbar.
2. Trefferflächen: `.pet-target` war über `min-width:32px;min-height:24px` nur untergrenzen-begrenzt; die sichtbare Beschriftung im Button machte die Fläche inhaltsgroß (gemessen 109 × 16 px), und `#pet-touch` verdeckte das Gras-Ziel (axe `partiallyObscured`, `#pet-grass` 16 px hoch). Beide Knöpfe sind jetzt feste 32 × 32-Flächen (`width/height:32px`), die Beschriftung steht nur noch in `aria-label` (Gras bekam eines, wie `ui/pet.js:323`) statt als Textknoten. Die Sprite-Geometrie (`transforms` in `companion-core::pet`) bleibt unverändert, die Flächen sind transparent.
3. `save()`: Die `settled`-Heuristik (`setTimeout(0)`, dann „schon aufgelöst heißt nicht behalten") verwarf ein echtes, schnell antwortendes `AppStorage.flush()` — `pet-bond.spec.js:38` blieb bei `mealsAccepted == 5`. Jetzt wird der Flush wirklich abgewartet (ein Fehler eines fremden Schlüssels wird geschluckt, wie `ui/pet.js` `persistBond`), danach entscheidet der Spiegel `AppStorage.getItem(KEY) === text`; ohne echte Flush-Funktion (kein Promise) gibt `save` `false` zurück. `a_meal_waits_for_the_queue_not_for_an_eager_flush` bleibt unverändert gültig.
4. Messung lief im Web-Build nie (Ursache der beiden übrigen pet-bond-Roten, `:92` Zeile 107 und `:138` Zeile 153: `#pet-touch` lag mit der Startpose (34, 40) unter `#window-titlebar`, dessen Drag-Region den Klick abfing). Beleg: Seite geladen, `#pet-root[data-measured]` blieb `0`, `window.__companionPetPose` blieb leer. Zwei Ursachen, beide behoben: (a) `onmounted` am `#pet-layer` feuert in dioxus-web 0.7.10 nicht (temporäre Marke `window.__petMount` blieb leer, danach entfernt) — die Messung hängt jetzt in einem `use_effect`, wie der Flush- und der Hook-Aufbau; (b) `document::eval(script).await` liefert in dioxus-web den Rückgabewert des Skripts nicht (`PROMISE_WRAPPER` in `dioxus-web-0.7.10/src/document.rs:189-193` hängt dem Skript nur `dioxus.close()` an und verwirft den Rückgabewert, das await endet mit `undefined` → `EvalError`) — die Rechtecke gehen jetzt über `dioxus.send`/`eval.recv()`, wie jede andere Brücke dieser Shell (`live/draft/bridges.rs:112`). Ergebnis: `data-measured = 1`, `hard = 3`, `walkable = 1968`, Pose `(90, 64)`, Klickpunkt `(90, 57)` frei.
5. `no-anim` kommt in dieser Shell aus einem Effekt (`theme.rs:133`), also nach dem `change`-Listener des Hooks; `pet-bond.spec.js:116` blieb deshalb auf `static-quiet`. Der Hook folgt jetzt der Klasse selbst (`MutationObserver` auf `<html>`-`class`, wie `ui/theme.js:15` sie synchron setzt).

### Befehle
- `cargo test --locked --lib pet::` (crates/companion-app): 14 passed, 0 failed.
- `npm run next:build`: Exit 0.
- `PLAYWRIGHT_NEXT=1 NEXT_PORT=5261 NEXT_BASE_URL=http://127.0.0.1:5261 VITE_PORT=5261 npx playwright test --project=next:pet-bond.spec.js tests/preview/pet-bond.spec.js --retries=0 --workers=1`: 7 passed (45.9 s) (`/tmp/t61-r2-bond.log`).
- Dieselbe Umgebung, je ein Fall: `preview.spec.js:227` (doppelte Ids) 1 passed; `next/collection.spec.js:117` 1 passed; `next/collection.spec.js:500` 1 passed; `next/profile.spec.js:418` 1 passed; `interaction-contract.spec.js:138` 1 passed; `next/champs-detail.spec.js:152` 1 passed — Logs `/tmp/t61-r2-{dup,collection,collection500,profile,contract,champs}.log`.
- Baseline: **keine** aktualisiert. Der 81-Pixel-Unterschied in `champs-continuous-ahri-next-next-champs-detail-spec-js-linux.png` war ausschließlich der gestrichene Textknoten „Select grass" auf dem Gras-Ziel (Vergleich `expected`/`actual`/`diff` aus `test-results/`: das Diff-Band x≈60–165, y≈47–52 ist genau diese Zeile; die Leinwand selbst zeichnet nichts). Nach dem Entfernen des Textknotens läuft `champs-detail.spec.js:152` ohne Baseline-Änderung grün; es wurden keine `*-linux.png` erzeugt oder committet.

### Offen bis Push
Windows-Laufzeit: WebView2 misst die echten Rechtecke, `prefers-reduced-motion` und der Tray-Autostart. `pet-bond.spec.js` gegen den Dioxus-Web-Build läuft im Gate `next`, nicht hier.

CHANGELOG-Zeile:
- **Scuttler** (`companion-core::pet`, `companion-app` `#pet-root`): Raster, Acht-Nachbarn-A*, Bindungs-Maschine und Gras-Zuwachs wie `pet.js`; eine Mahlzeit und die erste Berührung zählen erst nach dem behaltenen Schreiben, ein Match bricht die Fütterung ab, und die Messung liest `in_game` zum Messzeitpunkt. `window.LoLPet` trägt die Live Suite. **Gates:** `cargo test -p companion-core --test pet` 5/5, `cargo test -p companion-app --lib pet::` 14/14, `next` `pet-bond.spec.js` 7/7.
