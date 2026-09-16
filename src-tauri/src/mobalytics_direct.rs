//! Keyless Mobalytics-Adapter über die öffentliche Widget-GraphQL-Schnittstelle.
//!
//! Endpunkt (einziger lebiger Host, live verifiziert 2026-09-08):
//!   POST https://extwidget.mobalytics.gg/lol-gql
//! Die Alternativ-Hosts `widget.mobalytics.gg` und `mobalytics.gg/api` sind tot
//! (Cloudflare-403 in jeder Header-Kombination) und werden bewusst NICHT als
//! Fallback geführt — ein toter Host ist kein Fallback.
//!
//! Auth: keine. Header nur `Content-Type`/`Accept: application/json`.
//! Geteilter Client über `recommendations::http()` (12 s Timeout, Desktop-UA).
//!
//! Live verifizierte Verträge (jede Zeile unten wurde per POST gegen den
//! echten Endpunkt geprüft, kein Transfer aus alten Handoff-Sektionen):
//! * `champion(filters:{slug,role,rank,region,gameMode})` — Enums UNQUOTED im
//!   Query-Text (`role:MID`, `rank:EmeraldPlus`); `Rolename ∈ TOP,JUNGLE,MID,
//!   ADC,SUPPORT`; `LolChampionRankFilter ∈ All,Iron,Bronze,Silver,Gold,
//!   Platinum,PlatinumPlus,EmeraldPlus,DiamondPlus,MasterPlus,GrandMaster,
//!   Challenger` (kein GoldPlus/GrandMasterPlus — beides 422); `Region` nimmt
//!   EUW/NA/KR/EUNE/BR/JP/LAN/LAS/OCE/TR/RU/SG/VN (WORLD/GLOBAL → 422).
//! * `build` liefert: `spells` (2 Spell-IDs, ARAM z. B. [4,32], ARENA null),
//!   `skillOrder` (18 × 1..4, 1=Q..4=R), `skillMaxOrder`, `items` Buckets
//!   `Starter/Early/Core/FullBuild/Situational/FirstCore` mit nativen
//!   Riot-Item-IDs (kein Boots-Bucket → Boots werden über die Allowlist
//!   `BOOTS_IDS` aus allen Buckets gefiltert), `perks {IDs style subStyle}`
//!   (9 Zahlen = 4+2+3), `stats {wins matchCount}`, `patch` (ARENA hinkt
//!   hinterher: 16.9 vs. 16.17 — wird unverändert durchgereicht), für ARENA
//!   zusätzlich `augmentOptions {augments {id wins pickRate matches}}`.
//! * `stats {tier}` am Champion liefert den echten Tier-Buchstaben (S/A/B/C/D).
//! * Unbekannter Slug → 200 + `errors[BAD_REQUEST]` + `champion:null` → Err.
//! * `championsList(filters:{rank,region,elo})` — Tier je Rolle aus
//!   `roleData[].champion.stats.tier`, Zahlen aus `currentStats`
//!   (`winRate/pickRate/banRate/totalMatchCount`), `id` = native Riot-ID.
//!   Ein Rollen-Filter im Query → 422; Rollen werden Klient-seitig gefiltert.
//!   `elo` überstimmt `rank` (elo:ALL + rank ändert nichts) — daher nutzt der
//!   SR-Tier-Pfad rank-only (exakte Population statt LOW/HIGH-Bucket).
//!   `elo:ARAM` liefert BOGUS-Daten (spiegelt die SR-Zahlen wider, live
//!   belegt: Ziggs „ARAM" 51.18 % == SR 51.18 %, während der echte ARAM-Build
//!   50.38 % zeigt) → ARAM-Tierlisten bleiben explizit unsupported.
//! * `arenaChampionsList {items {id tier stats {winRate pickRate banRate
//!   totalMatches firstPlaceRate avgPlacement}}}` — Feld heißt `items` (nicht
//!   `champions`), Zähler heißt `totalMatches` (nicht `totalMatchCount`,
//!   das → 422). Kein elo-Filter (422), eigener Rank-Filter-Enum.
//! * `gameMode MAYHEM` existiert nicht (422) → Mayhem bailed vor dem Request.
//!
//! Fehler-Disziplin: Retry NUR auf transiente Fehler (5xx/Timeout/Connect,
//! max. 2 Versuche, 400/900 ms Backoff — Muster aus recommendations.rs).
//! 4xx/429 sind deterministisch und werden nie wiederholt. GQL-`errors[]`
//! mit null-Daten → Err, keine Erfundung.

use anyhow::{anyhow, bail, Context as _};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

use crate::data_dragon::ChampInfo;
use crate::recommendations::http;

const GQL_ENDPOINT: &str = "https://extwidget.mobalytics.gg/lol-gql";

/// Max. Wiederholungen + Backoff für transiente Fehler — identisch zum
/// etablierten Muster in recommendations.rs (5xx/Timeout, nie 4xx).
const RETRY_ATTEMPTS: usize = 2;
const RETRY_BACKOFF_MS: [u64; RETRY_ATTEMPTS] = [400, 900];

