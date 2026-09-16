# Phase 2–5 Hardening (GLM-Fleet Audit + Repair) — 2026-09-01

**Orchestrator:** Backfisch (OMP, Herdr `w5P:p1`) — reine Orchestrierung, kein Produktcode.
**Worker:** `glm-1` … `glm-10` (GLM-5.3-free:max, Herdr Spaces `Glm1`…`Glm10`), Supervisor `watcher-gemini`.
**Roster/Dispatch-Vertrag:** `.agents/GLM_FLEET.md`.

## 1. Ziel

Die Roadmap-Phasen 2–5 (Riot-API-Key, Match-V5-Backfill, ARAM-Mayhem, Pick-Advisor,
Settings-Export/Import, Erststart-Onboarding, Update-Badge) lagen als Build 203 im Baum,
waren aber nie gegen ihre eigenen Fehlerflächen geprüft. Auftrag: prüfen oder reparieren,
dann als EIN gegateter Commit landen — Belege statt Behauptungen.

**Auslöser (bestätigt, Release-Blocker):** `export_settings` snapshottete die komplette
`app_state`-Tabelle in eine teilbare `lolcompanion-settings-<datum>.json` — inklusive
`riotApiKey_v1`. Nutzer teilen diese Datei. Geheimnis-Eindämmung wurde als Blocker
behandelt, nicht als Politur.

## 2. Vorgehen

Zwei Wellen, dateidisjunkt, ein Eigentümer pro Datei:

- **Welle 1 (read-only):** 10 parallele Audits, je Befund `file:line` + Warum + kleinster
  korrekter Fix. „Looks fine" war ein gültiges Ergebnis, wenn begründet.
- **Triage (Orchestrator):** Reports sind Behauptungen. Jeder übernommene Befund wurde
  im Baum nachgeprüft; nicht reproduzierbare Befunde wurden verworfen (siehe §5).
- **Welle 2 (fix + tests):** je Paket SCOPE-Allowlist / DENY / ACCEPTANCE / REPORT.
  Worker führten nur billige, gezielte Checks aus; Gates und Commit blieben beim Orchestrator.

Belege liegen unter `.agents/fleet/reports/` (`audit-*.md`, `repair-*.md`) — laufzeitlokal
und gitignoriert, daher hier zusammengefasst.

## 3. Verantwortung je Datei

