//! Data Dragon: statische Riot-Daten vom offiziellen CDN (kein API-Key nötig).
//! Lädt beim Start die Champion-Liste der aktuellsten Patch-Version und
//! stellt championId -> ChampInfo (Name, Tags, info-Werte) bereit. Retry bei
//! fehlendem Netz. Champion-Namen folgen der UI-Sprache (uiLang_v1 aus dem
//! Storage, stiller Fallback de_DE), damit ko/es-Nutzer keine deutschen
//! Namen in einer ansonsten lokalisierten UI sehen.

use crate::lock_ext::RwLockExt;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// Pro Champion die für UI + Draft-Heuristik benötigten Data-Dragon-Felder.
/// `tags` sind Riots Klassenlabels (z. B. ["Fighter","Tank"]), die `info_*`-Werte
/// Riots grobe 0–10-Selbsteinschätzung des Champions. Alles stammt aus derselben
/// champion.json — keine zusätzlichen Endpunkte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChampInfo {
    pub name: String,
    /// Data-Dragon-ID ("Ahri", "MonkeyKing") — Slug-Basis für die Provider-
    /// Endpunkte (Pick-Advisor: Synergien pro Kandidat).
    pub slug: String,
    pub tags: Vec<String>,
    pub info_attack: u8,
    pub info_defense: u8,
    pub info_magic: u8,
}

pub type ChampMap = Arc<RwLock<HashMap<i64, ChampInfo>>>;

pub async fn load(map: ChampMap, app: AppHandle) {
    loop {
        // Client-Aufbau bewusst OHNE expect(): Dieses Modul verspricht, dass
        // Fehler nie die Spawned-Task zerlegen — ein panic beim Client-Build
        // (praktisch nur TLS-Backend-Init) würde den Loader ohne jedes
        // Status-Event töten. Der Fehlschlag läuft daher durch denselben
        // status-Failure-/15s-Retry-Kanal wie ein Fetch-Fehler.
        let http = match reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
        {
            Ok(http) => http,
            Err(e) => {
                let _ = app.emit(
                    "status",
                    serde_json::json!({ "source": "ddragon", "state": format!("Laden fehlgeschlagen ({e}), Retry in 15s") }),
                );
                tokio::time::sleep(Duration::from_secs(15)).await;
                continue;
            }
        };
        // Locale je Versuch frisch lesen: Der Loader startet parallel zur
        // Frontend-Boot-Sequenz, die den Storage initialisiert — der erste
        // Versuch läuft daher oft noch auf den stillen Fallback, und erst der
        // nächste Retry sieht uiLang_v1. Nach dem ersten Erfolg sind die
        // Champion-Namen Startdaten; ein Sprachwechsel greift beim nächsten Start.
        let locale = ddragon_locale(&ui_locale(&app));
        match fetch_champions(&http, locale).await {
            Ok(champs) => {
                let count = champs.len();
                *map.write_recover() = champs;
                let _ = app.emit(
                    "status",
                    serde_json::json!({ "source": "ddragon", "state": format!("{count} Champions geladen") }),
                );
                return;
            }
            Err(e) => {
                let _ = app.emit(
                    "status",
                    serde_json::json!({ "source": "ddragon", "state": format!("Laden fehlgeschlagen ({e}), Retry in 15s") }),
                );
                tokio::time::sleep(Duration::from_secs(15)).await;
            }
        }
    }
}

/// UI-Sprache synchron aus dem Storage lesen (uiLang_v1: "en"|"de"|"es"|"ko").
/// Bewusst still: Läuft der Loader vor der Frontend-Initialisierung, ist der
/// Storage noch nicht bereit — dann (und bei fehlendem Key) kommt hier der
/// Leerstring heraus und ddragon_locale fällt auf de_DE zurück. Die Sprachwahl
/// darf den Champion-Ladevorgang nie blockieren.
fn ui_locale(app: &AppHandle) -> String {
    let Ok(value) = app
        .state::<crate::storage::Storage>()
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT value FROM app_state WHERE key = 'uiLang_v1'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .map_err(|e| e.to_string())
        })
    else {
        return String::new();
    };
    // Der Renderer schreibt den Rohwert ("de"); trim + Anführungszeichen-
    // Abschneiden macht auch versehentlich stringify'te Werte nutzbar.
    value.trim().trim_matches('"').to_string()
}

