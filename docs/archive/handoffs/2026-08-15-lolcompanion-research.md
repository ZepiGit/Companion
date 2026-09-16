# LoL Companion Research + Knowledge Base — Merge-Handoff

Datum: 2026-08-15
Autor: Claude (Orchestrator + Integrator); Research-Slices: GLM-5 + DeepSeek V4 Flash

## Ziel und Akzeptanzkriterien
Master-Spec `C:\Users\miche\Documents\Promt.txt` (59 Abschnitte): tiefes Verständnis des
League-Ökosystems, dauerhafte Knowledge Base, Vergleich mit Referenzprojekten, priorisierte
Verbesserungsvorschläge. **Research-only — kein Produktcode, keine Laufzeitänderung** (harte
Freigabeschranke). Erfüllt: KB unter `docs/research/` + `resources/knowledge/`, Baseline + Produktgrenze,
alle Quellen untersucht, Empfehlungen klassifiziert + priorisiert, 4 Ebenen vorhanden.

## Design- und Implementierungsentscheidungen
- **3-Wege-Split (disjunkt)** laut `.agents/DUO_TASK_CARD.md`: GLM-5 ecosystem+8 league; DeepSeek
  projects+4 league+2 JSON; Claude (Orchestrator) Index/Baseline/Architektur/Vergleich/Empfehlungen/
  Report + 3 JSON + Merge.
- Kein Produktcode angefasst; nur `docs/research/`, `resources/knowledge/`, `.agents/*`, `HERDR_SETUP.md`, Handoffs.

## Geänderte/erzeugte Dateien
Worker (GLM-5): `docs/research/ecosystem/{LCU,RIOT_CLIENT,COMMUNITYDRAGON,DATA_DRAGON}.md`,
`docs/research/league/{GAMEFLOW,CHAMP_SELECT,QUEUES_AND_MODES,RUNES,SUMMONER_SPELLS,ITEMS,ASSETS,PATCH_AND_VERSIONING}.md`.
Worker (DeepSeek): `docs/research/projects/{JOI,LEAGUEJAX,LEAGUEPRANK,LEAGUESTATS,LOL_DDRAGON,LEAGUECLIENTDEBUGGER}.md`,
`docs/research/league/{ROLES_AND_POSITIONS,SUMMONER_PROFILE,LIVE_GAME,MATCH_HISTORY}.md`,
`resources/knowledge/{events,asset-mappings}.json`.
Claude (Merge): `docs/research/README.md`, `SOURCES.md`, `assessment/LOL_COMPANION_BASELINE.md`,
`architecture/{PATTERNS,INTEGRATION_CANDIDATES,REJECTED_IDEAS,KNOWN_LIMITATIONS}.md`,
`COMPARISON_MATRIX.md`, `RECOMMENDATIONS.md`, `FINAL_REPORT.md`,
`resources/knowledge/{sources,endpoints,integration-candidates}.json`, dieser Handoff.
Zusätzlich: `.agents/DUO_TASK_CARD.md`, `.agents/TASKS.md` (Status), `.agents/WORKER_PAIRING.md`, `HERDR_SETUP.md`.

## Verifikation
- Alle 5 `resources/knowledge/*.json` valide (`python -c json.load`), 37 Research-Dateien netto.
- Disjunkte Scopes per Dateinamen eingehalten (kein Pfad von zwei Agenten; `league/` zeigt 12 disjunkte Dateien).
- Kein Produktcode geändert (git status: nur Research + .agents + Setup + Handoffs; graphify-out unberührt von Task).
- Kern-Findings quellenbelegt (backgroundSkinId-Encoding, Rollen-/Lane-Quellen, CommunityDragon metadata-only, Gameflow).

## Manuelle Prüfung / nächster Schritt
1. `docs/research/README.md` als Einstieg lesen.
2. `RECOMMENDATIONS.md` / `FINAL_REPORT.md` → Entscheidung des Nutzers (R1/R2/W3/W4 + Skills).
3. Nach Freigabe: Implementierungsphase (eigener Task; weiter disjunkt/read-only).

## Grenzen / Nicht-Ziele
- Keine Implementierung (wartet auf Nutzerfreigabe). Keine Agent-Skills angelegt (nur empfohlen).
- Ein paar `HYPOTHESIS`-Einträge (Live-Stabilität `assignedPosition`/`position`) beim nächsten echten Match verifizieren.
- GLM-5 markierte die Board-Zeile eigenmächtig `done` (Scope-Verstoß); von Claude korrigiert auf `in-progress` (Merge offen).

## Integrations-/Konflikthinweise
- Kein Produktcode → keine Merge-Konflikte mit Produktbranches. Nur Doku-/Research-Dateien neu.
- Board: Research-Task jetzt (nach Merge) als done zu führen.
- `graphify update .` für Doku-/Research-Dateien nicht erforderlich; bei späterem Produkt-Task durch zuständigen Worker.

## Reviewer-Checkliste
- [ ] README.md indexiert alle Dateien; jede Datei vorhanden.
- [ ] JSON (5) valide; Disjunktion eingehalten.
- [ ] Kein Produktcode geändert (git status geprüft).
- [ ] Produktgrenze + Empfehlungen klar; Entscheidung nötig.
