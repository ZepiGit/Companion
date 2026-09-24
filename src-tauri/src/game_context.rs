//! Modusidentität ist Zulassung, keine Empfehlung. Technische Rohwerte bleiben
//! für Diagnose erhalten; fremde/unbekannte Queues werden niemals Rift.
use serde_json::{json, Value};

pub(crate) fn mode(queue: Option<i64>, raw: &str) -> &'static str {
    let raw = raw.trim().to_ascii_uppercase();
    let queued = match queue {
        Some(400 | 420 | 430 | 440 | 480 | 490 | 700 | 830 | 840 | 850 | 870 | 880 | 890) => "RIFT",
        Some(450 | 720) => "ARAM",
        Some(2400 | 3270) => "MAYHEM",
        Some(1700 | 1710 | 1740) => "ARENA",
        Some(_) => return "UNKNOWN",
        None => "",
    };
    let named = match raw.as_str() {
        "SWIFTPLAY" if queue == Some(480) => "RIFT",
        "KIWI" | "MAYHEM" => "MAYHEM",
        "CHERRY" | "ARENA" => "ARENA",
        "ARAM" => "ARAM",
        "CLASSIC" | "RIFT" | "SR" => "RIFT",
        "" => "",
        _ => return "UNKNOWN",
    };
    if !queued.is_empty() {
        // LCU meldet Mayhem in manchen Lobbys noch ARAM; die bekannte Queue
        // ist stärker. Widersprüchliche Arena-/Rift-Evidenz bleibt ungültig.
        if named.is_empty() || named == queued || (queued == "MAYHEM" && named == "ARAM") {
            return queued;
        }
        return "UNKNOWN";
    }
    if named == "RIFT" || named.is_empty() {
        "UNKNOWN"
    } else {
        named
    }
}

pub(crate) fn mode_with_map(queue: Option<i64>, raw: &str, map: Option<i64>) -> &'static str {
    if queue.is_none() && raw == "CLASSIC" && map == Some(11) {
        "RIFT"
    } else {
        mode(queue, raw)
    }
}

pub(crate) fn role(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "TOP" => Some("TOP"),
        "JUNGLE" => Some("JUNGLE"),
        "MID" | "MIDDLE" => Some("MID"),
        "ADC" | "BOT" | "BOTTOM" => Some("ADC"),
        "SUPPORT" | "UTILITY" => Some("SUPPORT"),
        _ => None,
    }
}

pub(crate) fn normalize(input: &Value) -> Value {
    let queue = input["queueId"].as_i64();
    let raw = input["gameMode"].as_str().unwrap_or("");
    let mode = mode_with_map(queue, raw, input["mapId"].as_i64());
    json!({
        "championId": input["championId"].as_i64().filter(|id| *id > 0),
        "mode": mode, "queueId": queue, "gameMode": raw,
        "modeVariant": input["modeVariant"].as_str(), "mapId": input["mapId"].as_i64(),
        "role": if mode == "RIFT" { role(input["position"].as_str().unwrap_or("")) } else { None },
        "region": input["region"].as_str(), "tier": input["tier"].as_str(),
        "sourcePatch": input["sourcePatch"].as_str(), "assetVersion": input["assetVersion"].as_str(),
        "runesApplicable": matches!(mode, "RIFT" | "ARAM"),
        "augmentsApplicable": matches!(mode, "MAYHEM" | "ARENA")
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn frontend_backend_share_mode_cases() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/mode-context.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let actual = super::normalize(&case["input"]);
            for (key, expected) in case["expected"].as_object().unwrap() {
                assert_eq!(&actual[key], expected, "{} field {key}", case["input"]);
            }
        }
    }
}
