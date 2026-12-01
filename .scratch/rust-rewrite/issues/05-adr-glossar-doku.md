# 05 — ADR, D-71, Glossar, Migrationsregeln, Doku-Drift
Status: resolved
Blocked by: 01
Phase: P0
Type: task

## Ziel
Die Entscheidung für den Rust-Rewrite ist nach den Repo-Konventionen dokumentiert, und drei belegte Doku-Fehler sind korrigiert.

## Lies zuerst
- `.scratch/rust-rewrite/spec.md` (ganz)
- `docs/agents/domain.md`, `docs/DECISIONS.md:1-30` und `:490-575` (Format der Einträge, D-65, D-70, D-26, D-01)
- `CLAUDE.md:28-93`, `README.md` (Abschnitte zu Compare-Tab und Riot-API-Key: `grep -n -i "compare\|riot-key\|riotApiKey\|API-Key" README.md`)
- `.github/workflows/` (welche Workflow-Dateien es gibt)

## Ändere/Erzeuge
- `docs/adr/0001-rust-rewrite-dioxus-egui.md` (neu)
- `docs/DECISIONS.md` (Eintrag **D-71** im Format von D-70; Kopfzeilen 5–6 nachziehen)
- `GLOSSARY.md` (neu, Repo-Wurzel)
- `CLAUDE.md`, `README.md`, `docs/LIVE_SUITE.md`, `CHANGELOG.md`

## Schritte
1. **ADR 0001** mit den Abschnitten Kontext, Entscheidung, Folgen:
   - Kontext: 48.787 Zeilen Rust-Backend, 30.458 Zeilen Vanilla-JS, drei WebView-Fenster; D-26 (kein Frontend-Build) wird für die neue UI abgelöst.
   - Entscheidung: Dioxus 0.7 fürs Hauptfenster, egui 0.37 für Overlay und Loadscreen als eigener Prozess, Backend ohne Tauri; Strangler über sechs Phasen; der IPC-Vertrag bleibt die Naht.
   - Folgen: Dioxus-Desktop rendert weiter über WebView2, der Code ist Rust; `native-overlay/` bleibt eingefroren (D-70); Mock und Live Suite bleiben Node; neue Dependencies `dioxus`, `eframe`/`egui`, dev-only `egui_kittest`, `dioxus-ssr`, `insta`; die read-only-Grenze (D-01) gilt unverändert.
2. **D-71** in `docs/DECISIONS.md`: fünf bis acht Zeilen, verweist auf ADR 0001 und `.scratch/rust-rewrite/spec.md`.
3. **GLOSSARY.md** mit diesen Begriffen, je ein bis zwei Sätze: Naht (IPC-Vertrag), Orakel, Golden-Datei, View-Model, Overlay-Prozess, Overlay-Host, Phasen-Branch, Parität, Mutationsprobe.
4. **CLAUDE.md**:
   - Neuer Abschnitt `## Rust-Rewrite (Migrationszeit)` direkt nach „Was das ist": drei Zeilen, verweist auf `.scratch/rust-rewrite/spec.md` und nennt `scripts/gates.sh`.
   - Zeilen 57–60 beschreiben `.github/workflows/build-windows.yml`. Prüfe mit `ls .github/workflows/`, welche Datei existiert, und beschreibe die tatsächlichen Jobs.
   - Die Event-Liste (Zeilen 89–93) bekommt die fehlenden Events aus `contract.md` Abschnitt 2.
5. **README.md / LIVE_SUITE.md**: Korrigiere eine Stelle nur, wenn ein `grep` sie widerlegt. Compare-Tab: `grep -n "compare" ui/index.html`. Riot-Key-Eingabe: `grep -n "riotApiKey\|riot-key" ui/index.html ui/overlay-cards.js`. Verweise auf `build-windows.yml`: `grep -rn "build-windows.yml" README.md docs/LIVE_SUITE.md CLAUDE.md`. Notiere je Korrektur den Beleg unter `## Answer`.

## Orakel
`scripts/gates.sh js` bleibt grün (einige Tests lesen Doku- und Quelltextdateien). `grep -c "build-windows.yml" CLAUDE.md docs/LIVE_SUITE.md` liefert 0, sofern die Datei nicht existiert.

## Gates
`scripts/gates.sh js`

