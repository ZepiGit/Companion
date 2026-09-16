# Sammlung: logische Rarity-Anordnung (2026-09-01)

Agent: Codex Terra (omp) · Branch `agent/codex-terra-collection-rarity-order` → `main`
Plan: `local://lolcompanion-collection-rarity-order-plan.md` · Task-Board-Zeile: `.agents/TASKS.md`

## Ziel und Abnahmekriterien

Nutzerbefund: „Die Anordnung der Collection-Skins nach Rarity folgt keiner erkennbaren Ordnung."

Abnahme:

1. Rarity-Schiene und Rarity-Gruppen folgen einer dokumentierten Wertigkeit (seltenste Stufe zuerst).
2. Innerhalb jeder Gruppe ist die Reihenfolge deterministisch statt Inventar-Zufall.
3. Kein Skin verschwindet durch die Sortier-/Gruppenlogik.
4. Live-Suite-Gate grün (`npm run verify`), alle Pages geprüft.

## Befund im Ist-Stand (vor der Änderung)

- `COL_RARITY_ORDER = ["rare", "epic", "legendary", "ultimate", "mythic", "prestige"]`
  steuerte **beide** Oberflächen: die sechs Zellen der Rarity-Schiene und die Gruppenfolge der
  Rarity-Gruppierung. Die Folge war aufsteigend und in sich widersprüchlich — `ultimate`
  (3250 RP, höchste Kaufstufe) stand vor `mythic`/`prestige`.
- `skinRows()` sortierte **nicht**: beide Rückgabepfade reichten die Backend-/Inventar-Reihenfolge
  durch, und `groupBy` erhält je Bucket nur die Einfügereihenfolge. Das war der sichtbare
  „keine Ordnung"-Eindruck.
- `collectionRarityBucket` gab `s?.rarity || "rare"` ungeprüft zurück. Ein Token außerhalb der
  Konstante (künftiges CDragon-Token, abweichende Fixture) hätte über `rarityLabel` → `I18N.t`
  einen rohen Key erzeugt, der nicht in `order` steht; `groupBy` filtert genau darauf
  (`(order || seen).filter(k => bucket.get(k)?.length)`) — die Gruppe wäre still rausgefallen und
  die Skins unsichtbar geworden.

## Entscheidungen und Begründung

- **Reihenfolge = Wertigkeit absteigend** (`mythic, ultimate, prestige, legendary, epic, rare`).
  Eine Sammlung ist eine Vitrine; die wertvollsten Stücke stehen oben. Belegt über Riot
  „Skins 101" (leagueoflegends.com) und die Dignitas-Tierliste: Standard/Budget 390–975 RP →
  Epic 1350 RP → Legendary 1820 RP → Prestige (nur Mythic Essence / Battle-Pass, nicht für RP
  kaufbar) → Ultimate 3250 RP → Mythic Shop / Variants → Exalted / Transcendent.
- **`mythic` zuerst**, weil `rarity_class` (`src-tauri/src/game_watcher.rs`) `kMythic`,
  `kExalted` und `kTranscendent` **alle** in den Bucket `mythic` faltet. Dieser Bucket trägt damit
  die Sanctum-/Hall-of-Legends-Skins — nicht regulär kaufbar und insgesamt die seltensten.
- **Unbekannte Stufe → `rare`, sichtbar.** Ein unbekanntes Token soll in der Standard-Gruppe
  auftauchen, nicht lautlos verschwinden. Bewusst kein neuer Bucket: Labels (4 Sprachen),
  Gem-Stile und die im Contract-Test fixierte Zellenzahl (6) hängen daran.
- **Sortierschlüssel** in `skinRows()`: Championname (`localeCompare`) → `Number(s.num)`
  (Release-Reihenfolge je Champion, ungültig/fehlend = 0) → `String(s.name)` als Stichentscheid.
  Der Vergleicher sitzt genau dort, weil `groupBy` die Einfügereihenfolge erhält — damit erben
  **beide** Gruppierungen die Ordnung (Seltenheit: Champion-Cluster je Stufe; Champion:
  Skins chronologisch). Kein zweiter Sortieraufruf in `renderContent`.
