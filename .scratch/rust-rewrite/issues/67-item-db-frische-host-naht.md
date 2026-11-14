# 67 — Item-DB: Frische, Fallback und Evidenz über die Host-Naht
Status: ready
Blocked by: 28, 47
Phase: P3
Type: task

## Ziel
Die Antwort auf `get_item_db` trägt neben den Items den Ladezustand, den `LolData` in der alten UI kennt: geladener Patch, Fallback auf einen Vorgänger-Patch, Evidenz vollständig oder teilweise. Das Backend behandelt unbrauchbare optionale Evidenz nicht als dauerhaften Cache-Treffer. Overlay (Next-Buy-Katalog) und App-Datenlayer leiten daraus `itemStatus` (`ready|partial|stale|unavailable`) und den nächsten Prüfzeitpunkt genau wie `ui/shared.js` ab und erholen sich ohne Neustart.

## Herkunft
Review von Ticket 28, Runde 5 (vom Orchestrator an dieses Ticket übergeben, weil beide Punkte an der Host-Naht aus Ticket 25 liegen und auch den App-Datenlayer aus Ticket 47 betreffen):
1. Ein vollständig belegter Patch-Fallback wird im Overlay als `Ready` installiert und beendet alle Live-Retries (`crates/companion-overlay/src/catalog.rs:128`, `crates/companion-core/src/overlay/next_buy.rs:329–332`). Das Backend liefert tatsächlich Vorgänger-Patches (`crates/companion-backend/src/static_data.rs:75–83`), `src-tauri/src/static_data_cmd.rs:77` serialisiert nur `db.items()`. Die alte UI setzt bei `fallback` `state: "stale"` mit Fehlerbackoff (`ui/shared.js:378–382`) und prüft danach erneut (`ui/overlay.js:753–761`).
2. `read_cached`/`write_cached` in `crates/companion-backend/src/static_data.rs:631–637` speichern jede erfolgreiche JSON-Antwort dauerhaft, auch `[]`, `{}` oder einen Katalog ohne `ItemData`. Ein Retry liest dann immer dieselben unbrauchbaren Dokumente. Die alte UI lädt unbrauchbare Evidenz nach 60 s erneut aus dem Netz (`ui/shared.js:265–277`).
3. Review von Ticket 30, Runde 3: Scheitert der Item-Abruf, kennt der Overlay-Katalog den neuesten Manifest-Patch nicht; Item-Icons (`items?.[id]?.assetVersion || itemVersion || version`, `ui/shared.js:429–434`) bleiben dann leer, während das JS `version` schon vor dem Tabellenabruf aus `versions.json` setzt (`ui/shared.js:222–226`). Das Backend kennt das Manifest vor dem Tabellenabruf (`crates/companion-backend/src/static_data.rs:73–75`). Die Host-Naht muss den neuesten Patch unabhängig vom Erfolg des Tabellenabrufs liefern (`meta_version` darf nicht ungeprüft dafür stehen, weil die Meta-Antwort einen Vorgänger-Patch enthalten kann); der Overlay-Katalog trägt ihn bereits in `AssetVersions` (Ticket 30), es fehlt nur die Quelle.
4. Review von Ticket 51, Runde 4 (OPEN des Umsetzers): Der App-Datenlayer (`crates/companion-app/src/data/static_data.rs`, Ticket 47) verwirft den Champion-/Meta-Katalog, während ein Meta-Nachladen läuft und nachdem es scheitert; `LolData` behält den alten Katalog, bis ein neuer installiert ist (`ui/shared.js:480–500`, `:590–625`). Folge heute: nach einem fremden Meta-Fehler fehlen in der Champs-Tierliste die Namen, die Lade- bzw. Fehlerkarte erscheint. Den alten Katalog bis zur erfolgreichen Installation eines neuen behalten (gilt ebenso für die Item-Tabelle), mit Test „Nachladen scheitert → alte Tabelle bleibt sichtbar".
5. Review des Integrationsfixes 48×57: Das Profil-Icon in der Tab-Leiste (`ProfileChipAvatar` in `crates/companion-app/src/router.rs`) setzt seine Quelle erst, wenn der Meta-Katalog `Ready` ist, wie `updateProfileChip` (`ui/main.js`). Weil die Shell den Katalog beim Nachladen (Sprachwechsel) und nach einem Fehler verwirft, verschwindet das Icon dabei; im JS bleibt `LolData.version` gesetzt und das Icon stehen. Mit dem Katalog-Erhalt aus Punkt 4 bleibt auch der letzte bekannte Patch erhalten; Test „Ready → Loading → Error: Rail-Icon behält seine Quelle".
6. Review von Ticket 51, Runde 7 (vom Orchestrator übergeben, weil es die Host-Naht von `get_static_meta` ändert): Die Meta-Kette der App (`companion_core::meta_chain`, `crates/companion-app/src/data/static_data.rs`) schlüsselt Sperre, Beitritt und Abschluss nur nach der Locale; das JS nach `${version}:${loc}` und prüft beim Abschluss zusätzlich `this.version === version` (`ui/shared.js:484–486`, `:587`, `:608`, `:614`). Das Backend löst den Manifest-Patch je Aufruf neu auf und erneuert ihn nach 6 h (`crates/companion-backend/src/static_data.rs:21–24`, `:100–103`, `:192–213`), überlappende Ladungen derselben Locale können also verschiedene Patches meinen. Gegenbeispiel: A lädt auf V1 kurz vor Ablauf, ein Tier-Versuch hängt daran; B nach Ablauf (Host auf V2); zurück auf A, dessen V2-Meta gelingt; dann scheitert die alte A/V1-Ladung → Rust gibt den Fehler an den alten Versuch weiter, das JS löst ihn wegen des Versions-Guards erfolgreich auf und cached die Antwort. Lösung: die Host-Naht liefert den angefragten Manifest-Patch auch bei einem Fehler (gleicher Weg wie Punkt 3), die Kette schlüsselt nach Version und Locale; Orakel-Fall mit wechselndem `loadVersion` (heute fest `16.18.1` in `tools/oracle/cases/champs_model.mjs:142–143`).

