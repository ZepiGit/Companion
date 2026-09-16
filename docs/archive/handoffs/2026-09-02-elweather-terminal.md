# EL-Weather-Theme und Terminal-Variante

## Ziel und Abnahme

LoLCompanion erhält zwei unabhängig wählbare Appearance-Optionen:

- Theme `elweather`: nahezu schwarze EL-Weather-Palette mit rotem Akzent und AA-tauglichen Sekundärtexten.
- Variante `terminal`: 0-Radius, lokale Mono-Fallbacks, 14-px-Punktraster, Hairlines und CLI-Überschriften.

Der bestehende Standard bleibt für beide Picker `pro`. Es gibt keine automatische Kopplung zwischen `Theme.set()` und `Variant.set()`, keine neue Abhängigkeit, kein neues Bild-Asset, keine Informationsarchitektur- oder Loadscreen-Änderung und keine regenerierten Playwright-Snapshots.

## Umsetzung und Entscheidungen

- `ui/themes.css`: Der erste `elweather`-Block enthält nur flache Token-Deklarationen, damit der bestehende Regex-Parser ihn vollständig erfasst. `--muted: #8c8c8c` und `--off: #848484` ersetzen bewusst die kontrastarmen EL-Weather-Originalgrautöne. `#AA2222` erscheint nur als Endpunkt von `--accent-grad`; Zustandsfarben bleiben semantisch getrennt.
- `ui/variants.css`: Die Variante verändert ausschließlich Chrome und Geometrie. Champion-/Item-Bilder bleiben unverändert. Fensterkontrollen erhalten weder Transform noch Clip-Path. Die Settings-Karte nutzt eine rein geometrische CSS-Vorschau statt eines JPG.
- `ui/theme.js`: `elweather` und `terminal` wurden jeweils nur an das vorhandene Registry-Array angehängt. Beide `get()`-Fallbacks bleiben `pro`; die getrennten Storage-Keys `uiTheme_v1` und `uiVariant_v1` bleiben unverändert.
- `ui/tests/theme-tokens.test.mjs`: Der parser-flache Block und seine tragenden Farbtoken einschließlich Gradient sind regressionsgeschützt; die vorhandenen AA-Prüfungen erfassen das neue Theme automatisch.
- `tests/preview/interaction-contract.spec.js`: Die Axe-Matrix umfasst nun sechs Themes, einschließlich `elweather`.
- `tests/preview/interaction-manifest.js`: Der exakte Settings-Interaktionscount wurde für die zwei neuen Karten von 12 auf 14 erhöht.

## Verifikation

- Rot-Nachweis vor Umsetzung: `node --test ui/tests/theme-tokens.test.mjs` schlug ausschließlich wegen des fehlenden `elweather`-Blocks fehl.
- `node --test ui/tests/theme-tokens.test.mjs`: 6/6 bestanden, einschließlich EL-Weather-Palette sowie `--muted`/`--off` WCAG AA auf allen statisch messbaren Flächen.
- `npm test`: JavaScript-Syntax 47 Dateien; Node 205/205 bestanden.
- Browser-Smoke bei 1080×720, `/?preview=dashboard`:
  - frischer Start: `data-theme="pro"`, `data-variant="pro"`;
  - echte Klickfolge Settings → Appearance → EL Weather → Terminal;
  - danach `data-theme="elweather"`, `data-variant="terminal"` und beide Karten aktiv;
  - gemessen: `--bg: #0A0A0A`, `--accent: #FF4444`, radialer Punkthintergrund, Fira-Code/Geist-Mono/Consolas-Stack, Kartenradius `0px`, `1px solid` Border;
  - Überschrift-Präfix `– ` aktiv; Fensterkontrolle sichtbar, `transform: none`, `clip-path: none`; horizontaler Overflow `0`.
- Finales `npm run verify` ohne Snapshot-Update: Node 205/205, HMR-Smoke bestanden, Playwright 59/59 bestanden; Standalone-Hash `be3f085491aae355`.
- `graphify update .`: ausgeführt; nach dem finalen Token-Edit keine Code-Graph-Topologieänderung erkannt.

## Unabhängiger Completion-Audit

Ein separater Read-only-Reviewer prüfte den Diff gegen Basis `10705a4` über Korrektheit, Scope, Accessibility, Wartbarkeit, Security und Performance. Urteil: **APPROVE**, keine Findings. Der Reviewer bestätigte insbesondere die getrennten Storage-/Set-Pfade, die `pro`-Fallbacks, den parser-flachen Token-Block, den ausschließlich im Gradient-Endpunkt verwendeten Wert `#AA2222`, den Axe-/Manifest-Umfang und das unveränderte Loadscreen-/Onboarding-Verhalten.

Rust wurde nicht geändert; deshalb war kein Rust-Gate erforderlich. Die native App wurde nicht gestartet und League erhielt keinen Fokuswechsel.

## Polish 2026-09-02 (Runen, OLED, JetBrains, CLI)

Nach dem ersten Appearance-Slice: Live-Runen stapelten sich visuell, die Flächen waren zu grau, JetBrains Mono war nur ein Name.

- `renderRunesInto` mountet genau eine `.rune-page`; Tab-Klick ersetzt sie. Der `hidden`-Stapel entfällt.
- Terminal-Live-Slots sind ein Spalten-Grid; Icons `border-radius: 0`, `overlapping: 0` im 1080×720-Preview.
- Theme-Token: `--bg/--bg2 #000000`, `--card #0A0A0A`, `--card-hi #111111`. Folgeregeln färben Karten/Rail/Topbar auf `--bg`. AA für `--muted/--off` bleibt.
- JetBrains Mono lokal unter `ui/assets/fonts/` (OFL) plus `@font-face`. Computed: `"JetBrains Mono", "Fira Code", Consolas, monospace`.
- Die CLI-Statuszeile unter dem Champion-Banner wurde wieder entfernt (Nutzer 2026-09-02).

Gates dieses Slices: theme-tokens 6/6 · `npm test` 206/206 · Browser `/?preview=ingame-early` 1080×720: `elweather`+`terminal`, `rgb(0,0,0)`, 1 Rune-Page, 0 überlappende Slots. CLI-Banner später entfernt. Kein Snapshot-Update.

## Rückbau

Ein Revert des Implementierungscommits entfernt die beiden Registry-Einträge, die zwei CSS-Blöcke und die zugehörigen Test-/Manifest-Erweiterungen. Bestehende gespeicherte Werte fallen danach über die unveränderten `get()`-Validierungen automatisch wieder auf `pro` zurück.
