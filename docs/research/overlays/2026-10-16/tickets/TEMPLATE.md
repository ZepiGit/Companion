# Ticket <ID> — <Titel>

Ziel (1–2 Sätze, sichtbares Verhalten)

Spec-Referenz: docs/research/overlays/2026-10-16/spec-<feature>.md §… · PLAN.md §…

Besitz (exklusiv editierbar): <Dateiliste>
Nur lesen: <Dateiliste>
Nicht anfassen: alles andere, insbesondere <…>

## Schritte
Nummeriert, je Datei/Funktion/Zeilenbereich, mit exakten Namen, Signaturen, Konstanten, Koordinaten,
Event-/Command-Namen, Settings-Keys, i18n-Keys (de+en+es+ko), CSS-Tokens.

## Datenverträge
Payload-Shapes (Rust struct ↔ JS), Defaults, Fehlerfälle.

## Übernommener Fremdcode
Quelle (Pfad:Zeile / VA) + Anpassungen, Herkunftskommentar im Code (deutsch).

## Konventionen
el()/svgEl() statt innerHTML, lock_recover(), kein emit unter Lock, Terminal-Tokens (`--line`, `--accent`,
0-Radius, Mono), deutsche Warum-Kommentare, keine neuen Dependencies, Node-kompatible Syntax (kein Bundler),
klassische Skripte (keine ES-Module), `typeof I18N !== "undefined"`.

## Tests/Manifeste
Welche Tests/Fixtures/Manifest-Einträge anpassen/neu.

## Gezielte Checks (nur diese ausführen)
z. B. `node --test ui/tests/<x>.test.mjs`; aus `src-tauri/`: `cargo test <name>` (MSVC-Default-Toolchain, KEIN `+stable-x86_64-pc-windows-gnu`).

## Akzeptanzkriterien
Nummeriert, beobachtbar, prüfbar.

## Nicht-Ziele
