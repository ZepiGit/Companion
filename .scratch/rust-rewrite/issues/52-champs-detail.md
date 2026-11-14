# 52 — Dioxus: Champs-Tab, Detailseite (Build, Runen, Skills, ProBuilds, Matchups)
Status: resolved
Blocked by: 51, 72
Phase: P5
Type: task

## Ziel
Die rechte Spalte des Champs-Tabs zeigt die durchgehende Champion-Seite mit Sprungankern, Build-Varianten, Spells, Start- und Kern-Items, Runen-Board, Skill-Reihenfolge, ProBuilds und Matchups; Runen und Spells lassen sich per Klick importieren.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/index.html` (`.champs-right`, `#rec-content`, `#champion-build-panel`), `ui/draft.css`, Runen-Regeln in `ui/style.css` (`grep -n "rune" ui/style.css | head -40`)
- `ui/main.js` (`grep -n "fetch_recommendations\|fetch_synergies\|fetch_probuilds\|import_runes\|import_spells\|btn-auto-import\|rec-variants\|rec-runes\|rec-skills\|rec-starter\|rec-completed\|rec-favored\|rec-counters\|recElem_\|rec-adopt\|recSeq" ui/main.js`), `ui/probuilds.js`, `ui/dom.js` (`skillMatrix`)
- Tests: `tests/preview/champ-detail.spec.js`, `context-repair.spec.js`

## Ändere/Erzeuge
- `crates/companion-core/src/rec_model.rs` (pur: Varianten, Sichtbarkeit je Modus, Runen-Board-Layout, Skill-Matrix), Tests/Golden
- `crates/companion-ipc/src/payloads.rs` (Recommendations, Synergies, ProBuilds)
- `crates/companion-app/src/champs/detail/{mod,variants,spells,items,runes,skills,probuilds,matchups,actions}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Daten: `fetch_recommendations`, `fetch_synergies`, `fetch_probuilds` mit Sequenzzähler; Wechsel von Champion, Modus oder Region verwirft laufende Antworten (das prüft `context-repair.spec.js`).
2. Sichtbarkeit je Modus und je Element (`recElem_<elem>_v1`); Sprunganker `nav#champion-detail-tabs`.
3. Runen-Board mit Baumfarben aus den Tokens; Auto-Import (`import_runes`, `import_spells`) nur nach Klick, mit Rückmeldung über den Toast.
4. ProBuilds: Liste 6/15 mit aufklappbaren Details.
5. Aktionen: „Speichern" (in Builds), „Live setzen", „Ins Overlay".

## Orakel
Beide Specs im Paritäts-Manifest (inklusive Screenshots und axe für diese Seite); Roundtrip-Tests; Unit-Tests für das Model. Mutationsprobe am Sequenzzähler.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- `champ-detail.spec.js` und `context-repair.spec.js` sind bis auf die Trends- und Draft-Fälle (Tickets 53, 54) grün; die offenen Fälle stehen namentlich im Answer.
- Commit `feat(app): add the champion detail page`.

## Grenzen
`import_runes` und `import_spells` bleiben nutzerausgelöste Opt-ins (DECISIONS D-01).

## Answer

**Ergebnis:** Die rechte Spalte des Champs-Tabs steht in der Dioxus-App als durchgehende Champion-Seite: Kopf mit Porträt, Name, Kontextzeile und den Aktionen „Als Build speichern“ / „Im Live-Tab nutzen“, Sprunganker `nav#champion-detail-tabs` (Build, Runen bzw. Varianten, Matchups scrollen; Trends tauscht das Panel), Leer-/Lade-/Fehler-/Nicht-verfügbar-Karte mit Retry und Diagnose, Aktionszeile mit Datenherkunft, Auto-Import und Overlay-Einstellungen, Build-Varianten, Beschwörerzauber, Start- und Kern-Items (Mayhem-Tier-Gruppen, Arena-Prismatik), Runen-Board (Primär 4, Sekundär 2, Shards 3 aus 9, Baumfarbe als `--tree-tint`, Häkchen zusätzlich zur Farbe, Seiten-Tabs), Skill-Reihenfolge, ProBuilds (6 von 15, Toggle, Akkordeon, „★ Favorit“) und die Matchup-Karte. Jede Lade-Kette trägt die Nummer ihres Ladeversuchs; eine Antwort eines Versuchs, den ein neuerer Champion, Modus, eine Region, Rolle oder ein Rang ersetzt hat, rendert nie, ob `Ok` oder `Err`.

