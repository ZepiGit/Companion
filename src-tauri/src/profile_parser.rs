//! Reine Transformationen von LCU-JSON auf die Frontend-Verträge.
//!
//! Kein I/O, kein Zustand, kein `AppHandle` — jede Funktion hier ist allein aus
//! ihren Argumenten heraus testbar. Das ist der Grund für das eigene Modul: der
//! Netzteil (`lcu_client`) und die Fenstersteuerung ändern sich häufig, diese
//! Abbildungen dagegen nur, wenn Riot das Antwortformat ändert.
//!
//! Degradationsregel durchgängig: fehlt ein Feld, wird es WEGGELASSEN, nie
//! erfunden — leere bzw. 0-Slots bei Items, Spells und Perks fallen raus.

use serde_json::{json, Value};

/// Aus der LCU-Match-History (best-effort, read-only) die Zusatz-Stats eines
/// Spielers ziehen: Form (Winrate der letzten 10), sowie Winrate + Ø-KDA auf
/// dem aktuell gepickten Champion (aus den jüngsten Spielen). Fehlt etwas,
/// bleibt das Feld weg — es wird nichts erfunden. Modular erweiterbar.
pub(crate) fn parse_match_history(mh: &Value, puuid: &str, champion_id: i64) -> Value {
    let Some(games) = mh["games"]["games"].as_array() else {
        return Value::Null;
    };
    let (mut recent_w, mut recent_n, mut recent_known) = (0i64, 0i64, 0i64);
    let (mut cw, mut cl, mut cg, mut ckda) = (0i64, 0i64, 0i64, 0i64);
    let (mut ck, mut cd, mut ca) = (0i64, 0i64, 0i64);
    let mut ordered: Vec<&Value> = games.iter().collect();
    ordered.sort_by_key(|g| std::cmp::Reverse(g["gameCreation"].as_i64().unwrap_or(0)));
    let mut seen = std::collections::HashSet::new();
    for game in ordered {
        let pid = game["participantIdentities"]
            .as_array()
            .and_then(|ids| {
                ids.iter()
                    .find(|pi| pi["player"]["puuid"].as_str() == Some(puuid))
            })
            .and_then(|pi| pi["participantId"].as_i64());
        let Some(pid) = pid else {
            continue;
        };
        let Some(part) = game["participants"]
            .as_array()
            .and_then(|ps| ps.iter().find(|p| p["participantId"].as_i64() == Some(pid)))
        else {
            continue;
        };
        if let Some(id) = game["gameId"].as_i64() {
            if !seen.insert(id) {
                continue;
            }
        }
        let stats = &part["stats"];
        let win = stats["win"].as_bool();
        if recent_n < 10 {
            recent_n += 1;
            if let Some(win) = win {
                recent_known += 1;
                recent_w += i64::from(win);
            }
        }
        if part["championId"].as_i64() == Some(champion_id) {
            cg += 1;
            if let Some(win) = win {
                if win {
                    cw += 1;
                } else {
                    cl += 1;
                }
            }
            if let (Some(k), Some(d), Some(a)) = (
                stats["kills"].as_i64(),
                stats["deaths"].as_i64(),
                stats["assists"].as_i64(),
            ) {
                if k >= 0 && d >= 0 && a >= 0 {
                    ckda += 1;
                    ck += k;
                    cd += d;
                    ca += a;
                }
            }
        }
    }
    let mut out = json!({});
    if recent_n > 0 {
        out["recentGames"] = json!(recent_n);
        out["recentResultGames"] = json!(recent_known);
        if recent_known == recent_n {
            out["recentWinRate"] = json!(recent_w as f64 / recent_n as f64);
        }
    }
    if cg > 0 {
        out["champGames"] = json!(cg);
        out["champResultGames"] = json!(cw + cl);
        if cw + cl == cg {
            out["champWins"] = json!(cw);
            out["champLosses"] = json!(cl);
        }
        out["champKdaGames"] = json!(ckda);
        if ckda > 0 {
            out["champKda"] = json!({ "k": ck as f64 / ckda as f64, "d": cd as f64 / ckda as f64, "a": ca as f64 / ckda as f64 });
        }
    }
    out
}

/// Eine Ranked-Queue (Solo/Flex) auf das Frontend-Schema abbilden. Unranked
/// (Tier ""/"NONE"/"UNRANKED") ⇒ None, damit die Queue ganz wegfällt (nichts
/// erfinden). Fehlende Einzelfelder werden weggelassen; "NA" als Division
/// (Master+ kennt keine) zählt als fehlend.
pub(crate) fn ranked_queue(q: &Value) -> Option<Value> {
    let tier = q["tier"].as_str().unwrap_or("");
    if tier.is_empty() || tier == "NONE" || tier == "UNRANKED" {
        return None;
    }
    let mut e = serde_json::Map::new();
    e.insert("tier".into(), json!(tier));
    if let Some(d) = q["division"]
        .as_str()
        .filter(|x| !x.is_empty() && *x != "NA")
    {
        e.insert("division".into(), json!(d));
    }
    if let Some(lp) = q["leaguePoints"].as_i64() {
        e.insert("lp".into(), json!(lp));
    }
    if let Some(w) = q["wins"].as_i64() {
        e.insert("wins".into(), json!(w));
    }
    if let Some(l) = q["losses"].as_i64() {
        e.insert("losses".into(), json!(l));
    }
    // Vorsaison-Abschluss: Tier weglassen bei leer/"NONE"/"UNRANKED". Division
    // hängt am Tier — nur einfügen, wenn ein Vorsaison-Tier steht und nicht "NA".
    if let Some(pt) = q["previousSeasonEndTier"]
        .as_str()
        .filter(|x| !x.is_empty() && *x != "NONE" && *x != "UNRANKED")
    {
        e.insert("prevSeasonEndTier".into(), json!(pt));
        if let Some(pd) = q["previousSeasonEndDivision"]
            .as_str()
            .filter(|x| !x.is_empty() && *x != "NA")
        {
            e.insert("prevSeasonEndDivision".into(), json!(pd));
        }
    }
    Some(Value::Object(e))
}

