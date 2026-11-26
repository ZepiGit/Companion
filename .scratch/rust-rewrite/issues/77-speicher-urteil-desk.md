# 77 — Speicherurteil im Desk-Bau
Status: ready
Blocked by: 63
Phase: P6
Type: task

## Ziel
Das Haustier meldet auch im Desk-Bau, wenn sein Speicher nicht dauerhaft ist: `state().storage` sagt `"memory"`, und `#pet-notice` steht mit dem Hinweis am Tier. Heute kennt nur die Web-Fassung ein solches Urteil.

## Herkunft
Ticket 76 hat den Speicherzustand bewusst geschmälert statt behauptet: die Seiten-`AppStorage` gibt es nur im Web-Build, und der Desk-Bau hat von der Shell keinen Eingang für ein degradiertes Speichern — eine fehlgeschlagene `storage_initialize` wird in `crates/companion-app/src/state.rs:408-414` nur protokolliert. Seine Maschine meldet deshalb das Urteil der Warteschlange (`ready`/`invalid`/`error`), nicht aber „nur im Speicher". Diese Restlücke steht hier, damit sie nicht als erledigt gilt.

## Lies zuerst
- `crates/companion-app/src/state.rs` (Speicher-Initialisierung, `store_set`, `flush_errors_since`)
- `crates/companion-app/src/pet.rs` (`WEB_DEGRADED`, `NATIVE_DEGRADED`, `machine_script`, `#pet-notice`)
- `ui/storage.js:30` (`isDegraded`, das Vorbild der Web-Fassung)

## Ändere/Erzeuge
- `crates/companion-app/src/state.rs`: ein Speicher-Verdikt am `AppState` (`initialised`, `failed`, `memory-only`), gesetzt beim Start und beim ersten fehlgeschlagenen Schreiben.
- `crates/companion-app/src/pet.rs`: `NATIVE_DEGRADED` liest das Verdikt statt `false`; `state().storage` gibt `"memory"` zurück, `#pet-notice` zeigt den Schlüssel aus der i18n-Tabelle.
- Tests: ein Zustandstest am `AppState` und ein Pet-Test, der ohne Seiten-`AppStorage` das Urteil und den Hinweis prüft.

## Orakel
Neuer Rust-Test am `AppState` (Verdikt je Startausgang) und ein Pet-Test für `state().storage` plus `#pet-notice`; keine Golden-Änderung.

## Schritte
1. Verdikt am `AppState` einführen, ohne das Verhalten von `flush_errors_since` zu ändern.
2. Verdikt in die Desk-Maschine reichen und `state().storage` daraus ableiten.
3. `#pet-notice` mit dem vorhandenen Hinweis-Mechanismus verbinden.
4. Tests und Abweichungen in den `## Answer` schreiben.

## Gates
`scripts/gates.sh rust`, `win`, `js`, `next`

## Fertig, wenn
- Ein Desk-Bau ohne dauerhaften Speicher meldet `state().storage === "memory"` und zeigt den Hinweis.
- Ein gesunder Speicher meldet weiter `"ready"`, und die Web-Fassung bleibt bei `AppStorage.isDegraded`.
- `cargo test -p companion-app --lib pet::` und `--lib state::` sind grün.

## Grenzen
Der Web-Pfad bleibt bei `AppStorage.isDegraded`; die Bindung, das Füttern und die Anzeige ändern sich nicht.
