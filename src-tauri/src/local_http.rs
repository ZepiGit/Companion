//! Shared HTTP access to the local Riot APIs.
//!
//! Kept out of `lcu_client` on purpose. The same client also serves the Live
//! Client Data API on port 2999 (`live_client`) and the loading screen
//! (`loadscreen_manager`). Placing it in the LCU transport would make both
//! modules import `lcu_client`, and `handle_phase` calls the loading screen,
//! which closes a cycle. Keeping it separate avoids that cycle, and the module
//! itself has no `crate::` dependency.

use std::time::Duration;

/// `url_encode` lives in `companion-backend`, next to the history and provider
/// modules that also need it; the LCU callers keep this path.
pub(crate) use companion_backend::url::url_encode;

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
