# Perf-Hillclimb: Latenz, Bytes, Leerlauf

Stand: 2026-12-12. Messverfahren: `scripts/perf/desktop.mjs` (siehe `docs/MEASURING.md` §6),
Rohdaten je Lauf in `ledger.jsonl`, Mediane mit `node scripts/perf/summary.mjs <labels>`.
Jeder Hebel einzeln gebaut und gegen seinen Vorgänger gemessen (Lauf 1 kalt, Läufe 2–5 warm,
30 s Leerlauf, 5 Tabwechsel-Zyklen). Overlay aus; League lief bei keiner Messung.

## Metriken

| Metrik | Bedeutung |
|---|---|
| `cdp` / `nav` / `ready` | ms ab Prozessstart: WebView-Browser erreichbar / Navigation / Ladebildschirm weg |
| `settled` | ms bis 3 s ohne Netzverkehr |
| `bootKB` / `interactKB` | Bytes über den Zähl-Proxy (Backend + WebView), Start bzw. Tabwechsel |
| `idleCpuMsPerS` | CPU-ms je Sekunde, ganzer Prozessbaum, 30 s Leerlauf |
| `privateMB` / `mainPrivateMB` | Private Bytes Baum / nur App-Prozess |
| `tabMedianMs` / `tabMaxMs` | Klick → `.active` → zwei Frames |
| `exeMB` | Größe der ausgelieferten Exe |

## Hebel

### L0 Messbarkeit (Voraussetzung)

Mit gesetztem `COMPANION_DATA_DIR` tragen Mutex und Show-Pipe der Einzelinstanz einen Hash des
Ordners: eine Messinstanz läuft neben der Nutzer-Instanz, ohne sie zu wecken oder zu beenden.
Ohne die Variable sind die Namen unverändert.

### L1 Statische Belege reduziert (`static_data.rs`) — behalten

`items-catalog.json` (CDragon, 15,97 MB), `items-plugin.json` (0,68 MB) und `championFull.json`
(2,24 MB) werden vor dem Speichern auf die gelesenen Felder reduziert (84,8 KB / 147,9 KB /
160,9 KB); eine volle Kopie auf der Platte wird beim Lesen reduziert und neu geschrieben.
Gleichheit belegt: dieselben 863 Items und dieselbe Meta aus voller und reduzierter Fassung
(echte Dokumente des Patches 16.24.1, Differenztest), dazu drei Regressionstests.

| | b0 kalt | L1 kalt | b0 warm (4) | L1 warm (4) |
|---|---|---|---|---|
| mainPrivateMB | 204,4 | 45,5 | 210,3 | 41,3 |
| privateMB (Baum) | 449,4 | 289,9 | 419,7 | 253,2 |
| ready ms | 407 | 698 | 445,5 | 416 |
| settled ms | 2149 | 2514 | 677,5 | 653 |

Der App-Prozess hielt die vollen Belege als `serde_json::Value` im Speicher: −80 % Private Bytes
im App-Prozess, −40 % im ganzen Baum. Kaltstartzeiten schwanken mit dem Netz (ein Lauf je Build).

### L2 Leerlauf: Haustier

Diagnose (`MutationObserver` + CPU je Prozessrolle, CSS-Varianten per CDP injiziert, verschränkt):
das Haustier ändert im Laufen ≈ 4 Positionen und ≈ 11 Bilder je Sekunde; Laufphasen kosten
26–41 ms CPU/s, Ruhephasen ≈ 10 ms CPU/s (Hauptanteil GPU-Prozess und Renderer). Die zwei
unsichtbaren Klickflächen erbten die generische `button`-Transition (`transform 150ms`): jede
Bewegung ließ den Compositor 150 ms lang Bilder zeichnen, und die Klickfläche hinkte dem Sprite
nach. Änderung: `transition:none` auf `.pet-target`.

### L3 Bilder in verborgenen Tabs (`loading="lazy"`)

Beim Start lud die WebView 241 Augment-Symbole (blitz-cdn, ≈ 1,8 MB, Tab Champions/Mayhem) und
125 Item-Symbole (ddragon, ≈ 1,4 MB, Tab Builds/Suche), obwohl beide Tabs verborgen sind
(`display:none`). Beide Raster laden jetzt `lazy`.