**Umfang**
- `companion-core::rec_model` (pur, Modulwurzel plus `js`, `context`, `visibility`, `runes`, `skills`, `render`, `head`, `matchups`, `import`, `adopt`, `chain`): Browse-Kontext und Kontextschlüssel (`browseDataContext`/`dataContextKey`), Item-Legalität der Abschnitte (`compatible_recommendation`), Sichtbarkeit je Element (`recElem_<elem>_v1`, Migration von `recElem_items_v1`) und je Modus (`modeHidesRunes`, `isAltGameMode`, Abschnitte ohne Quelle), Runen-Board-Layout (`build_rune_page`, `rune_tabs`, `runes_view`, `SHARD_ROWS`, Baum-Tints), Skill-Matrix, Varianten/Spells/Start/Kern/Tiers samt Diagnosen und „Klebe“-Markierungen des DOM (`Sticky`: gewählter Kern, `data-data-state`), Kopf und Datenherkunftszeile, Matchups (4 je Seite, über `draft::scope_matchups`), Auto-Import-Plan und Logzeilen, „Als Build speichern“ (`adopt_build`), und die Ladekette `DetailPage<P>` (`begin` → `meta_settled` → `rec_settled` → `items_settled` → `pro_settled`/`syn_settled`, Neustart bei bewegtem Kontext, Sprachwechsel wie `onI18nApply`). Dazu `builds_model::BuildAction::Adopt` (ersetzt den Build gleichen Namens oder hängt an, setzt aktiv) und `shell::{BannerSources, banner_champion, banner_text}` (`resolveBannerChampion`).
- `companion-ipc::payloads::recommendations` (in `payloads.rs` registriert): `RecommendationsPayload`, `SynergiesPayload`, `MatchupEntry`, `OptionRow`, `RunePage`, `Skills`, `ItemPopularity`, `ItemTier`, `SectionState`, `RecContext`; alle Felder `Field<T>` (fehlt, `null`, Wert) mit `#[serde(flatten)]`-Rest, damit ein geschriebenes `null` den Roundtrip übersteht. ProBuilds nutzt den vorhandenen `ProBuildsResponse` (Ticket 50).
- `companion-app::champs::detail::{mod, variants, spells, items, runes, skills, probuilds, matchups, actions, web_hooks}`: `DetailHandle` verdrahtet die Kette mit dem Backend, der Meta-Kette (`StaticData::open_meta`, `meta_outcome`) und der Item-Tabelle; die Komponenten malen nur. Bilder über das gemeinsame `FallbackImg` (700 ms, `_lolc_retry=1`), die Quellen entstehen an den Render-Grenzen des JS; ein Neuaufbau (`render_gen`, `pro_gen`, `matchups_gen`, `head_gen`, Runen-Seitenwechsel) mountet den Inhalt neu und gibt frische Bildversuche, eine spätere Meta schaltet kein vorhandenes Bild um. Der Neuaufbau steckt in einer gekeyten Ein-Element-Liste (`for g in [generation] { Komponente { key: "{g}", … } }`): ein Key auf einem einzelnen Knoten innerhalb eines Templates hält in Dioxus 0.7 Knoten und Zustand (Befund aus Ticket 59, hier für den Kopf nachgeprüft, siehe Mutationsproben). `web_hooks` (nur Web-Build) stellt die Globals bereit, die die alten Specs lesen (`renderRunesInto`, `renderRecommendations`, `onAppModeChange`, `LolData.{champs,items,abilityIconUrl,itemAllowed}`, `lastRec`, `lastRecChampObj`).
- Orakel `tools/oracle/cases/rec_model.mjs`: jsdom über `ui/index.html`, echtes `shared.js`, `dom.js`, `i18n.js`, `probuilds.js`, das echte `LolData.loadMeta` mit dem Runen-Fixture des Backends und `normalizeItemData` über das Preview-Item-Fixture; die Funktionen werden an ihren Quellmarkern aus `ui/main.js` geschnitten. 146 Golden-Fälle (`tests/golden/rec_model.json`: 44 Render, 21 Ketten mit späten Antworten, 15 Banner, 14 Kopf, 10 Import, 10 Speichern, 9 Kontextabgleich, 7 Synergien, 6 Item-Legalität, 5 ProBuilds, 4 Kontext, 1 Katalog).