/// Stiefel-Item-IDs (inkl. Tier-1), abgeleitet aus der aktuellen Data-Dragon-
/// item.json (16.17.1, Tags enthalten „Boots"), ohne Arena-Namespace (223xxx),
/// ohne Ordnungs-/Demo-Items (1111, 550001). Mobalytics liefert keinen eigenen
/// Boots-Bucket — Stiefel werden damit aus Starter/Early/Core/Situational
/// erkannt (1001 „Boots" steckt z. B. im Early-Bucket, 3020 im Core).
const BOOTS_IDS: &[i64] = &[
    1001, 2422, 3005, 3006, 3008, 3009, 3010, 3013, 3020, 3047, 3111, 3117, 3158, 3168, 3170, 3171,
    3173, 3174, 3175, 3176,
];

/// Region-Werte, die der Widget-Endpunkt live akzeptiert (WORLD/GLOBAL → 422;
/// GLOBAL wird im Filter weggelassen = globale Aggregation).
const REGIONS: &[&str] = &[
    "EUW", "NA", "KR", "EUNE", "BR", "JP", "LAN", "LAS", "OCE", "TR", "RU", "SG", "VN",
];

// ---- Reine Mappings ----------------------------------------------------------

/// Kanonische App-Rolle → Mobalytics-`Rolename`-Enum. AUTO → None (wird über
/// die Tier-Populationen aufgelöst), ARAM/ARENA sind Modi, keine Rollen.
fn moba_role(position: &str) -> Option<&'static str> {
    match position.trim().to_ascii_uppercase().as_str() {
        "TOP" => Some("TOP"),
        "JUNGLE" => Some("JUNGLE"),
        "MID" | "MIDDLE" => Some("MID"),
        "ADC" | "BOT" | "BOTTOM" => Some("ADC"),
        "SUPPORT" | "UTILITY" => Some("SUPPORT"),
        _ => None,
    }
}

/// Kanonischer App-Rang (gold..challenger, „+"-Buckets bedeuten Rang und
/// höher, Default emerald) → `LolChampionRankFilter`. Mobalytics hat exakte
/// und „Plus"-Buckets, aber KEIN GoldPlus (422) — „gold" (eigentlich gold+)
/// fällt auf den einzigen Obermenge-Bucket „All" zurück, Grandmaster+ auf das
/// exakte „GrandMaster" (Terminal-Bucket). Der tatsächlich verwendete Wert
/// wird als `tier_actual` in den Metadaten durchgereicht — nichts wird
/// still als angefragt umetikettiert.
fn moba_rank(tier: &str) -> &'static str {
    match tier.trim().to_ascii_lowercase().as_str() {
        "all" => "All",
        "gold" => "All",
        "platinum" => "PlatinumPlus",
        "emerald" => "EmeraldPlus",
        "diamond" => "DiamondPlus",
        "master" => "MasterPlus",
        "grandmaster" => "GrandMaster",
        "challenger" => "Challenger",
        _ => "EmeraldPlus",
    }
}

/// Kanonische App-Region → Widget-`Region`-Enum. GLOBAL (und Unbekanntes)
/// wird im Filter weggelassen; `region_actual` dokumentiert das.
fn moba_region(region: &str) -> Option<&'static str> {
    let upper = region.trim().to_ascii_uppercase();
    REGIONS.iter().copied().find(|r| *r == upper)
}

/// Auch kleine Werte sind Prozente: 0,5 % muss 0,005 ergeben, nicht 0,5.
fn ratio(x: f64) -> f64 {
    x / 100.0
}

/// 1/2/3/4 → Q/W/E/R (gleiche Semantik wie die etablierten Adapter; 0 und
/// Unbekanntes entfallen, statt Phantom-Slots zu erfinden).
fn skill_letter(n: i64) -> Option<&'static str> {
    match n {
        1 => Some("Q"),
        2 => Some("W"),
        3 => Some("E"),
        4 => Some("R"),
        _ => None,
    }
}

/// Skill-Priorität aus der 18er-Reihenfolge: Reihenfolge der Buchstaben,
/// wie sie ihren fünften Skill-Punkt erreichen (etablierte Regel des
/// parsebot-Normalisierers; für den SR-Fixture ergibt das [Q,W,E], was zum
/// mitgelieferten skillMaxOrder [1,2,3] passt).
fn skill_priority(order: &[&'static str]) -> Vec<&'static str> {
    let mut counts = HashMap::new();
    let mut maxed = Vec::new();
    for &letter in order {
        if letter == "R" {
            continue;
        }
        let count = counts.entry(letter).or_insert(0);
        *count += 1;
        if *count == 5 {
            maxed.push(letter);
        }
    }
    for &letter in order {
        if letter != "R" && !maxed.contains(&letter) {
            maxed.push(letter);
        }
    }
    maxed.truncate(3);
    maxed
}

/// Tier-Buchstabe → Sortierrang (S < A < B < C < D), unbekannt ans Ende.
fn tier_rank(tier: &Value) -> u8 {
    match tier.as_str().unwrap_or("") {
        "S" => 0,
        "A" => 1,
        "B" => 2,
        "C" => 3,
        "D" => 4,
        _ => 9,
    }
}

/// Slug absichern: nur [A-Za-z0-9] ist im Widget gültig (Slugs wie „ahri",
/// „morgana"); alles andere lehnt ab, bevor ein Request gebaut wird.
fn gql_slug(slug: &str) -> anyhow::Result<String> {
    let slug = slug.trim();
    anyhow::ensure!(
        !slug.is_empty() && slug.len() <= 60 && slug.bytes().all(|c| c.is_ascii_alphanumeric()),
        "Mobalytics: ungültiger Champion-Slug"
    );
    Ok(slug.to_ascii_lowercase())
}

/// Item-ID-Liste aus einem GQL-Feld (`null`-Buckets, Nicht-Zahlen und die
/// Arena-Platzhalter-ID 0 entfallen).
fn ids_of(v: &Value) -> Vec<i64> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_i64().filter(|id| *id > 0))
                .collect()
        })
        .unwrap_or_default()
}