### L4 Champion-Liste aus dem Patch-Cache (`data_dragon.rs`)

Jeder Start holte `versions.json` (doppelt: Loader und Kataloge) und `champion.json` neu (warm
≈ 48 KB). Der Loader nimmt jetzt das gemeinsame Manifest der Kataloge und hält `champion.json` je
Patch und Sprache im selben Ordner wie die übrigen Dokumente.

### Messung L2–L4 gemeinsam gebaut (`l3-levers`) gegen L1 — behalten

Die drei Hebel treffen getrennte Metriken (L2 Leerlauf-GPU, L3 Kaltstart-Bytes, L4 Warmstart-Bytes),
darum ein Build. Einzelwerte je Lauf (Lauf 1 kalt):

| | L1 | L2–L4 |
|---|---|---|
| bootKB kalt | 6962 | 3572 (−49 %) |
| Bytes kalt inkl. erstem Tabwechsel | 7186 | 4295 (−40 %) |
| bootKB warm (Median) | 54 | 12 (−78 %) |
| Leerlauf CPU ms/s warm | 51,9/48,7/40,6/48,8 | 20,0/31,3/30,3/30,8 (Median −37 %, aber im Rauschen: b0 und L1 haben denselben Leerlauf-Code und liegen bei 34,7 und 48,8) |
| davon GPU-Prozess | 20,0/16,4/18,5/17,5 | 4,6/6,2/3,1/8,2 (belastbar: in allen vier späteren Serien 3–8) |
| privateMB warm (Median) | 253,2 | 240,2 |
| ready ms warm | 453/420/412/398 | 423/466/411/423 (Rauschen) |
| settled ms warm | 683/647/659/632 | 664/740/686/731 (Rauschen: Update-Abfrage an GitHub) |
| Tabwechsel Median/Max | 28,5/35,7 | 27,0/35,4 (Frame-Raster) |

Erstes Remote-Bild (`firstImage`) kommt jetzt erst mit dem ersten Tabwechsel (≈ 36 s im Lauf):
der sichtbare Live-Tab lädt beim Start kein einziges Remote-Bild. Die verbleibenden 3,5 MB kalt
sind Daten, keine Bilder: CDragon-Itemkatalog (2,5 MB komprimiert, einmal je Patch, nur dort steht
`epicness`), Data-Dragon-Dokumente, Blitz-Augment-Listen.

### L5 Release-Profil der App-Crate — verworfen, Entscheidung offen

Die App-Crate ist ein eigener Workspace; das Release-Profil der Wurzel galt nie für die
ausgelieferte Exe (gebaut wird mit opt-level 3, ohne LTO, 16 Codegen-Units). Gleicher Quelltext,
drei Profile:

| Profil | Exe | voller Build | Build nach Änderung |
|---|---|---|---|
| heute (kein LTO, 16 CGU) | 55,27 MB | 131 s | ≈ 50 s |
| `lto = "thin"` | 57,39 MB | 151 s | 57 s (nur App-Crate) |
| `lto = "fat"`, 1 CGU, strip | 46,25 MB (−16 %) | 468 s | 399 s |

Laufzeit mit fat LTO gegen ohne (je 5 Läufe): ready warm 430 / 423 ms, settled 699 / 708 ms,
Leerlauf 30,3 / 30,6 ms CPU/s, privateMB 238,8 / 240,2 — alles im Rauschband. Thin LTO macht die
Exe größer. Fat LTO spart nur Download-Bytes der Exe und kostet jeden Release-Build gut sechs
Minuten (auch `npm run live:build`, aus dem die ausgelieferte Exe laut README stammt, und den
CI-Job `native-smoke`). Zurückgenommen. Möglich wäre ein eigenes Profil `dist` nur für den
Installer (`dx bundle --profile dist`) — das ist Michels Entscheidung, weil es den Release-Weg
ändert.

### L6 Brotli für externe Abrufe

