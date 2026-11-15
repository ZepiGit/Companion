# 54 — Dioxus: Live-Tab, Draft-Board
Status: claimed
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

**Ergebnis:** Während der Champion-Auswahl zeigt der Live-Tab der Dioxus-App das Draft-Board `section#live-draft` wie die alte UI: Pick-Karte (eigener Pick, abweichender Hover gedimmt, Winrate gegen den Lane-Gegner), beide Teams (unbekannte Gegner bleiben unbekannt, eigener Slot markiert), Bans, eigene Beschwörerzauber, Phasen-Timer (tickt nur bei sichtbarem Live-Tab, holt beim Zurückkehren auf), ehrlicher Wartezustand, Pick-Advisor vor dem eigenen Pick (Klick/Enter/Leertaste wählt den Champion und öffnet den Champs-Tab), Lane-Matchup mit op.gg-Winrate und heuristischem Verdikt, Gegnerleiste, Team-Analyse (Warnungen, Prognose, Trait-Vergleich), Trinket und Ward-Tipps, 18-Stufen-Level-Plan und Lobby-Scout (Rang, Winrate, Top-Mastery je Mitspieler, Zustandskarte je Zeile). Die Heuristik-Blöcke tragen ihre `draft-badge`-Kennzeichnung wie im alten Markup; `ui/draft.css` ist jetzt im eingebetteten Stylesheet (Reihenfolge wie `ui/index.html`). Die Topbar zeigt das Banner der Auswahl: `#champ` über die volle Kette von `resolveBannerChampion` (laufendes Spiel, Auswahl, Banner-Pick, letzter Pick, Profil), `#phase` mit Lane bzw. Karte + Spielzeit, `#champ-vs` und die Chips `#banner-matchup` (aus der Auswahl bzw. im Spiel über `live_matchup::resolve`) sowie das Porträt `#banner-icon`.

**Umfang**
- `companion-core::draft_board` (pur): `session` (`DraftSession`: die Listener `gameflow`/`champ-select` mit `seq`-Regel und Analyse-Schlüssel, `renderDraftBoard`, `renderDraftMatchups`, Pick-Advisor, `loadDraftIntel`/`renderDraftIntelInto`/`clearDraftIntel`, `renderLiveComp`, Trinket/Wards, `maybeRenderLevelPlan`, Lobby-Scout, `updateMatchContext` mit der Live-Empfehlungskette `loadLiveRecommendations` inkl. `compatibleRecommendation`, `fullSkillOrder` und `setSkillOrder`, `onI18nApply`-Teil, Timer-Tick, Live-Lebenszyklus des Matches), `context` (`MatchContext` = `activeMatchContext`, `dataContextKey`, `recommendationMatches` mit Variante), `view` (ein View je Block, Texte in der Sprache des Render-Moments, Rebuild-Epochen), `banner` (`refreshBannerMatchup`/`renderBanner`, `applyBannerSecondLine`, Quellen für `resolveBannerChampion`), `script` (die Schrittsprache des Goldens; Core- und Komponententest spielen damit dieselben Fälle ab). Jede Anfrage trägt den Zähler ihrer Kette (`pickSeq`, `scoutSeq` + Zeile, `draftIntelSeq` + Champion, `liveRecSeq` + Schlüssel); späte `Ok` und `Err` ändern nichts.
- Weitere Core-Änderungen: `i18n::has_key` (`I18N.DICT[key]`), `rec_model::compatible_recommendation_in` (Item-Regeln mit Karte/Variante des laufenden Matches; die Browse-Variante delegiert unverändert), `rec_model::rank_label` crate-intern re-exportiert.
- `companion-ipc::payloads::draft`: `ChampSelectSnapshot` (+ `DraftCell`, `DraftChampion`, `DraftAction`, `DraftBans`, `DraftTimer`), `DraftIntelPayload` (+ `TeamTraits`, `IntelMatchup`), `PickSuggestionsPayload` (+ `PickSuggestion`); alle benannten Felder `Field<T>` mit `#[serde(flatten)]`-Rest. `tests/roundtrip.rs` prüft jetzt auch die `champ-select`-Szenarien.
- `companion-app::live` (`LiveTab` in `#tab-live`) und `live::draft::{mod,teams,bans,pick_advisor,lane,comp,plan,lobby_scout}`: `DraftHandle` (Session-Signal, Katalog-Wartestellen für Meta und Items, Befehlslauf mit typisierter Prüfung, Effekte: `currentChamp`, Banner-Pick, Tab-Wechsel, `skillOrder_v1`, Diagnose-Log, Match-Kontext), Komponenten nur zum Malen; Bilder über `FallbackImg`, Neuaufbau über `Remount` (Pick-Karte, Teams, Bans, Zauber, Advisor-Zeilen, Lane/Gegnerleiste, Scout je eigener Epoche). `state.rs`: `champ-select` gegen `ChampSelectSnapshot` geprüft und an die Session; `gameflow` und `live` laufen zusätzlich durch die Session. `topbar.rs`: Banner wie oben. `data/champion.rs`: die Minimal-Auswertung von `champ-select` aus Ticket 52 (`champ_select`, `gameflow`, eigener `seq`-Zustand) entfällt, `match_context`/`draft_name` schreibt jetzt die Session. `app.rs`: `draft.css`, Log-Kontext an die Session. `router.rs`: `LiveTab`.
- **Schritt 5 (Übergabe aus Ticket 49):** Der Match-Kontext der Session (`activeMatchContext`, aus `champ-select` und — wie `ui/main.js:5839` — aus jedem `live`-Snapshot eines laufenden Spiels) wird bei jeder Änderung in `Facts::match_context` geschrieben (`MatchContext::item_context`: Modus, Karte, Variante, Champion, Asset-Version) und bei seinem Ende (`active:false`, Gameflow außerhalb der Match-Phasen, Spielende nach laufendem Spiel) geleert. Die ersatzweise Ableitung in `settings/overlay/events.rs` ist entfernt; die Vorschau liest unverändert nur den Slot.