- **Keine Mutation der Eingangsdaten:** sortiert wird auf den ohnehin neu erzeugten `.map(...)`-
  Arrays; `data.skins`/`catalogRows` bleiben unangetastet.
- **Kein CSS-/i18n-/Backend-Eingriff:** `.r-mythic` … `.r-rare` (`ui/profile.css`) und
  `profile.collection.rarity.*` (`ui/i18n.js`) hängen am Bucket-Namen, nicht an der Position.
- Die Gruppe „Not owned" bleibt bewusst **letzte** Gruppe hinter allen Besitzstufen (die Sammlung
  ist besitzorientiert: die Schiene zählt Besitz, `hits` nennt Besitz vs. Katalog).

## Geänderte Dateien

| Datei | Verantwortung der Änderung |
|---|---|
| `ui/profile-view.js` | `COL_RARITY_ORDER` auf Wertigkeit absteigend + deutscher Begründungs-Kommentar (der alte Kommentar behauptete die alte Folge und wäre sonst eine Lüge im Code); `collectionRarityBucket` liefert garantiert ein Element der Konstante; `normalizedSkinNum` + `compareSkinRows` und `.sort(compareSkinRows)` in beiden `skinRows()`-Pfaden. Einziger Produktionscode-Eingriff. |
| `tests/preview/profile-v2-contract.spec.js` | Reihenfolge-Zusicherungen im bestehenden Sammlungs-Contract: Schienen-Labels, Gruppenfolge, Kartenfolge der Epic-Gruppe. |
| `docs/agent-handoffs/2026-09-01-collection-rarity-order.md` | Dieses Dokument. |
| `.agents/TASKS.md` | Claim- und Done-Zeile. |

Nur gelesen (unverändert): `tools/preview/fixtures.js`, `src-tauri/src/game_watcher.rs`,
`ui/profile.css`, `ui/i18n.js`.

Commits: `bb57fcb` (Claim), `0c31337` (Implementierung + Contract), dieser Handoff, Done-Zeile.

## Verifikation (ausgeführt, Ergebnisse)

Arbeitsverzeichnis: Worktree `.worktrees/collection-rarity-order`, `CI` ungesetzt, eigener
`VITE_PORT` je Lauf (nie gegen einen alten Release getestet).

| Schritt | Kommando | Ergebnis |
|---|---|---|
| Rot-Nachweis vor der Umsetzung | `VITE_PORT=5188 npx playwright test --grep "collection v2"` | **rot** — Schiene lieferte `Rare, Epic, Legendary, Ultimate, Mythic, Prestige` |
| Zwischenstand nach Schritt 1+2 | dito | **rot, nur noch Kartenfolge** — `Star Guardian Ahri, Star Guardian Jinx, Pulsefire Caitlyn` (Beweis, dass die Gruppen-Sortierung der eigentliche Befund war) |
| Nach Schritt 3 | `VITE_PORT=5192 npx playwright test --grep "collection v2"` | **1 passed** |
| Syntax + node:test | `npm test` | **193 passed / 0 failed**, Syntax-Check 47 Dateien |
| HMR-Smoke | `npm run test:hmr` | **passed** (isolierter Port 50821, Repo-Quellen unverändert) |
| Live Suite komplett | `VITE_PORT=5197 npm run test:ui` | **55 passed** (1.6m), Exit 0 |
| Standalone-Bundle | `npm run standalone` | regeneriert, Hash `6eefbd07f175676b` |
| Axe/WCAG separat | `VITE_PORT=5196 npx playwright test --grep "axe violations"` | **2 passed** (inkl. `profile v2 overview and collection have no axe violations`) |

Damit ist die komplette `npm run verify`-Kette (`test` → `test:hmr` → `test:ui` → `standalone`)
stufenweise grün. Snapshots mussten **nicht** regeneriert werden: der Sammlungs-Contract nutzt kein
`toHaveScreenshot`, und die Snapshot-Specs blieben unverändert grün.

**Sichtprüfung** (Vite-Preview `?preview=dashboard` → Profil → Sammlung, Screenshots im
Session-Protokoll):

