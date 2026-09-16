//! Geteilter HTTP-Zugang zu den lokalen Riot-APIs.
//!
//! Bewusst NICHT Teil von `lcu_client`: derselbe Client bedient auch die
//! Live-Client-Data-API auf Port 2999 (`live_client`) sowie den Ladebildschirm
//! (`loadscreen_manager`). Läge er beim LCU-Transport, müssten beide Module
//! `lcu_client` importieren — das über `handle_phase` seinerseits den
//! Ladebildschirm ruft. Genau dieser Zyklus wird hier vermieden; das Modul hat
//! selbst keine `crate::`-Abhängigkeit.

/// LCU und Live Client API nutzen self-signed-Zertifikate von Riot.
/// Verbindungen gehen ausschließlich an 127.0.0.1. (Produktiv-TODO:
/// Riots Root-Zertifikat pinnen statt blind akzeptieren.)
use std::time::Duration;

pub(crate) fn local_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            // Loopback: Kompression bringt nichts und die LCU-/Live-Client-
            // Antworten bleiben exakt wie bisher (kein Accept-Encoding).
            .no_gzip()
            .timeout(Duration::from_secs(2))
            .build()
            .expect("reqwest client")
    })
}

/// Minimales Percent-Encoding (RFC 3986) für LCU-Query-Parameter. gameName und
/// tagLine dürfen Leerzeichen und Sonderzeichen enthalten — ungefiltert in die
/// URL geschoben ergäbe das kaputte Requests. Unreservierte Zeichen bleiben, der
/// Rest wird byteweise %XX-kodiert (UTF-8-Mehrbyte-Zeichen also je Byte). Rein
/// und testbar; kein '+' für Leerzeichen (immer %20, überall eindeutig).
pub(crate) fn url_encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => {
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0f) as usize] as char);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_keeps_unreserved_and_percent_encodes_rest() {
        // Unreservierte Zeichen (RFC 3986) bleiben unverändert.
        assert_eq!(url_encode("Alpha-Bravo_1.0~"), "Alpha-Bravo_1.0~");
        // Leerzeichen wird %20 (nie '+'), '#' wird %23.
        assert_eq!(url_encode("a b"), "a%20b");
        assert_eq!(url_encode("Faker#KR1"), "Faker%23KR1");
        // UTF-8-Mehrbyte-Zeichen werden byteweise kodiert (ä = 0xC3 0xA4).
        assert_eq!(url_encode("ä"), "%C3%A4");
    }
}
