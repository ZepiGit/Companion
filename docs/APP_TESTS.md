# App-Tests

Zuordnung der alten Node-Fälle. Ein Fall, der nur JS-Quelltext prüft, entfällt mit `ui/*.js`.

## released-interactions.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| released DOM: rail profile entry opens the profile tab | `tests/preview/next/shell.spec.js` öffnet das Profil über die Leiste. |
| released DOM: an individual match opens | `tests/preview/next/history.spec.js` öffnet und schließt ein Match. |
| released DOM: CDN outage does not block local profiles | Prüft die JS-Verdrahtung, entfällt mit `ui/*.js`. |
| released DOM: late CDN preserves profile interaction | Prüft die JS-Verdrahtung, entfällt mit `ui/*.js`. |
| released DOM: Customize keeps every card editable | `tests/preview/next/live.spec.js` deckt Reihenfolge, Verstecken und Rückgängig ab. |

## feature-regressions.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| Custom Titlebar ist das erste Body-Element | `tests/preview/next/shell.spec.js` prüft die Titelleiste. |
| Redesign-Live entfernt den Status-Pill | Prüft JS-Quelltext, entfällt mit `ui/*.js`. |
| Champions und Builds behalten ihre Split-Layouts | `tests/preview/next/champs-detail.spec.js` hält die Spalten. |
| ProBuilds: 6 initial, Toggle auf 15 | `tests/preview/next/champs-detail.spec.js` zählt die Zeilen. |
| Mode-Selektor ist zweistufig | `tests/preview/next/shell.spec.js` prüft Rift und die Gruppe. |
| ARAM-UI zeigt Varianten statt Runen | `tests/preview/next/live.spec.js` zeigt die Varianten. |
| Arena blendet die Spells-Sektion aus | `tests/preview/next/live.spec.js` lässt die Sektion weg. |
| Build-Hotkeys bleiben Companion-only | Prüft JS-Quelltext, entfällt mit `ui/*.js`. |
| Tier-Liste und Rollenfilter bleiben datengetrieben | `tests/preview/next/champs-left.spec.js` liest die Liste. |
| Overlay-Modul-Gating | `tests/preview/next/overlay.spec.js` schaltet die Karten. |
| Main bindet die Overlay-Karten genau einmal | Prüft JS-Quelltext, entfällt mit `ui/*.js`. |
| Neue UI-Texte sind in allen Sprachen vorhanden | `crates/companion-core` i18n-Tests decken die Schlüssel. |
| Dashboard-Karte ausblenden | `tests/preview/next/live.spec.js` schreibt den Versteckt-Schlüssel. |
| Drag-Platzierung nutzt nur die Y-Position | Prüft JS-Quelltext, entfällt mit `ui/*.js`. |
| Live-Render respektiert ausgeblendete Karten | `tests/preview/next/live.spec.js` lässt eine versteckte Karte weg. |
| Runtime-Startzustand nach Listener-Registrierung | `crates/companion-app/src/state.rs` wartet auf den Listener. |
| Lokaler Multi-Account-Viewer | `tests/preview/next/profile.spec.js` trennt die Konten. |
| Tier-Listen nutzen Icon-Row | `tests/preview/next/champs-left.spec.js` liest die Radiogroup. |
| segRowSetup baut die Radiogroup nicht neu | Prüft JS-Quelltext, entfällt mit `ui/*.js`. |
| segRowSetup implementiert Roving-Tabindex | `tests/preview/next/champs-left.spec.js` hält einen Tab-Stopp. |
| Icon-Rows erfüllen das Radiogroup-Pattern | `tests/preview/next/champs-left.spec.js` prüft Rolle und Namen. |
| Icon-Rows benutzen keine undefinierten Tokens | Prüft CSS-Quelltext, entfällt mit `ui/*.js`. |
| kleine Akzent-Chips nutzen die AA-Stufe | `tests/preview/next` axe-Fälle prüfen den Kontrast. |
| ARAM-Mayhem-Hub enthält Picker und Scope | `tests/preview/next/champs-left.spec.js` zeigt den Hub. |
| Neue i18n-Keys sind vollständig | `crates/companion-core` i18n-Tests decken die Schlüssel. |
| clearMayhemChamp invalidiert die Anfrage | `crates/companion-app` Sequenztests verwerfen die späte Antwort. |
| K-0008 clear während pending fetch | Derselbe Sequenztest. |
| Riot-Backfill und Gold-Kurve | `tests/preview/next/history.spec.js` zeigt die Kurve. |
| Pick-Advisor ist verdrahtet | `tests/preview/next/draft.spec.js` zeigt den Advisor. |
| Draft-Board ist die einzige Champ-Select-Fläche | `tests/preview/next/draft.spec.js` lässt die alte Fläche weg. |
| Runen-Pages: genau eine Page | `tests/preview/next/champs-detail.spec.js` zählt eine Seite. |
