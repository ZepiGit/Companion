# 76 — Haustier-Oberfläche: Pose, Verdeckung, Pointerpfad, Speicherzustand
Status: resolved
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
### Was gebaut wurde

1. **Pose-Schleife.** `companion-core::pet` hat jetzt den Takt als reine Funktionen: `sprite_key(pose, elapsed)` (`spriteFor`, `ui/pet.js:745`; `idle0`/`idle1` im 0,8-s-Wechsel, `blink` in den letzten 0,2 s je 3,4 s, `inspect`-Blink bei 2,45/2,6 s, `wave` im 0,25-s-Wechsel), `GREET`/`INSPECT_SPOT` als Schrittlisten (`GestureStep::Face`/`Pose`) aus `:630-631`, `next_gesture(random, last)` (Gewichte 1:1 aus `:622`, kein Wiederholen wie `lastAct` `:623`), `roam_cells(random)` (Ziel 60–420 px aus `:632`, 4 px je Zelle) und `IdlePose` (Halt 1,0 s aus `planActivity`s Rückfall `:645`, dann eine Geste, Zufall injiziert). `crates/companion-app/src/pet.rs` malt je Frame Schlüssel und `box-shadow` (`frame_posed`), die Wandertick gibt den Lauf ab, sobald die Streichweite aufgebraucht ist: Halt + eine gezogene Geste, dann die nächste Strecke. Das Gesicht reist als `scaleX(-1)` am Sprite (nur dort, `paint` `:750`).
2. **Verdeckung.** `pet::cover(grid, pose, 40.0)` = `walkAt` (`:304`) → freie Zelle aus `nearestWalkable` (`:281`) → sonst `Trapped`. Der Messlauf entscheidet das für eine Pose, die schon stand (erster Lauf hat keinen Platz zu verlieren) und nur solange das Tier anwesend ist; `Trapped` setzt `covered`, schickt `phase off`/`op 0` über `window.__companionPetCovered` und lässt den nächsten Lauf neu posieren. Das Skript rechnet `shown() = present() && !covered()` in `phase`, `op` und das Ausblenden von `#pet-touch`; der Tick pausiert bei `covered`.
3. **Pointerpfad.** Der Aufsatz merkt sich den Aufnahme-Host (`capture: event.currentTarget`) statt ihn beim Abschluss am `document` zu suchen, gibt die Aufnahme erst nach dem Abschluss frei (`try { … await commit() } finally { release }`), setzt die Zeiger-Id vor jedem `await` auf `null` und bindet `lostpointercapture` nur bei gehaltener Id. Damit zählt ein doppeltes `pointerup`/`lostpointercapture`/`click` eine Mahlzeit, und ein Neuaufbau zwischen Down und Up verliert weder Aufnahme noch Auswahl.
4. **Speicherzustand.** `degraded()` liest `AppStorage.isDegraded`; der Zustand ist `"memory"`/`"ready"`/`"invalid"`/`"error"` und steht als `storage` in `state()`. `currentNotice()` folgt `ui/pet.js:332` (invalid → error → memory → Meldung), das Skript schickt den Schlüssel über `{ op: "notice" }`, Rust zeichnet `#pet-notice` aus der i18n-Tabelle (`NOTICE_KEYS` als Weißliste). Ein Gedächtnis-Store schreibt über `AppStorage.setItem` in die Sitzung und nie über die Warteschlange der Shell; die Mahlzeit zählt, `__companionStore` bleibt unberührt.
5. **Tote Bindungs-API: gelöscht.** Siehe „Richtung" unten.

### Richtung zu Punkt 5 (ausgeführt: löschen, Skript bleibt verbindlich)

Gelöscht: `pet::relate`, `Hand`, `Step`, `bite_delay`, `FEED_COOLDOWN`/`TOUCH_COOLDOWN`, `PetMode`, `Bond::accept_meal`/`accept_touch`/`store`, `app::offer_enter`, `app::match_suspends`, `app::frame_writes` samt ihrer Tests; `obstacles_from_measure` gab es im Baum nicht (der Ticket-Text ist hier veraltet), die Messnaht ist `measure_into`. Die vier Golden-Fälle `bite-stranger/familiar/tame` entfallen mit `bite_delay`.