| Datei | Lane | Änderung |
|---|---|---|
| `src-tauri/src/storage.rs` | glm-2 | `SECRET_STORAGE_KEYS` + `redacted_snapshot`: `riotApiKey_v1` verlässt den Export nie; `replace`-Import liest das lokale Geheimnis vor dem `DELETE` und schreibt es in derselben Transaktion zurück. |
| `src-tauri/src/riot_api.rs` | glm-1, Nachtrag Orchestrator | `riot_cluster_host` liefert volle Cluster-Hosts (`europe/americas/asia.api.riotgames.com`) statt nackter Cluster-Namen; `riot_platform_code` + `riot_v5_match_id` rekonstruieren die volle V5-Match-ID (`EUW1_123…`); Eigenbau-Encoding durch `local_http::url_encode` ersetzt; by-riot-id kodiert `gameName` und `tagLine` als getrennte Pfadsegmente. Nachtrag: `v5_game_duration_secs` normalisiert `gameDuration` auf Sekunden (Riot liefert vor Patch 11.20 Millisekunden) — Diskriminator ist die Plausibilitätsgrenze von 3 h, nicht das Vorhandensein von `gameEndTimestamp`. |
| `src-tauri/src/updates.rs` | glm-3 | `%` aus dem erlaubten URL-Zeichensatz entfernt (cmd expandiert `%VAR%` VOR der Metazeichen-Prüfung); Build-Tag-Suche case-insensitiv (`-Build.85`). |
| `src-tauri/src/pick_advisor.rs` | glm-4 | Gemeinsamer `compare_candidates` mit stabilem Tie-Break auf `champion_id` an beiden `sort_by`-Stellen — gleiche Scores (Neutral-Baseline 0.5) drehen sich nach der Meta-Runde nicht mehr. |
| `src-tauri/src/mayhem.rs` | glm-5 | **Keine Änderung.** Entity-Decoding, Selektor-Drift und Stale-Kennzeichnung als „looks fine" belegt (leerer Parse ist bereits ein Fehler und überschreibt den Cache nie). |
| `src-tauri/src/data_dragon.rs` | glm-6 | `champion.json` folgt `uiLang_v1` (`ddragon_locale`, Fallback `de_DE`); `expect()` auf den HTTP-Client entfernt (Fehler laufen durch den Status-Event-Kanal); `pick_version`/`parse_champion_data` als reine, getestete Funktionen; leere Champion-Liste ist ein Fehler statt stiller Erfolg. |
| `ui/onboarding.js` | glm-7 | Fokusfalle hält abgerutschten Fokus (Backdrop-Klick) im Dialog; beide Selects mit `aria-labelledby`; Theme-Tiles mit `aria-pressed`; Sprachwechsel zieht kopierte Region-Optionslabels nach. |
| `ui/tests/onboarding.test.mjs` | glm-7 | Neu: 9 Tests (One-Shot-Flag, close über Skip/Done, Escape + Listener-Abbau, Fokusfalle + Wrap, `aria-pressed`, `aria-labelledby`, Sprachwechsel). |
| `ui/profile-view.js` | glm-8 | Gold-Panel-Append ist idempotent (`.md-gold-panel`-Guard); `loadMatchDetail` bricht ab, wenn das Panel zwischenzeitlich verworfen wurde (spart Riot-Budget und toten DOM-Aufbau). |
| `ui/i18n.js` | glm-9 | Programmatischer Lücken-Sweep über das DICT: 717 Keys, 21 fehlende `ko`-Werte ergänzt → 0 Lücken in en/de/es/ko; `settings.backup.hint` in allen vier Sprachen auf den neuen Vertrag (API-Schlüssel werden bewusst NICHT exportiert). |
| `CLAUDE.md`, `README.md` | glm-10 | Modulkarten um `riot_api.rs`, `pick_advisor.rs`, `ui/onboarding.js` ergänzt; Event-Liste auf die 12 real emittierten Events; README-Command-Tabelle auf alle im `invoke_handler!` registrierten Commands; Release-Pfad korrigiert (`cargo build --release` ist NICHT shippbar, `npm run live:build` ist es). |

Geteilte Nähte (`ui/main.js`, `ui/style.css`, `src-tauri/src/main.rs`,
`tests/preview/interaction-manifest.js`, `tools/preview/mock-bootstrap.js`) wurden in dieser
Welle nicht angefasst.

## 4. Verifikation (Befehl → Ergebnis)

Konsolidierter Baum, ausgeführt vom Orchestrator:

| Gate | Exit | Ergebnis |
|---|---|---|
| `npm run verify` | 0 | `check:js` 47 Dateien; node:test **193 pass / 0 fail**; HMR-Smoke grün; Playwright **52 passed** (inkl. Onboarding-, Pick-Advisor- und Mayhem-Specs) |
| `cargo fmt --all -- --check` | 0 | keine Abweichung (rustfmt zuvor einmal angewandt — reine Formatierung) |
| `cargo check` | 0 | `Finished dev profile`, 0 Warnungen |
| `cargo clippy --all-targets --all-features -- -D warnings` | 0 | 0 Warnungen |
| `cargo test --all-targets --all-features` | 0 | **210 passed; 0 failed; 10 ignored** |

**Viewports:** Die Playwright-Suite prüft „minimum" und „native" Tauri-Viewport
(`preview.spec.js`, `champ-detail.spec.js`) — beide grün. Maßgeblich sind laut `AGENTS.md`
(Nutzervorgabe 2026-08-22) **1080×720** als feste Untergrenze und **1568×1029** nativ; die
in älteren Dokumenten genannten 477 px/360 px sind überholt und wurden von glm-10 korrigiert.

**Snapshots:** nicht regeneriert. Welle 2 enthielt keine beabsichtigte Layout-Änderung
(nur ARIA-Attribute, Guards, Textinhalte); die Suite lief ohne Snapshot-Abweichung durch.