/// Reine Retry-Entscheidung (transportunabhängig testbar): 5xx transient,
/// 4xx (inkl. 429) deterministisch, kein HTTP-Status (Timeout/Connect)
/// transient — 1:1 die etablierte Semantik aus recommendations.rs.
fn is_transient(status: Option<u16>) -> bool {
    match status {
        Some(code) => (500..600).contains(&code),
        None => true,
    }
}

// ---- Transport ---------------------------------------------------------------

/// POST gegen den Widget-GQL-Endpunkt. Retry ausschließlich auf transiente
/// Fehler (5xx/Timeout/Connect, Budget `RETRY_ATTEMPTS`, Backoff 400/900 ms);
/// 4xx wird sofort mit Status + gekürztem Body gemeldet, nie wiederholt.
/// GQL-`errors[]` (z. B. BAD_REQUEST bei unbekanntem Slug) wird hier NICHT
/// geprüft — die Aufrufer entscheiden, ob null-Daten + errors ein Fehler ist.
async fn post_gql(payload: &str) -> anyhow::Result<Value> {
    let mut attempt = 0usize;
    loop {
        let request = http()
            .post(GQL_ENDPOINT)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .json(&json!({"query": payload}))
            .send()
            .await;
        match request {
            Ok(resp) => {
                if resp.status().is_success() {
                    return resp.json().await.context("Mobalytics JSON-Antwort");
                }
                let status = resp.status().as_u16();
                if !is_transient(Some(status)) {
                    let body = resp.text().await.unwrap_or_default();
                    let trimmed: String = body.chars().take(200).collect();
                    bail!("Mobalytics: HTTP {status} — {trimmed}");
                }
                if attempt < RETRY_ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(RETRY_BACKOFF_MS[attempt])).await;
                    attempt += 1;
                    continue;
                }
                let body = resp.text().await.unwrap_or_default();
                let trimmed: String = body.chars().take(200).collect();
                bail!("Mobalytics: HTTP {status} — {trimmed}");
            }
            Err(e) => {
                if !(e.is_timeout() || e.is_connect()) {
                    return Err(e.into());
                }
                if attempt >= RETRY_ATTEMPTS {
                    return Err(e.into());
                }
                tokio::time::sleep(Duration::from_millis(RETRY_BACKOFF_MS[attempt])).await;
                attempt += 1;
            }
        }
    }
}

/// GQL-Envelope prüfen: nicht-leere `errors[]` ist ein harter Fehler (das
/// Widget antwortet auf unbekannte Slugs mit 200 + BAD_REQUEST + null-Daten).
/// Rückgabe: das `data`-Objekt.
fn gql_data(v: &Value) -> anyhow::Result<&Value> {
    if let Some(errors) = v["errors"].as_array() {
        if let Some(first) = errors.first() {
            let message = first["message"]
                .as_str()
                .unwrap_or("unbekannter GQL-Fehler");
            bail!("Mobalytics: {message}");
        }
    }
    anyhow::ensure!(
        v["data"].is_object(),
        "Mobalytics: unerwartetes Antwortformat (data)"
    );
    Ok(&v["data"])
}

// ---- Normalisierer (rein, fixture-testbar) -----------------------------------

/// Kontext-Metadaten, die der Auto-Resolver für Herkunfts- und
/// Kompatibilitätsentscheidungen braucht: der TATSÄCHLICH abgefragte Rang
/// (nicht der angefragte), die tatsächlich gefilterte Region, der Modus und
/// die echte Populationsgröße. Nichts davon wird aus der Anfrage gespiegelt,
/// wenn der Adapter faktisch etwas anderes abgefragt hat.
fn context_metadata(queue: &str, tier_actual: &str, region_actual: &str, population: u64) -> Value {
    json!({
        "tier_actual": tier_actual,
        "region_actual": region_actual,
        "queue_actual": queue,
        "population": population,
        "populationUnit": "matches",
        "access": "public_widget_gql",
    })
}

