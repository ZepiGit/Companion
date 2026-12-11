//! URL helpers shared by the provider and history modules.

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