## Fertig, wenn
- ADR, D-71 und Glossar existieren; CLAUDE.md verweist auf die Spec.
- Jede Doku-Korrektur hat einen grep-Beleg im Answer.
- Commit `docs: record the rust rewrite decision and fix stale references`.

## Grenzen
Nur Dokumentation. `docs/archive/` bleibt unverändert.

## Answer

Vorhandener Stand (ADR 0001, D-71, Glossar, CLAUDE.md-Abschnitt, CI- und Event-Listen) wurde gegen
das Ticket geprüft und für korrekt befundet; Änderungen in diesem Lauf nur an README.md.

### Beleg 1 — Compare-Tab-Bullet entfernt (README.md)

`ui/index.html` hat keinen Compare-Tab; der einzige Treffer ist ein CSS-Klassenname, kein Tab.
README.md (Arbeitsstand) enthält kein „compare" mehr. In HEAD beschrieb README.md Zeile 181 den Tab
als Feature — die Entfernung des Bullets ist damit belegt.

```
$ grep -n "compare" ui/index.html
272:            <div id="draft-traits" class="draft-trait-compare"></div>

$ grep -n -i "compare" README.md
(kein Treffer, Exit 1)

$ git show HEAD:README.md | grep -n -i "compare"
181:- **Compare**: zwei beliebige Champions nebeneinander mit Icons und Charts.
```

### Beleg 2 — Riot-Key-Absatz (README.md) auf grep-belegten Stand reduziert

```
$ grep -n "riotApiKey\|riot-key" ui/index.html ui/overlay-cards.js
(kein Treffer, Exit 1)
```

Das belegt ausschließlich: keine Eingabefläche für den Key in `ui/index.html` und
`ui/overlay-cards.js`. Der vorherige Lauf behauptete darüber hinaus SQLite-Speicherung
(`riotApiKey_v1`), Settings-Export-Verhalten und einen nur bei Key sichtbaren Backfill-Button —
diese drei Zusätze sind durch kein grep belegt und wurden entfernt. Der Absatz sagt jetzt nur den
belegten Stand: Backfill und Gold-Verlaufskurven mit hinterlegtem Key, keine Eingabefläche in den
beiden Dateien, ohne Key LCU-only wie bisher.

### Beleg 3 — build-windows.yml-Verweise entfernt (CLAUDE.md, docs/LIVE_SUITE.md)

Die Workflow-Datei existiert nicht; nur `verify.yml` liegt unter `.github/workflows/`.

```
$ ls .github/workflows/
verify.yml

$ grep -rn "build-windows.yml" README.md docs/LIVE_SUITE.md CLAUDE.md
(kein Treffer, Exit 1)

$ grep -c "build-windows.yml" CLAUDE.md docs/LIVE_SUITE.md
docs/LIVE_SUITE.md:0
CLAUDE.md:0
```

### Beleg 4 — Event-Liste in CLAUDE.md vollständig

CLAUDE.md nennt jetzt alle 18 Events aus `contract.md` Abschnitt 2 („## 2. Events (18)", Zeilen
111–128): status, gameflow, locale, summoner, champ-select, match-history, augment-picks, live,
loading-screen, relic-timers, jungle-tracker, augment-selection, move-mode, overlay-control,
overlay-hint, global-key, mayhem-tiers, app-storage-changed — gegenzählt, keiner fehlt.

### Gate

- `scripts/gates.sh js` → Exit-Code 0; Node-Testläufer: `tests 709, pass 709, fail 0`
  (dazu `check:js` über alle JS-Dateien ohne Fehler).
- Mutationsprobe entfällt: das Ticket ändert nur Dokumentation, kein neuer Test und kein neuer Code.

### Status, Abweichungen

- `Status: claimed` stand bereits in der Ticketdatei (vom vorherigen Lauf gesetzt).
- Keine Abweichungen vom Ticket; die README-Riot-Key-Formulierung folgt wörtlich der
  Korrekturvorgabe (nur grep-belegte Aussagen, keine neuen Fakten).

CHANGELOG-Zeile: - **Rewrite-Entscheidung dokumentiert:** ADR 0001, D-71 und Glossar halten den Rust-Rewrite fest; drei Doku-Stellen (CI-Workflow, Event-Liste, README-Compare-Bullet/Riot-Key-Absatz) korrigiert, je mit grep-Beleg. Warum: die Entscheidung ist accepted und die alte Doku beschreibt Dateien, die es nicht mehr gibt. Gate: `scripts/gates.sh js` grün.
