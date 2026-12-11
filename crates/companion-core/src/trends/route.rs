//! The history route of the trends view (`routeFor`, the `openTrends` /
//! `showBuild` replacements and the deep link `restoreRoute` reads): pure
//! string work over the hash the page is on.

use super::{TrendsContext, VALID_POSITIONS};

/// What `restoreRoute` takes from a deep link.
#[derive(Clone, Debug, PartialEq)]
pub struct DeepLink {
    pub champion_id: i64,
    /// Upper-cased, one of the eight positions of the route.
    pub role: String,
    pub tier: Option<String>,
    pub region: Option<String>,
}

/// The route a shown context sits on: `#/champions/<id>/trends/<position>?region=…&tier=…`.
pub(crate) fn route_for(context: &TrendsContext) -> String {
    format!(
        "#/champions/{}/trends/{}?region={}&tier={}",
        context.champion_id,
        context.position.to_lowercase(),
        encode_uri_component(context.region.as_deref().unwrap_or("")),
        encode_uri_component(context.tier.as_deref().unwrap_or("")),
    )
}

/// The hash `showBuild` and `openTrends` fall back to.
pub(crate) const CHAMPIONS_ROUTE: &str = "#/champions";

/// `/^#\/champions\/\d+\/trends\//i`.
pub(crate) fn is_trends_route(hash: &str) -> bool {
    let Some(rest) = strip_prefix_ci(hash, "#/champions/") else {
        return false;
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && strip_prefix_ci(&rest[digits..], "/trends/").is_some()
}

/// `/^#\/champions\/(\d+)\/trends\/(top|…|arena)(?:\?([^#]*))?$/i`, with the
/// query read like `URLSearchParams`. The role alternatives are the lower-case
/// spellings of [`VALID_POSITIONS`], tried in the same order.
pub fn parse_deep_link(hash: &str) -> Option<DeepLink> {
    let rest = strip_prefix_ci(hash, "#/champions/")?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let champion_id = rest[..digits].parse::<i64>().ok()?;
    let rest = strip_prefix_ci(&rest[digits..], "/trends/")?;
    // The alternatives are tried in order and the rest must still match.
    let role = VALID_POSITIONS.iter().find(|role| {
        let lower = role.to_lowercase();
        strip_prefix_ci(rest, &lower)
            .is_some_and(|tail| tail.is_empty() || (tail.starts_with('?') && !tail.contains('#')))
    })?;
    let query = rest[role.len()..].strip_prefix('?').unwrap_or("");
    Some(DeepLink {
        champion_id,
        role: role.to_uppercase(),
        tier: query_param(query, "tier").filter(|value| !value.is_empty()),
        region: query_param(query, "region").filter(|value| !value.is_empty()),
    })
}

/// The rest of `text` after `prefix`, compared without regard to ASCII case.
fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// `URLSearchParams.get`: the first pair named `name`, `+` as a space and
/// percent escapes decoded (a malformed escape stays as it is).
fn query_param(query: &str, name: &str) -> Option<String> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .find_map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode_form(key) == name).then(|| decode_form(value))
        })
}

fn decode_form(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => {
                out.push(b' ');
                at += 1;
            }
            b'%' if at + 2 < bytes.len()
                && hex(bytes[at + 1]).is_some()
                && hex(bytes[at + 2]).is_some() =>
            {
                out.push(hex(bytes[at + 1]).unwrap_or(0) * 16 + hex(bytes[at + 2]).unwrap_or(0));
                at += 3;
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte).to_digit(16).map(|digit| digit as u8)
}

/// `encodeURIComponent`: everything but the unreserved set and `!'()*~` is
/// escaped per UTF-8 byte.
pub(crate) fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deep_link_names_champion_role_tier_and_region() {
        assert_eq!(
            parse_deep_link("#/champions/266/trends/adc?region=global&tier=diamond"),
            Some(DeepLink {
                champion_id: 266,
                role: "ADC".to_owned(),
                tier: Some("diamond".to_owned()),
                region: Some("global".to_owned()),
            })
        );
        assert_eq!(
            parse_deep_link("#/Champions/7/TRENDS/Mid"),
            Some(DeepLink {
                champion_id: 7,
                role: "MID".to_owned(),
                tier: None,
                region: None
            })
        );
    }

    #[test]
    fn what_is_not_a_trends_route_is_not_one() {
        for hash in [
            "",
            "#/profile",
            "#/champions",
            "#/champions/abc/trends/adc",
            "#/champions/266/build/adc",
            "#/champions/266/trends/baron",
            "#/champions/266/trends/adcx",
            "#/champions/266/trends/adc#top",
            "#/champions/266/trends/adc?tier=a#b",
            "x#/champions/266/trends/adc",
        ] {
            assert_eq!(parse_deep_link(hash), None, "{hash}");
        }
        assert!(is_trends_route("#/champions/266/trends/baron"));
        assert!(!is_trends_route("#/champions/trends/adc"));
        assert!(!is_trends_route("#/champions"));
    }

    #[test]
    fn the_query_reads_like_url_search_params() {
        let link =
            parse_deep_link("#/champions/1/trends/top?a=1&tier=Em%65rald+x&tier=second&region=%zz")
                .expect("a link");
        assert_eq!(link.tier.as_deref(), Some("Emerald x"));
        assert_eq!(link.region.as_deref(), Some("%zz"));
        let empty = parse_deep_link("#/champions/1/trends/top?tier=&region").expect("a link");
        assert_eq!((empty.tier, empty.region), (None, None));
    }

    #[test]
    fn the_route_of_a_context_escapes_like_encode_uri_component() {
        assert_eq!(encode_uri_component("EUW"), "EUW");
        assert_eq!(
            encode_uri_component("a b/ü!'()*~-_."),
            "a%20b%2F%C3%BC!'()*~-_."
        );
    }
}
