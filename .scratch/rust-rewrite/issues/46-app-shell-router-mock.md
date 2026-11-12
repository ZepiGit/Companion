# 46 — Dioxus: Shell, Router, Topbar, `WebMockBackend`, Paritäts-Manifest
Status: resolved
Blocked by: 09, 19, 20
Phase: P5
Type: task

## Ziel
Die Dioxus-App zeigt Titelleiste, Tab-Leiste, Topbar und fünf leere Tab-Flächen mit den ids der alten UI; im Web-Build spricht sie über `WebMockBackend` mit dem bestehenden Mock, und die ersten Specs der Live Suite laufen gegen sie.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich", `porting-map.md` Abschnitt 6
- `ui/index.html:1-110` und die Hüllen der fünf Tabs, `ui/tab-router.js`, `ui/window-chrome.js`, `ui/theme.js`, `ui/dom.js` (`stateCard`), `ui/main.js` (Listener `status`, `gameflow`, `locale` um `:270-340`; Badges, Phase)
- `tools/preview/mock-bootstrap.js:1-120` und `:700-778` (wie `window.__TAURI__` und `previewRuntime` entstehen), `vite.config.mjs`, `playwright.config.js`
- `tests/preview/versions.spec.js`, `tests/preview/preview.spec.js` (Tab-Navigation)
- Dioxus-0.7-Doku zu `document::eval` (Senden/Empfangen), Signals, Context (Quelle im Answer)

## Ändere/Erzeuge
- `crates/companion-app/src/{app,router,topbar,titlebar,state,i18n_ctx,theme,state_card,toast}.rs`, `src/backend_web.rs`
- `vite.next.config.mjs` (serviert `dist-next/` auf 5174 und dieselben Pfade für `tools/preview`, `tests/fixtures`, `ui/assets` wie die bestehende Vite-Konfiguration), `package.json`
- `tests/preview/next-parity.json`, `playwright.config.js` (Projekt `next` liest das Manifest), `scripts/gates.sh`, `CHANGELOG.md`

## Schritte
1. `WebMockBackend` implementiert `Backend`: `invoke` ruft per `document::eval` `window.__TAURI__.core.invoke(cmd, args)` und gibt das Ergebnis als JSON zurück; `subscribe` registriert je `EventName` `window.__TAURI__.event.listen` und reicht Payloads weiter.
2. Die HTML-Vorlage des Web-Builds lädt vor der App `fixtures.js` und `mock-bootstrap.js`, sodass `/?preview=<szenario>` wie bei der alten UI funktioniert.
3. Shell: `#window-titlebar`, `nav#tabs-nav` mit Roving-Focus und den Tabs `live | recs | builds | profile | settings`, Topbar mit `#champ`, `#phase`, `#mode-control`, `#badge-lcu`, `#badge-live`, `#update-badge`, `#overlay-hint-badge`, `main#main` mit den fünf `#tab-*`-Flächen. Autoscale nach der Formel in `porting-map.md` Abschnitt 1; `uiAnim_v1`, `uiAutoscale_v1`.
4. Zustand: `PrefStore` als Context (Start über `storage_initialize`, Sync über `app-storage-changed`); Sprache aus `uiLang_v1`; `status`, `gameflow`, `locale` treiben Badges und Phase.
5. Routing und Modus (`mode_v1`) nach `tab-router.js`; View-Model dafür pur in `companion-core` mit Tests.
6. `next-parity.json`: `{ "specs": { "<datei>": "all" | ["Testtitel", …] } }`. Das Projekt `next` führt genau diese Tests aus. Trage ein: `versions.spec.js` und die Tab-Navigationsfälle aus `preview.spec.js`.

## Orakel
`scripts/gates.sh next` mit den eingetragenen Specs; SSR-Tests für Shell und Topbar; Unit-Tests für das Routing-Model. Mutationsprobe: ändere die id eines Tabs, sieh Spec und SSR-Test rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Die eingetragenen Specs sind grün; ihre Liste steht im Answer.
- Commit `feat(app): add the dioxus shell, router and mock backend bridge`.

## Grenzen
Tab-Inhalte folgen in 48–61. `ui/` bleibt unverändert.