**Tests (alle grün)**
- core: `tests/rec_model.rs` (Golden, 145 Fälle plus Katalog), Regeltests in `rec_model::{js, visibility}` (5), `tests/preview_item_db.rs` (1).
- ipc: `tests/recommendations.rs` (6; Fixtures unter `tests/fixtures/recommendations_{rift,rift_older_patch,aram,arena,mayhem,unavailable}.json`, `synergies_{opgg,deeplol}.json` sind Ausgaben des echten Backend-Produzenten, erzeugt mit einem temporären Backend-Test, der danach wieder entfernt wurde; der Backend-Diff ist leer).
- app: `champs::detail::chain_tests` (4: Argumente auf der Leitung, späte Empfehlung `Ok` und `Err` nach Champion-Wechsel verworfen, späte ProBuilds nach Regionswechsel verworfen, falsche Form scheitert an der Typprüfung), `actions::tests` (1, Toast-Wahl), `web_hooks::tests` (2), `remount_tests` (1: jedes Bild der geladenen Seite scheitert bis `img-missing`, dieselben Antworten bauen die Seite neu, in allen elf Abschnitten — Kopf, Varianten, Zauber, Start, Kern, Runen-Tabs, Runen-Seite, Skills, ProBuilds, Favored, Counters — lädt jedes Bild wieder; über die Test-Seite `dom_tests::Page`, neu `listener_count`), `builds::escape::tests` (7, davon 1 neu), SSR `tests/champs_detail_ssr.rs` (7: jede id der alten Spalte genau einmal — gelesen aus `ui/index.html`, Startzustand mit aria/Rollen/Hide-Buttons, geladene Seite aus der Kette, ARAM-Sichtbarkeit, Fehler- und Nicht-verfügbar-Karte, jede `data-i18n`/`-aria`/`-title`-Markierung je Sprache en/de/es/ko/fr), `tests/champs_ssr.rs` angepasst (zählt die Customize-Schalter über `role="switch" data-elem=`, weil die Abschnitte jetzt ebenfalls `data-elem` tragen).
- Playwright: `tests/preview/next/champs-detail.spec.js` (20 Fälle) und `tests/preview/next/context-repair.spec.js` (5 Fälle), beide mit „all“ im Manifest; 13 weitere Titel aus `champ-detail.spec.js` im Manifest (siehe Tabelle).

**Gates (alle Exit 0, im Worktree nacheinander, `df -h /home` vor jedem Build):** `scripts/gates.sh rust`, `scripts/gates.sh win`, `NEXT_PORT=5252 NEXT_BASE_URL=http://127.0.0.1:5252 scripts/gates.sh next` (207 Fälle, davon 38 neu: 20 + 5 neue Spec-Fälle und 13 alte Titel), `scripts/gates.sh js` (720/720, `oracle:check`, `golden/rec_model.json ok (146 cases)`).

**Zuordnung `champ-detail.spec.js`** (23 Titel; 14 im Manifest, davon 13 neu)

| Alter Fall | Stand |
|---|---|
| Runen-Board zeigt Primär-, Sekundär- und Stat-Auswahl …; Auto-Import übergibt die normalisierte 4+2+3-Runenseite …; Data-Dragon-Manifest liefert Ability-Dateien …; Terminal-Layout … 1080px / 1568px; ProBuilds zeigen 6 Zeilen …; Runen-Tabs zeigen auch ohne Statistik genau eine Seite; Mode-Selektor: Rift + Obergruppe …; Continuous-Seite … ohne Overflow (minimum / native); Champs-Continuous-Seite bleibt frei von WCAG-Verstößen (axe); Mayhem item tiers … 1080x720 / 1568x1029 | **im Manifest registriert**, grün gegen den Dioxus-Build (Onboarding stand schon drin) |
| Champs-Detailseite ist eine durchgehende Seite mit Scroll-Shortcuts | **Trends-Fall (Ticket 53)**: klickt Trends und vergleicht den Screenshot `champs-continuous-ahri.png`, dessen Baseline nur als `-chromium-win32` existiert (in `baseline.md` schon für die alte UI als flaky geführt); das Projekt `next:` hätte eine eigene, nicht vorhandene Baseline. Ohne Screenshot und Trends-Inhalt portiert: „the champion page is one continuous page; the anchors scroll and only Trends swaps the panel“ |
| Nautilus Skill-Order lädt alle vier manifestierten Ability-Icons | **Draft-Fall (Ticket 54)**: prüft vorab `#draft-trinket-advice` und `#draft-ward-tips`. Der Skill-Teil ist portiert: „Nautilus' skill order shows the four ability icons of the manifest“ |
| Pick-Advisor erscheint vor dem eigenen Pick …; Draft-Board verdichtet Champ Select …; Draft-Board zeigt Bot-Duo …; Draft-Board bleibt außerhalb des Champ Selects unsichtbar | **Draft-Fälle (Ticket 54)**, offen |
| Belegte Build-Varianten bleiben klickbar; Mayhem-Teildaten erfinden keine Builds | prüft mitten im Fall `#live-runes-card` des Live-Boards (**Ticket 55**), offen. Alles außer dem Live-Schritt ist portiert: „the head names the champion, and the variants, spells and items follow the recommendation“, „ARAM, Mayhem and Arena show what their sources carry and hide the rest“ |
| Live-Board bleibt frei von WCAG-Verstößen | Live-Tab (**Ticket 55**), offen: `#tab-live` ist im Dioxus-Build noch die leere Hülle |
| ARAM-Mayhem Live-Card zeigt beobachtete Karten … | Live-Tab (**Tickets 55/56**), offen |

