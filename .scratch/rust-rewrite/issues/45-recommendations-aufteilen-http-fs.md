# 45 — `recommendations.rs` aufteilen, HTTP-Fabrik, reqwest 0.13, Datei-I/O aus async
Status: resolved
Blocked by: 44
Phase: P4
Type: task

## Ziel
Das größte Modul ist in Provider-Dateien geteilt, externe HTTP-Clients entstehen an einer Stelle, reqwest ist auf 0.13, und kein async-Pfad blockiert mehr auf Datei-I/O — bei gleichen Testergebnissen.

## Lies zuerst
- `crates/companion-backend/src/recommendations.rs` (Gliederung: Cache, je Provider, Normalisierung, Commands, Tests)
- `porting-map.md` Abschnitt 9 (HTTP-Clients, blockierendes I/O)
- reqwest-Changelog 0.12 → 0.13 (TLS-Default, Feature-Namen; Quelle im Answer)

## Ändere/Erzeuge
- `crates/companion-backend/src/recommendations/{mod,cache,opgg,blitz,deeplol,probuilds,trends,tier_list,normalize}.rs` (aus der einen Datei), `src/http.rs` (neu)
- `mayhem.rs`, `data_dragon.rs`, `augment_catalog.rs`, `jungle_tracker.rs` (Client-Bau), `Cargo.toml`-Dateien, `Cargo.lock`, `CHANGELOG.md`

## Schritte
1. Notiere vorher die Testzahl: `cargo test -p companion-backend 2>&1 | tail -3`.
2. **Aufteilen** in vier Commits-würdigen Schritten innerhalb des einen Commits: erst `cache`, dann je Provider, dann `normalize`; nach jedem Schritt Tests. Öffentliche Namen bleiben über `pub use` in `mod.rs` erreichbar. Reines Verschieben: keine Logikänderung.
3. **HTTP-Fabrik** `http::external(timeout)`: User-Agent und TLS-Einstellung einmal; die Clients mit eigener Redirect-Regel (`augment_catalog`, `augment_provider`, `jungle_tracker`) bekommen sie als Parameter. `local_http.rs` bleibt unverändert.
4. **reqwest 0.13**: Bump in allen Crates; behebe Kompilierfehler nach dem Changelog. Der lokale Client (`danger_accept_invalid_certs`, nur 127.0.0.1) und der LCU-WebSocket behalten ihr Verhalten; belege das mit den bestehenden Tests und notiere, welche TLS-Implementierung nun aktiv ist.
5. **Datei-I/O**: `mayhem.rs` (`store`) und der Cache-Persist in `recommendations/cache.rs` schreiben über `tokio::fs` oder `spawn_blocking`; die Semantik „fehlgeschlagener Schreibvorgang bleibt vorgemerkt" bleibt, mit Test. `game_config.rs` bleibt unberührt.