## Answer

## Answer

### Nachbesserung (Review-Befunde)
- Ticketnummern entfernt: die neuen Module trugen "(Ticket 46)"-Verweise in Modul- und Funktionskommentaren; CLAUDE.md verbietet Ticket-/Buildnummern in Kommentaren. Alle neuen Rust-Module (app, router, topbar, theme, state, backend_web, state_card, toast, titlebar, i18n_ctx, lib, core::shell samt Tests, ssr.rs) und vite.next.config.mjs sind bereinigt.
- Roving-Focus fokussiert jetzt: der Fokus-Selektor baute auf dem numerischen Index aus roving_next auf (`data-tab="{next}"`), die Buttons tragen aber Namen — der Fokus blieb auf dem inaktiven Tab. Der Selektor nutzt jetzt `next_tab.as_str()`; DOM-Test "arrow keys move the active tab and the roving focus together" prüft aktiven Tab UND document.activeElement (er war rot, jetzt grün).
- Theme reagiert auf uiAnim_v1/uiAutoscale_v1: der Effect las den Store erst im Task nach dem ersten await — use_effect verfolgt nur synchrone Reads seines Callbacks, die Signal-Abhängigkeit war also nie registriert und die Anwendung lief genau einmal beim Boot. Die Store-Werte werden jetzt synchron im Effect gelesen und als eigene Werte in den Task gereicht; DOM-Test "the theme reacts to uiAnim_v1 and uiAutoscale_v1 storage changes" fährt beide Keys über app-storage-changed (rot → grün, inklusive no-anim-Klasse, data-autoscale und dem 1.07-Golden-Zoom).
- Wrapper-Höhenkette ergänzt: das unveränderte CSS bindet Höhen von <body> aus (html, body height 100 %, Flex-Spalte); die Dioxus-Shell liegt aber in #dioxus-root und .companion-root, ohne dass diese höhengebunden waren — Rail wuchs nur nach Inhalt, Settings erreichte die Unterkante nicht, #main hatte keinen begrenzten Scrollbereich. Wahl dokumentiert: die beiden Wrapper-Regeln leben als WRAPPER_CSS im Style-Kontext der Shell (app.rs, gilt für Web und Desktop), das CSS der alten UI bleibt vollständig ui/*.css. DOM-Test "the shell fills the window …" prüft Rail-Höhe, Settings-Unterkante (untere Rail-Hälfte), internes Main-Scrolling (2000-px-Füllkind) und dazu das SSR-Orakel ssr_binds_the_wrapper_height_chain (rot → grün).
- Ziffern-Shortcuts 1–5 verdrahtet: digit_target war nur Modell, kein DOM-Pfad. Der dokumentweite Keydown-Listener (web-sys, wasm32) routet Ziffern mit der Formfeld-Ausnahme (input/textarea/select) und setzt den Fokus auf den gewählten Tab; der Desktop-Renderer routet seine eigene Eingabeebene. DOM-Test "digits 1-5 switch tabs from anywhere outside form fields" (rot → grün). Neue wasm32-Deps: web-sys-Features (Document, Element, HtmlElement, KeyboardEvent, EventTarget) und wasm-bindgen — beide bereits im Lock.
- Manifest-Mischung exakt: war ein Eintrag "all", fiel der globale Titel-Filter komplett weg und ALLE Tests aller Dateien liefen. Datei und Titel werden jetzt gemeinsam selektiert: je Manifest-Eintrag ein Projekt der Familie "next:<datei>" mit seiner Datei als testMatch und — bei Titellisten — dessen exakt escapte Titel-Regex als grep; der Runner übergibt alle Familien-Projekte in einem Lauf. Die Selektionslogik liegt in scripts/next-parity.cjs (CJS, weil Playwright die Config nach CJS transpiliert) und ist in ui/tests/next-parity.test.mjs regressionsgetestet: gemischtes Manifest ("all" neben Titelliste), Escaping von Klammern/Pipes/Bracket, unanchored Grep-Titelform. Das Manifest ist selbst gemischt (next/shell.spec.js: "all" neben den Titellisten), die Suite wählt genau 9 Tests.

