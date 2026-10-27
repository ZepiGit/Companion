//! Shared HTTP access to the local Riot APIs.
//!
//! Kept out of `lcu_client` on purpose. The same client also serves the Live
//! Client Data API on port 2999 (`live_client`) and the loading screen
//! (`loadscreen_manager`). Placing it in the LCU transport would make both
//! modules import `lcu_client`, and `handle_phase` calls the loading screen,
//! which closes a cycle. Keeping it separate avoids that cycle, and the module
//! itself has no `crate::` dependency.

use std::time::Duration;

/// Client for the LCU and Live Client APIs. Riot serves them with self-signed
/// certificates, and requests only go to 127.0.0.1.
pub(crate) fn local_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            // TODO: Pin Riot's root certificate instead of accepting invalid certificates.
            .danger_accept_invalid_certs(true)
            // Compression gains nothing on loopback. Omitting Accept-Encoding keeps
            // the LCU and Live Client responses as they were.
            .no_gzip()
            .timeout(Duration::from_secs(2))
            .build()
            .expect("reqwest client")
    })
}

/// Minimal percent-encoding (RFC 3986) for LCU query parameters. gameName and
/// tagLine may contain spaces and special characters. Passing them unfiltered into
/// the URL would produce malformed requests. Unreserved characters stay as they are.
/// Everything else is %XX-encoded byte by byte, so a multi-byte UTF-8 character
/// becomes one %XX per byte. The function is pure and testable. It emits no '+' for
/// spaces: a space is always %20, which is unambiguous everywhere.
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
        // Unreserved characters (RFC 3986) stay unchanged.
        assert_eq!(url_encode("Alpha-Bravo_1.0~"), "Alpha-Bravo_1.0~");
        // A space becomes %20 (never '+'), '#' becomes %23.
        assert_eq!(url_encode("a b"), "a%20b");
        assert_eq!(url_encode("Faker#KR1"), "Faker%23KR1");
        // Multi-byte UTF-8 characters are encoded byte by byte (U+00E4 = 0xC3 0xA4).
        assert_eq!(url_encode("ä"), "%C3%A4");
    }
}
