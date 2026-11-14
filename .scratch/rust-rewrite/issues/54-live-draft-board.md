# 54 — Dioxus: Live-Tab, Draft-Board
Status: ready
Blocked by: 52, 14
Phase: P5
Type: task

## Ziel
In der Champion-Auswahl zeigt der Live-Tab das Draft-Board: Teams, Bans, Pick-Advisor, Lane-Matchup, Team-Analyse, Trinket und Wards, Level-Plan und Lobby-Scout wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/index.html` (`#live-draft` und Kinder), `ui/draft.css`
- `ui/main.js` (Listener `champ-select` um `:338`; `grep -n "draft-\|pick-advisor\|lobby-scout\|get_draft_intel\|get_pick_suggestions\|get_profile_for" ui/main.js`), `ui/live-matchup.js`
- `crates/companion-core/src/draft.rs`
- Tests: Draft-Fälle in `tests/preview/champ-detail.spec.js` und `preview.spec.js` (Szenarien `champ-select-*`, `draft-*`)

## Ändere/Erzeuge
- `crates/companion-ipc/src/payloads.rs` (`ChampSelectSnapshot`, `DraftIntel`, Pick-Vorschläge)
- `crates/companion-app/src/live/draft/{mod,teams,bans,pick_advisor,lane,comp,plan,lobby_scout}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. `champ-select` treibt das Board; `seq` aus dem Snapshot verwirft ältere Zustände.
2. Pick-Advisor (`get_pick_suggestions`), Team-Analyse (`get_draft_intel` + `normalize_draft_intel`), Lane-Matchup (`live_matchup::resolve`, auch als Chip `#banner-matchup` in der Topbar), Trinket/Wards/Level-Plan/Prognose aus `companion_core::draft`.
3. Lobby-Scout: je Mitspieler Rang, Winrate, Top-Mastery über `get_profile_for`, mit Sequenzzähler und Zustandskarten.
4. Timer und „unbekannt/wartet"-Zustände wie im JS.
5. Übergabe aus dem Review von Ticket 49: Während der Champion-Auswahl setzt `updateMatchContext(p)` (`ui/main.js:338–366`) den Match-Kontext, den auch die Inline-Vorschau der Overlay-Karten liest (`activeMatchContext || buildsDataContext()`, `ui/main.js:5710`). Den Kontext samt seinem Ende in den gemeinsamen App-Zustand schreiben, den die Vorschau aus Ticket 49 liest (Naht im Answer von Ticket 49); Test: Browse-Modus Rift, Arena-Auswahl mit nur-Arena-Build → die Vorschau zeigt das Arena-Ziel.

## Orakel
Draft-Fälle der Specs im Paritäts-Manifest; Roundtrip-Tests gegen die `champ-select`-Fixtures. Mutationsprobe an der `seq`-Regel.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Eingetragene Spec-Fälle grün; Liste im Answer.
- Commit `feat(app): add the live draft board`.

## Grenzen
Heuristiken bleiben als Heuristik gekennzeichnet (`--state-heuristic`).

## Answer