`reqwest` bekommt das Feature `brotli` (neu im Baum: `brotli`, `brotli-decompressor`,
`alloc-stdlib`, `alloc-no-stdlib`, alle BSD-3-Clause/MIT; Lockfiles nur ergänzt, keine Version
verschoben). Exe +0,24 MB. Gemessen am Server (curl, je Kodierung):

| Quelle | gzip | br | Anmerkung |
|---|---|---|---|
| CDragon `items.cdtb.bin.json` | 2 493 035 B | 1 853 636 B | Cloudflare liefert br nur ohne gzip im Angebot |
| CDragon Plugin `items.json` | 114 203 B | 77 069 B | dito |
| blitz.gg ARAM-Mayhem-Seite | 126 077 B | 109 839 B | |
| blitz.gg Arena-Seite | 248 601 B | 221 811 B | |
| Data Dragon (alle Dokumente) | gzip | — | kein br; nur `br` angeboten → unkomprimiert |
| op.gg API | gzip | — | kein br |
| probuildstats | 48 338 B | 50 319 B | br größer (on-the-fly, niedrige Stufe) |

Erster Build (`l6-brotli`, nur Feature): Blitz kalt 390 → 338 KB, CDragon unverändert 2556 KB,
weil Cloudflare auf `gzip, br` immer gzip wählt (auch mit q-Werten). Darum fragt `ReqwestFetch`
CommunityDragon allein nach `br` (`fetch.rs`, `accept_encoding`), alle anderen Hosts behalten
`gzip, br`. Zwei Tests belegen Angebot und Dekodierung (rot ohne Feature, geprüft).

Abhängigkeit: Die Regel setzt voraus, dass CommunityDragon jede Antwort brotli-kodiert liefert;
Data Dragon etwa liefert auf ein reines `br` unkomprimiert (Itemkatalog roh 16 MB gegen 10 s
Zeitlimit je Versuch). Geprüft am 2026-12-12 mit `Accept-Encoding: br`, alle 200 und
`content-encoding: br`:

| URL | Cache | Größe |
|---|---|---|
| `16.24/game/items.cdtb.bin.json` | HIT | 1 853 636 B |
| `16.24/plugins/…/global/default/v1/items.json` | HIT | 77 069 B |
| beide mit zufälligem Query-String | MISS | 1 853 508 / 77 515 B |
| `16.10/game/items.cdtb.bin.json` | MISS | 1 693 485 B |
| `15.1/plugins/…/global/default/v1/items.json` | MISS | 53 000 B |

Liefert CDragon künftig ohne br, fällt die Regel weg (`fetch.rs`, `accept_encoding`). Die
Arena-Augments (`augment_catalog.rs`, eigener Client, 17–20 KB je Sprache) bleiben bei
`gzip, br` und kommen als gzip.

### L7 Mayhem-Karten nur im Mayhem-Modus

Im Standardmodus (Rift) ist der Mayhem-Hub verborgen, baute aber alle ≈ 240 Augment-Karten:
2519 der 3974 Knoten des Dokuments lagen im verborgenen Champions-Tab. Jetzt baut `HubBody`
die Karten nur, wenn der Modus Mayhem ist; Container und IDs bleiben (Dokumentvertrag im
SSR-Test), ein neuer SSR-Test pinnt das.

### Messung L6b+L7 (`l7`, mit CDragon nur `br`) gegen `l6-brotli` — behalten

| Größe | l6-brotli | l7 |
|---|---|---|
| Kalt, Bytes bis bereit | 3510 KB | 2850 KB |
| davon CDragon | 2556 KB | 1895 KB |
| Knoten im Dokument | 3977 | 1808 (tab-recs 2519 → 199) |
| Private Bytes Baum, warm | 239,5 MB | 232,8 MB |
| App-Prozess, warm | 41,7 MB | 38,5 MB |
| Renderer-Prozess, warm | 42,7–45,5 MB | 40,6–43,3 MB |
| ready warm | 444/442 ms | 457/452/454 ms |
| nav warm | 330/323 ms | 332/319/333 ms |

ready bleibt im Band (Spannweite aller warmen Läufe seit b0: 398–475 ms): 2170 Knoten weniger
beim Start sind für den Renderer zu billig, um durch das Rauschen zu kommen.

