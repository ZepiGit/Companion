# design-sync — Repo-Eigenheiten LoLCompanion

Ziel: Claude-Design-Projekt **"LoLCompanion Design System"**
`6055a835-d4a6-46c6-a01e-37c0b0a4573f` (Typ `PROJECT_TYPE_DESIGN_SYSTEM`).

## Der Standard-Konverter ist hier NICHT anwendbar

- LoLCompanion ist eine Rust-App (Dioxus-Hauptfenster, egui-Overlay): kein React,
  kein `dist/`, keine `.d.ts`-Exporte, kein `main`/`module`/`exports` in
  `package.json`. Die Stylesheets liegen in `crates/companion-app/assets/` und
  werden in `SHELL_CSS`- Reihenfolge (`crates/companion-app/src/app.rs`) geladen;
  der Build liest diese Liste, keine Handliste.
- `package-build.mjs` setzt ein React-Paket voraus. Die SKILL erlaubt für Repos
  außerhalb der Konverter-Hülle das Erzeugen des Layouts mit Repo-Mitteln —
  das macht `.design-sync/build.mjs` (deterministisch, committet).
- Es ist ein **Tokens-only DS**: `_ds_bundle.js` hat `components: []`.
  Der Komponenten-Picker in Claude Design bleibt deshalb leer — das ist
  korrekt und kein Fehler. Es gibt nichts zu graden, weil es keine
  Komponenten-Previews gibt.
- `_ds_bundle.js` wird vom Build **nicht** neu erzeugt: der leere Bundle-Body
  liegt korrekt im Projekt und ändert sich nie.

## Im Zielprojekt liegt Arbeit, die NICHT aus diesem Repo stammt

