# 55 — Dioxus: Live-Tab, Live-Board und Customize-Drawer
Status: resolved
Blocked by: 54, 13
Phase: P5
Type: task

## Ziel
Im Spiel zeigt der Live-Tab Runen, Skill-Reihenfolge, Matchups, Next-Buy mit Komponenten, Spells, Power-Spikes und die Mayhem-Karte; der Customize-Drawer ordnet und versteckt Widgets wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/index.html` (`#live-rec`, `#live-empty`, `#customize-drawer`)
- `ui/main.js` (Listener `live` um `:5811` und `:5951`; `grep -n "live-runes\|live-skills\|live-matchups\|next-row\|next-components\|next-then\|live-spells\|live-power\|live-mayhem\|liveLayout\|liveHidden\|customize\|drawer-widgets\|augment-picks" ui/main.js`)
- `crates/companion-core/src/{build,layout}.rs`
- Tests: `ui/tests/customize.test.mjs`, Szenarien `ingame-*` in `tests/preview/preview.spec.js`

## Ändere/Erzeuge
- `crates/companion-ipc/src/payloads.rs` (was vom `live`-Payload noch fehlt)
- `crates/companion-app/src/live/board/{mod,runes,skills,matchups,next_buy,spells,power,mayhem}.rs`, `src/live/customize.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Der `live`-Stream (1 s) aktualisiert nur Signale, deren Wert sich ändert, damit das Board nicht jede Sekunde neu aufbaut.
2. Next-Buy über `companion_core::build` (gleiche Funktionen wie das Overlay-Panel); Goldfortschritt als `transform: scaleX()` wie im CSS vorgesehen.
3. Customize-Drawer: Reihenfolge per Drag und Tastatur, Verstecken, Zurücksetzen; Persistenz in `liveLayout_v1`, `liveHidden_v1` über `companion_core::layout`.
4. Mayhem-Karte: gewählte Augments aus `augment-picks` und Tiers.
5. Leerzustand `#live-empty` mit den zwei Sprungknöpfen.
6. Übergabe aus dem Review von Ticket 49: der Lebenszyklus des `live`-Handlers, den die Overlay-Vorschau mitliest, muss in den gemeinsamen Zustand schreiben (Naht im Answer von Ticket 49): `LolData.setCurrentChamp({ id, name })` aus dem Snapshot vor dem Goldziel (`ui/main.js:5844`), `skips_v1` beim Betreten eines Matches leeren (`:5830–5831`), gekaufte Rezeptbäume anrechnen und `flexTarget_v1`/`targetMode_v1` beim Kauf des manuellen Ziels zurücksetzen (`:5852–5866`). Tests über echte `live`-Events: anderer Live-Champion als der gespeicherte Pick, Skips aus dem Vormatch, Kauf des manuellen Ziels.

## Orakel
`ingame-*`-Fälle im Paritäts-Manifest; Unit-Tests für das Layout. Mutationsprobe an der Persistenz der Reihenfolge.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für `customize.test.mjs`; eingetragene Spec-Fälle grün.
- Commit `feat(app): add the live board and the customize drawer`.

## Grenzen
Keine Werte, die die Live-Client-API nicht liefert (DECISIONS D-04).

## Answer

**Ergebnis:** Im Spiel zeigt der Live-Tab Runen, Skill-Reihenfolge, Matchups, Next-Buy mit Komponenten und `scaleX`-Goldbalken, Spells, Power-Spikes und die Mayhem-Karte. Der Customize-Drawer ordnet und versteckt Widgets; Reihenfolge und Verstecke bleiben in `liveLayout_v1` und `liveHidden_v1`. Der `live`-Listener schreibt Champion, Skips und das manuelle Ziel in den gemeinsamen Zustand, bevor das Goldziel rechnet.

**Schritte**
1. Der 1-s-Stream schreibt `owned_items` nur bei geänderter Inventur (`state.rs`). Matchups zeichnen nur bei neuer Signatur (`syn`, Rolle, Sprache, Tier). Runen, Skills, Spells und Power-Spikes hängen an der Empfehlung, nicht am Tick; Gold und Hosts folgen dem Snapshot, weil sich Gold und Zeit jede Sekunde ändern.
2. Next-Buy über `companion_core::build` (dieselben Funktionen wie das Overlay). Fortschritt als `transform: scaleX()`.
3. Drawer: Drag, Tastatur, Verstecken, Zurücksetzen, Undo-Toast. Persistenz über `companion_core::layout`-Keys in `live_board::dashboard`.
4. Mayhem-Karte aus `augment-picks` und Tiers, nur Picks des beobachteten Spiels.
5. `#live-empty` mit Sprung zu Champions und Builds.
6. Echte `live`-Events: laufender Champion ersetzt den gespeicherten Pick vor dem Goldziel, Matchbeginn leert `skips_v1`, Kauf des manuellen Ziels (auch über den Rezeptbaum) setzt `flexTarget_v1`/`targetMode_v1` zurück.