Die Kosten wandern in den Wechsel nach Mayhem, der jetzt 241 Karten baut. Gemessen mit
`switch-diag.mjs` auf den echten Exes, je drei Starts abwechselnd, je fünf Wechsel in jede
Richtung (Zeit vom Klick bis zum ersten Frame mit sichtbarem Ziel, längster Frame der
folgenden 40):

| Wechsel | l6-brotli | l7 |
|---|---|---|
| nach Mayhem, Median (Spanne) | 39 ms (12–48) | 51 ms (36–82) |
| nach Mayhem, längster Frame | 18,9–38,9 ms | 24,2–42,7 ms |
| nach Mayhem, Frames > 25 ms je Wechsel | 0–2 | 0–1 |
| nach Rift, Median (Spanne) | 25 ms (17–41) | 29 ms (19–39) |
| CPU des Baums für zehn Wechsel | 2297–3063 ms | 2469–2719 ms |

Der Wechsel nach Mayhem dauert etwa einen Frame länger; einen zusätzlichen langen Frame gibt
es nicht. Dagegen stehen 2170 Knoten und ≈ 7 MB weniger bei jedem Start. Behalten.

Deep-Dive-Drawer: Er ist nicht modal; der Modusknopf bleibt bei offenem Drawer erreichbar.
Wechselt der Modus mit offenem Drawer, bleibt er in beiden Builds offen, der Fokus bleibt auf
dem Schließen-Knopf und nach dem Schließen dort. In l6 ist die auslösende Karte dann
verborgen, in l7 entfernt. Für den Nutzer verhält es sich gleich; L7 ändert hier nichts.

### L8 Mayhem-Pools bei Bedarf (`startup.rs`, `mayhem.rs`, `champs/mod.rs`) — behalten

Die Startaufgabe `MayhemPreload` lud die Mayhem-/Arena-Tiers von Blitz (338 KB br) bei jedem
Start ohne frischen Cache; einziger Verbraucher ist der Mayhem-Hub. Jetzt ruft der Hub
`get_mayhem_tiers` erst ab dem ersten Nebenmodus (ARAM, Mayhem oder Arena; der Klick auf
„ARAM & Arena“ wählt ARAM, die Pools laufen also schon, während Mayhem gewählt wird), danach
auf jedes `mayhem-tiers`-Event. Ein Rift-Nutzer lädt sie nie.

`l8` (gebaut auf HEAD `3032173`, enthält den Overlay-Commit; Exe 55,2 MB stammt von dort), 4 Läufe:

| Messung | l7 | l8 |
|---|---|---|
| Boot-Bytes kalt | 2850 KB (Blitz 338) | 2510 KB (Blitz 0) |
| Kalt samt Tabs | 3576 KB | 3212 KB |
| Boot-Bytes warm | 12 KB | 12 KB (Lauf 2: 38, Skype-ECS von WebView2) |
| ready warm | 454 ms | 409–446 ms |
| Tabwechsel Median | 27 ms | 26,5–28,4 ms |

Neuer Playwright-Fall in `champs-left.spec.js`: Rift ruft `get_mayhem_tiers` nie, auch nicht
auf ein Event; der erste Nebenmodus genau einmal; Moduswechsel danach nicht mehr; ein neues
Event einmal mehr.

### GPU-Experiment `--disable-gpu` — verworfen

Leerlauf (je 4 Läufe, `--extra-args`): Baum warm 238,9 → 170,3 MB, GPU-Prozess 86 → 17 MB,
Leerlauf-CPU 27,8 → 22,1 ms/s, ready/Tabwechsel gleich. Im maximierten Fenster (1920×1032,
`scroll-diag.mjs`, zweimal abwechselnd) aber:

| Messung | GPU | ohne GPU |
|---|---|---|
| Scrollen, 180 Frames, CPU Renderer+GPU-Prozess | 484–719 ms | 3594–3859 ms |
| 16 Tabwechsel, CPU | 1375/1438 ms | 4063/4047 ms |
| Frame p95 Scrollen / Tabwechsel | 17,0 / 17,5 ms | 17,6 / 18,9 ms |

