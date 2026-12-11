# Verified findings for `docs` that the first pass could not finish

Each row: source ticket #number | file of the finding | original claim (German) | verification note of the first pass.
The full instruction of a row is in `.scratch/cleanup-audit/r2/reports/<ticket>.md` under `## Cross` / `## Bugs` — read those sections of every ticket named below.

## CROSS (2)

- A-docs-01 #54 | `docs/APP_TESTS.md` | Zeilenverweise in docs/APP_TESTS.md und docs/mapping/*.md auf die Scope-Dateien sind veraltet | docs/mapping/*.md line anchors are outside owned paths: strip :NNN anchors there like APP_TESTS.md (sed -E 's/:[0-9]+::/::/g; s/(\.(rs|js)):[0-9]+/\1/g'); APP_TESTS part done under #45
- A-docs-02 #99 | `docs/research/overlays/2026-10-16/tickets/T4.1.md` | T4.1 wird noch aus der README verlinkt, verweist aber auf gelöschte JS-Testmatrix und überholte Zählungen | T4.1 body is historical; living link is outside owned paths - in README.md remove or mark historical the T4.1-Integrationsmatrix link (search T4.1-Integrationsmatrix)

## BUG (0)

