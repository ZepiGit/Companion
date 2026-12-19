//! HTTP transport shared by the provider adapters: client, retry and cooldown.

use super::*;
use crate::lock_ext::LockExt;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// Shared HTTP client (connection pool and TLS session reuse). Built once instead
/// of per request, which saves handshakes and allocations on bursts of calls.
/// The update check (updates.rs) uses it too.
pub(crate) fn http() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| crate::http::external(Duration::from_secs(12)).expect("reqwest client"))
}

/// Bounded transport for requests sent through `provider_request`. A 429 cools
/// down the host, and other failures cool down the resource (the URL, and the
/// body where there is one; see `cooldown_key`). There are no
/// immediate retries on rate limits. Adapters that call `http()` directly
/// (for example the Blitz Mayhem page fetch) bypass this cooldown and retry.
const RETRY_BACKOFF_MS: [u64; 1] = [400];
static PROVIDER_COOLDOWNS: std::sync::OnceLock<Mutex<HashMap<String, (u64, &'static str)>>> =
    std::sync::OnceLock::new();

fn cooldowns() -> &'static Mutex<HashMap<String, (u64, &'static str)>> {
    PROVIDER_COOLDOWNS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_transient(status: reqwest::StatusCode) -> bool {
    status.is_server_error()
}

fn http_failure(status: u16) -> &'static str {
    match status {
        403 => "forbidden",
        404 => "not-found",
        422 => "unsupported",
        429 => "rate-limited",
        500..=599 => "server-error",
        _ => "http-error",
    }
}

// IMF-fixdate is the HTTP Retry-After date format. No locale or timezone guessing.
// The date conversion is the one in `fetch.rs`: it takes exactly four year
// digits and computes in widened, bounded integers, so a provider-controlled
// header cannot drive the arithmetic out of range.
fn http_date_seconds(raw: &str) -> Option<u64> {
    crate::fetch::parse_http_date(raw)?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|since| since.as_secs())
}

fn retry_after_seconds(value: Option<&str>, now: u64) -> u64 {
    value
        .and_then(|value| {
            value
                .parse::<u64>()
                .ok()
                .or_else(|| http_date_seconds(value).map(|at| at.saturating_sub(now)))
        })
        .unwrap_or(60)
        .clamp(30, 3600)
}

/// The cooldown key of one resource. A request without a body is its URL. A
/// request with a body adds a hash of it: every Mobalytics GraphQL query is a
/// POST to the same endpoint, and one failed query must not cool down the
/// others.
fn cooldown_key(url: &str, request: &reqwest::RequestBuilder) -> String {
    use std::hash::{Hash, Hasher};
    let built = request.try_clone().and_then(|request| request.build().ok());
    match built
        .as_ref()
        .and_then(|request| request.body()?.as_bytes())
    {
        Some(body) => {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            body.hash(&mut hasher);
            format!("{url}#{:016x}", hasher.finish())
        }
        None => url.to_owned(),
    }
}

