# Issue tracker: Local Markdown

Issues und Specs für dieses Repo liegen als Markdown-Dateien unter `.scratch/`.
Für diese Workflows werden keine GitHub- oder GitLab-Issues erstellt oder geändert.

## Konventionen

- Ein Verzeichnis je Feature: `.scratch/<feature-slug>/`.
- Die Spec liegt unter `.scratch/<feature-slug>/spec.md`.
- Implementierungstickets liegen einzeln unter
  `.scratch/<feature-slug>/issues/<NN>-<slug>.md`, nummeriert ab `01`.
  Keine zusammengefasste Ticketdatei.
- Der Triage-Zustand steht als `Status:` nahe dem Dateianfang.
  Die Rollennamen stehen in `docs/agents/triage-labels.md`.
- Kommentare und Gesprächsverlauf werden am Dateiende unter `## Comments` angehängt.
- Resolved Tickets bleiben in ihrem `issues/`-Ordner liegen (`Status: resolved`
  bzw. `## Answer`); es gibt kein gesondertes Archivieren oder Verschieben.

## „Im Issue-Tracker veröffentlichen“

Die passende Markdown-Datei unter `.scratch/<feature-slug>/` erstellen;
fehlende Verzeichnisse bei Bedarf anlegen.

## „Relevantes Ticket abrufen“

Die durch ihren Repo-relativen Pfad bezeichnete Ticketdatei lesen.
Lokale Tickets werden über Dateipfade statt über Remote-Issue-Nummern referenziert.

## Wayfinding-Operationen

Für `/wayfinder`: eine Map-Datei und eine eigene Datei je untergeordnetem Ticket.

- **Map:** `.scratch/<effort>/map.md` mit Notes / Decisions-so-far / Fog.
- **Ticket:** `.scratch/<effort>/issues/NN-<slug>.md`, nummeriert ab `01`,
  mit der zu klärenden Frage im Text.
  `Type:` enthält `research`, `prototype`, `grilling` oder `task`.
  In diesem Workflow bezeichnet `Status: claimed` bzw. `Status: resolved`
  den Bearbeitungszustand statt einer Triage-Rolle.
- **Abhängigkeiten:** `Blocked by: NN, NN` nahe dem Dateianfang.
  Ein Ticket ist frei, sobald alle genannten Tickets `resolved` sind.
- **Frontier:** offene, freie, nicht beanspruchte Tickets durchsuchen;
  die niedrigste Nummer gewinnt.
- **Claim:** vor Arbeitsbeginn `Status: claimed` setzen und speichern.
- **Resolve:** die Antwort unter `## Answer` ergänzen, `Status: resolved` setzen
  und eine kurze Zusammenfassung samt lokalem Dateiverweis in
  Decisions-so-far der `map.md` aufnehmen.