**Zuordnung `context-repair.spec.js`** (12 Titel). Die alten Fälle setzen `LolData`-Interna der alten UI voraus (`load`, `champs`-Mutation, `getBuilds`, `scopeContainer`, `saveBuilds`, `itemAvailability`, `version`, `_versionNextCheck`, `_metaLoading`, ein abgefangenes `LolData.load`), die der Dioxus-Build nicht hat; die Ports halten dieselben Antworten an der IPC-Grenze fest (Diana/Olaf in `get_static_meta`, Fixture-Builds im `storage_initialize`-Snapshot, gehaltene `fetch_recommendations`/`get_item_db`/`get_static_meta`/`fetch_probuilds`/`fetch_synergies`).

| Alter Fall | Neue Abdeckung |
|---|---|
| late Diana and Olaf replies cannot overwrite Jinx quick picks …; mode changes invalidate quick picks immediately …; autocomplete refocus cancels an older blur close …; core combination frequencies never become item popularity … | `next/context-repair.spec.js`, gleiche Titel (Builds-Tab-Schnellwahl, Ticket 50; ohne Code-Änderung grün) |
| SS10 cold manifest resolution finishes the browsed champion item quick picks | `next/context-repair.spec.js` „a meta reload while a champion is browsed finishes the champion's item quick picks“ (die kalte Manifest-Auflösung ist hier ein `locale`-Reload beider Kataloge) |
| all rejected provider candidates show localized unavailable state … | `next/champs-detail.spec.js` „all rejected provider candidates show the localized unavailable card, and its retry asks again“ |
| SS10 cold manifest resolution does not leave champion browsing permanently loading | „a load that starts while the names load again does not leave the page loading“ (Meta gehalten, der ARAM-Versuch hängt sich an und fragt erst danach) |
| SS05 a mode switch during post-provider item loading … | „a mode switch while the item table loads cannot publish the previous Rift build“ (`get_item_db` gehalten) |
| SS05 same-mode region synchronization during item loading … | „a region synchronized while the item table loads rejects the obsolete provider answer“ |
| SS05 late ProBuilds cannot publish after a same-mode region context change | „late ProBuilds cannot publish after a region change or a champion switch“ (dazu spätes `Err` nach Champion-Wechsel) |
| SS05 late synergies cannot publish after a same-mode region context change | „late synergies cannot publish after a region change“ (dazu die Gegenprobe: im neuen Kontext erscheint die Antwort) |
| live SelectionState retains hidden offers … | Live-Augmente (**Ticket 56**), offen: `#live-mayhem` gibt es im Dioxus-Build noch nicht |

Die übrigen Fälle von `next/champs-detail.spec.js` sind neu: späte Empfehlung eines früheren Champions (`Ok` und `Err`), Moduswechsel verwirft die laufende Antwort (`Ok` und `Err`), Fehlerkarte mit Diagnose und Retry, Auto-Import nur per Klick mit Toast (Erfolg und LCU-Fehler; ohne Klick kein `import_runes`/`import_spells`), „Als Build speichern“ (gewählte Variante, `builds_v2` gelesen über den Mock-Speicher, zweites Speichern ersetzt), „Im Live-Tab nutzen“ und Overlay-Einstellungen (Subtab aktiv), Hide-Buttons nur im Bearbeitungsmodus plus Rückweg über die Schalter, Matchup-Karte, Escape schließt die offene Pro-Zeile (Fokus auf der Seite und im Suchfeld), Sprachwechsel (jede Markierung der Spalte gegen das exportierte Wörterbuch).