pub(crate) async fn provider_request(
    url: &str,
    request: reqwest::RequestBuilder,
) -> anyhow::Result<reqwest::Response> {
    let origin = reqwest::Url::parse(url)?.origin().ascii_serialization();
    let resource = cooldown_key(url, &request);
    {
        let now = now_secs();
        let mut entries = cooldowns().lock_recover();
        entries.retain(|_, (until, _)| *until > now);
        if let Some((until, reason)) = entries.get(&origin).or_else(|| entries.get(&resource)) {
            anyhow::bail!("{reason}: cooldown until {until}");
        }
    }
    for retry_delay in RETRY_BACKOFF_MS
        .into_iter()
        .map(Some)
        .chain(std::iter::once(None))
    {
        let request = request
            .try_clone()
            .ok_or_else(|| anyhow::anyhow!("transport: request is not replayable"))?;
        match request.send().await {
            Ok(response) => {
                let status = response.status();
                if status.is_success() {
                    return Ok(response);
                }
                let retry_after = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok());
                if let Some(delay) =
                    retry_delay.filter(|_| is_transient(status) && retry_after.is_none())
                {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                    continue;
                }
                let reason = http_failure(status.as_u16());
                let seconds = if status.as_u16() == 429 || retry_after.is_some() {
                    retry_after_seconds(retry_after, now_secs())
                } else if status.is_client_error() {
                    300
                } else {
                    30
                };
                let key = if status.as_u16() == 429 {
                    origin.clone()
                } else {
                    resource.clone()
                };
                cooldowns()
                    .lock_recover()
                    .insert(key, (now_secs() + seconds, reason));
                return response.error_for_status().map_err(anyhow::Error::from);
            }
            Err(error) => {
                if let Some(delay) =
                    retry_delay.filter(|_| error.is_timeout() || error.is_connect())
                {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                    continue;
                }
                let reason = if error.is_timeout() {
                    "timeout"
                } else {
                    "transport"
                };
                cooldowns()
                    .lock_recover()
                    .insert(resource.clone(), (now_secs() + 30, reason));
                return Err(error.into());
            }
        }
    }
    unreachable!("bounded request loop always returns")
}

async fn get_with_retry(url: &str) -> anyhow::Result<reqwest::Response> {
    provider_request(url, http().get(url)).await
}

pub(super) fn failure_reason(error: &anyhow::Error) -> &'static str {
    if let Some(error) = error.downcast_ref::<reqwest::Error>() {
        if let Some(status) = error.status() {
            return http_failure(status.as_u16());
        }
        if error.is_timeout() {
            return "timeout";
        }
        if error.is_decode() {
            return "schema";
        }
        return "transport";
    }
    let text = format!("{error:#}").to_ascii_lowercase();
    for reason in [
        "rate-limited",
        "forbidden",
        "not-found",
        "server-error",
        "http-error",
        "timeout",
        "transport",
        "context-mismatch",
        "source-context-unverified",
        "unsupported",
        "empty",
    ] {
        if text.contains(reason) {
            return reason;
        }
    }
    if text.contains("no_data") || text.contains("keine build-daten") {
        "empty"
    } else {
        "schema"
    }
}

/// The most a provider reply may hold once decoded, as large as the lolalytics
/// page limit. The client decodes gzip and brotli, so without a limit a small
/// compressed reply can grow until the allocation fails and takes the process
/// down. The stats documents and pages read here are far smaller.
const MAX_PROVIDER_BODY: usize = 8 * 1024 * 1024;

/// Reads the body of a provider reply up to [`MAX_PROVIDER_BODY`].
pub(crate) async fn provider_body(response: reqwest::Response) -> anyhow::Result<Vec<u8>> {
    crate::http::read_bounded(response, MAX_PROVIDER_BODY)
        .await
        .map_err(|error| match error {
            crate::http::BodyError::TooLarge => anyhow::anyhow!("provider response too large"),
            crate::http::BodyError::Transport(error) => error.into(),
        })
}

pub(super) async fn get_json(url: &str) -> anyhow::Result<Value> {
    let body = provider_body(get_with_retry(url).await?).await?;
    Ok(serde_json::from_slice(&body)?)
}

