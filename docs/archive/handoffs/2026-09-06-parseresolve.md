# Handoff — ParseResolve: dpm.lol / Mobalytics / League of Graphs ohne Parse.bot-Key (2026-09-06)

**Basis:** `main` @ `16467a5` (Arbeitsbaum mit uncommitteten Änderungen, nicht angefasst) ·
**Vorgänger:** `docs/archive/handoffs/2026-09-02-parsebot-sources.md` (Parse.bot-Integration, bleibt gültig) ·
**Arbeitsweise:** strikt read-only, 6 parallele Scout-Spuren (A–F). Keine Codeänderung in dieser Untersuchung.

## 0. Ergebnis in 30 Sekunden (Steuerung für das implementierende Modell)

1. **Mobalytics → keyless per öffentlicher Widget-GraphQL-API ersetzen.** Endpunkte
   `POST https://extwidget.mobalytics.gg/lol-gql` (Fallback `https://widget.mobalytics.gg/lol/graphql/v1/query`)
   sind laut Spur C anonym, CORS-offen (`Access-Control-Allow-Origin: *`), ohne Cloudflare-Challenge
   aufrufbar und liefern **native numerische Riot-IDs** (Runen, Items, Spells, Champion-IDs) plus echte
   WR/PR/MatchCounts in der Tier-Liste (besser als Parse.bot, das dort `null` liefert).
   Einzige **echte** Keyless-Implementierung in diesem Handoff. Aufwand ca. 2–3 h. **[VERIFY]** vor dem
   Mergen: Endpunkte einmal live per `POST` prüfen (siehe §5.1) — die 200er-Aussage stammt vom Scout
   und wurde vom Orchestrator nicht per Netzwerkaufruf nachgeprüft.
2. **dpm.lol → KEIN keyless Direktzugriff.** Interne `/v1/tierlist`- und `/v1/builds/{champ}`-Routen sind
   per Cloudflare Turnstile/Managed Challenge (`403 cf-mitigated`) gegen headless Clients verriegelt;
   die dpm.lol-ToS (Stand 28.04.2025) verbieten automatisierte Abfragen ausdrücklich. Bleibt Parse.bot-only.
3. **League of Graphs → KEIN keyless Direktzugriff.** Cloudflare Bot Management (JA3/JA4 + JS-Challenges
   → 403), keine öffentlichen JSON-Endpunkte (serverseitig gerendertes PHP/Symfony), keine Mirrors.
   Alle LoG-Felder sind zu 100 % durch die bestehende keyless op.gg-Tier-Liste ersetzbar (die zusätzlich
   Region, Elo-Filter und Sample-Size bietet). Bleibt Parse.bot-optional, Standard bleibt op.gg.
4. **Keine Gratis-/Public-Key-Abkürzung.** Frontend-eingebettete Keys rotieren pro Deployment, scheitern
   an der WAF und verletzen die ToS; ein Projekt-Pool-Key im Binary ist in Sekunden extrahierbar
   (`strings`, Proxy), verbrennt 200 Credits sofort und verstößt gegen die Riot-Developer-Policy (Bann).
   Riot-Dev-Keys verfallen nach 24 h und liefern ohnehin keine aggregierten Builds/Tiers.
5. **Offizielle Quellen (Data Dragon, CommunityDragon) bleiben Stützräder, kein Ersatz:** IDs, Namen,
   Icons — aber keine Winrates, Builds oder Tiers. Riot-API braucht einen Key und liefert nur
   Match-Rohdaten.

**UX-Konsequenz:** Nach §5 arbeitet der Provider „Mobalytics" ohne Key; die Settings-Karte
`#parsebot-card` und ihre Texte gelten danach nur noch für dpm.lol + League of Graphs.

---

## 1. Ausgangslage (was heute gilt)

- Direkt-Provider (keyless, ohne Registrierung): **op.gg, blitz.gg, deeplol.gg** + probuildstats —
  implementiert in `src-tauri/src/recommendations.rs` (siehe §2).
- Parse.bot-Sidecar (eigener Nutzer-Key `pmx_…`, `parsebotApiKey_v1` in SQLite, Export-redigiert):
  **dpm.lol** (Builds 1 Credit + Tier-Liste 1 Credit), **Mobalytics** (Builds 1 Credit + Tier-Liste
  1 Credit), **League of Graphs** (nur Tier-Liste, **5 Credits**). 12-h-RecCache, keine Retries,
  Status via `get_parsebot_status`. Details im Vorgänger-Handoff 2026-09-02.
- Nutzerproblem: Ein normaler Nutzer richtet keinen Parse.bot-Key ein → dpm/Mobalytics/LoG bleiben
  für ihn dunkel. Ziel dieser Untersuchung: welche dieser Daten ohne Nutzer-Key **legal, stabil und
  ohne Vanguard-/Architekturbruch** fließen können.

## 2. Das Integrationsmuster, dem jede neue Quelle folgen muss (Spur A)

`src-tauri/src/recommendations.rs` gibt den verbindlichen Bauplan vor (Datei:Zeile-Belege vom Scout):

- **HTTP:** geteilter `reqwest::Client` via `OnceLock` (`recommendations::http()`, Z. 110–117),
  Desktop-Chrome-UA (`recommendations::UA`, Z. 106–107), 12 s Timeout (Z. 115).
- **Retry:** `get_with_retry` (Z. 149–183), max. 2 Wiederholungen, Backoff 400 ms / 900 ms
  (`RETRY_ATTEMPTS`, `RETRY_BACKOFF_MS`, Z. 125–126). **Nur transiente Fehler** (5xx, Connect,
  Timeout) via `ist_transient` (Z. 132–137); **4xx (inkl. 429) wird nie wiederholt.**
- **Cache:** `RecCache` (`Mutex<HashMap<String,(u64,Value)>>`, Z. 43–46), Plattenpersistenz
  `rec_cache.json` (Z. 88–104, init in `main.rs:281–282`). Standard-TTL 1 h (`TTL_SECS`, Z. 48),
  Obergrenze 24 h (`MAX_TTL_SECS`, Z. 52). Lesen via `cache_get_ttl` (Z. 222–227), Schreiben via
  `cache_put` (Z. 253–256). Fehlerfall: `cache_get_stale` (Z. 229–232) liefert letzten Stand mit
  `"stale": true` (Z. 683–689). Cache-Key-Remap des Antwort-`provider` in `fetch_recommendations`
  (Z. 696–705), damit Fallbacks fremde Keys nicht vergiften. Parse.bot-Quellen nutzen denselben
  Cache mit **12-h-TTL** (`parsebot.rs:55`, Keys `parse:dpm:…`, `parse:moba:…`, `parse:log:stats`).
- **Normalisierung:** Alle Provider erzeugen exakt ein Schema (`provider, patch, position, positions,
  runePages[{runes[4], secondary[2], shards[3], pickRate, winRate, games}], spells[{ids[2], …}],
  skills[{priority[3], order[18], …}], starter, boots, core[{ids[3], …}], late`) —
  Referenzstellen Z. 1795–1811, 2184–2204, 2398–2412.
- **Contract:** `assert_rec` (Z. 2525–2565) erzwingt u. a. `position != "AUTO"`, `runes` exakt 4,
  `secondary` exakt 2, `skills.priority` exakt 3, `core` nicht leer mit `ids.len() >= 2`,
  `starter` nicht leer. Neue Quellen brauchen einen Offline-Fixture-Test gegen `assert_rec` plus
  Randfall leere Arrays (Muster: `fixture_opgg_normalize` Z. 2574, `fixture_blitz_normalize` Z. 2586,
  `fixture_deeplol_normalize` Z. 2600; parsebot-Seite: `dpm_build_maps_slots_and_leaves_missing_rune_pages_empty`
  Z. 1133, `mobalytics_build_splits_perks_and_categorises_items` Z. 1174 u. a.) sowie einen
  `#[tokio::test]`-Live-Test (Muster `test_opgg` Z. 3203, `test_blitz` Z. 3228).
- **Provider-Registrierung:** `normalize_provider` + Match-Arm in `fetch_recommendations`
  (dpm: Z. 652 ff. → `parsebot::dpm_build` Z. 874–910; mobalytics: → `parsebot::mobalytics_build`
  Z. 914–952), Tier-Delegation in `fetch_tier_list` (Z. 898–910 → `parsebot::tier_list` Z. 957–1014,
  nur `queue == "SR"`, ARAM/Arena immer op.gg).

## 3. Befunde je Quelle

### 3.1 dpm.lol — keyless ABGELEHNT (Spur B)

- Genutzte Felder heute: `get_champion_list` (championId, championName, lane, tierScore 0–100 → S/A/B/C/D,
  winrate/pickrate/banrate, count, lanesPickrate für AUTO-Lane + Deduplizierung, patch) und
  `get_champion_build` (boots, coreBuilds.coreItem3, items.item4/item5, summoners, skillLevelUp1–18;
  **Lücken: keine Runenseiten, keine Starter** — `runePages: []`, `starter: []`).
- Keyless-Kandidaten (1:1 vom Parse-Scraper abgebildet): `GET https://dpm.lol/v1/tierlist?tier=emerald_plus
  &platform=all&timeframe={patch}&gameMode=ranked` und `GET https://dpm.lol/v1/builds/{Name}?lane=…&tier=…
  &timeframe=…&gameMode=ranked&platform=all`. Next.js-App-Router, kein SSR-Datengerüst, keine
  `_next/data`-JSONs. Feldmapping-Tabelle Parse-Feld → `$.champions[*].…` / `$.boots[*].…` liegt beim
  Scout-Protokoll (`agent://DpmKeyless`).
- **Blocker (empirisch, Scout-Test): direkter Request → `403 cf-mitigated` + Turnstile-Challenge.**
  `reqwest` kann die JS-Challenge nicht lösen; Headless-Browser/Challenge-Solver widersprechen D-01/D-20
  (schlanke ~200 MB Tauri-App, kein Electron/Overwolf-Ballast) und riskieren IP-Sperren des Nutzers.
  Interne `/v1/`-Routen ohne Stabilitätsgarantie (Redesign → Bruch, Parse.bot heilt das selbst).
- **ToS: `https://dpm.lol/tos` verbietet „automated queries, including scraping and crawling" ohne
  schriftliche Erlaubnis.** [INFERENCE — vom Scout zitiert, vor Implementierung am Live-Dokument prüfen.]
- Urteil: **Nicht bauen.** dpm.lol bleibt Parse.bot-only; inhaltlich ohnehin schwächer als op.gg
  (keine Runen/Starter). Externer Mirror-Worker (Headless-Cron → statisches JSON) technisch möglich,
  aber Wartung ohne Gegenwert — ebenfalls ablehnen.

### 3.2 Mobalytics — keyless EMPFOHLEN via Widget-GraphQL (Spur C) ⭐

