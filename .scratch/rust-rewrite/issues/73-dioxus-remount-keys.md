# 73 — Dioxus: Remount über Keys prüfen
Status: resolved
Blocked by: 59
Phase: P5
Type: bug

## Ziel
Jede Stelle der Dioxus-App, die einen Neuaufbau (frische Bildversuche, frische Asset-Schnappschüsse, zurückgesetzter Komponentenzustand) über einen wechselnden `key` erzwingen will, baut tatsächlich neu auf.

## Herkunft
Fund aus Ticket 59, Runde 3: In Dioxus 0.7 unterscheidet ein `key` nur Knoten innerhalb einer Liste. Ein einzelner Knoten mit `key` und gleicher Vorlage wird wiederverwendet, sein Zustand bleibt. `ProfileContent { key: render_seq }` aus Ticket 57 hat deshalb nie neu gemountet; 59 hat es auf eine Ein-Element-Liste umgestellt (`for render in [seq] { ProfileContent { key } }`). Dieselbe Annahme steckt vermutlich an weiteren Stellen, u. a. `MatchesSection` (Ticket 58, Schlüssel = Listen-Generation), Panels und Karten in Builds (50), Champs (51), Einstellungen (48/49), Detailseite (52).

## Schritte
1. Alle `key:`-Stellen in `crates/companion-app/src` finden, die außerhalb einer Liste stehen oder als einzelner Knoten einen Neuaufbau erzwingen sollen; je Stelle prüfen, ob der Neuaufbau beabsichtigt ist (Kommentar, Test, Ticket-Answer).
2. Wo er beabsichtigt ist: auf das Muster aus Ticket 59 umstellen (oder einen gemeinsamen Helfer, z. B. eine `Remount`-Komponente) und je Stelle einen Test, der den Zustand vor und nach dem Schlüsselwechsel vergleicht (Hook-Zustand, Bildversuch).
3. Prüfen, ob bestehende Tests, die den Neuaufbau zu belegen glauben, ihn wirklich belegen (Mutationsprobe: Schlüssel entfernen → rot).

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Liste aller geprüften Stellen mit Ergebnis im Answer.
- Commit `fix(app): remount keyed views where a rebuild is meant`.

## Answer

#### Befund zur Key-Semantik (Dioxus 0.7.10, per Sonde im Repo belegt)
Ein `key` wirkt nur dort, wo der Knoten in einem Fragment-Vergleich steht: in einer `for`-Schleife, in einem `if`, in einem `match`-Zweig und als Element direkt im `match`-Zweig. Am Wurzelknoten eines Komponentenkörpers und als einfaches Kind eines Elements wird der `key` ignoriert, der Mount bleibt 1:1 erhalten und der Hook-Zustand bleibt stehen.

Korrektur zu Ticket 59, Runde 3: Die Aussage, ein einzelner Knoten mit `key` im `match`-Zweig mounte nie neu, war falsch. Sie entstand aus Fehlern im Test-Harness (falsche Listener-Indizes, `use_effect` lief in `Page` nie). Im `match`-Zweig funktioniert der Einzel-Key. Die Ein-Element-Liste war trotzdem richtig, weil sie an jeder Stelle wirkt, auch am Wurzelknoten und als Kind.

#### Umsetzung
Neue Komponente `Remount { epoch, children }` in `crates/companion-app/src/remount.rs`: `for epoch in [epoch.to_string()] { Fragment { key: "{epoch}", {children} } }`. Sie baut bei jeder Platzierung neu, wenn sich die Epoche ändert, und behält den Zustand bei jedem anderen Render. Fünf Unit-Tests belegen das (Wurzel, Kind, `match`-Zweig, `if`; einfacher Key wirkt nur in `match`/`if`; gleiche Epoche = kein Neuaufbau; ein aufgegebenes `FallbackImg` bekommt nur bei Epochenwechsel einen frischen Versuch).

