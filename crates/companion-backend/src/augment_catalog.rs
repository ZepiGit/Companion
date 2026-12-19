//! Explicit mode and patch metadata for the selection OCR. The older global
//! CommunityDragon catalog is still used only for historical picks.
#[cfg(any(windows, test))]
use crate::augment_selection::{Effect, Mode};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    pub id: i64,
    pub name: String,
    /// File stem of the large icon, only when the source names a plain `.png`
    /// file; anything that could leave the icon folder is dropped.
    pub icon: Option<String>,
    /// 0 silver, 1 gold, 2 prismatic; 0 when the source omits it.
    pub rarity: u64,
    pub description: Option<String>,
}

// These are references, not benefits: a health marker can also be a penalty.
#[cfg(any(windows, test))]
fn stat(marker: &str, icon: bool) -> Option<&'static str> {
    Some(match (marker, icon) {
        ("scaleAP", _) => "SpellDamage",
        ("scaleAD", _) => "Damage",
        ("scaleHealth", _) => "Health",
        ("scaleArmor", _) => "Armor",
        ("scaleMR", _) => "SpellBlock",
        ("scaleMana", _) => "Mana",
        ("OnHit", _) => "OnHit",
        ("scaleAbilityHaste", false) | ("scaleAH", true) => "AbilityHaste",
        ("crit", false) | ("scaleCrit", true) => "CriticalStrike",
        ("attackSpeed", false) | ("scaleAS", true) => "AttackSpeed",
        ("lifeSteal", false) | ("scaleLS", true) => "LifeSteal",
        _ => return None,
    })
}

#[cfg(any(windows, test))]
fn folded(text: &str, limit: usize) -> Option<String> {
    let mut result = String::new();
    for word in text.split_whitespace() {
        if !result.is_empty() {
            result.push(' ');
        }
        result.push_str(word);
    }
    (!result.is_empty() && result.chars().count() <= limit).then_some(result)
}

#[cfg(any(windows, test))]
fn effect(mut raw: &str) -> Option<Effect> {
    let mut plain = String::with_capacity(raw.len());
    let mut danger = Vec::new();
    let mut danger_start = None;
    let mut stats = Vec::new();
    while !raw.is_empty() {
        let marker = if let Some(tag) = raw.strip_prefix('<') {
            let (tag, rest) = tag.split_once('>')?;
            if tag.is_empty() || tag.contains('<') {
                return None;
            }
            raw = rest;
            match tag {
                "br" | "br/" | "br /" | "li" | "/li" => plain.push(' '),
                "danger" => danger_start = Some(plain.len()),
                "/danger" => {
                    if let Some(start) = danger_start.take() {
                        if let Some(fragment) =
                            folded(&plain[start..], 80).filter(|_| danger.len() < 2)
                        {
                            danger.push(fragment);
                        }
                    }
                }
                _ => {}
            }
            stat(tag, false)
        } else if let Some(icon) = raw.strip_prefix("%i:") {
            let (icon, rest) = icon.split_once('%')?;
            if icon.is_empty() || !icon.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return None;
            }
            raw = rest;
            stat(icon, true)
        } else {
            let ch = raw.chars().next()?;
            plain.push(ch);
            raw = &raw[ch.len_utf8()..];
            continue;
        };
        if let Some(tag) = marker {
            if !stats.iter().any(|known| known == tag) {
                stats.push(tag.to_owned());
            }
        }
    }
    if plain.contains(['<', '>', '@']) || plain.contains("{{") {
        return None;
    }
    Some(Effect {
        text: folded(&plain, 600)?,
        stats,
        ability_refs: Vec::new(),
        danger,
    })
}

