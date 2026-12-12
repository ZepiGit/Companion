//! Construction of the HTTP clients that talk to external services.
//!
//! Every external client is built here, so the TLS setup and the browser
//! User-Agent exist once. The TLS backend is whatever reqwest is compiled with
//! (`native-tls`, see Cargo.toml); no client picks its own. The one deliberate
//! exception is `local_http`, which alone accepts invalid certificates and only
//! talks to 127.0.0.1.

use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder};
use std::time::Duration;

/// Browser user agent for the provider and stats-site clients. Providers
/// distinguish by UA, so a second value would silently drift apart.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

fn builder(timeout: Duration) -> ClientBuilder {
    Client::builder().timeout(timeout)
}

/// Client for the stats providers: browser User-Agent, reqwest's default
/// redirect handling, `timeout` for the whole request.
pub(crate) fn external(timeout: Duration) -> reqwest::Result<Client> {
    builder(timeout).user_agent(USER_AGENT).build()
}

/// Like [`external`], with the caller's own redirect rule. The rule is a
/// parameter because it is part of what the client may trust.
pub(crate) fn external_with_redirect(
    timeout: Duration,
    redirect: Policy,
) -> reqwest::Result<Client> {
    builder(timeout)
        .user_agent(USER_AGENT)
        .redirect(redirect)
        .build()
}

/// Client for Riot's public static data (Data Dragon, CDN). These requests
/// never carried a User-Agent, and the host needs none.
pub(crate) fn anonymous(timeout: Duration) -> reqwest::Result<Client> {
    builder(timeout).build()
}

/// Like [`anonymous`], with a separate connect timeout and the caller's own
/// redirect rule.
pub(crate) fn anonymous_with(
    timeout: Duration,
    connect_timeout: Duration,
    redirect: Policy,
) -> reqwest::Result<Client> {
    builder(timeout)
        .connect_timeout(connect_timeout)
        .redirect(redirect)
        .build()
}

/// Why [`read_bounded`] gave up on a response body. Each caller maps both
/// cases to its own error text.
pub(crate) enum BodyError {
    /// The body passed the limit, by its Content-Length or by the bytes received.
    TooLarge,
    /// The connection failed while the body was read.
    Transport(reqwest::Error),
}

