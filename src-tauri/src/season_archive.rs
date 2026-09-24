//! Saison-Archiv eines Beschwörers aus der öffentlichen op.gg-Profilseite.
//!
//! Die LCU kennt nur den aktuellen Stand und das Vorjahresende; jede frühere
//! Saison-Platzierung (S4 … S2024, inklusive Splits) liefert nur die
//! öffentliche Stats-Seite. Gleiche Quelle und dieselbe Read-only-Politik wie
//! die op.gg-Build-/Tier-Adapter: ein GET auf die HTML-Seite, keine
//! Anmeldung, kein Key, nichts wird geschrieben.
//!
//! Live verifizierte Struktur (2026-09-08): die Seite ist eine Next.js-App;
//! ihre Server-Komponenten-Daten liegen in `self.__next_f.push([1,"…"])`-
//! Stücken. Zusammengesetzt enthält der Strom das Array
//! `"data":[{"season":"S2024 S2","rank_entries":{"rank_info":{"value":"GOLD",
//! "division":4,"lp":"0"}}}, …]` — die Solo/Duo-Endstände je Saison bzw.
//! Split. Ältere Saisons sind numerisch (`S9` = 2019), neuere als Jahr.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::lock_ext::LockExt;

/// Ein abgeschlossener Eintrag: Saison (Jahr), optionaler Split, Rang.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ArchiveEntry {
    pub season: String,
    pub split: Option<u8>,
    pub tier: String,
    pub division: Option<String>,
    pub lp: Option<i64>,
}

const CACHE_TTL: Duration = Duration::from_secs(6 * 60 * 60);

/// App-Region (LCU `region-locale`/Settings) → op.gg-Pfadpräfix. Unbekannt ⇒
/// keine Anfrage (kein geratener Server).
pub(crate) fn opgg_region(region: &str) -> Option<&'static str> {
    Some(match region.trim().to_ascii_uppercase().as_str() {
        "EUW" | "EUW1" => "euw",
        "EUNE" | "EUN1" => "eune",
        "NA" | "NA1" => "na",
        "KR" => "kr",
        "BR" | "BR1" => "br",
        "JP" | "JP1" => "jp",
        "LAN" | "LA1" => "lan",
        "LAS" | "LA2" => "las",
        "OCE" | "OC1" => "oce",
        "TR" | "TR1" => "tr",
        "RU" => "ru",
        "SG" | "SG2" => "sg",
        "PH" | "PH2" => "ph",
        "TW" | "TW2" => "tw",
        "VN" | "VN2" => "vn",
        "TH" | "TH2" => "th",
        "ME" | "ME1" => "me",
        _ => return None,
    })
}

/// `"S2024 S2"` → (2024, Split 2); `"S9 "` → (2019, kein Split). Alles andere
/// (leer, unbekanntes Format) ⇒ None.
fn parse_season_label(label: &str) -> Option<(String, Option<u8>)> {
    let mut parts = label.split_whitespace();
    let season = parts.next()?.strip_prefix('S')?;
    let number: u32 = season.parse().ok()?;
    let year = if number <= 20 { 2010 + number } else { number };
    let split = parts
        .next()
        .and_then(|s| s.strip_prefix('S'))
        .and_then(|s| s.parse::<u8>().ok());
    Some((year.to_string(), split))
}

fn division_label(value: &Value) -> Option<String> {
    let n = value
        .as_i64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))?;
    Some(
        match n {
            1 => "I",
            2 => "II",
            3 => "III",
            4 => "IV",
            5 => "V",
            _ => return None,
        }
        .to_string(),
    )
}

