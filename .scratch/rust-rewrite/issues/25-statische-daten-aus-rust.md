# 25 — Statische Daten aus Rust: Item-DB, Meta, Bilder
Status: resolved
Blocked by: 12, 20
Phase: P2
Type: task

## Ziel
Das Backend lädt Data Dragon und CommunityDragon selbst, hält sie auf Platte vor und liefert Item-DB, Champion-/Runen-/Spell-Meta und Bilder über drei neue Commands.

## Lies zuerst
- `ui/shared.js:170-520` (`fetchJson`, Versionswahl, Laden von Items und Meta, Fallback-Kette über Versionen und Sprachen)
- `src-tauri/src/data_dragon.rs` (bestehender Loader), `porting-map.md` Abschnitt 3
- `src-tauri/tauri.conf.json` (CSP `img-src`: die erlaubten Bild-Hosts)

## Ändere/Erzeuge
- `Cargo.toml` (Mitglied), `crates/companion-backend/Cargo.toml`, `src/{lib,static_data,image_cache}.rs`, `tests/static_data.rs`
- `src-tauri/Cargo.toml` (Pfad-Dependency), `src-tauri/src/main.rs` (drei Commands registrieren), `src-tauri/src/overlay_host.rs` (die drei Commands freigeben)
- `crates/companion-ipc/src/commands.rs` (`CommandName` +3, Test auf 62 anpassen), `tools/preview/mock-bootstrap.js` (drei Handler), `.scratch/rust-rewrite/contract.md`, `README.md` (Command-Tabelle), `scripts/gates.sh` (`NEUTRAL_CRATES+=companion-backend`), `CHANGELOG.md`

## Dependencies
`companion-backend`: `companion-core`, `companion-ipc`, `serde`, `serde_json`, `reqwest` (Version und Features wie `src-tauri`), `tokio` (`fs`, `time`, `sync`), `sha2`, `base64`, `tracing`, `thiserror`, `anyhow` — alle schon im Lockfile.

## Schritte
1. `trait Fetch { async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> }` mit einer reqwest-Implementierung (10 s Timeout, 3 Versuche, `Retry-After` beachtet — wie `fetchJson`). Tests nutzen eine Fake-Implementierung mit Fixtures.
2. `static_data`: Versionswahl und Fallback-Kette wie im JS; `item_db(locale) -> ItemDb` (über `companion_core::items`), `static_meta(locale) -> StaticMeta { version, champions, runes, spells }`. Plattencache im Datenordner unter `cache/static/<version>/<locale>/`; versionierte Dateien werden nie neu geladen.
3. `image_cache`: `get(url) -> Vec<u8>`; erlaubt sind genau die Hosts aus der CSP (`ddragon.leagueoflegends.com`, `raw.communitydragon.org`, `blitz-cdn.blitz.gg`, `blitz-cdn-plain.blitz.gg`) plus `cdn.communitydragon.org`, nur `https`; Cache-Datei `cache/img/<sha256(url)>`.
4. Commands in `src-tauri`: `get_item_db(locale: Option<String>) -> Result<Value, String>`, `get_static_meta(locale: Option<String>) -> Result<Value, String>`, `get_image(url: String) -> Result<String, String>` (Base64).
5. `mock-bootstrap.js`: `get_item_db` und `get_static_meta` antworten aus den vorhandenen Fixture-Dateien, `get_image` mit einem 1×1-PNG.
6. Tests zuerst (Fake-Fetch): Cache-Treffer lädt nicht neu; Fallback auf die vorige Version bei 404; fremder Host und `http://` werden abgewiesen; die Item-DB aus dem Fixture gleicht der Golden-Datei aus Ticket 12.

## Orakel
`crates/companion-backend/tests/static_data.rs`; `tests/preview/runtime-contract.spec.js` bleibt grün. Mutationsprobe: nimm einen Host aus der Allowlist, sieh den Test rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- `contract.md` und README führen 62 Commands; der Namens-Test aus Ticket 20 ist angepasst und grün.
- Commit `feat(backend): load static data and images in rust with a disk cache`.

## Grenzen
Das JS lädt weiter selbst; es wird erst mit der Dioxus-UI abgelöst.

## Answer

CHANGELOG-Zeile: - **Statische Daten aus Rust (Ticket 25):** das Backend lädt Data Dragon und CommunityDragon selbst, hält versionierte Kataloge und Bilder auf der Platte und liefert Item-DB, Champion-/Runen-/Zauber-Meta und Bilder über `get_item_db`, `get_static_meta` und `get_image`. **Warum:** die Dioxus-UI soll die Kataloge nicht mehr selbst vom CDN holen; das JS lädt bis zum Cutover weiter selbst. **Gates:** `scripts/gates.sh rust` und `win` grün; `js` grün; `live` rot mit denselben acht flaky Screenshot-Fällen wie `baseline.md` (175 bestanden, keine neue Fehlersorte).

### Orakel zuerst

`crates/companion-backend/tests/static_data.rs` entstand vor dem Loader. Erster Lauf (`cargo test --locked -p companion-backend --test static_data`): 4 failed, Meldung `static item db not implemented` bzw. der Host-Test sah den Request an `evil.example`. Nach der Implementierung 4 passed.