// Exact English descriptions from mayham/16.24/augments_en_us. Neither other
// champions' ultimates nor non-Ultimate effects imply a link to the player's R.
#[cfg(any(windows, test))]
fn ultimate_description(id: i64) -> Option<&'static str> {
    Some(match id {
        1004 => "Gain increased Ability Damage, <healing>Healing</healing>, <shield>Shielding</shield>, and <scaleAbilityHaste>Ability Haste</scaleAbilityHaste>, but you <keywordMajor>cannot use your Ultimate Ability</keywordMajor>.",
        1011 => "Casting your <attention>Ultimate</attention> makes you <keywordMajor>Invulnerable</keywordMajor> for a short duration.",
        1088 => "Refresh your <attention>Ultimate</attention> after casting it (75 seconds Cooldown or reset on death).",
        1112 => "After using your Ultimate, you become immune to <status>crowd control</status> for 3 seconds. (8 second Cooldown).",
        1194 => "Damaging with your <attention>Ultimate</attention> <status>Polymorphs</status> enemies for a few seconds.",
        1211 => "After casting your Ultimate, mark all enemies and store up damage you deal to them. When it ends, detonate the damage.",
        1344 => "After casting your <attention>Ultimate</attention>, gain a <shield>max Health Shield</shield>, <lifeSteal>Omnivamp</lifeSteal> and <speed>Movement Speed</speed> for 10 seconds.",
        1349 => "Gain 30 Ultimate Ability Haste. <br>After using your <keyword>Ultimate</keyword>, refresh your basic abilities and gain 300 basic ability haste for 15s. (20s Cooldown)",
        1413 => "Using your <keywordMajor>Ultimate</keywordMajor> <status>Taunts</status> nearby enemies and grants you damage reduction. <br><br>Gain 30 Ultimate Ability Haste.",
        3055 => "Gain 50 Ultimate Ability Haste.",
        3118 => "When a champion that you damaged within 3 seconds dies, refund a portion of your Ultimate Ability's total cooldown.",
        _ => return None,
    })
}

#[cfg(any(windows, test))]
pub(crate) fn effects(
    mode: Mode,
    localized: &[CatalogEntry],
    english: &[CatalogEntry],
) -> HashMap<i64, Effect> {
    localized
        .iter()
        .filter_map(|entry| {
            let raw = entry.description.as_deref()?;
            let mut parsed = effect(raw)?;
            let source = english
                .binary_search_by_key(&entry.id, |row| row.id)
                .ok()
                .and_then(|index| english[index].description.as_deref());
            if source != Some(raw) {
                parsed.stats = source
                    .and_then(effect)
                    .map(|row| row.stats)
                    .unwrap_or_default();
            }
            if mode == Mode::Mayhem && source.is_some() && source == ultimate_description(entry.id)
            {
                parsed.ability_refs.push("R".into());
            }
            Some((entry.id, parsed))
        })
        .collect()
}

fn icon_stem(file: &str) -> Option<String> {
    let stem = file.strip_suffix(".png")?;
    (!stem.is_empty()
        && stem
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    .then(|| stem.to_owned())
}

pub type Catalog = Arc<Vec<CatalogEntry>>;

/// The mode and patch come from the actual stats response. The ID value is not a
/// mode marker, because Arena now also uses IDs above 1000.
pub fn valid_patch(patch: &str) -> bool {
    let parts: Vec<_> = patch.split('.').collect();
    parts.len() == 2
        && parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 3 && part.bytes().all(|byte| byte.is_ascii_digit())
        })
}

pub(crate) fn metadata_locale(locale: Option<&str>) -> String {
    let folder = folder(locale);
    if folder == "default" {
        "en_us".into()
    } else {
        folder
    }
}