/// Runen eines Teilnehmers in den vollen Frontend-Vertrag abbilden:
/// `runes: { keystone, primary: [ids], secondary: [ids], primaryStyle,
/// secondaryStyle, shards: [offense, flex, defense] }`.
///
/// Die LCU liefert je nach Endpunkt/Alter zwei Formen, beide defensiv lesen:
///   A) modern — `participants[].perks { perkIds[], perkPrimaryStyle,
///      perkSubStyle, statPerks { offense, flex, defense } }`. `perkIds` kann
///      6 Einträge (Runen) oder 9 (Runen + Shards am Ende) tragen; Stat-Shards
///      (ID-Bereich 5000–5999) werden in jedem Fall abgetrennt.
///   B) Legacy — `participants[].stats { perk0..perk5, perkPrimaryStyle
///      (oder perkStyle), perkSubStyle, statPerkOffense/Flex/Defense }`
///      (Form der Match-History v1).
///
/// Die Nicht-Shard-Perks liegen in fester Reihenfolge vor — Keystone, 3
/// Primär-Runen, 2 Sekundär-Runen —, die Trennung ist rein positional (die
/// LCU liefert keine Baumzuordnung je Einzelrune mehr mit). Shard-Reihenfolge
/// im Vertrag: [offense, flex, defense], identisch zur Empfehlungs-Spalte.
/// Fehlt alles, kommt `None` (Feld ganz weg — Degradationsregel).
pub(crate) fn parse_participant_runes(p: &Value) -> Option<Value> {
    // Match-V5 benennt die beiden Bäume; eine unvollständige Primärseite
    // darf deshalb niemals Sekundär-Runen in primäre Slots verschieben.
    if let Some(styles) = p["perks"]["styles"]
        .as_array()
        .filter(|styles| !styles.is_empty())
    {
        let mut runes = serde_json::Map::new();
        for (description, field, style_field) in [
            ("primaryStyle", "primary", "primaryStyle"),
            ("subStyle", "secondary", "secondaryStyle"),
        ] {
            if let Some(style) = styles
                .iter()
                .find(|s| s["description"].as_str() == Some(description))
            {
                let ids: Vec<i64> = style["selections"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s["perk"].as_i64().filter(|id| *id > 0))
                    .collect();
                if field == "primary" {
                    if let Some(id) = ids.first() {
                        runes.insert("keystone".into(), json!(id));
                    }
                }
                if !ids.is_empty() {
                    runes.insert(field.into(), json!(ids));
                }
                if let Some(id) = style["style"].as_i64().filter(|id| *id > 0) {
                    runes.insert(style_field.into(), json!(id));
                }
            }
        }
        let shards: Vec<i64> = ["offense", "flex", "defense"]
            .into_iter()
            .filter_map(|key| p["perks"]["statPerks"][key].as_i64().filter(|id| *id > 0))
            .collect();
        if !shards.is_empty() {
            runes.insert("shards".into(), json!(shards));
        }
        return (!runes.is_empty()).then_some(Value::Object(runes));
    }
    // Form A (modern): geschlossene perks-Struktur am Teilnehmer.
    let modern_ids: Vec<i64> = p["perks"]["perkIds"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_i64())
                .filter(|&v| v > 0)
                .collect()
        })
        .unwrap_or_default();
    // Form B (Legacy): flache perk0..perk5-Felder in stats.
    let legacy_ids: Vec<i64> = (0..=5)
        .filter_map(|i| p["stats"][format!("perk{i}")].as_i64())
        .filter(|&v| v > 0)
        .collect();

    let stats = &p["stats"];
    let perks = &p["perks"];
    let (rune_ids, mut shards, primary_style, secondary_style) = if !modern_ids.is_empty() {
        // Shards können in perkIds versteckt sein (9er-Form) ODER benannt in
        // statPerks stehen — beides abgreifen, Duplikate filtern wir unten.
        // Achtung Bereichslogik: Runen-IDs liegen bei 8000+, Stat-Shards im
        // Block 5000–5999 — der Shard-Test ist ein Bereich, kein ≥-Vergleich.
        let (runes, inline_shards): (Vec<i64>, Vec<i64>) = modern_ids
            .into_iter()
            .partition(|&v| !(5000..6000).contains(&v));
        let named_shards: Vec<i64> = ["offense", "flex", "defense"]
            .into_iter()
            .filter_map(|key| perks["statPerks"][key].as_i64().filter(|id| *id > 0))
            .collect();
        // Derselbe Shard in zwei Slots ist zulässig; nur die doppelte Quelle
        // (inline + benannt), nicht die Werte innerhalb einer Seite deduplizieren.
        let shards = if named_shards.is_empty() {
            inline_shards
        } else {
            named_shards
        };
        (
            runes,
            shards,
            perks["perkPrimaryStyle"].as_i64().filter(|&v| v > 0),
            perks["perkSubStyle"].as_i64().filter(|&v| v > 0),
        )
    } else if !legacy_ids.is_empty() {
        // perkPrimaryStyle ist der dokumentierte Name der Match-History v1;
        // perkStyle ist die ältere Variante desselben Felds — beide zulassen.
        let primary = stats["perkPrimaryStyle"]
            .as_i64()
            .filter(|&v| v > 0)
            .or_else(|| stats["perkStyle"].as_i64().filter(|&v| v > 0));
        let mut shards = Vec::new();
        for key in ["statPerkOffense", "statPerkFlex", "statPerkDefense"] {
            if let Some(v) = stats[key].as_i64().filter(|&v| v > 0) {
                shards.push(v);
            }
        }
        (
            legacy_ids,
            shards,
            primary,
            stats["perkSubStyle"].as_i64().filter(|&v| v > 0),
        )
    } else {
        return None;
    };
    // Shards auf die Vertragslänge deckeln — mehr als drei kann das UI nicht
    // zeigen (und mehr liefert die LCU auch nicht).
    shards.truncate(3);

    let mut runes = serde_json::Map::new();
    if let Some(&keystone) = rune_ids.first() {
        runes.insert("keystone".into(), json!(keystone));
    }
    // Positionale Trennung: die ersten 4 Nicht-Shard-Perks gehören in den
    // Primärbaum (Keystone + 3 Slot-Reihen), die nächsten 2 in den Sekundär-
    // baum. Kürzere Listen (Teilnehmer ohne volle Runenseite) werden nicht
    // hochgefüllt — nichts erfinden.
    let primary_len = rune_ids.len().min(4);
    if primary_len > 0 {
        let primary: Vec<Value> = rune_ids[..primary_len].iter().map(|&v| json!(v)).collect();
        runes.insert("primary".into(), json!(primary));
    }
    let secondary: Vec<Value> = rune_ids[primary_len..]
        .iter()
        .take(2)
        .map(|&v| json!(v))
        .collect();
    if !secondary.is_empty() {
        runes.insert("secondary".into(), json!(secondary));
    }
    if let Some(ps) = primary_style {
        runes.insert("primaryStyle".into(), json!(ps));
    }
    if let Some(ss) = secondary_style {
        runes.insert("secondaryStyle".into(), json!(ss));
    }
    if !shards.is_empty() {
        let shard_values: Vec<Value> = shards.iter().map(|&v| json!(v)).collect();
        runes.insert("shards".into(), json!(shard_values));
    }
    if runes.is_empty() {
        None
    } else {
        Some(Value::Object(runes))
    }
}

