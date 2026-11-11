# 50 — Dioxus: Builds-Tab
Status: ready
Blocked by: 47
Phase: P5
Type: task

## Ziel
Der Builds-Tab verwaltet mehrere Builds je Champion und Modus mit Suche, Schnellwahl, Drag-Sortierung, Text- und Item-Set-Import/Export wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/index.html` (`#tab-builds`), `ui/main.js` (`grep -n "build-list\|build-input\|item-search\|search-results\|build-chips\|build-new\|build-rename\|build-delete\|build-set-live\|build-item-qp\|build-gold-total\|builds-probuilds" ui/main.js`), `ui/probuilds.js`
- `crates/companion-core/src/{build,items}.rs`
- Tests: Builds-Fälle in `tests/preview/preview.spec.js`, `ui/tests/feature-regressions.test.mjs` (Builds-Fälle)

## Ändere/Erzeuge
- `crates/companion-core/src/builds_model.rs` (pur: Anlegen, Umbenennen, Löschen, Sortieren, Import/Export-Text), Tests/Golden
- `crates/companion-app/src/builds/{mod,list,search,import_export,probuilds_card}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Model in core: alle Mutationen auf `builds_v2` als pure Funktionen `fn(BuildData, Action) -> BuildData`; Import über `parse_item_set` und `match_item`.
2. Komponenten nach dem Muster: Champion-Auswahl mit Autovervollständigung, Chips je Build, Liste mit Drag-Sortierung (Maus und Tastatur), Gold-Summe, Suche mit Ergebnissen (`search_items`), Schnellwahl nach Beliebtheit, „Als Live-Build setzen".
3. ProBuilds-Karte (`fetch_probuilds`) mit Sequenzzähler.

## Orakel
Builds-Fälle der Specs im Paritäts-Manifest; Unit-Tests für jede Mutation. Mutationsprobe an der Sortierung.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Eingetragene Spec-Fälle grün; Zuordnung im Answer.
- Commit `feat(app): add the builds tab`.

## Grenzen
`builds_v2` bleibt byte-gleich lesbar für die alte UI.

## Answer
