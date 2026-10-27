# Overlay-Vorschauen (Settings → Overlay): Design-Spezifikation

Stand 2026-10-19. Gilt für `ui/overlay-cards.js` (`illustration()`, `mountFullscreenInfo()`), `ui/overlay-cards.css` und `ui/i18n.js`. Grundlage sind die Quellen mit `path:line`. Alles, was das echte Overlay nicht zeigt, fehlt hier.

## Zielbild und gemeinsame Grammatik

Jede der 12 Vorschauen beantwortet drei Fragen in derselben Reihenfolge: **Wo erscheint es?** (Positionsanker links), **Wie sieht es aus?** (Lupe rechts), **Was bedeutet die Farbe?** (Legende links unten).

### Raster (viewBox `0 0 280 120`, alles in viewBox-Einheiten)

| Zone | Bereich | Inhalt |
|---|---|---|
| Rand | 4 rundum | nichts außerhalb `4..276 × 3..116` |
| Kopfzeile | y 3–12 | links Ankertext (K1), rechts Beispiel-Tag (K2) |
| Anker | x 4–76, y 18–58 | Bildschirm-Miniatur 72×40 (≈16:9) mit Landmarken und Akzent-Markierung |
| Legende | x 4–82, y 66–112 | bis 4 Zeilen, Grundlinien y 74 / 86 / 98 / 110 |
| Lupe | x 88–276, y 18–116 | vergrößertes Overlay-Element; Innenraum x 94–270, y 24–112 |

```
 0                 76  88                                          276
 3 ┌ K1 Ankertext ──────────────────────────────────── K2 BEISPIEL ┐
18 ┌──────────────┐    ┌ K6 Lupenrahmen ─────────────────────────────┐
   │ K3 Bildschirm│    │                                             │
   │  ▇ H (Ort)   │    │   Overlay-Element in Vergrößerung           │
   │ ▭K4  K5 ▢    │    │   (Platten preview-frame, Inhalt,           │
58 └──────────────┘    │    Beispielwerte, Akzent-Zustand)           │
74 ■ Location          │                                             │
86 □ <Zustand>         │                                             │
98 □ <optional>        │                                             │
110□ <optional>        └─────────────────────────────────────────────┘116
```

### Skelett-Knoten (in jeder Karte wörtlich, DOM-Reihenfolge)

| ID | tag | Attribute | Inhalt | Karten |
|---|---|---|---|---|
| K1 | text | x=4 y=11 class=`preview-label` text-anchor=start | i18n `settings.preview.anchor.<id>` | alle 12 |
| K2 | text | x=276 y=11 class=`preview-label` text-anchor=end | i18n `settings.preview.sampleTag` | alle 12 |
| K3 | rect | x=4 y=18 width=72 height=40 class=`preview-frame` | Bildschirm/Monitor | alle 12 |
| K4 | rect | x=26 y=53 width=20 height=5 class=`preview-outline` | Landmarke HUD-Leiste | nur Ingame-Karten (10) |
| K5 | rect | x=65 y=47 width=11 height=11 class=`preview-outline` (je Karte überschreibbar: `preview-accent-fill` = Hauptort, `preview-accent` = weiterer Ort) | Landmarke Minimap | nur Ingame-Karten (10) |
| H… | – | kartenspezifisch | Ort-Markierung(en) in der Miniatur | alle |
| K6 | rect | x=88 y=18 width=188 height=98 class=`preview-guide` | Lupenrahmen | alle 12 |
| Z… | – | kartenspezifisch | Lupeninhalt | alle |
| L… | – | siehe Legende | Legendenzeilen | alle |

Ingame-Karten: alle außer `loadscreen` und `fullscreen`. Die Minimap-Landmarke K5 entspricht dem gemessenen Profil (rechts unten, `ui/minimap-geometry.js:59-69`: Rect 2164/1042 von 2560×1440 → fx 0,845, fy 0,724). Panel-Markierungen H rechnen `x = 4 + fx·72`, `y = 18 + fy·40` aus `PANEL_ANCHOR` (`ui/overlay.js:108-115`). Die Größen sind schematisch, siehe Offene Punkte.

### Ebenen (Malreihenfolge = DOM-Reihenfolge)

1. Kopfzeile (K1, K2) – 2. Anker (K3, K4, K5, H) – 3. Lupenrahmen K6 – 4. Spielkontext in der Lupe (Minimap, Karten, Spielfenster) – 5. Overlay-Platten – 6. Overlay-Inhalt (Platzhalter, Balken) – 7. Akzent-Zustände – 8. Texte des Elements – 9. Legende.
Keine `<g>`-Gruppen. Jeder direkte SVG-Kindknoten trägt genau eine `preview-`-Klasse.

### Farbrollen (nur semantische Token, keine Hex-Werte)

| Rolle | Klasse | Token | stroke-width | Verwendung |
|---|---|---|---|---|
| Overlay-Platte (Primärstruktur) | `preview-frame` **neu** | stroke `var(--muted)` | 1.5 | Panel-Rahmen, Achse, Bildschirm K3 |
| Teil-Element / Spielkontext | `preview-outline` | stroke `var(--off)` | 1 | Slots, Tasten, Porträts, Minimap, Spielkarten |
| Hilfslinie | `preview-guide` **neu** | stroke `var(--off)` | 0.75 | nur Lupenrahmen K6 |
| Schätzung (nie beobachtet) | `preview-estimate` **neu** | stroke `var(--muted)`, dasharray `3 3` | 1 | nur Jungler-Heatmap |
| Akzent-Zustand | `preview-accent` | stroke `var(--accent)` | 1.5 (**geändert**, bisher 1) | nächster Skill, unter 30 s, Startcamp, weiterer Ort |
| Ort / Akzentfläche | `preview-accent-fill` | fill `var(--accent)` | – | Ort-Markierung H, Differenz-Pfeil |
| Wertfläche | `preview-value-fill` **neu** | fill `var(--text)` | – | Gold-Fortschritt (echt `#e6e6e6`, `ui/overlay.html:139-144`) |
| Platzhalter | `preview-muted-fill` | fill `var(--muted)` | – | Namen, Item-Slots, Detailzeilen (keine echten Daten) |
| Fenster mit Hintergrund | `preview-window` **neu** | fill `var(--bg)`, stroke `var(--accent)` | 1.5 | nur Companion-Fenster in `fullscreen` |
| Tier | `preview-tier-s` … `-d` | `var(--tier-*)` | – | Augment-Badges (Outline-Regeln entfallen, siehe `07-augments`) |

Regel: **Gestrichelt heißt immer „Schätzung“**. `--line` (`preview-line`) wird nicht mehr benutzt, weil es auf der Kartenfläche unsichtbar ist. Die Regel `.preview-line` wird entfernt (Clean Cutover, kein Knoten nutzt sie mehr).

### Schriftrollen (Schrift `var(--font-mono)` aus `ui/overlay-cards.css:30-38`)

| Rolle | Klasse | Größe | Füllung | Zweck |
|---|---|---|---|---|
| Wert | `preview-text` (Basisregel) | 11 | `var(--text)` | Beispielwert in Echt-Hervorhebung |
| Wert gedämpft | `preview-muted-text` | 11 | `var(--muted)` | nicht aktive Werte (z. B. Q/W/R) |
| Wert Akzent | `preview-accent-text` | 11 | `var(--accent)` | Akzent-Zustand (unter 30 s, Differenz) |
| Beschriftung | `preview-label` **neu** | 10 | `var(--muted)` | Anker, Tag, Legende, Element-Beschriftungen |

Mindestgröße 10. Breitenannahme: 6,0 Einheiten pro Zeichen bei 10, 6,6 bei 11 (Fira Code 0,6 em), Hangul 1 em. Bei 1080 px Viewport (Faktor ≈1,5) rendert 10 als ≈15 px, der Zeilenabstand 12 als 18 px; Zeilen stoßen nicht an.

### Ecken, Hierarchie, Legende

- Ecken immer eckig: kein `rx`/`ry`, CSS ohne `border-radius` außer 0.
- Hierarchie nur über drei Stufen: Strichstärke (1.5 Platte / 1 Teil / 0.75 Hilfe), Helligkeit (`--text` > `--muted` > `--off`), Akzent (nur Ort und echter Hervorhebungszustand).
- Keine Leader-Linien: Sie würden die Minimap-Landmarke K5 kreuzen. Die Verbindung Anker ↔ Lupe tragen Akzentfläche H, Legendenzeile „Location“ und K1.
- Legendenzeile i (0..3), Grundlinie `b = 74 + 12·i`: Swatch `rect x=4 y=b−7 width=7 height=7 class=<Rolle>`, danach `text x=14 y=b class=preview-label` (max. 11 Zeichen en/de/es, max. 6 Hangul-Silben). Ausnahme Linien-Swatch: `line x1=4 y1=b−4 x2=11 y2=b−4`. Kreis-Swatch: `circle cx=7 cy=b−3 r=3`.

### Neue CSS-Regeln (`ui/overlay-cards.css`, Block bei :151-165)

```css
#overlay-card-grid .overlay-card-illustration .preview-frame { fill: none; stroke: var(--muted); stroke-width: 1.5; }
#overlay-card-grid .overlay-card-illustration .preview-guide { fill: none; stroke: var(--off); stroke-width: 0.75; }
#overlay-card-grid .overlay-card-illustration .preview-estimate { fill: none; stroke: var(--muted); stroke-width: 1; stroke-dasharray: 3 3; }
#overlay-card-grid .overlay-card-illustration .preview-value-fill { fill: var(--text); stroke: none; }
#overlay-card-grid .overlay-card-illustration .preview-window { fill: var(--bg); stroke: var(--accent); stroke-width: 1.5; }
#overlay-card-grid .overlay-card-illustration .preview-label { font-size: 10px; fill: var(--muted); }
```
Geändert: `.preview-accent` → `stroke-width: 1.5`. Entfernt: `.preview-line`, `.preview-tier-s-outline`, `.preview-tier-a-outline` (siehe `07-augments`). Keine verbotenen Muster (`:root`, Gradient, Schatten, Radius, Animation). Neue Tags und Attribute sind nicht nötig.

### Pflicht-Korrektur Vollbild-Karte

`mountFullscreenInfo()` (`ui/overlay-cards.js:390-399`) baut das SVG heute ohne Klasse `overlay-card-illustration`, deshalb greift keine `preview-*`-Regel. Neu: Der Hand-Shapes-Block entfällt, stattdessen `illustration("fullscreen", figure, { svgEl, t })`. So erhält das SVG die Klasse und `focusable="false"` aus derselben Funktion.

## Legende und Textrollen

| Rolle | Ort | Klasse | Quelle | Regel |
|---|---|---|---|---|
| Ankertext | K1 | `preview-label` | i18n `settings.preview.anchor.<id>` | ≤34 Zeichen en/de/es, ≤18 Hangul-Silben, **kein `:`** (Route-Test) |
| Beispiel-Tag | K2 | `preview-label` | i18n `settings.preview.sampleTag` | Großbuchstaben, ≤8 Zeichen |
| Element-Beschriftung | Lupe | `preview-label` | nur Schlüssel, die das echte Overlay selbst benutzt (`overlay.*`, `minimap.*`, `jungle.panel.*`, `settings.windowMode.*`) oder `settings.preview.next` | nie erfunden |
| Legende | L-Zeilen | `preview-label` | i18n `settings.preview.legend.*` | ≤11 Zeichen |
| Beispielwert | Lupe | `preview-text` / `-muted-text` / `-accent-text` / `preview-label` / `preview-tier-*` | Literal | nur Zahlen, Zeiten, Q/W/E/R, Tier-Buchstaben, Rang-/Rollen-Kürzel, `✓`, `—` |

**Kennzeichnung als Beispiel:** (1) Jede Vorschau trägt K2 `SAMPLE/BEISPIEL/EJEMPLO/예시` oben rechts. (2) Die Caption beginnt unverändert mit `settings.preview.illustrative`. (3) Echte Namen (Champions, Items, Spieler) werden nie gezeigt, sondern als `preview-muted-fill`-Balken. So bleiben nur Zahlen als Beispielwerte stehen.

### Neue i18n-Schlüssel (gemeinsam)

| Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.sampleTag` | SAMPLE | BEISPIEL | EJEMPLO | 예시 |
| `settings.preview.legend.location` | Location | Position | Posición | 표시 위치 |
| `settings.preview.legend.alsoHere` | Also here | Auch hier | También | 추가 위치 |
| `settings.preview.legend.progress` | Progress | Fortschritt | Progreso | 진행도 |
| `settings.preview.legend.next` | Next skill | Nächster | Siguiente | 다음 스킬 |
| `settings.preview.legend.difference` | Difference | Differenz | Diferencia | 차이 |
| `settings.preview.legend.tier` | Tier | Tier | Nivel | 티어 |
| `settings.preview.legend.estimate` | Estimate | Schätzung | Estimación | 추정 |
| `settings.preview.legend.decreases` | Decreases | Rückgänge | Bajadas | 감소 횟수 |
| `settings.preview.legend.relic` | Relic | Relikt | Reliquia | 유물 |
| `settings.preview.legend.start` | Start | Start | Inicio | 시작 |
| `settings.preview.legend.ownWindow` | Own window | App-Fenster | Ventana | 별도 창 |
| `settings.preview.legend.game` | Game | Spiel | Juego | 게임 |

Die Ankerschlüssel `settings.preview.anchor.<id>` stehen in den Kartenabschnitten. Kein neuer Schlüssel nutzt das Präfix `settings.overlay.cards.`, weil `ui/tests/settings-previews.test.mjs:154` diese Menge exakt prüft. fr fällt auf en zurück.


## Karten-Spezifikationen

Konvention: Jede Komposition listet ALLE Knoten in DOM-Reihenfolge. `·` = Attribut nicht gesetzt. Alle Zahlen sind viewBox-Einheiten.

### items

- **Zielbild:** „Unten rechts über meinen Item-Slots steht mein nächstes Itemziel mit Goldbalken, fehlendem Gold und den Komponenten darunter.“
- **Positionsanker:** `#panel`, Default `PANEL_ANCHOR.panel` fx 1054/1920, fy 766/1080 (`ui/overlay.js:113`) → Miniatur x 4+0,549·72 = 43,5; y 18+0,709·40 = 46,4 → Akzentfläche H bei (44, 43), 16×8, direkt über der HUD-Landmarke K4.
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Platte | `#panel` (`ui/overlay.html:321`) |
| 2 | Zielzeile: Icon, Namensbalken, Fortschrittsbalken, `−842 g` | `.orow` mit `.icon`/`.name`, `.bar`/`.fill`, `.gold` (`ui/overlay.js:288-292`, `:332-335`) |
| 3 | Komponente 1, eingerückt, gekauft `✓` | `.orow.comp` (`ui/overlay.html:120-121`), `done` → `✓` (`ui/overlay.js:288-289`) |
| 4 | Komponente 2, eingerückt, `−575 g` | `.orow.comp` mit eigenem Fehlbetrag (`ui/overlay.js:383-386`) |

- **Komposition:**

| # | tag | x | y | w | h | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.items` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-outline | |
| 6 | rect | 44 | 43 | 16 | 8 | | preview-accent-fill | H |
| 7 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 8 | rect | 100 | 28 | 164 | 76 | | preview-frame | Platte |
| 9 | rect | 108 | 36 | 16 | 16 | | preview-outline | Ziel-Icon |
| 10 | rect | 130 | 37 | 60 | 4 | | preview-muted-fill | Zielname |
| 11 | rect | 130 | 46 | 80 | 4 | | preview-outline | `.bar` |
| 12 | rect | 130 | 46 | 48 | 4 | | preview-value-fill | `.fill` 60 % |
| 13 | text | 256 | 50 | · | · | text-anchor=end | preview-text | `−842 g` |
| 14 | rect | 120 | 60 | 12 | 12 | | preview-outline | Komponente 1 |
| 15 | rect | 138 | 61 | 44 | 3 | | preview-muted-fill | Name |
| 16 | rect | 138 | 67 | 72 | 3 | | preview-outline | `.bar` |
| 17 | rect | 138 | 67 | 72 | 3 | | preview-value-fill | `.fill` 100 % |
| 18 | text | 256 | 71 | · | · | text-anchor=end | preview-text | `✓` |
| 19 | rect | 120 | 80 | 12 | 12 | | preview-outline | Komponente 2 |
| 20 | rect | 138 | 81 | 36 | 3 | | preview-muted-fill | Name |
| 21 | rect | 138 | 87 | 72 | 3 | | preview-outline | `.bar` |
| 22 | rect | 138 | 87 | 29 | 3 | | preview-value-fill | `.fill` 40 % |
| 23 | text | 256 | 91 | · | · | text-anchor=end | preview-text | `−575 g` |
| 24 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 25 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 26 | rect | 4 | 79 | 7 | 7 | | preview-value-fill | Swatch L1 |
| 27 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.progress` |

Prüfung: `−842 g` hat 6 Zeichen · 6,6 = 40 → Start x 216 > Balkenende 210. Alle rect-Kanten ≤ 276.

- **Legende/Callouts:** L0 „Location“ (Akzentfläche) erklärt H. L1 „Progress“ (weiße Fläche) erklärt `.fill`. Kein Pfeil; K1 nennt den Ort in Worten.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0, L1 | i18n-key |
| `−842 g`, `✓`, `−575 g` | sample-value (Format `−N g` wie `ui/overlay.js:292`) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.items` | Above item slots, bottom right | Über den Item-Slots, unten rechts | Sobre los objetos, abajo derecha | 아이템 슬롯 위, 오른쪽 아래 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent-fill`, `preview-muted-fill`, `preview-value-fill`, `preview-text`. Keine weitere CSS-Regel nötig.
- **Ehrlichkeits-Hinweis:** Keine Itemnamen und keine Item-Icons, nur Platzhalter. Goldwerte sind Beispielwerte (K2). Die Caption sagt weiterhin „Uses the current build when available“, also kein Versprechen eines Ziels ohne gespeicherten Build (`ui/overlay.js:362-366` zeigt dann nur Gold und Hinweis).


### skills

- **Zielbild:** „Unten in der Mitte über meiner Skillleiste zeigt mir das Overlay, welche Taste (Q/W/E/R) ich als Nächstes steigern soll.“
- **Positionsanker:** `#skills`, Default `PANEL_ANCHOR.skills` fx 640/1920, fy 846/1080 (`ui/overlay.js:112`) → Miniatur x 4+0,333·72 = 28; y 18+0,783·40 = 49,3 → H bei (28, 46), 18×5, direkt über der HUD-Landmarke K4 (Skillleiste).
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Platte | `#skills` (`ui/overlay.html:322`) |
| 2 | Titel „Skill order“ | `.op-title` mit `overlay.panel.skills` (`ui/overlay.js:653-656`) |
| 3 | vier quadratische Tasten Q/W/E/R | `.sk-keys` / `.sk-key` (`ui/overlay.js:657-665`, `ui/overlay.html:162-175`) |
| 4 | E hervorgehoben | `.sk-key.next` (`ui/overlay.html:176`) |
| 5 | Zeile „Next: E“ | `.sk-next` (`ui/overlay.js:667-675`) |

- **Komposition:**

| # | tag | x | y | w | h | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.skills` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-outline | |
| 6 | rect | 28 | 46 | 18 | 5 | | preview-accent-fill | H |
| 7 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 8 | rect | 112 | 30 | 140 | 72 | | preview-frame | Platte |
| 9 | text | 122 | 44 | · | · | text-anchor=start | preview-label | i18n `overlay.panel.skills` |
| 10 | rect | 122 | 52 | 24 | 22 | | preview-outline | Q |
| 11 | text | 134 | 67 | · | · | text-anchor=middle | preview-muted-text | `Q` |
| 12 | rect | 154 | 52 | 24 | 22 | | preview-outline | W |
| 13 | text | 166 | 67 | · | · | text-anchor=middle | preview-muted-text | `W` |
| 14 | rect | 186 | 52 | 24 | 22 | | preview-accent | E (`.next`) |
| 15 | text | 198 | 67 | · | · | text-anchor=middle | preview-text | `E` |
| 16 | rect | 218 | 52 | 24 | 22 | | preview-outline | R |
| 17 | text | 230 | 67 | · | · | text-anchor=middle | preview-muted-text | `R` |
| 18 | text | 122 | 92 | · | · | text-anchor=start | preview-label | i18n `settings.preview.next` |
| 19 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 20 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 21 | rect | 4 | 79 | 7 | 7 | | preview-accent | Swatch L1 |
| 22 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.next` |

Breitenprüfung Titel: längste Fassung es „Orden de habilidades“ 20 · 6 = 120 → 122..242 < 252. `settings.preview.next` de „Als Nächstes: E“ 15 · 6 = 90 → 122..212.

- **Legende/Callouts:** L0 „Location“ erklärt H über der Skillleiste. L1 „Next skill“ (Akzentrahmen) erklärt die hervorgehobene Taste. Keine Linie.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0, L1, `overlay.panel.skills` (bestehend, im echten Panel benutzt), `settings.preview.next` (bestehend) | i18n-key |
| `Q`, `W`, `E`, `R` | sample-value (feste Tastennamen, wie `ui/overlay.js:659`) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.skills` | Above skill bar, bottom center | Über der Skillleiste, unten Mitte | Sobre las habilidades, abajo | 스킬 바 위, 아래 중앙 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent-fill`, `preview-accent`, `preview-text`, `preview-muted-text`. Keine weitere CSS-Regel.
- **Ehrlichkeits-Hinweis:** Das echte Panel erscheint nur, wenn eine Skill-Reihenfolge gespeichert ist (`ui/overlay.js:631-636`, „nothing is guessed“). Die Caption behält „Example:“. E ist Beispiel, keine Empfehlung für einen Champion. Die Akzentfarbe ist eine Verdeutlichung: Echt ist `.sk-key.next` weiß mit stärkerer Kante, nicht rot (siehe Offene Punkte).


### itemdiff

- **Zielbild:** „Oben links unter dem Scoreboard vergleicht das Overlay das Item-Gold beider Teams; ein Pfeil zeigt, wer vorne liegt.“
- **Positionsanker:** `#itemdiff`, Default `PANEL_ANCHOR.itemdiff` fx 62/1920, fy 168/1080 (`ui/overlay.js:110`) → Miniatur x 4+0,032·72 = 6,3; y 18+0,156·40 = 24,2 → H bei (6, 22), 16×8.
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Platte | `#itemdiff` / `.item-diff` (`ui/overlay.html:323`, `ui/item-diff.js:260`) |
| 2 | Titel | `.item-diff__title` mit `overlay.panel.itemdiff` (`ui/item-diff.js:261-264`) |
| 3 | Summe links + Teamname | `.item-diff__sum`, `.item-diff__team-label` mit `overlay.itemdiff.ally` (`ui/item-diff.js:218-220`, `:268`) |
| 4 | Pfeil zum führenden Team + Differenz | `.item-diff__arrow` (`ARROW_PATH`, gedreht für links, `ui/item-diff.js:22`, `:244-249`), `.item-diff__delta-text` `+N` |
| 5 | Summe rechts + Teamname | dito mit `overlay.itemdiff.enemy` |
| 6 | Kills-Zeile | `.item-diff__kills` (`ui/item-diff.js:274-279`) |
| 7 | 5 Paarzeilen: Porträt + Item-Slots je Seite | `.item-diff__row` × 5 (`ui/item-diff.js:282-288`) |

- **Komposition:**