/// Match-History der LCU auf die Profilliste abbilden: neueste zuerst (explizit
/// nach gameCreation absteigend — siehe parse_match_history, LCU-Reihenfolge ist
/// nicht garantiert), maximal 50 (Profilfenster, Nutzerwunsch 2026-08: „Last 50
/// games" wie im OpenDesign-Referenzlayout). Der eigene Teilnehmer wird wie dort
/// über participantIdentities→participantId aufgelöst; findet er sich nicht, fällt
/// das Spiel weg. Degradationsregel: fehlt ein Feld, wird es weggelassen; cs
/// wird nur aus zwei belegten Minion-Feldern berechnet.
pub(crate) fn parse_profile_matches(mh: &Value, puuid: &str) -> Vec<Value> {
    let Some(games) = mh["games"]["games"].as_array() else {
        return Vec::new();
    };
    let mut ordered: Vec<&Value> = games.iter().collect();
    ordered.sort_by_key(|g| std::cmp::Reverse(g["gameCreation"].as_i64().unwrap_or(0)));
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for game in ordered {
        let pid = game["participantIdentities"]
            .as_array()
            .and_then(|ids| {
                ids.iter()
                    .find(|pi| pi["player"]["puuid"].as_str() == Some(puuid))
            })
            .and_then(|pi| pi["participantId"].as_i64());
        let Some(pid) = pid else {
            continue;
        };
        let Some(part) = game["participants"]
            .as_array()
            .and_then(|ps| ps.iter().find(|p| p["participantId"].as_i64() == Some(pid)))
        else {
            continue;
        };
        let stats = &part["stats"];
        let mut e = serde_json::Map::new();
        if let Some(id) = game["gameId"].as_i64() {
            if !seen.insert(id) {
                continue;
            }
        }
        e.insert("puuid".into(), json!(puuid));
        e.insert("participantId".into(), json!(pid));
        for (key, value) in [
            (
                "subteamId",
                part["playerSubteamId"]
                    .as_i64()
                    .or_else(|| stats["playerSubteamId"].as_i64()),
            ),
            (
                "placement",
                part["placement"]
                    .as_i64()
                    .or_else(|| stats["subteamPlacement"].as_i64())
                    .or_else(|| stats["placement"].as_i64()),
            ),
            ("level", stats["champLevel"].as_i64()),
            ("damageDealt", stats["totalDamageDealtToChampions"].as_i64()),
        ] {
            if let Some(value) = value {
                e.insert(key.into(), json!(value));
            }
        }
        let lane = part["timeline"]["lane"].as_str().unwrap_or("");
        let role = part["timeline"]["role"].as_str().unwrap_or("");
        let position = if role == "DUO_SUPPORT" {
            Some("SUPPORT")
        } else {
            crate::game_context::role(lane).or_else(|| crate::game_context::role(role))
        };
        let context = crate::game_context::normalize(&json!({
            "queueId": game["queueId"], "gameMode": game["gameMode"], "position": position,
        }));
        if let Some(role) = context["role"].as_str() {
            e.insert("position".into(), json!(role));
        }
        e.insert(
            "items".into(),
            json!((0..=6)
                .filter_map(|i| stats[format!("item{i}")].as_i64())
                .filter(|id| *id > 0)
                .collect::<Vec<_>>()),
        );
        e.insert(
            "spells".into(),
            json!([part["spell1Id"].as_i64(), part["spell2Id"].as_i64()]
                .into_iter()
                .flatten()
                .filter(|id| *id > 0)
                .collect::<Vec<_>>()),
        );
        // gameId für die aufklappbare Detailansicht (get_match_detail); fehlt er,
        // bleibt er weg — die Zeile ist dann eben nicht aufklappbar.
        if let Some(id) = game["gameId"].as_i64() {
            e.insert("gameId".into(), json!(id));
        }
        if let Some(c) = part["championId"].as_i64() {
            e.insert("championId".into(), json!(c));
        }
        if let Some(q) = game["queueId"].as_i64() {
            e.insert("queueId".into(), json!(q));
        }
        if let Some(m) = game["gameMode"].as_str() {
            e.insert("gameMode".into(), json!(m));
        }
        if let Some(w) = stats["win"].as_bool() {
            e.insert("win".into(), json!(w));
        }
        if let Some(k) = stats["kills"].as_i64() {
            e.insert("kills".into(), json!(k));
        }
        if let Some(d) = stats["deaths"].as_i64() {
            e.insert("deaths".into(), json!(d));
        }
        if let Some(a) = stats["assists"].as_i64() {
            e.insert("assists".into(), json!(a));
        }
        if let Some(cs) = stats["totalMinionsKilled"]
            .as_i64()
            .zip(stats["neutralMinionsKilled"].as_i64())
            .filter(|(lane, neutral)| *lane >= 0 && *neutral >= 0)
            .map(|(lane, neutral)| lane + neutral)
        {
            e.insert("cs".into(), json!(cs));
        }
        if let Some(g) = stats["goldEarned"].as_i64() {
            e.insert("gold".into(), json!(g));
        }
        if let Some(d) = game["gameDuration"].as_i64() {
            e.insert("durationSec".into(), json!(d));
        }
        if let Some(c) = game["gameCreation"].as_i64() {
            e.insert("createdAt".into(), json!(c));
        }
        // Runen für die Zeilen-Vorschau (Keystone + Minis, OpenDesign v2) —
        // liest beide LCU-Formen, fehlt alles, bleibt das Feld weg.
        if let Some(runes) = parse_participant_runes(part) {
            e.insert("runes".into(), runes);
        }
        out.push(Value::Object(e));
        if out.len() == 50 {
            break;
        }
    }
    out
}