/// Reine Zerlegung des zusammengesetzten Server-Datenstroms. Unbekannte
/// Zeilen (Unranked, fehlende Saison) entfallen; nichts wird erfunden.
pub(crate) fn parse_archive(flight: &str) -> Vec<ArchiveEntry> {
    let Some(start) = flight.find("\"data\":[{\"season\":\"S") else {
        return Vec::new();
    };
    let Some(open) = flight[start..].find('[').map(|i| start + i) else {
        return Vec::new();
    };
    let mut depth = 0i32;
    let mut end = None;
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in flight[open..].char_indices() {
        if in_string {
            match c {
                '\\' if !escaped => escaped = true,
                '"' if !escaped => in_string = false,
                _ => escaped = false,
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(open + i + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(end) = end else {
        return Vec::new();
    };
    let Ok(rows) = serde_json::from_str::<Vec<Value>>(&flight[open..end]) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let (season, split) = parse_season_label(row["season"].as_str()?)?;
            let info = &row["rank_entries"]["rank_info"];
            let tier = info["value"].as_str()?.trim().to_ascii_uppercase();
            if tier.is_empty() || tier == "UNRANKED" {
                return None;
            }
            Some(ArchiveEntry {
                season,
                split,
                tier,
                division: division_label(&info["division"]),
                lp: info["lp"]
                    .as_i64()
                    .or_else(|| info["lp"].as_str().and_then(|s| s.trim().parse().ok())),
            })
        })
        .collect()
}

/// Die `self.__next_f.push([1,"…"])`-Stücke sind JSON-String-Literale; sie
/// werden entschachtelt und in Seitenreihenfolge verkettet.
pub(crate) fn flight_stream(html: &str) -> String {
    const MARK: &str = "self.__next_f.push([1,\"";
    let mut out = String::new();
    let mut rest = html;
    while let Some(pos) = rest.find(MARK) {
        rest = &rest[pos + MARK.len() - 1..]; // ab dem öffnenden Anführungszeichen
        let mut end = None;
        let mut escaped = false;
        for (i, c) in rest.char_indices().skip(1) {
            match c {
                '\\' if !escaped => escaped = true,
                '"' if !escaped => {
                    end = Some(i + 1);
                    break;
                }
                _ => escaped = false,
            }
        }
        let Some(end) = end else { break };
        if let Ok(chunk) = serde_json::from_str::<String>(&rest[..end]) {
            out.push_str(&chunk);
        }
        rest = &rest[end..];
    }
    out
}

/// Saison-Ränge (Solo/Duo) im Frontend-Format: pro Saison der Endstand ohne
/// `split`, frühere Splits derselben Saison als untergeordnete Zeilen.
pub(crate) fn to_rows(entries: &[ArchiveEntry]) -> Vec<Value> {
    let mut by_season: HashMap<&str, Vec<&ArchiveEntry>> = HashMap::new();
    for e in entries {
        by_season.entry(e.season.as_str()).or_default().push(e);
    }
    let mut out = Vec::new();
    for (season, mut list) in by_season {
        list.sort_by_key(|e| e.split.unwrap_or(0));
        let last = list.len() - 1;
        for (i, e) in list.iter().enumerate() {
            let mut row = json!({
                "queue": "solo",
                "season": season,
                "tier": e.tier,
                "current": false,
                "source": "op.gg",
            });
            if let Some(d) = &e.division {
                row["division"] = json!(d);
            }
            if let Some(lp) = e.lp {
                row["lp"] = json!(lp);
            }
            if i != last {
                if let Some(split) = e.split {
                    row["split"] = json!(split);
                }
            }
            out.push(row);
        }
    }
    out.sort_by(|a, b| {
        a["season"]
            .as_str()
            .cmp(&b["season"].as_str())
            .then(a["split"].as_u64().cmp(&b["split"].as_u64()))
    });
    out
}

type ArchiveCache = HashMap<String, (Instant, Vec<ArchiveEntry>)>;
static CACHE: LazyLock<Mutex<ArchiveCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Deckel für den Cache: Profil-Lookups sind nutzergesteuert und der
/// Key-Raum (Beschwörer-Identitäten) unbeschränkt — der älteste Eintrag
/// weicht, statt dass der RAM mit wächst.
const CACHE_CAP: usize = 64;

/// In-Flight-Koaleszenz mit Weak-Referenzen (source_lock-Muster aus
/// recommendations.rs): sobald der letzte Wartende den Lock freigibt,
/// verschwindet der Eintrag — keine Map, die mit Summoner-Keys wächst.
static FETCH_LOCKS: LazyLock<
    Mutex<HashMap<String, std::sync::Weak<futures_util::lock::Mutex<()>>>>,
> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn fetch_lock(key: &str) -> std::sync::Arc<futures_util::lock::Mutex<()>> {
    let mut locks = FETCH_LOCKS.lock_recover();
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(key).and_then(std::sync::Weak::upgrade) {
        return lock;
    }
    let lock = std::sync::Arc::new(futures_util::lock::Mutex::new(()));
    locks.insert(key.to_owned(), std::sync::Arc::downgrade(&lock));
    lock
}

/// Archiv für `gameName#tagLine` in `region` laden (6 h gecacht). Fehler und
/// unbekannte Regionen ⇒ leer — die LCU-Ränge bleiben davon unberührt.
pub(crate) async fn fetch(region: &str, game_name: &str, tag_line: &str) -> Vec<ArchiveEntry> {
    let Some(prefix) = opgg_region(region) else {
        return Vec::new();
    };
    if game_name.trim().is_empty() || tag_line.trim().is_empty() {
        return Vec::new();
    }
    let key = format!("{prefix}/{}#{}", game_name.trim(), tag_line.trim()).to_lowercase();
    if let Some((at, entries)) = CACHE.lock_recover().get(&key) {
        if at.elapsed() < CACHE_TTL {
            return entries.clone();
        }
    }
    // In-Flight: parallele Aufrufe desselben Profils warten hier und rutschen
    // in die wiederholte Cache-Prüfung, statt die Seite redundant zu ziehen.
    let request_lock = fetch_lock(&key);
    let _guard = request_lock.lock().await;
    if let Some((at, entries)) = CACHE.lock_recover().get(&key) {
        if at.elapsed() < CACHE_TTL {
            return entries.clone();
        }
    }
    let url = format!(
        "https://op.gg/lol/summoners/{prefix}/{}-{}",
        crate::local_http::url_encode(game_name.trim()),
        crate::local_http::url_encode(tag_line.trim())
    );
    let html = match crate::recommendations::http()
        .get(&url)
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
        .and_then(|r| r.error_for_status())
    {
        Ok(response) => match response.text().await {
            Ok(text) => text,
            Err(_) => return Vec::new(),
        },
        Err(_) => return Vec::new(),
    };
    let entries = parse_archive(&flight_stream(&html));
    {
        let mut cache = CACHE.lock_recover();
        if cache.len() >= CACHE_CAP && !cache.contains_key(&key) {
            if let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(k, _)| k.clone())
            {
                cache.remove(&oldest);
            }
        }
        cache.insert(key, (Instant::now(), entries.clone()));
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLIGHT: &str = r#"…"children":"Top tier"}]]}]]}],["$","$L80",null,{"data":[{"season":"S2024 S2","rank_entries":{"high_rank_info":{"tier":"","value":"Unranked","division":"$undefined","lp":null},"rank_info":{"tier":"gold 4","value":"GOLD","division":4,"lp":"0"}}},{"season":"S2024 S1","rank_entries":{"rank_info":{"tier":"platinum 4","value":"PLATINUM","division":4,"lp":"62"}}},{"season":"S2022 ","rank_entries":{"rank_info":{"value":"GOLD","division":4,"lp":"18"}}},{"season":"S9 ","rank_entries":{"rank_info":{"value":"GOLD","division":1,"lp":"47"}}},{"season":"S4 ","rank_entries":{"rank_info":{"value":"SILVER","division":5,"lp":null}}},{"season":"S3 ","rank_entries":{"rank_info":{"value":"Unranked","division":"$undefined","lp":null}}}]}]"#;

    #[test]
    fn archive_rows_become_season_ends_with_subordinate_splits() {
        let entries = parse_archive(FLIGHT);
        assert_eq!(entries.len(), 5, "Unranked-Zeilen entfallen");
        let rows = to_rows(&entries);
        let seasons: Vec<&str> = rows.iter().map(|r| r["season"].as_str().unwrap()).collect();
        assert_eq!(seasons, ["2014", "2019", "2022", "2024", "2024"]);
        // 2024: Split 1 untergeordnet, Split 2 ist der Saison-Endstand.
        let s1 = rows
            .iter()
            .find(|r| r["season"] == "2024" && r["split"] == 1)
            .unwrap();
        assert_eq!(s1["tier"], "PLATINUM");
        assert_eq!(s1["division"], "IV");
        assert_eq!(s1["lp"], 62);
        let end = rows
            .iter()
            .find(|r| r["season"] == "2024" && r.get("split").is_none())
            .unwrap();
        assert_eq!(end["tier"], "GOLD");
        // Alte Nummerierung wird zum Kalenderjahr; fehlende LP bleiben weg.
        let s4 = rows.iter().find(|r| r["season"] == "2014").unwrap();
        assert_eq!(s4["division"], "V");
        assert!(s4.get("lp").is_none());
        assert!(rows
            .iter()
            .all(|r| r["queue"] == "solo" && r["source"] == "op.gg" && r["current"] == false));
    }

    #[test]
    fn flight_chunks_are_unescaped_and_joined() {
        let html = r#"<script>self.__next_f.push([1,"a\"b"])</script><script>self.__next_f.push([1,"\u00e9c"])</script>"#;
        assert_eq!(flight_stream(html), "a\"béc");
        assert!(parse_archive("no data here").is_empty());
        assert!(
            parse_archive("\"data\":[{\"season\":\"S2024\"").is_empty(),
            "unvollständig ⇒ leer"
        );
    }

    #[test]
    fn regions_map_only_to_known_servers() {
        assert_eq!(opgg_region("EUW"), Some("euw"));
        assert_eq!(opgg_region("la1"), Some("lan"));
        assert_eq!(opgg_region("GLOBAL"), None);
        assert_eq!(
            parse_season_label("S2025 S3"),
            Some(("2025".into(), Some(3)))
        );
        assert_eq!(parse_season_label("S10 "), Some(("2020".into(), None)));
        assert_eq!(parse_season_label("Season"), None);
    }

    /// Öffentliche Seite; expliziter Live-Smoke gegen das echte Profil.
    #[tokio::test]
    #[ignore = "öffentliche op.gg-Seite; expliziter Live-Smoke"]
    async fn live_archive_lists_every_finished_season() {
        let entries = fetch("EUW", "Zeptarus", "EUW").await;
        assert!(entries.len() >= 5, "Archiv leer: {entries:?}");
        assert!(entries
            .iter()
            .any(|e| e.season == "2024" && e.split == Some(2)));
        assert!(entries.iter().any(|e| e.season == "2019"));
    }
}