### Mutationsprobe

Host `ddragon.leagueoflegends.com` aus `ALLOWED_HOSTS` in `crates/companion-backend/src/image_cache.rs` gestrichen. `foreign_host_and_plain_http_are_refused` wurde rot (`an allowlisted host is fetched`). Host wieder eingesetzt, derselbe Test grün.

### overlay_host.rs

`src-tauri/src/overlay_host.rs` existiert nicht (Ticket 24, nicht in HEAD). Die drei Commands sind deshalb nur in `src-tauri/src/main.rs` (`generate_handler!`) und `src-tauri/src/static_data_cmd.rs` registriert. Eine Freigabe im Overlay-Host gibt es nicht, weil die Datei fehlt; das ist kein stilles Auslassen.

### Abweichungen

- `src-tauri/src/static_data_cmd.rs` ist nicht in „Ändere/Erzeuge" genannt. Die drei Commands brauchen einen Ort, und `overlay_host.rs` fehlt. Die Datei hält nur die Tauri-Hülle (Locale, Datenordner, JSON); der Loader bleibt in `companion-backend`.
- `companion-ipc` bekommt keine Argument-Structs für die drei Commands. `contract.md` sagt, untypisierte `Value`-Commands bekommen Structs erst, wenn ein UI-Ticket sie braucht. Der Namens-Test aus Ticket 20 ist auf 62 angepasst und grün.
- `versions.json` ist nicht versioniert und wird im Prozess gemerkt, nicht auf der Platte. Sonst holt jeder zweite Aufruf das Manifest neu, und der Cache-Treffer-Test wäre nicht erfüllbar. Die Assets selbst liegen unter `cache/static/<version>/<locale>/` und werden nie neu geladen.
- Keine neue Dependency. `httpdate` wäre für `Retry-After`-Datumsangaben bequem gewesen; das IMF-fix-Datum wird lokal geparst, alles andere fällt auf die Ein-Sekunden-Reserve des JS zurück.

### Offen bis Push

Nichts Windows-Laufzeitkritisches. Die drei Commands laufen im Bin-Target; `cargo test` des Bin-Targets bleibt D1 = nein (WebView2Loader unter wine). Cross-Clippy (`scripts/gates.sh win`) ist lokal grün.

### Gates

- `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings`, Tests der neutralen Crates inkl. `companion-backend`).
- `scripts/gates.sh win` Exit 0 (clippy `-D warnings`, `x86_64-pc-windows-gnu`, `--workspace --all-targets --all-features`, 1m 43s).
- `scripts/gates.sh js` Exit 0 (`npm test` und `npm run oracle:check`).
- `scripts/gates.sh live` Exit 1. `npm run test:hmr` einzeln Exit 0 (`HMR smoke passed on isolated port 38609`). Playwright 175 passed, 8 failed, 11.2 min. Die acht sind die Screenshot-Fälle aus `baseline.md` (flaky, fehlende Linux-Snapshots bzw. die beiden settings-previews-Zeilen 29): `champ-detail.spec.js:63`, `preview.spec.js:15`, `:267`, `:365`, `:443`, `:456`, `settings-previews.spec.js:29` (1080 und 1568). Keine neue Fehlersorte. Die vom Lauf geschriebenen Linux-Snapshots wurden nicht committet.

### Nachbesserung

