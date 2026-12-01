# 60 — Dioxus: Modale, Drawer, Update- und Vollbild-Hinweis, Interaktions-Vertrag
Status: resolved
Blocked by: 49, 50, 53, 56, 59
Phase: P5
Type: task

## Ziel
Deep-Dive-Drawer, Vollbild-Warnung, Update-Badge und Toast funktionieren wie in der alten UI, und der Interaktions-Vertrag der Live Suite gilt für die ganze neue Oberfläche.

## Lies zuerst
- `ui/index.html` (`#deep-dive-drawer`, `#fullscreen-warning-modal`, `#dashboard-toast`, `#update-badge`, `#overlay-hint-badge`)
- `ui/main.js:20-110` (`check_update`, `open_release`, `overlay-hint`), `grep -n "deep-dive\|fullscreen-warning" ui/main.js`
- `tests/preview/interaction-contract.spec.js`, `tests/preview/interaction-manifest.js`, `responsive.spec.js`, `ui/tests/released-interactions.test.mjs`, `feature-regressions.test.mjs`

## Ändere/Erzeuge
- `crates/companion-app/src/{deep_dive,fullscreen_modal,update_badge}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `docs/APP_TESTS.md` (neu: Zuordnung der Vertrags-Tests), `CHANGELOG.md`

## Schritte
1. Update-Badge: `check_update` beim Start; Klick ruft `open_release(url)`.
2. Vollbild-Hinweis: Event `overlay-hint` zeigt Badge und Modal mit den Spielkonfig-Aktionen.
3. Deep-Dive-Drawer mit Fokusfalle und Escape.
4. Trage `interaction-contract.spec.js` und den Hauptfenster-Teil von `responsive.spec.js` ins Manifest ein und bringe sie grün: jedes interaktive Element der neuen UI ist in `interaction-manifest.js` klassifiziert, Roving-Focus und WCAG AA gelten.
5. Speicherfehler-Hinweis (Übergabe aus dem Review von Ticket 50): `ui/storage.js:115–125` zeigt bei einem fehlgeschlagenen Schreibvorgang (Aufruf Zeile 155) dauerhaft `#app-storage-error` mit `role="alert"`. Die Dioxus-Shell loggt bisher nur (`crates/companion-app/src/state.rs`, Fehlerpfad der Schreibqueue aus Ticket 50). Den Hinweis mit derselben Lebensdauer, demselben Text und derselben Rolle nachbauen und an den Fehlerpfad der Schreibqueue anbinden; Test mit fehlschlagendem Schreiben.
6. `docs/APP_TESTS.md`: je Fall aus `released-interactions.test.mjs` und `feature-regressions.test.mjs` der neue Test oder der Vermerk „prüft JS-Quelltext, entfällt mit `ui/*.js`" mit einem Satz Begründung.

## Orakel
`interaction-contract.spec.js` und `responsive.spec.js` (Hauptfenster) gegen `next`. Mutationsprobe: entferne ein `aria-label`, sieh axe oder den Vertrags-Spec rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Alle Hauptfenster-Specs außer `pet-bond.spec.js` stehen im Manifest und sind grün (oder in `baseline.md` als rot belegt und nicht schlechter).
- Commit `feat(app): add drawers, hints and pass the interaction contract`.

## Grenzen
Das Manifest wird erweitert, nie gekürzt (CLAUDE.md, Verifikationsregel 2).

## Answer

Update-Badge: `check_update` läuft nach dem Boot. Eine neuere Version setzt `state.update`, `#update-badge` zeigt `v{latest}`, der Klick ruft `open_release`. Vollbild: `overlay-hint` mit `exclusive_fullscreen` setzt den Hinweis, der Badge und `#fullscreen-warning-modal` erscheinen. Deep Dive: Tab und Shift+Tab bleiben im Drawer (`champs/escape.rs`). Speicherfehler: `#app-storage-error` mit `role="alert"` bleibt auch nach einem späteren erfolgreichen Schreiben. `docs/APP_TESTS.md` ordnet die 35 alten Fälle zu.

**Gates auf `8fc0bd6`:** rust `EXIT=0` (`/tmp/t60-gate-rust3.log`), win `EXIT=0` und js `EXIT=0` (`/tmp/t60-gate-winjs2.log`), next 374/374 `EXIT=0` (`/tmp/t60-gate-next2.log`).

CHANGELOG-Zeile: - **Modale, Drawer, Hinweise (Ticket 60):** Der Update-Badge öffnet die Release-Seite, der Vollbild-Hinweis zeigt Badge und Modal, der Deep-Dive-Drawer hält den Fokus, und ein fehlgeschlagenes Speichern bleibt als Alarm stehen. **Gates:** rust, win, js, next 374/374.