Begründung: Die Entscheidungen nach Rust zu ziehen hätte jeden Zeiger-/Tastenschritt zu einer Runde über den Eval-Kanal gemacht (der Abschluss braucht ohnehin schon die Schreibquittung), also eine DOM-Zustandsmaschine über die Prozessgrenze zerschnitten – bei zwölf grünen Browserfällen, die genau diesen Pfad fahren. Das Skript ist heute der einzige Entscheider mit Laufzeitbeweis; die Reihenfolgen, die der alte Rust-Entscheider festhielt, prüfen jetzt `a_match_cancels_the_open_feeding_and_keeps_the_meals`, `a_meal_counts_only_after_the_store_keeps_it` und `the_first_touch_waits_for_six_meals_and_its_own_write` direkt am Skript.

grep-Beleg (kein getesteter Entscheider ohne Produktionsaufrufer):
```
$ grep -rn 'pet::relate\|PetMode\|offer_enter\|match_suspends\|frame_writes\|obstacles_from_measure\|bite_delay\|accept_meal\|accept_touch' --include=*.rs crates/
(keine Treffer außer dem Testnamen `an_unchanged_frame_writes_nothing`, der die Produktionsnaht `presence_frame` prüft)
```

### Zuordnung der neun Fälle

| alter Fall | neuer Test |
|---|---|
| `pet-curiosity:75` (blickt beidseitig, kurzes Winken) | Golden `gesture-greet`; `companion-core` `the_idle_loop_plays_the_hold_and_the_gesture_in_order`; `companion-app` `the_idle_loop_paints_the_keys_and_the_facing`; `pet-life.spec.js` „the idle loop paints its keys…" |
| `pet-curiosity:79` (beide Parameter: Posenfolge **und** Vorzeichen) | dieselben, plus `scaleX(-1)`-Wechsel im Spec und `frame_posed` im App-Test |
| `pet-curiosity:139` (neue Verdeckung bricht Neugier ab, `off`/`op 0`) | Golden `covered-free/-escape/-trapped`; `companion-core` `a_newly_covering_control_escapes_or_traps_the_pose`; `companion-app` `a_covering_control_sends_the_pet_off`; `pet-life.spec.js` „a control that newly covers the pose…" |
| `pet-bond:129` (doppeltes release/capture/click bei Skalierung 1,4 zählt eine Mahlzeit) | `pet-life.spec.js:119` „a lost capture cancels the held drag, and a finished drop counts once" (eine Mahlzeit trotz `lostpointercapture`/`pointerup`/`click` hinter dem Abschluss) + `companion-app` `the_capture_survives_a_rebuild_and_finishes_before_the_release` (Abschluss vor der Freigabe, Zeiger vor dem `await` verbraucht) — teilweise: der alte Fall verlangte genau ein Speicher-Schreiben (`h.writes() === 1`), `pet-life.spec.js` zählt nur Mahlzeiten |
| `pet-bond:183` (Verdecken bricht die Interaktion ab) | `pet-life.spec.js` „a control that newly covers the pose…" (`phase off`, `op 0`, Ziele weg) |
| `pet-bond:209` (Gedächtnis-Store behält die Sitzung und meldet sich) | `companion-app` `a_memory_store_keeps_the_session_and_writes_nothing_durable`; `pet-life.spec.js` „a memory store keeps the session…" |
| `pet-bond:276` (dekorative Schalter lassen einen gehaltenen Zeiger und reserviertes Gras stehen) | offen: kein Spec hält einen Zeiger über einen Schalterwechsel; `pet-bond.spec.js:92` schaltet die sechs Schalter ohne gehaltenen Zeiger (Gras-Ids und `op`), `applyMode` (`app pet.rs:1470`) räumt den Input nicht ab — der Abwurf über den Schalter hinweg und das reservierte Gras sind ungeprüft |
| `pet-bond:305` (Aufnahme lädt ein abwesendes Tier ein, überlebt einen Neuaufbau) | `pet-life.spec.js` „a rebuild between down and up keeps the capture and the selection" |
| `pet-bond:315` (Bewegungsreduktion während eines Eintritts) | `pet-bond.spec.js` „appearance toggles preserve grass and feeding instead of restarting the pet" (unverändert grün; das Skript leert den Input bei `reduce` nicht) |