**Mutationsproben** (je eine Änderung, rot, danach zurückgesetzt)
1. Sequenzzähler: die Sequenzprüfungen der Kette entfernt → core 2 rot (Golden, Ketten-Fälle); die Kontextschlüssel-Prüfung in `pro_settled` entfernt (nur die Nummer zählt) → Spec „late ProBuilds cannot publish …“ rot (`Obsolete pro` erscheint).
2. Sichtbarkeitsregel: ProBuilds in den alternativen Modi sichtbar (`!alt` entfernt) → 9 von 145 Golden-Fällen (`render-aram-variants`, `render-mayhem-tiers-only`, `render-arena-offer-labels`, …) und `the_alternate_modes_swap_the_runes_for_the_variants` rot.
3. Runen-Board-Layout: das Sekundär-Board behält die Keystone-Reihe (`slots` statt `slots.get(1..)`) → 33 von 145 Golden-Fällen rot (`render-ahri-rift`, `render-runes-secondary-only`, …); Shard-Reihen vertauscht → 35 rot.
4. IPC: `null` beim Serialisieren übersprungen → 4 Roundtrip-Tests rot.
5. SSR: Titel des Hide-Buttons fest englisch → `ssr_translates_every_i18n_marked_text_and_attribute_for_each_language` rot.
6. Neuaufbau: die Keys der Ein-Element-Listen entfernt → `a_rebuild_gives_every_image_of_the_page_a_fresh_attempt` rot; nur das Kopf-Porträt zurück auf den einzelnen gekeyten Knoten (`FallbackImg { key: "{head_gen}" }`, der Stand vor der Korrektur) → rot („the rebuilt id="rec-champion-head" starts every image over“). Der einzelne gekeyte `SkillGrid` als Wurzel eines `match`-Arms blieb grün; die Liste steht trotzdem überall, damit keine Stelle von der Position im Template abhängt.

**Rot-Belege (Test zuerst):** Golden-Treiber und Payload-Tests standen vor den Modulen und waren rot, bis die Ports sie reproduzierten. `preview_item_db` rot (Fixture fehlt), dann geschrieben. Die Mayhem-Item-Tier-Specs waren rot, solange der Mock schmale Item-Zeilen lieferte (siehe Abweichung 2). Der Neuaufbau-Test ist gegen den früheren Stand des Kopfes (einzelner gekeyter Knoten) rot, siehe Mutationsprobe 6. Die Escape-Spec war gegen den Build vor der Änderung rot (`#rec-probuilds .pb-row.open`: erwartet 0, erhalten 1). Nach den drei neuen i18n-Schlüsseln war der i18n-Golden rot (`1023 vs 1020`) und wurde aus dem laufenden JS neu aufgenommen (`node tools/oracle/run.mjs`; nur `golden/i18n.json` wich ab, seine Stichprobe verschiebt sich mit der Schlüsselzahl).

