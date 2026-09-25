//! Reiner, gebundener HTML-Parser für champion-spezifische Blitz-Tiers.

use serde_json::{json, Value};

const ICON_PREFIX: &str = "https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/";

#[derive(Clone, Copy)]
struct Tag {
    start: usize,
    end: usize,
}

#[derive(Clone, Copy)]
struct Block {
    opening_start: usize,
    content_start: usize,
    content_end: usize,
}

/// Parst nur die für den Champion-Grundbestand erlaubten Blitz-Karten.
/// Netzwerk, Runtime-Zustand, IDs, Patchdaten und WR/PR sind absichtlich nicht beteiligt.
pub fn parse_champion_tiers(html: &str, mode: &str) -> Result<Vec<Value>, String> {
    let parsed = match mode.trim().to_ascii_lowercase().as_str() {
        "mayhem" | "aram-mayhem" => parse_mayhem(html),
        "arena" => parse_arena(html),
        _ => return Err(format!("unbekannter Augment-Modus: {mode}")),
    };
    let mut seen = std::collections::HashSet::new();
    Ok(parsed
        .into_iter()
        .filter(|entry| {
            // Dedup über (Name, Tier) statt dem ganzen Entry-JSON: die neuen
            // Beiwerk-Felder (id/description/topChampions) dürfen gleich-
            // namige Karten nicht mehr als „verschieden" durchlassen.
            seen.insert((
                entry["name"].as_str().unwrap_or("").to_owned(),
                entry["tier"].as_str().map(str::to_owned),
            ))
        })
        .collect())
}

/// Allgemeine Modusliste: dieselben gebundenen Karten-/Tierregeln wie beim
/// Champion. Nachfolgende Karten und Navigation liefern keine Ersatztiers.
pub fn parse_mode_tiers(source: &str) -> Vec<Value> {
    let html = mask_decoys(source);
    balanced_blocks(&html, 0, html.len(), "div", |tag| {
        class_has(tag, "augment") && class_has(tag, "card-container")
    })
    .into_iter()
    .filter_map(|block| {
        let opening = &html[block.opening_start..block.content_start];
        let id = attr(opening, "id")?
            .parse::<i64>()
            .ok()
            .filter(|id| *id > 0)?;
        let content = &html[block.content_start..block.content_end];
        let name_block = balanced_blocks(content, 0, content.len(), "h4", |tag| {
            class_has(tag, "name")
        })
        .into_iter()
        .next()?;
        let name = text_content(&content[name_block.content_start..name_block.content_end]);
        if name.is_empty() {
            return None;
        }
        Some(json!({ "id": id, "name": name, "tier": find_tier(content),
            "icon": find_icon(content),
            "description": find_description(content),
            "topChampions": find_top_champions(content),
            "provider": "blitz.gg", "scope": "mode" }))
    })
    .collect()
}

fn parse_mayhem(source: &str) -> Vec<Value> {
    let html = mask_decoys(source);
    balanced_blocks(&html, 0, html.len(), "div", |tag| {
        class_has(tag, "augment") && !class_has(tag, "card-container")
    })
    .into_iter()
    .filter_map(|block| make_entry(&html, block, false))
    .collect()
}

fn parse_arena(source: &str) -> Vec<Value> {
    let html = mask_decoys(source);
    let mut cursor = 0;
    while let Some(tag) = next_tag(&html, cursor) {
        cursor = tag.end;
        let raw = &html[tag.start..tag.end];
        if is_closing(raw) || !tag_name_is(raw, "section") {
            continue;
        }
        let Some((content_end, _)) = balanced_range(&html, tag, "section") else {
            continue;
        };
        let direct_id = attr(raw, "id").is_some_and(|id| id == "augments");
        let heading = balanced_blocks(&html, tag.end, content_end, "span", |heading| {
            attr(heading, "id").is_some_and(|id| id == "augments")
        });
        if direct_id || !heading.is_empty() {
            return balanced_blocks(&html, tag.end, content_end, "div", |card| {
                class_has(card, "item")
            })
            .into_iter()
            .filter_map(|block| make_entry(&html, block, true))
            .collect();
        }
    }
    Vec::new()
}