Softwareraster kostet bei Interaktion das 3- bis 6-fache an CPU, auf einem schwächeren Rechner
neben dem Spiel also eher Ruckeln. 70 MB weniger Speicher wiegen das nicht auf.

## Abbruchkriterien

Eine Metrik gilt als ausgereizt, wenn der nächste Hebel im Rauschband liegt oder an einer
benannten Grenze endet.

| Metrik | Stand | Grenze, an der sie endet |
|---|---|---|
| ready warm (≈ 450 ms) | ausgereizt | `cdp` ≈ 225 ms ist der Start des WebView2-Browserprozesses, `nav` ≈ 320 ms die erste Navigation; `boot()` bis ready ≈ 120 ms. Weniger DOM (L7, −55 %) bewegt ready nicht messbar. |
| ready kalt | nicht steuerbar | `cdp` kalt streut 227–907 ms je Lauf (Dateicache, WebView2-Laufzeit), unabhängig vom Build. |
| settled (≈ 700 ms) | ausgereizt | Bestimmt vom Update-Check gegen api.github.com (eine Anfrage, 4 KB). |
| Tabwechsel (27 ms) | ausgereizt | Zwei Frames bei 60 Hz; die Messung löst nicht feiner auf. Im maximierten Fenster p50 16,7 ms. |
| Bytes kalt (2,51 MB, L8) | an der Quelle bis auf einen gemessenen Hebel | CDragon 1,85 MB (br, reduziert gespeichert, einmal je Patch) ist die einzige Quelle für `epicness`/`mRequiredLevel`/`mInStore` und entscheidet auch auf Rift über „kaufbar“; ein kleineres CDragon-Dokument mit diesen Feldern gibt es nicht (`game/` geprüft). Data Dragon 583 KB (kein br): davon 429 KB `championFull.json`, das nur die Q/W/E/R-Symbolnamen liefert. `champion.json` (35 KB) plus `champion/<Id>.json` je geöffnetem Champion (3,1–3,7 KB gz) spart ≈ 390 KB je Patch und Sprache; braucht einen neuen Command und Nachladen in der Meta-Kette der App, nicht gebaut. |
| Bytes warm (12 KB) | ausgereizt | Versions-Manifest + Update-Check; beides bewusst je Start. |
| Bytes Tabwechsel (≈ 720 KB, einmal) | gewollt | Champion-Kacheln und Bilder des ersten sichtbaren Tabs; vorher luden sie beim Start für verborgene Tabs. |
| Speicher App-Prozess (38,5 MB) | ausgereizt | Rest ist Dioxus-VDOM, Tokio, Kataloge (reduziert). |
| Speicher Baum (233 MB) | an WebView2 | Browser 42, GPU 86, Renderer 43, Utility 23 MB; nur `--disable-gpu` senkt das, verworfen. |
| Leerlauf-CPU, Fenster verdeckt oder minimiert (2,6–6,2 ms/s) | ausgereizt | Der Zustand im Spiel. Mit einem maximierten zweiten Fenster als Abdeckung, je drei Läufe (`idle-hidden.mjs`): verdeckt 2,6/5,1/6,2, minimiert 4,6/4,6/3,6 ms/s; GPU-Prozess 0, Renderer 0–2. `visibilityState` bleibt `visible` (WebView2 meldet es nicht), der Compositor ruht trotzdem. |
| Leerlauf-CPU, Fenster sichtbar (≈ 27 ms/s) | an Haustier + Compositor | In ruhigen Haustier-Phasen ≈ 10 ms/s, beim Laufen 20–40; das Haustier ist eine Funktion, kein Fehler. Ein Schritt kostet jetzt ≈ 30 % weniger. |
| Exe (52,9 MB) | Entscheidung offen | Fat LTO −16 %, kostet sechs Minuten je Build (L5). |

## Nicht gemessen

- Im Spiel (League lief nicht): CPU/GPU im Spiel, Frametimes (PresentMon), Overlay-Renderer.
- Overlay-Prozess: die Overlay-Pipe trägt keinen Datenordner-Suffix (bewusst, Sicherheitsnaht),
  daher lief die Messinstanz mit `COMPANION_OVERLAY=off`.
- Installer (`dx bundle`) und Erststart nach Installation.