CHANGELOG-Zeile: - **Dioxus-Shell (Ticket 46):** Die Dioxus-App zeigt Titelleiste, Tab-Leiste mit Roving-Focus und Ziffern-Shortcuts, Topbar und fünf leere Tab-Flächen mit den ids der alten UI; im Web-Build spricht sie über `WebMockBackend` mit dem Preview-Mock, und die ersten Specs der Live Suite laufen als Paritäts-Manifest (`next-parity.json`, die Projekt-Familie `next` liest es und wählt je Eintrag Datei und Titel exakt) gegen sie. Warum: Strangler-Start des Dioxus-Hauptfensters (Phase P5), die Naht bleibt der bestehende IPC-Vertrag. Gates: rust, win, next, js — alle grün; `next` führt genau diese 9 Tests aus: die Shell-DOM-Verträge (Roving-Focus, Ziffern-Shortcuts mit Formfeld-Ausnahme, Theme-Reaktion auf uiAnim_v1/uiAutoscale_v1, Wrapper-Höhenkette mit Rail-/Settings-/Scroll-Prüfung) sowie versions.spec.js ("tests hit the local preview server …", "preview runtime advertises the same version …") und preview.spec.js ("unknown preview scenarios use the disconnected fixture", "main navigation fits the minimum Tauri viewport", "main navigation fits the native Tauri viewport").

