# 57 — Dioxus: Profil, Übersicht und Konten
Status: ready
Blocked by: 47, 18
Phase: P5
Type: task

## Ziel
Der Profil-Tab zeigt Identität, aktuelle und frühere Saison-Ränge, LP-Verlauf, Recap, wiederkehrende Mitspieler und den Konten-Umschalter mit Suche wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/profile-view.js:1-420` (Konten, Cache, Listener `summoner`, `match-history`), `:2200-2260` (Sub-Tabs, LP-Verlauf), `ui/profile.css`
- `ui/main.js:860-1170` (`profileRecap`, `get_season_ranks`, `get_profile_stats`, `get_rank_history`)
- Tests: `ui/tests/lp-history.test.mjs`, `profile-data.test.mjs`, `tests/preview/profile-v2-contract.spec.js`, `profile-repair.spec.js`

## Ändere/Erzeuge
- `crates/companion-ipc/src/payloads.rs` (Profil, Ränge, Stats, Rank-History)
- `crates/companion-app/src/profile/{mod,identity,ranks,lp_chart,recap,teammates,accounts,search}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Sub-Tabs `overview | pool | collection` mit den ids `#profile-subtab-btn-*`.
2. Daten: `get_profile`, `get_profile_for`, `get_season_ranks`, `get_profile_stats`, `get_rank_history`; `null` bedeutet „Client getrennt" und zeigt die passende Zustandskarte (DECISIONS D-27).
3. Konten: eigenes Konto, Favoriten, zuletzt angesehen (`profile_own_account_v1`, `profile_favorites_v1`, `profile_recent_accounts_v1`), Cache je PUUID (`profile_cache_v1_<puuid>`), Suche über `search_summoner`.
4. LP-Sparkline als SVG aus `seed_rank_history_from_ranked`.
5. Reihenfolge Identität vor Rängen und die Karten-Einfassung so, wie `profile-repair.spec.js` sie prüft.

## Orakel
Übersichts-Fälle beider Specs im Paritäts-Manifest; Roundtrip-Tests; SSR-Tests. Mutationsprobe an der `null`-Behandlung.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für die Übersichts-Fälle aus `profile-data.test.mjs` und `lp-history.test.mjs`.
- Commit `feat(app): add the profile overview and account switcher`.

## Grenzen
Nur lokale und öffentliche Daten wie heute; keine neue Quelle.

## Answer