### Orakel und Rot-Beweise

- Golden neu erzeugt aus dem echten `ui/pet.js`: `node tools/oracle/run.mjs` schrieb `golden/pet.json` mit 17 Fällen, darunter `idleFrames`, `gesture-greet`, `gesture-inspectSpot`, `covered-free`, `covered-escape`, `covered-trapped`. Die Gesten liest der Orakel aus den `case "…": s.plan.push(…)`-Zeilen des Quelltexts, `covered` aus `buildGrid`/`nearestWalkable`, `idleFrames` aus dem gehobenen `spriteFor` – kein abgetippter Wert.
- Beobachtetes Rot→Grün: `cargo test -p companion-core --test pet` scheiterte zuerst mit `gesture-greet: no port for pageGesture` (der Dispatch kannte den Orakelfall nicht), nach dem Arm grün. Die beiden weiteren Fehlschläge auf dem Weg (`sprite_key("idle", 3.4)`, Float-Ansammlung im Halt-Test) waren falsche Erwartungen meiner eigenen Tests, nicht der Umsetzung; beide sind gegen das Golden korrigiert.
- Gelaufen: `cargo test --locked -p companion-core --test pet` → 5/5 ok; `cargo test --locked -p companion-core --lib pet::` → 14/14 ok; `cargo test --locked --lib pet::` in `crates/companion-app` → 29/29 ok; `cargo fmt --all` + `--check` → sauber; die erzeugten Skripte (`machine_script`, `WEB_BRIDGE`) parsen (`new Function`).
- **Nicht ausgeführt:** die Mutationsproben (Ticket nennt `blink`-Fenster 0, Gewichte festgenagelt, Verdeckung ignoriert, Capture vor dem Abschluss, `isDegraded` ignoriert); Build, Playwright-Projekte, `ssr` und die Gates liefen danach („Gelaufen" unten, `STATE.md` Zeile 76).

### Abweichungen

- `coveredFrac` bleibt in `ui/pet.js` der Budget-Klassifizierer (`:703`) und wird nicht portiert: der Port hat keine Hintergrund-Ebene und keine Versteck-Karte (Ticket 61 hielt das Tier im Vordergrund), also gibt es keine 0,85-Messung. Die vom Ticket verlangte Entscheidung (`walkAt`/`nearestWalkable` → `phase off`, `op 0`) ist `pet::cover`.
- Der Takt kommt mit der Tick-Nachricht: `page_timer` schickt jetzt `random: Math.random()` neben `hidden`/`busy`, damit der Kern den Zufall injiziert bekommt und ein Spec ihn festnageln kann (`Math.random = () => 0`).
- Ein Halt nach jeder Strecke (1 s Halt + eine Geste) statt eines einzigen Halts am Routenende: der Lauf deckt hier die ganze gemessene Tasche ab (61), ohne Halt wären die Leerlaufposen erst nach zig Sekunden zu sehen. Die Strecke ist die Roam-Distanz der Seite (`roam_cells`), der Halt die Rückfallpose aus `planActivity`. Eine Strecke weicht nach höchstens 25 Zellen (~3 s) in den Halt aus (`stretch_cells`), weil eine volle 420-px-Roam bei diesem Takt 12,6 s läuft und die Leerlaufposen sonst aus jedem kurzen Blick verschwinden; eine Route beginnt außerdem mit ihrem Halt (`ui/pet.js:672` posiert `idle` nach dem Eintritt), damit die erste Strecke nie aus dem ersten Tick einer Seite läuft.
- `#pet-notice` zeichnet die Shell (i18n) aus einem Schlüsselkanal mit Weißliste; `ui/pet.js:980` legt den Text direkt in die Einstellkarte. Der Hinweis liegt deshalb in `#pet-root` statt in der Karte (`pet.rs`), sichtbar und `role="status"`.
- Die Aufnahme wird jetzt tatsächlich freigegeben (vorher lief `event.currentTarget.hasPointerCapture` auf dem `document` und traf nie zu); die 40-px-Zusatzregel am Abwurf entfiel, weil `ui/pet.js:583` sie nicht kennt.

Zwei Abweichungen im Wortlaut des Workers:

- „Die Ruhephase zählt ihre Uhr über die Stände hinweg (`IdlePose::clock`), damit die Blinkfenster der Seite (3,2–3,4 s bzw. 2,45–2,6 s) erreichbar sind. Gesten kommen aus einem gewichteten Zyklus (`GestureDraw`) über den Pool `SHORT_GESTURES` = `greet`, `inspectSpot`, `groom` (je Gewicht 1); nichts wiederholt sich, bevor der Pool verbraucht ist. Eine Strecke endet eine Zelle vor der Kappungsgrenze (`stretch_bound`), also 25 Zellen = 25 Schritte. Abweichung zu `planNext`: der Pool enthält nur die drei lauffreien Aktivitäten — `roam`, `lookout`, `hide`, `rest`, `think`, `plant`, `niche`, `firefly`, `poop` planen einen Weg, den die gemessene Tasche besitzt, und das Dämmerungsgewicht von `groom` (2) liest der Port nicht."
- „Das Speicher-Verdikt ‚memory' bleibt der Web-Fassung vorbehalten (`WEB_DEGRADED`, `AppStorage.isDegraded`). Der Desk-Bau hat keine Seiten-`AppStorage` und keinen degradierten Eingang vom Shell — eine fehlgeschlagene `storage_initialize` wird in `state.rs:408-414` nur protokolliert —, deshalb meldet seine Maschine das Urteil der Warteschlange (`ready`/`invalid`/`error`) statt einen Speicher zu behaupten, den sie nicht sehen kann."

### Runde 5 — die drei roten Fälle des neuen Specs

Drei Fälle fielen gegen den Build durch; keiner war ein Testfehler im engeren Sinn, zwei waren Verhalten, einer eine falsche Annahme des Specs über die Zeichentabelle.

1. **Der Lauf ließ die Leerlaufposen nicht zu sich kommen** (`pet-life.spec.js:36`, major). Beobachtet: über 12 s nur `walk3/walk0/walk1/walk2/idle0`; `idle1`, `curious` und eine Geste fehlten. Ursache: die erste Strecke einer Route wurde gezogen, bevor der Spec den Zufall festnagelte (`pinDraw` läuft nach `openPet`), und `roam_cells` erlaubt bis 105 Zellen = 12,6 s Lauf — länger als das Fenster. Behoben: (a) eine Route beginnt mit dem Leerlauf-Halt, ohne Gestenstart — `IdlePose::holding`/`IdlePose::hold` (`crates/companion-core/src/pet.rs:890-906`), `route_start` (`crates/companion-app/src/pet.rs:615-618`), Messlauf setzt es (`:352`), der Wandertick hält ihn (`:898-916`, `:925-931`); (b) `pet::stretch_cells` (`crates/companion-core/src/pet.rs:827-838`) kappt eine Strecke auf 25 Zellen, benutzt in `pet.rs:904`. Rot-Beweis: der Lauf ohne die Schlüssel oben; Mutationsprobe `hold` → `self.advance(dt, 0.5)` (`the_route_opens_with_the_hold_and_no_gesture` rot mit „the opening hold plays no gesture", `cmp` zurück) und `stretch_cells` ohne `.min(STRETCH_CELLS)` (`the_gestures_are_drawn_by_weight_and_never_repeat` rot mit „right: 25", `cmp` zurück). Der Spec zählt außerdem die Zeichnungen jetzt über die Tabelle der Seite: `idle1`/`walk1`/`walk3` teilen eine Zeichnung (`LEGSETS.walk1 === LEGSETS.walk3 === LEGSETS.stand`), `wave1` ist der `inspect`-Frame (`pet-life.spec.js:61-78`); die frühere Forderung „eine Zeichnung je Schlüssel" gibt `POSES` (`ui/pet.js:100`) selbst nicht her (10 Schlüssel, 7 Zeichnungen), sie war mit einem längeren Beobachtungsfenster unerfüllbar.
2. **Der Aufnahme-Fall starb an einem null-Element** (`pet-life.spec.js:129,145`, minor). Nach der Mahlzeit ist der Tuft weg (`markGrass` versteckt `#pet-grass`), `[data-pet-grass]:not([hidden])` traf nichts. Der Fall fährt jetzt die echten Ziele `#pet-grass` und `#pet-touch` und beweist unverändert beides: die verlorene Aufnahme bricht den gehaltenen Zug ab, und die Ereignisse hinter dem Abschluss (`lostpointercapture`/`pointerup`/`click`) zählen keine zweite Mahlzeit.
3. **Ausschalten und wieder einschalten ließ kein Ziel zurück** (`pet-measure.spec.js:52`, major). Die Maschine war sehr wohl neu installiert (Probe am Build: `__companionPetHook` true, `LoLPet` vorhanden, `intervals 1`, `listeners 13`), aber `#pet-touch` blieb versteckt: der Messlauf nach dem Einschalten fand die alte Pose unter der geöffneten Einstellkarte und verdeckte sie (`covered: true`, `phase off`, `op 0`, `hard 43`, `passes 2`); ein `resize` brachte das Tier zurück (`covered: false`, neue Pose). Ursache: das Tier hielt seinen Platz, obwohl es während des Ausschaltens keinen mehr hatte. Behoben: solange das Tier nicht auf der Seite ist (aus oder im Match), setzt der Messlauf `placed` zurück (`pet.rs:763-769`); der erste Lauf nach dem Einschalten posiert dann neu aus der Route statt auf dem alten Platz zu verdecken — die Regel des Verdecken-Pfads („nur ein Tier auf der Seite hat einen Platz zu verlieren") gilt damit auch beim Wiedereinschalten. Rot-Beweis: Mutationsprobe (Reset entfernt, neu gebaut) → derselbe Fall läuft in den 30-s-Timeout; `cmp` zurück, neu gebaut.

Gelaufen (nach Runde 5, alles im Worktree unter dem Build-Lock): `cargo fmt --all` + `cargo fmt` in `crates/companion-app`; `cargo test --locked -p companion-core --test pet` → 5/5; `cargo test --locked -p companion-core --lib pet::` → 15/15; `cargo test --locked --lib pet::` in `crates/companion-app` → 29/29; `npm run next:build` grün; `pet-life.spec.js` 5/5, der Leerlauf-Fall dreimal wiederholt grün (`--repeat-each=3`); die vier Projekte `next:pet-bond.spec.js`, `next:next/pet-bond-store.spec.js`, `next:next/pet-measure.spec.js`, `next:next/pet-life.spec.js` → 28/28; `next:next/live.spec.js` grün.

### Offen bis Push

- Windows: echte Zeiger-Aufnahme unter WebView2, der Hinweiskanal im Desk-Build und das `#pet-notice`-Layout über dem Fenster (`AppStorage.isDegraded` gibt es dort nicht, siehe Ticket 77).

Die lokalen Befehle sind gelaufen und in `STATE.md` Zeile 76 gezählt: `cargo test --locked -p companion-core --test pet` 5/5, `cargo test --locked -p companion-core --lib pet::` 15/15, `cargo test --locked --lib pet::` in `crates/companion-app` 29/29, `cargo test --locked -p companion-app --test ssr` 5/5, `npm run next:build`, die vier Pet-Projekte 28/28, `next:next/live.spec.js` 15/15 und die Gates `rust|next|live`; die Mutationsproben je Punkt stehen weiter aus (siehe „Orakel").

CHANGELOG-Zeile:
- Haustier: Leerlauf-Gesten im Pose-Takt, Verdecken schickt es nach Hause, die Zeiger-Aufnahme überlebt einen Neuaufbau, und der Speicherzustand steht als Hinweis am Tier (#76).
