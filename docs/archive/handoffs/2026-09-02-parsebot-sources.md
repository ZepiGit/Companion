# Handoff — Parse.bot-Datenquellen: dpm.lol, Mobalytics, League of Graphs (2026-09-02)

**Agent:** Claude Fable 5.1 · **Basis:** `1d8bcfd` (Draft-Board) · **Task:** `.agents/TASKS.md` „Parse.bot-Datenquellen"

## Auftrag

Vier Parse.bot-Marketplace-APIs „implementieren": leagueofgraphs-com-api, op-gg-api, dpm-lol-api,
mobalytics-gg-api; dazu `mcp add --transport http parse https://api.parse.bot/mcp`.

## Was gebaut wurde

Ein optionaler, persönlicher Parse.bot-Key (`pmx_…`) in **Settings › Recommendations** schaltet frei:

| Quelle | Endpunkt (Scraper) | Verwendung in der App | Credits/Aufruf |
|---|---|---|---|
| dpm.lol | `get_champion_build` | Build-Provider „dpm.lol" (Items je Slot, Core-Pfade, Boots, Spells, Skill-Reihenfolge) | 1 |
| dpm.lol | `get_champion_list` | Tier-Listen-Quelle „dpm.lol" (WR/Pick/Ban/Tier-Score/Spiele je Lane) + AUTO-Lane der Builds | 1 |
| Mobalytics | `get_champion_build` | Build-Provider „Mobalytics" (Runenseite 9 perk_ids, Spells, Starter/Core/Boots/Situational, Skill-Reihenfolge) | 1 |
| Mobalytics | `get_tier_list` | Tier-Listen-Quelle „Mobalytics" (S–D je Rolle, ohne Zahlen → „–") | 1 |
| League of Graphs | `get_lol_champion_stats` | Tier-Listen-Quelle „League of Graphs" (WR/Pick/Ban/KDA, Primärrolle) | 5 |

**Nicht gebaut (bewusst):** op.gg-Parse-Scraper für Builds — seine Antwort trägt Item-/Runen-**Namen**
statt IDs (`"items": ["Malignance", …]`), die App arbeitet über Data-Dragon-IDs; op.gg bleibt der
Direkt-Provider. Der op.gg-Summoner-Lookup (search/profile/champion_stats/match_history, 1–5 Credits)
wäre die einzige nicht-redundante op.gg-Parse-Fähigkeit (öffentliche Suche ohne LCU-Kontext) und
ist als Follow-up in TASKS.md eingetragen — er braucht einen eigenen Profil-Fixture-/Contract-Slice.

## Entscheidungen