- Mangel 1 (Locale): `locale_of` liest bei leerem Argument jetzt zuerst `locale_v1` (die Client-Sprache aus dem Event `locale`, z. B. `de_DE`), erst wenn der Key fehlt `uiLang_v1`, sonst `en_US` — das JS liest dafür `locale_v1 || navigator.language` (`ui/shared.js:250-252`); die Rust-Kette weicht bewusst ab und fällt statt auf `navigator` auf die UI-Sprache zurück, über denselben Storage-Weg (`with_connection`) wie zuvor. **Warum:** die Kataloge des JS folgen `locale_v1`; vorher lieferten `get_item_db`/`get_static_meta` en_US, obwohl der Client de_DE gemeldet hatte. Die Werte laufen unverändert durch `static_data::map_locale`, die Normalisierung des Events (Signatur unverändert, akzeptiert en_GB-artige Werte bereits).
- Mangel 2 (Manifest): der `versions.json`-Merker ist jetzt ein `VersionsCache` mit `VERSIONS_TTL = 6 h` und `VERSIONS_ERROR_BACKOFF = 60 s` wie `loadVersion` (`ui/shared.js:216-247`); Zeit ist Parameter, vier neue Orakel (TTL-Fenster, Backoff ohne zweiten Versuch, letzte Liste serviert im Backoff-Fenster, Versionswechsel lädt die neuen Dokumente). **Warum:** vorher wurde das Manifest prozessglobal ohne Frist gemerkt — ein Patchwechsel wurde nie geprüft und ein Fehler löste bei jedem Aufruf einen neuen Request aus. `read_json` bleibt pfad-versioniert, damit eine neue Version neu lädt statt aus dem alten Cache zu antworten.
- Mangel 3 (Cargo.toml): `companion-ipc` und `tracing` aus `crates/companion-backend/Cargo.toml` gestrichen (grep über `src/` und `tests/`: keine Vorkommen), Lockfile-Kanten entfernt. **Warum:** deklarierte, aber ungenutzte Dependencies; die Fixes aus Mangel 1 und 2 brauchen sie nicht (nur `std::time`).
- Mangel 4 (Freigabe): nach dem Merge von `rewrite/p0-fundament` (Ticket 24 hat `overlay_host.rs` erst danach angelegt) sind `get_item_db`, `get_static_meta` und `get_image` in `OVERLAY_COMMANDS` aufgenommen und in `dispatch_overlay` bedient — `locale` optional, `url` Pflichtargument, `get_image` antwortet als `Value::String` wie beim Webview. **Warum:** die Freigabe fehlte im ursprünglichen Diff, weil die Datei zu dem Zeitpunkt noch nicht existierte; nur mechanische Ergänzungen nach Ticketvorgabe, keine neue Logik.
- Tests, die den prozessglobalen Manifest-Cache berühren, halten jetzt einen gemeinsamen Sperr-Handle (`serial()`), weil parallele `fresh()`-Aufrufe einer anderen Case das TTL-Fenster gelöscht haben (zwei Rottäufe vor der Sperre: 5 statt 4 Hits bzw. das alte Manifest).
- Merge: `git merge --ff-only rewrite/p0-fundament` ist unmöglich, weil t25 (4a92b65) und p0-fundament divergiert sind; ausgeführt als echter Merge mit dem Muster von Ticket 26 (`merge rewrite/p0-fundament into t25`), damit `overlay_host.rs` in den Branch kommt.
- Gates nach der Nachbesserung: `scripts/gates.sh rust` Exit 0 (8 Tests im Orakel), `scripts/gates.sh win` Exit 0 (1m 01s). `js` und `live` bleiben auf dem Stand der Tabelle oben (kein JS-Code geändert).

### Zweite Nachbesserung

- In-Flight-Zusammenführung: gleichzeitige Manifest-Checks laufen durch eine `tokio::sync::Mutex` (`in_flight`) zusammen; der Wartende prüft nach dem Warten den Cache erneut und bekommt dieselbe Liste oder denselben Fehler wie der Sieger — `loadVersion` reicht in JS dieselbe Promise durch (`ui/shared.js:217`). Zwei neue Orakel für den überlappenden Erfolgs- und Fehlerfall (Fake mit `yield_now`, damit der zweite Aufrufer den Cache mitten im Request erreicht). **Warum:** zwei kalte/abgelaufene Aufrufe passierten beide die Prüfung und überschrieben sich gegenseitig.
- Backoff und TTL ab Abschluss: die Uhr ist jetzt als Closure (`Fn() -> Instant`) durch `versions`, `item_db` und `static_meta` injizierbar (Produktion: `Instant::now`); `next_check` wird aus der Lesung nach dem Fetch bewaffnet. **Warum:** vorher lief die Frist ab Requestbeginn; die JS-Handler rechnen im Fehler- bzw. Erfolgsfall mit `Date.now()` (`ui/shared.js:229`/`:235-237`). Neue Orakel mit langsamem Fake (2 h Requestdauer) für beide Richtungen.
- Retry-After: `arm_failure` nimmt die spätere Frist aus `FetchError::Status.retry_after` (`max(BACKOFF, Retry-After)`), der Parse-Fehlerpfad bleibt bei 60 s. **Warum:** nach HTTP 429 mit 5 Minuten Wartezeit kam der nächste Versuch sonst nach einer Minute (`ui/shared.js:237`). Orakel mit Fake-429 und 5-Minuten-Header.
- Orakel geschärft: der Stale-Serve-Test sichert jetzt `failed == 1` ab (der fehlgeschlagene Recheck muss tatsächlich gelaufen sein), und der Versionswechsel-Test resetet den Cache nicht mehr zwischen den Läufen — der zweite Load geht mit `t0 + 6 h + 1 s` durch den produktiven `static_meta`-Pfad, nachdem die erste Ladung das Fenster mit `t0` bewaffnet hat. **Warum:** vorher schaffte auch der alte unbegrenzte Cache den Wechsel.
- Mutationsprobe (vier Mutationen gleichzeitig, danach drei einzeln belegt): ohne Zusammenführung gehen beide Overlap-Orakel rot (2 statt 1 Hit); bei Arming ab Beginn gehen die beiden Abschluss-Orakel rot (Retry im Fenster, left 2 right 1); ohne `max(Retry-After)` rotiert der 429-Test nach 61 s (left 2 right 1); ohne ablaufendes Fenster gehen TTL-, Stale- (`failed == 0`) und Versionswechsel-Orakel rot (altes Patch). Zurückgerollt, 13 passed dreimal in Folge.
- Gates nach der zweiten Nachbesserung: `scripts/gates.sh rust` Exit 0 (13 Tests im Orakel), `scripts/gates.sh win` Exit 0 (9,61 s, warm). Keine neue Dependency, `ui/*.js`, `overlay_host.rs`/`main.rs` und CHANGELOG unberührt.
