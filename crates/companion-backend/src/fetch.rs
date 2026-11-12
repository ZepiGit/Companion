//! HTTP GET with the retry policy of `LolData.fetchJson` (`ui/shared.js:162`).
//!
//! The trait exists so tests supply fixtures instead of the network. Retry
//! lives in [`get_with_retry`], not in the trait: a fake must record every
//! attempt exactly once, the way the JS loop does.

use std::future::Future;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use thiserror::Error;

/// Per-attempt timeout. `ui/shared.js:180` aborts the fetch after 10 s.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// How many times `fetchJson` tries one URL (`attempts = 3`).
pub const MAX_ATTEMPTS: u32 = 3;

/// A `Retry-After` further out than this is not waited on; the call fails
/// instead (`ui/shared.js:171`, `wait > 10000`).
const MAX_RETRY_WAIT: Duration = Duration::from_secs(10);

/// Backoff before attempt 1 and attempt 2, in ms. Attempt 0 waits only for a
/// remembered `Retry-After`. `ui/shared.js:176`: `[0, 350, 900][attempt]`.
const ATTEMPT_BACKOFF_MS: [u64; 3] = [0, 350, 900];

/// Why a GET failed. `status` carries the HTTP code when the server answered.
#[derive(Debug, Error, Clone)]
pub enum FetchError {
    /// The server answered with a non-2xx status.
    #[error("HTTP {status} for {url}")]
    Status {
        status: u16,
        url: String,
        /// When the server asked us not to retry before, if it did.
        retry_after: Option<SystemTime>,
    },
    /// DNS, connect, timeout, or a body that is not the bytes we asked for.
    #[error("{message}")]
    Transport { message: String, retryable: bool },
}

impl FetchError {
    fn retry_at(&self) -> Option<SystemTime> {
        match self {
            Self::Status { retry_after, .. } => *retry_after,
            Self::Transport { .. } => None,
        }
    }

    /// `ui/shared.js:185`: 408, 429 and 5xx are retried. A transport error is
    /// retried unless the body itself was rejected (invalid JSON is the
    /// caller's problem; a dropped connection is ours).
    fn retryable(&self) -> bool {
        match self {
            Self::Status { status, .. } => *status == 408 || *status == 429 || *status >= 500,
            Self::Transport { retryable, .. } => *retryable,
        }
    }
}

/// One GET. Implementations must not retry; [`get_with_retry`] owns the loop.
pub trait Fetch: Send + Sync {
    fn get(&self, url: &str) -> impl Future<Output = Result<Vec<u8>, FetchError>> + Send;
}

/// reqwest client with the 10 s timeout. Built once and shared.
pub struct ReqwestFetch {
    client: reqwest::Client,
}

impl ReqwestFetch {
    pub fn new() -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self { client })
    }
}

impl Fetch for ReqwestFetch {
    async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let response =
            self.client
                .get(url)
                .send()
                .await
                .map_err(|error| FetchError::Transport {
                    message: error.to_string(),
                    retryable: true,
                })?;
        let status = response.status();
        if !status.is_success() {
            let retry_after = if status.as_u16() == 429 || status.as_u16() == 503 {
                parse_retry_after(response.headers().get(reqwest::header::RETRY_AFTER))
            } else {
                None
            };
            return Err(FetchError::Status {
                status: status.as_u16(),
                url: url.to_owned(),
                retry_after,
            });
        }
        response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|error| FetchError::Transport {
                message: error.to_string(),
                retryable: true,
            })
    }
}

/// `Retry-After` as delta-seconds or as an HTTP date (`ui/shared.js:188-190`).
/// An unparseable header becomes one second, matching the JS fallback
/// (`Number.isFinite(delay) ? delay : 1000`) after a failed `Date.parse`.
///
/// Only the IMF-fix date form is parsed (`Sun, 06 Nov 1994 08:49:37 GMT`).
/// The two obsolete forms are not produced by the CDNs this client calls, and
/// a miss falls into the same one-second fallback the JS uses for garbage.
fn parse_retry_after(header: Option<&reqwest::header::HeaderValue>) -> Option<SystemTime> {
    let raw = header?.to_str().ok()?.trim().to_owned();
    let now = SystemTime::now();
    if let Ok(seconds) = raw.parse::<f64>() {
        if seconds.is_finite() {
            return now.checked_add(Duration::from_secs_f64(seconds.max(0.0)));
        }
    }
    if let Some(date) = parse_http_date(&raw) {
        let delay = date.duration_since(now).unwrap_or(Duration::ZERO);
        return now.checked_add(delay);
    }
    now.checked_add(Duration::from_secs(1))
}