- **Ein Modul `src-tauri/src/parsebot.rs`**: Client (`X-API-Key` pro Request, Query-Parameter),
  Envelope-Entpacken (`{data,status}` und rohe Bodies), Fehlertexte nach docs.parse.bot/errors
  (401 Key, 422 Eingabe, 429 mit `retry_after`, 502 Zielseite, 503 Anti-Bot, 500 Scraper),
  **keine automatischen Retries** (Doku: „do not blindly retry"), Credit-Stand aus
  `X-Credits-Remaining` in `ParseBotStatus` (managed State) → Command `get_parsebot_status`.
- **Credits schonen:** Parse-Antworten 12 h im RecCache (`cache_get_ttl`), persistiert über
  Neustarts (Aufbewahrung im Cache-File jetzt 24 h statt 1 h; op.gg-Einträge bleiben nach 1 h nur
  Stale-Rückfall — cache_get prüft die Frische weiterhin). Bei Fehler oder fehlendem Key liefert ein
  Stale-Eintrag den letzten Stand.
- **Provider-IDs** `dpm`/`mobalytics` (Antwort-`provider` „dpm.lol"/„mobalytics" für den
  Cache-Key-Remap), **Tier-Quelle** `tierSource_v1` ∈ opgg|dpm|mobalytics|leagueofgraphs, nur
  Summoner's Rift (ARAM/Arena → immer op.gg).
- **Nichts erfinden:** Mobalytics-Einzeloptionen tragen keine Winrate → `winRate: null` (die UI
  lässt die Stat-Chips wie bei Pro-Builds weg). dpm-Builds haben laut Endpunkt-Schema keine
  vollständigen Runenseiten (nur Keystone-/Baum-Optionen) und keine Starter — beide Listen bleiben
  leer. dpm-Tier-Buchstabe ist eine dokumentierte Stufung des dpm-Tier-Scores
  (S ≥ 80, A ≥ 65, B ≥ 50, C ≥ 35, D).
- **Key-Sicherheit:** `parsebotApiKey_v1` in `SECRET_STORAGE_KEYS` (Export redigiert, replace-Import
  bewahrt), Eingabefeld `type="password"`, nie der gespeicherte Wert im DOM (Placeholder „gesetzt").
- **MCP:** `parse` (HTTP) in `~/.claude.json` (Projekt-Scope, via `claude mcp add`) und
  `~/.omp/agent/mcp.json`. Der Server antwortet ohne OAuth/Key mit 401 + `resource_metadata` —
  Anmeldung nur mit dem Parse-Konto des Nutzers (Claude Code `/mcp` → parse → Authenticate; OMP nach
  Neustart bzw. `headers: {"X-API-Key": …}`).

## Dateien

| Datei | Änderung |
|---|---|
| `src-tauri/src/parsebot.rs` | neu: Client, Status, 5 Normalisierer, Netz-Einstiege, 10 Tests |
| `src-tauri/src/recommendations.rs` | Provider-Arme dpm/mobalytics, `fetch_tier_list(source)`, `cache_get_ttl`, `MAX_TTL_SECS`, pub(crate)-Helfer, Tests |
| `src-tauri/src/storage.rs` | `SECRET_STORAGE_KEYS` + Tests |
| `src-tauri/src/main.rs` | `mod parsebot`, `ParseBotStatus` managed, Command registriert |
| `ui/index.html` | Tier-Quelle im Datenquellen-Block, Karte `#parsebot-card` |
| `ui/main.js` | `PROVIDER_OPTIONS` +2, `TIER_SOURCE_OPTIONS`, `tierSource()`, Key-Handler/Status, Status-Refresh nach Parse-Aufrufen |
| `ui/i18n.js`, `ui/style.css`, `ui/assets/providers/{dpm,mobalytics,leagueofgraphs}.ico` | Texte (en/de/es/ko), Karten-Styles, Marken-Icons |
| `tools/preview/mock-bootstrap.js` | `get_parsebot_status`-Responder |
| `tests/preview/champ-detail.spec.js`, `ui/tests/feature-regressions.test.mjs` | Settings-Spec, Verdrahtungs-Contract |

## Verifikationsbelege

| Gate | Befehl | Ergebnis |
|---|---|---|
| Rust | `cargo +stable-x86_64-pc-windows-gnu test --all-targets --all-features` | 233/0/13 ignored (10 neue parsebot-Tests) |
| Rust | clippy `-D warnings` · `cargo fmt --check` | 0 Warnungen · clean |
| Node | `node --test ui/tests/*.test.mjs` | 204/0 |
| Live Suite | `CI= VITE_PORT=5199 npm run verify` | siehe TASKS.md-Zeile (Playwright 59/59 erwartet: +1 Settings-Spec) |
| Browser-Smoke | Settings › Recommendations 1080×720 | Key speichern → „Key gespeichert", Feld leer, Entfernen sichtbar; Provider 5, Tier-Quellen 4, Icons geladen |

**Nicht verifiziert (Input fehlt):** echte Parse.bot-Aufrufe. Es gibt keinen `pmx_`-Key in dieser
Umgebung; die Normalisierer laufen gegen die Sample-Antworten aus den Marketplace-Schemas
(`GET /marketplace/apis/{id}`, auth-frei). Erste Live-Prüfung nach Key-Eingabe: Provider auf
„Mobalytics" stellen, Ahri laden — Runenseite mit 9 Perk-IDs, Items je Kategorie; Tier-Quelle auf
„dpm.lol" — Liste mit WR/Pick je Lane; Status-Zeile zeigt Credits. Bei Abweichungen im echten
Antwortformat liegt die Anpassung in genau einem Normalisierer (`parsebot.rs`, je Quelle einer).

## Follow-ups

- op.gg-Parse Summoner-Lookup als Profil-Suche ohne LCU-Kontext (search_summoner → profile →
  champion_stats → match_history; 7 Credits je Lookup) — eigener Slice mit Profil-Fixtures.
- dpm.lol-Runenseiten: falls die echte Antwort mehr als Keystone-/Baum-Optionen trägt, Normalisierer
  erweitern (Test `dpm_build_maps_slots_and_leaves_missing_rune_pages_empty` dann anpassen).
- Riot-Key-Eingabe in den Settings fehlt weiterhin (README verspricht sie); dieselbe Karte könnte
  ihn aufnehmen.
