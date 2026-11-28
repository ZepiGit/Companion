# Abschluss-Audit — was der Rust-Umbau gebracht hat

Stand: Branch `rewrite/p0-fundament`, Cutover-Commit `1474460`, danach `e39a1a1` (Preview/Standalone),
`44a5a02` (Speicherurteil + Token-Tests), `1591859` (fmt/clippy), `a21bf8e` (Doku).
Jede Zahl steht neben dem Befehl, der sie erzeugt; Zahlen, die Windows und ein laufendes Spiel
brauchen, sind als „nur unter Windows" markiert und **nicht** behauptet.

## 1. Was weg ist

| Weg | Zeilen | Dateien | Beleg |
|---|---|---|---|
| `ui/` (Vanilla-JS-Frontend, Tests, Fixtures) | 54 141 | 99 | `git diff --numstat 1474460^ 1474460 -- ui/ \| awk '{a+=$2} END{print a, NR}'` |
| `tools/oracle/` (Node-Orakel, 680 Fälle) | 23 585 | 64 | dito für `tools/oracle/` |
| `src-tauri/` (Rest der Tauri-Shell) | 2 958 | 20 | dito für `src-tauri/` |
| Summe Cutover | **80 684** | **183** | Summe der drei Zeilen |

Dazu außerhalb des Cutover-Commits: die über P0–P5 portierten Teile (das alte Backend wanderte
Modul für Modul nach `crates/`; D-71 nennt den Ausgangsstand mit 48 787 Zeilen Rust-Backend und
30 458 Zeilen Vanilla-JS).

## 2. Was da ist

| Crate | src-Zeilen | Test-Zeilen | `#[test]`/`#[tokio::test]` |
|---|---|---|---|
| companion-core | 54 727 | 22 122 | 594 |
| companion-backend | 54 951 | 4 099 | 768 |
| companion-app | 50 557 | 10 985 | 640 |
| companion-overlay | 17 048 | 31 167 | 874 |
| companion-ipc | 4 984 | 3 756 | 112 |
| companion-win | 916 | 0 | 18 |
| **Summe** | **183 183** | **75 885** | **3 006** |

Befehle: `for c in core backend app overlay ipc win; do find crates/companion-$c/src -name '*.rs' | xargs wc -l | tail -1; find crates/companion-$c/tests -name '*.rs' | xargs wc -l | tail -1; done` ·
`grep -rn '#\[test\]\|#\[tokio::test\]' crates/companion-<c>/{src,tests} | wc -l`.

Goldens: **50** Dateien in `crates/companion-core/tests/golden` (`ls | wc -l`), **116** Panel-
Snapshots in `crates/companion-overlay/tests/snapshots` (`find … -name '*.png' | wc -l`).

Test-Suiten über die Goldens hinaus: **408** Playwright-Fälle der Familie `app`
(`npm run test:next`, `gates.sh next`), **4** Standalone-Fälle (`npm run test:standalone`,
30,9 s), **23** Node-Verträge (`npm test`), **6** Theme-Token-Tests, **459** App-Lib-Tests
(`cd crates/companion-app && cargo test --lib`).

Dependencies: **387** eindeutige Crates im Wurzel-Workspace
(`cargo tree --prefix none -q | sed 's/ (\*)$//' | sort -u | wc -l`). Der Ausgangsstand steht in
`baseline.md`; ein direkter Vorher/Nachher-Vergleich der Cargo-Zahl existiert dort nicht, deshalb
hier nur der Nachher-Wert.

## 3. Gates (Stand dieses Berichts)

| Stufe | Befehl | Ergebnis |
|---|---|---|
| rust | `scripts/gates.sh rust` | Exit 0 — fmt/clippy/Tests beider Workspaces |
| win | `scripts/gates.sh win` | Exit 0 — clippy für `x86_64-pc-windows-gnu` |
| next | `scripts/gates.sh next` | **408/408** auf dem Endstand |
| supply | `scripts/gates.sh supply` | Exit 0 — `cargo deny check` + `cargo audit` beider Lockfiles |
| verify | `npm run verify` | Exit 0 — 405 App-Fälle (56 min, Stand `1474460`) + 4 Standalone (30,9 s) |
| Cutover | `node scripts/cutover-check.mjs` | grün: kein `src-tauri`, kein `tauri` in `Cargo.toml`, Assets da, Binärname `lol-companion` |
| Zuordnung | `node scripts/mapping-check.mjs` | 0/0 — nach dem Cutover prüft das Skript nichts mehr gegen `ui/tests/`; die 680 Zeilen sind der eingefrorene Eintrag, ihre Belege stehen in `docs/mapping/` |
| Design | `node .design-sync/build.mjs` | Exit 0, `validate: clean` |