pub(crate) fn parse_mode_metadata(body: &Value) -> Option<Vec<CatalogEntry>> {
    let entries = body.as_object()?;
    if entries.len() > 10_000 {
        return None;
    }
    let mut found = HashMap::new();
    for (key, entry) in entries {
        let id = key.parse::<i64>().ok()?;
        if !(1..=1_000_000).contains(&id) || entry["id"].as_i64() != Some(id) {
            return None;
        }
        let Some(name) = entry["displayName"]
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty() && name.len() <= 300)
        else {
            continue;
        };
        let parsed = CatalogEntry {
            id,
            name: name.to_string(),
            icon: entry["iconLarge"].as_str().and_then(icon_stem),
            rarity: entry["rarity"].as_u64().unwrap_or(0),
            description: entry["description"]
                .as_str()
                .filter(|text| !text.is_empty() && text.chars().count() <= 2_000)
                .map(str::to_owned),
        };
        if found.insert(id, parsed).is_some() {
            return None;
        }
    }
    (!found.is_empty()).then(|| {
        let mut catalog: Vec<CatalogEntry> = found.into_values().collect();
        catalog.sort_by_key(|entry| entry.id);
        catalog
    })
}

/// Only augments published explicitly for this mode and patch. Anvil items and a
/// global catalog with guessed ID bounds are excluded.
pub async fn mode_entries(mode: &str, patch: &str, locale: Option<&str>) -> Option<Catalog> {
    let path = match mode {
        "arena" => "arena",
        "mayhem" => "mayham",
        _ => return None,
    };
    if !valid_patch(patch) {
        return None;
    }
    let locale = metadata_locale(locale);
    let key = format!("mode:{mode}:{patch}:{locale}");
    if let Some(catalog) = CACHE.lock().await.get(&key) {
        return Some(catalog.clone());
    }
    // A dedicated async guard shares identical cold starts of champion, mode and
    // observer fetches. The CACHE lock stays free during the network call.
    static DOWNLOAD: LazyLock<tokio::sync::Mutex<()>> =
        LazyLock::new(|| tokio::sync::Mutex::new(()));
    let _download = DOWNLOAD.lock().await;
    if let Some(catalog) = CACHE.lock().await.get(&key) {
        return Some(catalog.clone());
    }
    let url = format!("https://utils.iesdev.com/static/json/lol/{path}/{patch}/augments_{locale}");
    let response = CLIENT
        .as_ref()?
        .get(&url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    if response.url().as_str() != url {
        return None;
    }
    let bytes = crate::http::read_bounded(response, 4_000_000).await.ok()?;
    let body: Value = serde_json::from_slice(&bytes).ok()?;
    let catalog = Arc::new(parse_mode_metadata(&body)?);
    let mut cache = CACHE.lock().await;
    // The general historical catalog and a few current patch/locale combinations
    // are enough. The runtime keeps no unbounded patch collection.
    if cache.len() >= 24 {
        cache.clear();
    }
    cache.insert(key, catalog.clone());
    Some(catalog)
}

/// CommunityDragon uses `default` for en_US and a lowercase folder for every
/// other language (`de_de`). Unknown forms fall back to English.
fn folder(locale: Option<&str>) -> String {
    match locale.map(str::trim) {
        Some(tag)
            if tag.len() == 5
                && tag.as_bytes()[2] == b'_'
                && tag.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_')
                && !tag.eq_ignore_ascii_case("en_us") =>
        {
            tag.to_ascii_lowercase()
        }
        _ => "default".into(),
    }
}

fn parse(body: &Value) -> Vec<CatalogEntry> {
    body.as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let id = entry.get("id").and_then(Value::as_i64)?;
            let name = entry.get("nameTRA").and_then(Value::as_str)?.trim();
            (id > 0 && !name.is_empty()).then(|| CatalogEntry {
                id,
                name: name.to_string(),
                icon: None,
                rarity: 0,
                description: None,
            })
        })
        .collect()
}

pub fn names_by_id(catalog: &[CatalogEntry]) -> HashMap<i64, String> {
    catalog
        .iter()
        .map(|entry| (entry.id, entry.name.clone()))
        .collect()
}

static CLIENT: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    crate::http::external_with_redirect(Duration::from_secs(10), reqwest::redirect::Policy::none())
        .ok()
});

static CACHE: LazyLock<tokio::sync::Mutex<HashMap<String, Catalog>>> =
    LazyLock::new(|| tokio::sync::Mutex::new(HashMap::new()));

