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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Serves one connection with `response` and returns the request head the
    /// client sent. `None` keeps the connection silent until the client gives up.
    fn serve_once(response: Option<&'static str>) -> (String, std::thread::JoinHandle<String>) {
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
                let _ = stream.write_all(response.as_bytes());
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

    const OK: &str = "HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    const REDIRECT: &str =
        "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:1/\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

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
}