#### Geprüfte Stellen
| Stelle | Art des Keys | Neuaufbau gemeint? | Ergebnis |
|---|---|---|---|
| `profile/mod.rs` `ProfileContent` (`render_seq`, Ticket 57/59) | einzelner Knoten im `match`-Zweig | ja (Kopf: Overview, Körper geleert, wie `renderProfile`) | auf `Remount` umgestellt, Test rot ohne Remount |
| `profile/mod.rs` Unteransichten Overview / PoolSubtab / CollectionTab (`subview_epoch`, Ticket 59) | einzelne Knoten im `match`-Zweig | ja (`renderSubview` baut neu) | auf `Remount` umgestellt, Test rot ohne Remount |
| `profile/mod.rs` Fremdspalte `MatchesSection` | kein Key nötig | nein | Aufruf vereinfacht (`rows`, `lang`) |
| `profile/pool.rs` `PoolPanel` (Sprache) | Epoche = Sprachcode | ja (Sprachwechsel baut das Panel neu, Ticket 59) | auf `Remount` umgestellt, Test rot ohne Remount |
| `profile/collection.rs` `SearchBox` (`search_epoch`) | einzelner Knoten | ja (Zurücksetzen leert die Eingabe wie das alte `renderContent`) | auf `Remount` umgestellt; der bisherige Test prüfte nur den Zustand und nicht den Neuaufbau, jetzt neuer Test `the_reset_builds_the_search_input_anew_and_nothing_else_does` |
| `profile/collection.rs` `WardEmblem { key: ward_id }` | einzelner Knoten, redundant | nein (Karten tragen eigene Epoch-Keys, der Emblem-Snapshot wird mit dem Inhalt neu gefragt) | Key entfernt; neuer Test `every_render_of_the_content_asks_for_the_ward_emblems_again_with_new_cards` |
| `profile/collection.rs` Skin-Karten `"{epoch}-{group}-{card}"`, Chips `"{picker_epoch}-{index}"` | Listen-Keys mit Epoche | ja (frische Bildversuche) | war schon richtig (Liste); Mutationsprobe je Key rot |
| `profile/collection.rs` Plain-Karten (`PlainCardView`) | Prop `epoch` redundant | nein | Prop entfernt, Karten-Key trägt die Epoche |
| `profile/history/mod.rs` `MatchesSection` (Ticket 58, Key = Listen-Generation) | einzelner Knoten im `match`-Zweig | ja (neue Liste = neuer Aufbau) | auf `Remount { epoch: generation }` umgestellt; Test rot ohne Remount |
| `profile/history/mod.rs` `MatchEntry { key: "{index}" }` | Listen-Key | nein | Generation aus dem Key entfernt (redundant, der Remount darüber baut ohnehin neu) |
| `profile/late_assets_tests.rs` Hero-Harness (Ticket 59) | einzelner Knoten im Test | ja | auf `Remount` umgestellt; neuer Test `a_new_selection_builds_its_rows_closed_and_a_late_catalog_leaves_them_open` |
| `profile/{accounts,ranks,recap,teammates}.rs`, `profile/mod.rs` Tabs und Mastery, `profile/pool.rs` Zeilen / Stats / Matches, `profile/collection.rs` Buttons / Zellen / Gruppen, `profile/history/{perf,gold_curve,row,detail,timeline,backfill}.rs` | Listen-Keys (Identität) | nein | unverändert |
| `router.rs` `TabButton` / `TabPanel` | Listen-Keys | nein | unverändert |
| `settings/mod.rs` `SubtabButton` | Listen-Key | nein | unverändert |
| `settings/overlay/{globals,hold,calibration,mod,preview}.rs` | Listen-Keys | nein | unverändert |
| `settings/overlay/fullscreen.rs` (Button-Key = `proxy.id`) | Listen-Key | nein | unverändert |
| `settings/overlay/illustration.rs` (Index-Keys in `match`-Zweigen) | Listen-Keys | nein | unverändert |
| `champs/{tier_lists,picker,mayhem_hub,quick_pick}.rs` (Ticket 51) | Listen-Keys | nein | unverändert |
| `builds/{search,list,mod,probuilds_card}.rs` (Ticket 50) | Listen-Keys | nein | unverändert |
| `champs/detail` (Ticket 52) | – | – | übersprungen: liegt auf eigenem Branch und nutzt bereits die Ein-Element-Liste |

#### Beleg: Mutationsproben
Je Stelle den Remount (oder den Epoch-Key) entfernt und `cargo test --lib` laufen lassen, danach die Datei zurückgesetzt und byte-gleich geprüft. Rot waren: Helfer ohne `key`, Profil-Render, Overview / Pool / Collection als Unteransicht, Pool-Sprache, Suchfeld, Matches-Abschnitt, Skin-Karten-Keys, Plain-Karten-Keys, Chip-Keys und das Hero-Harness.

#### Bestehende Tests, die den Neuaufbau zu belegen glaubten
- `SearchBox`-Zustandstest: prüfte nur den Zustand, nicht den Neuaufbau, ersetzt durch den Test oben.
- `WardEmblem`-Key: wirkte nie und war überflüssig, entfernt.
- `MatchEntry`-Generation im Key: überflüssig, entfernt.
- Übrige Neuaufbau-Tests aus 57/58/59 bleiben und gehen bei der Mutationsprobe rot.

#### Gates (im Worktree-Root)
- `scripts/gates.sh rust`: Exit 0 (beim ersten Lauf schlugen zwei Snapshot-Tests in `companion-overlay`, `move_mode_empty` und `move_mode_filled`, unter Last fehl; der Code dort ist unverändert, isoliert und im zweiten Gate-Lauf grün).
- `scripts/gates.sh win`: Exit 0.
- `scripts/gates.sh js`: Exit 0.
- `NEXT_PORT=5273 NEXT_BASE_URL=http://127.0.0.1:5273 scripts/gates.sh next`: Exit 1 in zwei vollen Läufen, jeweils mit 244 grünen Fällen und genau einem roten: `settings-previews.spec.js:315` (Timeout 30 s). Das ist der in Ticket 74 beschriebene lastempfindliche Fall (rund 700 Aktionen, 28 bis 29 s bei 30 s Limit). Einzeln auf diesem Build dreimal hintereinander grün (29,1 s, 28,7 s, 28,0 s), mit `--timeout=240000` grün in 33,8 s. Der Ticket-59-Build (gleicher Settings-Code, `git diff 45c965a 36d8efe` ohne Änderung an `settings/`) bestand dasselbe Projekt komplett. Die Settings-Dateien sind in diesem Ticket unverändert; der Fall bleibt Ticket 74 vorbehalten (Spec und Manifest durfte ich nicht anfassen).

CHANGELOG-Zeile: Behoben: Ansichten der Profilseite (Profil, Unteransichten, Pool-Sprache, Sammlungs-Suche, Spielverlauf) bauen sich bei einem Wechsel wieder wirklich neu auf, statt ihren alten Zustand zu behalten.