- Schiene (3 Spalten): `Mythic 0` · `Ultimate 0` · `Prestige 1` / `Legendary 2` · `Epic 3` · `Rare 0`
  — leere Stufen bleiben gedimmt sichtbar (`.zero`).
- Gruppierung „Seltenheit", Besitz: `Prestige (1)` → `Legendary (2: Spirit Blossom Ahri, God-King Garen)`
  → `Epic (3: Star Guardian Ahri, Pulsefire Caitlyn, Star Guardian Jinx)`.
- Gruppierung „Seltenheit" mit „Alle Skins anzeigen": zusätzlich `Not owned (5)` als **letzte**
  Gruppe, intern Ahri (num 16, 42) → Caitlyn (13) → Garen (14) → Jinx (13).
- Gruppierung „Champion" mit Katalog: `Ahri` (14 → 16 → 27 → 42), `Caitlyn`, `Garen`,
  `Jinx` (4 → 13 → 40) — chronologisch je Champion, Gruppen A→Z.

## Grenzen, übersprungene Prüfungen, Umgebungsnotizen

- **Kein Rust-Gate.** Das Backend wurde nicht angefasst (`rarity_class` nur gelesen);
  `cargo check/clippy/test` daher nicht Teil dieser Änderung.
- **Worktree-Umgebung:** frische `git worktree`-Checkouts haben kein eigenes `node_modules`.
  `npx`/`npm run dev` lösen über die Verzeichniskette zum Haupt-Checkout auf, aber
  `tests/preview/hmr-smoke.mjs` spawnt bewusst `<repoRoot>/node_modules/vite/bin/vite.js` und
  schlug deshalb zunächst mit `MODULE_NOT_FOUND` fehl (Umgebungslücke, keine Regression).
  Behoben durch eine lokale Junction `node_modules/vite` → Haupt-Checkout; sie lebte nur im
  Worktree (gitignoriert) und ist mit dem Worktree entfernt. Wer im Worktree testet: entweder
  `npm ci` dort ausführen oder die Junction neu setzen.
- **Ein Flake unter Last:** `interaction-contract.spec.js:143` („no WCAG A or AA axe violations
  across themes") lief einmal in den 30-s-Test-Timeout, während parallel ein eigener Dev-Server
  plus Browser-Tab lief. Isoliert und im sauberen Vollauf grün (25.2 s für beide Axe-Tests,
  55/55 in 1.6 m). Kein Zusammenhang zur Änderung — Ursache war CPU-Konkurrenz, nicht ein
  Verstoß; wer die Suite fährt, sollte keinen zweiten Vite-Server offen halten.

## Integration

- Merge-Reihenfolge: eigenständig, keine Abhängigkeit zu anderen offenen Tasks.
- Konfliktrisiko: gering, aber `ui/profile-view.js` ist ein geteilter Seam (Collection-/Profil-Arbeit
  anderer Worker). Betroffen sind nur zwei Stellen: der `COL_RARITY_ORDER`-Block und der Kopf von
  `collectionView()` (`skinRows` + neuer Vergleicher).
- Policy `docs/WORKFLOW_POLICY.md` §1/§8: Endergebnis ist ein Commit auf `main`, der Arbeitszweig
  wird nach dem Merge entfernt.

## Reviewer-Checkliste

1. `git show 0c31337 -- ui/profile-view.js` — Konstante, Fallback und Vergleicher gegen die
   Begründung im Kommentar lesen.
2. `CI= VITE_PORT=<frei> npx playwright test --grep "collection v2"` → 1 passed.
3. Regression-Gegenprobe: Konstante testweise auf die alte Folge zurückdrehen → derselbe Test muss
   rot werden (Schienen-Reihenfolge).
4. `.sort(compareSkinRows)` entfernen → derselbe Test muss auf der Kartenfolge rot werden.
5. `CI= VITE_PORT=<frei> npm run test:ui` → 55 passed.
6. Sichtprüfung: `npm run dev`, `/?preview=dashboard` → Profil → Sammlung → Gruppierung
   „Seltenheit"; Schiene liest `Mythic, Ultimate, Prestige / Legendary, Epic, Rare`, „Not owned"
   bleibt letzte Gruppe.