/// Ein einzelnes LCU-Spielobjekt (aus /lol-match-history/v1/games/{id}, gleiche
/// Struktur wie ein Eintrag der Match-History) auf die aufklappbare Detailansicht
/// abbilden: Metadaten plus ALLE Teilnehmer beider Teams mit Stats, Items,
/// Spells und Runen. Rein und testbar (kein I/O — der Netz-Teil steckt in
/// fetch_match_detail). Degradationsregel durchgängig: fehlt ein Feld, wird es
/// WEGGELASSEN, nie erfunden; leere/0-Slots bei Items/Spells/Perks fallen raus.
pub(crate) fn parse_match_detail(game: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(id) = game["gameId"].as_i64() {
        out.insert("gameId".into(), json!(id));
    }
    if let Some(m) = game["gameMode"].as_str() {
        out.insert("gameMode".into(), json!(m));
    }
    if let Some(q) = game["queueId"].as_i64() {
        out.insert("queueId".into(), json!(q));
    }
    if let Some(d) = game["gameDuration"].as_i64() {
        out.insert("durationSec".into(), json!(d));
    }

    // Identitäten einmal greifen — der Name jedes Teilnehmers wird darüber per
    // participantId aufgelöst (wie in parse_match_history/parse_profile_matches).
    let identities = game["participantIdentities"].as_array();
    if let Some(parts) = game["participants"].as_array() {
        let list: Vec<Value> = parts
            .iter()
            .map(|p| {
                let stats = &p["stats"];
                let mut e = serde_json::Map::new();
                let pid = p["participantId"].as_i64();
                if let Some(pid) = pid {
                    e.insert("participantId".into(), json!(pid));
                }
                if let Some(t) = p["teamId"].as_i64() {
                    e.insert("teamId".into(), json!(t));
                }
                if let Some(id) = p["playerSubteamId"]
                    .as_i64()
                    .or_else(|| stats["playerSubteamId"].as_i64())
                    .filter(|id| *id > 0)
                {
                    e.insert("subteamId".into(), json!(id));
                }
                if let Some(rank) = p["placement"]
                    .as_i64()
                    .or_else(|| stats["subteamPlacement"].as_i64())
                    .or_else(|| stats["placement"].as_i64())
                    .filter(|rank| *rank > 0)
                {
                    e.insert("placement".into(), json!(rank));
                }
                if let Some(c) = p["championId"].as_i64() {
                    e.insert("championId".into(), json!(c));
                }
                // Name über participantIdentities: gameName #tagLine (beide da),
                // sonst summonerName; fehlt beides, bleibt das Feld weg.
                if let (Some(pid), Some(ids)) = (pid, identities) {
                    if let Some(player) = ids
                        .iter()
                        .find(|pi| pi["participantId"].as_i64() == Some(pid))
                        .map(|pi| &pi["player"])
                    {
                        let g = player["gameName"].as_str().filter(|s| !s.is_empty());
                        let t = player["tagLine"].as_str().filter(|s| !s.is_empty());
                        let name = match (g, t) {
                            (Some(g), Some(t)) => Some(format!("{g} #{t}")),
                            (Some(g), None) => Some(g.to_string()),
                            _ => player["summonerName"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .map(String::from),
                        };
                        if let Some(name) = name {
                            e.insert("name".into(), json!(name));
                        }
                        // puuid je Teilnehmer (fürs Öffnen des Fremdprofils aus
                        // den Match-Details). Leer/fehlend ⇒ Feld weglassen.
                        if let Some(pu) = player["puuid"].as_str().filter(|s| !s.is_empty()) {
                            e.insert("puuid".into(), json!(pu));
                        }
                    }
                }
                if let Some(w) = stats["win"].as_bool() {
                    e.insert("win".into(), json!(w));
                }
                if let Some(k) = stats["kills"].as_i64() {
                    e.insert("kills".into(), json!(k));
                }
                if let Some(d) = stats["deaths"].as_i64() {
                    e.insert("deaths".into(), json!(d));
                }
                if let Some(a) = stats["assists"].as_i64() {
                    e.insert("assists".into(), json!(a));
                }
                if let Some(cs) = stats["totalMinionsKilled"]
                    .as_i64()
                    .zip(stats["neutralMinionsKilled"].as_i64())
                    .filter(|(lane, neutral)| *lane >= 0 && *neutral >= 0)
                    .map(|(lane, neutral)| lane + neutral)
                {
                    e.insert("cs".into(), json!(cs));
                }
                if let Some(g) = stats["goldEarned"].as_i64() {
                    e.insert("gold".into(), json!(g));
                }
                // Schaden an Champions — trägt die Schadensbalken der
                // Team-Ansicht (Anteil am Teamschaden). Bewusst NICHT
                // totalDamageDealt: das zählt Minions und Monster mit, womit
                // ein farmender Jungler als Schadens-Carry erschiene und die
                // Zahl vom Post-Game-Screen des Clients abwiche. Fehlt sie,
                // entfällt der Balken.
                if let Some(dmg) = stats["totalDamageDealtToChampions"].as_i64() {
                    e.insert("damageDealt".into(), json!(dmg));
                }
                if let Some(l) = stats["champLevel"].as_i64() {
                    e.insert("level".into(), json!(l));
                }
                // Items: item0..item6, nur belegte Slots (>0) in Slot-Reihenfolge.
                let items: Vec<Value> = (0..=6)
                    .filter_map(|i| stats[format!("item{i}")].as_i64())
                    .filter(|&v| v > 0)
                    .map(|v| json!(v))
                    .collect();
                e.insert("items".into(), json!(items));
                // Beschwörerzauber: spell1Id/spell2Id sitzen am Teilnehmer (NICHT
                // in stats), nur belegte (>0) in Reihenfolge.
                let spells: Vec<Value> = [p["spell1Id"].as_i64(), p["spell2Id"].as_i64()]
                    .into_iter()
                    .flatten()
                    .filter(|&v| v > 0)
                    .map(|v| json!(v))
                    .collect();
                e.insert("spells".into(), json!(spells));
                // Runen — additive Erweiterung (OpenDesign v2): die alte
                // kompakte Form (primaryStyle/subStyle/perks) bleibt für
                // Bestandsverbraucher erhalten, obendrauf kommt die volle
                // Form (keystone/primary/secondary/secondaryStyle/shards,
                // beide LCU-Quellformen) aus parse_participant_runes. Findet
                // sich nichts, fällt das ganze runes-Objekt weg.
                let mut runes = serde_json::Map::new();
                if let Some(ps) = stats["perkPrimaryStyle"]
                    .as_i64()
                    .filter(|&v| v > 0)
                    .or_else(|| stats["perkStyle"].as_i64().filter(|&v| v > 0))
                {
                    runes.insert("primaryStyle".into(), json!(ps));
                }
                if let Some(ss) = stats["perkSubStyle"].as_i64().filter(|&v| v > 0) {
                    runes.insert("subStyle".into(), json!(ss));
                }
                let perks: Vec<Value> = (0..=5)
                    .filter_map(|i| stats[format!("perk{i}")].as_i64())
                    .filter(|&v| v > 0)
                    .map(|v| json!(v))
                    .collect();
                if !perks.is_empty() {
                    runes.insert("perks".into(), json!(perks));
                }
                if let Some(Value::Object(full)) = parse_participant_runes(p) {
                    for (key, value) in full {
                        runes.insert(key, value);
                    }
                }
                if !runes.is_empty() {
                    e.insert("runes".into(), Value::Object(runes));
                }
                Value::Object(e)
            })
            .collect();
        out.insert("participants".into(), json!(list));
    }

    Value::Object(out)
}

/// Identitätsfelder (puuid, gameName, tagLine, level, profileIconId,
/// backgroundSkinId) eines LCU-Summoner-Objekts ins Profil-Schema übernehmen.
/// gameName fällt auf displayName zurück (ältere Clients liefern nur den
/// kombinierten Anzeigenamen). Degradationsregel: fehlt ein Feld, wird es
/// wegglassen. Von fetch_profile (eigener Summoner) und build_foreign_profile
/// (fremder Summoner) gemeinsam genutzt — beide Endpunkte (current-summoner
/// bzw. v2/summoners/puuid) tragen dieselben Feldnamen. backgroundSkinId ist
/// das vom Summoner im League-Client gewählte Profil-Hintergrundbild (Bild 6);
/// der Feldname entspricht der dokumentierten LCU-Antwort und ist beim ersten
/// Live-Lauf zu verifizieren (siehe Handoff) — fehlt er, bleibt das Frontend
/// beim neutralen Fallback.
pub(crate) fn insert_summoner_identity(out: &mut serde_json::Map<String, Value>, summoner: &Value) {
    // Die PUUID ist die stabile, lokale Profil-ID. Riot-IDs können sich ändern;
    // ein Frontend-Cache darf Accounts daher niemals anhand des Anzeigenamens
    // zusammenführen. Leer/fehlend bleibt wie bei allen optionalen Feldern weg.
    if let Some(puuid) = summoner["puuid"].as_str().filter(|x| !x.is_empty()) {
        out.insert("puuid".into(), json!(puuid));
    }
    if let Some(g) = summoner["gameName"]
        .as_str()
        .filter(|x| !x.is_empty())
        .or_else(|| summoner["displayName"].as_str().filter(|x| !x.is_empty()))
    {
        out.insert("gameName".into(), json!(g));
    }
    if let Some(t) = summoner["tagLine"].as_str().filter(|x| !x.is_empty()) {
        out.insert("tagLine".into(), json!(t));
    }
    if let Some(l) = summoner["summonerLevel"].as_i64() {
        out.insert("level".into(), json!(l));
    }
    if let Some(i) = summoner["profileIconId"].as_i64() {
        out.insert("profileIconId".into(), json!(i));
    }
    // Vom Summoner gewähltes Profil-Hintergrundbild (Bild 6). Encoding ist
    // championId*1000 + skinNum (Frontend leitet daraus die Splash-URL ab).
    // Fehlt/≤0 → kein Hintergrund, Frontend zeigt neutralen Fallback.
    if let Some(bg) = summoner["backgroundSkinId"].as_i64().filter(|x| *x > 0) {
        out.insert("backgroundSkinId".into(), json!(bg));
    }
}

/// Champion-Mastery-Liste auf die Top 5 nach Punkten (absteigend) abbilden. Die
/// LCU-Reihenfolge ist nicht garantiert, daher explizit sortieren. Fehlt die
/// championId, fällt der Eintrag weg (nichts erfinden); level/points sind je
/// optional. Rein und testbar; von eigenem und fremdem Profil genutzt.
pub(crate) fn parse_mastery_top5(mastery: &Value) -> Vec<Value> {
    let Some(arr) = mastery.as_array() else {
        return Vec::new();
    };
    let mut items: Vec<&Value> = arr.iter().collect();
    items.sort_by_key(|m| -m["championPoints"].as_i64().unwrap_or(0));
    items
        .into_iter()
        .take(5)
        .filter_map(|m| {
            let champion_id = m["championId"].as_i64()?;
            let mut e = serde_json::Map::new();
            e.insert("championId".into(), json!(champion_id));
            if let Some(l) = m["championLevel"].as_i64() {
                e.insert("level".into(), json!(l));
            }
            if let Some(p) = m["championPoints"].as_i64() {
                e.insert("points".into(), json!(p));
            }
            Some(Value::Object(e))
        })
        .collect()
}

/// Ranked-Stats in queueMap-Form (aus /lol-ranked/v1/ranked-stats/{puuid}, wie
/// im Ladebildschirm-Pfad) auf { solo, flex } abbilden — je Queue über denselben
/// ranked_queue-Mapper wie das eigene Profil (unranked ⇒ Queue fällt ganz weg).
/// None, wenn keine der beiden Queues platziert ist. Fremdprofile nutzen diesen
/// Endpunkt statt current-ranked-stats (queues-Array), daher eigene Zerlegung.
/// Rein und testbar.
pub(crate) fn parse_ranked_by_queuemap(ranked: &Value) -> Option<Value> {
    let mut r = serde_json::Map::new();
    if let Some(entry) = ranked_queue(&ranked["queueMap"]["RANKED_SOLO_5x5"]) {
        r.insert("solo".into(), entry);
    }
    if let Some(entry) = ranked_queue(&ranked["queueMap"]["RANKED_FLEX_SR"]) {
        r.insert("flex".into(), entry);
    }
    if r.is_empty() {
        None
    } else {
        Some(Value::Object(r))
    }
}

/// Fremdes Beschwörer-Profil aus den (bereits abgerufenen) LCU-Teilantworten
/// zusammensetzen — GLEICHE Ausgabeform wie fetch_profile, damit der Frontend-
/// Renderer eigenes und fremdes Profil identisch behandeln kann. Rein und testbar
/// (kein I/O). Ranked kommt hier aus /lol-ranked/v1/ranked-stats/{puuid}
/// (queueMap-Form, via parse_ranked_by_queuemap) statt aus current-ranked-stats;
/// Mastery/Matches teilen sich die Zerlegung mit dem eigenen Profil. Fehlt ein
/// Abschnitt (None/leer), bleibt sein Key weg (Degradationsregel).
pub(crate) fn build_foreign_profile(
    summoner: &Value,
    ranked: Option<&Value>,
    mastery: Option<&Value>,
    matches: Option<&Value>,
    puuid: &str,
) -> Value {
    let mut out = serde_json::Map::new();
    insert_summoner_identity(&mut out, summoner);
    if let Some(ranked) = ranked {
        if let Some(r) = parse_ranked_by_queuemap(ranked) {
            out.insert("ranked".into(), r);
        }
    }
    if let Some(mastery) = mastery {
        let list = parse_mastery_top5(mastery);
        if !list.is_empty() {
            out.insert("mastery".into(), json!(list));
        }
    }
    if let Some(matches) = matches {
        let list = parse_profile_matches(matches, puuid);
        if !list.is_empty() {
            out.insert("matches".into(), json!(list));
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn profile_rows_deduplicate_valid_account_matches_and_keep_missing_stats_absent() {
        let partial = json!({
            "gameId": 1, "gameCreation": 10, "gameDuration": 600,
            "queueId": 1740, "gameMode": "CHERRY",
            "participantIdentities": [{ "participantId": 7, "player": { "puuid": "me", "gameName": "Own" } }],
            "participants": [{ "participantId": 7, "championId": 103, "playerSubteamId": 3,
                "timeline": { "lane": "TOP" }, "stats": { "subteamPlacement": 2, "totalMinionsKilled": 40, "item0": 999999 }
            }]
        });
        let malformed = json!({ "gameId": 2, "participants": [{ "stats": { "kills": 99 } }] });
        let mh = json!({ "games": { "games": [partial.clone(), partial.clone(), malformed] } });
        let rows = parse_profile_matches(&mh, "me");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["participantId"], 7);
        assert_eq!(rows[0]["puuid"], "me");
        assert_eq!(rows[0]["placement"], 2);
        assert_eq!(rows[0]["subteamId"], 3);
        assert_eq!(rows[0]["items"], json!([999999]));
        for field in ["win", "cs", "position", "kills", "damageDealt"] {
            assert!(rows[0].get(field).is_none(), "{field}");
        }
        assert!(parse_profile_matches(&mh, "other").is_empty());
        let detail = parse_match_detail(&partial);
        assert_eq!(detail["participants"][0]["name"], "Own");
        assert!(detail["participants"][0].get("cs").is_none());
        let form = parse_match_history(&mh, "me", 103);
        assert_eq!(form["recentGames"], 1);
        assert_eq!(form["recentResultGames"], 0);
        assert!(form.get("recentWinRate").is_none());
        assert!(form.get("champKda").is_none());
    }

    // ---- parse_participant_runes: beide LCU-Quellformen ---------------------

    #[test]
    fn runes_legacy_stats_form_maps_full_contract() {
        // Match-History v1: perk0..5 + perkPrimaryStyle/perkSubStyle + je ein
        // statPerk-Feld. Erwartung: keystone/primary/secondary positional
        // getrennt, shards in Vertragsreihenfolge [offense, flex, defense].
        let p = json!({
            "stats": {
                "perk0": 8005, "perk1": 8009, "perk2": 9104,
                "perk3": 8014, "perk4": 8126, "perk5": 8138,
                "perkPrimaryStyle": 8000, "perkSubStyle": 8100,
                "statPerkOffense": 5008, "statPerkFlex": 5007, "statPerkDefense": 5001
            }
        });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["keystone"], json!(8005));
        assert_eq!(out["primary"], json!([8005, 8009, 9104, 8014]));
        assert_eq!(out["secondary"], json!([8126, 8138]));
        assert_eq!(out["primaryStyle"], json!(8000));
        assert_eq!(out["secondaryStyle"], json!(8100));
        assert_eq!(out["shards"], json!([5008, 5007, 5001]));
    }

    #[test]
    fn runes_modern_perks_form_maps_full_contract() {
        // Moderne Form: participants[].perks { perkIds, perkPrimaryStyle,
        // perkSubStyle, statPerks } — gleiche Ausgangslage, andere Feldnamen.
        let p = json!({
            "perks": {
                "perkIds": [8112, 8126, 8138, 8135, 8009, 8014],
                "perkPrimaryStyle": 8100,
                "perkSubStyle": 8000,
                "statPerks": { "offense": 5005, "flex": 5013, "defense": 5002 }
            }
        });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["keystone"], json!(8112));
        assert_eq!(out["primary"], json!([8112, 8126, 8138, 8135]));
        assert_eq!(out["secondary"], json!([8009, 8014]));
        assert_eq!(out["primaryStyle"], json!(8100));
        assert_eq!(out["secondaryStyle"], json!(8000));
        assert_eq!(out["shards"], json!([5005, 5013, 5002]));
    }

    #[test]
    fn runes_modern_nine_entry_perk_ids_inline_shards() {
        // 9er-perkIds-Form: Shards (IDs >= 5000) hängen hinten in der Liste und
        // müssen abgetrennt werden, statt als Rune zu landen.
        let p = json!({
            "perks": {
                "perkIds": [8005, 8009, 9104, 8014, 8126, 8138, 5008, 5007, 5001],
                "perkPrimaryStyle": 8000,
                "perkSubStyle": 8100
            }
        });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["primary"], json!([8005, 8009, 9104, 8014]));
        assert_eq!(out["secondary"], json!([8126, 8138]));
        assert_eq!(out["shards"], json!([5008, 5007, 5001]));
    }

    #[test]
    fn runes_legacy_perk_style_alias_is_accepted() {
        // Ältere Stats-Form nennt das Primär-Feld nur perkStyle — dieselbe
        // Bedeutung, muss ebenfalls gelesen werden.
        let p = json!({
            "stats": {
                "perk0": 8112, "perk1": 8126, "perk2": 8138, "perk3": 8135,
                "perk4": 8009, "perk5": 8014,
                "perkStyle": 8100, "perkSubStyle": 8000
            }
        });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["primaryStyle"], json!(8100));
        assert_eq!(out["secondaryStyle"], json!(8000));
        assert!(
            out.get("shards").is_none(),
            "ohne statPerks kein shards-Feld"
        );
    }

    #[test]
    fn runes_partial_page_is_not_padded() {
        // Nur ein Keystone (z. B. Remake-Abbruch): primary = [keystone],
        // kein sekundär, nichts hochgefüllt.
        let p =
            json!({ "stats": { "perk0": 8214, "perkPrimaryStyle": 8200, "perkSubStyle": 8000 } });
        let out = parse_participant_runes(&p).expect("runes");
        assert_eq!(out["keystone"], json!(8214));
        assert_eq!(out["primary"], json!([8214]));
        assert!(out.get("secondary").is_none());
    }

    #[test]
    fn runes_missing_everything_is_none() {
        assert!(parse_participant_runes(&json!({})).is_none());
        assert!(parse_participant_runes(&json!({ "stats": { "kills": 3 } })).is_none());
        // perkIds mit nur Nullwerten zählt nicht als Runenseite.
        assert!(parse_participant_runes(&json!({ "perks": { "perkIds": [0, 0] } })).is_none());
    }

    // ---- Verdrahtung in den beiden Profil-Ausgaben ---------------------------

    #[test]
    fn profile_matches_carry_runes_for_row_preview() {
        // Die Zeilen der Profilliste müssen die Runen-Preview-Felder tragen
        // (OpenDesign v2) — hier in der Legacy-Form, wie sie die Match-History
        // v1 liefert.
        let mh = json!({
            "games": { "games": [
                {
                    "gameId": 51,
                    "gameCreation": 1_750_000_000_000i64,
                    "participantIdentities": [
                        { "participantId": 7, "player": { "puuid": "pu-own" } }
                    ],
                    "participants": [
                        {
                            "participantId": 7, "championId": 222,
                            "stats": {
                                "win": true, "kills": 4, "deaths": 1, "assists": 9,
                                "totalMinionsKilled": 200,
                                "perk0": 8005, "perk1": 8009, "perk2": 9104,
                                "perk3": 8014, "perk4": 8126, "perk5": 8138,
                                "perkPrimaryStyle": 8000, "perkSubStyle": 8100,
                                "statPerkOffense": 5008, "statPerkFlex": 5007,
                                "statPerkDefense": 5001
                            }
                        }
                    ]
                }
            ]}
        });
        let rows = parse_profile_matches(&mh, "pu-own");
        assert_eq!(rows.len(), 1);
        let runes = &rows[0]["runes"];
        assert_eq!(runes["keystone"], json!(8005));
        assert_eq!(runes["primary"], json!([8005, 8009, 9104, 8014]));
        assert_eq!(runes["secondary"], json!([8126, 8138]));
        assert_eq!(runes["shards"], json!([5008, 5007, 5001]));
    }

    #[test]
    fn match_detail_runestack_keeps_legacy_and_adds_full_contract() {
        // Der Detail-Vertrag ist additiv: primaryStyle/subStyle/perks (alt)
        // plus keystone/primary/secondary/secondaryStyle/shards (neu). Der
        // unverändert bleibende Vertragstest in game_watcher liest die alten
        // Felder weiter.
        let game = json!({
            "gameId": 9,
            "participants": [
                {
                    "participantId": 1, "teamId": 100, "championId": 222,
                    "perks": {
                        "perkIds": [8005, 8009, 9104, 8014, 8126, 8138],
                        "perkPrimaryStyle": 8000, "perkSubStyle": 8100,
                        "statPerks": { "offense": 5008, "flex": 5007, "defense": 5001 }
                    },
                    "stats": {
                        "win": true,
                        "perk0": 8005, "perk1": 8009, "perk2": 9104,
                        "perk3": 8014, "perk4": 8126, "perk5": 8138,
                        "perkPrimaryStyle": 8000, "perkSubStyle": 8100
                    }
                }
            ]
        });
        let out = parse_match_detail(&game);
        let runes = &out["participants"][0]["runes"];
        // Alt (Bestandsschutz):
        assert_eq!(runes["primaryStyle"], json!(8000));
        assert_eq!(runes["subStyle"], json!(8100));
        assert_eq!(runes["perks"], json!([8005, 8009, 9104, 8014, 8126, 8138]));
        // Neu (volle Form):
        assert_eq!(runes["keystone"], json!(8005));
        assert_eq!(runes["secondary"], json!([8126, 8138]));
        assert_eq!(runes["secondaryStyle"], json!(8100));
        assert_eq!(runes["shards"], json!([5008, 5007, 5001]));
    }

    #[test]
    fn match_detail_modern_only_participant_gets_full_contract_without_legacy() {
        // Teilnehmer NUR in der modernen perks-Form: alte Felder fehlen dann
        // komplett (kein Misch-Erfinden), die neue volle Form steht.
        let game = json!({
            "gameId": 10,
            "participants": [
                {
                    "participantId": 2, "teamId": 200, "championId": 103,
                    "perks": {
                        "perkIds": [8112, 8126, 8138, 8135, 8009, 8014],
                        "perkPrimaryStyle": 8100, "perkSubStyle": 8000
                    }
                }
            ]
        });
        let out = parse_match_detail(&game);
        let runes = &out["participants"][0]["runes"];
        assert!(runes.get("perks").is_none(), "keine Legacy-perks erfinden");
        assert!(runes.get("subStyle").is_none());
        assert_eq!(runes["keystone"], json!(8112));
        assert_eq!(runes["primary"], json!([8112, 8126, 8138, 8135]));
        assert_eq!(runes["secondary"], json!([8009, 8014]));
        assert_eq!(runes["primaryStyle"], json!(8100));
        assert_eq!(runes["secondaryStyle"], json!(8000));
    }
}