| # | tag | x | y | w | h | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.itemdiff` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-outline | |
| 6 | rect | 6 | 22 | 16 | 8 | | preview-accent-fill | H |
| 7 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 8 | rect | 94 | 22 | 176 | 90 | | preview-frame | Platte |
| 9 | text | 100 | 33 | · | · | text-anchor=start | preview-label | i18n `overlay.panel.itemdiff` |
| 10 | text | 100 | 49 | · | · | text-anchor=start | preview-text | `12400` |
| 11 | path | · | · | · | · | d=`M160 46L166 42L166 50Z` | preview-accent-fill | Pfeil nach links |
| 12 | text | 172 | 49 | · | · | text-anchor=start | preview-accent-text | `+2300` |
| 13 | text | 264 | 49 | · | · | text-anchor=end | preview-text | `10100` |
| 14 | text | 100 | 61 | · | · | text-anchor=start | preview-label | i18n `overlay.itemdiff.ally` |
| 15 | text | 264 | 61 | · | · | text-anchor=end | preview-label | i18n `overlay.itemdiff.enemy` |
| 16 | text | 100 | 74 | · | · | text-anchor=start | preview-text | `7` |
| 17 | text | 182 | 74 | · | · | text-anchor=middle | preview-label | i18n `overlay.itemdiff.kills` |
| 18 | text | 264 | 74 | · | · | text-anchor=end | preview-text | `5` |
| 19 | rect | 100 | 80 | 5 | 5 | | preview-outline | Zeile 1 Porträt links |
| 20 | rect | 108 | 81 | 50 | 3 | | preview-muted-fill | Zeile 1 Slots links |
| 21 | rect | 206 | 81 | 50 | 3 | | preview-muted-fill | Zeile 1 Slots rechts |
| 22 | rect | 259 | 80 | 5 | 5 | | preview-outline | Zeile 1 Porträt rechts |
| 23 | rect | 100 | 86 | 5 | 5 | | preview-outline | Zeile 2 |
| 24 | rect | 108 | 87 | 50 | 3 | | preview-muted-fill | |
| 25 | rect | 206 | 87 | 50 | 3 | | preview-muted-fill | |
| 26 | rect | 259 | 86 | 5 | 5 | | preview-outline | |
| 27 | rect | 100 | 92 | 5 | 5 | | preview-outline | Zeile 3 |
| 28 | rect | 108 | 93 | 50 | 3 | | preview-muted-fill | |
| 29 | rect | 206 | 93 | 50 | 3 | | preview-muted-fill | |
| 30 | rect | 259 | 92 | 5 | 5 | | preview-outline | |
| 31 | rect | 100 | 98 | 5 | 5 | | preview-outline | Zeile 4 |
| 32 | rect | 108 | 99 | 50 | 3 | | preview-muted-fill | |
| 33 | rect | 206 | 99 | 50 | 3 | | preview-muted-fill | |
| 34 | rect | 259 | 98 | 5 | 5 | | preview-outline | |
| 35 | rect | 100 | 104 | 5 | 5 | | preview-outline | Zeile 5 |
| 36 | rect | 108 | 105 | 50 | 3 | | preview-muted-fill | |
| 37 | rect | 206 | 105 | 50 | 3 | | preview-muted-fill | |
| 38 | rect | 259 | 104 | 5 | 5 | | preview-outline | |
| 39 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 40 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 41 | rect | 4 | 79 | 7 | 7 | | preview-accent-fill | Swatch L1 |
| 42 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.difference` |

Breitenprüfung: Titel es „Diferencia de objetos“ 21·6 = 126 → 100..226. Teamnamen de „Eigenes Team“ 72 → 100..172; es „Equipo rival“ 72 → 192..264; Lücke ≥ 20. Kills es „Asesinatos“ 60 → 152..212. Zeilen enden bei y 109 < 112.

- **Legende/Callouts:** L0 „Location“ erklärt H oben links. L1 „Difference“ erklärt Pfeil und `+2300`. Beide L-Swatches sind Akzentflächen; sie unterscheiden sich durch Form (Rechteck) und Text. Zur Eindeutigkeit siehe Offene Punkte.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0, L1, `overlay.panel.itemdiff`, `overlay.itemdiff.ally`, `overlay.itemdiff.enemy`, `overlay.itemdiff.kills` (alle bestehend, im echten Panel benutzt) | i18n-key |
| `12400`, `+2300`, `10100`, `7`, `5` | sample-value (ganze Goldzahl wie `whole()`, `ui/item-diff.js:144`, `:242`) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.itemdiff` | Below scoreboard, top left | Unter dem Scoreboard, oben links | Bajo el marcador, arriba izq. | 점수판 아래, 왼쪽 위 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent-fill`, `preview-accent-text`, `preview-muted-fill`, `preview-text`. Keine weitere CSS-Regel.
- **Ehrlichkeits-Hinweis:** Keine Champion-Porträts und keine Item-Icons, nur Platzhalter. Zahlen sind Beispielwerte (K2). Echt färbt das Overlay die Differenz mit `--state-success`/`--state-danger` (`ui/item-diff.css:91-92`); die Vorschau nutzt den Akzent nur als Hervorhebung. Bei fehlenden Daten zeigt das echte Panel „Incomplete data“ ohne Pfeil (`ui/item-diff.js:229-236`); die Vorschau zeigt den vollständigen Fall.


### timers

- **Zielbild:** „Am linken Bildschirmrand läuft eine senkrechte Zeitachse: Jetzt ist unten, Respawns stehen darüber, und ein Ereignis klappt als Zeile auf.“
- **Positionsanker:** `#timers`, Default `PANEL_ANCHOR.timers` fx 40/1920, fy 240/1080 (`ui/overlay.js:109`); Achsenhöhe 561/1080 (`ui/overlay.js:477`) → Miniatur x 4+0,021·72 = 5,5; y 18+0,222·40 = 26,9; Höhe 0,52·40 = 21 → H als schmaler Streifen (6, 26) 4×21. Zusätzlich Badges auf der Minimap (`#minimap-timers`, `ui/overlay.html:330`) → K5 in `preview-accent` („Also here“).
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | senkrechte Achse | `.tmx-line` (`ui/overlay.html:212`) |
| 2 | Jetzt-Strich unten + „NOW“ | `.tmx-now`, `.tmx-nowlbl` mit `overlay.timers.now` (`ui/overlay.js:583-585`, `ui/overlay.html:214-218`) |
| 3 | ruhige Marker mit Zeit + Name (Drache 1:24, Baron 3:10) | `.tmx-mark` + `.tmx-quiet` „`val LBL`“ (`ui/overlay.js:588-597`); Höhe nach `axisY` (`ui/overlay.js:488-491`) |
| 4 | aufgeklappte Zeile (gegnerischer Tod, 0:18) | `.tmx-row.enemy` mit `.tmx-lbl` (Champion) und rotem `.tmx-val` (`ui/overlay.js:598-613`, `ui/overlay.html:232-245`); Tode sind immer Ereignisse (`ui/overlay.js:493-495`) |
| 5 | roter Marker der Zeile | `.tmx-mark.enemy` (`ui/overlay.html:222`) |

Achsengeometrie der Lupe: Achse y 26 (Horizont 360 s) bis y 96 (jetzt); `y = 96 − rem/360·70` → 84 s → 79,7; 190 s → 59,1; 18 s → 92,5.

- **Komposition:**

| # | tag | x / x1 | y / y1 | w / x2 | h / y2 | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.timers` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-accent | Minimap-Badges |
| 6 | rect | 6 | 26 | 4 | 21 | | preview-accent-fill | H |
| 7 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 8 | line | x1=104 | y1=26 | x2=104 | y2=96 | | preview-frame | Achse |
| 9 | line | x1=98 | y1=96 | x2=112 | y2=96 | | preview-frame | Jetzt-Strich |
| 10 | rect | 104 | 79 | 11 | 1 | | preview-outline | Marker Drache |
| 11 | text | 122 | 83 | · | · | text-anchor=start | preview-label | `1:24` |
| 12 | text | 150 | 83 | · | · | text-anchor=start | preview-label | i18n `minimap.dragon` |
| 13 | rect | 104 | 59 | 11 | 1 | | preview-outline | Marker Baron |
| 14 | text | 122 | 63 | · | · | text-anchor=start | preview-label | `3:10` |
| 15 | text | 150 | 63 | · | · | text-anchor=start | preview-label | i18n `minimap.baron` |
| 16 | line | x1=104 | y1=93 | x2=116 | y2=93 | | preview-accent | Marker gegn. Tod |
| 17 | rect | 116 | 86 | 150 | 14 | | preview-frame | `.tmx-row` |
| 18 | rect | 122 | 91 | 56 | 4 | | preview-muted-fill | Championname |
| 19 | text | 260 | 97 | · | · | text-anchor=end | preview-accent-text | `0:18` |
| 20 | text | 104 | 108 | · | · | text-anchor=start | preview-label | i18n `overlay.timers.now` |
| 21 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 22 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 23 | rect | 4 | 79 | 7 | 7 | | preview-accent | Swatch L1 |
| 24 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.alsoHere` |
| 25 | rect | 4 | 93 | 7 | 1.5 | | preview-accent-fill | Swatch L2 (Linie als Fläche, damit genau 3 `line` bleiben) |
| 26 | text | 14 | 98 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.enemy` |