**Orakel**
- `tools/oracle/cases/draft_board.mjs`: jsdom über das echte `ui/index.html`, echtes `shared.js`, `dom.js`, `i18n.js`, `live-matchup.js`, die Regionen von `ui/main.js` an Quellmarkern geschnitten (Banner; `gameflow`- und `champ-select`-Listener bis Pick-Advisor; `recPos`…`lastDraftIntel` inkl. Live-Kette und `updateMatchContext`; `renderLiveComp`…`clearDraftIntel`; `recTier`, `RANK_OPTIONS`, `recElementOn`, `getLastChamp`), echter Katalog über `LolData.loadMeta` und `normalizeItemData`. Alle Befehle und die beiden Katalog-Waits werden gehalten und per Schritt beantwortet. Je Schritt: kanonische Zeilen von `#live-draft` (Kinder versteckter Elemente ausgelassen) und der vier Banner-Knoten, die Befehle samt Argumenten, Storage-Schreibvorgänge, Log-Zeilen, Tab-Wechsel, Auswahlen, Wait-Zähler. `golden/draft_board.json`: 51 Fälle (Board/Timer/Wartezustand, `seq`-Regel inkl. fehlendem `seq`, Phasen-Gate, volle Analyse-Kette Ahri/Jinx, Sprachen de/ko/fr, Rang/Region, späte Intel `Ok`/`Err`, späte Empfehlung/Synergien/Meta/Items einer vorigen Sitzung desselben Picks, falscher Champion, `unavailable`, Blind Pick, ARAM, Advisor inkl. Klick/Enter/fremde Taste, Advisor-Sprachstand, späte Advisor-Antwort `Ok`/`Err`, Scout-Zustände, späte Scout-Antworten, Banner in Auswahl und Spiel). `oracle:check` grün.
- Producer-Fixtures `crates/companion-ipc/tests/fixtures/draft/*.json` aus dem echten Backend: `lcu_client::handle_lcu_event` über LCU-Session-Events (Rift mit Hover/unbekanntem Gegner/Mitspieler ohne Identität, dieselbe Auswahl vor dem Lock, `Delete`, ARAM mit Bank), `draft_intel::get_draft_intel`, `pick_advisor::get_pick_suggestions` über eine gespeicherte Historie; geschrieben von einem temporären Test in `companion-backend`, danach entfernt (Backend-Diff leer, keine Vanguard-Datei berührt).