/// IMF-fix HTTP date (`day-name, DD Mon YYYY HH:MM:SS GMT`) as `SystemTime`.
fn parse_http_date(value: &str) -> Option<SystemTime> {
    let rest = value.split_once(',')?.1.trim();
    let mut parts = rest.split_whitespace();
    let day: u32 = parts.next()?.parse().ok()?;
    let month = match parts.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i32 = parts.next()?.parse().ok()?;
    let time = parts.next()?;
    if parts.next() != Some("GMT") || parts.next().is_some() {
        return None;
    }
    let mut clock = time.split(':');
    let hour: u32 = clock.next()?.parse().ok()?;
    let minute: u32 = clock.next()?.parse().ok()?;
    let second: u32 = clock.next()?.parse().ok()?;
    if clock.next().is_some() || hour > 23 || minute > 59 || second > 59 || day == 0 || day > 31 {
        return None;
    }
    let days = days_from_civil(year, month, day)?;
    let secs = days * 86_400 + i64::from(hour) * 3_600 + i64::from(minute) * 60 + i64::from(second);
    if secs < 0 {
        return None;
    }
    UNIX_EPOCH.checked_add(Duration::from_secs(secs as u64))
}

/// Days since 1970-01-01 for a civil date. Howard Hinnant's algorithm; invalid
/// dates (31 April) come back as `None` because the day-of-month is checked
/// against the month length.
fn days_from_civil(year: i32, month: u32, day: u32) -> Option<i64> {
    let lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max = lengths.get(month as usize - 1).copied()? + u32::from(month == 2 && leap);
    if day == 0 || day > max {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let doy = (153 * (month as i32 + if month > 2 { -3 } else { 9 }) + 2) / 5 + day as i32 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as u64;
    Some(i64::from(era) * 146_097 + doe as i64 - 719_468)
}

/// `fetchJson`'s attempt loop, for bytes. `attempts` is clamped to 1..=3 the
/// way the JS clamps it (`Math.max(1, Math.min(3, attempts))`).
///
/// `sleep` is injected so tests do not wait on the backoff. Production passes
/// `tokio::time::sleep`.
pub async fn get_with_retry<F, S, Fut>(
    fetch: &F,
    url: &str,
    attempts: u32,
    mut sleep: S,
) -> Result<Vec<u8>, FetchError>
where
    F: Fetch,
    S: FnMut(Duration) -> Fut,
    Fut: Future<Output = ()>,
{
    let max_attempts = attempts.clamp(1, MAX_ATTEMPTS);
    let mut last_error: Option<FetchError> = None;
    for attempt in 0..max_attempts {
        let now = SystemTime::now();
        let remembered = last_error.as_ref().and_then(FetchError::retry_at);
        let wait = remembered
            .and_then(|at| at.duration_since(now).ok())
            .unwrap_or(Duration::ZERO);
        // A Retry-After further than 10 s out is not waited on.
        if wait > MAX_RETRY_WAIT {
            return Err(last_error.expect("retry-after implies a previous error"));
        }
        let backoff = Duration::from_millis(ATTEMPT_BACKOFF_MS[attempt as usize]);
        let pause = wait.max(if attempt == 0 {
            Duration::ZERO
        } else {
            backoff
        });
        if !pause.is_zero() {
            sleep(pause).await;
        }
        match fetch.get(url).await {
            Ok(bytes) => return Ok(bytes),
            Err(error) => {
                let give_up = !error.retryable()
                    || attempt + 1 == max_attempts
                    || error.retry_at().is_some_and(|at| {
                        at.duration_since(SystemTime::now())
                            .unwrap_or(Duration::ZERO)
                            > MAX_RETRY_WAIT
                    });
                if give_up {
                    return Err(error);
                }
                last_error = Some(error);
            }
        }
    }
    Err(last_error.unwrap_or(FetchError::Transport {
        message: "no attempt ran".to_owned(),
        retryable: false,
    }))
}

/// JSON document, retried like `fetchJson`. A 2xx body that is not JSON is not
/// retried (`error.retryable = false` in the JS).
pub async fn get_json<F: Fetch>(fetch: &F, url: &str) -> Result<serde_json::Value, FetchError> {
    let bytes = get_with_retry(fetch, url, MAX_ATTEMPTS, tokio::time::sleep).await?;
    serde_json::from_slice(&bytes).map_err(|error| FetchError::Transport {
        message: format!("CDN JSON ungueltig: {url}: {error}"),
        retryable: false,
    })
}