/// Reads a response body of at most `max_bytes`. A Content-Length above the
/// limit is rejected before any byte is read; without one, the read stops at
/// the chunk that would cross the limit, so the body is bounded either way.
pub(crate) async fn read_bounded(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, BodyError> {
    if response
        .content_length()
        .is_some_and(|length| length > max_bytes as u64)
    {
        return Err(BodyError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(BodyError::Transport)? {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return Err(BodyError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Serves one connection with `response` and returns the request head the
    /// client sent. `None` keeps the connection silent until the client gives up.
    fn serve_once(response: Option<&'static [u8]>) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                if stream.read_exact(&mut byte).is_err() {
                    break;
                }
                head.push(byte[0]);
            }
            if let Some(response) = response {
                let _ = stream.write_all(response);
            } else {
                // Stay silent until the client gives up. The read is bounded because
                // the test thread joins this one while the client's connection task
                // cannot run to close the socket.
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let _ = stream.read(&mut [0u8; 1]);
            }
            String::from_utf8_lossy(&head).to_ascii_lowercase()
        });
        (url, handle)
    }

    const OK: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    const REDIRECT: &[u8] =
        b"HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:1/\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    /// `{"ok":true,"pad":"abab…"}` (220 bytes) as brotli, 44 bytes.
    const BROTLI_JSON: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-encoding: br\r\ncontent-length: 44\r\nconnection: close\r\n\r\n\
        \x1b\xdb\x00\xf8\x9d\x09\xb6\x4d\xe2\xad\x0b\x69\xe8\x83\x21\xc3\x52\x84\x6c\x2f\xc3\xde\
        \xe0\x4a\xa7\xaf\xc4\xd6\x5a\x12\x50\x66\xd9\x4c\x06\xc0\xc0\x2e\x59\x59\xb4\x0c\x40\x08";

    /// Both client kinds offer brotli next to gzip and decode a br body: the
    /// static catalogs and the augment pages come smaller as br.
    #[tokio::test]
    async fn clients_offer_brotli_and_decode_it() {
        for client in [
            anonymous(Duration::from_secs(5)).unwrap(),
            external(Duration::from_secs(5)).unwrap(),
        ] {
            let (url, server) = serve_once(Some(BROTLI_JSON));
            let body: serde_json::Value =
                client.get(&url).send().await.unwrap().json().await.unwrap();
            let head = server.join().unwrap();
            let offered = head
                .lines()
                .find_map(|line| line.strip_prefix("accept-encoding:"))
                .unwrap_or_default();
            assert!(offered.contains("br") && offered.contains("gzip"), "{head}");
            assert_eq!(body["ok"], true);
            assert_eq!(body["pad"].as_str().map(str::len), Some(200));
        }
    }

    /// A request that offers brotli alone (CommunityDragon, `fetch.rs`) sends
    /// exactly that offer and still gets its body decoded.
    #[tokio::test]
    async fn a_brotli_only_offer_is_sent_as_is_and_decoded() {
        let (url, server) = serve_once(Some(BROTLI_JSON));
        let client = anonymous(Duration::from_secs(5)).unwrap();
        let body: serde_json::Value = client
            .get(&url)
            .header(reqwest::header::ACCEPT_ENCODING, "br")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let head = server.join().unwrap();
        assert!(head.contains("accept-encoding: br\r\n"), "{head}");
        assert_eq!(body["pad"].as_str().map(str::len), Some(200));
    }

    #[tokio::test]
    async fn external_clients_send_the_browser_user_agent() {
        let (url, server) = serve_once(Some(OK));
        let client = external(Duration::from_secs(5)).unwrap();
        client.get(&url).send().await.unwrap();
        let head = server.join().unwrap();
        assert!(
            head.contains(&format!("user-agent: {}", USER_AGENT.to_ascii_lowercase())),
            "{head}"
        );
    }

    #[tokio::test]
    async fn anonymous_clients_send_no_user_agent() {
        let (url, server) = serve_once(Some(OK));
        let client = anonymous(Duration::from_secs(5)).unwrap();
        client.get(&url).send().await.unwrap();
        let head = server.join().unwrap();
        assert!(!head.contains("user-agent"), "{head}");
    }

    #[tokio::test]
    async fn the_callers_redirect_rule_decides_whether_a_redirect_is_followed() {
        let (url, server) = serve_once(Some(REDIRECT));
        let client = external_with_redirect(Duration::from_secs(5), Policy::none()).unwrap();
        let response = client.get(&url).send().await.unwrap();
        assert_eq!(response.status(), 302);
        server.join().unwrap();

        let (url, server) = serve_once(Some(REDIRECT));
        let client = anonymous_with(
            Duration::from_secs(5),
            Duration::from_secs(3),
            Policy::none(),
        )
        .unwrap();
        let response = client.get(&url).send().await.unwrap();
        assert_eq!(response.status(), 302);
        server.join().unwrap();
    }

    #[tokio::test]
    async fn the_timeout_bounds_the_whole_request() {
        let (url, server) = serve_once(None);
        let client = external(Duration::from_millis(200)).unwrap();
        let error = client.get(&url).send().await.unwrap_err();
        assert!(error.is_timeout(), "{error}");
        drop(client);
        server.join().unwrap();
    }

    /// A chunked response carries no Content-Length, so only the running count
    /// can stop it.
    const CHUNKED: &str = "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n";
    const LONG: &str = "HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nabcde";

    async fn read(response: &'static str, max_bytes: usize) -> Result<Vec<u8>, BodyError> {
        let (url, server) = serve_once(Some(response.as_bytes()));
        let client = anonymous(Duration::from_secs(5)).unwrap();
        let response = client.get(&url).send().await.unwrap();
        let body = read_bounded(response, max_bytes).await;
        server.join().unwrap();
        body
    }

    #[tokio::test]
    async fn read_bounded_accepts_a_body_at_the_limit() {
        assert_eq!(read(LONG, 5).await.ok().unwrap(), b"abcde");
        assert_eq!(read(CHUNKED, 5).await.ok().unwrap(), b"abcde");
    }

    #[tokio::test]
    async fn read_bounded_rejects_a_body_past_the_limit_with_or_without_length() {
        assert!(matches!(read(LONG, 4).await, Err(BodyError::TooLarge)));
        assert!(matches!(read(CHUNKED, 4).await, Err(BodyError::TooLarge)));
    }
}
