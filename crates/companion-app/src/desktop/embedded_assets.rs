//! URL-backed shell assets that must travel with a standalone executable.

use std::borrow::Cow;

pub static EMBEDDED_ASSETS: &[(&str, &str, &[u8])] = &[
    (
        "brand-mark.svg",
        "image/svg+xml",
        include_bytes!("../../assets/brand-mark.svg"),
    ),
    (
        "ranks/challenger.svg",
        "image/svg+xml",
        include_bytes!("../../assets/ranks/challenger.svg"),
    ),
    (
        "ranks/diamond.svg",
        "image/svg+xml",
        include_bytes!("../../assets/ranks/diamond.svg"),
    ),
    (
        "ranks/emerald.svg",
        "image/svg+xml",
        include_bytes!("../../assets/ranks/emerald.svg"),
    ),
    (
        "ranks/gold.svg",
        "image/svg+xml",
        include_bytes!("../../assets/ranks/gold.svg"),
    ),
    (
        "ranks/grandmaster.svg",
        "image/svg+xml",
        include_bytes!("../../assets/ranks/grandmaster.svg"),
    ),
    (
        "ranks/master.svg",
        "image/svg+xml",
        include_bytes!("../../assets/ranks/master.svg"),
    ),
    (
        "ranks/platinum.svg",
        "image/svg+xml",
        include_bytes!("../../assets/ranks/platinum.svg"),
    ),
    (
        "fonts/JetBrainsMono-Regular.ttf",
        "font/ttf",
        include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"),
    ),
    (
        "fonts/JetBrainsMono-Bold.ttf",
        "font/ttf",
        include_bytes!("../../assets/fonts/JetBrainsMono-Bold.ttf"),
    ),
];

pub fn embedded_asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    let path = path.split(['?', '#']).next()?;
    // Dioxus forwards the raw URI path, so decode once before the whitelist lookup.
    let path = decode_path(path)?;
    let path = path.trim_start_matches('/');
    let path = path.strip_prefix("assets/").unwrap_or(path);
    EMBEDDED_ASSETS
        .iter()
        .find(|(name, _, _)| *name == path)
        .map(|(_, mime, bytes)| (*mime, *bytes))
}

fn decode_path(path: &str) -> Option<Cow<'_, str>> {
    if !path.contains('%') {
        return Some(Cow::Borrowed(path));
    }
    let mut decoded = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(byte) = bytes.next() {
        decoded.push(if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            (high * 16 + low) as u8
        } else {
            byte
        });
    }
    String::from_utf8(decoded).ok().map(Cow::Owned)
}
