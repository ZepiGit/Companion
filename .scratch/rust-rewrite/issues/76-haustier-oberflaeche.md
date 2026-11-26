# 76 — Haustier-Oberfläche: Pose, Verdeckung, Pointerpfad, Speicherzustand
Status: ready
Blocked by: 61
Phase: P6
Type: task

## Ziel
Der Scuttler spielt seine Leerlauf-Gesten im Takt von `ui/pet.js` (Blick, Winken, Inspizieren, Blinzeln), geht aus, sobald ein Control seine Pose neu überdeckt, behält bei einem Layout-Neuaufbau zwischen Down und Up Capture wie Auswahl, und `window.LoLPet.state()` meldet den Speicherzustand aus `AppStorage.isDegraded` — statt Pose und `op` zu konstantisieren.

## Herkunft
Per-Fall-Audit der 50 alten Node-Fälle gegen den Port aus Ticket 61: vor den Reparaturrunden 21 `equivalent`, 15 `weaker`, 11 `wrong-target`, 3 `source-only-drop`. Die Runden 2–4 schlossen die Bond-Stufen, die sechs „changes presentation"-Fälle (`the_presentation_switches_change_only_the_drawing`), die drei Abwesenheits-Budgets (`pet_reproduces_the_js_golden` `off-rare`/`off-short`/`off-often`), die Persistenz- und Bindungsvertragsfälle (`pet-bond-store.spec.js`) und `an_unchanged_frame_writes_nothing`. Die verbleibenden 19 Fälle (7 `offen`, 12 `schwächer`) sind die Arbeit dieses Tickets: das Sprite hängt fest auf `data-k="idle0"` (`crates/companion-app/src/pet.rs:412, 769`), `op` ist in der Maschine konstant 1 (`:966`), `phase`/`op` folgen nur `mode` und der Präsenz (`:309–322, 1265`), und `#pet-notice` gibt es nicht.

## Lies zuerst
- `ui/pet.js:617–631, 745` (Gewichte, Gestensequenzen, `spriteFor`-Takt, `Math.random`), `:304, 747, 858` (`available()`, `coveredFrac`, `off`-Aktion)
- `ui/pet.js:565–598` (Capture, Abschluss vor dem Freigeben, `suppressUntil`); `ui/tests/pet-bond.test.mjs:129, 276, 305, 315`
- `ui/pet.js:19–21, 332, 473, 980`; `ui/storage.js:30` (`isDegraded`, `pet.memoryOnly`); `ui/tests/pet-bond.test.mjs:209`
- `ui/tests/pet-curiosity.test.mjs:75–99, 139`
- Port: `crates/companion-app/src/pet.rs:309–322, 375–780, 907–1310` (Präsenz, Sprite, Maschinenskript, Hook), `crates/companion-core/src/pet.rs` (`frame`, `Presence`, `relate`), `crates/companion-core/tests/golden/pet.json`, `tools/oracle/cases/pet.mjs`

## Ändere/Erzeuge
- `crates/companion-core/src/pet.rs`: Pose-Schleife als reine Funktionen (Takt, Gewichte, Sequenzen, injizierter Zufall) und die Verdeckungs-Entscheidung; falls Punkt 5 nach Rust wandert, `relate` als einziger Entscheider.
- `tools/oracle/cases/pet.mjs`, `crates/companion-core/tests/golden/pet.json`, `crates/companion-core/tests/pet.rs`: Golden- und Reihenfolgen-Tests für Takt und Gesten.
- `crates/companion-app/src/pet.rs`: `data-k` samt `box-shadow` je Frame, `storage`/`notice` im Hook, `#pet-notice`, Capture mit Id-Prüfung, Verdeckung aus dem Messlauf.
- `tests/preview/next/pet-life.spec.js` (neu), `tests/preview/next-parity.json` (eine Zeile), `crates/companion-app/tests/ssr.rs`.

## Orakel
Je Punkt ein Test, der vor der Umsetzung rot ist. Die reinen Teile als Golden-Fälle aus dem echten `ui/pet.js` (`Date.__petOracle`), die Hook-Seite in `pet-life.spec.js` gegen den Web-Build. Mutationsproben: `blink`-Fenster auf 0, Gewichte auf eine Geste festgelegt, Verdeckung ignoriert, Capture vor dem Abschluss freigegeben, `isDegraded` ignoriert — jeweils der genannte Test rot, danach per `cmp` zurück.