/// UI-Sprachcode → Data-Dragon-Locale. Nur die vier von der UI unterstützten
/// Sprachen (ui/i18n.js) haben eine ausgelieferte Zuordnung; alles andere
/// (leer, unbekannt, das fr-Baguette-Easter-Egg) fällt still auf de_DE
/// zurück — ein fehlender Champion-Name wäre schlechter als ein anders
/// übersetzter.
fn ddragon_locale(app_locale: &str) -> &'static str {
    match app_locale {
        "en" => "en_US",
        "es" => "es_ES",
        "ko" => "ko_KR",
        // "de" und alle unbekannten Werte
        _ => "de_DE",
    }
}

/// Erste (aktuellste) Patch-Version aus versions.json. Reine Funktion, damit
/// die Defensiv-Fälle ohne Netz testbar sind: leeres Array, null oder
/// Leerstring sind KEINE Version — der alte Inline-Code hätte "" durchgelassen
/// und /cdn//data/... angefragt.
fn pick_version(versions: &Value) -> Option<&str> {
    versions
        .get(0)
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
}

async fn fetch_champions(
    http: &reqwest::Client,
    locale: &str,
) -> anyhow::Result<HashMap<i64, ChampInfo>> {
    let versions: Value = http
        .get("https://ddragon.leagueoflegends.com/api/versions.json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let ver =
        pick_version(&versions).ok_or_else(|| anyhow::anyhow!("keine Patch-Version gefunden"))?;

    let data: Value = http
        .get(format!(
            "https://ddragon.leagueoflegends.com/cdn/{ver}/data/{locale}/champion.json"
        ))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    parse_champion_data(&data)
}

/// champion.json → Champion-Map. Reine Funktion: überspringt Einträge ohne
/// numerischen `key`, defensive Feld-Zugriffe über parse_champ; eine leere
/// Liste ist ein Fehler, kein Ok — sonst würde der Loader eine leere Map als
/// Erfolg installieren und die UI hätte still keine Champion-Namen.
fn parse_champion_data(data: &Value) -> anyhow::Result<HashMap<i64, ChampInfo>> {
    let mut map = HashMap::new();
    if let Some(obj) = data["data"].as_object() {
        for champ in obj.values() {
            // "key" ist die numerische ID als String, "name" der Anzeigename
            if let (Some(id), Some(name)) = (
                champ["key"].as_str().and_then(|k| k.parse::<i64>().ok()),
                champ["name"].as_str(),
            ) {
                map.insert(id, parse_champ(name, champ));
            }
        }
    }
    anyhow::ensure!(!map.is_empty(), "leere Champion-Liste");
    Ok(map)
}

/// Aus einem champion.json-Eintrag die ChampInfo bauen. Fehlende `tags`/`info`
/// fallen defensiv auf leer bzw. 0 zurück — nie erfundene Werte.
fn parse_champ(name: &str, champ: &Value) -> ChampInfo {
    let tags = champ["tags"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let info = &champ["info"];
    let read = |key: &str| info[key].as_u64().unwrap_or(0).min(10) as u8;
    ChampInfo {
        name: name.to_string(),
        slug: champ["id"].as_str().unwrap_or("").to_string(),
        tags,
        info_attack: read("attack"),
        info_defense: read("defense"),
        info_magic: read("magic"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// typischer champion.json-Eintrag; Werte so gewählt, dass Abweichungen
    /// in jedem assert sofort auffallen.
    fn champ_entry(key: &str, name: &str, id: &str) -> Value {
        serde_json::json!({
            "key": key,
            "name": name,
            "id": id,
            "tags": ["Fighter", "Tank"],
            "info": { "attack": 8, "defense": 4, "magic": 3 },
        })
    }

    #[test]
    fn happy_path_pinnt_slug_quelle_als_ddragon_id() {
        // name ≠ id bewusst: Der Slug für Provider-Endpunkte (Pick-Advisor)
        // ist Riots Data-Dragon-`id` ("MonkeyKing"), nicht der Anzeigename.
        let data = serde_json::json!({
            "data": { "Aatrox": champ_entry("266", "Aatrox", "MonkeyKing") }
        });
        let map = parse_champion_data(&data).unwrap();
        let champ = map.get(&266).expect("numerischer key 266 geparsed");
        assert_eq!(champ.name, "Aatrox");
        assert_eq!(champ.slug, "MonkeyKing");
        assert_eq!(champ.tags, ["Fighter", "Tank"]);
        assert_eq!(
            (champ.info_attack, champ.info_defense, champ.info_magic),
            (8, 4, 3)
        );
    }

    #[test]
    fn parse_champ_fehlende_felder_fallen_defensiv_zurueck() {
        // Ohne tags/info: leeres Vec bzw. 0/0/0 — nie erfundene Werte.
        let champ = parse_champ("Ahri", &serde_json::json!({ "id": "Ahri" }));
        assert!(champ.tags.is_empty());
        assert_eq!(
            (champ.info_attack, champ.info_defense, champ.info_magic),
            (0, 0, 0)
        );
    }

    #[test]
    fn parse_champ_klemmt_info_ueber_zehn() {
        // Data Dragon verspricht 0–10; >10 wird geklemmt, nichts läuft über.
        let champ = parse_champ(
            "Kayle",
            &serde_json::json!({ "id": "Kayle", "info": { "attack": 12, "defense": 10, "magic": 11 } }),
        );
        assert_eq!(
            (champ.info_attack, champ.info_defense, champ.info_magic),
            (10, 10, 10)
        );
    }

    #[test]
    fn parse_champ_ohne_id_liefert_leeren_slug() {
        let champ = parse_champ("Ohne", &serde_json::json!({ "name": "Ohne" }));
        assert_eq!(champ.slug, "");
    }

    #[test]
    fn pick_version_lehnt_leer_null_und_leerstring_ab() {
        assert_eq!(pick_version(&serde_json::json!([])), None);
        assert_eq!(pick_version(&serde_json::json!([null])), None);
        assert_eq!(pick_version(&serde_json::json!([""])), None);
        assert_eq!(
            pick_version(&serde_json::json!(["14.15.1", "14.14.1"])),
            Some("14.15.1")
        );
    }

    #[test]
    fn parse_champion_data_skippt_kaputte_keys_und_meldet_leer_als_fehler() {
        // Nicht-numerischer key wird übersprungen — die anderen laden trotzdem.
        let data = serde_json::json!({
            "data": {
                "Broken": serde_json::json!({ "key": "abc", "name": "Defekt", "id": "Broken" }),
                "MonkeyKing": champ_entry("62", "Wukong", "MonkeyKing"),
            }
        });
        let map = parse_champion_data(&data).unwrap();
        assert_eq!(map.len(), 1);
        assert!(map.contains_key(&62));

        // Leere data-Sektion UND komplett fehlende data-Sektion: Err statt
        // Ok(0) — sonst würde der Loader eine leere Map als Erfolg installieren.
        let err = parse_champion_data(&serde_json::json!({ "data": {} })).unwrap_err();
        assert!(err.to_string().contains("leere Champion-Liste"), "{err}");
        assert!(parse_champion_data(&serde_json::json!({})).is_err());
    }

    #[test]
    fn ddragon_locale_mappt_ui_sprachen_und_faellt_auf_de_zurueck() {
        assert_eq!(ddragon_locale("en"), "en_US");
        assert_eq!(ddragon_locale("de"), "de_DE");
        assert_eq!(ddragon_locale("es"), "es_ES");
        assert_eq!(ddragon_locale("ko"), "ko_KR");
        // Fallback: leer, unbekannt und das fr-Baguette-Easter-Egg.
        assert_eq!(ddragon_locale(""), "de_DE");
        assert_eq!(ddragon_locale("fr"), "de_DE");
        assert_eq!(ddragon_locale("klingonisch"), "de_DE");
    }
}