Ein Full-Sync nach Standardregel („alles löschen, was der Build nicht
produziert") würde diese Pfade vernichten. **Niemals in `deletes` aufnehmen:**

| Pfad | Was es ist |
|---|---|
| `templates/redesign-2026/**` | Komplettes Redesign „Variante A" — Mockups (LiveTabA, ChampsTabA, OverlayMock, Redesign2026), `ds-base.js`, `support.js` und `handoff/` mit README, `style-patch.md` (8 Patch-Punkte) und `tokens.css` |
| `components/Foundations/**` | Zwei handgeschriebene Preview-Karten (Tokens.html, Patterns.html) |
| `uploads/**` | 9 Referenz-Screenshots vom 12.07. |

Es gibt **kein `_ds_sync.json`** im Projekt (kein Anchor). Ein Re-Sync
verifiziert deshalb immer alles neu — bei einem Tokens-only-DS ist das billig.
Weil ohne Anchor keine Löschliste ableitbar ist, gilt: **`deletes: []`.**

## Upload-Umfang

Nur was der Build erzeugt: die **elf** Stylesheets aus `SHELL_CSS`
(`crates/companion-app/src/app.rs`), als `tokens/tokens.css`, `_ds_bundle.css`
(= `style.css`), `tokens/themes.css`, `variants.css`, `settings.css`,
`profile.css`, `terminal.css`, `draft.css`, `loading-view.css`,
`jungle-tracker.css`, `overlay-cards.css` —
plus `grid-overlay.css`, `styles.css`, `README.md`, `_ds_needs_recompile`.

`_ds_needs_recompile` zuerst und zuletzt schreiben — das fenced die
Manifest-Maschinerie und löst beim nächsten Öffnen den Self-Check aus.

## `@kind`-Marker in `crates/companion-app/assets/tokens.css`

`/* @kind color|shadow|other */` sagt dem Tooling, welcher Token-Typ hinter
einem Wert steckt, den es nicht ableiten kann (Gradient, Shadow-Liste,
Dauer/Easing). Sie leben **im Repo**, nicht nur im DS — vorher waren sie nur
in der hochgeladenen Kopie und gingen bei jedem Rebuild verloren. Stand heute:
17 Marker. Beim Anlegen neuer Gradient-/Shadow-/Motion-Tokens mitpflegen.

## Fonts — bewusste Entscheidung

`--font-sans: "Fira Sans"`, `--font-mono: "Fira Code"`. Das DS shippt **kein**
`@font-face` und **keinen** Google-Fonts-`@import`: die CSP der App verbietet
googleapis/gstatic (vgl. die CSP-`<meta>` in `crates/companion-app/src/desktop/index.rs`). Wo Fira nicht
installiert ist, greift `system-ui`/`Segoe UI`/`Consolas`.
Vom Nutzer am 2026-08-25 ausdrücklich so entschieden (System-Fallback
akzeptiert, kein Font-Shipping). Der Build bricht ab, wenn ein
googleapis-Import zurückkehrt.

## Grid-Overlay

`.design-sync/grid-overlay.css` → `grid-overlay.css` im Bundle. Bewusst **nicht**
in den App-Assets: es ist eine Review-Hilfe des Design-Systems, kein App-Feature.
Läge es in `style.css`, wäre es Teil von `_ds_bundle.css` und würde bei
jedem Sync aus der App-Quelle überschrieben.
Umschalten via `data-grid` / `="columns"` / `="baseline"` auf `<html>`.
`node .design-sync/verify-grid.mjs` prüft im echten Chromium, dass die
Gradients rendern und `color-mix()` aufgelöst wird — und dass ohne `data-grid`
wirklich nichts gezeichnet wird.

## Beim letzten Lauf behobene Defekte (2026-08-25)

Das DS stand auf dem Stand vom **2026-07-16** und war über einen Monat alt:

- `--off` stand auf `#6c6c7c` → 3.88:1 auf `--bg`, unter WCAG-AA. Repo hatte
  längst `#868695` (≥4.5:1 auf allen vier Flächen). Der Build failt jetzt hart,
  wenn der alte Wert zurückkehrt.
- `tokens.css` lud Inter/JetBrains Mono per Google-Fonts-`@import` — CSP-Verstoß.
- Alias-Tokens fehlten komplett: `--bg-1/-2/-3`, `--bg-rgb`, `--text-secondary`,
  `--accent2-strong`, `--accent-soft`.
- `_ds_bundle.css` war ein 67-KB-Snapshot von `ui/style.css`, das inzwischen
  134 KB hat — die Hälfte der Komponenten-Styles fehlte.
- Die README erfand **zwei Klassen, die es nicht gibt**: `.card-head` und
  `.scope-tab`. Kartentitel sind schlicht `h2`. Verifiziert gegen `ui/style.css`.
- **Nur 3 der 7 Stylesheets waren übertragen.** `ui/index.html` lädt sieben;
  `variants.css`, `index.css`, `settings.css` und `profile.css` (52 KB) fehlten
  komplett — das DS beschrieb knapp die Hälfte der App. Dagegen gibt es jetzt
  das Gate `[APP_COVERAGE]`: der Build liest die `<link>`-Tags aus
  `ui/index.html` und failt, wenn eines davon nicht im Bundle landet. Die
  Import-Reihenfolge in `styles.css` spiegelt die der App exakt — Umsortieren
  erzeugt Kaskadenkonflikte, die es in der App nicht gibt.
  Merke: neue Stylesheets in `copies` **und** `APP_STYLESHEETS` eintragen.

## Vor jedem Build prüfen: baust du aus dem richtigen Stand?

Am 2026-08-25 wurde das DS aus `origin/main` gebaut, während der lokale `main`
vier ungepushte Commits mit der Release-195-CSS hatte (`style.css` +368 B,
`profile.css` +4.964 B). Das DS war dadurch stillschweigend unvollständig —
gemerkt hat es niemand, weil das DS für sich betrachtet plausibel aussah.

Der Worktree wird per `worktree.baseRef: fresh` von `origin/main` abgezweigt,
**nicht** vom lokalen Arbeitsstand. Bei einem Repo mit mehreren parallelen
Agenten ist Divergenz der Normalfall, nicht die Ausnahme. Deshalb vor dem Build:

```sh
git fetch origin
git merge-base --is-ancestor main origin/main || echo "lokaler main ist VORAUS"
git diff --stat origin/main...main -- crates/companion-app/assets/
```

Weicht der Asset-Stand ab: erst zusammenführen, dann bauen. Ein Rebase scheitert im
Worktree daran, dass `main` im Haupt-Checkout ausgecheckt ist — der Weg ist
ein neuer Branch von `origin/main` plus Cherry-Pick der fehlenden Commits
(so gelöst in PR #295), nicht `git -C` auf den Haupt-Checkout.

## Re-sync risks — was still veralten kann

- **Klassenvokabular in `conventions.md`.** Von Hand gepflegt und gegen
  `crates/companion-app/assets/style.css` verifiziert. Wird eine Klasse im Repo umbenannt, merkt das
  niemand automatisch. Vor jedem Upload gegenprüfen (`grep -o -E '\.(…)\b'`);
  eine erfundene Klasse ist laut SKILL schlimmer als gar keine Doku.
- **`templates/redesign-2026/` vs. Repo.** Das Redesign ist noch nicht in die
  App-Assets eingeflossen. Solange das offen ist, beschreiben DS-Tokens und
  Redesign-Handoff zwei verschiedene Zielzustände. Vor einem Push klären, welche
  Richtung gilt — ein Repo→DS-Push kann das Redesign optisch überholen.
- **`themes.css` wurde nur kopiert, nicht inhaltlich geprüft.** Das feste
  Terminal-Theme ist ungetestet gegen das Grid-Overlay; auf dem OLED-Schwarz
  könnte das Raster anders wirken.
- **Kein Anchor.** Ohne `_ds_sync.json` ist jeder Lauf ein Voll-Lauf. Bei einem
  Tokens-only-DS unkritisch, aber es heißt auch: keine automatische Löschliste.
- **Der Build nimmt an, dass `style.css` 1:1 als `_ds_bundle.css` taugt.**
  Bekäme `style.css` je eine eigene `:root`-Palette, kollidierte sie mit
  `tokens.css`. Heute steht dort nur ein `:root` mit Ability-Aliasen (Zeile
  ~3683), das ausschließlich auf bestehende Tokens zeigt — unkritisch.