/// Eine Runenseite aus `perks`: 9 Zahlen = 4 primäre + 2 sekundäre + 3
/// Shards. Ungültige Perks (ARENA liefert `[0]`/style 0) → keine Seite,
/// statt eine Phantom-Seite zu bauen.
fn rune_pages(perks: &Value) -> Vec<Value> {
    let ids = ids_of(&perks["IDs"]);
    if ids.len() < 9 {
        return Vec::new();
    }
    vec![json!({
        "runes": ids[0..4].to_vec(),
        "secondary": ids[4..6].to_vec(),
        "shards": ids[6..9].to_vec(),
        "pickRate": Value::Null,
        "winRate": Value::Null,
        "games": 0,
    })]
}

/// Build-Antwort in das gemeinsame Rec-Schema normalisieren. `position` ist
/// die bereits aufgelöste kanonische Rolle (SR) bzw. der Modus (ARAM/ARENA);
/// AUTO wird VORHER über die Tier-Populationen aufgelöst. Rein und testbar.
pub(crate) fn normalize_build(
    data: &Value,
    position: &str,
    queue: &str,
    tier_actual: &str,
    region_actual: &str,
) -> anyhow::Result<Value> {
    let build = &data["build"];
    if !build.is_object() {
        return Err(anyhow!("keine Build-Daten für diese Rolle/Modus"));
    }

    // Runen 4+2+3 (perks.IDs), Spells als 2er-Set, Skill-Order 18 → Buchstaben.
    let pages = rune_pages(&build["perks"]);
    let spells = ids_of(&build["spells"]);
    let order: Vec<&str> = ids_of(&build["skillOrder"])
        .iter()
        .filter_map(|n| skill_letter(*n))
        .collect();
    let skills = if order.is_empty() {
        Value::Null
    } else {
        json!({
            "priority": skill_priority(&order),
            "order": order,
            "pickRate": Value::Null,
            "winRate": Value::Null,
        })
    };

    // Buckets: Starter → starter; Core → core; FullBuild + Situational → late
    // (minus Core/FirstCore/Boots, dedupiert). Der Early-Bucket ist nach dem
    // etablierten Schema-Beschluss bewusst verworfen (kein „early"-Feld im
    // gemeinsamen Schema) — nur Boots werden daraus geerntet.
    let bucket = |name: &str| -> Vec<i64> {
        build["items"]
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|b| b["type"].as_str() == Some(name))
                    .map(|b| ids_of(&b["items"]))
            })
            .unwrap_or_default()
    };
    let starter = bucket("Starter");
    let early = bucket("Early");
    let core = bucket("Core");
    let full = bucket("FullBuild");
    let situational = bucket("Situational");
    let first_core = bucket("FirstCore");

    // Boots über die Allowlist aus ALLEN Buckets (Reihenfolge des Auftretens,
    // dedupiert) — Mobalytics hat keinen eigenen Boots-Bucket.
    let mut boots: Vec<i64> = Vec::new();
    for id in starter
        .iter()
        .chain(early.iter())
        .chain(core.iter())
        .chain(full.iter())
        .chain(situational.iter())
    {
        if BOOTS_IDS.contains(id) && !boots.contains(id) {
            boots.push(*id);
        }
    }

    if boots.iter().any(|id| !matches!(id, 1001 | 2422)) {
        boots.retain(|id| !matches!(id, 1001 | 2422));
    }
    let mut late: Vec<i64> = Vec::new();
    for id in full.iter().chain(situational.iter()) {
        if *id != 0
            && !late.contains(id)
            && !core.contains(id)
            && !first_core.contains(id)
            && !boots.contains(id)
        {
            late.push(*id);
        }
    }

    // Winrate nur aus echten wins/matchCount; wins=0 (ARENA liefert 0)
    // bedeutet „nicht geliefert", nicht 0 % — nichts erfinden.
    let wins = build["stats"]["wins"].as_f64().unwrap_or(0.0);
    let match_count = build["stats"]["matchCount"].as_i64().unwrap_or(0);
    let win_rate = if match_count > 0
        && wins >= 0.0
        && wins <= match_count as f64
        && !(queue == "ARENA" && wins == 0.0)
    {
        json!(wins / match_count as f64)
    } else {
        Value::Null
    };

    let set = |ids: Vec<i64>| json!({ "ids": ids, "pickRate": Value::Null, "winRate": Value::Null, "games": 0 });
    let patch = build["patch"].as_str().unwrap_or("");

    let mut out = json!({
        "provider": "mobalytics",
        "patch": patch,
        "position": position,
        "positions": [position],
        "tier": data["stats"]["tier"].as_str(),
        "stats": { "winRate": win_rate, "games": match_count },
        "runePages": pages,
        "spells": if spells.len() == 2 { vec![set(spells)] } else { Vec::new() },
        "skills": skills,
        "starter": if starter.is_empty() { Vec::new() } else { vec![set(starter)] },
        "boots": boots.into_iter().map(|id| set(vec![id])).collect::<Vec<_>>(),
        "core": if core.is_empty() { Vec::new() } else { vec![set(core)] },
        "late": late,
        "metadata": context_metadata(queue, tier_actual, region_actual, match_count.max(0) as u64),
    });

    // ARENA: Augments sind echte Zusatzdaten (id/wins/pickRate/matches) und
    // flachen dedupiert nach pickRate absteigend in einen Extra-Schlüssel —
    // das gemeinsame Schema wird nicht verformt, die Daten gehen nicht verloren.
    if let Some(options) = build["augmentOptions"].as_array() {
        let mut augments: Vec<Value> = Vec::new();
        for option in options {
            for aug in option["augments"].as_array().unwrap_or(&Vec::new()) {
                let id = aug["id"].as_i64().unwrap_or(0);
                if id == 0 {
                    continue;
                }
                if augments.iter().any(|a| a["id"].as_i64() == Some(id)) {
                    continue;
                }
                let awins = aug["wins"].as_f64().unwrap_or(0.0);
                let amatches = aug["matches"].as_f64().unwrap_or(0.0);
                augments.push(json!({
                    "id": id,
                    "pickRate": ratio(aug["pickRate"].as_f64().unwrap_or(0.0)),
                    "winRate": if amatches > 0.0 { json!(awins / amatches) } else { Value::Null },
                }));
            }
        }
        augments.sort_by(|a, b| {
            b["pickRate"]
                .as_f64()
                .partial_cmp(&a["pickRate"].as_f64())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        augments.truncate(12);
        if !augments.is_empty() {
            out["augments"] = json!(augments);
        }
    }

    Ok(out)
}

/// SR-Tier-Einzelzeile aus einer roleData-Row.
fn sr_tier_entry(champion_id: i64, role: &str, role_data: &Value) -> Option<Value> {
    let tier = role_data["champion"]["stats"]["tier"].as_str()?;
    let stats = &role_data["currentStats"];
    let games = stats["totalMatchCount"].as_i64().unwrap_or(0).max(0);
    Some(json!({
        "championId": champion_id,
        "tier": tier,
        "winRate": ratio(stats["winRate"].as_f64()?),
        "pickRate": ratio(stats["pickRate"].as_f64().unwrap_or(0.0)),
        "banRate": ratio(stats["banRate"].as_f64().unwrap_or(0.0)),
        "games": games,
        "rank": 0,
        "position": role,
    }))
}

/// SR-Bulk-Tierliste normalisieren: Tier je Rolle aus
/// `roleData[].champion.stats.tier` (das Top-Level-`tier` existiert im Schema
/// nicht — 422), Zahlen aus `currentStats`, `games = totalMatchCount`.
/// Rollenfilter Klient-seitig; ohne Rolle je Champion nur die meistgespielte
/// Rolle (größte Population), damit kein Champion fünfach erscheint —
/// identische Semantik zum dpm-Normalisierer. Rang = Position nach
/// (Tier-Buchstabe, Winrate). Rein und testbar.
pub(crate) fn normalize_sr_tier(
    data: &Value,
    role: Option<&str>,
    tier_actual: &str,
    region_actual: &str,
    champions: &HashMap<i64, ChampInfo>,
) -> anyhow::Result<Value> {
    let list = data["championsList"]["champions"]
        .as_array()
        .ok_or_else(|| anyhow!("unerwartetes Antwortformat (champions)"))?;
    let mut entries: Vec<Value> = Vec::new();
    let mut population: u64 = 0;
    for champion in list {
        let Some(id) = champion["id"].as_i64().filter(|id| *id > 0) else {
            continue;
        };
        let Some(rows) = champion["roleData"].as_array() else {
            continue;
        };
        let wanted = role.and_then(moba_role);
        let mut best: Option<(&Value, i64)> = None;
        for row in rows {
            let role_name = row["role"].as_str().unwrap_or("");
            let Some(canonical) = moba_role(role_name) else {
                continue;
            };
            let games = row["currentStats"]["totalMatchCount"].as_i64().unwrap_or(0);
            if let Some(w) = wanted {
                if canonical != w {
                    continue;
                }
                if let Some(mut entry) = sr_tier_entry(id, canonical, row) {
                    population += games.max(0) as u64;
                    entry["championId"] = json!(id);
                    entries.push(entry);
                }
            } else if best.is_none() || games > best.as_ref().map(|(_, g)| *g).unwrap_or(0) {
                best = Some((row, games));
            }
        }
        if role.is_none() || wanted.is_none() {
            if let Some((row, games)) = best {
                // Primär-Rolle des Champions (meiste Spiele) — eine Zeile.
                let role_name = row["role"].as_str().unwrap_or("");
                if let Some(canonical) = moba_role(role_name) {
                    if let Some(mut entry) = sr_tier_entry(id, canonical, row) {
                        population += games.max(0) as u64;
                        entry["championId"] = json!(id);
                        entries.push(entry);
                    }
                }
            }
        }
    }
    anyhow::ensure!(!entries.is_empty(), "keine Tier-Daten für diesen Filter");
    // Datenintegrität: Wenn die IDs gar nicht zur Champion-Map passen, ist das
    // kein „leerer Filter", sondern ein kaputtes Antwortformat.
    if !champions.is_empty() {
        let known = entries
            .iter()
            .filter(|e| champions.contains_key(&e["championId"].as_i64().unwrap_or(0)))
            .count();
        anyhow::ensure!(known > 0, "Champion-IDs passen nicht zur Data-Dragon-Map");
    }
    sort_and_rank(&mut entries);
    Ok(json!({
        "source": "mobalytics",
        "queue": "SR",
        "position": role,
        "patch": "",
        "updated": "",
        "champions": entries,
        "metadata": context_metadata("SR", tier_actual, region_actual, population),
    }))
}

/// Arena-Tierliste: Feld `items`, Zähler `totalMatches`, echte
/// `firstPlaceRate`/`avgPlacement` als Zusatzdaten je Eintrag. Rein und testbar.
pub(crate) fn normalize_arena_tier(
    data: &Value,
    region_actual: &str,
    champions: &HashMap<i64, ChampInfo>,
) -> anyhow::Result<Value> {
    let items = data["lol"]["arenaChampionsList"]["items"]
        .as_array()
        .ok_or_else(|| anyhow!("unerwartetes Antwortformat (arena items)"))?;
    let mut entries: Vec<Value> = Vec::new();
    let mut population: u64 = 0;
    for item in items {
        let Some(id) = item["id"].as_i64().filter(|id| *id > 0) else {
            continue;
        };
        let Some(tier) = item["tier"].as_str() else {
            continue;
        };
        let stats = &item["stats"];
        let games = stats["totalMatches"].as_i64().unwrap_or(0).max(0);
        population += games as u64;
        entries.push(json!({
            "championId": id,
            "tier": tier,
            "winRate": ratio(stats["winRate"].as_f64().unwrap_or(0.0)),
            "pickRate": ratio(stats["pickRate"].as_f64().unwrap_or(0.0)),
            "banRate": ratio(stats["banRate"].as_f64().unwrap_or(0.0)),
            "games": games,
            "rank": 0,
            "position": Value::Null,
            "firstPlaceRate": ratio(stats["firstPlaceRate"].as_f64().unwrap_or(0.0)),
            "avgPlacement": stats["avgPlacement"].as_f64().unwrap_or(0.0),
        }));
    }
    anyhow::ensure!(!entries.is_empty(), "keine Arena-Tier-Daten");
    if !champions.is_empty() {
        let known = entries
            .iter()
            .filter(|e| champions.contains_key(&e["championId"].as_i64().unwrap_or(0)))
            .count();
        anyhow::ensure!(known > 0, "Champion-IDs passen nicht zur Data-Dragon-Map");
    }
    sort_and_rank(&mut entries);
    Ok(json!({
        "source": "mobalytics",
        "queue": "ARENA",
        "position": Value::Null,
        "patch": "",
        "updated": "",
        "champions": entries,
        "metadata": context_metadata("ARENA", "all", region_actual, population),
    }))
}

/// Tier-Rang vergeben: Sortierung nach (Tier-Buchstabe S..D, Winrate desc,
/// Spiele desc), `rank` = Position + 1. Rein.
fn sort_and_rank(entries: &mut [Value]) {
    entries.sort_by(|a, b| {
        tier_rank(&a["tier"])
            .cmp(&tier_rank(&b["tier"]))
            .then_with(|| {
                b["winRate"]
                    .as_f64()
                    .unwrap_or(0.0)
                    .partial_cmp(&a["winRate"].as_f64().unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| {
                b["games"]
                    .as_i64()
                    .unwrap_or(0)
                    .cmp(&a["games"].as_i64().unwrap_or(0))
            })
    });
    for (i, entry) in entries.iter_mut().enumerate() {
        entry["rank"] = json!(i as i64 + 1);
    }
}

/// Primär-Rolle eines Champions aus der Tier-Antwort (meiste Spiele) —
/// Grundlage der AUTO-Auflösung für Builds. Rein.
fn primary_role(champion: &Value) -> Option<&str> {
    let rows = champion["roleData"].as_array()?;
    let mut best: Option<(&Value, i64)> = None;
    for row in rows {
        let games = row["currentStats"]["totalMatchCount"].as_i64().unwrap_or(0);
        if best.is_none() || games > best.as_ref().map(|(_, g)| *g).unwrap_or(0) {
            best = Some((row, games));
        }
    }
    let (row, _) = best?;
    let role = row["role"].as_str()?;
    moba_role(role)
}

// ---- Query-Bau ---------------------------------------------------------------

const BUILD_FIELDS: &str = "build { spells skillOrder skillMaxOrder items { type items } \
     perks { IDs style subStyle } stats { wins matchCount } patch }";

/// Build-Query (inline-Enums, live verifizierte Form). `role` fehlt für
/// ARAM/ARENA (Rolle weglassen = Auto-Primär, beides liefert echte Daten);
/// `rank`/`region` nur wo sie nachweislich greifen (ARAM rank ist ein
/// SR-Spiegel, ARENA hat einen eigenen Filter-Enum — dort weggelassen).
fn build_query(
    slug: &str,
    role: Option<&str>,
    rank: Option<&str>,
    region: Option<&str>,
    game_mode: &str,
) -> String {
    let mut filters = format!("slug: \"{slug}\"");
    if let Some(role) = role {
        filters.push_str(&format!(", role: {role}"));
    }
    if let Some(rank) = rank {
        filters.push_str(&format!(", rank: {rank}"));
    }
    if let Some(region) = region {
        filters.push_str(&format!(", region: {region}"));
    }
    filters.push_str(&format!(", gameMode: {game_mode}"));
    format!(
        "query {{ lol {{ champion(filters: {{ {filters} }}) {{ {BUILD_FIELDS} stats {{ tier }} }} }} }}"
    )
}

/// SR-Tier-Query: rank+region-only (kein `elo` — das überstimmt rank und
/// degradiert auf LOW/HIGH-Buckets; rank-only liefert die exakte Population).
/// Tier je Rolle aus roleData, Rollenfilter passiert Klient-seitig (Query-
/// Filter → 422).
const ARENA_TIER_QUERY: &str = "query { lol { arenaChampionsList { items { id tier \
     stats { winRate pickRate banRate totalMatches firstPlaceRate avgPlacement } } } } }";

/// SR-Tier-Query mit konkreten Enum-Werten bauen (Werte kommen ausschließlich
/// aus den Allowlist-Mappings).
fn sr_tier_query(rank: &str, region: Option<&str>) -> String {
    let mut filters = format!("rank: {rank}");
    if let Some(region) = region {
        filters.push_str(&format!(", region: {region}"));
    }
    format!("query {{ lol {{ championsList(filters: {{ {filters} }}) {{ champions {{ id roleData {{ role champion {{ stats {{ tier }} }} currentStats {{ winRate pickRate banRate totalMatchCount }} }} }} }} }} }}")
}

// ---- Einstiegspunkte (von recommendations.rs aufgerufen) ----------------------

/// Empfehlungs-Build von Mobalytics. `position` ist die kanonische Rolle
/// (TOP/JUNGLE/MID/ADC/SUPPORT), AUTO (Auflösung über die meistgespielte
/// Rolle) oder der Modus (ARAM/ARENA). Mayhem und Unbekanntes → Err, bevor
/// irgendein Request geht — keine stillen Ersatzdaten.
pub(crate) async fn build(
    slug: &str,
    champion_id: i64,
    position: &str,
    tier: &str,
    region: &str,
) -> anyhow::Result<Value> {
    let slug = gql_slug(slug)?;
    let pos = position.trim().to_ascii_uppercase();
    let region_actual = match moba_region(region) {
        Some(r) => r.to_string(),
        None => "GLOBAL".to_string(),
    };
    let region_filter = moba_region(region);

    let (role, game_mode, queue, rank, tier_actual) = match pos.as_str() {
        "ARAM" => (None, "ARAM", "ARAM", None, "all"),
        "ARENA" | "CHERRY" => (None, "ARENA", "ARENA", None, "all"),
        "MAYHEM" => bail!("Mobalytics unterstützt ARAM-Mayhem nicht"),
        "AUTO" => {
            // Primär-Rolle aus der Tier-Population desselben Rang-Filters
            // auflösen (eine zusätzliche Anfrage, danach rollen-genau —
            // dieselbe Disziplin wie beim dpm-AUTO-Pfad).
            let rank = moba_rank(tier);
            let list = post_gql(&sr_tier_query(rank, region_filter))
                .await
                .with_context(|| {
                    format!("Mobalytics AUTO-Auflösung für Champion {champion_id} ({slug})")
                })?;
            let data = gql_data(&list)?;
            let champion = data["lol"]["championsList"]["champions"]
                .as_array()
                .and_then(|a| a.iter().find(|c| c["id"].as_i64() == Some(champion_id)))
                .ok_or_else(|| {
                    anyhow!("Mobalytics: Champion {champion_id} nicht in den Tier-Daten")
                })?;
            let role = primary_role(champion)
                .ok_or_else(|| {
                    anyhow!("Mobalytics: keine Rollen-Population für Champion {champion_id}")
                })?
                .to_string();
            (Some(role), "SUMMONER_RIFT", "SR", Some(rank), rank)
        }
        role => {
            let Some(mapped) = moba_role(role) else {
                bail!("Mobalytics: unbekannte Rolle/Modus {role}");
            };
            (
                Some(mapped.to_string()),
                "SUMMONER_RIFT",
                "SR",
                Some(moba_rank(tier)),
                moba_rank(tier),
            )
        }
    };

    let query = build_query(
        &slug,
        role.as_deref(),
        rank,
        if queue == "SR" { region_filter } else { None },
        game_mode,
    );
    let response = post_gql(&query)
        .await
        .with_context(|| format!("Mobalytics Build für Champion {champion_id} ({slug})"))?;
    let data = gql_data(&response)?;
    let champion = data["lol"]["champion"]
        .as_object()
        .ok_or_else(|| anyhow!("keine Build-Daten für Champion {champion_id} ({slug})"))?;

    normalize_build(
        &json!({ "build": champion["build"], "stats": champion["stats"] }),
        if queue == "SR" {
            role.as_deref().unwrap_or("MID")
        } else {
            queue
        },
        queue,
        tier_actual,
        if queue == "SR" {
            &region_actual
        } else {
            "GLOBAL"
        },
    )
}

/// Tier-Liste von Mobalytics. SR über die rank-scoped Bulk-Liste (exakte
/// Population + echte Zahlen + Tier je Rolle), ARENA über die dedizierte
/// Arena-Liste. ARAM ist bewusst unsupported: `elo:ARAM` liefert live
/// nachweislich die SR-Zahlen wider (Ziggs „ARAM" 51.18 % == SR 51.18 %,
/// echter ARAM-Build 50.38 %) — solche Daten würden als ARAM-Meta
/// missgelabelt, also wird der Modus expliziert abgelehnt. Mayhem existiert
/// im Widget nicht (422).
pub(crate) async fn tier_list(
    queue: &str,
    role: Option<&str>,
    tier: &str,
    region: &str,
    champions: &HashMap<i64, ChampInfo>,
) -> anyhow::Result<Value> {
    let queue = queue.trim().to_ascii_uppercase();
    let region_actual = match moba_region(region) {
        Some(r) => r.to_string(),
        None => "GLOBAL".to_string(),
    };
    match queue.as_str() {
        "SR" => {
            let rank = moba_rank(tier);
            let query = sr_tier_query(rank, moba_region(region));
            let response = post_gql(&query).await.context("Mobalytics Tier-Liste")?;
            let data = gql_data(&response)?;
            normalize_sr_tier(&data["lol"], role, rank, &region_actual, champions)
        }
        "ARENA" | "CHERRY" => {
            let response = post_gql(ARENA_TIER_QUERY)
                .await
                .context("Mobalytics Arena-Tier-Liste")?;
            let data = gql_data(&response)?;
            normalize_arena_tier(data, "GLOBAL", champions)
        }
        "ARAM" => Err(anyhow!(
            "Mobalytics liefert keine ARAM-Tier-Liste (die ARAM-Kennzahlen des \
             Widgets spiegeln nachweislich die SR-Population wider)"
        )),
        "MAYHEM" => Err(anyhow!(
            "Mobalytics unterstützt ARAM-Mayhem nicht (kein GameMode im Widget)"
        )),
        other => Err(anyhow!("Mobalytics: unbekannter Modus {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_preserves_recipe_and_full_skill_sequence() {
        let fixture: Value =
            serde_json::from_str(include_str!("fixtures/mobalytics_gql_build.json")).unwrap();
        let out = normalize_build(
            &fixture["data"]["lol"]["champion"],
            "MID",
            "SR",
            "EmeraldPlus",
            "GLOBAL",
        )
        .unwrap();
        assert_eq!(out["spells"][0]["ids"], json!([4, 12]));
        assert_eq!(
            out["runePages"][0]["runes"],
            json!([8112, 8139, 8140, 8106])
        );
        assert_eq!(out["skills"]["order"].as_array().unwrap().len(), 18);
        assert_eq!(out["skills"]["priority"], json!(["Q", "W", "E"]));
        assert_eq!(
            out["boots"],
            json!([{"ids":[3020],"pickRate":null,"winRate":null,"games":0}])
        );
        assert_eq!(out["core"][0]["ids"], json!([3118, 3020, 4645]));
        assert!(out["spells"][0]["winRate"].is_null());
    }

    #[test]
    fn role_filter_keeps_native_ids_and_small_percentages() {
        let data = json!({"championsList":{"champions":[{"id":103,"roleData":[
            {"role":"MID","champion":{"stats":{"tier":"S"}},"currentStats":{"winRate":51.0,"pickRate":0.5,"banRate":0.2,"totalMatchCount":2000}},
            {"role":"SUPPORT","champion":{"stats":{"tier":"D"}},"currentStats":{"winRate":40.0,"pickRate":0.01,"banRate":0.2,"totalMatchCount":40}}
        ]}]}});
        let out = normalize_sr_tier(&data, Some("MID"), "EmeraldPlus", "GLOBAL", &HashMap::new())
            .unwrap();
        assert_eq!(out["champions"].as_array().unwrap().len(), 1);
        assert_eq!(out["champions"][0]["championId"], 103);
        assert_eq!(out["champions"][0]["pickRate"], 0.005);
        assert_eq!(out["champions"][0]["banRate"], 0.002);
    }

    #[test]
    fn bad_or_empty_results_cannot_become_recommendations() {
        assert!(gql_data(&json!({"errors":[{"message":"BAD_REQUEST"}],"data":null})).is_err());
        assert!(normalize_build(&json!({"build":null}), "MID", "SR", "All", "GLOBAL").is_err());
        assert!(normalize_sr_tier(
            &json!({"championsList":{"champions":[]}}),
            None,
            "All",
            "GLOBAL",
            &HashMap::new()
        )
        .is_err());
        assert!(gql_slug("ahri\") }").is_err());
        assert!(!is_transient(Some(429)));
        assert!(is_transient(Some(503)));
    }

    #[tokio::test]
    #[ignore = "öffentliche Widget-Schnittstelle; expliziter Live-Smoke"]
    async fn live_widget_build_and_tier() {
        let build = build("Ahri", 103, "MID", "emerald", "EUW").await.unwrap();
        assert_eq!(build["position"], "MID");
        assert_eq!(build["metadata"]["region_actual"], "EUW");
        assert!(!build["core"].as_array().unwrap().is_empty());
        let tiers = tier_list("SR", Some("MID"), "emerald", "EUW", &HashMap::new())
            .await
            .unwrap();
        assert!(tiers["champions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["championId"] == 103));
    }
}