## 5. Verworfen (nicht im Baum reproduzierbar)

- **„V5-Backfill ist ein stilles No-Op"** (audit-match-v5.md, Blocker 1, konditional
  formuliert): widerlegt. `riot_api.rs:168-230` enthält einen echten V5→LCU-Adapter
  (`info.participants[]` → `participants[0].stats`, synthetisierte
  `participantIdentities`, numerischer Tail von `metadata.matchId` → `gameId`) samt
  Fixture-Test. `upsert_game` bekommt nie ein rohes V5-DTO.
  Nachträglich Feld für Feld geprüft: JEDES Feld, das `parse_match_row`
  (`match_history.rs:124-161`) liest, wird gesetzt — inklusive der v5-Umbenennungen
  `summoner1Id`/`summoner2Id` → `spell1Id`/`spell2Id`,
  `damageDealtToChampions` → `totalDamageDealtToChampions` und
  `minionsKilled` → `totalMinionsKilled`. Vollständige Tabelle in
  `.agents/fleet/reports/repair-match-v5-adapter.md`. Diese Prüfung deckte
  allerdings die `gameDuration`-Einheit auf (siehe §3), die kein Audit gemeldet hatte.

## 6. Bekannte Grenzen (offen, als Folgeaufgaben notiert)

In `.agents/TASKS.md` als eigene Einträge geführt:

1. `match_history.rs` hat **keine** Reparatur-Lane bekommen (nur ein Audit). Offen:
   `Rejected`-Zähler unsichtbar; Early-Stop verwechselt „bereits bekannt" mit „alles
   verworfen"; 200-Partien-Deckel ohne `truncated`-Signal und nicht wiederaufnehmbar;
   `needs_damage_backfill` kann dauerhaft `true` bleiben (jeder Sync läuft tief).
2. `riot_api.rs`: Listen-Phase schluckt Fehler (ein 403 wirkt wie „nichts zu syncen");
   kein Pacing gegen das Dev-Key-Limit (100 req/120 s).
3. `mayhem.rs`: das Segment der letzten Karte läuft bis `html.len()`, ein nachfolgendes
   höherwertiges `tier-*.svg` könnte ihr still einen falschen Tier zuweisen. Ohne
   Live-Abgriff nicht belegt, daher bewusst nicht „auf Verdacht" gefixt.
4. Keine Real-API-Verifikation: alle Riot-Web-API-Pfade sind gegen Fixtures und
   Unit-Tests belegt, nicht gegen einen echten Dev-Key. Das ist eine Limitation
   dieses Durchlaufs, kein Pass.

## 7. Reviewer-Checkliste

1. `git show --stat <SHA>` — nur Produktcode, Doku und der neue Test; kein
   `graphify-out/`, kein `.agents/`-Scratch.
2. Geheimnis-Eindämmung: `storage.rs` — `riotApiKey_v1` in `SECRET_STORAGE_KEYS`,
   `export_settings` nutzt `redacted_snapshot`, `replace`-Import stellt das Geheimnis in
   derselben Transaktion wieder her. Tests
   `settings_export_redacts_the_riot_key`, `replace_import_preserves_the_local_riot_key`,
   `merge_import_leaves_the_riot_key_untouched`.
3. UI-Versprechen deckt Verhalten: `settings.backup.hint` sagt in allen vier Sprachen,
   dass API-Schlüssel NICHT exportiert werden.
4. Riot-URLs: kein `https://europe/…` mehr; Timeline nutzt `<PLATTFORM>_<id>`;
   by-riot-id hat zwei Pfadsegmente.
5. `updates.rs`: `%` nicht im erlaubten Zeichensatz; Regressionstest vorhanden.
6. Determinismus: `compare_candidates` an beiden `sort_by`-Stellen identisch.
7. Onboarding-A11y: Tab aus dem Backdrop landet wieder im Dialog; `aria-pressed`
   folgt der `.active`-Klasse.
8. Gates aus §4 nachfahren; `cargo test` und `npm run verify` müssen ohne Änderung grün sein.