## Orakel
Gleiche Testzahl vor und nach; ein neuer Test für den vorgemerkten Schreibfehler. Mutationsprobe an diesem Test.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh supply`

## Fertig, wenn
- Keine Datei unter `recommendations/` hat mehr als 1.500 Zeilen (`wc -l`).
- `grep -rn "Client::builder" crates/companion-backend/src` zeigt nur `http.rs` und `local_http.rs`.
- Commit `refactor(backend): split recommendations, centralise http clients, bump reqwest`.

## Grenzen
Keine Verhaltensänderung an Providern: gleiche URLs, Timeouts, Cache-Formate.

## Answer

**Gebaut.** `recommendations.rs` (5.802 Zeilen) ist ein Verzeichnis; alle externen HTTP-Clients entstehen in `src/http.rs`; reqwest steht auf 0.13 (weiter mit native-tls); `mayhem.rs` und der Cache-Persist schreiben nicht mehr blockierend aus async-Code.

**Aufteilung (reines Verschieben).** Ein Skript hat die Item-Blöcke der Originaldatei nach Zielmodul verteilt (kein Neutippen). Neben den Dateien aus dem Ticket sind `transport.rs` (Client, Retry, Cooldown), `resolver.rs` (Kandidatenwahl, `fetch_recommendations`), `synergies.rs` und `test_support.rs` (`assert_rec`) entstanden, weil Transport, Resolver und Synergien in der Ticketliste keinen Platz hatten. Die Tests liegen bei dem Code, den sie prüfen. Öffentliche Namen bleiben über `pub use` / `pub(crate) use` in `recommendations/mod.rs` erreichbar (`RecCache`, `http`, `fetch_*`, `normalize_region`, `OPGG_REGIONS`, `now_secs`, `provider_request`, `skill_letter`, `strip_restricted_outcomes`, `synergies_cached`); kein Aufrufer außerhalb von `recommendations/` musste angefasst werden. Geändert hat sich nur: Sichtbarkeit (`pub(super)` dort, wo ein Geschwistermodul das Item braucht), `use`-Zeilen, `include_str!("../fixtures/…")` (Pfad relativ zur neuen Datei) und rustfmt-Umbrüche. Beleg: Multimengen-Vergleich aller nicht leeren Zeilen (ohne `use`, ohne `pub(super)`, Fixturepfad normalisiert) zwischen Original und neuen Dateien; Unterschiede sind ausschließlich rustfmt-Umbrüche (6 Signaturen, 5 `include_str!`-Aufrufe mit dem längeren Pfad), die neuen `mod`-/`pub use`-/`mod tests`-Zeilen und der Kommentar zu den Offline-Tests, der jetzt in `mod.rs` steht.

`wc -l crates/companion-backend/src/recommendations/*.rs`:
```
  716 blitz.rs      567 cache.rs      513 deeplol.rs     90 mod.rs
  577 normalize.rs  978 opgg.rs       162 probuilds.rs  914 resolver.rs
  174 synergies.rs   41 test_support.rs 454 tier_list.rs 256 transport.rs
  716 trends.rs    6158 insgesamt
```
Größte Datei 978 Zeilen (Grenze 1.500). `grep -rn "Client::builder" crates/companion-backend/src`:
```
crates/companion-backend/src/local_http.rs:21:        reqwest::Client::builder()
crates/companion-backend/src/http.rs:18:    Client::builder().timeout(timeout)
```

**Testzahl.** Vorher `cargo test -p companion-backend`: Lib 593 bestanden / 19 ignoriert, gesamt 639 bestanden (`tail -3` sind nur die Doc-Tests, `0 passed`). Nach jedem der drei Teilschritte (1: Cache + Transport + Testhilfe; 2: Provider, Trends, Tier-Liste, Synergien; 3: Normalisierung + Resolver) lief die Suite erneut: jeweils 593 / 19 und dieselbe Menge von 658 Testnamen (Blattname + Ergebnis, per `diff` verglichen). Am Ende: Lib 600 / 19, gesamt 646 bestanden. Die +7 sind die neuen Tests: 4 in `http.rs`, 3 in `recommendations/cache.rs`.

**HTTP-Fabrik** (`src/http.rs`): `external(timeout)` (Browser-UA, Standard-Redirects), `external_with_redirect(timeout, policy)` (Redirect-Regel als Parameter: `augment_catalog`, `augment_provider`), `anonymous(timeout)` und `anonymous_with(timeout, connect_timeout, policy)` für die Clients, die bisher keinen User-Agent sendeten. Der UA-String steht nur noch hier (md5 der Zeichenkette vor/nach identisch); `recommendations::UA` entfällt. TLS wählt kein Client selbst: es gilt das, womit reqwest gebaut ist (Cargo.toml). Tests (`http::tests`, 127.0.0.1-Server im Thread): UA vorhanden bei `external`, abwesend bei `anonymous`, Redirect-Regel greift (302 wird bei `Policy::none()` nicht gefolgt), Timeout bricht die ganze Anfrage ab.

| Client | Vorher (reqwest 0.12.28) | Nachher (reqwest 0.13.4) |
|---|---|---|
| `recommendations::http()` | UA, 12 s, Standard-Redirects, native-tls | `external(12 s)`: gleiche Werte |
| `mayhem.rs` | UA, 20 s | `external(20 s)` |
| `augment_catalog.rs` | UA, 10 s, `Policy::none()` | `external_with_redirect(10 s, none)` |
| `augment_provider.rs` | UA, 12 s, eigene Regel (≤ 3 Sprünge, https, `data.v2.iesdev.com:443`, ohne Userinfo) | `external_with_redirect(12 s, dieselbe Closure)` |
| `data_dragon.rs` | kein UA, 10 s | `anonymous(10 s)` |
| `fetch.rs` (`ReqwestFetch`: Static Data, Bildcache) | kein UA, 10 s | `anonymous(10 s)` |
| `jungle_tracker.rs` | kein UA, 8 s, connect 3 s, `Policy::none()` | `anonymous_with(8 s, 3 s, none)` |
| `local_http.rs` | `danger_accept_invalid_certs`, `no_gzip`, 2 s | unverändert |
| LCU-WebSocket (`lcu_client.rs:480`) | `native_tls::TlsConnector` mit `danger_accept_invalid_certs`, tokio-tungstenite 0.23.1 | unverändert; `native-tls 0.2.18`, `tokio-tungstenite 0.23.1`, `schannel`, `hyper-tls`, `tokio-native-tls` stehen im Lockfile vor und nach dem Bump identisch |

URLs, Timeouts und Cache-Formate sind nicht angefasst.

**reqwest 0.13.** Quellen: Release-Notes https://github.com/seanmonstar/reqwest/releases/tag/v0.13.0, CHANGELOG https://raw.githubusercontent.com/seanmonstar/reqwest/master/CHANGELOG.md, Ankündigung https://seanmonstar.com/blog/reqwest-v013-rustls-default, Feature-Liste https://docs.rs/crate/reqwest/0.13.0/features. Breaking changes dort: rustls (aws-lc) ist Default-TLS statt native-tls; `rustls-tls` heißt `rustls`; native-tls schließt ALPN ein (`native-tls-no-alpn` schaltet es ab); `query` und `form` sind Features (aus); veraltete Methoden entfernt, TLS-Methoden neu benannt (alte Namen weiter da, nur „soft“ deprecated). Der Code brauchte keine Änderung: wir nutzen weder `query` noch `form`, und `danger_accept_invalid_certs`, `no_gzip`, `redirect::Policy`, `chunk`, `connect_timeout` existieren unverändert. Bump in beiden Manifesten, die reqwest nennen: `crates/companion-backend/Cargo.toml` und `src-tauri/Cargo.toml` (dort wird es nicht direkt benutzt, nur mit denselben Features gehalten). `crates/companion-app` hat ein eigenes Lockfile und bekommt reqwest nur transitiv über dioxus, bleibt unberührt.

*Aktive TLS-Implementierung:* unverändert **native-tls** (Windows: schannel). Der Default hätte auf rustls mit aws-lc gewechselt (neue C-Abhängigkeit, anderer Zertifikatsspeicher), der Changelog erzwingt das nicht; deshalb `default-features = false` mit dem alten Default-Satz ausgeschrieben: `["charset", "http2", "system-proxy", "native-tls-no-alpn", "json", "gzip"]`. `native-tls-no-alpn`, weil 0.12 ohne das Feature `native-tls-alpn` kein ALPN verhandelte (HTTP/1.1); `native-tls` allein würde in 0.13 ALPN/HTTP2 einschalten. `cargo tree -p companion-backend --target x86_64-pc-windows-gnu` zeigt `native-tls 0.2.18`, `schannel 0.1.29`, `hyper-tls 0.6.0`, `tokio-native-tls 0.3.1`, kein rustls/aws-lc an der reqwest-Kante; das ausgelieferte Windows-Binary behält also schannel. Folge im Lockfile: tauri hatte reqwest 0.13.4 bereits im Lock, die zweite Kopie 0.12.28 samt `serde_urlencoded`, `ryu`, `tower`-Kette entfällt (Cargo.lock +6/−56, kein neuer Crate).

*Lokaler Client und LCU-WebSocket:* `local_http.rs`, `lcu_client.rs`, `live_client.rs` sind byte-gleich. Die bestehenden Tests prüfen das TLS-Verhalten nicht (es braucht einen echten Riot-Client). Deshalb zusätzlich eine einmalige Probe (nicht im Repo): `openssl s_server` mit selbstsigniertem Zertifikat auf 127.0.0.1:18443, ein vorübergehender Test rief beide Clients auf: `local_client()` → `Ok(200)`, `external()` → Fehler `certificate veri…` (OpenSSL über native-tls). Der Probetest ist wieder entfernt (`diff` gegen die Sicherung leer). Linux/OpenSSL, nicht schannel: das Windows-Verhalten bleibt für Michels Review offen.

**Datei-I/O.**
- `mayhem.rs`: `store` ist `persist(&self, data)`, async über `tokio::fs::write`; der Pfad wird vor dem `.await` geklont (kein Lock über dem Await). `apply_refresh` ist dadurch `async`; die neuen Pools und der Report werden vor dem Schreiben zusammen sichtbar. Der Test `all_failed_refresh_updates_report_without_writing` ist `#[tokio::test]` (gleicher Name).
- `recommendations/cache.rs`: `persist` stellt den Schreibjob in den Blocking-Pool (`Handle::spawn_blocking`), ohne Laufzeit (Sync-Tests) läuft er inline. Höchstens ein Job gleichzeitig (`writing`); ein Put währenddessen markiert `dirty` und wird vom nächsten Zugriff geflusht; der Job löscht `dirty` unter dem Map-Lock beim Snapshot und setzt es bei Fehlschlag wieder. „Fehlgeschlagener Schreibvorgang bleibt vorgemerkt“ und „verbraucht das Intervall nicht“ gelten unverändert.
- Rot vor der Umsetzung (`cargo test -p companion-backend --lib recommendations::cache`, Exit 101): `persist_queues_the_write_instead_of_blocking_the_caller` → `persist waited for the snapshot`, `a_put_during_a_queued_write_rides_on_that_write` → `the write was not queued`; 7 bestanden, 2 rot. Grün danach: 9 von 9; 40 Wiederholungen ohne Ausfall.
- Neuer Test für den vorgemerkten Fehler: `failed_background_write_stays_pending_until_a_later_access_retries` (Verzeichnis fehlt → Job scheitert → `dirty` gesetzt, `last_persist` leer; Verzeichnis anlegen → ein späterer `cache_get` schreibt). Er ist gegen den alten Code nicht rot (das Verhalten blieb gleich); sein Wert ist die Mutationsprobe.
- Mutationsproben (beide zurückgesetzt, `diff` gegen die Sicherung leer): (1) `dirty.store(true)` im Fehlerzweig auf `false` → `failed_background_write_stays_pending_until_a_later_access_retries` rot (`timed out waiting for the failed write to be recorded`) und `failed_persist_stays_dirty_until_a_later_access_writes_it` rot; (2) `spawn_blocking` durch Inline-Aufruf ersetzt → beide Warteschlangen-Tests rot.
- `game_config.rs` unberührt. `init_persistence`/`MayhemTiers::init` lesen weiter synchron; sie laufen in `startup::init_caches` (Start, kein async-Pfad).

**Gates (Worktree-Wurzel).** `scripts/gates.sh rust` Exit 0 (Backend-Lib 600 / 19 ignoriert), `win` Exit 0, `supply` Exit 0 (`cargo deny check`: `advisories ok, bans ok, licenses ok, sources ok`; `cargo audit` nur die 11 bekannten Einträge; `deny.toml` unverändert, nichts ignoriert), `js` Exit 0 (720 Tests, Oracle-Exporte grün).

**Abweichungen und Begründung:**
1. Zusätzliche Dateien `transport.rs`, `resolver.rs`, `synergies.rs`, `test_support.rs` (siehe oben).
2. `fetch.rs` geändert (nicht in der Ticketliste): auch dort stand ein `Client::builder()`, und „Fertig, wenn“ erlaubt nur `http.rs` und `local_http.rs`.
3. `ui/tests/feature-regressions.test.mjs`: der Test las `recommendations.rs`, um `matchup_envelope` zu pinnen; Pfad auf `recommendations/opgg.rs` gesetzt, sonst ist `gates.sh js` rot. Kommentare in `ui/main.js`, `tools/preview/mock-bootstrap.js` und `CLAUDE.md`/`contract.md` nennen noch `recommendations.rs`; nicht angefasst.
4. Statt einer einzigen Funktion `external(timeout)` gibt es vier Einstiege, weil drei Clients (`data_dragon`, `fetch`, `jungle_tracker`) bisher keinen User-Agent sendeten und „gleicher UA wie vorher“ gefordert war.
5. 7 neue Tests statt einem (4 Fabrik, 3 Cache), daher 646 statt 639 gesamt.
6. ~~Ein Schreibjob, der beim Beenden der App noch in der Warteschlange steht, geht verloren.~~ Vom Review nicht akzeptiert und behoben, siehe „Nachbesserung (Review)“.

### Nachbesserung (Review)

**Befund (sol).** `recommendations/cache.rs` ließ den Schreibjob über `spawn_blocking` laufen und verwarf das Handle. `src-tauri/src/main.rs` beendet die App bei Tray-„Beenden“ und beim Schließen des Hauptfensters mit `app.exit(0)` (tauri 2.11.2, `app.rs`: direkter Prozessabbruch, keine Wartestelle für den Blocking-Pool). Ein abgeschlossener Empfehlungsabruf und danach „Beenden“ konnte den Snapshot verlieren, den der alte Code synchron schrieb. Abweichung 6 war damit nicht haltbar.

**Behebung.**
- `RecCache::flush()` (`recommendations/cache.rs`, `async`): wartet auf den laufenden Schreibjob (das `JoinHandle` liegt jetzt in `in_flight`; zusätzlich fragt es das `writing`-Flag ab, falls ein zweiter `flush` das Handle schon genommen hat) und schreibt danach alles Neuere, was noch aussteht (vom Intervall-Tor zurückgehalten oder fehlgeschlagen, `dirty`), über denselben Einzelschreiber-Pfad. Dabei umgeht `flush` das 30-s-Tor (`persist_with(true)`), weil nach dem Beenden kein späterer Zugriff mehr schreibt. Bei dauerhaft scheiternden Schreibvorgängen höchstens 3 Versuche. Das Warten ist `async` (`.await` auf das Handle, `sleep`), blockiert also keinen Worker mit Datei-I/O.
- `MayhemTiers::flush()` (`mayhem.rs`): dieselbe Gefahr, ja. `apply_refresh` setzte die Pools im Speicher und schrieb danach per `tokio::fs`; ein Beenden dazwischen verlor die Datei, und ein abgebrochener Future ließ den Schreibvorgang ohne Beobachter. Jetzt: `unsaved` (Pools im Speicher, noch nicht in der Datei) und ein `Arc<tokio::sync::Mutex<()>>` als Schreibsperre. Der Schreibvorgang ist ein abgekoppelter `spawn_blocking`-Task, der die Sperre besitzt: er endet auch dann, wenn der aufrufende Future verworfen wird, und `flush` wartet über dieselbe Sperre auf ihn. Schlägt ein Schreibvorgang fehl, bleibt `unsaved` gesetzt (vorher wurde der Fehler verworfen); `flush` versucht es beim Beenden erneut.
- `startup::flush_caches(&Backend)` ruft beide `flush` parallel auf und ist durch `startup::FLUSH_BOUND` begrenzt: **3 Sekunden**, danach Warnung im Log und Rückgabe `false`; „Beenden“ hängt also nie länger als 3 s an einer blockierten Platte. `InProcBackend::shutdown()` (`inproc.rs`) ruft es für die Dioxus-Desktop-Hülle (Ticket 62) auf.
- `src-tauri/src/main.rs`: `quit_after_flush(app)` ersetzt `app.exit(0)` an **beiden** Beenden-Wegen (Tray-Eintrag „quit“ und `WindowEvent::CloseRequested` des Hauptfensters). Es startet einen Task (`tauri::async_runtime::spawn`), der `flush_caches` abwartet und dann `app.exit(0)` ruft. Beim Fensterschließen hält `api.prevent_close()` das Fenster bis zum Flush; ohne das würde Tauri nach dem Schließen des letzten sichtbaren Fensters selbst beenden. Command- und Wrapper-Signaturen unverändert. Weitere Beenden-Wege in `src-tauri` und `companion-backend` gibt es nicht (`grep` nach `app.exit`, `process::exit`, `ExitRequested`; `process::exit` kommt nur im Overlay-Prozess und in der Dioxus-Smoke-Hülle vor, die keinen Cache besitzen).

**Tests, rot vor der Umsetzung** (`flush` bzw. `flush_caches` als leerer Rumpf, Exit 101 jeweils):
- `recommendations::cache::tests::flush_waits_for_a_queued_write_so_a_reload_sees_it`: Eintrag im Speicher, Schreibjob eingereiht (die Schreibung wartet hinter einem Thread, der die Map 150 ms hält), Aufrufer ist zurück, `flush`, danach Datei da und ein neuer `RecCache` lädt den Eintrag. Rot: `flush returned before the queued write`.
- `…::flush_also_writes_state_the_interval_gate_held_back`: zweiter Put innerhalb des Intervalls ist nur `dirty`; `flush` schreibt ihn.
- `mayhem::tests::flush_writes_pools_whose_refresh_never_reached_the_disk`: Refresh speichert die Pools, wartet aber hinter einem belegten Schreiber und wird verworfen (Timeout, entspricht „Beenden mitten im Refresh“); `flush` schreibt die Datei. Rot: `No such file or directory` beim Lesen der Datei.
- `startup::tests::shutdown_gets_a_queued_cache_write_onto_the_disk`: dieselbe Lage über `InProcBackend::shutdown()` (headless Backend, `init_caches`, Test-Hook `queue_write_behind_a_busy_map` nur unter `cfg(test)`). Rot: `shutdown returned before the queued write`.

**Mutationsproben** (alle wiederhergestellt, `diff` gegen die Sicherung leer):
1. `RecCache::flush` tut nichts → die zwei Cache-Tests rot (siehe oben).
2. `flush` ruft `persist_with(false)` statt `(true)` (Intervall-Tor bleibt) → `flush_also_writes_state_the_interval_gate_held_back` rot, 10 bestanden / 1 rot.
3. `MayhemTiers::flush` tut nichts → der Mayhem-Test rot.
4. `flush_caches` ruft keines der beiden `flush` → der `shutdown`-Test rot.

Die Wiederholung der Cache-, Mayhem- und Startup-Tests lief 40-mal ohne Ausfall.

**Gates (Worktree-Wurzel).** `scripts/gates.sh rust` Exit 0 (Backend-Lib 604 bestanden / 19 ignoriert, vorher 600: +2 Cache, +1 Mayhem, +1 Startup), `win` Exit 0 (Clippy `-D warnings` für `x86_64-pc-windows-gnu` inkl. `src-tauri`), `supply` Exit 0, `js` Exit 0.

**Nicht belegt.** Das echte Beenden unter Windows (Tray-Eintrag, Fenster-X) lief nicht; die Kette `quit_after_flush` → `flush_caches` ist nur über Typprüfung und die Hook-Tests abgedeckt. Die Begrenzung von 3 s ist ein Wert, kein gemessener. `lcu_client.rs`, `live_client.rs`, `hold_keys.rs`, `game_config.rs`, `local_http.rs`, `companion-win` und `native-overlay` sind unverändert. **Review durch Michel nötig** (Startpfad/Beenden-Pfad in `main.rs`, Backend-Shutdown).

#### Runde 2

**Befund 1 (Blocker): das Fenster blieb bis zu 3 s sichtbar.** Der Fenster-X-Weg hielt das Schließen mit `api.prevent_close()` zurück und beendete erst nach dem Flush; vorher verschwand die App sofort. Der Tray-Eintrag „Beenden“ ließ Fenster und Tray-Symbol ebenso so lange stehen.

**Behebung.** Der Ablauf einer Beenden-Anfrage steht jetzt an einer Stelle, `startup::quit_sequence(hide_windows, flush, exit)` (in `companion-backend`, damit er unter Linux testbar ist): **erst alles Sichtbare verbergen, dann flushen, dann beenden.** Das Beenden passiert auch, wenn der Flush die Frist riss (Rückgabe `false`). `src-tauri/src/main.rs::quit_after_flush` übergibt:
- `hide_everything`: alle Tauri-Fenster (`app.webview_windows()`: Hauptfenster, Overlay, Ladebildschirm), die Overlay-Fenster des Overlay-Prozesses über `startup::hide_overlays_for_exit(&Handle)` (`overlay_windows().hide()` und `loadscreen_window().hide()`, das wählt je nach Renderer das Shell- oder das native Fenster) und das Tray-Symbol (`tray.set_visible(false)`);
- den Flush `flush_caches` (höchstens `FLUSH_BOUND` = 3 s) und `app.exit(0)`.
Das alte `app.exit(0)` riss alle Fenster im selben Moment ab (Tauri-Fenster, Tray; der Overlay-Prozess verliert die Pipe), deshalb gehören Overlay, Ladebildschirm und Tray zum Verbergen. Der Prozess lebt danach höchstens 3 s unsichtbar weiter. Das `prevent_close()` bleibt, nur damit der Prozess nicht schon beim Schließen des letzten Fensters selbst beendet.

**Befund 2 (Major): fehlende Grenzfälle.** Neue deterministische Tests (alle prüfen Dateiinhalt bzw. die Reihenfolge, keine Zeitraten):
- `startup::tests::quit_hides_the_windows_before_the_flush_and_exits_after_it`: der Flush wird über einen `oneshot` angehalten; solange er läuft, steht das Protokoll bei `["hide", "flush-started"]` (Fenster weg, kein `exit`), nach dem Freigeben `["hide", "flush-started", "flush-done", "exit"]`.
- `startup::tests::quit_exits_even_when_the_flush_gave_up`: Flush liefert `false`, `exit` läuft trotzdem, Rückgabe `false`.
- `startup::tests::a_stuck_writer_makes_the_flush_give_up_within_its_bound`: der eingereihte Cache-Schreibjob kann 1,5 s lang keinen Snapshot ziehen; `flush_caches_within(…, 200 ms)` liefert `false` nach mindestens 200 ms und deutlich unter 1,2 s, die Datei existiert nicht; danach (Schreiber frei) schreibt ein zweiter Flush die Datei, Inhalt geprüft. Dafür nimmt `flush_caches` die Frist als Parameter einer privaten Variante (`flush_caches_within`); der Test-Hook `queue_write_behind_a_busy_map` bekam die Haltedauer als Argument.
- `mayhem::tests::a_detached_write_and_a_newer_refresh_leave_the_newer_pools_in_the_file`: ein Schreibvorgang läuft schon abgekoppelt auf dem Blocking-Pool (angehalten über die Schreib-Naht `write_file`), sein Aufrufer wird verworfen (`abort`), ein neuerer Refresh speichert neuere Pools und reiht sich hinter ihn; nach `flush` enthält die Datei die neueren Pools (`aram[0].id == 4`, `aramUpdated == 90001`), `unsaved` ist `false`.
- `recommendations::cache::tests::flush_writes_the_put_that_arrived_during_a_running_write`: dasselbe für den Cache (Schreib-Naht `write_snapshot`): `first` wird geschrieben und hängt, `second` kommt danach als `dirty` dazu, `flush` wartet auf den laufenden Job und schreibt danach beide Einträge.
- Der Test `flush_writes_pools_whose_refresh_never_reached_the_disk` aus Runde 1 deckt weiter den Abbruch **vor** dem Absetzen des Schreibjobs ab; die neuen Tests decken den Abbruch **nach** dem Absetzen ab.

Die Naht ist je ein Funktionszeiger im Zustand (`RecCache::write_snapshot`, `MayhemTiers::write_file`, im Betrieb `write_atomic` bzw. `std::fs::write`); `RecCache` bekam dafür eine handgeschriebene `Default`-Implementierung statt `#[derive(Default)]`. Das Dateiformat und die Schreibreihenfolge ändern sich nicht.

**Mutationsproben** (alle wiederhergestellt, `diff` leer; nach der letzten Probe die Unit-Tests neu gebaut):
1. `quit_sequence` flusht vor dem Verbergen → `quit_hides_the_windows_before_the_flush_and_exits_after_it` rot.
2. `quit_sequence` beendet nur bei erfolgreichem Flush → `quit_exits_even_when_the_flush_gave_up` rot.
3. `flush_caches_within` ignoriert die Frist → `a_stuck_writer_makes_the_flush_give_up_within_its_bound` rot (wartet 1,5 s, `ignored the bound`).
4. `RecCache::flush` kehrt nach dem Warten zurück, ohne `dirty` zu prüfen → `flush_writes_the_put_that_arrived_during_a_running_write` und `flush_also_writes_state_the_interval_gate_held_back` rot.
5. `MayhemTiers::persist` löscht `unsaved` erst nach dem Schreiben (statt davor) → nur `a_detached_write_and_a_newer_refresh_leave_the_newer_pools_in_the_file` rot (`left: 3, right: 4`, die Datei hat die alten Pools).

Je 30 Wiederholungen der Cache-, Mayhem- und Startup-Tests (90 Läufe) ohne Ausfall.

**Gates (Worktree-Wurzel).** Der erste Lauf war rot (Clippy `field_reassign_with_default` in zwei neuen Tests, Struct-Update-Initialisierer statt Zuweisung); danach: `scripts/gates.sh rust`, `win`, `supply`, `js` alle Exit 0. Backend-Lib 609 bestanden / 19 ignoriert (Runde 1: 604; +1 Cache, +1 Mayhem, +3 Startup).

**Nicht belegt.** Das echte Verbergen unter Windows (Tauri-Fenster, Tray, Overlay-Prozess) und das Beenden lief nicht; `hide_everything` ist nur typgeprüft (Windows-Clippy). Die Reihenfolge verbergen → flushen → beenden ist durch den Test an `quit_sequence` festgenagelt, nicht an den Tauri-Aufrufen. Ob `tray.set_visible(false)` das Symbol unter Windows sofort entfernt, ist ungeprüft. **Review durch Michel nötig** (Beenden-Pfad in `main.rs`; `lcu_client.rs`, `live_client.rs`, `hold_keys.rs`, `game_config.rs`, `companion-win` und `native-overlay/` sind unverändert).