**Tests (alle grün)**
- core: `tests/draft_board.rs` (alle 51 Fälle, Schritt für Schritt: Board- und Banner-Zeilen, Befehle, Schreibvorgänge, Logs, Tab-Wechsel, Auswahlen, Waits), `draft_board::session::tests` (4: Live-Lebenszyklus des Matches, erste bekannte Asset-Version, später Katalog, `champId`).
- ipc: `tests/draft_roundtrip.rs` (5: Producer-Fixtures, `Absent`/`Null`/Wert getrennt, Preview-Szenarien, Intel, Pick-Vorschläge), `tests/roundtrip.rs` erweitert.
- app: `tests/live_draft_ssr.rs` (3: Board-DOM nach jedem Schritt aller 51 Fälle gleich dem Golden; Topbar-Banner nach jedem Schritt; jede `data-i18n`-Markierung in en/de/es/ko/fr), `tests/live_match_context.rs` (3, Schritt 5: Browse Rift + Arena-Auswahl mit nur-Arena-Build → Vorschau zeigt das Arena-Ziel „Ravenous Hydra“, `live {inGame:false}` ohne Spiel ändert nichts, Ende der Auswahl/Gameflow nimmt den Kontext, älterer Snapshot bringt ihn nicht zurück, laufendes Spiel schreibt den Kontext und sein Ende nimmt ihn), `live::draft::chain_tests` (4: Scout-Antwort landet auf der fragenden Zeile, späte Antworten einer alten Lobby/eines alten Picks/eines alten Advisor-Requests `Ok` und `Err` verworfen, Advisor-Klick wählt den Champion, Argumente auf der Leitung und typisierte Prüfung).
- Playwright: `tests/preview/next/draft.spec.js` (10, „all“ im Manifest).

**Rot-Belege:** core `cannot find draft_board in companion_core` (`tests/draft_board.rs`, vor dem Modul); die Producer-Roundtrips als Mutationsprobe (siehe unten); Playwright: der Draft-Fall war gegen den ersten Build rot (Level-Plan fehlte, Ursache siehe Abweichung 2), danach der registrierte Fall „Draft-Board zeigt Bot-Duo …“ rot („Top mastery: Lv. 7“ ohne Champion-Namen, Ursache Abweichung 3); die Spec `next/settings.spec.js` „the technical-details log … starts empty“ und der Screenshot `champs-continuous-ahri` wurden durch dieses Ticket rot (siehe Abweichungen 6 und 7).

**Mutationsproben** (je rot, danach byte-gleich zurückgesetzt)
1. `seq`-Regel: `<=` → `<` → `seq-drops-older-and-equal-snapshots 3:select` rot; Regel ganz entfernt → derselbe Fall Schritt 2 rot.
2. Request-Guards: Intel-Zähler bei `Ok`/`Err` ignoriert → `ahri-a-late-error-of-the-previous-intel-is-dropped` rot; Zähler/Schlüssel der Empfehlung ignoriert → `live-rec-the-previous-session-of-the-same-pick-is-dropped` rot (der Fall entstand, weil die erste Probe ohne ihn grün blieb); Zähler der Synergie-Fehler ignoriert → `live-rec-a-late-synergy-error-…` rot; App: Scout-Antwort auf Zeile 0 statt auf die fragende Zeile → `a_scout_answer_reaches_the_row_of_the_lobby_that_asked_and_only_that` rot.
3. Schritt-5-Übergabe: `Effect::MatchContext` nicht an die Overlay-Fakten weitergegeben → alle drei Tests in `tests/live_match_context.rs` rot.
4. IPC: explizites `null` von `gameId` beim Serialisieren durch einen Wert ersetzt → 2 Roundtrip-Tests rot.

**Registrierte Spec-Fälle (`tests/preview/next-parity.json`, nur erweitert):**
- `champ-detail.spec.js`: „Nautilus Skill-Order lädt alle vier manifestierten Ability-Icons“, „Pick-Advisor erscheint vor dem eigenen Pick und lädt den Klick-Champion“, „Draft-Board zeigt Bot-Duo mit Winrate aus der vollen Lane-Liste und den Lobby-Scout“, „Live-Board bleibt frei von WCAG-Verstößen“.
- `preview.spec.js`: „champ-select surfaces the enemy bot duo before the game starts“ (`#log` enthält „Gegner-Botlane: Caitlyn + Lulu“).
- `next/draft.spec.js`: alle 10.
- Nicht registriert (brauchen Ticket-55-Teile): „Draft-Board verdichtet Champ Select auf eine Fläche im Live-Tab“ (`#live-runes-card`), „Draft-Board bleibt außerhalb des Champ Selects unsichtbar“ (`#live-card`, `#live-empty`) — beide ohne diese Teile portiert in `next/draft.spec.js` („the draft board condenses …“, „outside champ select …“); `preview.spec.js` „champion-select fixtures render Ahri and Jinx recommendations“, „browse champion and mode remain separate …“, „in-game Jinx fixture …“ (`#live-rec`, `#live-runes`), „every control-panel scenario boots …“ (öffnet `overlay.html`/`loadscreen.html`) — dessen Draft- und Banner-Teil steht in „the draft scenarios boot their board states“.

