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
/// down the host, and other failures cool down the endpoint. There are no
/// immediate retries on rate limits. Adapters that call `http()` directly
/// (for example the Blitz Mayhem page fetch) bypass this cooldown and retry.
const RETRY_BACKOFF_MS: [u64; 1] = [400];
static PROVIDER_COOLDOWNS: std::sync::OnceLock<Mutex<HashMap<String, (u64, &'static str)>>> =
    std::sync::OnceLock::new();

fn cooldowns() -> &'static Mutex<HashMap<String, (u64, &'static str)>> {
    PROVIDER_COOLDOWNS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_transient(status: Option<reqwest::StatusCode>) -> bool {
    status.is_none_or(|code| code.is_server_error())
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
fn http_date_seconds(raw: &str) -> Option<u64> {
    let parts: Vec<_> = raw.split_whitespace().collect();
    if parts.len() != 6 || parts[5] != "GMT" {
        return None;
    }
    let day: i64 = parts[1].parse().ok()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|month| *month == parts[2])? as i64
        + 1;
    let mut year: i64 = parts[3].parse().ok()?;
    let time: Vec<u64> = parts[4]
        .split(':')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    if time.len() != 3 || time[0] > 23 || time[1] > 59 || time[2] > 59 || !(1..=31).contains(&day) {
        return None;
    }
    year -= i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    u64::try_from(days)
        .ok()
        .map(|days| days * 86400 + time[0] * 3600 + time[1] * 60 + time[2])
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

pub(crate) async fn provider_request(
    url: &str,
    request: reqwest::RequestBuilder,
) -> anyhow::Result<reqwest::Response> {
    let origin = reqwest::Url::parse(url)?.origin().ascii_serialization();
    {
        let now = now_secs();
        let mut entries = cooldowns().lock_recover();
        entries.retain(|_, (until, _)| *until > now);
        if let Some((until, reason)) = entries.get(&origin).or_else(|| entries.get(url)) {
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
                    retry_delay.filter(|_| is_transient(Some(status)) && retry_after.is_none())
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
                    url.to_owned()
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
                    .insert(url.to_owned(), (now_secs() + 30, reason));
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

pub(super) async fn get_json(url: &str) -> anyhow::Result<Value> {
    Ok(get_with_retry(url).await?.json().await?)
}

pub(super) async fn get_text(url: &str) -> anyhow::Result<String> {
    Ok(get_with_retry(url).await?.text().await?)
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
        assert!(is_transient(Some(StatusCode::SERVICE_UNAVAILABLE))); // 503
        assert!(is_transient(Some(StatusCode::INTERNAL_SERVER_ERROR))); // 500
        assert!(is_transient(Some(StatusCode::BAD_GATEWAY))); // 502
        assert!(is_transient(Some(StatusCode::GATEWAY_TIMEOUT))); // 504
                                                                  // 4xx are deterministic client errors and are never retried.
        assert!(!is_transient(Some(StatusCode::NOT_FOUND))); // 404
        assert!(!is_transient(Some(StatusCode::FORBIDDEN))); // 403
        assert!(!is_transient(Some(StatusCode::UNAUTHORIZED))); // 401
        assert!(!is_transient(Some(StatusCode::TOO_MANY_REQUESTS))); // 429
                                                                     // Success (2xx) is never retried.
        assert!(!is_transient(Some(StatusCode::OK)));
        assert!(!is_transient(Some(StatusCode::NO_CONTENT))); // 204
                                                              // No HTTP status (timeout or lost connection) counts as transient.
        assert!(is_transient(None));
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
    fn cooldown_http_error_keeps_its_reason() {
        // Unmapped statuses bail as "http-error: cooldown until ..."; the
        // classifier must report "http-error", not fall through to "schema".
        let error = anyhow::anyhow!("http-error: cooldown until 123");
        assert_eq!(failure_reason(&error), "http-error");
    }
}