/// Lossy like `Response::text`: a stray byte must not cost the whole page.
pub(super) async fn get_text(url: &str) -> anyhow::Result<String> {
    let body = provider_body(get_with_retry(url).await?).await?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    // `is_transient` decides whether `get_with_retry` retries an error. The
    // classification is a pure function, tested here at the status boundaries
    // without contacting a provider.

    #[test]
    fn transient_status_selection() {
        use reqwest::StatusCode;
        // 5xx are server errors (backend overloaded) and are retried.
        assert!(is_transient(StatusCode::SERVICE_UNAVAILABLE)); // 503
        assert!(is_transient(StatusCode::INTERNAL_SERVER_ERROR)); // 500
        assert!(is_transient(StatusCode::BAD_GATEWAY)); // 502
        assert!(is_transient(StatusCode::GATEWAY_TIMEOUT)); // 504
                                                            // 4xx are deterministic client errors and are never retried.
        assert!(!is_transient(StatusCode::NOT_FOUND)); // 404
        assert!(!is_transient(StatusCode::FORBIDDEN)); // 403
        assert!(!is_transient(StatusCode::UNAUTHORIZED)); // 401
        assert!(!is_transient(StatusCode::TOO_MANY_REQUESTS)); // 429
                                                               // Success (2xx) is never retried.
        assert!(!is_transient(StatusCode::OK));
        assert!(!is_transient(StatusCode::NO_CONTENT)); // 204
    }

    #[test]
    fn retry_after_is_bounded_and_accepts_http_dates() {
        let now = http_date_seconds("Wed, 23 Sep 2026 12:00:00 GMT").unwrap();
        assert_eq!(
            retry_after_seconds(Some("Wed, 23 Sep 2026 12:02:00 GMT"), now),
            120
        );
        assert_eq!(retry_after_seconds(Some("999999"), now), 3600);
        assert_eq!(retry_after_seconds(Some("0"), now), 30);
        assert_eq!(http_failure(429), "rate-limited");
        assert_eq!(http_failure(403), "forbidden");
        assert_eq!(http_failure(404), "not-found");
    }

    #[test]
    fn retry_after_rejects_out_of_range_years() {
        // A year that is not four digits used to reach unchecked i64
        // arithmetic (a panic in debug builds, a wrapped value in release).
        assert_eq!(
            http_date_seconds("Mon, 01 Jan 9000000000000000000 00:00:00 GMT"),
            None
        );
        assert_eq!(http_date_seconds("Mon, 01 Jan 99999 00:00:00 GMT"), None);
        assert_eq!(http_date_seconds("Thu, 01 Jan 1970 00:00:10 GMT"), Some(10));
        let now = http_date_seconds("Wed, 23 Sep 2026 12:00:00 GMT").unwrap();
        assert_eq!(
            retry_after_seconds(Some("Mon, 01 Jan 9000000000000000000 00:00:00 GMT"), now),
            60
        );
    }

    #[test]
    fn cooldown_http_error_keeps_its_reason() {
        // Unmapped statuses bail as "http-error: cooldown until ..."; the
        // classifier must report "http-error", not fall through to "schema".
        let error = anyhow::anyhow!("http-error: cooldown until 123");
        assert_eq!(failure_reason(&error), "http-error");
    }

    /// Mobalytics sends every query as a POST to one endpoint. A failed query
    /// cools down that query only; another body to the same URL still goes out.
    #[tokio::test]
    async fn a_failed_post_cools_down_its_own_body_not_the_whole_endpoint() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/graphql", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut served = 0;
            for stream in listener.incoming().take(2) {
                let mut stream = stream.unwrap();
                let mut request = Vec::new();
                let mut byte = [0u8; 1];
                // Head and the small body; the client closes nothing before
                // the answer, so read until the JSON body ends.
                while !request.ends_with(b"}") {
                    if stream.read(&mut byte).unwrap_or(0) == 0 {
                        break;
                    }
                    request.push(byte[0]);
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                );
                served += 1;
            }
            served
        });
        let post = |query: &str| {
            provider_request(
                &url,
                http()
                    .post(&url)
                    .json(&serde_json::json!({ "query": query })),
            )
        };
        let first = post("a").await.unwrap_err();
        assert!(!format!("{first:#}").contains("cooldown"), "{first:#}");
        let other = post("b").await.unwrap_err();
        assert!(!format!("{other:#}").contains("cooldown"), "{other:#}");
        let again = post("a").await.unwrap_err();
        assert!(
            format!("{again:#}").contains("not-found: cooldown"),
            "{again:#}"
        );
        assert_eq!(server.join().unwrap(), 2);
    }
}
