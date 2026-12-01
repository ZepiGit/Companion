# 66 — Abschluss-Audit
Status: resolved
Blocked by: 65
Phase: P6
Type: task

## Ziel
Ein Bericht belegt mit Zahlen, was der Umbau gebracht hat und was offen ist; ungenutzte Abhängigkeiten und toter Code sind entfernt.

## Lies zuerst
- `.scratch/rust-rewrite/STATE.md`, `baseline.md`, alle `## Answer`-Abschnitte mit „Offen bis Push" oder „Review durch Michel"
- `CHANGELOG.md` (Messwerte der alten App: Abschnitte „Welle 3" und „Spiel-Last des Haustiers")

## Ändere/Erzeuge
- `.scratch/rust-rewrite/report.md` (neu), `docs/MEASURING.md` (neu), `Cargo.toml`-Dateien, `deny.toml`, `CHANGELOG.md`

## Schritte
1. Ungenutzte Dependencies: prüfe je Crate jede Dependency mit `grep -rn "<crate_name>::" crates/<crate>/src` und entferne die ohne Treffer; danach `scripts/gates.sh all`.
2. Toter Code: `cargo clippy` mit `-W dead_code -W unused` über den Workspace; entferne, was keinen Aufrufer hat.
3. `deny.toml`: entferne Ignores, deren Advisory nicht mehr im Baum ist (`cargo deny check` meldet „advisory was not encountered").
4. Zahlen für `report.md`: Zeilen Rust je Crate (`wc -l`), Zahl der Tests je Crate, Zahl der Golden-Fälle, Größe der Release-exe (Cross-Build), Zahl der Dependencies (`cargo tree --prefix none | sort -u | wc -l`) vor (aus `baseline.md`) und nach.
5. `docs/MEASURING.md`: Schritt-für-Schritt-Anleitung für Michel, wie er unter Windows Startzeit, CPU-Zeit und Private Bytes im Spiel misst, im selben Verfahren wie die Changelog-Messungen, damit die Werte vergleichbar sind.
6. `report.md` schließt mit drei Listen: „Offen bis Push", „Review durch Michel nötig", „Live-Abnahme im Spiel ausstehend".

## Orakel
`scripts/gates.sh all` grün nach dem Aufräumen; jede Zahl im Bericht steht neben dem Befehl, der sie erzeugt hat.

## Gates
`scripts/gates.sh all`

## Fertig, wenn
- `report.md` existiert mit Zahlen, Befehlen und den drei Listen.
- Commit `chore: final audit of the rust rewrite`.

## Grenzen
Keine Verhaltensänderung. Messwerte, die Windows und ein laufendes Spiel brauchen, werden beschrieben, nicht behauptet.

## Answer

**Ausgeführt.** Bericht und Messanleitung liegen vor, das tote Gewicht ist weg.

**Erzeugt:** `.scratch/rust-rewrite/report.md` (Zahlen mit dem Befehl daneben; die drei Schlusslisten „Offen bis Push", „Review durch Michel", „Live-Abnahme im Spiel"; Windows-Werte ausdrücklich als „nur unter Windows" markiert) und `docs/MEASURING.md` (Startzeit, CPU-Zeit als 60-s-Delta, Private Bytes, Renderer getrennt, GPU-Zähler, im selben Verfahren wie die Changelog-Messungen, mit Fallstricken und dem Grundsatz „nichts aufrunden").

**Entfernt:**
- `scripts/serve-next.mjs` — seit dem Cutover ohne Aufrufer (`grep -rn serve-next` findet nur noch eine Ticketnotiz).
- Feature `test-util` in `crates/companion-backend/Cargo.toml` — die Helfer `initialize_in_memory` und `test_connection` werden ausschließlich aus eigenen `#[cfg(test)]`-Modulen benutzt; die drei `cfg(any(test, feature = "test-util"))` sind `cfg(test)`, die Kommentare sagen das. `cargo check -p companion-backend` grün.
- Sechs Begründungstexte in `tests/preview/interaction-manifest.js`, die auf gelöschte Specs zeigten (`ui/tests/*.test.mjs`, `minimap-timers.spec.js`, `jungle-route.spec.js`, `overlay-w2.spec.js`); sie nennen jetzt existierende Tests (`overlay_cards.rs`, `overlay_wards_panel.rs`, `panel_wards.rs`, `panel_timers.rs`, `panel_jungle_route.rs`, `panel_jungler.rs`, `gate.rs`, `relic_tracker.rs::relic_snapshot_contract`, `tests/preview/next/settings.spec.js`). `node --check` grün; der Contract-Test liest keine Begründungen, nur Selektoren und Zählungen — die sind unverändert.

**Unbenutzte Dependencies:** keine gefunden. Die Prüfung je Crate (`grep -rn "<crate>::" <crate>/src <crate>/tests`) findet für jede Dependency des Wurzel-Workspaces und des App-Workspace mindestens eine Verwendung; `companion-win` führt seine drei Crate-Abhängigkeiten (`companion-backend`, `companion-ipc`, `serde_json`) in einem `[target.'cfg(windows)'.dependencies]`-Block; die Prüfung fand für alle drei eine Verwendung (`win_overlay.rs`), und `windows` selbst ist das FFI-Paket. Die sechs Crates bleiben unverändert.

**`deny.toml`:** unverändert. Die vier Ignores (`RUSTSEC-2026-0192`/`-0370`/`-0371`/`-0372`) sind weiterhin im `Cargo.lock` (`grep 'name = "<crate>"' Cargo.lock` → je 1 Treffer bei `ttf-parser`, `zvariant`, `zbus_names`, `zvariant_derive`), alle transitiv im eframe/winit-Stack und nur Linux/BSD; die Begründung im Kopf des Blocks gilt weiter.

**Offen (im Bericht benannt):** Die Playwright-Familie `app` läuft nicht in der CI (Linux-Baselines wären die Voraussetzung), und die Windows-Tabelle in `STATE.md` hat weiterhin 45 Zeilen. Beides steht in `report.md` unter „Offen bis Push".
