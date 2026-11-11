# 66 — Abschluss-Audit
Status: ready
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