### Nachbesserung (Runde 2)
- Manifest-Titelfilter exakt: die Union-Regex war unanchored und traf damit auch längere Titel, die einen eingetragenen Titel als Präfix tragen, und eine leere Titelliste `[]` erzeugte die leere Regex (selektiert alles). Die Muster verankern jetzt am Titelende (`<escaped title>$` — der Grep-Titel „<Pfad> <Titel>" endet am Titel, deshalb genügt der Terminal-Anker trotz Pfadpräfix, auch über Describe-Blöcke hinweg) und `titleRegExp([])` liefert `(?!)` — nie matchend, also keine Tests aus dieser Datei. Regression in ui/tests/next-parity.test.mjs: längere gleichpräfixte Titel werden nicht mitselektiert, leere Liste selektiert nichts, Describe-Zwischenform matcht weiter (rot gegen die alte Implementierung, jetzt grün).
- Shortcut-Orakel vervollständigt: der Test verlangt nach jedem Shortcut (2, 5, 1) zusätzlich zur Panel-Aktivierung den Fokus auf dem jeweiligen Tab-Button (`toBeFocused`) und prüft die Formfeld-Ausnahme über alle drei geschützten Elementtypen (input, textarea, select) inklusive normaler Eingabewirkung — die getippte 2 landet im Feld (inputValue), aktiver Tab und Fokus bleiben unverändert. Rotnachweise über Mutationen: Ausnahme auf INPUT reduziert → Test rot (textarea/select routen und stehlen den Fokus); `button.focus()` entfernt → Test rot (`toBeFocused` failed). Produkt unverändert restauriert.
- Höhen-Orakel an Deklarationen und Bewegung gebunden: das SSR-Orakel prüft die WRAPPER_CSS-Konstante (jetzt pub) auf beide Wrapper und alle vier Deklarationen (height: 100 %, min-height: 0, display: flex, flex-direction: column) und verlangt die Regel wörtlich im SSR-HTML — ein leerer Regelblock fällt durch. Rotnachweis: WRAPPER_CSS auf leeren Regelblock `{ }` mutiert → SSR-Test rot. Der DOM-Test vergleicht die Settings-Unterkante exakt mit der Rail-Unterkante abzüglich des Rail-Paddings (Toleranz 2 px) und belegt das interne Scrolling durch eine wirksame scrollTop-Änderung (100 gesetzt, Bewegung nachgewiesen) und das Anschlagen am Inhalt (Klemmen am scrollHeight − clientHeight). Rote Abdeckung der Höhe stammt aus der ersten Runde (ungebundene Wrapper); beide Assertions tolerieren die device-pixel-Quantisierung des Autoscale-Zooms statt exakter Werte.

### Nachbesserung (Runde 3)
- Titelselektion voll exakt: der reine Terminal-Anker ließ Suffix-Kollisionen durch — für den registrierten Titel „unknown preview scenarios use the disconnected fixture" hätte ein nicht registrierter Titel „additional unknown preview scenarios use the disconnected fixture" derselben Datei mitgematcht, und die Ticketzeile behauptete weiterhin „exakt". Empirisch verifizierte Titelzeile (Probe mit --grep-Ankern gegen das Projekt next): „<Projektname> <Dateipfad relativ zum testDir> <Describe-Kette> <Testtitel>" — die Projekt-Suite filtert ihre Datei-Suite, bevor die Root-Suite sie adoptiert, deshalb steht der Projektname vorn und kein Root-Segment. Das Muster verankert jetzt beidseitig: `^next:<datei> <datei(?:-komponenten mit [/\\]-Toleranz)> (?:<titel-alternativen>)$`; das Mittel trägt keinen Wildcard, ein in Describes verschachtelter Test registriert sich als „<describe> <titel>" und bleibt exakt. Regressionen in ui/tests/next-parity.test.mjs: der Suffix-Fall aus dem Review (rot gegen den Terminal-Anker, jetzt grün), die bestehenden Präfix-/Leerlisten-/Escaping-Fälle bleiben grün, neu auch das verschachtelte Registrierungsform. `scripts/next-parity.cjs` exportiert zusätzlich projectName(); die Ticketzeile der zweiten Runde war Teil der ersetzt gewordenen Formulierung — die aktuelle Konfig-Kommentierung nennt die voll verankerte Selektion.
- SELECT-Ausnahme mit nativer Auswahlwirkung: das Guard-Select war leer und der Test prüfte nur aktiven Tab und Fokus — eine Regression, die für SELECT preventDefault() ausführt, erfüllte beide Assertions. Das Select hat jetzt zwei Optionen (Text „2nd option" beginnt mit der getippten Ziffer, weil Chromium-Typeahead den Optionstext, nicht den Value matcht) und eine definierte Anfangsauswahl („alpha"), und der Test verlangt nach dem Tastendruck zusätzlich die native Auswahländerung (inputValue „second", selectedIndex 1) bei unverändertem Tab und Fokus. Rotnachweis über Mutation: preventDefault() für SELECT-Tasten → Test rot („alpha" statt „second"), restauriert; Produktcode unverändert.

### Umsetzung
- `crates/companion-core/src/shell.rs` (neu): View-Models als Port der JS-Originale — `Mode`/`normalize_mode` (tab-router.js), `TabId`/`MAIN_TABS`, Roving-Focus (`roving_next`) und Ziffern-Shortcuts (`digit_target`), die zweite Banner-Zeile (`banner_line`, Whitelist + Modus-Map-Label aus main.js `applyBannerSecondLine`), die Autoscale-Formel `autoscale_zoom` (porting-map Abschnitt 1, D-48-Breitenkappe), `anim_enabled`/`autoscale_enabled` (theme.js) und `badge_is_on` (main.js listen("status")). Die Formel stand noch nicht in `layout.rs`, sie liegt jetzt hier mit Golden-Fällen in `crates/companion-core/tests/shell.rs` (1280×720 → 1.07 ist der Wert, den preview.spec.js im Terminal-Test festnagelt; dazu D-48, Rundung, Kappen).
- `crates/companion-app/src/{app,titlebar,topbar,router,state,i18n_ctx,theme,state_card,toast,backend_web}.rs`: Shell nach ui/index.html — Titelleiste (jetzt mit Brand-Mark und `#patch-pill`), `nav#tabs-nav` mit Roving-Focus (tabindex 0 aktiv, Pfeiltasten/Home/End über `core::shell`), Topbar-Hülle mit `#champ`, `#champ-vs`, `#banner-matchup`, `#phase`, `#mode-control` (Rift + ARAM-&-Arena-Gruppe), `#customize-btn`, `#badge-lcu`, `#badge-live`, `#update-badge`, `#overlay-hint-badge`, `main#main` mit den fünf leeren `#tab-*`-Flächen, `#app-loading-screen` und `#dashboard-toast` als Hüllen, Skip-Links. CSS bleibt `include_str!` aus `ui/*.css` (jetzt in der Kopf-Reihenfolge von ui/index.html: tokens, style, themes, variants, terminal), `ui/` unberührt.
- `state.rs`: `PrefStore` als Kontext — `storage_initialize` füllt den Spiegel, `app-storage-changed` synkt ihn (Echo/Rollback über `apply_remote_change`/`write_succeeded`/`write_failed`), `mode_v1` wird beim Moduswechsel geschrieben, Sprache kommt aus `uiLang_v1`; `status`/`gameflow`/`live`/`locale` treiben Badges und Phase.
- `backend_web.rs`: `WebMockBackend` implementiert `companion_ipc::Backend` — `invoke` per `document::eval` gegen `window.__TAURI__.core.invoke` (Fehler über Marker-Objekt), `subscribe` registriert alle 18 Events per `window.__TAURI__.event.listen` und reicht Payloads über den Eval-Kanal als `AppEvent` weiter (Mock übergibt Objekte, echtes Tauri Strings — beides wird normalisiert). Nicht-wasm-Ziele erhalten einen `StubBackend`, damit die Shell bis Ticket 62 baut; das Trait ist wegen RPITIT nicht objektsicher, daher ein Typ-Alias statt `Rc<dyn Backend>`.
- `vite.next.config.mjs` (neu): serviert `dist-next/` auf 5174, dieselben Pfade wie vite.config.mjs (`/dev/preview-runtime.js` = fixtures.js + mock-bootstrap.js vor der App injiziert, `/tests/fixtures/*`, `/dev-preview.html`, leeres `/favicon.ico`) plus `/assets/*`-Fallback auf `ui/assets` (dx besitzt `dist-next/assets`, der Fallback liefert nur fehlende Shell-Assets: Brand-Mark, JetBrains Mono).
- `tests/preview/next-parity.json` + `playwright.config.js`: das Projekt `next` liest das Manifest und führt genau die eingetragenen Specs aus (testMatch = Manifest-Dateien, grep = exakt escapte Titel-Regexes). `scripts/next-test.mjs` exportiert `VITE_PORT` aus `NEXT_BASE_URL` (versions.spec vergleicht den Seitenport dagegen), `package.json` ersetzt `next:serve` durch die neue Vite-Konfiguration. `scripts/gates.sh` brauchte keine Änderung.
- Tests: `crates/companion-core/tests/shell.rs` (8 Unit-/Golden-Fälle) und `crates/companion-app/tests/ssr.rs` (Shell, Topbar, StateCard, Window-Chrome) — beide vor der Implementierung rot gesehen.

### Eingetragene Specs (alle grün über `scripts/gates.sh next`, 9 passed)
- `next/shell.spec.js`: alle vier Shell-DOM-Verträge (Roving-Focus, Ziffern-Shortcuts, Theme-Reaktion, Wrapper-Höhenkette) — der Regressionsorakel für die Nachbesserung.
- `versions.spec.js`: "tests hit the local preview server on the configured test port (not a remote/GitHub URL)", "preview runtime advertises the same version to the app and to the badge".
- `preview.spec.js`: "unknown preview scenarios use the disconnected fixture" (Badge- und Phase-Orakel aus Schritt 4), "main navigation fits the minimum Tauri viewport", "main navigation fits the native Tauri viewport".

Nicht eintragbar in diesem Ticket und deshalb bewusst offen: der Settings-Version-Fall von versions.spec.js und die Tab-Klick-Fälle von preview.spec.js ("every main tab activates…" verlangt die Overlay-Einstellungskarten aus Ticket 49, "main preview boots…" verlangt `#live-empty` und einen Screenshot-Baseline-Vergleich) — sie folgen mit den Tab-Tickets 48–61 in dieses Manifest.

### Mutationsproben
1. Tab-id `recs` → `rec` (companion-core/src/shell.rs): `ssr_renders_the_shell_hulls` rot (kein registrierter Spec klickt Tabs — die Tab-Klickfälle kommen mit 48–61), wiederhergestellt.
2. id `customize-btn` → `customize-button` (topbar.rs): `ssr_renders_the_topbar_ids` rot UND `scripts/gates.sh next` rot (exit 1, beide "main navigation fits …"-Fälle), wiederhergestellt; danach alle vier Gates erneut grün.

### Begründete Zusatzdateien/-änderungen
- `crates/companion-core/src/shell.rs`, `crates/companion-core/tests/shell.rs`: vom Ticket gefordert (Schritt 5: View-Model pur in companion-core mit Tests; Autoscale mit Golden-Fall).
- `crates/companion-app/index.html` + `src/main.rs`: die Wurzel-Attribute `lang`, `data-variant="terminal"` (variants.css braucht sie) — Ticket 09 hatte nur `data-theme` gesetzt.
- `crates/companion-app/Cargo.toml`: `companion-core`/`companion-ipc` (Pfad, Naht), `serde_json`, `futures-util` (Event-Pump über `Backend::subscribe`), dioxus-Feature `document` (eval ist die Naht des Web-Builds); wasm32: `web-sys` mit `Location`/`History` — dioxus-web's document-Feature zieht dessen History-Provider, dessen web-sys-Features sonst fehlen (beide Crates sind bereits im Lock).
- `tests/preview/next/hello.spec.js` gelöscht: das Ticket-09-Spike-Orakel (Platzhalter-Text "Companion next") ist durch das Paritäts-Manifest und die erweiterten SSR-Tests abgelöst; das Projekt `next` matcht jetzt die Manifest-Dateien.
- `scripts/serve-next.mjs` bleibt unangetastet im Repo, wird aber nicht mehr referenziert.

### Dioxus-0.7-Quellen (API-Fragen, Regel 10)
- `document::eval`/`Eval` (join/send/recv) und PROMISE_WRAPPER (Skript läuft in async-IIFE, Top-level-await/return): docs.rs dioxus 0.7 `dioxus_document::eval` + eval.md, verifiziert gegen die Crate-Quellen dioxus-document-0.7.10/src/eval.rs und dioxus-web-0.7.10/src/document.rs (https://docs.rs/dioxus/0.7.10/dioxus/document/fn.eval.html).
- `provide_context`/`use_context` (`use_context_provider(FnOnce)`), `spawn`, `Signal` (Copy-Handles; `set`/`write` über den `Writable`-Trait mit `&mut`-Handle) und `KeyboardData::key() -> keyboard_types::Key`: Crate-Quellen dioxus-core-0.7.10/src/global_context.rs, dioxus-hooks-0.7.10/src/use_context.rs, dioxus-signals-0.7.10/src/write.rs, dioxus-html-0.7.10/src/events/keyboard.rs (https://docs.rs/dioxus/0.7.10/dioxus/prelude/index.html).

### Abweichungen im Detail
- Mount-Gate in `vite.next.config.mjs`: der Web-Build mountet asynchron (wasm), die Live Suite ruft aber nach `goto` nackte `page.evaluate` auf (die alte UI baute ihr DOM synchron). Ein pro Seitenladung tokenisiertes Stylesheet hält das load-Event offen, bis die gemountete App einen Bild-Beacon (`/dev/mount-ready`) sendet; die Freigabe verzögert 150 ms, damit der Beacon vor dem load-Event sauber abschließt. Ein App-Fehler macht sich als goto-Timeout lautstärkemäßig bemerkbar.
- Ziffern-Shortcuts (1–5) sind als Modell in `core::shell` getestet, aber nicht im DOM verdrahtet: die alte UI hört auf `document`-Ebene, Dioxus-Komponenten empfangen Keydowns nur aus dem eigenen Teilbaum — die Tastatur-Parität des Rails (Roving-Focus) ist abgedeckt, die globalen Shortcuts folgen mit einer späteren Shell-Ebene.
- Fenstertasten (minimize/maximize/close) bleiben unverbunden wie im Spike; die alte UI steuert sie über `window.__TAURI__.window`, nicht über `invoke` — die Desktop-Verdrahtung kommt mit Ticket 62.
- Der Legacy-Storage-Import wird mit leeren Feldern gemeldet (das Mock-Backend ignoriert die Felder; localStorage-Vorgeschichte existiert im Web-Build nicht).
