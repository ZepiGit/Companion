# Domain Docs

Layout: **single-context**.

## Vor der Codebase-Erkundung lesen

- `GLOSSARY.md` an der Repo-Wurzel: Begriffe und Definitionen.
- `docs/adr/`: Entscheidungen zum betroffenen Bereich.
- `docs/DECISIONS.md`: relevante bestehende Architektur- und Produktentscheidungen
  dieses Repos. Diese Quelle bleibt erhalten.

Fehlen `GLOSSARY.md` oder `docs/adr/`, still weiterarbeiten:
die Abwesenheit nicht melden und keine vorsorgliche Anlage vorschlagen.
`/domain-modeling`, auch über `/grill-with-docs` oder
`/improve-codebase-architecture` erreichbar, legt diese Dokumente erst an,
wenn Begriffe oder Entscheidungen tatsächlich geklärt werden.

## Dateistruktur

- `GLOSSARY.md`: ein gemeinsames Glossar für das Repo.
- `docs/adr/NNNN-<slug>.md`: einzelne Domain-ADRs.
- `docs/DECISIONS.md`: bestehende Entscheidungssammlung.

Dieses Setup erstellt nur die Consumer-Regeln, keine leeren Domain-Dokumente
und keine automatische Migration der vorhandenen Entscheidungen.

## Glossar-Vokabular verwenden

Domain-Konzepte in Issue-Titeln, Refactor-Vorschlägen, Hypothesen und Testnamen
mit den im Glossar definierten Begriffen benennen.

Fehlt ein benötigter Begriff, prüfen, ob er zur Projektsprache gehört.
Eine echte Begriffslücke für `/domain-modeling` festhalten.

## Entscheidungskonflikte kenntlich machen

Widersprüche zu einem ADR oder einer Entscheidung in `docs/DECISIONS.md`
explizit benennen und die Wiedereröffnung begründen, statt die Entscheidung
stillschweigend zu überschreiben.
