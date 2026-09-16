# Orchestrierte Worker-Paarung (GLM-5 + DeepSeek V4 Flash) — Setup-Handoff

Datum: 2026-08-15
Autor: Claude (Orchestrator)

## Ziel und Akzeptanzkriterien

Herdr-Session so konfigurieren, dass **Claude** (dieser Agent, Orchestrator +
Integrator) und zwei gleichberechtigte Worker — **GLM-5** (GLM 5, Vertex AI,
Pane `w2W:p1`) und **DeepSeek V4 Flash** (deepinfra, Pane `w2Z:p1`) — einen
gemeinsamen Task plan-first bearbeiten: Worker planen zuerst (Plan-Mode, vom
Nutzer per `/plan` aktiviert), fuehren nach Freigabe autonom aus; Claude teilt
in disjunkte Scopes, orchestriert und fuehrt zusammen. Konkreter Task folgt
spaeter vom Nutzer („Nur Setup jetzt“).

Akzeptanzkriterien:
- Beide Worker sind als omp-Agenten in der Herdr-Session aktiv und adressierbar.
- Rollen, Adressierung, Plan-first-Ablauf, Scope-Regel und Merge-Prozess sind
  dokumentiert.
- Task-Karten-Vorlage fuer den naechsten gemeinsamen Task existiert.
- Konfliktsicherheit im gemeinsamen Checkout (ohne Worktree) ist geregelt.

## Design- und Implementierungsentscheidungen

- **Kein Worktree, disjunkte Scopes**: alle Agenten laufen im selben
  main-Checkout (Branch `feature/ui-overhaul-live-suite`). Nutzerentscheid:
  disjunkte File-Scopes statt neuem Worktree. Konfliktzonen fasst nur ein Agent.
- **Roster (Nutzerentscheid)**: GLM-5 bleibt, DeepSeek V4 Flash wird als zweiter
  Worker ergaenzt. Claude teilt in disjunkte Scheiben und orchestriert.
- **Plan-first (Nutzerentscheid)**: Worker planen zuerst im Plan-Mode; der Nutzer
  aktiviert `/plan` in beiden Worker-Tabs; nach Freigabe fuehren sie autonom aus.
- **Kan. Protokoll** in `.agents/WORKER_PAIRING.md` (aus `GLM5_PAIRING.md`
  umbenannt, da jetzt zwei Worker); referenziert von `.agents/COORDINATION.md`
  und `HERDR_SETUP.md`.

## Geaenderte Dateien

- `.agents/WORKER_PAIRING.md` (neu; ersetzt GLM5_PAIRING.md) — Rollen,
  Adressierung, Plan-first-Ablauf, Scope-Regel, Merge-Prozess, Task-Vorlage.
- `.agents/COORDINATION.md` — GLM-5 + DeepSeek in Worker-Layout ergaenzt.
- `HERDR_SETUP.md` — beide Worker in Rollentabelle + Orchestrierungs-Abschnitt.
- `.agents/TASKS.md` — Setup-Task als done geclaimt.
- `docs/agent-handoffs/2026-08-15-worker-pairing-setup.md` (dieser Handoff).

## Verifikation

- `herdr agent get w2W:p1` → GLM-5 (omp, GLM 5 Vertex) — bestaetigt.
- `herdr agent get w2Z:p1` → DeepSeek V4 Flash (omp, deepinfra) — bestaetigt;
  Workspace `DeepSeek-V4-Flash` ueber `herdr workspace create` + `herdr pane
  run w2Z:p1 omp --model deepinfra/deepseek-ai/DeepSeek-V4-Flash-0731` gestartet.
- Prompt-Kanal: Bereitschaftscheck an GLM-5 erfolgreich („Ich (GLM-5) bin
  bereit.“); DeepSeek-Worker gestartet und im Pane aktiv.
- Alle Agenten im selben Checkout (Branch `feature/ui-overhaul-live-suite`).

## Manuell pruefen / Ablauf fuer den naechsten Task

1. `.agents/WORKER_PAIRING.md` lesen, Task-Karte `.agents/DUO_TASK_CARD.md`
   ausfuellen (disjunkte Scopes festlegen).
2. Task in `.agents/TASKS.md` claimen.
3. Nutzer aktiviert `/plan` in `w2W:p1` und `w2Z:p1`.
4. Claude promptet beide Worker per `herdr agent prompt w2W:p1|w2Z:p1 "<Scope +
   Akzeptanzkriterien>"`; jeder erstellt seinen Plan.
5. Nach Freigabe fuehren die Worker autonom aus; Claude arbeitet an eigenem Scope.
6. Claude prueft Disjunktion (git status/diff), merge + Handoffs, done markieren.

## Grenzen / Nicht-Ziele

- Kein konkreter Task zugewiesen (nutzerentscheidet „Nur Setup jetzt“).
- Kein eigener Worktree (Nutzerentscheid); bei staerkerer Ueberlappung spaeter
  ggf. Worktree nachziehen.
- Plan-Mode wird vom Nutzer in den Worker-Tabs aktiviert (nicht von Claude).
- `graphify update .` nicht fuer Setup/Doku ausgefuehrt; bei einem spaeteren
  Produkt-Task ist Graphify durch den zustaendigen Worker auszufuehren.

## Integrations- und Konflikthinweise

- Nur Setup-/Doku-Dateien geaendert, kein Produktcode; keine Merge-Konflikte
  mit Produktbranches erwartet.
- Naechster gemeinsamer Produkt-Task MUSS disjunkte Scopes einhalten, sonst
  clobbern sich die Agenten im selben Checkout.

## Reviewer-Checkliste

- [ ] WORKER_PAIRING.md deckt Rollen, Adressierung, Plan-first, Disjunkte-Scope-Regel und Merge ab.
- [ ] COORDINATION.md + HERDR_SETUP.md referenzieren WORKER_PAIRING.md, beide Worker gelistet.
- [ ] GLM-5 (`w2W:p1`) und DeepSeek (`w2Z:p1`) via `herdr agent get` bestaetigt.
- [ ] Board: Setup-Task als done, keine unbeabsichtigt geloeschten Zeilen.
