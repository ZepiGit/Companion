# 73 — Dioxus: Remount über Keys prüfen
Status: ready
Blocked by: 59
Phase: P5
Type: bug

## Ziel
Jede Stelle der Dioxus-App, die einen Neuaufbau (frische Bildversuche, frische Asset-Schnappschüsse, zurückgesetzter Komponentenzustand) über einen wechselnden `key` erzwingen will, baut tatsächlich neu auf.

## Herkunft
Fund aus Ticket 59, Runde 3: In Dioxus 0.7 unterscheidet ein `key` nur Knoten innerhalb einer Liste. Ein einzelner Knoten mit `key` und gleicher Vorlage wird wiederverwendet, sein Zustand bleibt. `ProfileContent { key: render_seq }` aus Ticket 57 hat deshalb nie neu gemountet; 59 hat es auf eine Ein-Element-Liste umgestellt (`for render in [seq] { ProfileContent { key } }`). Dieselbe Annahme steckt vermutlich an weiteren Stellen, u. a. `MatchesSection` (Ticket 58, Schlüssel = Listen-Generation), Panels und Karten in Builds (50), Champs (51), Einstellungen (48/49), Detailseite (52).

## Schritte
1. Alle `key:`-Stellen in `crates/companion-app/src` finden, die außerhalb einer Liste stehen oder als einzelner Knoten einen Neuaufbau erzwingen sollen; je Stelle prüfen, ob der Neuaufbau beabsichtigt ist (Kommentar, Test, Ticket-Answer).
2. Wo er beabsichtigt ist: auf das Muster aus Ticket 59 umstellen (oder einen gemeinsamen Helfer, z. B. eine `Remount`-Komponente) und je Stelle einen Test, der den Zustand vor und nach dem Schlüsselwechsel vergleicht (Hook-Zustand, Bildversuch).
3. Prüfen, ob bestehende Tests, die den Neuaufbau zu belegen glauben, ihn wirklich belegen (Mutationsprobe: Schlüssel entfernen → rot).

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Liste aller geprüften Stellen mit Ergebnis im Answer.
- Commit `fix(app): remount keyed views where a rebuild is meant`.

## Answer