**Abweichungen und Dateien außerhalb der Liste**
1. **Banner und Champ-Select (Ticket-54-Gebiet), minimal:** `#champ` nennt den Champion über `shell::banner_champion` (15 Golden-Fälle); `data/champion.rs` behandelt vom `champ-select`-Event nur, was Banner und Seite lesen (Sequenz-Guard, `active`, Analyse-Schlüssel, `currentChamp`, Wechsel in den Live-Tab, `match_active` bei einer Champion-Wahl während eines Champ Selects); das Draft-Board selbst bleibt Ticket 54. Dateien: `shell.rs`, `state.rs` (Event-Zweig, Gameflow, `lang_peek`), `data/champion.rs`, `topbar.rs`.
2. **Mock `get_item_db`:** `tools/preview/mock-bootstrap.js` liefert jetzt die Zeilen, die das Backend für die Preview-Dokumente liefert (`ui/tests/fixtures/item-db-preview-16.18.1.json`, geschrieben und geprüft von `crates/companion-core/tests/preview_item_db.rs` über `ItemDb::from_data_dragon` mit der CommunityDragon-Evidenz). Die schmalen Mock-Zeilen hatten keine Evidenz, daher galt kein Mayhem-/Arena-Item als belegt (`variant-unverified`), und die Legalitätsprüfung leerte die Abschnitte. Die alte UI ruft `get_item_db` nicht.
3. **Toast beim Auto-Import:** das Ticket verlangt Rückmeldung über den Toast; die alte UI loggt nur. Neue Schlüssel `import.sent`, `import.failed`, `import.incomplete` (en/de/es/ko) in `ui/i18n.js`, Export `crates/companion-core/assets/i18n.json` (1023 Schlüssel) und `golden/i18n.json`. Die Logzeilen bleiben wie im JS. Beide Commands gehen nur nach dem Klick und parallel raus; kein anderer Schreibweg zum Client, keine Vanguard-Datei angefasst.
4. **Escape schließt auch die Pro-Zeile der Champion-Seite:** `builds/escape.rs` und `app.rs` (Ticket 50) nehmen die offenen Zeilen beider Listen in Dokumentreihenfolge (`ProRows`, Champs vor Builds) und schließen die erste offene, wie `document.querySelector(".pb-row.open")`; derselbe Dokument-Listener über `document::eval`, beim Unmount entfernt.
5. **Positions-Tabs:** die alte UI markiert nach dem Rendern den Tab von `rec.position`, wenn `recPos` nicht AUTO ist; Rust markiert `rec_pos`. Unterschiedlich nur, wenn der Provider eine andere Lane liefert als angefragt.
6. **Kaputte Formen:** das JS wirft bei `runePages`, das keine Liste ist, oder `provenance: null`; diese Formen erreicht das Model nicht, weil `fetch_recommendations` gegen `RecommendationsPayload` geprüft wird (eine falsche Form wird zum Fehler der Kette). Die Orakel-Fälle dazu sind entfernt.
7. **Fehlertext:** wie `String(error)` im JS: eine abgelehnte Zeichenkette erscheint unverändert („provider down“), Meta- und Item-Fehler tragen das `Error: `-Präfix eines JS-Throws (Golden).
8. **ProBuilds-Details** nehmen den Katalog beim Aufbau der Zeilen (wie das JS beim Rendern) und behalten ihn.
9. **Test-Hooks des Web-Builds** (`web_hooks.rs`) sind Window-Globals für die Specs, keine Tastatur-Listener; die Spalte ist mit der Shell einmal gemountet, die Hooks werden nicht entfernt.
10. Weitere Dateien: `dom_tests.rs` (`listener_count` für den Neuaufbau-Test), `builds/mod.rs` und `data/builds.rs` (`dispatch` für die globale Schreibwarteschlange, Scope-Übergabe an den Builds-Tab), `builds/probuilds_card.rs` (`PRO_INITIAL_ROWS` aus dem Core), `image.rs` (`style` an `FallbackImg` für die Skill-Grid-Köpfe), `champs/mod.rs` und `champs/picker.rs` (Spalte einhängen, Lane/Rang/Schalter laden bzw. wenden die Sichtbarkeit an), `settings/app.rs` (Regionswechsel lädt die Seite neu). Keine neue Dependency.

**Offen bis Push**
- Desktop-Renderer (WebView2): die `document::eval`-Skripte der Spalte (Scrollen der Sprunganker mit `prefers-reduced-motion`, Toast, Klick auf den Overlay-Subtab, Escape-Listener mit beiden Listen, Bild-Retry) laufen dort noch ungesehen; belegt sind Virtual-Dom/SSR und der Web-Build in Chromium. Die Desktop-Shell hat noch das `StubBackend`; die Seite zeigt dort Fehler- und Ladekarten, bis der `InProcBackend` angeschlossen ist.
- `import_runes`/`import_spells` gegen einen echten League-Client (nur Mock belegt).

**Hinweis für den Orchestrator:** das task-observer-Protokoll lief nicht (Subagent; keine Log-Einträge).

CHANGELOG-Zeile: - **Champs-Tab, Detailseite (Ticket 52):** Die rechte Spalte des Champs-Tabs zeigt in der Dioxus-App die durchgehende Champion-Seite mit Sprungankern, Build-Varianten, Zaubern, Start- und Kern-Items, Runen-Board, Skill-Reihenfolge, ProBuilds (6/15) und Matchups; Auto-Import von Runen und Zaubern nur per Klick mit Rückmeldung im Toast, „Als Build speichern“, „Im Live-Tab nutzen“ und Overlay-Einstellungen wie in der alten UI. Die reine Logik liegt in `companion_core::rec_model` (146 Golden-Fälle aus dem laufenden JS), jede Lade-Kette verwirft späte Antworten eines ersetzten Champions, Modus oder einer Region (`Ok` wie `Err`). Gates: rust, win, next (207 Fälle), js grün.