**Zuordnung alter Node-Fälle**
| Alter Fall | Neu |
|---|---|
| `feature-regressions.test.mjs` „Phase 4: Pick-Advisor ist end-to-end verdrahtet“ | Golden `prepick-*` (Auslöser nur ohne Pick und mit Gegnern, Zeilen, Klick, `pickSeq`), SSR (Markup `#sec-pick-advisor`/`#pick-advisor-list`), Chain-Test Advisor, Spec „a late advisor answer …“; i18n-Schlüssel über den SSR-Sprachtest |
| `feature-regressions.test.mjs` „P1-Slice 1: Draft-Board ist die einzige Champ-Select-Fläche“ | SSR-Board-Test (alle Block-ids im Board), Spec „the draft board condenses …“ (keine Blöcke im Champs-Tab), Golden (Phasen-Gate `lastPhase === "ChampSelect" && !lastLive?.inGame`, Scout-Texte über i18n) |
| `draft-intel.test.mjs` (36 Fälle) und `level-plan.test.mjs` (13 Fälle) | unverändert die reinen Helfer aus `companion_core::draft` (Golden `draft.json`, P1); das Board nutzt genau diese Funktionen, ihr Zusammenspiel prüft `draft_board.json` |

**Abweichungen**
1. **Banner aus dem Zustand:** Die Topbar folgt dem Zustand sofort; die alte Seite zeichnet das Banner nur bei ihrem nächsten Refresh neu (z. B. ruft der `gameflow`-Listener `refreshBannerChampion()` vor dem Löschen des Matches auf, die Lane blieb bis zum nächsten Ereignis stehen). Das Orakel zeichnet das Banner deshalb nach jedem Schritt mit `refreshBannerChampion()` aus dem Zustand (dokumentiert in `draft_board.mjs`). Die `pos`-Schrittart ruft `refreshBannerMatchup()` wie das Neuladen der Champs-Seite.
2. **Asset-Version noch unbekannt:** Die alte Seite kennt ihre Asset-Version beim ersten `champ-select`. Hier kann der Katalog dann noch laden; der Mock spielt das Szenario zweimal ab, und der zweite Snapshot hätte die Version, einen neuen Kontextschlüssel und damit eine neue Empfehlungskette ohne die schon beantwortete Analyse (kein Level-Plan). Regel im Core: Unterscheidet sich der neue Kontext vom laufenden nur durch die erste bekannte Asset-Version, bleibt der laufende (Test `the_first_known_asset_version_does_not_start_the_match_over`); ein echter Versionswechsel startet weiter neu.
3. **Später Katalog:** Advisor- und Scout-Zeilen werden in der alten Seite einmal beim Eintreffen der Antwort gezeichnet, mit dem Katalog dieses Moments, den sie dort immer schon hat. Hier zeichnet `catalog_arrived` Advisor-, Scout-Zeilen und Lane/Gegnerleiste/Pick-Karte neu, sobald der Champion-Katalog ankommt (Sprache bleibt die des ursprünglichen Zeichnens; Test `a_catalog_that_arrives_late_names_the_rows_drawn_before_it`).
4. **Typisierte Naht:** Ein `champ-select`, das `ChampSelectSnapshot` nicht erfüllt (z. B. ein Ban `"x"`), wird verworfen und geloggt; eine Intel-/Vorschlags-/Empfehlungs-/Synergie-Antwort der falschen Form läuft in den Fehlerpfad. Die alte Seite liest solche Formen locker — die Golden-Fälle mit solchen Werten (`draft-empty-with-a-ban`, `draft-timer-unknown-phase-and-finished`, `prepick-advisor-caps-at-five-and-scales-the-bar`) prüft der Core, der die Werte JS-genau liest; der Komponententest rendert ihre Views.
5. **Live-Pfad des Match-Kontexts:** `updateMatchContext(p)` aus jedem `live`-Snapshot eines laufenden Spiels und das Ende des Matches nach dem Spiel sind hier portiert (für Schritt 5 nötig, sonst hätte die Vorschau zwei Quellen). Ein Snapshot ohne `championId` löst den Namen wie `LolData.champId` über den Katalog auf; Ticket 49s Rückfall auf den gespeicherten Pick entfällt. Der übrige Live-Lebenszyklus (`setCurrentChamp`, Skips, manuelles Ziel, Live-Board) bleibt Ticket 55; die Session hält die geprüfte Live-Empfehlung (`live_recommendation()`) und den `unavailable`-Stand für 55 bereit.
6. **Diagnose-Log:** Die Board-Zeilen von `log(...)` (`gameflow: …`, `champ-select: …`, `Gegner: …`, `Gegner-Botlane: …`, Fehlerzeilen) stehen wie in der alten UI im `#log`. Die Ticket-48-Spec „the technical-details log opens and starts empty“ bootet deshalb ein Szenario ohne Gameflow-Ereignis (`overlay-hidden`); die Aussage (leer, solange die Seite nichts geloggt hat) bleibt.
7. **Screenshot:** Die Topbar hat jetzt Porträt, Lane-Zeile und Matchup-Chips wie die alte UI (`champs-continuous-ahri-chromium-win32.png`); die Linux-Baseline des next-Projekts `tests/preview/next/champs-detail.spec.js-snapshots/champs-continuous-ahri-next-next-champs-detail-spec-js-linux.png` ist bewusst mit `--update-snapshots` neu erzeugt (Bild geprüft: nur die Topbar und die dadurch verschobene Seite) und in zwei Läufen (`--repeat-each=2`) sowie im vollen next-Gate unverändert grün.
8. **Timer:** tickt bei aktivem Live-Tab; die Dokument-Sichtbarkeit (`liveTabVisible` prüft in der alten UI auch das Fenster) wird nicht abgefragt.
9. **Weitere Dateien außerhalb der Liste:** siehe Umfang (`i18n.rs`, `rec_model.rs`/`rec_model/context.rs`, `lib.rs` der drei Crates, `state.rs`, `topbar.rs`, `router.rs`, `app.rs`, `data/champion.rs`, `settings/overlay/events.rs`, `live/mod.rs`, `tests/roundtrip.rs`, `next/settings.spec.js`, die Baseline). Keine neue Dependency; die typisierte Prüfung läuft über `serde_json::from_value` (die App hat kein `serde`).

