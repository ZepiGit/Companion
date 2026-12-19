//! HTTP GET with the retry policy of `LolData.fetchJson` (`ui/shared.js:162`).
//!
//! The trait exists so tests supply fixtures instead of the network. Retry
//! lives in [`get_with_retry`], not in the trait: a fake must record every
//! attempt exactly once, the way the JS loop does.

use std::future::Future;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use thiserror::Error;

/// Per-attempt timeout. `ui/shared.js:180` aborts the fetch after 10 s.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// How many times `fetchJson` tries one URL (`attempts = 3`).
pub(crate) const MAX_ATTEMPTS: u32 = 3;

/// A `Retry-After` further out than this is not waited on; the call fails
/// instead (`ui/shared.js:171`, `wait > 10000`).
const MAX_RETRY_WAIT: Duration = Duration::from_secs(10);

/// The furthest a `Retry-After` is taken at its word. Past `MAX_RETRY_WAIT` the
/// attempts end anyway, so a longer wait only keeps a cache's failure window
/// shut, and no session lasts a year. The cap keeps the retry instant inside
/// what `SystemTime` and `Instant` can hold on every platform, so a junk value
/// neither overflows nor turns into "retry now".
const MAX_RETRY_AFTER: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// The most one response may hold once decoded. The largest document fetched
/// here is CommunityDragon's `items.cdtb.bin.json`, about 16 MB decoded as of
/// patch 16.24; the limit leaves room for it to grow. The client decodes gzip
/// and brotli, so without a limit a small compressed reply can grow until the
/// allocation fails and takes the process down.
const MAX_BODY_BYTES: usize = 64 * 1024 * 1024;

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
    pub(crate) fn retry_at(&self) -> Option<SystemTime> {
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
pub(crate) struct ReqwestFetch {
    client: reqwest::Client,
}

impl ReqwestFetch {
    pub(crate) fn new() -> anyhow::Result<Self> {
        let client = crate::http::anonymous(REQUEST_TIMEOUT)?;
        Ok(Self { client })
    }
}

/// The `Accept-Encoding` a host gets in place of the client's `gzip, br`.
/// Cloudflare in front of CommunityDragon answers any offer that includes
/// gzip with gzip and serves brotli only to a client that does not take gzip:
/// the item catalog then arrives in 1.85 MB instead of 2.49 MB. Data Dragon
/// has no brotli at all and keeps the default offer.
fn accept_encoding(url: &str) -> Option<&'static str> {
    url.starts_with("https://raw.communitydragon.org/")
        .then_some("br")
}