/// English catalog. Failures are not cached, so the next call retries.
pub async fn entries() -> Option<Catalog> {
    let folder = folder(None);
    if let Some(catalog) = CACHE.lock().await.get(&folder) {
        return Some(catalog.clone());
    }
    // One download at a time; a caller that waited here finds the catalog the
    // first one stored.
    static IN_FLIGHT: LazyLock<tokio::sync::Mutex<()>> =
        LazyLock::new(|| tokio::sync::Mutex::new(()));
    let _guard = IN_FLIGHT.lock().await;
    if let Some(catalog) = CACHE.lock().await.get(&folder) {
        return Some(catalog.clone());
    }
    let url = format!(
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/{folder}/v1/cherry-augments.json"
    );
    // Download and parse run without holding the CACHE lock, so a cached read
    // never waits for the request.
    let response = CLIENT
        .as_ref()?
        .get(url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let bytes = crate::http::read_bounded(response, 4_000_000).await.ok()?;
    let body: Value = serde_json::from_slice(&bytes).ok()?;
    let parsed = parse(&body);
    if parsed.is_empty() {
        return None;
    }
    let catalog = Arc::new(parsed);
    CACHE.lock().await.insert(folder, catalog.clone());
    Some(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn references_and_risk_come_only_from_typed_markers() {
        // mayham/16.24/augments_en_us, IDs 1097, 1325, 3079.
        let ap = effect("Gain %i:scaleAP% <scaleAP>20–80 Ability Power</scaleAP>.").unwrap();
        assert_eq!(ap.text, "Gain 20–80 Ability Power.");
        assert_eq!(ap.stats, ["SpellDamage"]);
        let glass = effect("Reduce <scaleHealth>max Health by 30%</scaleHealth>. Deal an extra %i:meleeActive% 25% / %i:rangedActive% 15% damage as <trueDamage>true damage</trueDamage>.").unwrap();
        assert!(glass.text.starts_with("Reduce max Health by 30%."));
        assert_eq!(glass.stats, ["Health"]);
        assert!(glass.danger.is_empty());
        let dance = effect("Replace a Summoner Spell with <spellName>A Dance with Death</spellName>.<br><br><spellName>A Dance with Death</spellName>: Blink forward and become <attention>Unkillable</attention>. Get a takedown within 5 seconds or else<br><danger>YOU DIE</danger>.").unwrap();
        assert_eq!(dance.danger, ["YOU DIE"]);
        assert!(dance.text.ends_with("or else YOU DIE."));
        let marked = effect(
            "<li><scaleBonus>100</scaleBonus><li>%i:scaleAH% %i:scaleCrit% <crit>crit</crit>",
        )
        .unwrap();
        assert_eq!(marked.text, "100 crit");
        assert_eq!(marked.stats, ["AbilityHaste", "CriticalStrike"]);
    }

    #[test]
    fn incomplete_or_excessive_text_does_not_replace_catalog_identity() {
        for raw in [
            "<br>",
            "<scaleAP",
            "42 >",
            "@Amount@",
            "{{x}}",
            "%i:scaleAP",
        ] {
            assert!(effect(raw).is_none(), "{raw}");
        }
        assert!(effect(&"文".repeat(600)).is_some());
        assert!(effect(&"文".repeat(601)).is_none());
        let risks = effect(&format!(
            "<danger>{}</danger><danger>a</danger><danger>b</danger><danger>c</danger>",
            "문".repeat(81)
        ))
        .unwrap();
        assert_eq!(risks.danger, ["a", "b"]);
        let raw = json!({"1030": {
            "id": 1030, "displayName": "Eureka", "description": "a".repeat(2001)
        }});
        let rows = parse_mode_metadata(&raw).unwrap();
        assert_eq!(rows[0].name, "Eureka");
        assert!(rows[0].description.is_none());
    }

    #[test]
    fn only_a_verified_english_mayhem_description_binds_the_players_ultimate() {
        let mut rows = parse_mode_metadata(&json!({
            "1004": {"id":1004, "displayName":"Back To Basics",
                "description":"Gain increased Ability Damage, <healing>Healing</healing>, <shield>Shielding</shield>, and <scaleAbilityHaste>Ability Haste</scaleAbilityHaste>, but you <keywordMajor>cannot use your Ultimate Ability</keywordMajor>."},
            "1088": {"id":1088, "displayName":"Ultimate Revolution",
                "description":"Refresh your <attention>Ultimate</attention> after casting it (75 seconds Cooldown or reset on death)."},
            "1113": {"id":1113, "displayName":"Skilled Sniper",
                "description":"<keywordMajor>Snipe</keywordMajor> an enemy with a non-Ultimate Ability refunds 80% Cooldown (65% for periodic Abilities)."},
            "1421": {"id":1421, "displayName":"Prom Queen",
                "description":"Every 35 seconds, <keywordMajor>Autocast</keywordMajor> a sparkly tiara descends upon you. When it lands, gain Rakan's Ultimate, charming enemies you touch."}
        })).unwrap();
        let parsed = effects(Mode::Mayhem, &rows, &rows);
        for id in [1004, 1088] {
            assert_eq!(parsed[&id].ability_refs, ["R"]);
        }
        for id in [1113, 1421] {
            assert!(parsed[&id].ability_refs.is_empty());
        }
        assert!(effects(Mode::Arena, &rows, &rows)[&1004]
            .ability_refs
            .is_empty());
        let localized = rows.clone();
        rows[0].description.as_mut().unwrap().push(' ');
        rows[1].description = None;
        let changed = effects(Mode::Mayhem, &localized, &rows);
        assert!(changed[&1004].ability_refs.is_empty());
        assert!(changed[&1088].ability_refs.is_empty());
        assert_eq!(changed[&1088].text, parsed[&1088].text);
    }

    #[test]
    fn explicit_arena_catalog_includes_verified_ids_above_one_thousand() {
        let fixtures: Value =
            serde_json::from_str(include_str!("fixtures/blitz-json-regressions.json")).unwrap();
        let entries = parse_mode_metadata(&fixtures["arenaMetadata"]).unwrap();
        assert_eq!(entries[0].id, 1325);
        assert_eq!(entries[0].name, "Glass Cannon");
        let names = crate::augment_vision::catalog_from_mode_metadata(
            entries.into_iter().map(|entry| (entry.id, entry.name)),
        );
        assert_eq!(
            crate::augment_vision::match_card(&["Glass Cannon".into()], &names)
                .unwrap()
                .id,
            1325
        );
        assert!(crate::augment_vision::match_card(&["Unverified Item".into()], &names).is_none());
        assert!(parse_mode_metadata(&json!({"1325":{"id":1326,"displayName":"Wrong"}})).is_none());
        assert!(parse_mode_metadata(
            &json!({"1":{"id":1,"displayName":"A"},"01":{"id":1,"displayName":"B"}})
        )
        .is_none());
    }

    #[test]
    fn locale_folders_follow_communitydragon_layout() {
        assert_eq!(folder(None), "default");
        assert_eq!(folder(Some("en_US")), "default");
        assert_eq!(folder(Some("de_DE")), "de_de");
        assert_eq!(folder(Some("../x")), "default");
    }

    #[test]
    fn catalog_reads_name_tra_and_skips_unnamed_entries() {
        let body = json!([
            {"id": 1152, "nameTRA": "Steel Your Heart", "augmentNameId": "ARAM_SteelYourHeart"},
            {"id": 41, "nameTRA": "Goliath"},
            {"id": 7, "nameTRA": ""},
            {"id": 0, "nameTRA": "Zero"}
        ]);
        let parsed = parse(&body);
        assert_eq!(parsed.len(), 2);
        assert_eq!(names_by_id(&parsed)[&1152], "Steel Your Heart");
    }
}