**Gates (Worktree-Wurzel, alle Exit 0, `df -h /home` vor jedem Build):** `scripts/gates.sh rust` (Exit 0, 103 `test result: ok`), `scripts/gates.sh win` (Exit 0), `NEXT_PORT=5254 NEXT_BASE_URL=http://127.0.0.1:5254 scripts/gates.sh next` (Exit 0, 313 passed), `scripts/gates.sh js` (Exit 0, 720/720, `golden/draft_board.json ok (51 cases)`). Ein früherer voller next-Lauf bei Last 9–10 hatte außer den beiden durch dieses Ticket geänderten Fällen drei 30-s-Timeouts (`profile-v2-contract.spec.js:273` axe, `settings-previews.spec.js:29` bei 1080/1568); einzeln 17–18 s grün, im letzten vollen Lauf grün. Die Topbar baut ihren Katalog-Ausschnitt seitdem nur noch aus der Champion-Meta (vorher je Render ein Klon aller Kataloge inkl. Items).

**Offen bis Push**
- WebView2: die `document::eval`-Pause des Timers (`sleep_ms`) und das Diagnose-Log sind nur im Web-Build (Chromium) geprüft; die Tastaturaktivierung der Advisor-Zeilen (Enter/Leertaste) ist im Golden belegt, im Browser nicht eigens. Das Desktop-Backend ist noch `StubBackend`.
- `get_pick_suggestions` mit bekannten Gegnern (Meta-Anreicherung über das Netz) ist nicht als Producer-Fixture belegt, nur die Form ohne Gegner.

**Hinweis für den Orchestrator:** das task-observer-Protokoll lief nicht (Subagent; der Skill steht nicht in der Skill-Liste; keine Log-Einträge).

CHANGELOG-Zeile: - **Live-Tab, Draft-Board (Ticket 54):** Während der Champion-Auswahl zeigt der Live-Tab der Dioxus-App das Draft-Board wie die alte UI: Pick-Karte, Teams, Bans, Zauber, Phasen-Timer und Wartezustand, Pick-Advisor (Klick wählt den Champion), Lane-Matchup mit op.gg-Winrate und heuristischem Verdikt, Team-Analyse, Trinket und Ward-Tipps, Level-Plan und Lobby-Scout; die Topbar zeigt Porträt, Lane bzw. Spielzeit und die Matchup-Chips. Die reine Logik liegt in `companion_core::draft_board` (51 Golden-Fälle aus dem laufenden JS); ältere `champ-select`-Snapshots verwirft die `seq`-Regel, jede Anfrage (Vorschläge, Analyse, Profil je Mitspieler, Live-Empfehlung) trägt den Zähler ihrer Kette, späte Antworten ändern nichts. Der Match-Kontext der Auswahl ist jetzt gemeinsamer Zustand, den die Overlay-Vorschau der Einstellungen liest. Gates: rust, win, next (313), js grün.
