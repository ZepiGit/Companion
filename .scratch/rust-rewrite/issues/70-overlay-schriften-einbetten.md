# 70 — Overlay: Schriften im Binary einbetten
Status: ready
Blocked by: 29, 30, 31, 32
Phase: P3
Type: bug

## Ziel
Das ausgelieferte `companion-overlay.exe` zeichnet mit JetBrains Mono wie das Webview-Overlay, auch auf einem Rechner ohne Quellbaum.

## Herkunft
Fund aus der Nachbesserung von Ticket 30, vom Orchestrator bestätigt: `crates/companion-overlay/src/main.rs:569` (`install_fonts`, seit Ticket 26) liest die Schriftdateien zur Laufzeit von `env!("CARGO_MANIFEST_DIR")/../../ui/assets/fonts`. Im ausgelieferten Binary existiert dieser Pfad nicht; alle Panels fallen dann auf die egui-Standardschrift zurück. Tests und die Linux-Snapshots merken es nicht, weil sie im Quellbaum laufen.

## Lies zuerst
- `crates/companion-overlay/src/main.rs` (`install_fonts`), `src/theme.rs` (`install_fonts_with`, `FontFiles` aus Ticket 30)
- `ui/assets/fonts/` (Dateien, Lizenz), `ui/variants.css`, `ui/loadscreen.html` (@font-face)
- Ticket 30 Answer (Consolas als Systemschrift für das Item-Diff-Panel)

## Schritte
1. JetBrains-Mono-Dateien per `include_bytes!` einbetten; die Lizenzdatei der Schrift liegt dem Paket bei bzw. ist im About/Lizenzhinweis aufgeführt (wie es die alte UI handhabt prüfen).
2. Die Systemschrift (Consolas, Ticket 30) bleibt ein Laufzeit-Lesezugriff aus `%SystemRoot%\Fonts`, ohne Abhängigkeit vom Quellbaum.
3. Den Preview-Szenario-Pfad (`main.rs:188`) prüfen: nur für `--preview` relevant; wenn er im Paket gebraucht wird, ebenfalls einbetten oder dokumentieren.

## Orakel
Test, der `install_fonts` ohne Zugriff auf `ui/assets/fonts` aufruft (z. B. Arbeitsverzeichnis und `CARGO_MANIFEST_DIR`-Pfad unerreichbar) und die Familie `JetBrains Mono` installiert vorfindet. Mutationsprobe: Laufzeit-Lesen zurück → rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh supply`

## Fertig, wenn
- Commit `fix(overlay): embed the overlay fonts in the binary`.

## Grenzen
Keine neuen Schriften; nur die, die die alte UI ausliefert.

## Answer