impl Fetch for ReqwestFetch {
    async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let mut request = self.client.get(url);
        if let Some(encoding) = accept_encoding(url) {
            request = request.header(reqwest::header::ACCEPT_ENCODING, encoding);
        }
        let response = request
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
        crate::http::read_bounded(response, MAX_BODY_BYTES)
            .await
            .map_err(|error| match error {
                // The body itself is rejected, so asking again cannot help.
                crate::http::BodyError::TooLarge => FetchError::Transport {
                    message: format!("response for {url} exceeds {MAX_BODY_BYTES} bytes"),
                    retryable: false,
                },
                crate::http::BodyError::Transport(error) => FetchError::Transport {
                    message: error.to_string(),
                    retryable: true,
                },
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
///
/// The header is the server's to fill, so any finite number is possible: a
/// wait too long for a `Duration` saturates, and every wait ends at
/// `MAX_RETRY_AFTER`, so a larger value never retries sooner than a smaller one.
fn parse_retry_after(header: Option<&reqwest::header::HeaderValue>) -> Option<SystemTime> {
    let raw = header?.to_str().ok()?.trim();
    let now = SystemTime::now();
    let delay = match raw.parse::<f64>() {
        Ok(seconds) if seconds.is_finite() => {
            Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::MAX)
        }
        _ => parse_http_date(raw).map_or(Duration::from_secs(1), |date| {
            date.duration_since(now).unwrap_or(Duration::ZERO)
        }),
    };
    now.checked_add(delay.min(MAX_RETRY_AFTER))
}

/// IMF-fix HTTP date (`day-name, DD Mon YYYY HH:MM:SS GMT`) as `SystemTime`.
/// Also the provider transport's `Retry-After` parser, so the bounded year
/// check lives in one place.
pub(crate) fn parse_http_date(value: &str) -> Option<SystemTime> {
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
    let year = parts.next()?;
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i32 = year.parse().ok()?;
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
    let max = lengths.get(month.checked_sub(1)? as usize).copied()? + u32::from(month == 2 && leap);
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

/// UTC provider timestamps have fixed-width fields but different fractional precision.
pub(crate) fn utc_seconds(value: &str, max_fraction: usize) -> Option<i64> {
    let value = value.strip_suffix('Z')?;
    let main = match value.split_once('.') {
        Some((main, fraction)) => {
            if fraction.is_empty()
                || fraction.len() > max_fraction
                || !fraction.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            main
        }
        None => value,
    };
    let b = main.as_bytes();
    if b.len() != 19
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let field = |range| {
        let digits: &str = main.get(range)?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u32>().ok()
    };
    let days = days_from_civil(field(0..4)? as i32, field(5..7)?, field(8..10)?)?;
    let (hour, minute, second) = (field(11..13)?, field(14..16)?, field(17..19)?);
    if hour >= 24 || minute >= 60 || second >= 60 {
        return None;
    }
    Some(days * 86400 + i64::from(hour * 3600 + minute * 60 + second))
}

/// `fetchJson`'s attempt loop, for bytes. `attempts` is clamped to 1..=3 the
/// way the JS clamps it (`Math.max(1, Math.min(3, attempts))`).
///
/// `sleep` is injected so tests do not wait on the backoff. Production passes
/// `tokio::time::sleep`.
pub(crate) async fn get_with_retry<F, S, Fut>(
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
        // A Retry-After further than 10 s out is not waited on. A wait above
        // the cap implies a previous error (the wait is read from it), so the
        // `if let` only picks the error up instead of panicking.
        if wait > MAX_RETRY_WAIT {
            if let Some(error) = last_error {
                return Err(error);
            }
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
pub(crate) async fn get_json<F: Fetch>(
    fetch: &F,
    url: &str,
) -> Result<serde_json::Value, FetchError> {
    let bytes = get_with_retry(fetch, url, MAX_ATTEMPTS, tokio::time::sleep).await?;
    serde_json::from_slice(&bytes).map_err(|error| FetchError::Transport {
        message: format!("CDN JSON ungueltig: {url}: {error}"),
        retryable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    /// How long from now a `Retry-After` header asks to wait.
    fn wait_of(raw: &'static str) -> Duration {
        parse_retry_after(Some(&HeaderValue::from_static(raw)))
            .expect("every header yields a retry time")
            .duration_since(SystemTime::now())
            .unwrap_or(Duration::ZERO)
    }

    /// Only CommunityDragon is asked for brotli alone; Data Dragon would
    /// answer that offer uncompressed.
    #[test]
    fn only_communitydragon_is_asked_for_brotli_alone() {
        assert_eq!(
            accept_encoding("https://raw.communitydragon.org/16.24/game/items.cdtb.bin.json"),
            Some("br")
        );
        for url in [
            "https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/item.json",
            "https://ddragon.leagueoflegends.com/api/versions.json",
            "http://raw.communitydragon.org/16.24/game/items.cdtb.bin.json",
        ] {
            assert_eq!(accept_encoding(url), None, "{url}");
        }
    }

    #[test]
    fn a_retry_after_too_large_for_a_duration_is_a_long_wait_not_a_panic() {
        let hour = wait_of("3600");
        assert!(hour > Duration::from_secs(3590) && hour <= Duration::from_secs(3600));
        // Finite as an f64 but past `u64::MAX` seconds, in both spellings, and
        // one that fits a `Duration` but not a `SystemTime`.
        for raw in ["1e20", "99999999999999999999", "1e300", "1e19"] {
            let wait = wait_of(raw);
            assert!(wait > MAX_RETRY_WAIT, "{raw} must end the attempts");
            assert!(wait >= hour, "{raw} must not retry sooner than an hour");
        }
    }

    #[test]
    fn an_imf_fixdate_parses_to_its_epoch_second() {
        // The RFC 7231 example date, as epoch seconds since 1970-01-01.
        let date = parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT").expect("IMF-fixdate");
        assert_eq!(
            date.duration_since(UNIX_EPOCH).expect("after the epoch"),
            Duration::from_secs(784_111_777)
        );
        // An impossible day of month and a missing GMT suffix are rejects.
        assert!(parse_http_date("Sun, 31 Apr 1994 08:49:37 GMT").is_none());
        assert!(parse_http_date("Sun, 06 Nov 1994 08:49:37").is_none());
        assert!(parse_http_date("Sun, 01 Jan -2147483648 00:00:00 GMT").is_none());
        assert!(parse_http_date("Sun, 01 Mar +999 00:00:00 GMT").is_none());
    }

    #[test]
    fn a_retry_after_below_zero_or_unreadable_keeps_its_fallback() {
        assert_eq!(wait_of("-5"), Duration::ZERO);
        // Neither a finite number nor a date: the JS one-second fallback.
        for raw in ["soon", "inf", "NaN"] {
            let wait = wait_of(raw);
            assert!(
                wait > Duration::from_millis(900) && wait <= Duration::from_secs(1),
                "{raw} waited {wait:?}"
            );
        }
    }
}