**Zuordnung `ui/tests/customize.test.mjs`** (zwei statische Fälle, Zeilen 251 und 331; kein dritter)
| Alter Fall | Neu |
|---|---|
| „Customize-Zyklus öffnet, versteckt, fügt zurück, sortiert, schließt und setzt zurück“ (`:251`) | Golden `customize-open-hide-restore-close`, `customize-keyboard-moves`, `customize-drag-across-columns`, `customize-reset-from-the-settings`; SSR `the_live_board_renders_the_dom_of_the_old_page_after_every_step`; Playwright `customize opens, hides, restores, moves by keyboard and closes with the focus given back` |
| „Customize initialisiert Handler idempotent und referenziert keine tote populateLayout-Funktion“ (`:331`) | prüft JS-Quelltext (`populateLayout`, eine `setupDashboard`, kein `const customizeBtn`). Entfällt mit `ui/*.js`. Die Brücke installiert sich je Mount und gibt ihre Listener frei (`bridges::tests`). |

**Zuordnung `ingame-*` in `tests/preview/preview.spec.js`**
| Alter Fall | Neu |
|---|---|
| „in-game Jinx fixture renders the live tab in the tight Terminal look“ (`ingame-jinx`, Manifest) | `next/live.spec.js` „the running game fills the board…“ plus der registrierte Preview-Fall |
| „live augment offers require a positive matching current game identity“ (`ingame-augment-choice`, Manifest) | Golden `the_mayhem_card_takes_only_the_picks_of_the_game_it_observed`; Playwright-Fall bleibt im Manifest |
| „live retains hidden augment choices…“, beide EOG-Fälle, „continuous live connection…“, „EOG never substitutes…“ (`ingame-aram-mayhem`, Manifest) | Mayhem-Golden und die registrierten Preview-Fälle; keine Abschwächung |
| „overlay fixtures render visible, gold-short, full-build, and hidden states“ (`ingame-gold-short`, `ingame-full-build`) | Overlay-Fenster, nicht das Live-Board. Unverändert in den Overlay-Tickets |
| „augment tiers sit inside three detected cards…“, „three readable augment badges…“ (`ingame-augment-choice` auf `overlay.html`) | Overlay-Badges (Ticket 37), nicht dieses Board |

**Mutationsprobe** (rot, danach `cmp` byte-gleich)
- Stelle: `dashboard.rs` `save()`, DOM-Reihenfolge durch `LAYOUT_DEFAULT` ersetzt.
- Rot: `the_live_board_reproduces_the_old_page_after_every_step`, `customize-keyboard-moves 2:click: storage writes` (`liveLayout_v1` blieb die Default-Reihenfolge, Golden erwartete `live-power-card` vor `live-spells-card`).
- Zurück: Kopie vor der Probe, `cp` zurück, `cmp` ohne Ausgabe (`BYTE_EQUAL`).

**Toast (J1)**
`showDashboardToast` schreibt den Text in der Sprache des Augenblicks und setzt `data-i18n`; ein Sprachwechsel zieht den Text nach. Der gemeinsame Slot ersetzt die alte `document::eval`-Füllung. `lang` am Aufruf wird nicht mehr gebraucht, die Signatur bleibt, damit die Aufrufer in Builds und Champs unverändert bleiben. Fehlt der App-Kontext, passiert nichts — dieselbe Stelle wie `if (!host) return` in `ui/main.js:3599`. Im gemounteten Shell ist der Kontext da. Abweichung: der Toast lebt im Signal statt im einmaligen Skript, damit Undo und Sprachwechsel denselben Slot treffen.

**Weitere Dateien**
`toast.rs`, `builds/mod.rs` (ein Slot für Builds- und Layout-Toasts), `champs/detail/{matchups,skills}.rs` (Sichtbarkeit für die Live-Karten), `overlay/augments.rs` (`expiry()` für die Mayhem-Karte), `tests/common/dom_lines.rs` (SSR-Zeilen). Keine neue Dependency.