CI (`verify.yml`): `windows` (fmt/Clippy/Tests beider Workspaces, Design-Check), `linux-core`
(`gates.sh rust`), `native-smoke` (`npm ci`, Build beider Exes, Overlay- und Sprach-Selbsttest,
beide `--smoke`-Läufe, CDP-Smoke) und `supply-chain`. Die
Playwright-Familie `app` ist ein **lokales/Linux-Gate** (Linux-Baselines); ein eigener CI-Job dafür
ist der offene Punkt unten.

## 4. Aufgeräumt in diesem Audit

- `scripts/serve-next.mjs` gelöscht — seit dem Cutover ohne Aufrufer (nur noch in einem
  Ticket-Text erwähnt).
- Feature `test-util` in `companion-backend` entfernt — die Helfer `initialize_in_memory` und
  `test_connection` werden ausschließlich aus den eigenen `#[cfg(test)]`-Modulen benutzt; die drei
  `cfg(any(test, feature = "test-util"))` sind jetzt `cfg(test)`.
- Sechs Begründungstexte in `tests/preview/interaction-manifest.js` zeigten auf gelöschte Specs
  (`ui/tests/*.test.mjs`, `minimap-timers.spec.js`, `jungle-route.spec.js`, `overlay-w2.spec.js`);
  sie nennen jetzt die Tests, die es gibt (`overlay_cards.rs`, `overlay_wards_panel.rs`,
  `panel_wards.rs`, `panel_timers.rs`, `panel_jungle_route.rs`, `panel_jungler.rs`, `gate.rs`,
  `relic_tracker.rs`, `tests/preview/next/settings.spec.js`). Die Selektoren und Zählungen hat nur
  der Text geändert — der Contract-Test liest keine Begründungen.
- `deny.toml`: unverändert. Die vier Ignores (`ttf-parser`, `zvariant`, `zbus_names`,
  `zvariant_derive`) sind weiterhin im Lockfile (`grep 'name = "<crate>"' Cargo.lock`), alle
  transitiv im eframe/winit-Stack und nur Linux/BSD — die Begründung im Kopf des Blocks gilt.

## 5. Offen bis Push / bis Windows

- **Playwright-Familie `app` läuft nicht in der CI.** `verify.yml` fährt `gates.sh rust`,
  `gates.sh supply`, den Windows-Build mit Selbsttests und den CDP-Smoke — die 408 App-Fälle
  laufen nur lokal. Ein Linux-Job `npm run next:build && npm run test:next` fehlt; die
  Linux-Baselines sind die Voraussetzung dafür, dass er auf `ubuntu-latest` grün sein kann.
- **Windows-Tabelle in `STATE.md`** (45 Zeilen): WebView2-Laufzeit der `document::eval`-Brücken,
  Win32-Klickdurchlass, SAPI-Stimme, Systemschriften (Consolas/Malgun), echte Pipe-Verdrahtung,
  Installer-Build (`dx bundle`, `[bundle] external_bin` für `companion-overlay.exe`), Release-Exe
  unter `%OUT%`. Viele Punkte deckt der Windows-CI-Job inzwischen automatisch ab; die Tabelle wurde
  nicht Zeile für Zeile abgehakt, sondern nur um den Hinweis ergänzt, was CI belegt.
- **Messwerte** (Startzeit, CPU, Private Bytes im Spiel): Verfahren steht in
  `docs/MEASURING.md`; Zahlen gibt es erst nach einer Windows-Messung. Nichts behauptet.

## 6. Review durch Michel

Aus `STATE.md` › „Review durch Michel" und den Tickets, die mit „Offen bis Push" endeten:

- Tickets 36, 42, 43, 44, 45 — Produkt-/Vanguard-Freigaben, die Michels Entscheidung brauchen
  (SAPI-Stimme, Pipe-ACL, `cfg(windows)`-Tests, Last-Reihenfolge, League-Client-Zertifikate).
- Ticket 63 — Cutover abgenommen, Installer-Durchgang offen (siehe Punkt 5).
- Ticket 78 — die verbliebenen Zuordnungslücken (siehe unten) sind benannt, nicht als Deckung
  behauptet.

## 7. Live-Abnahme im Spiel ausstehend

- Native Overlays in einer echten Partie (Karten, Jungler-Heatmap, Timer, Wards, Augments): die
  Szenario-Snapshots sind Lavapipe-Bilder von Linux, die Panels sind gegen die echten
  Live-Client-Daten noch nie gelaufen.
- Haustier: Gesten-Takt, Verdeckung durch Controls, `isDegraded`-Hinweis unter WebView2.
- Empfehlungen und Meta-Frische gegen ein laufendes Data-Dragon/CDN mit echtem Patchstand.
- Desktop-Shell: Tray-Autostart, zweiter Start über die Pipe, Overlay-Kind, `--smoke` im Spiel.

Alle drei Listen sind Arbeitslisten, keine Behauptungen: was hier steht, ist **nicht** verifiziert.