## Schritte
1. **Pose-Schleife:** `idle0`/`idle1` im 0,8-s-Wechsel und `blink` in den letzten 0,2 s je 3,4 s (`ui/pet.js:745`); `planNext` wählt `greet`/`inspectSpot` mit den Gewichten aus `:617–621` und spielt die Sequenzen aus `:630–631`, Zufall injiziert. Das Sprite trägt Schlüssel und `box-shadow` aus `POSES`/`frame` (`:93–120`) je Frame statt fest `idle0`. Stellt `curiosity:79` (beide Parameter) wieder her.
2. **Verdeckung:** Ein Control, das die Pose neu überdeckt, bricht die Neugier ab; ohne freie Ausweichzelle `phase off`, `op 0` (`:747, 858`), und `available()` verlangt `op > 0` (`:304`). Heute folgen `phase`/`op` nur `mode` und der Präsenz. Stellt `pet-bond:183` und `curiosity:139` wieder her.
3. **Pointer-Capture:** Aufsetzen kapert den Zeiger (aufs Gras lädt ein), der Abschluss läuft vor dem Freigeben, `lostpointercapture` zählt nur bei gehaltener Id, doppeltes `pointerup`/`click` eine Mahlzeit; ein Layout-Neuaufbau zwischen down und up verliert weder Capture noch Auswahl (`:565–598`). Stellt `pet-bond:129, :276, :305, :315` wieder her.
4. **Speicherzustand:** `AppStorage.isDegraded` (über die bestehende Naht gelesen) erscheint als `storage: "memory"` und als Hinweis `pet.memoryOnly` in `#pet-notice` (`ui/pet.js:19–21, 332, 473, 980`); die Mahlzeit zählt, dauerhaft geschrieben wird nichts. Stellt `pet-bond:209` wieder her.
5. **Tote Bindungs-API:** `relate`, `PetMode`, `offer_enter`, `match_suspends`, `frame_writes` und `obstacles_from_measure` sind getestet, haben aber keinen Produktionsaufrufer; verbindlich ist allein das injizierte `machine_script`. Eine Richtung wählen und ausführen — Entscheidungen nach `pet::relate` ziehen und das Skript als DOM-Hülle behalten, oder die tote API löschen und das Skript als verbindlich erklären —, Tests mitziehen und die verworfene Richtung im Answer begründen.
6. Zuordnungstabelle im Answer: je genanntem Fall der neue Test oder der Beleg, dass er in Rust liegt.

## Gates
`scripts/gates.sh rust && scripts/gates.sh next && scripts/gates.sh live`

## Fertig, wenn
- Golden: `cargo test -p companion-core --test pet` grün, inklusive `idleFrames`, `gesture`, `covered`.
- `pet-life.spec.js` zeigt: Sprite-Schlüssel und `box-shadow` wechseln über die Frames; `phase off`/`op 0` nach neuem Verdecken; doppelte Pointer-Events zählen eine Mahlzeit, und ein Neuaufbau zwischen down/up hält Capture und Auswahl; `storage: "memory"` mit sichtbarem, nicht persistentem `#pet-notice`.
- Punkt 5: kein getesteter Zustandsentscheider bleibt ohne Produktionsaufrufer; der `grep`-Beleg steht im Answer.
- `next-parity.json` nur erweitert, `live` nicht schlechter als `baseline.md`.

## Grenzen
Rastermessung und A*-Lauf bleiben, wo Ticket 61 sie gebaut hat (`companion-core::pet`, `app pet.rs`), und werden hier nicht neu geschrieben; auch der Takt des Laufs — ein Zellschritt je ~120 ms aus der gemessenen Tasche, samt Pause bei Match, Abwesenheit, verborgenem Dokument und offenem Input — gehört zu 61 und ist dort belegt. Hier bleiben die **Bildfolge und die Posenauswahl**: `idle0`/`idle1` im 0,8-s-Wechsel, `blink` in den letzten 0,2 s je 3,4 s, die Gewichte und Sequenzen von `greet`/`inspectSpot`/`roam`/`lookout`/`hide`/`groom`/`rest`/`think` (mit injiziertem Zufall), die Verdeckungs-Entscheidung (`coveredFrac`, `phase off`, `op 0`) und der Pointerpfad. `ui/pet.js` und `ui/storage.js` bleiben unverändert, bis der Cutover sie entfernt. Kein neuer Storage-Key, keine Vertragsänderung; `data-k`/`box-shadow`/`storage` bleiben additiv. Punkt 5 erlaubt beide Richtungen: ausgeführt wird genau eine, die andere steht im Answer — entweder die Entscheidungen nach `pet::relate` gezogen und das Skript als DOM-Hülle, oder die tote API gelöscht und das Skript verbindlich. Die hohe Viewport-Messung (1568×2400, kein Pfad im Deckel) bleibt der Nebenbefund aus 61, nicht hier.

## Answer