Genau 3 `line` (#8, #9, #16). Zeitreihenfolge im DOM: `1:24`, `3:10`, `0:18`.
Breitenprüfung: `1:24` 24 → 122..146; Name ab 150, längste es „Dragón“/„Barón“ 36 → 186. „JETZT“ 30 → 104..134.

- **Legende/Callouts:** L0 „Location“ erklärt den Streifen am linken Rand. L1 „Also here“ erklärt die Akzent-Minimap. L2 „Enemy“ erklärt roten Marker und roten Wert; Rot ist im echten Overlay für gegnerische Timer und Objectives unter 30 s reserviert (`ui/overlay.html:221-222`).
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0–L2, `minimap.dragon`, `minimap.baron`, `overlay.timers.now` | i18n-key |
| `1:24`, `3:10`, `0:18` | sample-value (Format m:ss) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.timers` | Left edge timeline, minimap | Zeitachse links, Minimap | Línea de tiempo izq., minimapa | 왼쪽 타임라인, 미니맵 |
| `settings.preview.legend.enemy` | Enemy | Gegner | Rival | 적 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent`, `preview-accent-fill`, `preview-accent-text`, `preview-muted-fill`. Keine weitere CSS-Regel. Kein `settings.preview.inhibitor`.
- **Ehrlichkeits-Hinweis:** Keine Inhibitor-Zeile (eigene Karte). Namen der Toten sind Platzhalter. Werte sind statische Beispiele (K2); Timer entstehen echt nur aus Live-Spielereignissen (`settings.overlay.cards.timersDescription`). Herald und Grubs fehlen bewusst, weil `ui/minimap-timers.js:33-58` nur Drache, Baron und Tode erzeugt.


### inhibitors

- **Zielbild:** „Wenn ein Inhibitor fällt, steht der Respawn-Countdown direkt auf der Minimap an seiner Stelle; dieselbe Zeit erscheint auch in der Zeitachse links.“
- **Positionsanker:** kein eigenes Panel (`ui/shared.js:938-941`, `movable: false`). Hauptort ist die Minimap (`#inhibitor-timers`, `ui/overlay.html:331`) → K5 als `preview-accent-fill`. Zusätzlich gibt es eine Zeile in der Zeitachse (`ui/overlay.js:450-466`) → Streifen am linken Rand wie bei `timers` in `preview-accent` („Also here“).
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Minimap (Spielkontext), Basen unten links / oben rechts | Minimap des Spiels; Orientierung laut `src-tauri/src/jungle_map.rs:12-13` |
| 2 | Countdown `0:28` an der Label-Position ORDER mid | `.inhibitor-timer` (`ui/inhibitor-timers.js:120`), Position `INHIBITOR_ANCHORS_280["ORDER:mid"]` (`ui/minimap-geometry.js:50-57`) |
| 3 | Countdown `4:12` an der Label-Position CHAOS top | dito, `"CHAOS:top"` |

Lupe: Minimap 84×84 bei (140, 24), Maßstab 84/280 = 0,3. Label-Mitte x = 140 + (left+12)·0,3; Grundlinie y = 24 + top·0,3 + 8. ORDER:mid (56, 207) → x 160,4 / y 94,1. CHAOS:top (196, 26) → x 202,4 / y 39,8.

- **Komposition:**

| # | tag | x | y | w | h | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.inhibitors` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-accent-fill | Hauptort Minimap |
| 6 | rect | 6 | 26 | 4 | 21 | | preview-accent | Zeitachse „Also here“ |
| 7 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 8 | rect | 140 | 24 | 84 | 84 | | preview-outline | Minimap |
| 9 | rect | 142 | 96 | 10 | 10 | | preview-outline | blaue Basis |
| 10 | rect | 212 | 26 | 10 | 10 | | preview-outline | rote Basis |
| 11 | text | 160 | 94 | · | · | text-anchor=middle | preview-text | `0:28` |
| 12 | text | 200 | 40 | · | · | text-anchor=middle | preview-text | `4:12` |
| 13 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 14 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 15 | rect | 4 | 79 | 7 | 7 | | preview-accent | Swatch L1 |
| 16 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.alsoHere` |

Kollisionsprüfung: `0:28` 26,4 breit → 146,8..173,2, y 86..94; blaue Basis beginnt bei y 96. `4:12` → 186,8..213,2, y 32..40; rote Basis beginnt bei x 212: Überlappung 1,2 bei y 32..36. **Bindend: `4:12` auf x 198** → 184,8..211,2. Zeile #12 ist mit x=198 zu bauen. Reihenfolge der Zeiten im DOM: `0:28`, `4:12`.
Jeder direkte Kindknoten hat genau eine `preview-`-Klasse und weder `style` noch `fill` noch `stroke`.

- **Legende/Callouts:** L0 „Location“ (Akzentfläche) zeigt auf die Minimap-Landmarke K5. L1 „Also here“ (Akzentrahmen) zeigt auf den Zeitachsen-Streifen. Kein Pfeil.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0, L1 | i18n-key |
| `0:28`, `4:12` | sample-value (m:ss, wie `formatLabel`, `ui/inhibitor-timers.js:74`) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.inhibitors` | On the minimap, also timeline | Auf der Minimap und Zeitachse | En el minimapa y la línea | 미니맵 위, 타임라인에도 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent`, `preview-accent-fill`, `preview-text`. Keine weitere CSS-Regel.
- **Ehrlichkeits-Hinweis:** Keine Inhibitor-Gebäude und keine „zerstört“-Symbole, weil das Overlay nur die Zahl zeichnet. Beide Zeiten in neutralem `preview-text`, denn die Färbung der Minimap-Zahl unter 30 s ist nicht belegt (nur die Zeitachse färbt, `ui/overlay.js:462`). Start nur durch ein Live-Ereignis plus 300 s (`ui/inhibitor-timers.js:2`, `:12`); die Caption sagt „Static sample values“. Label-Positionen sind die OP.GG-Referenz, keine gemessenen Gebäudezentren (`ui/minimap-geometry.js:41-46`).


### augments

- **Zielbild:** „Bei der Augment-Wahl liegt auf jeder angebotenen Karte ein kleines Tier-Badge (S/A/…), durchklickbar; Karten ohne Bewertung bekommen keins.“
- **Positionsanker:** `#augment-badges` (`ui/overlay.html:339`) liegt über dem ganzen Bildschirm; jedes Badge sitzt horizontal mittig auf seiner Karte und vertikal am unteren Rand des Beschreibungsfelds (`DESC_BOTTOM_FRACTION = 0.85`, `ui/augment-selection.js:49`, `:98-112`). Miniatur: drei Karten-Markierungen in der Bildschirmmitte, H = drei Akzentflächen.
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | drei Spielkarten (Spielkontext) | Augment-Auswahlkarten des Spiels, `cardRectPx` (`ui/augment-selection.js:80-88`) |
| 2 | Badge-Platte je Karte | `.aug-badge` mit 1 px Rahmen (`ui/overlay.html:251-271`) |
| 3 | Tier-Kante links in Tier-Farbe | `border-left: 2px solid var(--aug-tone)` (`ui/overlay.html:262`, `:281-285`) |
| 4 | Tier-Buchstabe | `.aug-badge-tier.tier-badge` (`ui/augment-selection.js:174`) |
| 5 | Kontextzeile (Platzhalter) | `.aug-badge-context` „For {champion}“/„General“ (`ui/augment-selection.js:153-156`) |

- **Komposition:**

| # | tag | x / cx | y / cy | w / r | h | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.augments` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-outline | |
| 6 | rect | 25 | 26 | 6 | 14 | | preview-accent-fill | H Karte 1 |
| 7 | rect | 33 | 26 | 6 | 14 | | preview-accent-fill | H Karte 2 |
| 8 | rect | 41 | 26 | 6 | 14 | | preview-accent-fill | H Karte 3 |
| 9 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 10 | rect | 100 | 24 | 50 | 86 | | preview-outline | Karte 1 |
| 11 | circle | cx=125 | cy=46 | r=10 | · | | preview-outline | Kartenbild 1 |
| 12 | rect | 108 | 64 | 34 | 3 | | preview-muted-fill | Kartentitel 1 |
| 13 | rect | 158 | 24 | 50 | 86 | | preview-outline | Karte 2 |
| 14 | circle | cx=183 | cy=46 | r=10 | · | | preview-outline | Kartenbild 2 |
| 15 | rect | 166 | 64 | 34 | 3 | | preview-muted-fill | Kartentitel 2 |
| 16 | rect | 216 | 24 | 50 | 86 | | preview-outline | Karte 3 |
| 17 | circle | cx=241 | cy=46 | r=10 | · | | preview-outline | Kartenbild 3 |
| 18 | rect | 224 | 64 | 34 | 3 | | preview-muted-fill | Kartentitel 3 |
| 19 | rect | 104 | 88 | 42 | 14 | | preview-frame | Badge 1 |
| 20 | rect | 104 | 88 | 2 | 14 | | preview-tier-s | Tier-Kante 1 |
| 21 | text | 114 | 99 | · | · | text-anchor=middle | preview-tier-s | `S` |
| 22 | rect | 122 | 93 | 20 | 3 | | preview-muted-fill | Kontext 1 |
| 23 | rect | 162 | 88 | 42 | 14 | | preview-frame | Badge 2 |
| 24 | rect | 162 | 88 | 2 | 14 | | preview-tier-s | Tier-Kante 2 |
| 25 | text | 172 | 99 | · | · | text-anchor=middle | preview-tier-s | `S` |
| 26 | rect | 180 | 93 | 20 | 3 | | preview-muted-fill | Kontext 2 |
| 27 | rect | 220 | 88 | 42 | 14 | | preview-frame | Badge 3 |
| 28 | rect | 220 | 88 | 2 | 14 | | preview-tier-a | Tier-Kante 3 |
| 29 | text | 230 | 99 | · | · | text-anchor=middle | preview-tier-a | `A` |
| 30 | rect | 238 | 93 | 20 | 3 | | preview-muted-fill | Kontext 3 |
| 31 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 32 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 33 | rect | 4 | 79 | 7 | 7 | | preview-tier-s | Swatch L1 |
| 34 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.tier` |

Die Tier-Kante ist ein gefülltes 2er-Rechteck wie das echte `border-left`. Damit nutzt keine Vorschau mehr `preview-tier-s-outline`/`preview-tier-a-outline`; beide Regeln werden entfernt (Clean Cutover, verbindlich; überschreibt den Satz „erhalten stroke-width: 2“ in `01-grammatik.md`).
Tier-Buchstaben: alle `y = 99`, x 114 < 172 < 230. Kein Anker-, Tag- oder Legendentext ist ein einzelnes Zeichen aus `[SABCD–]`.

- **Legende/Callouts:** L0 „Location“ erklärt die drei Akzentflächen in der Bildschirmmitte. L1 „Tier“ (Tier-S-Fläche) erklärt die farbige Kante und den Buchstaben.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0, L1 | i18n-key |
| `S`, `S`, `A` | sample-value (Tier-Buchstaben) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.augments` | On the augment choice cards | Auf den Augment-Auswahlkarten | Sobre las cartas de aumento | 증강 선택 카드 위 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent-fill`, `preview-muted-fill`, `preview-tier-s`, `preview-tier-a`. Keine weitere CSS-Regel.
- **Ehrlichkeits-Hinweis:** Keine Pickrate, kein `%`, kein `WR`/`PR`, keine Champion- oder Augmentnamen (Kontextzeile nur Platzhalter). Alle drei Karten tragen ein Badge, weil es ein Beispiel ist; die Caption behält „Unknown data stays unrated“. Badges entstehen nur per Bildschirmaufnahme nach Opt-in (`settings.overlay.cards.augmentsDescription`). Kein Screenshot.


### loadscreen

- **Zielbild:** „Während das Spiel lädt, liegt ein eigenes Fenster über dem Ladebildschirm; an der linken Bildkante jeder der 10 Champion-Karten steht ein senkrechter Streifen mit Rolle, Rang, Winrate, Form und KDA.“
- **Positionsanker:** eigenes Vollbild-Fenster `#stage` (`ui/loadscreen.html:43`), kein Ingame-HUD, daher **ohne K4/K5**. Raster aus `CARD = { w: 337, gapX: 58, left: 316, top1: 91, top2: 790, art: 502, baseW: 2560, baseH: 1440 }` (`ui/loadscreen.js:7`), Maßstab 72/2560 bzw. 40/1440 → Karten-x 13/24/35/46/57, Breite 9.5; Reihen y 20.5 und 40, Höhe 14. Das eigene Team steht immer oben (`ui/loadscreen.js:90-92`). H = Akzent-Kante links an jeder Karte (Streifen `trk`).
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Miniatur: 2×5 Champion-Karten | Ladebildschirm-Karten, Geometrie `CARD` (`ui/loadscreen.js:7`, `:84-101`) |
| 2 | Akzent-Kante je Karte | `.trk` an der linken Bildkante (`ui/loadscreen.js:66-70`) |
| 3 | Lupe: eine Karte mit Porträt-Platzhalter | Champion-Karte des Spiels |
| 4 | senkrechter Streifen | `.trk` mit `.trk-bg`/`.trk-edge` (`ui/loadscreen.js:66-69`) |
| 5 | Felder untereinander | `f-role`, `f-rank`, `f-wr`, `f-form`, `f-kda` (`ui/loadscreen.js:52-64`) |
| 6 | Siegesfolge | `f-run` mit `+`/`.` (`ui/loadscreen.js:74-78`) |

- **Komposition:**

| # | tag | x / x1 | y / y1 | w / x2 / r | h / y2 | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.loadscreen` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | Monitor |
| 4–8 | rect | 13 / 24 / 35 / 46 / 57 | 20.5 | 9.5 | 14 | | preview-outline | Karten oben (eigenes Team) |
| 9–13 | rect | 13 / 24 / 35 / 46 / 57 | 40 | 9.5 | 14 | | preview-outline | Karten unten |
| 14–18 | line | x1=x2=14 / 25 / 36 / 47 / 58 | y1=21.5 | · | y2=33.5 | | preview-accent | H oben |
| 19–23 | line | x1=x2=14 / 25 / 36 / 47 / 58 | y1=41 | · | y2=53 | | preview-accent | H unten |
| 24 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 25 | rect | 150 | 24 | 64 | 86 | | preview-outline | Lupe: Karte |
| 26 | circle | cx=198 | cy=52 | r=12 | · | | preview-outline | Porträt |
| 27 | rect | 188 | 96 | 20 | 3 | | preview-muted-fill | Championname |
| 28 | rect | 150 | 24 | 32 | 86 | | preview-frame | `.trk` |
| 29 | text | 166 | 38 | · | · | text-anchor=middle | preview-text | `M` |
| 30 | text | 166 | 52 | · | · | text-anchor=middle | preview-text | `E2` |
| 31 | text | 166 | 66 | · | · | text-anchor=middle | preview-text | `54%` |
| 32 | text | 166 | 80 | · | · | text-anchor=middle | preview-text | `3/5` |
| 33 | text | 166 | 94 | · | · | text-anchor=middle | preview-text | `3.4` |
| 34 | text | 166 | 106 | · | · | text-anchor=middle | preview-label | `+.++.` |
| 35 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 36 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |

Je eine Zeile der Gruppen 4–8, 9–13, 14–18, 19–23 entspricht einem Knoten (einzeln bauen, z. B. Schleife). Reihenfolge links → rechts.
Zählung `rect`: 1 (#3) + 10 (#4–13) + 1 (#24) + 1 (#25) + 1 (#27) + 1 (#28) + 1 (#35) = **16**; max. x+width = 276 (#24). `line` = 10. Breitenprüfung: `54%` 19,8 → 156..176 innerhalb Streifen 150..182; `+.++.` 30 → 151..181.

- **Legende/Callouts:** L0 „Location“ erklärt die Akzent-Kanten an allen 10 Miniatur-Karten = Streifen pro Spieler. Die Lupe zeigt den Streifen einer Karte; kein Pfeil.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0 | i18n-key |
| `M` (Rolle), `E2` (Rang + Division), `54%` (Champion-Winrate), `3/5` (Form), `3.4` (KDA), `+.++.` (Folge) | sample-value, Formate wie `ROLE`, `rankShort`, `form`, KDA `toFixed(1)` (`ui/loadscreen.js:8-10`, `:27-33`, `:42-46`, `:61-62`) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.loadscreen` | Own window over loading screen | Eigenes Fenster über Ladebild | Ventana propia sobre la carga | 로딩 화면 위 별도 창 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent`, `preview-accent-fill`, `preview-muted-fill`, `preview-text`. Keine weitere CSS-Regel.
- **Ehrlichkeits-Hinweis:** Keine Spieler- oder Championnamen. Die Felder erscheinen nur, wenn sie in den Details eingeschaltet sind und Daten vorliegen (`fieldOn`, Rückgabe `null` ohne Felder, `ui/loadscreen.js:50-65`). Der Streifen erscheint nur bei verifizierter 16:9-Geometrie oder Kalibrierung (`ui/loadscreen.js:81-86`). Die Caption korrigiert „below champion portraits“ zu „on the left edge“ (siehe Captions), denn `.trk` sitzt an der linken Bildkante.


### jungler

- **Zielbild:** „Oben in der Mitte nennt ein Panel, wo der gegnerische Jungler zuletzt gesehen wurde; auf der Minimap liegt eine gestrichelte Schätzfläche, keine Live-Position.“
- **Positionsanker:** Panel `#jungler`, Default `PANEL_ANCHOR.jungler` fx 0.37, fy 0.2 (`ui/overlay.js:114`) → Miniatur x 4+0,37·72 = 30,6; y 18+0,2·40 = 26 → H (31, 24) 16×6. Heatmap über der Minimap (`#jungler-heatmap`, `ui/overlay.html:333-337`) → K5 als `preview-accent` („Also here“).
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Panel-Platte | `#jungler` (`ui/overlay.html:326`) |
| 2 | Titel „Enemy jungler“ | `.op-title` mit `jungle.panel.title` (`ui/jungle-tracker.js:716`) |
| 3 | Porträt + Name (Platzhalter) + Status-Chip | `.ov-jungler` mit Kopf, `.ov-jungler__name`, `.ov-jungler__chip` (`ui/jungle-tracker.js:631-646`) |
| 4 | Detailzeile „Last seen: …“ | `.ov-jungler__detail` mit `jungle.panel.lastSeen` (`ui/jungle-tracker.js:195`, `:200-201`, `:648`) |
| 5 | Minimap mit gestrichelter Schätzfläche | `#jungler-heatmap-canvas` (Heatmap = Schätzung, `ui/jungle-tracker.js:5-7`; `jungle.estimate.note`) |

- **Komposition:**

| # | tag | x / cx | y / cy | w / r | h | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.jungler` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-accent | Heatmap-Ort |
| 6 | rect | 31 | 24 | 16 | 6 | | preview-accent-fill | H Panel |
| 7 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 8 | text | 94 | 30 | · | · | text-anchor=start | preview-label | i18n `jungle.panel.title` (Kopfzeile über Panel und Minimap) |
| 9 | rect | 94 | 34 | 104 | 40 | | preview-frame | Panel |
| 10 | rect | 100 | 40 | 14 | 14 | | preview-outline | Porträt |
| 11 | rect | 120 | 43 | 36 | 4 | | preview-muted-fill | Championname |
| 12 | rect | 160 | 41 | 32 | 10 | | preview-outline | Status-Chip |
| 13 | text | 176 | 49 | · | · | text-anchor=middle | preview-label | `24s` |
| 14 | rect | 100 | 61 | 70 | 3 | | preview-muted-fill | Detailzeile „Last seen …“ |
| 15 | rect | 206 | 34 | 64 | 64 | | preview-outline | Minimap |
| 16 | path | · | · | · | · | d=`M214 62L232 50L252 58L254 76L236 88L216 80Z` | preview-estimate | Schätzfläche |
| 17 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 18 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 19 | rect | 4 | 79 | 7 | 7 | | preview-accent | Swatch L1 |
| 20 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.alsoHere` |
| 21 | rect | 4 | 91 | 7 | 7 | | preview-estimate | Swatch L2 |
| 22 | text | 14 | 98 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.estimate` |

Breitenprüfung Titel: Kopfzeile über die ganze Lupenbreite; de „Gegnerischer Jungler“ 20·6 = 120 → 94..214 < 270. `24s` 18 → 167..185 im Chip 160..192. Schätzfläche bleibt in 214..254 × 50..88 innerhalb der Minimap 206..270 × 34..98.
**Review-Korrektur (2026-10-19):** Kein Punkt „letzte Sichtung“ auf der Minimap. Die echte Heatmap-Ebene malt nur Wahrscheinlichkeitszellen plus Schätz-Tag (`ui/jungle-tracker.js:747-750`); die letzte Sichtung existiert nur als Panel-Text (`ui/jungle-tracker.js:195-201`). Deshalb entfallen Knoten „letzte Sichtung“ und Legende L3 sowie der Schlüssel `settings.preview.legend.lastSeen`.
Die Detailzeile ist bewusst ein Platzhalter, weil `jungle.panel.lastSeen` einen echten Ortsnamen (`{location}`) bräuchte.

- **Legende/Callouts:** L0 „Location“ erklärt H oben Mitte. L1 „Also here“ erklärt die Akzent-Minimap. L2 „Estimate“ (gestricheltes Swatch) erklärt die Schätzfläche.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0–L2, `jungle.panel.title` | i18n-key |
| `24s` | sample-value (Chip-Format `{time}s` aus `jungle.panel.agoShort`, ohne Sprachrahmen) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.jungler` | Top center panel, minimap | Panel oben Mitte, Minimap | Panel arriba centro, minimapa | 위쪽 중앙 패널, 미니맵 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent`, `preview-accent-fill`, `preview-estimate` (neu, gestrichelt), `preview-muted-fill`. Die bisherigen `stroke-dasharray`-Attribute auf Knoten entfallen; Strichelung nur noch per CSS-Klasse.
- **Ehrlichkeits-Hinweis:** Die Fläche ist gestrichelt = Schätzung aus Sichtungen, nie eine Live-Position; Caption-Key `settings.overlay.cards.junglerIllustration` bleibt. Kein echter Champion, kein echter Ort. Erfordert Opt-in zur Bildschirmaufnahme (`junglerDescription`). Die Heatmap ist echt ein Farbverlauf auf Canvas; die Vorschau stellt sie bewusst als Umriss dar (keine Canvas, kein Gradient).


### wards

- **Zielbild:** „Unten links neben dem Chat zählt ein schmales Panel je Verbündetem, wie oft Kontrollaugen aus dem Inventar verschwunden sind, nicht wie oft sie gesetzt wurden.“
- **Positionsanker:** `#wards`, Default `PANEL_ANCHOR.wards` fx 220/1920, fy 684/1080 (`ui/overlay.js:111`) → Miniatur x 4+0,115·72 = 12,3; y 18+0,633·40 = 43,3 → H (12, 40) 8×12.
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Platte | `.ward-counter`, 140 px breit (`ui/ward-counter.js:245`, `ui/overlay.html:185-187`) |
| 2 | Titelzeile (Platzhalter) | `.ward-counter__title` mit `overlay.panel.wards` (`ui/ward-counter.js:246`) |
| 3 | Hinweiszeile (Platzhalter) | `.ward-counter__hint` mit `overlay.wards.hint` (`ui/ward-counter.js:247-251`) |
| 4 | Zeilen: Porträt + Zelle | `.ward-counter__row` mit `__portrait` und `__cell` (`ui/ward-counter.js:253-260`, `ui/overlay.html:190-197`) |
| 5 | Zelle mit Zahl unten rechts | `.ward-counter__count` (`ui/ward-counter.js:198-201`, `ui/overlay.html:196-197`) |
| 6 | leere Zelle bei 0 | `used === 0` ohne Zahl (`ui/ward-counter.js:203`) |
| 7 | Zelle mit `—` (nicht verfolgbar) | `.is-untrackable` mit `DASH` (`ui/ward-counter.js:30`, `:180-185`) |

- **Komposition:**

| # | tag | x | y | w | h | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.wards` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-outline | |
| 6 | rect | 12 | 40 | 8 | 12 | | preview-accent-fill | H |
| 7 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 8 | rect | 120 | 22 | 140 | 90 | | preview-frame | Platte |
| 9 | rect | 128 | 29 | 72 | 4 | | preview-muted-fill | Titelzeile |
| 10 | rect | 128 | 40 | 100 | 3 | | preview-muted-fill | Hinweiszeile |
| 11 | rect | 160 | 52 | 16 | 16 | | preview-outline | Porträt 1 |
| 12 | rect | 182 | 52 | 16 | 16 | | preview-outline | Zelle 1 |
| 13 | text | 197 | 66 | · | · | text-anchor=end | preview-text | `2` |
| 14 | rect | 160 | 72 | 16 | 16 | | preview-outline | Porträt 2 |
| 15 | rect | 182 | 72 | 16 | 16 | | preview-outline | Zelle 2 (leer = 0) |
| 16 | rect | 160 | 92 | 16 | 16 | | preview-outline | Porträt 3 |
| 17 | rect | 182 | 92 | 16 | 16 | | preview-outline | Zelle 3 |
| 18 | text | 190 | 104 | · | · | text-anchor=middle | preview-muted-text | `—` |
| 19 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 20 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 21 | rect | 4 | 79 | 7 | 7 | | preview-outline | Swatch L1 |
| 22 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.decreases` |

Titel und Hinweis sind Platzhalter, weil es „Guardianes de control usados“ (28 Zeichen = 168) die Platte (124 Einheiten Innenbreite) sprengen würde. Der Kartentitel steht ohnehin als `h2` unter der Figur.

- **Legende/Callouts:** L0 „Location“ erklärt H unten links. L1 „Decreases“ (Zellen-Swatch) erklärt die Zahl in der Zelle als Inventarrückgang.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0, L1 | i18n-key |
| `2`, `—` | sample-value (Zahl wie `ward-counter__count`, `—` wie `DASH`) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.wards` | Bottom left, next to chat | Unten links, neben dem Chat | Abajo izquierda, junto al chat | 왼쪽 아래, 채팅 옆 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent-fill`, `preview-muted-fill`, `preview-text`, `preview-muted-text`. Keine weitere CSS-Regel.
- **Ehrlichkeits-Hinweis:** Die Zahl zählt Inventarrückgänge, keine nachgewiesenen Platzierungen (`overlay.wards.limitations`). Eine 0 erscheint echt als leere Zelle, deshalb zeigt die Vorschau keine sichtbare `0`. Keine Porträts echter Champions.


### aram-heal

- **Zielbild:** „In ARAM erscheint auf der Minimap über einem Heilrelikt ein Countdown, aber erst nachdem beobachtet wurde, dass das Relikt aufgenommen wurde.“
- **Positionsanker:** kein Panel und keine eigene Haltetaste (`ui/overlay-cards.js:975`, `relic.holdHint`). Ort ist die Minimap (`#aram-heal-timers`, `ui/overlay.html:332`) → K5 als `preview-accent-fill`. Die vier Reliktpunkte liegen auf der ARAM-Diagonale; Lupe nach `MAP12_MEASURED_PROFILE` (`ui/minimap-geometry.js:66-74`: `at(a,b) = ((a−44)/381, (b−42)/383)`), Minimap 84×84 bei (140, 24): heal:1 (186, 304) → (171,3 / 81,5); heal:2 (219, 267,5) → (178,6 / 73,5); heal:3 (268, 219) → (189,4 / 62,8); heal:4 (306, 187) → (197,8 / 55,8).
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Minimap (Spielkontext) mit Diagonale (ARAM-Lane) | ARAM-Minimap, gemessenes Profil (`ui/minimap-geometry.js:58-69`) |
| 2 | vier Reliktpunkte | Anker `heal:1..4` (`ui/minimap-geometry.js:71-72`) |
| 3 | Countdown `29` neben einem Punkt | `.aram-heal-timer`, unter 60 s reine Sekunden (`ui/aram-heal-timers.js:30`, `:46-50`) |
| 4 | Countdown `1:12` über einem zweiten Punkt | dito, ab 60 s `m:ss` |

- **Komposition:**

| # | tag | x / x1 / cx | y / y1 / cy | w / x2 / r | h / y2 | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.aramHeal` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-accent-fill | Ort Minimap |
| 6 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 7 | rect | 140 | 24 | 84 | 84 | | preview-outline | Minimap |
| 8 | line | x1=146 | y1=102 | x2=194 | y2=54 | | preview-outline | Lane |
| 9 | circle | cx=171 | cy=82 | r=3 | · | | preview-outline | heal:1 |
| 10 | circle | cx=179 | cy=74 | r=3 | · | | preview-accent | heal:2 (Aufnahme beobachtet) |
| 11 | circle | cx=189 | cy=63 | r=3 | · | | preview-outline | heal:3 |
| 12 | circle | cx=198 | cy=56 | r=3 | · | | preview-accent | heal:4 (Aufnahme beobachtet) |
| 13 | text | 160 | 72 | · | · | text-anchor=end | preview-text | `29` |
| 14 | text | 222 | 50 | · | · | text-anchor=end | preview-text | `1:12` |
| 15 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 16 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 17 | circle | cx=7 | cy=83 | r=3 | · | | preview-accent | Swatch L1 |
| 18 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.relic` |

Kollisionsprüfung: `29` belegt 146,8..160 × 64..72 links neben heal:2 (176..182); die Lane liegt dort bei y 88..101. `1:12` belegt 195,6..222 × 42..50, über heal:4 (Oberkante 53) und innerhalb der Minimap (≤ 224); die Lane endet bei (194, 54). Zählung: 5 `circle`, 1 `line`, 5 `rect`, 6 `text`.

- **Legende/Callouts:** L0 „Location“ erklärt die Akzent-Minimap. L1 „Relic“ (Akzentkreis) erklärt die markierten Punkte mit Countdown. Neutrale Kreise sind Relikte ohne beobachtete Aufnahme, also ohne Timer.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0, L1 | i18n-key |
| `29`, `1:12` | sample-value (Format `labelFor`, `ui/aram-heal-timers.js:46-50`) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.aramHeal` | ARAM minimap, at heal relics | ARAM-Minimap, an Heilrelikten | Minimapa ARAM, en reliquias | ARAM 미니맵, 체력 유물 위 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent`, `preview-accent-fill`, `preview-text`. Keine weitere CSS-Regel.
- **Ehrlichkeits-Hinweis:** Ein Timer entsteht nur nach beobachtetem Wechsel vorhanden → abwesend und nur nach Opt-in zur Bildschirmaufnahme (`settings.overlay.cards.relicDescription`). Die Dauer ist eine Annahme aus dem LoL-Wiki (`relic.assumption`). Echte Farbe ist Gold (`COLOR_GOLD`, `ui/aram-heal-timers.js:29`); die Vorschau bleibt neutral (`preview-text`), weil es kein Gold-Token gibt. Die Caption „Not a screen capture“ bleibt.


### jungle-route

- **Zielbild:** „Ein Panel listet eine feste Camp-Reihenfolge mit Schrittnummern; dieselben Nummern stehen als verbundene Kreise auf der Minimap. Es ist ein statisches Schema, kein Fortschritt.“
- **Positionsanker:** Panel `#jungle-route` (`ui/overlay.html:327`) hat keinen `PANEL_ANCHOR` und wird gestapelt ab 62 % vw, top 8 px (`ui/overlay.js:123-138`) → Miniatur x 4+0,62·72 = 48,6; y 18+8/1080·40 = 18,3 → H (49, 19) 14×6. Minimap-Schicht `#jungle-route-minimap` (`ui/overlay.html:328`, `ui/jungle-route.js:369-380`) → K5 ebenfalls `preview-accent-fill` (zweiter Hauptort).
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Panel mit Titelzeile | `.jungle-route__title` (`ui/jungle-route.js:406-407`) |
| 2 | geordnete Liste: Nummer, Campname, Sollzeit | `li` „N Name Expected m:ss“ (`ui/jungle-route.js:410`; Testbeleg `ui/tests/jungle-route.test.mjs:665-666`) |
| 3 | Minimap mit nummerierten Kreisen | `buildMarkers` (`ui/jungle-route.js:369-380`) |
| 4 | Verbindungslinien zwischen Camps | Verbinder der Minimap-Schicht (`ui/overlay.html:327-328` Kommentar) |

Camp-Positionen (Weltkoordinaten aus `CAMP_ROWS`, `ui/jungle-route.js:44-48`), Minimap 88×88 bei (182, 24), `u = x/14870`, `v = 1 − z/14870`, Basis blau unten links (`src-tauri/src/jungle_map.rs:12-13`): Blue buff (3821, 7901) → (205, 65); Raptors (6707, 5521) → (222, 79); Krugs (8482, 2706) → (232, 96). Die Reihenfolge ist ein Beispiel.

- **Komposition:**

| # | tag | x / x1 / cx | y / y1 / cy | w / x2 / r | h / y2 | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.jungleRoute` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | |
| 4 | rect | 26 | 53 | 20 | 5 | | preview-outline | |
| 5 | rect | 65 | 47 | 11 | 11 | | preview-accent-fill | Minimap-Schicht |
| 6 | rect | 49 | 19 | 14 | 6 | | preview-accent-fill | H Panel |
| 7 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 8 | rect | 94 | 24 | 82 | 82 | | preview-frame | Panel |
| 9 | rect | 100 | 31 | 56 | 4 | | preview-muted-fill | Titelzeile |
| 10 | text | 104 | 52 | · | · | text-anchor=middle | preview-text | `1` |
| 11 | rect | 114 | 46 | 40 | 3 | | preview-muted-fill | Campname 1 |
| 12 | rect | 114 | 51 | 24 | 2 | | preview-muted-fill | Sollzeit 1 |
| 13 | text | 104 | 70 | · | · | text-anchor=middle | preview-text | `2` |
| 14 | rect | 114 | 64 | 34 | 3 | | preview-muted-fill | Campname 2 |
| 15 | rect | 114 | 69 | 24 | 2 | | preview-muted-fill | Sollzeit 2 |
| 16 | text | 104 | 88 | · | · | text-anchor=middle | preview-text | `3` |
| 17 | rect | 114 | 82 | 30 | 3 | | preview-muted-fill | Campname 3 |
| 18 | rect | 114 | 87 | 24 | 2 | | preview-muted-fill | Sollzeit 3 |
| 19 | rect | 100 | 97 | 64 | 2 | | preview-muted-fill | Statischer Hinweis |
| 20 | rect | 182 | 24 | 88 | 88 | | preview-outline | Minimap |
| 21 | line | x1=210 | y1=69 | x2=217 | y2=75 | | preview-outline | Verbinder 1→2 |
| 22 | line | x1=225 | y1=84 | x2=229 | y2=91 | | preview-outline | Verbinder 2→3 |
| 23 | circle | cx=205 | cy=65 | r=6 | · | | preview-accent | Schritt 1 (Start) |
| 24 | text | 205 | 69 | · | · | text-anchor=middle | preview-text | `1` |
| 25 | circle | cx=222 | cy=79 | r=6 | · | | preview-outline | Schritt 2 |
| 26 | text | 222 | 83 | · | · | text-anchor=middle | preview-text | `2` |
| 27 | circle | cx=232 | cy=96 | r=6 | · | | preview-outline | Schritt 3 |
| 28 | text | 232 | 100 | · | · | text-anchor=middle | preview-text | `3` |
| 29 | rect | 4 | 67 | 7 | 7 | | preview-accent-fill | Swatch L0 |
| 30 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.location` |
| 31 | rect | 4 | 79 | 7 | 7 | | preview-accent | Swatch L1 (Rechteck, damit genau 3 `circle` bleiben) |
| 32 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.start` |

Zählung: 3 `circle` mit Klassen `preview-accent`, `preview-outline`, `preview-outline`; 2 `line`. Kein Text enthält `:`, `%`, `WR`, `done` oder `✓` (die Sollzeiten sind Platzhalter, weil `m:ss` einen Doppelpunkt hätte). Kein Ankertext in irgendeiner Sprache enthält einen Doppelpunkt.

- **Legende/Callouts:** L0 „Location“ erklärt beide Akzentflächen (Panel oben, Minimap unten rechts). L1 „Start“ (Akzentrahmen) erklärt den ersten Kreis.
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0, L1 | i18n-key |
| `1`, `2`, `3` (Liste), `1`, `2`, `3` (Minimap) | sample-value (Schrittnummern) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.jungleRoute` | Movable panel and minimap | Verschiebbares Panel und Minimap | Panel móvil y minimapa | 이동식 패널과 미니맵 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-accent`, `preview-accent-fill`, `preview-muted-fill`, `preview-text`. Keine weitere CSS-Regel; keine `stroke`-Attribute auf Kreisen.
- **Ehrlichkeits-Hinweis:** Keine Haken, keine Prozente, keine Uhr, keine Quelle und kein „erledigt“: Das Overlay erkennt keinen Campabschluss (`jungleRoute.static`, `ui/tests/overlay-w3-integration.test.mjs:181`). Campnamen und Sollzeiten bleiben Platzhalter. Die Camp-Reihenfolge ist ein Beispiel, keine Empfehlung für einen Champion.


### fullscreen

- **Zielbild:** „Companion zeichnet nicht ins Spiel, sondern in eigenen Fenstern über dem Spiel; im exklusiven Vollbild können diese Fenster verdeckt sein, randlos bleiben sie sichtbar.“
- **Positionsanker:** kein Ingame-Element (`ui/overlay-cards.js:381-384`). Der Anker zeigt einen Monitor (K3) **ohne K4/K5** mit zwei Ebenen: Spielfenster (`preview-outline`) und darüber ein eigenes Companion-Fenster (`preview-window`). H = Titelleiste des Companion-Fensters.
- **Elemente:**

| # | Zeichnung | echtes Element |
|---|---|---|
| 1 | Monitor mit Standfuß | Bildschirm |
| 2 | Spielfenster, vollflächig | League-Client (`fullscreen.description`) |
| 3 | eigenes Fenster darüber, mit Titelleiste | separates Companion-Fenster (`fullscreen.preview`) |
| 4 | Lupe: zwei Modus-Spalten | `settings.windowMode.borderless` / `.fullscreen` (`ui/i18n.js:1237-1239`) |
| 5 | Randlos: Fenster sichtbar über dem Spiel | Empfehlung „windowed or borderless“ (`fullscreen.description`) |
| 6 | Exklusiv: gestricheltes Fenster | „Exclusive fullscreen can hide these windows“ (`fullscreen.limit`) |

- **Komposition:**

| # | tag | x / x1 | y / y1 | w / x2 | h / y2 | weitere | class | Inhalt |
|---|---|---|---|---|---|---|---|---|
| 1 | text | 4 | 11 | · | · | text-anchor=start | preview-label | i18n `settings.preview.anchor.fullscreen` |
| 2 | text | 276 | 11 | · | · | text-anchor=end | preview-label | i18n `settings.preview.sampleTag` |
| 3 | rect | 4 | 18 | 72 | 40 | | preview-frame | Monitor |
| 4 | line | x1=40 | y1=58 | x2=40 | y2=62 | | preview-outline | Standfuß |
| 5 | rect | 8 | 22 | 64 | 32 | | preview-outline | Spielfenster |
| 6 | rect | 40 | 26 | 28 | 18 | | preview-window | Companion-Fenster |
| 7 | rect | 40 | 26 | 28 | 4 | | preview-accent-fill | H Titelleiste |
| 8 | rect | 88 | 18 | 188 | 98 | | preview-guide | |
| 9 | text | 94 | 30 | · | · | text-anchor=start | preview-label | i18n `settings.windowMode.borderless` |
| 10 | rect | 94 | 36 | 84 | 52 | | preview-outline | Spiel (randlos) |
| 11 | rect | 132 | 44 | 40 | 26 | | preview-window | Companion sichtbar |
| 12 | rect | 132 | 44 | 40 | 5 | | preview-accent-fill | Titelleiste |
| 13 | text | 270 | 30 | · | · | text-anchor=end | preview-label | i18n `settings.windowMode.fullscreen` |
| 14 | rect | 186 | 36 | 84 | 52 | | preview-frame | Spiel (exklusiv) |
| 15 | rect | 224 | 44 | 40 | 26 | | preview-estimate | Companion ggf. verdeckt |
| 16 | text | 136 | 104 | · | · | text-anchor=middle | preview-text | `✓` |
| 17 | text | 228 | 104 | · | · | text-anchor=middle | preview-muted-text | `?` |
| 18 | rect | 4 | 67 | 7 | 7 | | preview-window | Swatch L0 |
| 19 | text | 14 | 74 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.ownWindow` |
| 20 | rect | 4 | 79 | 7 | 7 | | preview-outline | Swatch L1 |
| 21 | text | 14 | 86 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.game` |
| 22 | rect | 4 | 91 | 7 | 7 | | preview-estimate | Swatch L2 |
| 23 | text | 14 | 98 | · | · | text-anchor=start | preview-label | i18n `settings.preview.legend.mayHide` |

`rect`-Zählung: 13 (Test verlangt ≥ 2). Breitenprüfung: #13 es „Pantalla completa“ 17·6 = 102 → 168..270; #9 längste Fassung es „Sin bordes“ bzw. ko „테두리 없음“ 60 → 94..154 < 168.

- **Legende/Callouts:** L0 „Own window“ erklärt das Companion-Fenster. L1 „Game“ erklärt das Spielfenster. L2 „May hide“ (gestrichelt) erklärt die ungewisse Sichtbarkeit. Strichelung bedeutet hier „nicht garantiert“, sonst „Schätzung“; beides heißt „nicht beobachtet“ (siehe Offene Punkte).
- **Textplan:**

| Text | Art |
|---|---|
| K1, K2, L0–L2, `settings.windowMode.borderless`, `settings.windowMode.fullscreen` (bestehend) | i18n-key |
| `✓`, `?` | sample-value (Symbole, kein Messwert) |

| neuer Schlüssel | en | de | es | ko |
|---|---|---|---|---|
| `settings.preview.anchor.fullscreen` | Separate window, not in game | Eigenes Fenster, nicht im Spiel | Ventana aparte, no en el juego | 별도 창, 게임 내부 아님 |
| `settings.preview.legend.mayHide` | May hide | Verdeckbar | Ocultable | 가려질 수 있음 |

- **Token-Zuordnung:** `preview-label`, `preview-frame`, `preview-outline`, `preview-guide`, `preview-window` (neu), `preview-accent-fill`, `preview-estimate`, `preview-text`, `preview-muted-text`. **Pflicht:** SVG über `illustration("fullscreen", …)` erzeugen, damit `class="overlay-card-illustration"` gesetzt ist (siehe Grammatik).
- **Ehrlichkeits-Hinweis:** Keine Zusage für Vollbild: „May hide“ und `?` spiegeln „can hide“ aus `fullscreen.limit`; Windows-Vollbildoptimierungen können die Fenster sichtbar halten (`settings.gameConfigHint`). Kein Ingame-Element, keine native Darstellung in League. Die Caption `fullscreen.preview` („not proof of fullscreen support“) bleibt.


## Caption-Zeilen (figcaption)

Aufbau unverändert (`ui/overlay-cards.js:464-465`, `:401-402`): `<span data-i18n="settings.preview.illustrative">` + ` — ` + `<span data-i18n="<captionKey>">`. Der Ehrlichkeitsträger „Illustrative preview / Illustrative Vorschau / Vista previa ilustrativa / 설명용 미리보기“ bleibt unverändert. Der zweite Teil nennt jetzt **Ort + Inhalt + Grenze**.

Entscheidung: Bestehende Caption-Schlüssel behalten und ihre Werte ersetzen (Clean Cutover, kein zweiter Schlüssel). Ausnahme `jungle-route`: `jungleRoute.static` steht auch im echten Panel (`ui/jungle-route.js:407`) und bleibt deshalb unverändert. Die Karte bekommt den neuen Schlüssel `settings.preview.jungleRoute` (`captionKey` in `ui/overlay-cards.js:1023` umstellen).

| Karte | captionKey | Aktion |
|---|---|---|
| items | `settings.preview.items` | Wert ersetzen |
| skills | `settings.preview.skills` | Wert ersetzen |
| itemdiff | `settings.preview.itemdiff` | Wert ersetzen |
| timers | `settings.preview.timers` | Wert ersetzen |
| inhibitors | `settings.overlay.cards.inhibitorsIllustration` | Wert ersetzen (Schlüsselmenge bleibt) |
| augments | `settings.preview.augments` | Wert ersetzen |
| loadscreen | `settings.preview.loading` | Wert ersetzen |
| jungler | `settings.overlay.cards.junglerIllustration` | Wert ersetzen |
| wards | `settings.overlay.cards.wardsIllustration` | Wert ersetzen |
| aram-heal | `settings.overlay.cards.relicIllustration` | Wert ersetzen |
| jungle-route | `settings.preview.jungleRoute` | **neu**; `jungleRoute.static` unverändert |
| fullscreen | `fullscreen.preview` | Wert ersetzen |

### Texte

| Karte | en | de |
|---|---|---|
| items | Bottom right, above your item slots: next item target, gold bar, missing gold and components. Uses your saved build. | Unten rechts über den Item-Slots: nächstes Itemziel, Goldbalken, fehlendes Gold und Komponenten. Nutzt deinen gespeicherten Build. |
| skills | Bottom center, above the skill bar: Q / W / E / R with the next skill highlighted. Example: E. | Unten Mitte über der Skillleiste: Q / W / E / R, der nächste Skill hervorgehoben. Beispiel: E. |
| itemdiff | Top left, below the scoreboard: item gold of both teams, difference with arrow, kills and five player rows. Sample values. | Oben links unter dem Scoreboard: Itemgold beider Teams, Differenz mit Pfeil, Kills und fünf Spielerzeilen. Beispielwerte. |
| timers | Vertical timeline on the left edge, now at the bottom: dragon, Baron and champion respawns; dragon and Baron also on the minimap. Sample values. | Senkrechte Zeitachse am linken Rand, jetzt unten: Drache, Baron und Champion-Respawns; Drache und Baron auch auf der Minimap. Beispielwerte. |
| inhibitors | On the minimap where an inhibitor fell, plus a row in the timeline: respawn countdown from live events. Sample values. | Auf der Minimap am gefallenen Inhibitor und als Zeile in der Zeitachse: Respawn-Countdown aus Live-Ereignissen. Beispielwerte. |
| augments | On the augment choice cards: one click-through tier badge per rated card; unrated cards get none. Illustration only. | Auf den Augment-Auswahlkarten: ein durchklickbares Tier-Badge pro bewerteter Karte; unbewertete bekommen keins. Nur Illustration. |
| loadscreen | Own window over the loading screen: a vertical stat strip on the left edge of each of the 10 champion cards. Sample values. | Eigenes Fenster über dem Ladebildschirm: ein senkrechter Statistikstreifen an der linken Kante jeder der 10 Champion-Karten. Beispielwerte. |
| jungler | Top center panel with the last sighting; dashed estimated area on the minimap. An estimate, not a live position. | Panel oben Mitte mit der letzten Sichtung; gestrichelter geschätzter Bereich auf der Minimap. Eine Schätzung, keine Live-Position. |
| wards | Bottom left, next to the chat: control-ward inventory decreases per ally; empty for 0, — when untrackable. Sample values. | Unten links neben dem Chat: Inventarrückgänge von Kontrollaugen je Verbündetem; leer bei 0, — wenn nicht verfolgbar. Beispielwerte. |
| aram-heal | ARAM minimap: a countdown over a heal relic only after its pickup was observed. Not a screen capture. | ARAM-Minimap: ein Countdown über einem Heilrelikt erst nach beobachteter Aufnahme. Keine Bildschirmaufnahme. |
| jungle-route | Movable panel and numbered minimap markers: a static camp order. No camp completion tracking. | Verschiebbares Panel und nummerierte Minimap-Marker: eine statische Campfolge. Keine Campabschluss-Erkennung. |
| fullscreen | Not in the game: Companion draws in its own windows on top. Exclusive fullscreen can hide them. Not proof of fullscreen support. | Nicht im Spiel: Companion zeichnet in eigenen Fenstern darüber. Exklusives Vollbild kann sie verdecken. Kein Vollbild-Funktionsnachweis. |

| Karte | es | ko |
|---|---|---|
| items | Abajo a la derecha, sobre los objetos: próximo objetivo, barra de oro, oro restante y componentes. Usa tu build guardada. | 오른쪽 아래 아이템 슬롯 위: 다음 목표 아이템, 골드 막대, 부족한 골드와 하위 아이템. 저장한 빌드를 사용합니다. |
| skills | Abajo en el centro, sobre las habilidades: Q / W / E / R con la siguiente resaltada. Ejemplo: E. | 아래 중앙 스킬 바 위: Q / W / E / R 중 다음 스킬을 강조합니다. 예시: E. |
| itemdiff | Arriba a la izquierda, bajo el marcador: oro en objetos de ambos equipos, diferencia con flecha, asesinatos y cinco filas. Valores de ejemplo. | 왼쪽 위 점수판 아래: 양 팀 아이템 골드, 화살표가 있는 차이, 킬과 다섯 줄. 예시 값입니다. |
| timers | Línea de tiempo vertical en el borde izquierdo, ahora abajo: dragón, Barón y reapariciones de campeones; dragón y Barón también en el minimapa. Valores de ejemplo. | 왼쪽 가장자리의 세로 타임라인, 현재는 아래: 드래곤, 바론, 챔피언 부활 시간. 드래곤과 바론은 미니맵에도 표시. 예시 값입니다. |
| inhibitors | En el minimapa donde cayó un inhibidor y en la línea de tiempo: cuenta atrás de eventos en vivo. Valores de ejemplo. | 파괴된 억제기 위치의 미니맵과 타임라인: 실시간 이벤트 기반 재생성 카운트다운. 예시 값입니다. |
| augments | Sobre las cartas de aumento: un indicador por carta valorada, sin bloquear clics; las no valoradas no tienen. Solo ilustración. | 증강 선택 카드 위: 평가된 카드마다 클릭 통과 티어 배지 하나. 평가 없는 카드는 없음. 예시입니다. |
| loadscreen | Ventana propia sobre la pantalla de carga: una franja vertical en el borde izquierdo de cada una de las 10 cartas. Valores de ejemplo. | 로딩 화면 위 별도 창: 챔피언 카드 10장 각각의 왼쪽 가장자리에 세로 통계 띠. 예시 값입니다. |
| jungler | Panel arriba en el centro con el último avistamiento; área estimada discontinua en el minimapa. Estimación, no posición en vivo. | 위쪽 중앙 패널에 마지막 목격, 미니맵에 점선 추정 영역. 추정이며 실시간 위치가 아닙니다. |
| wards | Abajo a la izquierda, junto al chat: bajadas del inventario de guardianes de control por aliado; vacío con 0, — si no se puede seguir. Valores de ejemplo. | 왼쪽 아래 채팅 옆: 아군별 제어 와드 인벤토리 감소량. 0이면 비어 있고 추적 불가 시 —. 예시 값입니다. |
| aram-heal | Minimapa de ARAM: cuenta atrás sobre una reliquia solo tras observar su recogida. No es una captura de pantalla. | ARAM 미니맵: 획득이 관측된 체력 유물 위에만 카운트다운. 화면 캡처가 아닙니다. |
| jungle-route | Panel móvil y marcadores numerados en el minimapa: orden estático de campamentos. No detecta campamentos completados. | 이동식 패널과 번호가 붙은 미니맵 표시: 고정 캠프 순서. 캠프 완료를 추적하지 않습니다. |
| fullscreen | No en el juego: Companion dibuja en ventanas propias encima. La pantalla completa exclusiva puede ocultarlas. No prueba compatibilidad. | 게임 내부가 아님: Companion은 위에 별도 창으로 표시합니다. 독점 전체 화면에서는 가려질 수 있으며 지원을 증명하지 않습니다. |

Begründung zu `items`: Die alte Fassung „Uses the current build when available“ bleibt inhaltlich als „Uses your saved build“, denn ohne gespeicherten Build gibt es kein Ziel (`ui/overlay.js:362-366`). Zu `loadscreen`: Der Streifen sitzt an der linken Bildkante (`.trk`), nicht „below champion portraits“ wie bisher.


## Test-Folgen

Grundsatz: Durch K1/K2/Legende enthält jede Vorschau zusätzliche `<text>`-Knoten. Zählprüfungen auf *alle* Texte werden deshalb auf gefilterte Wertetexte umgestellt. Die Absicht der Prüfung (welche Beispielwerte, keine verbotenen Inhalte) bleibt.

### `ui/tests/overlay-cards.test.mjs`

| Stelle | alte Assertion | neue Assertion (exakt) |
|---|---|---|
| :26 (`translations.junglerIllustration`) | alte 4 Texte | die 4 neuen Caption-Texte aus `14-captions.md` (Zeile jungler) |
| :37 (`fullscreenTranslations.preview`) | „Illustration of a separate overlay window, …“ | die 4 neuen `fullscreen`-Caption-Texte aus `14-captions.md` (en/de/es/ko) |
| :215-217 Fullscreen-SVG | aria-hidden, focusable, `rect ≥ 2` | unverändert **plus** `assert.ok(svg.classList.contains("overlay-card-illustration"))` **plus** `svg.querySelectorAll("rect").length === 13` |
| :403-406 alle Karten | viewBox, aria-hidden, focusable, keine Controls | unverändert **plus** je Karte: erster Kindknoten `text` mit `data-i18n="settings.preview.anchor.<anchorId>"`, zweiter `text` mit `data-i18n="settings.preview.sampleTag"`. anchorId: `items, skills, itemdiff, timers, inhibitors, augments, loadscreen, jungler, wards, aramHeal, jungleRoute` |
| :421-425 Augments | genau 3 Texte `["S","S","A"]`, y `["33","33","33"]`, x steigend, kein `WR`/`PR`/`%` | Texte gefiltert `/^[SABCD–]$/` = `["S","S","A"]`; deren y = `["99","99","99"]`, x = `["114","172","230"]`; Gesamtzahl `text` = 7; Klassen der 3 Tier-Texte `["preview-tier-s","preview-tier-s","preview-tier-a"]`; doesNotMatch `/\bWR\b\|\bPR\b\|%/` bleibt |
| :426-428 Loadscreen | genau 10 `rect`, jedes `x+width ≤ 280` | genau **16** `rect`, jedes `x+width ≤ 276`; genau 10 `line` mit Klasse `preview-accent`; Texte gefiltert ohne `data-i18n` = `["M","E2","54%","3/5","3.4","+.++."]` |
| :847 Jungle-Route | 3 `circle`, 2 `line` | unverändert |
| :849 | Kreisklassen `["preview-accent","preview-outline","preview-outline"]` | unverändert |
| :851 | Texte genau `["1","2","3"]` | Texte ohne `data-i18n` = `["1","2","3","1","2","3"]`; Gesamtzahl `text` = 10 |
| :852 | doesNotMatch `/%\|:\|\bWR\b\|done\|✓/i` auf `svg.textContent` | unverändert (gilt jetzt inkl. übersetzter Anker/Legende in en) |
| :855 | Caption enthält `[data-i18n="jungleRoute.static"]` | Caption enthält `[data-i18n="settings.preview.jungleRoute"]` mit `t("settings.preview.jungleRoute")`; `jungleRoute.static` kommt in der Caption **nicht** vor |
| :977 Inhibitoren | Texte genau `["0:28","4:12"]` | Texte gefiltert `/^\d+:\d\d$/` = `["0:28","4:12"]`; Gesamtzahl `text` = 6; Ein-Klassen-Regel und Verbot von `style`/`fill`/`stroke` (:971-976) unverändert |
| :978-981 Timer | kein `settings.preview.inhibitor`, m:ss-Filter `["1:24","3:10","0:18"]`, 3 `line` | unverändert |
| :1000-1020 CSS-Vertrag | Muster wie bisher | unverändert **plus**: `assert.match(css, /\.preview-frame\s*\{\s*fill:\s*none;\s*stroke:\s*var\(--muted\);\s*stroke-width:\s*1\.5;/)`; `assert.match(css, /\.preview-label\s*\{\s*font-size:\s*10px;\s*fill:\s*var\(--muted\);/)`; `assert.match(css, /\.preview-estimate\s*\{[^}]*stroke-dasharray:\s*3 3/)`; `assert.doesNotMatch(css, /\.preview-line\b/)`; `assert.doesNotMatch(css, /\.preview-tier-[sa]-outline\b/)` |
| neu (nach :981) | – | Für alle 12 Vorschau-SVGs: jeder direkte Kindknoten hat genau eine `preview-`-Klasse, kein `style`/`fill`/`stroke`/`stroke-dasharray`-Attribut; jedes `rect` erfüllt `x ≥ 0`, `y ≥ 0`, `x+width ≤ 276`, `y+height ≤ 116`; kein Knoten trägt die Klasse `preview-line` |

### `ui/tests/settings-previews.test.mjs`

| Stelle | alte Assertion | neue Assertion |
|---|---|---|
| :138-144 Augments | Filter `[SABCD–]`, 3 Treffer, x steigend, gleiches y, kein WR/win rate/% | unverändert gültig (Filter ignoriert Anker/Legende) |
| :154 Schlüsselmenge `settings.overlay.cards.*` | exakt `cardKeys` | unverändert; es kommt **kein** neuer Schlüssel mit diesem Präfix hinzu |
| :156 Schlüsselmenge `jungleRoute.*`/`fullscreen.*` | exakt `w3Keys` | unverändert (darum heißt der neue Route-Caption-Schlüssel `settings.preview.jungleRoute`) |
| neu | – | alle neuen Schlüssel aus `01-grammatik.md` und den Kartenabschnitten existieren in en/de/es/ko: `settings.preview.sampleTag`, `settings.preview.legend.{location,alsoHere,progress,next,difference,tier,estimate,decreases,relic,start,ownWindow,game,enemy,mayHide}`, `settings.preview.anchor.{items,skills,itemdiff,timers,inhibitors,augments,loadscreen,jungler,wards,aramHeal,jungleRoute,fullscreen}`, `settings.preview.jungleRoute` |

### `tests/preview/settings-previews.spec.js`

| Stelle | alte Assertion | neue Assertion |
|---|---|---|
| :55-69 Figure-Breite, Figure über `h2` | wie bisher | unverändert; alles liegt in 0..280 × 0..120 |
| :148 Snapshot `settings-graphics-{1080,1568}.png` | alter Stand | **neu erzeugen** (Orchestrator) |
| :306-312 Augments | Filter, 3 Treffer, horizontale Ordnung, kein WR/% | unverändert gültig |
| :318-333 i18n je Sprache | `[data-i18n]` = `I18N.t`, keine Rohschlüssel, kein Überlauf | unverändert; neue Schlüssel müssen in allen Sprachen existieren, fr fällt auf en zurück |

### Weitere betroffene Dateien (nur Prüfen, voraussichtlich ohne Änderung)

| Datei | Grund |
|---|---|
| `ui/tests/overlay-w2-contracts.test.mjs:175` | prüft nur Existenz von `*Illustration`-Schlüsseln → bleibt grün |
| `ui/tests/jungle-route.test.mjs`, `tests/preview/jungle-route.spec.js` | nutzen `jungleRoute.static` im Panel; Wert bleibt unverändert |

`settings.preview.dragon`, `.baron`, `.team`, `.augment` werden von keiner Vorschau mehr benutzt (Suche ergab nur `ui/overlay-cards.js:178-179` und `ui/i18n.js:608-611`) → mit entfernen (Clean Cutover). `settings.preview.next` bleibt (skills).


## Priorisierung

| Rang | Karte | Grund (eine Zeile) |
|---|---|---|
| 1 | `fullscreen` | Rendert heute praktisch unsichtbar (fehlende Klasse); die Korrektur macht die Karte überhaupt erst lesbar. |
| 2 | `timers` | Die senkrechte Achse mit „jetzt unten“ ist ohne Bild nicht zu erraten und ist zugleich die Vorlage für Zeitwerte. |
| 3 | `jungler` | Die gestrichelte Schätzfläche verhindert das häufigste Missverständnis („Live-Position“). |
| 4 | `items` | Meistgenutzte Karte; zeigt den Positionsanker am klarsten (Akzent direkt über dem HUD). |

Was die übrigen Karten wiederverwenden:

| Bausteine | aus | genutzt von |
|---|---|---|
| Skelett K1–K6, Legendenzeilen, `preview-frame`/`-label`/`-guide` | allen 4 | allen 12 |
| Miniatur mit Panel-Markierung H | `items` | `skills`, `itemdiff`, `wards`, `jungle-route` |
| Akzent-Minimap K5 + Streifen „Also here“ | `timers` | `inhibitors`, `jungler`, `aram-heal`, `jungle-route` |
| Lupen-Minimap mit Spielkontext | `jungler` | `inhibitors`, `aram-heal`, `jungle-route` |
| `preview-estimate` (gestrichelt = nicht beobachtet) | `jungler` | `fullscreen` |
| Monitor ohne HUD-Landmarken | `fullscreen` | `loadscreen` |

## Offene Punkte

| # | Punkt | Gewählt | Prüfen durch |
|---|---|---|---|
| 1 | Größe und Breite der Panels sind nur teilweise im Code (z. B. `.ward-counter` 140 px, `.tmx` 250 px); die Miniatur-Markierungen H sind deshalb schematisch, nur die Position folgt `PANEL_ANCHOR`. | feste Größen je Karte | Reviewer |
| 2 | Die Minimap-Ecke (rechts unten) ist nur für das gemessene ARAM-Profil belegt (`ui/minimap-geometry.js:59`, „right side“). Spieler können die Minimap links platzieren. | rechts unten als Default | Reviewer |
| 3 | `jungle-route` hat keinen `PANEL_ANCHOR`; die Position folgt der Stapelregel (62 % vw, top 8 px) und kann sich je nach Panelreihenfolge verschieben. | 62 % / oben | Implementer: Reihenfolge `PANEL_IDS` prüfen |
| 4 | `skills`: Echt ist `.sk-key.next` weiß mit stärkerer Kante, nicht in Akzentfarbe (`ui/overlay.html:176`). Die Vorschau färbt E im Akzent zur Verdeutlichung. | Akzent | Maintainer: alternativ `preview-frame` + `preview-text` |
| 5 | `itemdiff`: Echt färbt `--state-success`/`--state-danger` (`ui/item-diff.css:91-92`); dafür existiert keine Vorschau-Klasse. L0 und L1 nutzen beide `preview-accent-fill`. | Akzent für beide | Maintainer: ggf. neue Klasse `preview-success-fill` mit `var(--state-success)`, dann Kontrastprüfung im CSS-Test ergänzen |
| 6 | Färbung der Minimap-Zahl bei Inhibitoren unter 30 s ist nicht belegt; nur die Zeitachse färbt (`ui/overlay.js:462`). | beide Zeiten neutral | Implementer: `ui/inhibitor-timers.js:106-130` lesen |
| 7 | Gold `#F0BD69` der Relikt-Timer (`ui/aram-heal-timers.js:29`) hat kein Token. | neutral `preview-text` | Maintainer |
| 8 | Gestrichelt trägt zwei Lesarten: „Schätzung“ (`jungler`) und „nicht garantiert“ (`fullscreen`). Gemeinsamer Nenner: nicht beobachtet. | eine Klasse `preview-estimate` | Reviewer |
| 9 | Zeichenbreiten sind geschätzt (0,6 em Mono, Hangul 1 em). Bei Fallback-Schriften (Consolas) kann es knapper werden. Längste Texte: K1 de „Über den Item-Slots, unten rechts“ (33 Zeichen = 198 → bis x 202, frei bis K2 ab x 228, `BEISPIEL` = 48). | 10er-Schrift | Playwright-Überlaufprüfung bei 1080 px |
| 10 | Die Legendenschlüssel sind auf ≤ 11 Zeichen gekürzt (z. B. es „Diferencia“, de „Fortschritt“); fr fällt auf en zurück. Breite der Legendenspalte: x 14..80 = 66 → 11 Zeichen. | Kurzformen | Übersetzer |
| 11 | `settings.preview.legend.urgent` steht in der gemeinsamen Schlüsseltabelle (`01-grammatik.md`), wird aber von keiner Karte genutzt (`timers` nutzt `legend.enemy`). | **nicht anlegen** | Implementer |
| 12 | Der Satz in `01-grammatik.md`, dass `preview-tier-s-outline`/`-a-outline` `stroke-width: 2` erhalten, ist durch `07-augments.md` überholt: beide Regeln werden entfernt. | entfernen | Implementer |
| 13 | `loadscreen`: Der Ladebildschirm-Streifen erscheint nur bei 16:9 oder Kalibrierung; die Miniatur zeigt 16:9. | 16:9 | – |
| 14 | `timers`: Herald und Grubs sind in Abschnitt A der Aufgabe genannt, werden aber von `ui/minimap-timers.js:33-58` nicht erzeugt. | weggelassen | Maintainer |
| 15 | Kartenhöhe: Die Figur bleibt bei 280×120. Wird sie durch längere Captions höher, prüft `tests/preview/settings-previews.spec.js:64-67` weiter nur die Reihenfolge Figure → `h2`. | keine Höhenänderung | – |
| 16 | Snapshot `settings-graphics-{1080,1568}.png` ändert sich vollständig. | neu erzeugen | Orchestrator |
| 17 | Nicht geprüft: echte Darstellung bei 1568 px (Faktor ≈ 2,6) und Kontrast von `--muted` auf `--bg` im Default-Theme (`ui/tokens.css:33`, `--muted` #a0a0b0, `--bg` #08080c); im Terminal-Theme ist der Kontrast im CSS-Test bereits geprüft (`8c8c8c`). | – | Implementer per Playwright |