**Offen bis Push**
- WebView2: Drag, Fokus nach Tastatur-Umordnung und der 5-s-Toast sind nur im Web-Build belegt.
- Item-Katalog aus Ticket 67: die Live-Empfehlung wartet auf `StaticData`, sobald 67 gemergt ist. Kein zweiter Adapter hier.

**Next:** `/tmp/t55-gate-next.log`, `EXIT=0`; **337/337**.

**JavaScript:** `/tmp/t55-gate-js.log`, `EXIT=0`; **720/720** plus `oracle:check`.

**Formatierung und Rust:** `/tmp/t55-gate-fmt.log` und `/tmp/t55-gate-rust.log`, jeweils `EXIT=0`; Rust **2546/0**.

**Windows-Cross-Clippy:** `/tmp/t55-gate-win.log`, `EXIT=0`. Das prüft die Windows-Laufzeit nicht.

**Orchestrator-Stichprobe:** `PLAYWRIGHT_NEXT=1`, Port 5255, `--project=next:next/live.spec.js`, **10/10**, `EXIT=0` (`/tmp/t55-live-sample.log`). Das ist keine vollständige Gate-Abnahme.

**Letzte Fix-Runde (Advisor, Befunde 2, 4 und 5; keine weitere Review-Runde):** Gleiche Mayhem-Picks erhöhen `rows_epoch` nicht (`picked` vergleicht die Zeilen vor dem Erhöhen, `renders` zählt weiter). `affordable` steckt nicht mehr in der Komponenten- und Then-Identität. Speichern ohne Favorit zeigt das Ziel des gespeicherten Builds schon vor dem nächsten `live`-Tick (`tests/preview/next/live.spec.js`, Szenario `ingame-jinx`). Commit `678badb`. Die Gates davor (`/tmp/t55-gate-{rust,win,js,next}.log`) gelten für `ea48137`, nicht für diesen Commit; die Abnahme folgt.

**Abweichung nach Review-Runde 3 (Advisor Opus, `accept-documented`):** Der Tick vergleicht vor und nach dem Lauf, was ein Leser malt. `Inputs::of` legt dabei eine Kopie von `last_rec` an, und `panel_paint`/`next_paint` bilden zwei Format-Strings. Das bleibt so: jeder echte Tick bewegt `hosts.time`, und der Host klont das Board beim Aufwecken ohnehin. Die Erkennung in jeden Mutator zu ziehen wäre ein Umbau ohne weitere Review-Runde. `panel_paint` vergleicht `spells` nur über die Länge und `rec` nur über das Vorhandensein. `rec` wird nicht gezeichnet. Eine Spell-Änderung, bei der sonst alles gleich bleibt, erscheint erst mit dem nächsten Tick, der die Uhr bewegt. Das ist keine exakte Erkennung.

**Item-Warte nach dem Merge von 67:** Die Live-Empfehlung ruft vor dem Malen `load_items().await` (`ui/main.js:1469`). Eine ersetzte Folge reiht sich nicht ein. Beide Tests grün in `/tmp/t55-item-wait5.log` (`APP_EXIT=0`). Ohne den Await fallen beide an „the joined item load is still held“ (`/tmp/t55-item-wait-mut2.log`, `APP_EXIT=101`); die Quelle ist danach bytegleich zurück.

CHANGELOG-Zeile: - **Live-Tab, Live-Board (Ticket 55):** Im Spiel zeigt der Live-Tab der Dioxus-App Runen, Skill-Reihenfolge, Matchups, Next-Buy mit Komponenten und Goldbalken, Spells, Power-Spikes und die Mayhem-Karte; ohne Spiel die zwei Sprungknöpfe. Der Customize-Drawer ordnet die Karten per Ziehen und Tastatur, versteckt sie und setzt sie zurück; Reihenfolge und Verstecke bleiben in `liveLayout_v1` und `liveHidden_v1`, der Toast bietet ein Undo. Der `live`-Listener schreibt den laufenden Champion, leert die Skips des letzten Matches und setzt ein gekauftes manuelles Ziel zurück, bevor das Goldziel rechnet. Die reine Logik liegt in `companion_core::live_board` (Golden aus dem laufenden JS); gleiche Werte bauen die Karten nicht jede Sekunde neu.