## Lies zuerst
- `ui/shared.js:150–400` (`LolData.load`, `itemStatus`, Fallback, `REVALIDATE_BACKOFF_MS`, `VERSION_TTL`), `ui/overlay.js:740–770`
- `crates/companion-backend/src/static_data.rs`, `src-tauri/src/static_data_cmd.rs`, Answer von Ticket 25
- `crates/companion-overlay/src/catalog.rs`, `crates/companion-core/src/overlay/next_buy.rs` (`CatalogStatus`), Answer von Ticket 28 (Runden 4 und 5)
- `crates/companion-app/src/data/static_data.rs`, Answer von Ticket 47

## Ändere/Erzeuge
- `crates/companion-ipc` (Antworttyp für `get_item_db` mit Status-Feldern), `.scratch/rust-rewrite/contract.md`
- `crates/companion-backend/src/static_data.rs` (Status liefern; unbrauchbare Evidenz revalidieren wie das JS)
- `src-tauri/src/static_data_cmd.rs` (Felder nur additiv, die alte JS-UI darf nicht brechen)
- `crates/companion-overlay/src/catalog.rs`, `crates/companion-core/src/overlay/next_buy.rs`
- `crates/companion-app/src/data/static_data.rs`
- `CHANGELOG.md`

## Orakel
Golden aus dem laufenden JS (`LolData.load` gegen gestubbtes Netz, Vorlage `tools/oracle/cases/overlay_next_buy.mjs`, Fälle `item-status-*`) um Fallback- und Cache-Fälle erweitern. Backend-Tests mit Fake-Fetcher: leere Evidenz wird nach 60 s erneut aus dem Netz geholt; Fallback ergibt `stale`; Erholung vom Vorgänger- zum aktuellen Patch. Overlay- und App-Tests: nach der Erholung zeigen Next-Buy-Panel und App aktuelle Daten ohne Neustart. Mutationsprobe je Regel.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh next`

## Fertig, wenn
- Beide Befunde mit Tests belegt.
- Commit `fix(static-data): carry item freshness across the host seam`.

## Grenzen
Keine neue Quelle; nur Data Dragon und CommunityDragon wie heute. Die JS-UI bleibt bis zum Cutover funktionsfähig.

## Answer