fn mask_decoys(source: &str) -> String {
    let mut output = source.as_bytes().to_vec();
    let lower = source.to_ascii_lowercase();
    for (open, close) in [
        ("<script", "</script>"),
        ("<style", "</style>"),
        ("<!--", "-->"),
    ] {
        let mut cursor = 0;
        while let Some(relative) = lower[cursor..].find(open) {
            let start = cursor + relative;
            let end = lower[start..]
                .find(close)
                .map(|offset| start + offset + close.len())
                .unwrap_or(source.len());
            for byte in &mut output[start..end] {
                if *byte != b'\n' && *byte != b'\r' {
                    *byte = b' ';
                }
            }
            cursor = end;
        }
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn make_entry(html: &str, block: Block, arena: bool) -> Option<Value> {
    let content = &html[block.content_start..block.content_end];
    let name = if arena {
        find_augment_alt(content)?
    } else {
        find_named_span(content)?
    };
    let tier = find_tier(content);
    let icon = find_icon(content);
    // Karten-ID ist optional: Arena-Karten tragen keine numerische ID und
    // dürfen nicht daran scheitern.
    let id = attr(&html[block.opening_start..block.content_start], "id")
        .and_then(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0);
    Some(json!({
        "id": id,
        "name": name,
        "tier": tier,
        "icon": icon,
        "description": find_description(content),
        "topChampions": find_top_champions(content),
        "provider": "blitz.gg",
        "scope": "champion-base-only",
    }))
}

fn find_named_span(fragment: &str) -> Option<String> {
    let mut cursor = 0;
    while let Some(tag) = next_tag(fragment, cursor) {
        cursor = tag.end;
        let raw = &fragment[tag.start..tag.end];
        if is_closing(raw) || !tag_name_is(raw, "span") || !class_has(raw, "name") {
            continue;
        }
        let (content_end, _) = balanced_range(fragment, tag, "span")?;
        let name = text_content(&fragment[tag.end..content_end]);
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

fn find_augment_alt(fragment: &str) -> Option<String> {
    let mut cursor = 0;
    while let Some(tag) = next_tag(fragment, cursor) {
        cursor = tag.end;
        let raw = &fragment[tag.start..tag.end];
        if is_closing(raw) || !tag_name_is(raw, "img") || !class_has(raw, "augment-img") {
            continue;
        }
        let name = decode_html(&attr(raw, "alt")?).trim().to_string();
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

fn find_icon(fragment: &str) -> String {
    let mut cursor = 0;
    while let Some(tag) = next_tag(fragment, cursor) {
        cursor = tag.end;
        let raw = &fragment[tag.start..tag.end];
        if is_closing(raw) || !tag_name_is(raw, "img") || !class_has(raw, "augment-img") {
            continue;
        }
        let Some(source) = attr(raw, "src").map(|value| decode_html(&value)) else {
            return String::new();
        };
        return approved_icon(&source).unwrap_or_default().to_string();
    }
    String::new()
}

/// Augment-Beschreibung als reiner Klartext aus dem ersten Beschreibungs-
/// Absatz INNERHALB des Kartenblocks. `<br>` wird zum Zeilenumbruch; das
/// übrige Spiel-Keyword-Markup (<healing> etc.) fällt weg und behält nur
/// seinen Text. Entities decodiert, Leerraum je Zeile normalisiert — es
/// verlässt den Parser nie HTML-Markup.
fn find_description(fragment: &str) -> Option<String> {
    let mut cursor = 0;
    while let Some(tag) = next_tag(fragment, cursor) {
        cursor = tag.end;
        let raw = &fragment[tag.start..tag.end];
        if is_closing(raw) || !tag_name_is(raw, "p") {
            continue;
        }
        if !class_has(raw, "rich-description") && !class_has(raw, "description") {
            continue;
        }
        let (content_end, _) = balanced_range(fragment, tag, "p")?;
        let text = description_text(&fragment[tag.end..content_end]);
        return (!text.is_empty()).then_some(text);
    }
    None
}

fn description_text(fragment: &str) -> String {
    let mut text = String::with_capacity(fragment.len());
    let mut cursor = 0;
    while let Some(relative) = fragment[cursor..].find('<') {
        let start = cursor + relative;
        // Rohe Umbrüche des formatierten Quell-HTML sind KEINE Zeilenumbrüche
        // — nur <br> bricht die Zeile, sonst würde jede Quellformatierung als
        // sichtbarer Umbruch landen.
        text.push_str(&fragment[cursor..start].replace(['\r', '\n'], " "));
        let Some(end) = fragment[start..].find('>').map(|index| start + index + 1) else {
            break;
        };
        // Nur der Zeilenumbruch überlebt das Tag-Markup, kein HTML-Fragment.
        if tag_name_is(&fragment[start..end], "br") {
            text.push('\n');
        }
        cursor = end;
    }
    text.push_str(&fragment[cursor..].replace(['\r', '\n'], " "));
    let decoded = decode_html(&text);
    let mut lines: Vec<String> = Vec::new();
    for line in decoded.split('\n') {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines.join("\n")
}

/// Bis zu fünf eindeutige Champion-Namen aus dem Top-Champions-Block
/// derselben Karte (img-alt). Der Block ist balancen-gebunden — Inhalte
/// nachfolgender Karten werden nie betrachtet.
fn find_top_champions(fragment: &str) -> Vec<String> {
    let mut cursor = 0;
    while let Some(tag) = next_tag(fragment, cursor) {
        cursor = tag.end;
        let raw = &fragment[tag.start..tag.end];
        if is_closing(raw) || !tag_name_is(raw, "div") || !class_has(raw, "top-champions") {
            continue;
        }
        let Some((content_end, _)) = balanced_range(fragment, tag, "div") else {
            return Vec::new();
        };
        let block = &fragment[tag.end..content_end];
        let mut champions: Vec<String> = Vec::new();
        let mut scan = 0;
        while let Some(inner) = next_tag(block, scan) {
            scan = inner.end;
            let raw = &block[inner.start..inner.end];
            if is_closing(raw) || !tag_name_is(raw, "img") || !class_has(raw, "champ-img") {
                continue;
            }
            let Some(name) = attr(raw, "alt").map(|value| decode_html(value.trim())) else {
                continue;
            };
            let unique = !champions.iter().any(|c| c.eq_ignore_ascii_case(&name));
            if !name.is_empty() && unique {
                champions.push(name);
            }
            if champions.len() == 5 {
                return champions;
            }
        }
        return champions;
    }
    Vec::new()
}

fn find_tier(fragment: &str) -> Option<&'static str> {
    let mut cursor = 0;
    let mut tier = None;
    while let Some(tag) = next_tag(fragment, cursor) {
        cursor = tag.end;
        let raw = &fragment[tag.start..tag.end];
        if is_closing(raw) || !tag_name_is(raw, "img") || !class_has(raw, "tier-icon") {
            continue;
        }
        let source = decode_html(&attr(raw, "src")?);
        let filename = source.split(['?', '#']).next()?.rsplit('/').next()?;
        let found = match filename.to_ascii_lowercase().as_str() {
            "tier-s.svg" => Some("S"),
            "tier-a.svg" => Some("A"),
            "tier-b.svg" => Some("B"),
            "tier-c.svg" => Some("C"),
            "tier-d.svg" => Some("D"),
            _ => None,
        }?;
        if tier.is_some_and(|old| old != found) {
            return None;
        }
        tier = Some(found);
    }
    tier
}

fn approved_icon(source: &str) -> Option<&str> {
    let rest = source.strip_prefix(ICON_PREFIX)?;
    if rest.is_empty()
        || rest.starts_with('/')
        || rest
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
        || rest
            .split(['?', '#'])
            .next()?
            .split('/')
            .any(|part| part == "..")
    {
        return None;
    }
    Some(source)
}

fn balanced_blocks<F>(
    html: &str,
    from: usize,
    limit: usize,
    element: &str,
    mut accept: F,
) -> Vec<Block>
where
    F: FnMut(&str) -> bool,
{
    let mut blocks = Vec::new();
    let mut cursor = from;
    while let Some(tag) = next_tag(html, cursor) {
        if tag.start >= limit {
            break;
        }
        cursor = tag.end;
        let raw = &html[tag.start..tag.end];
        if is_closing(raw) || !tag_name_is(raw, element) || !accept(raw) {
            continue;
        }
        let Some((content_end, block_end)) = balanced_range(html, tag, element) else {
            continue;
        };
        if block_end <= limit {
            blocks.push(Block {
                opening_start: tag.start,
                content_start: tag.end,
                content_end,
            });
        }
    }
    blocks
}

fn balanced_range(html: &str, opening: Tag, element: &str) -> Option<(usize, usize)> {
    let opening_raw = &html[opening.start..opening.end];
    if is_self_closing(opening_raw) {
        return Some((opening.end, opening.end));
    }
    let mut depth = 1usize;
    let mut cursor = opening.end;
    while let Some(tag) = next_tag(html, cursor) {
        cursor = tag.end;
        let raw = &html[tag.start..tag.end];
        if !tag_name_is(raw, element) {
            continue;
        }
        if is_closing(raw) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some((tag.start, tag.end));
            }
        } else if !is_self_closing(raw) {
            depth = depth.checked_add(1)?;
        }
    }
    None
}

fn next_tag(html: &str, from: usize) -> Option<Tag> {
    let start = from;
    if let Some(relative) = html.get(start..)?.find('<') {
        let start = start + relative;
        let bytes = html.as_bytes();
        let mut cursor = start + 1;
        let mut quote = None;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if let Some(expected) = quote {
                if byte == expected {
                    quote = None;
                }
            } else if byte == b'\'' || byte == b'"' {
                quote = Some(byte);
            } else if byte == b'>' {
                return Some(Tag {
                    start,
                    end: cursor + 1,
                });
            }
            cursor += 1;
        }
        return None;
    }
    None
}

fn tag_name_is(raw: &str, wanted: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut cursor = 1;
    while cursor + 1 < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    if bytes.get(cursor) == Some(&b'/') {
        cursor += 1;
        while cursor + 1 < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
    }
    let start = cursor;
    while cursor + 1 < bytes.len()
        && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'-')
    {
        cursor += 1;
    }
    cursor > start && raw[start..cursor].eq_ignore_ascii_case(wanted)
}

fn is_closing(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut cursor = 1;
    while cursor + 1 < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    bytes.get(cursor) == Some(&b'/')
}

fn is_self_closing(raw: &str) -> bool {
    raw.strip_suffix('>')
        .is_some_and(|without_end| without_end.trim_end().ends_with('/'))
}

fn attr(tag: &str, wanted: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut cursor = 1;
    while cursor + 1 < bytes.len() {
        while cursor + 1 < bytes.len()
            && (bytes[cursor].is_ascii_whitespace() || bytes[cursor] == b'/')
        {
            cursor += 1;
        }
        if cursor + 1 >= bytes.len() || bytes[cursor] == b'>' {
            break;
        }
        let name_start = cursor;
        while cursor + 1 < bytes.len()
            && !bytes[cursor].is_ascii_whitespace()
            && !matches!(bytes[cursor], b'=' | b'>' | b'/')
        {
            cursor += 1;
        }
        if name_start == cursor {
            cursor += 1;
            continue;
        }
        let name = &tag[name_start..cursor];
        while cursor + 1 < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if bytes.get(cursor) != Some(&b'=') {
            continue;
        }
        cursor += 1;
        while cursor + 1 < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let value = if matches!(bytes.get(cursor), Some(b'\'' | b'"')) {
            let quote = bytes[cursor];
            cursor += 1;
            let value_start = cursor;
            while cursor < bytes.len() && bytes[cursor] != quote {
                cursor += 1;
            }
            let value = tag.get(value_start..cursor)?.to_string();
            if cursor < bytes.len() {
                cursor += 1;
            }
            value
        } else {
            let value_start = cursor;
            while cursor + 1 < bytes.len()
                && !bytes[cursor].is_ascii_whitespace()
                && bytes[cursor] != b'>'
            {
                cursor += 1;
            }
            tag.get(value_start..cursor)?.to_string()
        };
        if name.eq_ignore_ascii_case(wanted) {
            return Some(value);
        }
    }
    None
}

fn class_has(tag: &str, wanted: &str) -> bool {
    attr(tag, "class").is_some_and(|classes| {
        classes
            .split_ascii_whitespace()
            .any(|class| class == wanted)
    })
}

fn text_content(fragment: &str) -> String {
    let mut text = String::with_capacity(fragment.len());
    let mut cursor = 0;
    while let Some(relative) = fragment[cursor..].find('<') {
        let start = cursor + relative;
        text.push_str(&fragment[cursor..start]);
        let Some(end) = fragment[start..].find('>').map(|index| start + index + 1) else {
            break;
        };
        cursor = end;
    }
    text.push_str(&fragment[cursor..]);
    decode_html(text.trim()).to_string()
}

fn decode_html(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(relative) = rest.find('&') {
        output.push_str(&rest[..relative]);
        rest = &rest[relative..];
        let Some(semi) = rest.find(';').filter(|index| *index <= 16) else {
            output.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "apos" | "#39" => Some('\''),
            "quot" => Some('"'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "nbsp" | "#160" => Some(' '),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(character) = decoded {
            output.push(character);
        } else {
            output.push_str(&rest[..=semi]);
        }
        rest = &rest[semi + 1..];
    }
    output.push_str(rest);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(entries: &[Value]) -> Vec<&str> {
        entries
            .iter()
            .filter_map(|entry| entry["name"].as_str())
            .collect()
    }

    #[test]
    fn provider_scale_uses_only_explicit_unambiguous_tier_icons() {
        for (filename, tier) in [("s", "S"), ("a", "A"), ("b", "B"), ("c", "C"), ("d", "D")] {
            let html = format!(
                r#"<div class="augment"><span class="name">Card</span><img class="tier-icon" alt="Tier number" src="/tier-{filename}.svg"></div>"#
            );
            assert_eq!(
                parse_champion_tiers(&html, "mayhem").unwrap()[0]["tier"],
                tier
            );
        }
        for icons in [
            r#"<img class="rarity" src="/tier-s.svg">"#,
            r#"<img class="tier-icon" src="/tier-1.svg">"#,
            r#"<img class="tier-icon" src="/tier-s.svg"><img class="tier-icon" src="/tier-d.svg">"#,
        ] {
            let html =
                format!(r#"<div class="augment"><span class="name">Card</span>{icons}</div>"#);
            assert!(parse_champion_tiers(&html, "mayhem").unwrap()[0]["tier"].is_null());
        }
    }
    #[test]
    fn general_card_cannot_borrow_tier_from_footer_or_script() {
        let html = r#"<div class="augment card-container" id="12"><h4 class="name">Unrated</h4><script><img class="tier-icon" src="/tier-s.svg"></script></div><footer><img class="tier-icon" src="/tier-d.svg"></footer>"#;
        let rows = parse_mode_tiers(html);
        assert_eq!(rows[0]["name"], "Unrated");
        assert!(rows[0]["tier"].is_null());
    }
    #[test]
    fn real_arena_markup_places_id_on_section_heading() {
        let html = r#"<section><span class="section-title" id="augments">Augments</span><div class="items-grid"><div class="item"><img class="augment-img" alt="Tap Dancer"><img class="tier-icon" src="/tier-s.svg"><span class="name">PR</span></div></div></section>"#;
        assert_eq!(
            names(&parse_champion_tiers(html, "arena").unwrap()),
            vec!["Tap Dancer"]
        );
    }

    #[test]
    fn ignores_script_style_and_comment_decoys() {
        let card = r#"<div class="augment"><span class="name">Fake</span><img class="tier-icon" src="/tier-s.svg"></div>"#;
        let html = format!(
            "<script>const card = '{card}';</script><style>/* {card} */</style><!-- {card} -->"
        );
        assert!(parse_champion_tiers(&html, "mayhem").unwrap().is_empty());
    }

    #[test]
    fn mayhem_decodes_name_and_returns_only_contract_fields() {
        let html = r#"<div class="augment"><span class="name">A &amp; &#39;B&#39;</span><img class="tier-icon" src="/tier-s.svg"><img class="augment-img" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/a.webp"></div>"#;
        let entries = parse_champion_tiers(html, "mayhem").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["name"], "A & 'B'");
        assert_eq!(entries[0]["tier"], "S");
        assert_eq!(entries[0]["provider"], "blitz.gg");
        assert_eq!(entries[0]["scope"], "champion-base-only");
        assert!(entries[0]["id"].is_null());
        assert!(entries[0]["description"].is_null());
        assert_eq!(entries[0]["topChampions"], json!([]));
        assert!(entries[0].get("winRate").is_none());
        assert!(entries[0].get("pickRate").is_none());
    }

    #[test]
    fn description_is_plain_text_with_line_breaks_and_no_markup() {
        let html = r#"<div class="augment"><span class="name">Back To Basics</span><img class="tier-icon" src="/tier-a.svg"><p class="rich-description description type-caption--semi">Gain <healing>Healing</healing> &amp; <scaleAbilityHaste>Ability Haste</scaleAbilityHaste>, but you <keywordMajor>cannot use your Ultimate</keywordMajor>.<br>When you die, deal <trueDamage>true damage</trueDamage>.</p></div>"#;
        let entries = parse_champion_tiers(html, "mayhem").unwrap();
        assert_eq!(
            entries[0]["description"],
            json!("Gain Healing & Ability Haste, but you cannot use your Ultimate.\nWhen you die, deal true damage.")
        );
        // Kein Markup-Leck in irgendeinem Textfeld.
        assert!(!entries[0]["description"].as_str().unwrap().contains('<'));
    }

    #[test]
    fn source_formatting_newlines_do_not_become_line_breaks() {
        // Formatiertes Quell-HTML mit Umbrüchen und Einrückung zwischen den
        // Tags — nur <br> darf einen sichtbaren Umbruch erzeugen.
        let html = "<div class=\"augment\"><span class=\"name\">Wrapped</span>\n  <img class=\"tier-icon\" src=\"/tier-s.svg\">\n  <p class=\"rich-description\">\n    Gain <healing>Healing</healing>\n    over time.\n    <br>\n    Second line\n  </p>\n</div>";
        let entries = parse_champion_tiers(html, "mayhem").unwrap();
        assert_eq!(
            entries[0]["description"],
            json!("Gain Healing over time.\nSecond line")
        );
    }

    #[test]
    fn identical_augments_with_different_bywork_deduplicate() {
        // Gleiches (Name, Tier), unterschiedliche Beiwerk-Felder → ein Entry.
        let html = r#"
          <div class="augment"><span class="name">Twin</span><img class="tier-icon" src="/tier-a.svg"><p class="rich-description">First variant.</p></div>
          <div class="augment"><span class="name">Twin</span><img class="tier-icon" src="/tier-a.svg"><p class="rich-description">Second variant.</p><div class="top-champions"><img class="champ-img" alt="Ahri"></div></div>
        "#;
        let entries = parse_champion_tiers(html, "mayhem").unwrap();
        assert_eq!(names(&entries), vec!["Twin"]);
        assert_eq!(entries[0]["description"], "First variant.");
    }

    #[test]
    fn section_headers_are_not_card_descriptions() {
        // Der Absatz "Tierlist of the best…" steht AUSERHALB der Karten und
        // darf nie als Kartenbeschreibung landen.
        let html = r#"<p class="description type-subtitle--semi">Tierlist of the best augments.</p><div class="augment"><span class="name">Real</span><img class="tier-icon" src="/tier-b.svg"></div>"#;
        let entries = parse_champion_tiers(html, "mayhem").unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries[0]["description"].is_null());
    }

    #[test]
    fn top_champions_come_only_from_the_same_card_block() {
        let html = r#"
          <div class="augment"><span class="name">One</span><img class="tier-icon" src="/tier-s.svg">
            <div class="top-champions"><a href="/lol/champions/Ryze/aram-mayhem"><img class="champ-img" alt="Ryze"></a><img class="champ-img" alt="Ryze"><a><img class="champ-img" alt="Taliyah"></a></div>
          </div>
          <div class="top-champions"><img class="champ-img" alt="Foreign"></div>
          <div class="augment"><span class="name">Two</span><img class="tier-icon" src="/tier-b.svg"></div>
        "#;
        let entries = parse_champion_tiers(html, "mayhem").unwrap();
        assert_eq!(entries[0]["topChampions"], json!(["Ryze", "Taliyah"]));
        assert_eq!(entries[1]["topChampions"], json!([]));
    }

    #[test]
    fn mode_cards_keep_numeric_id_and_carry_description() {
        let html = r#"<div class="augment card-container" id="1004"><img class="augment-img" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/backtobasics_large.webp" alt="Back To Basics"><img class="tier-icon" src="/tier-a.svg"><h4 class="name">Back To Basics</h4><p class="rich-description description">Gain increased Ability Damage.</p></div>"#;
        let entries = parse_mode_tiers(html);
        assert_eq!(entries[0]["id"], 1004);
        assert_eq!(entries[0]["description"], "Gain increased Ability Damage.");
        // Arena-/Champion-Karten ohne numerische ID scheitern nicht.
        let arena = r#"<section id="augments"><div class="item"><img class="augment-img" alt="No Id" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/n.webp"><img class="tier-icon" src="/tier-s.svg"></div></section>"#;
        let entries = parse_champion_tiers(arena, "arena").unwrap();
        assert!(entries[0]["id"].is_null());
    }

    #[test]
    fn mayhem_does_not_borrow_tier_from_last_card() {
        let html = r#"<div class="augment"><span class="name">First</span><img class="tier-icon" src="/tier-a.svg"></div><div class="augment"><span class="name">Last</span></div>"#;
        let entries = parse_champion_tiers(html, "mayhem").unwrap();
        assert_eq!(names(&entries), vec!["First", "Last"]);
        assert!(entries[1]["tier"].is_null());
    }

    #[test]
    fn mayhem_requires_exact_augment_class_without_card_container() {
        let html = r#"
          <div class="not-augment"><span class="name">False One</span><img class="tier-icon" src="/tier-s.svg"></div>
          <div class="augment-card"><span class="name">False Two</span><img class="tier-icon" src="/tier-s.svg"></div>
          <div class="augment card-container"><span class="name">Container</span><img class="tier-icon" src="/tier-s.svg"></div>
          <div class="augment"><span class="name">Real</span><img class="tier-icon" src="/tier-b.svg"></div>
        "#;
        let entries = parse_champion_tiers(html, "mayhem").unwrap();
        assert_eq!(names(&entries), vec!["Real"]);
    }

    #[test]
    fn arena_uses_only_the_augments_section() {
        let html = r#"
          <section id="wrong"><div class="item"><img class="augment-img" alt="Wrong" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/w.webp"><img class="tier-icon" src="/tier-d.svg"></div></section>
          <section class="anything" id="augments"><span>Augments</span><div class="item"><img class="augment-img" alt="Right" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/r.webp"><img class="tier-icon" src="/tier-a.svg"></div></section>
        "#;
        let entries = parse_champion_tiers(html, "arena").unwrap();
        assert_eq!(names(&entries), vec!["Right"]);
    }

    #[test]
    fn arena_uses_augment_image_alt_instead_of_pr_name_span() {
        let html = r#"<section id="augments"><div class="item"><span class="name">PR Name</span><img class="augment-img" alt="Base Name" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/base.webp"><img class="tier-icon" src="/tier-s.svg"></div></section>"#;
        let entries = parse_champion_tiers(html, "arena").unwrap();
        assert_eq!(names(&entries), vec!["Base Name"]);
    }

    #[test]
    fn arena_does_not_borrow_tier_from_next_item() {
        let html = r#"<section id="augments"><div class="item"><img class="augment-img" alt="No Tier" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/none.webp"></div><div class="item"><img class="augment-img" alt="Has Tier" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/has.webp"><img class="tier-icon" src="/tier-c.svg"></div></section>"#;
        let entries = parse_champion_tiers(html, "arena").unwrap();
        assert_eq!(names(&entries), vec!["No Tier", "Has Tier"]);
        assert!(entries[0]["tier"].is_null());
    }

    #[test]
    fn arena_requires_exact_item_class() {
        let html = r#"<section id="augments"><div class="item-card"><img class="augment-img" alt="False" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/f.webp"><img class="tier-icon" src="/tier-a.svg"></div><div class="item"><img class="augment-img" alt="True" src="https://blitz-cdn.blitz.gg/blitz/lol/arena/augments/t.webp"><img class="tier-icon" src="/tier-b.svg"></div></section>"#;
        let entries = parse_champion_tiers(html, "arena").unwrap();
        assert_eq!(names(&entries), vec!["True"]);
    }

    #[test]
    fn icon_allowlist_rejects_wrong_scheme_host_and_path() {
        let html = r#"
          <div class="augment"><span class="name">One</span><img class="augment-img" src="http://blitz-cdn.blitz.gg/blitz/lol/arena/augments/one.webp"><img class="tier-icon" src="/tier-s.svg"></div>
          <div class="augment"><span class="name">Two</span><img class="augment-img" src="https://evil.example/blitz/lol/arena/augments/two.webp"><img class="tier-icon" src="/tier-a.svg"></div>
          <div class="augment"><span class="name">Three</span><img class="augment-img" src="https://blitz-cdn-plain.blitz.gg/blitz/lol/arena/augments/three.webp"><img class="tier-icon" src="/tier-b.svg"></div>
        "#;
        let entries = parse_champion_tiers(html, "mayhem").unwrap();
        assert!(entries.iter().all(|entry| entry["icon"] == ""));
    }

    #[test]
    fn nested_divs_are_bounded_and_unknown_mode_is_rejected() {
        let html = r#"<div class="augment"><div class="inner"><span class="name">Nested</span><img class="tier-icon" src="/tier-d.svg"></div></div><div class="augment"><span class="name">Next</span><img class="tier-icon" src="/tier-s.svg"></div>"#;
        let entries = parse_champion_tiers(html, " MAYHEM ").unwrap();
        assert_eq!(names(&entries), vec!["Nested", "Next"]);
        assert!(parse_champion_tiers(html, "pro").is_err());
    }
}