- Genutzte Felder heute: Builds mit **9 numerischen perk_ids** (4+2+3), `primary_style`/`secondary_style`,
  Starter/Core/Boots/Late als **numerische Item-IDs**, Spells als IDs, Skill-Order als Int-Array
  (1=Q…4=R, Priority daraus berechnet), Tier-Buchstabe, Patch, Rolle; Tier-Liste gruppiert
  Rolle → Buchstabe → Slugs, **aber ohne Zahlen** (`winRate/pickRate: null`, `games: 0` — UI zeigt „–").
- Keyless-Weg: **öffentliche Widget-GraphQL-Endpunkte** (für Mobalytics' eigenes MIT-lizenziertes
  Embed-Widget `@mobalyticshq/mobalytics-widgets` freigeschaltet):
  - `POST https://extwidget.mobalytics.gg/lol-gql` (primär)
  - Fallback `POST https://widget.mobalytics.gg/lol/graphql/v1/query`
  - Fallback `POST https://mobalytics.gg/api/lol/graphql/v1/query`
  - Scout-Befund: anonym, CORS `*`, kein Turnstile/Captcha, < 180 ms. **[VERIFY] live, siehe §5.1.**
  - Header `Content-Type: application/json`; optional `Authorization: Bearer 2bd985cc-dc15-4cad-bea7-0c9669751e08`
    (im Open-Source-Widget hinterlegter Public-Token — kein Nutzer-Key, kein Secret). **[VERIFY]**
- Konkrete Queries (vom Scout, Pfade vor Merge live gegenprüfen):
  ```graphql
  # Build (ersetzt get_champion_build). Vars: {"champion":"ahri","role":"MID","gameMode":"SUMMONER_RIFT"}
  query LolChampionWidgetDynamicQuery($champion: String!, $role: Rolename, $gameMode: GameMode!) {
    lol { champion(filters: { slug: $champion, role: $role, gameMode: $gameMode }) {
      build { spells skillOrder skillMaxOrder items { type items } perks { IDs style subStyle } stats { wins matchCount } }
      stats { tier } } } }
  # Tier-Liste (ersetzt get_tier_list). Vars: {"skillLevel":"HIGH"} / "LOW"
  query LolTierListPageStatsDynamicQuery($skillLevel: LolChampionELO!) {
    lol { championsList(filters: { elo: $skillLevel }) {
      champions { cId: id roleData { role currentStats { winRate pickRate banRate tier totalMatchCount } } } } } }
  ```
  Rollenwerte Mobalytics-Seite: `MID/ADC` u. a. → weiter `canonical_role` nutzen; `skillLevel`
  aus Companion-Tier mappen (`mobalytics_skill_level`: Diamant+ → high, vgl. `parsebot.rs:304`).
- **Mehrwert vs. Parse.bot:** Tier-Liste liefert zusätzlich echte WR/PR/BanRate/MatchCounts
  (Parse hatte `null`/0); `cId` + `perks.IDs` sind direkt Riot-Zahlen (kein Slug-Lookup mehr nötig).
  `early_items` wird in Parse-Antworten mitgeliefert, aber vom Normalisierer verworfen — beim
  Neuschrieb entscheiden (empfohlen: weiter verwerfen, Schema stabil halten).
- ToS-Einordnung (Spur C/E): Widget-Schnittstellen sind für externe Einbettung dokumentiert;
  privates, werbefreies, gecachtes On-Demand-Abrufen (12-h-TTL, nur 4xx-frei, Stale-Fallback) ist der
  schonendste aller untersuchten Wege. Kein Login-Wall für Meta-Daten (nur für GPI/Profil-Features).
  [INFERENCE — Rechtsberatung ersetzt das nicht; Mobalytics-ToS §8 (Scraping-Verbot) vor Merge erneut
  gegen Widget-Dokumentation abwägen.]
- Alternativen verworfen: `__PRELOADED_STATE__`-HTML (~1 MB, Tier-Liste unvollständig — nur 5 Picks),
  CDN-Bild-Scraping (keine Daten-JSONs, fragil), Fandom/Leaguepedia (Namen statt IDs, keine Live-Meta).

### 3.3 League of Graphs — keyless ABGELEHNT, durch op.gg ersetzt (Spur D)

- Genutzt heute: **nur Tier-Liste** (`get_lol_champion_stats`, 5 Credits/Call, Key `parse:log:stats`):
  name→championId (Data-Dragon-Lookup), role→kanonisch, tier-Buchstabe, win/pick/ban_rate (via `ratio()`),
  kda roh; `games: 0` und `patch: ""` (liefert Parse nicht), `rank` berechnet Companion per WR-Sortierung.
- Kein öffentlicher JSON-Weg: klassisches Server-Rendering (PHP/Symfony), Statistiken/Highcharts inline
  im HTML, alle Pfade hinter derselben Cloudflare-Front. UA-Spoofing wirkungslos (JA3/JA4 + fehlende
  JS-Ausführung). Keine patch-aktuellen Mirrors. lolalytics-Alternative bereits 2026-07-11 aus gleichem
  Grund entfernt (D-07).
- Feld-für-Feld-Urteil (Spur D): **alle 10 Felder durch op.gg ersetzbar**, bei `games`, Region- und
  Elo-Filter ist op.gg sogar überlegen. LoG-Tier liefert keinen einzigen exklusiven Datensatz.
- Urteil: **Nicht bauen.** `leagueofgraphs`-Option als Parse.bot-Pfad für Key-Besitzer bestehen lassen,
  Default und Keyless-Fallback bleiben op.gg. Kein Implementierungsaufwand nötig (reine Entscheidung).

### 3.4 Offizielle/Riot-nahe Quellen + Compliance (Spur E)

- **Data Dragon** (`ddragon.leagueoflegends.com`, keyless, CDN): Versionen, Champions/Items/Runen/Spells,
  Icons. Unverzichtbar als ID-/Namens-/Asset-Fundament. **Keine Builds, keine Tiers, keine Skill-Order.**
- **CommunityDragon** (`raw.communitydragon.org`, keyless): Client-extrahierte Rohdaten, HD-Icons,
  Arena-/Mayhem-Augments (bereits für `mayhem.rs` genutzt). Nur statische Client-Presets, **keine
  Meta-Aggregation.**
- **Riot Web API:** ohne `X-Riot-Token` 401; selbst mit Key **keine** Build-/Tier-Endpunkte —
  Tierlisten aus Match-v5 selbst zu aggregieren ist mit Dev-Key-Limits (100 req/120 s) unmöglich.
  LCU/Live-Client lokal keyless, aber nur In-Client-Presets, kein Ersatz.
- **ToS-Lage** (Scout-Zitate, vor Merge am Live-Dokument verifizieren): dpm.lol untersagt Scraping
  ohne Erlaubnis; Mobalytics-ToS §8 untersagt Scraper/Crawler/Umgehung; Wargraphs/MOBA-Network-§12
  untersagt Scraper + Schutzumgehung. Umsetzung über Parse.bot-Nutzer-Key bleibt die konforme Lösung
  für dpm/LoG; für Mobalytics zusätzlich der Widget-GQL-Weg (§3.2).
- **Vanguard/Read-only:** unberührt — Win32-Overlays (`WS_EX_TOPMOST` u. a.), keine Memory-Reads, keine
  DLL-Injektion, keine In-Game-Automation (D-01/D-28). Externe Meta-Statistiken sind Riot-seitig
  unkritisch.
- **CSP/Assets:** `tauri.conf.json img-src` + `approved_image_url()` in `recommendations.rs` strikt
  synchron halten. GQL liefert **nur IDs** → auf DDragon-/CDragon-URLs mappen, **kein neuer Bild-Host
  nötig** (Idealfall, im Neuschrieb durchsetzen).
- **Fair-Use-Staffel (Spur E, empfohlen):** statische Assets/Versionscheck 6–12 h (pro Patch immutable);
  Builds 6–12 h; Tierlisten/Modus-Pools 24 h (wie `mayhem.rs`); Parse-Quellen 12 h (Credits). Ehrlicher
  UA wo möglich, Browser-UA nur wo nötig (`recommendations::UA` beibehalten). **4xx/429 nie retryen**
  (429 → 15-min-Cooldown), Stale-Cache mit `"stale": true`, strikt on-demand (kein 168-Champion-Prefetch).

### 3.5 Gratis-/Public-Keys — Sackgasse dokumentiert (Spur F, User-Priorität)

| Key-Klasse | Kosten | Quota | Nutzer-Aufwand | Eignung | Warum (ein Satz) |
|---|---|---|---|---|---|
| DDragon/CDragon (CDN) | 0 € | unbegrenzt | keiner | **Ja (Metadaten)** | IDs/Assets ja, Meta-Statistiken nein. |
| op.gg/blitz/deeplol direkt | 0 € | großzügig, IP-basiert | keiner | **Ja (Builds+Tiers)** | Bereits implementiert + Mobalytics-GQL (§3.2) dazu. |
| Riot Dev-Key (BYOK) | 0 € | 20/s, 100/2 min | sehr hoch (alle 24 h neu) | nur History/Timeline | Keine Aggregationen; 24-h-Verfall. |
| Riot Production-Key (Projekt) | 0 € | höher | keiner | **Nein** | Einbetten in Desktop-Binary per Riot-ToS verboten (Bann). |
| Parse.bot Free (BYOK) | 0 € | 200 Credits/Mo | mittel (Registrierung) | **Ja (optional)** | Status quo für dpm/LoG-Power-User. |
| Parse.bot Pool-Key (Binary) | $20–100+/Mo | 200 Credits global | keiner | **Nein** | Binnen Minuten verbrannt; Key im Binary öffentlich. |
| Frontend-Keys (dpm/Moba/LoG) | 0 € | WAF-limitiert | keiner | **Nein** | Rotation pro Deployment + Cloudflare + ToS-Verstoß + C&D-Risiko. |

Empfehlung pro Bedarf: **Builds → op.gg direkt + Mobalytics-GQL direkt; Tiers → op.gg direkt
(+ Mobalytics-GQL als zweite Quelle).** Kein Projekt-Key, kein Pool, kein eingebettetes Secret.

## 4. Entscheidungen (für DECISIONS.md, D-07-Fortschreibung)

- **D-07b:** Mobalytics wird keyless über die öffentliche Widget-GraphQL-Schnittstelle angebunden
  (§3.2, §5); Parse.bot-Arm für Mobalytics kann nach Verifikation entfallen. dpm.lol und League of
  Graphs bleiben Parse.bot-only (Blocker §3.1/§3.3); op.gg bleibt Default für Builds und Tiers.
- **D-07c (Non-Goals, begründet):** kein dpm.lol-Direktscraper (Cloudflare-Turnstile + ToS), kein
  LoG-Direktscraper (Cloudflare + 100 % op.gg-redundant), kein Headless-Browser/Challenge-Solver in
  der App (D-01/D-20), kein Projekt-/Pool-Key im Binary, keine Frontend-Token-Wiederverwendung.
- **D-07d (Fair Use):** TTL-Staffel + 4xx/429-Nie-Retry + Stale-Fallback + On-Demand-only (§3.4)
  gelten für alle keyless Quellen.

## 5. Implementierungsauftrag (Schritt-für-Schritt für das KI-Modell)

### 5.1 Pflicht: Live-Verifikation FIRST (vor jedem Edit)

1. `POST https://extwidget.mobalytics.gg/lol-gql` mit der Build-Query aus §3.2
   (Vars `{"champion":"ahri","role":"MID","gameMode":"SUMMONER_RIFT"}`, Header
   `Content-Type: application/json`) → **erwartet 200** mit `perks.IDs` (9 Zahlen),
   `items[].items` (Zahlen), `skillOrder`/`skillMaxOrder`, `stats.tier`. Abbruchbedingung: kein 200
   oder IDs fehlen → **STOP, kein Code schreiben**, Befund an Michel zurück (Handoff §3.2 widerlegt).
2. Gleiches für die Tier-Query (`{"skillLevel":"HIGH"}`) → erwartet alle Champions mit `cId`,
   `roleData[].currentStats{winRate,pickRate,banRate,tier,totalMatchCount}`.
3. Fallback-Reihenfolge prüfen: `widget.mobalytics.gg/lol/graphql/v1/query`, dann
   `mobalytics.gg/api/lol/graphql/v1/query`. Nur verifizierte Hosts in den Code übernehmen.
4. Antwort-Samples als Fixtures sichern: `src-tauri/src/fixtures/mobalytics_gql_build.json`,
   `src-tauri/src/fixtures/mobalytics_gql_tier.json` (Rohantwort, ungekürzt wo sinnvoll).

### 5.2 Backend (`src-tauri/src/`, Rust)

1. **Neues Modul `mobalytics_direct.rs`** (statt Parse-Umweg; `parsebot.rs` NICHT umbauen —
   nur dessen Mobalytics-Aufrufe später stilllegen):
   - `post_gql(query, variables)` über `recommendations::http()`-Client + `UA`, 12 s Timeout,
     Retry nur transient (5xx/Timeout, 400/900 ms, max. 2 — `get_with_retry` wiederverwenden).
     4xx/429 → sofort abbrechen + Fehlertext, kein Retry (Credit-Logik entfällt, Fair-Use bleibt).
   - **Reine** Normalisierer ohne I/O: `mobalytics_gql_build_normalize(&Value) -> Value` exakt ins
     Schema aus §2 (Felder wie `mobalytics_build_normalize` in `parsebot.rs:669–740`, aber Pfade
     `perks.IDs` statt `runes.perk_ids`, camelCase `skillOrder`; `skill_priority` + `canonical_role`
     wiederverwenden; fehlende WR → `winRate: null` wie bisher). `mobalytics_gql_tier_normalize`
     analog `mobalytics_tier_list` (`parsebot.rs` Tier-Teil), aber mit echten Zahlen aus
     `currentStats` + `games = totalMatchCount` (kein `null` mehr nötig) und `rank` per WR-Sortierung.
   - `dpm_tier_letter`-Muster NICHT kopieren — GQL liefert echte Buchstaben.
   - Asset-Regel: nur IDs übernehmen, Bild-URLs auf DDragon/CDragon mappen (kein neuer CSP-Host).
2. **Verdrahtung `recommendations.rs`:** neuer Provider-Arm `"mobalytics"` → `mobalytics_direct`
   (bisher → `parsebot::mobalytics_build` Z. 914–952 — ersetzen, nicht parallel führen);
   `fetch_tier_list`-Delegation für `"mobalytics"` → GQL-Tier (bisher `parsebot::tier_list` Z. 989 ff.).
   Cache-Keys **wiederverwenden** (`parse:moba:build:…` ok, oder auf `rec:moba:…` migrieren — dann ALTE
   Keys bewusst verfallen lassen, kein Migrationscode). TTL: Builds 6–12 h, Tier 24 h (§3.4); bei
   Fehler Stale-Fallback wie bisher.
3. **`parsebot.rs`/`main.rs`:** Mobalytics-Scraper-ID + Arme als dead code entfernen (sauberer
   Cutover, keine Shims); `get_parsebot_status` und Key-Flow bleiben für dpm/LoG bestehen.
4. **Tests (Pflicht):** Offline-Fixture-Tests beider Normalisierer gegen `assert_rec` inkl.
   Leer-Array-Randfälle (Muster §2); `#[tokio::test]`-Live-Test (ggf. `#[ignore]` nach
   Projektkonvention für flaky Live-Verträge — vgl. Z. 2862/2872). Bestehende
   `mobalytics_*`-Parse-Tests mit dem Cutover **löschen**, nicht umpinnen.

### 5.3 Frontend (`ui/`)

- Provider-Liste unverändert (`"Mobalytics"` bleibt) — es ändert sich nur, dass kein Key nötig ist.
- `#parsebot-card` + `settings.parsebot.*`-Texte (`ui/i18n.js` ×4 Sprachen, `ui/index.html`,
  `ui/main.js` Status-Refresh): Mobalytics aus der Key-Pflicht herausnehmen
  (z. B. Hint „…schaltet dpm.lol-Builds sowie dpm.lol- und League-of-Graphs-Tier-Listen frei …");
  Tier-Quelle `mobalytics` ohne Key anwählbar (heute schon, aber Status-Text versprach Key-Pflicht —
  prüfen und glattziehen). `TIER_SOURCE_OPTIONS`/`PROVIDER_OPTIONS` unverändert.
- `tools/preview/mock-bootstrap.js`: Mobalytics-Keyless-Responder ergänzen/angleichen.
- Contract-Tests (`ui/tests/feature-regressions.test.mjs`, `tests/preview/champ-detail.spec.js`):
  nur anpassen, wo Texte/Status-Zusagen sich ändern; keine neuen Provider-IDs erfinden.

### 5.4 Doku

- `README.md` (Provider-Absatz + Parse.bot-Absatz + Command-Tabelle `fetch_tier_list`): Mobalytics
  als keyless kennzeichnen; dpm/LoG weiter Key-pflichtig.
- `docs/DECISIONS.md`: D-07b/c/d aus §4 eintragen.
- Dieser Handoff bleibt Referenz; Folge-Handoff nur bei Verifikations-Fehlschlag (§5.1).

### 5.5 Gates (verbindlich, Repo-Konvention)

- `cargo fmt --check`, `clippy --all-targets --all-features -- -D warnings`,
  `cargo test --all-targets --all-features` (plus den neuen Live-Test einmal explizit gegen echt),
  Node-Contract-Tests, `npm run verify` (Frontend). Bei Rot: Fix-Slice, kein Scope-Shrink.
- Nichts pushen ohne Michels Freigabe (Repo-Regel). LCU-/Vanguard-Fläche wird nicht berührt.

## 6. Risiken & offene Punkte

- **GQL-Verfügbarkeit ist Scout-Aussage, nicht Orchestrator-Fakt** (§5.1 zuerst — bei Fehlschlag ist
  §5.2/§5.3 hinfällig und der Mobalytics-Parse-Arm bleibt).
- **ToS-Restrisiko Mobalytics:** Widget-GQL ist für externe Einbettung gemacht, ToS-§8-Verbot trifft
  Scraper/Crawler — großzügiges Caching (24 h Tier) + On-Demand + kein Retry-Sturm halten das Risiko
  minimal, ersetzen aber keine Rechtsprüfung. Bei C&D-Anfrage: Arm per Config-Flag deaktivierbar
  bauen (kleines Kill-Switch-Feld in `fetch_recommendations`, Default an).
- **dpm/LoG-Nutzer ohne Key** sehen weiter nur op.gg/blitz/deeplol (+ Mobalytics neu) — das ist das
  beschlossene Non-Goal, kein Bug.
- Alle ToS-Zitate in §3 sind Scout-Exzerpte — vor Merge die drei Live-Seiten (`/tos`, `/terms/`,
  Anbieter-AGB) einmal selbst öffnen.

## 7. Scout-Protokolle (Volltexte)

- Spur A (Provider-Muster): `agent://ProviderPattern` · Spur B (dpm.lol): `agent://DpmKeyless`
- Spur C (Mobalytics): `agent://MobalyticsKeyless` · Spur D (LoG): `agent://LogKeyless`
- Spur E (offiziell/rechtlich): `agent://OfficialSources` · Spur F (Gratis-Keys): `agent://PublicKeys`
- Key-Jagd 2026-09-06: `agent://WidgetCreds` · `agent://FreeApiHunt` · `agent://DevPrograms` · `agent://RiotKeys`

## 8. Nachtrag 2026-09-06 — Konkrete Gratis-Keys (User-Priorität, live verifiziert)

Best-Practice-Frage des Nutzers: *gibt es öffentliche oder gratis API-Keys für dieses Projekt?*
Antwort nach 4 Zusatzspuren + **Live-Verifikation durch den Orchestrator am 2026-09-06**
(damit ist das **[VERIFY] aus §0-Punkt 1 und §5.1 erledigt** — die Queries unten liefen echt mit HTTP 200):

### 8.1 Der einzige neue Gratis-Schlüssel: Mobalytics Public Bearer-Token

| Feld | Wert |
|---|---|
| Endpunkt (primär) | `POST https://extwidget.mobalytics.gg/lol-gql` |
| Fallbacks | `POST https://widget.mobalytics.gg/lol/graphql/v1/query`, `POST https://mobalytics.gg/api/lol/graphql/v1/query` |
| Public-Token (kein Secret, MIT-Repo) | `Authorization: Bearer 2bd985cc-dc15-4cad-bea7-0c9669751e08` |
| Quelle | `mobalyticshq/mobalytics-widgets`, `src/lol/api/api.ts` Z. 8/17; Lizenz MIT (`package.json`, Commit 729ed56) |
| Live-Beleg Build | `{"champion":"ahri","role":"MID","gameMode":"SUMMONER_RIFT"}` → **200**, `spells [4,12]`, 18er-`skillOrder`, typisierte `items` mit Riot-IDs, 9 `perks.IDs`, `wins 28036 / matchCount 54360`, `tier "S"` (Primär- UND Fallback-Host identisch) |
| Live-Beleg Tier | `{"skillLevel":"HIGH"}` → **200**, **173 Champions** mit `cId` + `roleData[].currentStats{winRate,pickRate,banRate,tier,totalMatchCount}` |
| Nutzer-Aufwand / Kosten | keine Registrierung, 0 € |

Verwendung im Code: Token als **öffentliche Konstante** (wie ein CDN-Pfad, nicht wie ein Secret)
ablegen, z. B. `const MOBA_WIDGET_TOKEN: &str = "Bearer 2bd985cc-…"` mit Kommentar auf diesen
Abschnitt; bei 401/403 einmalig gegen das Widget-Repo re-verifizieren (Rotation möglich, dann
neuen Wert aus `src/lol/api/api.ts` übernehmen — kein Code-Umbau nötig, nur Konstantentausch).
Kill-Switch aus §6 bleibt empfohlen.

### 8.2 Warum es sonst keine Gratis-Keys gibt (jeweils belegt)

- **OP.GG / Blitz / U.GG / Mobalytics / Porofessor: kein Developer-Key-Programm.**
  OP.GG-Sonderfall: Open-Source-MCP-Server (`opgginc/opgg-mcp`, `https://mcp-api.op.gg/mcp`, keyless)
  — für KI-Agenten, nicht als REST-Build-API; Beobachtung, keine Empfehlung. OP.GG-FAQ duldet
  nicht-kommerzielles, quellenbenanntes Crawling ohne Service-Belastung, die ToS verbieten
  automatisierte Skripte — Status quo (gecacht, on-demand) beibehalten, nichts ausbauen.
- **Riot Dev-Key:** 24-h-Verfall, 20 req/s + 100 req/120 s, täglich manuell erneuern — projektweit
  unbrauchbar; **Production-Key** nur per Audit (500 req/10 s) und Einbettung wörtlich verboten
  (*„Do not include your API key in your code, especially if you plan on distributing a binary"*,
  Riot General Policies). Zudem existiert **kein** Riot-Endpunkt für Builds/Tiers.
- **u.gg / lolalytics / LoG / Porofessor (inoffiziell):** Cloudflare-403 + ToS-Verbote — keine Option.
- **RapidAPI-LoL-APIs:** `X-RapidAPI-Key`-Pflicht, 20–100 Req/Tag, verwaiste Patch-Stände — nein.
- **champion.gg:** abgeschaltet (Nachfolger Blitz ist bereits integriert). **Meraki/Rift Explorer:**
  statische Formeln bzw. lokale LCU-Tools — keine Meta-Daten.
- **dpm.lol-Frontend-Token:** bewusst NICHT extrahiert — `/v1/` hinter Turnstile + ToS-Verbot (§3.1);
  eine Wiederverwendung wäre genau die Schutzumgehung, die §12-/ToS-Klauseln untersagen.

### 8.3 Endgültige Gratis-Matrix (implementierungsfertig)

| Bedarf | Gratis-Weg | Key | Status |
|---|---|---|---|
| Builds (Items/Runen/Spells/Skills) | op.gg direkt (bestehend) + Mobalytics-GQL (§8.1) | keiner / Public-Token | live 200 |
| Tiers (WR/PR/Rank) | op.gg direkt (bestehend) + Mobalytics-GQL-Tierquery (§8.1) | keiner / Public-Token | live 200, 173 Champs |
| IDs/Icons/Namen | DDragon/CDragon (bestehend) | keiner | stabil |
| dpm.lol / LoG | Parse.bot-BYOK (bestehend) | Nutzer-Key | unverändert optional |

## 9. Addendum 2026-09-06 (Runde 2) — öffentliche Keys im Detail

### 9.1 Zweiter verifizierter Gratis-Zugang: OP.GG-MCP-Server (keyless, MIT)

- Endpunkt: `POST https://mcp-api.op.gg/mcp` (reines POST; GET → 405). **Kein Key, kein Auth**
  (`smithery.yaml: No configuration required`), Repo `opgginc/opgg-mcp`, **MIT-Lizenz**.
  Protokoll: JSON-RPC 2.0 (`tools/list`, `tools/call`), direkt per `reqwest` aufrufbar — kein
  `initialize`/Session-Handshake nötig, kein Node-Prozess, kein SSE.
- Relevante Tools (29 gesamt, 17 LoL): `lol_get_champion_analysis` (Builds/Runen/Skills/Counter,
  `champion` in UPPER_SNAKE, `position`, `game_mode ranked`, `tier`-Filter), `lol_list_lane_meta_champions`
  (Tier-Liste je Lane), `lol_get_lane_matchup_guide` (reines JSON, keine Feldselektion nötig),
  `lol_get_champion_synergies`, `lol_list_aram_augments`.
- **Live-Belege Orchestrator 2026-09-06:** `tools/list` → 200 (47 KB, Toolkatalog vollständig);
  Tier-Call (`position mid`) → 200 mit DSL `Mid("Ahri",0.51,0.09,1)…` (Name/WR/PR/Tier 1–5);
  Matchup-Call (AHRI vs YASUO mid) → 200, 57 KB **echtes JSON** (`id 103`, `win_rate`, `pick_rate`,
  `ban_rate`, `kda`, `tier`/`rank`, `counters` mit `champion_id`).
- Format-Falle: Tools mit `desired_output_fields` antworten in token-sparender Klassen-DSL
  (`LolListLaneMetaChampions(Data(Positions([Mid("Ahri",0.51,0.09,1),…]))`), **Namen statt IDs** —
  Rust-seitig per Regex + bestehendem Data-Dragon-`champion_by_name`-Lookup normalisieren;
  Tier-Zahl 1–5 auf S/A/B/C/D mappen. Nur `lol_get_lane_matchup_guide` liefert direktes JSON.
- Urteil: **tauglich als sekundäre keyless Quelle / Fallback** (offiziell, MIT, OP.GG-Eigenbau).
  Rangfolge bleibt: (1) bestehende Direkt-REST (op.gg/blitz/deeplol), (2) Mobalytics-GQL (§8.1,
  sauberes JSON + numerische IDs), (3) OP.GG-MCP als Ausfall-Reserve oder Counter-Datenlieferant.
  Rate-Limits undokumentiert → gleiche Fair-Use-Staffel wie §3.4 (24-h-Tier-TTL, on-demand).

### 9.2 Legitimer dpm.lol-Pfad: schriftliche Erlaubnis (kein Key, sondern Kontakt)

- dpm.lol hat **keine** API und keinen Key — aber die ToS sehen ausdrücklich vor:
  *„Automated queries … strictly prohibited **unless express written permission is granted by
  DPMLOL owner**"* (`https://dpm.lol/tos`, Limitations). Kanäle: `https://dpm.lol/contact`,
  `contact@dpm.lol`, Discord (`discord.dpm.lol`), X `@dpmlol`.
- Empfehlung: **Michel fragt formlos an** (Open-Source, non-kommerziell, gecacht, Attribution) —
  bei Zusage wird dpm.lol zur legalen Direktquelle (Routen §3.1), bei Absage bleibt alles wie bisher.
  Das ist ein menschlicher, kein Code-Schritt — nicht an das Modell delegieren.

### 9.3 Geschlossen: Wargraphs, Partner-Programme, Frontend-Token

- **Wargraphs/MOBA-Network (LoG/Porofessor): keine API, keine Ausnahmeklausel** (§12 verbietet
  ausnahmslos) + Cloudflare-403 → endgültig zu, nur Parse.bot-BYOK.
- **Kein Developer-/Partner-Programm mit Gratis-Key** bei Mobalytics (nur Creator-/Affiliate für
  Streamer, Kontakt `hello@mobalytics.gg`), Blitz, OP.GG, U.GG, Porofessor. Mobalytics-Builds-Widget
  ist **display-only** (Preact, kein Daten-Export) — kein Datenweg, nur Verständnis-Beleg für §8.1.
- **dpm.lol-Frontend-Token weiter tabu** (§8.2-Begründung gilt).

### 9.4 Einzige Signup-Option mit Substanz: Mobafire-RapidAPI (BYOK, nicht keyless)

- `mobafire-lol-builds` (RapidAPI): **200 Req/Tag gratis** (Hard-Cap, ohne Kreditkarte),
  Endpunkte für Champions-Stats, Runen, Items, Counters, Community-Builds mit Skill-Order.
  Frische mittel (Community-gepflegt). Key-Aufwand wie Parse.bot-BYKO (Gratis-Account + Header).
- `lol-champion-stat`: nur 100 Req/Monat + Overage-Risiko → zu schwach, ablehnen.
- Urteil: **optionaler dritter BYOK-Provider** (nur falls je gewünscht) — keyless-Standard bleiben
  §8.3-Zeilen 1–3. Nicht ohne Michels OK einbauen (neuer Key-Typ in Settings = Scope-Ausweitung).

## 10. Addendum 2026-09-06 (Runde 3) — Loop-Neudurchlauf, 6 frische Scout-Spuren

Vorgabe dieser Runde: komplett von vorn, ohne den Handoff §§0–9 vorab zu lesen (Loop-Task für
höhere Ergebnissumme). Ergebnis: §§0–9 werden **bestätigt**; neu sind nur die Deltas unten.
Volltexte: `agent://ProviderPattern-2` · `agent://DpmKeyless-2` · `agent://MobaKeyless` ·
`agent://LogKeyless-2` · `agent://OpGgBlitzDeep` · `agent://LegalCacheUx`.

### 10.1 dpm.lol-Korrektur: keyless funktioniert HEUTE mit Browser-UA (Urteil bleibt trotzdem: nicht bauen)

Die frische Spur B widerspricht §3.1 im technischen Befund, nicht im Urteil:

- **Live 200 statt 403:** `GET https://dpm.lol/v1/tierlist` und `GET https://dpm.lol/v1/builds/{Name}`
  liefern mit Companion-`UA` (Chrome 126) **HTTP 200 `application/json`** (~293 KB Tier, ~130 KB
  Build). Nur_non-Browser-UAs (`Python-urllib/3.14`) bekommen 403. §3.1 maß `403 cf-mitigated` —
  beide Befunde zusammen = **WAF-Verhalten flattert** (Challenge-Policy wird serverseitig umgeschaltet).
  Das stärkt das Non-Goal: was heute 200 liefert, kann morgen ohne Ankündigung 403 liefern.
- **Exakte 422-Verträge (neu, für Erlaubnis-Anfrage §9.2 und ggf. späteren Bau relevant):**
  `tierlist` verlangt `timeframe` (Patch `16.17` oder `7/14/30days`), sonst 422; `lane`-Query auf
  `tierlist` wird mit 422 **abgelehnt** (alle Lanes kommen in einem Payload, Filter clientseitig);
  `builds/{Name}` verlangt `lane` (lowercase `middle/top/jungle/bottom/utility`) + `timeframe`,
  sonst 422; `{Name}` muss Data-Dragon-PascalCase sein (`MonkeyKing`, `DrMundo`, `Kaisa`) —
  Anzeige-Aliase (`Wukong`, `KaiSa`) → 422; `14days`-timeframe timet auf schwerer Aggregation aus.
  Zusatzrouten: `GET /v1/builds/{Name}/variants` (~10 KB), `GET /v1/tierlist/duo?duoType=BOTTOM_UTILITY&…`
  (~680 KB, Bot-Duo-Tiers — exklusiver Datensatz, den op.gg so nicht liefert).
- **Native Payloads sind REICHER als der Parse-Scraper:** `builds/{Name}` liefert zusätzlich
  `startItems` (`[{"startItems":[1056,2003],…}]`) und `runes`
  (`primaryRuneId/secondaryRuneId/perksStat1…`) — der Parse-Normalisierer setzt heute
  `runePages: []`, `starter: []` (§3.1-Lücke). Ein Direktbau würde diese Lücken gratis schließen.
- **ToS wörtlich bestätigt** (`https://dpm.lol/tos`, Stand 28.04.2025, Limitations):
  *"Automated queries, including scraping and crawling, are strictly prohibited unless express
  written permission is granted by DPMLOL owner."* + Premium-Klausel gegen Zahlungsumgehung.
  `robots.txt` erlaubt nur SEO-/AI-Indexer, blockt Scraper-UAs (`Bytespider`, `Diffbot` → `Disallow: /`).
- **Urteil unverändert:** nicht bauen ohne schriftliche Erlaubnis (§9.2). Aber: falls Michels
  Anfrage positiv beschieden wird, entfallen alle technischen Unbekannten — Resolver (`patch` auf
  `major.minor` kürzen, `lane` mappen, DDragon-Slug), Shared-`http()`-Client, direktes
  Durchreichen an die bestehenden `dpm_tier_list`/`dpm_build_normalize`-Normalisierer, 12-h-TTL,
  bei 403 → Parse.bot-Fallback oder `[Offline-Cache]`. Details im Spur-Protokoll
  (`agent://DpmKeyless-2` §5, 3-Schritt-Sketch).

### 10.2 Mobalytics-GQL: exakte Query-Verträge (Ergänzung zu §3.2/§8.1)

Spur C bestätigt §8.1 live-unabhängig und liefert die fehlenden Details für den Neuschrieb:

- Build-Query heißt `LolChampionWidgetDynamicQuery`, Vars
  `{"champion":"ahri","role":"MID","rank":"EmeraldPlus","gameMode":"SUMMONER_RIFT"}` —
  `rank`-Enum (`EmeraldPlus/DiamondPlus/PlatinumPlus/All/…`) mappt direkt auf Companion-Tiers,
  `gameMode` kennt `SUMMONER_RIFT/ARAM/ARENA` (kein Mayhem — dort weiter op.gg-Fallback).
  Antwort-Sample (Ahri): `spells [4,12]`, 18er-`skillOrder` (1=Q…4=R, exakt `skill_letter`),
  `skillMaxOrder [1,2,3]`, `items`-Typen `Starter/Early/Core/FullBuild/Situational` mit Riot-IDs,
  `perks.IDs` (9 Zahlen), `stats {wins, matchCount}` → WR = wins/matchCount,
  dazu `stats.tier` + `winRateHistory/pickRateHistory/banRateHistory` (letzter `value`/100).
- Tier-Query liefert `championsList.champions[].id` (**native Riot-ID**, kein Slug-Lookup),
  `roles[]`, `roleData[{role, champion.stats.tier, currentStats{winRate,pickRate,banRate,totalMatchCount}}]`
  → `games = totalMatchCount`, `rank` per (Tier, WR)-Sortierung. Besser als Parse (`null`/0).
- Boot-Erkennung: GQL typisiert Boots nicht separat — aus `Core`/`Early` gegen feste Boot-ID-Liste
  filtern (`[1001,3006,3009,3020,3047,3111,3117,3158]`). `slugs` akzeptieren `monkeyking` UND
  `wukong` (beide resolvieren). Pfad-Mapping-Tabelle Unified-Schema ↔ GQL-Pfad + Rust-Sketch
  (`mobalytics_gql_post`) im Spur-Protokoll (`agent://MobaKeyless` §§4/7).
- Latenz-Spuren: 235 ms (Spur C neu) vs. < 180 ms (§3.2) — gleiche Größenordnung, kein Widerspruch.

### 10.3 League of Graphs: Beweis-Anhang (Bestätigung von §3.3)

Spur D zertifiziert die Abwesenheit mit 7 Sonden (je mit `cf-ray`-Beleg): alle Seiten-/API-Pfade
→ 403 Turnstile-Challenge (Browser-UA ändert nichts — JA3/JA4-Fingerprint), `api.`/`data.`-Subdomains
NXDOMAIN, Schwester `porofessor.gg` identisch verriegelt. `robots.txt` verbietet `/*captcha.php`,
`/api/*`, `/*search/*`, alle Rang-Suffixe sowie AI-/Crawler-UAs (Anthropic, ChatGPT, DeepSeek,
Bytespider u. a.). Abdeckungsmatrix (10 Felder): **jedes LoG-Feld ist in op.gg enthalten**,
bei `games` (LoG: 0), Region (13 Buckets), Elo (8 Buckets), Rank-Deltas und Queues (SR/ARAM/Arena)
ist op.gg überlegen. Urteil §3.3 steht: kein Bau, Parse.bot-Pfad für Key-Besitzer behalten,
Keyless-Fallback op.gg (bereits Default).

### 10.4 Neu: Lolalytics als ungenutzter Kandidat (noch UNVERIFIZIERT)

Spur E rankt **Lolalytics auf Platz 1** der alternativen Keyless-Quellen (Builds/Skills/Runen/Items,
Matchups, patchgenaue Tier-Listen, stabile öffentliche Web-JSONs) — im Handoff bisher nur als
„2026-07-11 entfernt" (D-07) erwähnt. Das ist die einzige echte Lücke der §§0–9: **keine Spur hat
je Lolalytics-Endpunkte live sondiert.** Auftrag an einen Folgelauf (nicht an den Mobalytics-Bau):
gleiche Sonden-Methodik wie Spur D (UA-Matrix, WAF-, ToS-, ID-Vertrags-Check) auf `lolalytics.com`
anwenden; erst bei sauberem Befund als dritte keyless Quelle neben op.gg/Mobalytics-GQL einplanen.
Bis dahin gilt D-07 unverändert. Danach in der Rangfolge: deeplol-Ausbau (Tier-Liste, bereits
teilintegriert), probuildstats (Pro-Builds, kein Tier-Ersatz), Riot-API (keine Aggregationen).

### 10.5 Replikations-Schablone + Tier-/Positions-Mappings (Ergänzung zu §2)

Spur A/F liefern als Copy-Paste-Basis für jeden künftigen Keyless-Provider (Rust-Sketch im
Spur-Protokoll `agent://OpGgBlitzDeep` §5): `newprovider_pos`/`_back` (ADC↔BOT u. a.),
`tier`-Degradation (unbekannt → `emerald_plus`, Master+ → höchstes unterstütztes Bucket),
Slug-Kandidaten-Loop (`monkeyking→[monkeyking,wukong]`, `renataglasc→[renata,renataglasc]`),
`distinct_item_builds`-Wiederverwendung für Core-Permutationen, `approved_image_url`-Filter
(nur IDs weitergeben, **kein neuer CSP-Host**). Kritische Provider-Quirks dokumentiert:
Blitz-`build_tier=Standard` ist Build-Qualität, kein Rang (Rang-Param → 400); deeplol hängt am
KR-Datensatz und patcht nach — Top-2-`game_version_candidates` aus DDragon mit Fallback;
op.gg-Mayhem → ARAM-Fallback mit `"fallbackMode":"ARAM"`; Arena grundsätzlich ohne `tier`-Param
und mit GLOBAL-Fallback. 10-Punkte-Checkliste (Normalisierer-Reinheit, `assert_rec`-Konformität,
Leer-Array-Resilienz, Stale-Fallback, Patch-Skew) in `agent://ProviderPattern-2` §5.

### 10.6 Infra-Leitplanken: TTL-Staffel, Retry-Etikette, UX-Touchpoints (Ergänzung zu §3.4/§5.3)

- TTL-Vorschlag Spur E (konsistent mit §3.4, hier mit Stale-Aufbewahrung): Builds 12 h frisch /
  7 d stale; SR-Tiers 6 h / 48 h; statische Assets 7 d / 30 d; ProBuilds 1 h / 24 h. Parse-Quellen
  weiter 12 h (Credits). **429 → `Retry-After` beachten (min. 15 s), 401/403 → null Retries**
  (WAF-Schutz), 5xx/Timeout → max. 2 Retries (400/900 ms). Credit-Pfade: strikt kein Auto-Retry,
  nur expliziter Nutzer-Klick (`loadRecommendations`).
- UX nach Mobalytics-Cutover (§5.3 bestätigt, Touchpoints mit Zeilen): Provider bleiben
  **selektierbar** (kein Grey-out), Fehlerkarte mit Ein-Klick-Fallback auf op.gg; `tierSource()`
  default `opgg` (`ui/main.js:1488`), ARAM/Arena erzwingen op.gg; `#parsebot-card`
  (`ui/index.html:968`) + `settings.parsebot.*`-Texte (×4 Sprachen, Guard
  `feature-regressions.test.mjs:1076`) auf dpm/LoG umtexten; `SECRET_STORAGE_KEYS`
  (`storage.rs:704`) und Key-Erhalt bei Replace-Import unverändert lassen.
- Kein Pool-Key im Binary (`strings`-extrahierbar, 200 Credits global in Minuten verbrannt,
  Riot-/Parse-ToS-Verstoß), keine Frontend-Token-Wiederverwendung, Riot-Dev-Key (24-h-Verfall,
  nur Rohdaten) kein Meta-Ersatz — alle drei Sackgassen aus §8.2/§9.3 erneut und unabhängig bestätigt.

## 11. Addendum 2026-09-06 (Runde 4) — Loop-Neudurchlauf, 5+1 frische Scout-Spuren

Fünf Lanes lieferten (§§0–10 erneut bestätigt); die sechste (Lolalytics-Erstsonde) starb zweimal an
Provider-Quota-429 — sie bleibt offen (siehe §11.6). Volltexte: `agent://ContractTemplate` ·
`agent://DpmMatchups` · `agent://MobaModes` · `agent://LogValue` · `agent://ParityGaps`.

### 11.1 dpm.lol: ungenutzte Datenschätze + schärfste WAF-/Vertrags-Kartierung bisher

- **Neuendeckte Endpunkte:** `GET /v1/builds/{Name}/pro` (Competitive-/Pro-Builds mit Item-Timings
  und Match-IDs; `lane` required, `timeframe` VERBOTEN → sonst 422 `property timeframe should not
  exist`), `GET /v1/leaderboards/soloq?platform=euw1&page=1`,
  `GET /v1/leaderboards/champions/{Name}?page=1`. `duoType`-Enum wörtlich (10 Werte):
  `BOTTOM_UTILITY, JUNGLE_MIDDLE, TOP_JUNGLE, JUNGLE_UTILITY, TOP_MIDDLE, TOP_BOTTOM, TOP_UTILITY,
  MIDDLE_BOTTOM, MIDDLE_UTILITY, JUNGLE_BOTTOM` (422-Message zitiert alle zehn).
- **WAF-Matrix (8 UAs, mit cf-ray-Belegen):** `Python-urllib`, `curl`, `Wget`, Kurz-`Mozilla/5.0`
  und sogar `Googlebot/2.1` → 403 am Edge; `Firefox 128`, `Chrome 126` **und ein ehrlicher
  Custom-UA `LoLCompanion/1.0.0 (Tauri)`** → durch bis NestJS (422/200). D. h. kein JS-Challenge
  auf `/v1/` nötig — aber Edge-Policy jederzeit umschaltbar (§10.1-Flattern bestätigt).
- **Matchup-Mehrwert vs. op.gg-Synergien (Lücke präzise):** op.gg liefert nur Botlane-Duos (Top/Mid
  oft leeres Array), Roh-WR ohne Baseline-`delta`, nur direkte Lane-Counter. dpm dagegen:
  `enemyMatchups` (alle 5 Positionen, direkte Lane mit `winrate/count/firstToHitLevel2/csDiffAt15/
  goldDiffAt15/xpDiffAt15`), `allyMatchups` (alle 5 Positionen mit `delta` = Uplift über Basis-WR),
  `/tierlist/duo` (13.000+ Paare), `winrateOverTime` (5-min-Buckets), `*OverDays`-Kurven,
  `championStats` (16 Kampf-/Ökonomie-Mittel: KDA, Dmg-Splits, KP, CS/Min, Vision/Min, SoloKills,
  FirstBloodRate …). `/variants` bindet 9-Perk-Runenseiten 1:1 an 2-Item-Spikes (füllt `runePages`!)
  plus `startItems` (füllt `starter!`). Rust-Sketch (Varianten→perks/starter) im Spur-Protokoll
  (`agent://DpmMatchups` §7).
- **Legal unverändert:** ToS §2 wörtlich + franz. Recht (§10.1). Neu: Parse.bot schirmt ab
  (Haftung/Wartung beim Proxy) — Vorschlag der Spur: **Parse.bot-Maintainer bitten, native
  `startItems`+`variants` durchzureichen** (kleinster legaler Weg zu vollen dpm-Runen/Startern).
- Urteil §10.1 steht; die **Erlaubnis-Anfrage (§9.2) gewinnt an Gewicht**: dpm ist der reichste
  Datensatz aller untersuchten Provider.

### 11.2 Mobalytics-GQL: Endpunkt-Korrektur, Arena-Tiers, Kanten-Verhalten, UA-Warnung

- **Host-Präzisierung:** Spur C neu misst `https://widget.mobalytics.gg/lol/graphql/v1/query` als
  primär (200 konsistent), `extwidget`-Host aus §8.1 bleibt als Zweitweg gültig — **beide in den
  Code** (Primär + Fallback), plus statisch `…/league/gql/static/v1`. CDN `cdn.mobalytics.gg`
  (nur Assets — nicht anfassen, CSP-Regel §3.4).
- **Neu: `buildType: MOST_POPULAR`-Filter**, `augmentOptions { augments { id pickRate } }` im Build
  (Arena-Augments nativ!), **eigene Arena-Tier-Query** `arenaChampionsList` (172 Champs, `tier`,
  `winRate/pickRate/banRate/firstPlaceRate/avgPlacement/totalMatches`).
  ARAM-Builds voll (`gameMode: ARAM`, `role: null`, Spells `[4,32]`, Starter `[3802,2031]`);
  ARAM-Tier nur partiell (SR-Rollen als `roleData`-Default — weiter op.gg für ARAM-Tiers).
  Rank-Enums verifiziert: `All/Gold/PlatinumPlus/EmeraldPlus/DiamondPlus/MasterPlus/GrandMaster
  (groß-M!)/Challenger/Diamond2Plus/Iron/Bronze/Silver`; Arena: `All/Wood/Bronze/Silver/Gold/
  Gladiator`. Latenz 160–210 ms, Tier-Sweep 174 ms / 46,5 KB.
- **Kanten-Tabelle (gegenprüft):** unbekannter Slug → 200 + `BAD_REQUEST` + `champion: null`;
  Off-Role ohne Daten → 200 + `build/stats: null` (kein Error); Rolle weggelassen → Auto-Primärrolle;
  Slug-Case egal; ungültiges Enum → 400 `GRAPHQL_VALIDATION_FAILED`. Normalisierer auf
  `null`-Builds abhärten (nicht nur auf leere Arrays).
- **UA-Warnung (wichtig, korrigiert §10-Praxis):** Chrome-UA-Spoofing OHNE passenden TLS-Fingerprint
  kann 403 triggern; `reqwest`-Default oder `Origin/Referer: https://mobalytics.gg` → 200 stabil.
  Implementierung: **kein Chrome-Spoof auf GQL**, Default-UA + Origin-Header (§5.2-`post_gql`
  entsprechend bauen). Auth: keine (CORS spiegelt Origin, `Allow-Credentials: true`).
- Wiring-Sketch inkl. Modus-Entkopplung (`is_mode` nicht mehr hart auf op.gg; `arena_tier_list`;
  Cache-Keys `rec:mobalytics:…` 12 h / `tier:mobalytics:…` 6 h) im Spur-Protokoll
  (`agent://MobaModes` §7).

### 11.3 LoG/Porofessor: ein Einzeiler-Fix + Porofessor-Sonden (Urteil §3.3/§10.3 steht)

- **`kda` steckt bereits im op.gg-Payload** (`positions[].stats.kda`, `average_stats.kda`) —
  Einzeiler im Neuschrieb: `"kda": stats["kda"].as_f64()` in `normalized_tier_entry`
  (`recommendations.rs:1300–1312).` Damit ist das letzte vermeintliche LoG-Alleinstellungsmerkmal weg.
- Porofessor-Sonden (Browsers-/Plain-/Library-UA): `…/live/…` → 403-Challenge bzw. 200-mit-
  Platzhalter-Shell (`x-is-bot: bot`), `live-partial` → 403/500, Profil → 403/404. ToS
  (`porofessor.gg/terms-of-use`, Limitations) + `robots.txt` (u. a. `/*/live/*`, `/api/*`,
  alle Rang-Suffixe, AI-Crawler-Blockliste) wörtlich im Spur-Protokoll (`agent://LogValue` §2).

### 11.4 Tier-Testvertrag + Hüllenschema (Ergänzung zu §2, verbindlich für §5.2-Tests)

Spur A liefert die exakten Invarianten (mit Zeilen): Envelope
`{source, queue, position (null bei ALL/nicht-SR), patch, updated, champions[]}`;
Eintrag `{championId i64>0, tier∈{S..D}, winRate∈[0,1]|null, pickRate|null, games≥0, rank≥1,
position|null, opt. banRate/score/kda}`; Sortierung Tier→Rank→WR (`normalized_tier_rank`,
`sort_tier_entries`); Dedup (`average_stats` / `best_by_champ` via `lanesPickrate`;
`is_rip`-Drop); **leerer Filter → `Err("keine Tier-Daten für diesen Filter")`, nie `[]`**.
Fixtures: `src-tauri/src/fixtures/` enthält nur 6 Build-Fixtures — **Tier-Tests betten
`json!`-Fixtures inline ein** (Muster `recommendations.rs:3026`); neue GQL-Tier-Fixture als
Rohantwort sichern (§5.1 Punkt 4 gilt). Live-Tests `#[ignore]`-annotiert
(Muster `recommendations.rs:3172`). 10-Punkte-Checkliste + Fetch-Sketch (Cache-Key
`tier-list:{src}:{queue}:{tier}:{reg}`, 4xx-Abbruch, `stale:true`-Fallback) im Spur-Protokoll
(`agent://ContractTemplate` §§3–5). Parse-Cache-Keys der drei Tier-Arme:
`parse:dpm:list:{b}`, `parse:moba:tiers:{lvl}`, `parse:log:stats`.

### 11.5 Lücken-Roadmap P0–P2 (neu: Reihenfolge über den Mobalytics-Bau hinaus)

Spur E fand 8 Lücken mit Nutzerwert (Kurzfassung): Synergien op.gg-only 5/5 · Tier-Keyless-only-op.gg
+ **kein Auto-Fallback aufs Fehlerkarten** 5/5 · Modi-Provider-Lockout + Blitz-Svelte-Fragilität
(WR/PR hardcoded `0.0`, `mayhem.rs:397`) 4/5 · ProBuilds-Apollo-SSR 4/5 · Trends-RSC-Regex 3/5 ·
Per-Matchup-Builds fehlen (`vs_champion_id`-Param fehlt) 5/5 · Duo-Tiers fehlen 3,5/5 ·
Provider-Dropdown ohne Key = tote Seite 4/5. **P0 sofort (keine Daten-Abhängigkeit): UI-Fallback-Kette
in `ui/main.js`** (Fehler → Toast + Auto-Rückfall op.gg) — schützt vor JEDEM Provider-Ausfall und
ist vom Mobalytics-Bau entkoppelt. P1: Mobalytics-GQL-Tier (§11.2) + ARAM/Arena-Entkopplung;
P2: Matchup-Builds/Duo-Tiers/Trends (brauchen dpm-Erlaubnis oder Lolalytics-Verifikation).
Details + Closability-Matrix im Spur-Protokoll (`agent://ParityGaps` §§3–4) — dortige
Lolalytics-Zusagen sind **[INFERENCE, unverifiziert]** bis §11.6 erledigt ist.

### 11.6 Offen: Lolalytics-Erstsonde (2× an Provider-Quota-429 gescheitert)

Kein Verschulden der Spur (Infra-Limit, Reset ~80 min). Nächster Loop-Durchlauf zuerst:
`lolalytics.com`-Sonde (Homepage + Build-/Tier-/Matchup-JSON-Routen + `robots.txt` + ToS) mit
UA-Matrix, ID-Vertrags-Check (IDs vs. Namen) und Abdeckung gegen §11.4-Schema — entscheidet, ob
die §11.5-Lolalytics-Pfade real sind oder gestrichen werden.

## 12. Addendum 2026-09-06 (Runde 5) — Subagent-Totalausfall, Lolalytics-Salvage durch Orchestrator

Alle 6 disponierten Lanes (Lolalytics-Sonde, Mobalytics-Re-Verifikation, dpm-Erlaubnis-Texte,
op.gg-Offiziell, P0-Fallback-Spec, Blitz/Deeplol-Ausbau) starben binnen 3 s an derselben
Provider-Quota-429 (`gemini-3.8-flash`, Cooldown ~80 min) — kein Befund, reiner Infra-Ausfall,
kein Aufgabenverschulden. Die 6 Spur-Verträge liegen unten (§12.3) und können im nächsten
Loop-Durchlauf wörtlich neu disponiert werden. Gerettet wurde die Lolalytics-Erstsonde per
direkten Orchestrator-Reads (read-only, keine Subagents nötig) — §12.2 ist damit die erste
verifizierte Lolalytics-Aussage des Handoffs (ersetzt den [INFERENCE]-Vorbehalt aus §11.5
für die Grundaussagen, nicht für JSON-Details).

### 12.1 Lolalytics-Befund (live, 2026-09-06, Patch 16.17)

- **Erreichbarkeit:** Homepage, `/lol/tierlist/`, `/lol/ahri/build/` liefern ohne JS-Challenge
  lesbare Inhalte an neutrale Reader-Clients — **kein Cloudflare-403 wie bei LoG** (§10.3/§11.3).
  Stichprobe Emerald+: 22.735.692 Champions analysiert (Homepage), 22.788.910 (Build-Seite).
- **`robots.txt` (`https://lolalytics.com/robots.txt`, Cloudflare-managed, EU-Art.-4-Vorbehalt):**
  `User-agent: * → Allow: /` (generelles Crawling erlaubt), `ai-train=no, use=reference`;
  geblockt nur benannte AI-/Scraper-Bots (`Amazonbot, Applebot-Extended, Bytespider, CCBot,
  ClaudeBot, Google-Extended, GPTBot, meta-externalagent` + `AmazonAdBot` mit `Crawl-delay: 1`).
  **Kein Totalverbot wie dpm/LoG** — freundlichste ToS-Lage aller untersuchten Aggregatoren.
  [INFERENCE: kein ToS-Volltext geprüft — vor Implementierung `/terms` öffnen.]
- **Routen (alle SSR, kein JSON-Endpunkt bisher gefunden):** `/lol/tierlist/?lane=top|jungle|
  middle|bottom|support`, `/lol/tierlist/aram/`, `/lol/tierlist/arena/`,
  `/lol/{slug}/build/` (Slugs klein-konkateniert: `aurelionsol, chogath, drmundo, jarvaniv,
  khazix, kogmaw, masteryi, missfortune, tahmkench, twistedfate, xinzhao, wukong` —
  **Achtung `wukong`, nicht `monkeyking`**), `/lol/{slug}/counters/`,
  `/lol/{slug}/leaderboard/`. Schwestern: `pros.lol` (Pro-Builds), `xdx.gg` (Profile) —
  künftige Sonden-Kandidaten.
- **Tier-Tabelle (SSR, pro Zeile):** Rank, Name, Tier (**inkl. `S+`** — feiner als
  Companion-S/A/B/C/D! Mapping-Entscheid nötig: S+→S oder Schema-Erweiterung),
  Lane-% , WR+Delta, Pick, Ban, PBI-Index, Games + Best-Player-Spalten (Rank/WR/Games/Delta/Elo).
  Beispiel: Syndra S+ Mid 52.10% (+1.60) 195.035 Spiele; Jinx S+ Bot 54.23% 396.486 Spiele.
- **Build-Seite (Ahri):** WR 52.65% Rank 10/100 Grade `S-` (Minus-Grades beachten!),
  Counter (`Azir/Galio/Akali`) + Countered-by (`Qiyana/Vex/Akshan`), Leaderboard
  (Top-588, Ø Grandmaster), Objective-/Soul-Statistiken. Runen-/Item-Details liegen unter
  den gelesenen Ausschnitten (Text-Extraktion schneidet Tabellen ab) — **nächster Schritt:
  Roh-HTML auf `data-*`-IDs und eingebettete JSON-Blobs prüfen** (IDs-vs-Namen-Vertrag
  entscheidet über Bauaufwand: Riot-IDs → billig, Namen → Lookup).
- **Vorläufiges Urteil:** vielversprechendster neuer Kandidat (erreichbar, erlaubend,
  SR+ARAM+Arena-Tiers, Counter, Leaderboards, Pro-Schwester) — aber bis zum ID-Vertrag
  und einem live-normalisierten Fixture kein Bau. Direkter Eingabe-Test fürs Modell:
  `GET https://lolalytics.com/lol/ahri/build/` cachen, nach numerischen Item-/Rune-IDs
  im HTML suchen; parallel `?lane=`-Matrix der Tierliste auf Stabilität prüfen.

### 12.3 Warteschlange für den nächsten Loop-Durchlauf (6 Spur-Verträge, wörtlich disponierbar)

1. **Lolalytics-Vertiefung:** Roh-HTML-ID-Vertrag + Counter-/Leaderboard-/pros.lol-Sonde
   (Ziele: `recommendations.rs:1–60`, `DECISIONS.md` D-07, `README.md` + live).
2. **Mobalytics-Re-Verifikation:** Host-Tabelle + Kanten-Matrix + Header-Empfehlung
   (Ziele: `parsebot.rs` Mobalytics-Normalisierer, `recommendations.rs` Mobalytics-Arm + live).
3. **dpm-Erlaubnis-Artefakte:** Kontaktkanäle + ToS-Zitat + Entwurfs-Mail EN/DE + Parse.bot-
   Field-Forward-Request (Ziele: `parsebot.rs` dpm-Normalisierer, `README.md` + live).
4. **op.gg-Offiziell:** MCP-Surface (Tools, Formate, Namen-vs-IDs) + Crawling-Etikette-Zitate
   (Ziele: `recommendations.rs` op.gg-Funktionen, `DECISIONS.md` D-07 + live).
5. **P0-Fallback-Spec:** Build-fertige Spec der UI-Fallback-Kette (§11.5-P0) mit allen
   Funktions-/DOM-/Storage-/i18n-Touchpoints + Testplan (Ziele: `ui/main.js`, `ui/index.html`,
   `ui/i18n.js`).
6. **Blitz/Deeplol-Ausbau:** Tier-/ARAM-/Matchup-Headroom beider APIs, sortiert
   (Ziele: `recommendations.rs` Blitz-/Deeplol-Funktionen, `mayhem.rs` + live).

## 13. Addendum 2026-09-06 (Runde 6) — 5 Lanes geliefert, Blitz/Deeplol-Salvage durch Orchestrator

Quota erholt: 5/6 Lanes lieferten Vollbefunde (`agent://LolalyticsDeep` ·
`agent://MobalyticsRecheck` · `agent://DpmOutreach-2` · `agent://OpGgOfficial-2` ·
`agent://FallbackSpec-2`). Nur `BlitzDeeplolPlus-2` + Retry starben erneut an 429 —
dafür Orchestrator-Spot-Checks (§13.5). Kernkorrekturen gegenüber §§0–12 stehen bei
§13.2 (Host) und §13.3 (Widerspruch).

### 13.1 Lolalytics: ID-Vertrag geklärt — bauwürdig als 4. Free-Provider + Keyless-Tierquelle

- **IDs:** Items/Runen/Spells **numerisch** direkt im SSR-HTML (`item64/{ID}.webp`,
  `rune68/{ID}.webp` + `statmod32/`-Shards, `spell64/{ID}.webp`, zusätzlich
  `data-id="{ID}"`-Attribute; Spot-Checks kanonisch: 4=Flash, 14=Ignite, 8214=Aery).
  **Champions nur Slug** (`champ140/ahri.webp`, `/lol/wukong/build/` — kein `championId`
  im HTML → eigene Slug→ID-Tabelle aus Data Dragon nötig, Aliase: `wukong`≠`MonkeyKing`,
  Apostroph-Fälle). Skills Slug+Buchstabe (`skill68/ahri_q.webp`, 15-Zellen-Level-Grid
  mit `bg-[#3a7e93]`-Markierung). Tier-Grades nur Strings (`S+/S/S-/A…` → Ordinaltabelle
  nötig, kein Score).
- **Abdeckung:** `/build/` voll (Runen/Spells/Skills/Items + WR/Games), `/counters/` voll
  (pro Gegner WR-vs/All-WR/Δ/games, min. 100 Spiele), `/leaderboard/` voll
  (regionfilterbar `?region=`), `?lane=`-Tierliste stabil (kanonisch, SSR, gleiche Spalten),
  `pros.lol` nur verlinkt (kein eingebettetesDatum → eigene Sonde nötig).
- **Recht:** **keine ToS-Seite** (`/terms/` → 404). Operativ: `robots.txt`-Content-Signale
  `search=yes, ai-train=no, use=reference` + `Allow: /` — Referenz-Nutzung (exakt
  Companions Use-Case) explizit erlaubt, AI-Training verboten; UA darf nicht
  `ClaudeBot/GPTBot/…` lauten (namentlich geblockt). `Crawl-delay: 1` als Höflichkeitsnorm.
  D-07-Entfernung (2026-07-11) ohne dokumentierten Grund — Git-Archäologie empfohlen, live
  kein Block gefunden. Normalizer-Sketch (Regex- statt JSON-Parsing, 1-h-TTL wie
  op.gg/blitz/deeplol) im Spur-Protokoll.
- **Urteil:** bauwürdig als 4. `provider`-Wert + zusätzlicher `source`-Wert für
  `fetch_tier_list` (Lane-Tiers ohne Key!). Kein Ersatz für Parse-dpm/Moba-Builds bei
  Pro-Builds.

### 13.2 Mobalytics: HOST-KORREKTUR — nur `extwidget` lebt, Token-Deko, Verdrahtungs-Sketch

- **Achtung, korrigiert §8.1/§10.2/§11.2:** `widget.mobalytics.gg/…` und
  `mobalytics.gg/api/…` → **403 Cloudflare-Challenge unter JEDER Header-Kombi**
  (Dead Ends). Einzig lebensfähig: **`POST https://extwidget.mobalytics.gg/lol-gql`**
  (200, CORS `*`, 33–180 ms warm). **Kein Auth erzwungen** (ohne Header = bogus Bearer =
  echter Widget-Token → identische 200er). Minimale Header: `Content-Type/Accept:
  application/json` — **kein UA-Spoof** (§11.2 bestätigt und verschärft).
- Live-Ahri (16.17, MID, S): `spells [4,12]`, 18er-`skillOrder`, 9 `perks.IDs`,
  Bucket-Items (`Starter/Early/Core/FullBuild/Situational/FirstCore` — kein `boots`-Bucket
  → **Boots per DDragon-ID-Liste aus Core/Early filtern**). Tier-Liste: `id` = Riot-ID
  direkt (103/157 verifiziert — **kein Slug-Lookup**), `LolChampionELO ∈ {ALL,HIGH,LOW,
  ARAM}`, `role`-Filter → 422 (**clientseitig über `roleData[]` filtern**),
  `champion.slug` im Bulk leer. Kanten: unbekannt → 200+`BAD_REQUEST`+null; Off-Role →
  200 mit Tier D; Rolle null → Auto-Primär; falsches Enum → 422. ARAM/ARENA-Builds
  funktionieren (`[4,32]`, role null); **Arena-Patch separat (16.9 vs. 16.17)** und
  `spells: null` (Augments via `augmentOptions`). Offen [INFERENCE]: `tier`-Buchstabe
  auf `LolChampionsListItem`-Ebene im Bulk (eine Follow-up-Query vor Bau).
- 7-Schritt-Verdrahtung (Transport ohne `parsebot_key()`, 12-h-Cache aus Höflichkeit
  behalten, Bucket-Remap, `GameMode`-Param neu auffädeln, keine CSP-Hosts) im
  Spur-Protokoll (`agent://MobalyticsRecheck` §6). **Dies ist die reifste Bauvorlage
  des gesamten Handoffs.**

### 13.3 dpm-Erlaubnis: versandfertiges Paket + ein Widerspruch

- Kanäle verifiziert: `contact@dpm.lol` (CF-decodiert), `dpm.lol/contact`, Discord
  `discord.gg/VaSgg4eEpN`, X `@dpmlol`; Parse-Seite: `alex@parse.bot`,
  Marketplace-Listing + **`revise_api`-Mechanismus** (`POST
  /dispatch/tasks/{id}/revise`, `contributes_to_marketplace:true` = gratis für alle).
  ToS-Zitat + franz. Recht erneut belegt. **Drei Entwürfe liegen im Spur-Protokoll
  (`agent://DpmOutreach-2` §3): Erlaubnis-Mail EN + DE (Parse.bot-Wrapper, 1–4
  Calls/Tag, Attribution, nur lokal gespeichert) + revise-Request (starterItems +
  komplette Runenseite).** YES→Stubs (`runePages:[]`/`starter:[]`) fallen;
  YES-ohne-revise→legal nutzbar wie heute codiert; NO→nichts ändert sich.
- **Widerspruch zu §11.1 offenlegen:** Diese Spur behauptet, dpm habe „keine nativen
  Matchup/Duo-Felder" — Runde 4 maß live `enemyMatchups/allyMatchups//tierlist/duo`.
  Wahrscheinlich: Parse-Scraper (nicht dpm-nativ) kennt sie nicht. Konsequenz: Entwürfe
  ggf. um Matchup-/Duo-Scope erweitern; vor Versand §11.1 gegen aktuelles
  Parse-Antwortschema rückprüfen.

### 13.4 op.gg-MCP: Fallback für Fragilität, nicht für D-07

- `https://mcp-api.op.gg/mcp` (Streamable HTTP, **kein Key**, MIT-Client): Tools
  `lol_get_champion_analysis` (Builds/Synergien/`weakCounters`), `…_synergies`,
  `…_matchup_guide`, `…_lane_meta_champions` (**CSV-Default!**), Metadata-CSV als
  ID-Brücke. Passt auf: Trends-RSC-Scrape (fragilste Stelle, aber Tool evtl. nur
  Snapshot — **Live-Verifikation nötig**) und Synergien (starker Kandidat).
  **Schließt dpm/Moba/LoG NICHT** (nur op.gg-Zahlen). Fallen: Item-/Champ-Felder
  evtl. **Namen statt IDs** (D-07-Falle, unverifiziert), kein Output-Schema pro Tool.
- Recht: **FAQ (Dez 2025) erlaubt** nicht-kommerzielles Crawling mit Attribution,
  **ToU (Aug 2026) verbietet** Scraping/automatisierte Skripte — ToU sticht, Grauzone
  bleibt für ALLE op.gg-Zugänge (inkl. MCP) gleich. `robots.txt`: `Allow: /`.
- Urteil pro Interface im Spur-Protokoll (`agent://OpGgOfficial-2` §4).

### 13.5 Salvage Blitz/Deeplol (Orchestrator, Lane 2× quota-tot — volle Matrix weiter offen)

- **Blitz live 200:** `champion_builds_tags` (Ahri/MID) mit `itemsAfterCore`-Struktur
  (Core→1/2/3-Folge-Items mit games/WR) — Shape-Bestätigung für künftige
  Normalisierer-Arbeit.
- **Deeplol live 200 (16.17, Emerald+):** zusätzlich zu Builds (`build_lst` mit
  `main_build[0]`=Tree-ID-Skip, `start_item`, `boots.item`, `skill.detail`) ein
  **`match_up.strong_against`-Datensatz (numerische `enemy_champion_id` + WR/games)** —
  keyless Counter-Datenquelle, bislang ungenutzt. Patch via `versions.json` (16.17.1).
- Offen für Folgelauf: Tierlisten? ARAM? Trends? (je Anbieter), Rate-Limits.

### 13.6 P0-Fallback-Spec liegt vor (noch nicht in §13 verdichtet — Leseauftrag)

`agent://FallbackSpec-2` liefert die build-fertige Spec (Kette Wunschquelle→op.gg→
Fehlerkarte, `usedProvider`-Lokalität ohne Settings-Clobbering, Toast-Entscheid,
4 neue i18n-Keys ×4 Sprachen, mock-`scenarioFailures`-Erweiterung auf Args-Basis,
3+1 Playwright-Tests, 8–12 h Schätzung). Vor Implementierung dort lesen —
Größe sprengt dieses Addendum.

## 14. Addendum 2026-09-06 (Runde 7) — 6/6 Lanes Quota-tot, Orchestrator-Salvage löst Kernfragen

Alle 6 Lanes starben an derselben 429-Cooldown (~4 h). Salvage per Direkt-Reads +
`ctx_execute`-GQL-POSTs (alle live verifiziert, keine Subagents nötig). Größter Treffer:
**§13.2-[INFERENCE] entschieden** (§14.1).

### 14.1 Mobalytics-Tier-Follow-up ENTSCHIEDEN: `roleData`-Tier ist echt, Top-Level-`tier` existiert nicht

- `champions { id tier … }` → **422** `Cannot query field "tier" on type
  "LolChampionsListItem"` (`GRAPHQL_VALIDATION_FAILED`) — ins Schema meißeln, nie so bauen.
- `champions { id roles roleData { role champion { stats { tier } } currentStats
  { winRate pickRate totalMatchCount } } }` (`elo: ALL`) → **200, 173 Champions,
  329 Role-Rows, NULL-Tier 0**, Verteilung S17/A61/B72/C48/D131. Samples:
  Annie `MID:C:50.43 / SUPPORT:C:50.29`, Olaf `TOP:C / JUNGLE:D`, Twisted Fate
  `MID:B / TOP:D / SUPPORT:D`. **Finale Normalizer-Regel:** Tier je Rolle aus
  `roleData[].champion.stats.tier`, Zahlen aus `currentStats`, `id` = Riot-ID —
  kein Slug-Lookup, keine Fallback-Query, kein `dpm_tier_letter`-Derivat nötig.

### 14.2 Lolalytics-Slugs: `wukong` arbeitet, Template stabil

- `/lol/wukong/build/` → 200, Seite tituliert „for jungle Wukong" (serverseitige
  Rollenauflösung ohne Lane-Param), Grade S, Rank 3/79 Jungle, WR 53.47% —
  **identische Shell wie Ahri** (Objective-Tabellen, Leaderboard, Resources-Block) →
  ein Parser bedient alle Champions. Volle Slug-Roster-Extraktion weiter offen
  (Tierlisten-Hrefs aber als Quelle bestätigt).

### 14.3 Blitz-Rollenermittlung live belegt

- `champion_postmatch_stats` (Ahri, EMERALD+): MIDDLE 167.537 (95,3%,
  `is_most_popular_role:true`), TOP 4.318, BOTTOM 2.096, UTILITY 2.096,
  JUNGLE 94 + `ALL`-Zeile; `meta.generated_at`-Timestamp. AUTO-Rollen-Mechanik
  damit live bestätigt (funktionsfähig, kein Umbau nötig).

### 14.4 Deeplol: `tier=All` liefert ARAM-Bucket + Tier/Rank-Payload

- `tier=All` (statt `Emerald+`) → nur `build_by_lane.Aram` (Ahri: Spells `[32,4]`,
  Starter `[2031,3802]`, `main_item 6655`), **`match_up` leer**, dafür
  **`champion_tier: 3, rank: 84/173, win_rate/pick_rate, ban_rate: null,
  games: null`**. Deutung: Tier-Param steuert Lane-Abdeckung UND schaltet
  Tier/Rank-Metadaten frei — für ARAM-Tierlisten direkt verwertbar
  (SR-`match_up` vs. ARAM-Leere beachten). `versions.json`: aktuell 16.17.1.

### 14.5 Offen für Folgeläufe (Priorität unverändert)

MCP-Trends-Serien-vs-Snapshot + Reachability · Backend-Verdrahtungs-Spec
(`fetch_recommendations`/`fetch_tier_list`-Arme, Cache-Keys, Tests) · volle
Blitz-/Deeplol-Matrix (Tierlisten? Trends? Limits) · Lolalytics-Slug-Roster.

## 15. Addendum 2026-09-06 (Runde 8) — 6/6 Lanes geliefert, Ausbau-Matrizen geschlossen

Alle sechs offenen Fäden aus §14.5 sind beantwortet (Volltexte: `agent://BlitzMatrix-2` ·
`agent://DeeplolMatrix-2` · `agent://MobaEloVerify` · `agent://McpTrendsVerify-2` ·
`agent://LolalyticsSlugs-2` · `agent://BackendWiring-2`). Zwei Live-Bugs inklusive.

### 15.1 Blitz: nur SoloQ hat Zeilen — einzige Erweiterung ist Regions-Rollenerkennung

8 Sonden: ARAM/CHERRY/FLEX akzeptiert-aber-leer, `champion_tier_list`/
`champion_matchups` 404, `tier`-Param auf Builds 400 (Code-Kommentar bestätigt).
**Treffer: `region=EUW` liefert volle Role-Rows** → ~3-Zeilen-Änderung in `blitz()`
(`WORLD`→echte Region, WORLD-Fallback bei leer). Reihenfolge: (1) Regions-Rollen,
(2) Positions-Vokabel-Audit `MIDDLE↔MID`/`UTILITY↔SUPPORT`/`BOTTOM↔BOT` (1 Sonde,
blockiert AUTO-Pfad korrekt), (3) Katalog-Enumeration statt Raten (einziger Weg zu
Tier/Matchup-Erweiterung), (4) Rest: kein Queue-/Modus-/Tier-Ausbau möglich.

### 15.2 Deeplol: Match-ups gratis, zwei Live-Bugs, KR-only

- **Treffer 1 — `match_up` → Counters/Synergien ohne neuen Fetch:** `strong_against[]`/
  `weak_against[]` (`games/win_rate/match_rate/enemy_champion_id`), `synergy_champion[]`
  (`lane/games/teams/win_rate/pick_rate/synergy`; `teams` = Partner-ID in allen Samples
  [INFERENCE — per ChampMap joinen, unmappbar → droppen]). Mindesspiele-Guard (~150)
  vor Anzeige. ARAM-`match_up` immer leer.
- **Treffer 2 — Lane-Aggregate als Tier-Signal:** `champion_tier 1..5/rank/lane_cnt_all/
  win/pick/ban/games` je Lane (Voll-Tierliste = N Fetches, nur als Batch-Job sinnvoll).
- **Bug A — `Middle`:** live heißt der Key `Middle`, Code mappt `MID→"Mid"` (trifft nie;
  nur Most-Played-Fallback rettet, `position` falsch gelabelt). Fix beidseitig.
- **Bug B — `gold→All`:** `tier=All` liefert nur ARAM → Gold-Nutzer errorn immer.
  Fix: gold→`Emerald+`/`Platinum+`, nie `All`. — NA leer (KR-only bestätigt), kein
  Tier-Endpunkt (404), kein Trends-Pfad. Reihenfolge: match_up → Aggregate → Middle →
  gold-Remap → optional Detail-Enrichment (`detail_price`, `main_item/run`).

### 15.3 Mobalytics-Enums vervollständigt (13 Ranks, Arena-Felder, Syntax-Falle)

- `LolChampionELO ∈ {HIGH, LOW, ARAM}` (MEDIUM/`high-elo`/DIAMOND → 422); HIGH/LOW je
  173 Champs/306 Rows, ARAM 328 Rows mit SR-Rollenlabels (Caveat). Mapping:
  ≤emerald→LOW, ≥diamond→HIGH (vgl. `mobalytics_skill_level`), ARAM/Arena per Queue.
- Arena: Feld heißt **`items` (nicht `champions`)**, n=172, inkl. `firstPlaceRate` +
  `avgPlacement` (Shen S: 21.76% / 3.91 bei 644.529 Matches). Negativ-Belege:
  flache `stats` → 422, `totalMatchCount` → 422 (`totalMatches`!), `tier` auf Item.
- **Syntax-Falle:** role/rank als **unquoted Enums** (`role:MID, rank:EmeraldPlus`;
  quoted → 422); `build` nimmt nur `filters:{}` (alles andere 422); 13 Rank-Werte
  verifiziert (`GrandMaster`-Case beachten). Ahri-Delta über Ranks: nur Situational
  variiert — Tier trotzdem durchreichen. Static-Host (`lol-static-gql`) Sackgasse
  (Schema ohne `lol`-Feld; DDragon reicht zum Debuggen).

### 15.4 op.gg-MCP als Trends-Ersatz ABGELEHNT (mit Park-Anweisung)

Vertrag (`summary`+3 Patch-Serien+5 gameLength-Buckets+rankDelta+population) gegen
Tool-Liste geprüft: **kein Tool mit Zeitreihen-Semantik** (nur Snapshots), dazu
Name-statt-ID, kein tier/region-Filter, CSV-Default, Session-Overhead. Endpoint lebt
(GET 405 = POST-only, erwartet). **RSC-Scrape bleibt**; Re-Probe genau dann, wenn ein
`*-trends/history/patch-series`-Tool in `tools/list` auftaucht (1 POST). Sketch für
Snapshot-Fallback (kein Drop-in — bräuchte UI-Flag) im Spur-Protokoll.

### 15.5 Lolalytics: 173/173-Roster + Slug-Regel + Skill-Grid (baufertig)

- Roster aus `<script type=qwik/json>` (base36-Refs): **cid-Set = DDragon-Key-Set
  (0 Lücken)**; SSR rendert nur Top-20. **Slug-Regel: lowercased-alnum DDragon-ID,
  genau ein Alias `MonkeyKing→wukong`** (27 knifflige Slugs live-200 inkl. neuer
  Champs `locke/zaahen/yunara/mel/aurora/ambessa`; 404: `monkeyking/aurelion/kaisas`).
  Vollständige 173er-Liste im Spur-Protokoll.
- Skill-Grid stabil (Jinx = 2. Champion): `skillPriority{id:'QWE'@L10}` +
  `skillOrder{Digit-String@L15, 1=Q…4=R}` + Snapshots L6/10/15 → direkt auf
  `skills:{priority,order}` mappbar. Tier-Codes 1..15 (Verteilung 10/11/12/15/19/28/
  18/21/18/6/8/2/3/1/1; 1–3 kalibriert S+/S/S-, 4–15 monoton inferiert).
  Sketch: Tierliste parsen → base36 auflösen → DDragon-Join+Alias → Grade-Map;
  Builds: `/lol/{slug}/build/`; Cache 12 h.

### 15.6 Backend-Spec `keyless4.rs` liegt vor (Leseauftrag)

`agent://BackendWiring-2`: neues Modul (Transport + reine Normalisierer + Tests),
5 Verdrahtungs-Arme mit Zeilenankern (`fetch_recommendations:613`,
`normalize_provider:733`, Remap `~697`, `fetch_tier_list:874`,
`normalize_tier_source:711`), 1-h-RecCache (NICHT 12 h, NICHT `parse:`-Prefix),
Kanten-Regeln (null→`bail!`, leer→Err, Grade-Erstbuchstabe, Boot-Allowlist,
`skill_letter`, `ratio`), Fixture- + `#[ignore]`-Live-Testplan, Aufwand S–M.
Vor Implementierung dort lesen.
