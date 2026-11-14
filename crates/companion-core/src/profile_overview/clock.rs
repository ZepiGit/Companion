//! Calendar helpers on Unix milliseconds for the profile tab. The core owns
//! no clock: callers pass `Date.now()`, and the profile tab needs only the
//! calendar year (the season stripe) and a fallback date text (the offline
//! notice, until the platform formats it for the language).

/// A JS `Date` holds at most this many milliseconds from the epoch.
const MAX_DATE_MS: f64 = 8.64e15;

/// `new Date(Number(timestamp))` is valid: a finite number inside the Date
/// range. `None` reads as an unknown age.
pub fn valid_instant(timestamp: Option<f64>) -> Option<i64> {
    let ms = timestamp?;
    (ms.is_finite() && ms.abs() <= MAX_DATE_MS).then_some(ms as i64)
}

/// Days since the epoch to (year, month, day), Howard Hinnant's
/// `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (year + i64::from(month <= 2), month, day)
}

/// The calendar year (UTC) of an instant.
pub fn year_of_ms(ms: i64) -> i32 {
    civil_from_days(ms.div_euclid(86_400_000)).0 as i32
}

/// The calendar year the user's clock shows at an instant (`new Date()
/// .getFullYear()`): `utc_offset_minutes` is the zone's offset east of UTC at
/// that instant, so the platform reads it (`-getTimezoneOffset()`), not this
/// crate. The season stripe lists the years before this one.
pub fn local_year_of_ms(ms: i64, utc_offset_minutes: i32) -> i32 {
    year_of_ms(ms + i64::from(utc_offset_minutes) * 60_000)
}

/// `2026-11-13 14:05` (UTC): the neutral date text of the offline notice.
pub fn format_utc_minute(ms: i64) -> String {
    let (year, month, day) = civil_from_days(ms.div_euclid(86_400_000));
    let minutes = ms.div_euclid(60_000).rem_euclid(1440);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        minutes / 60,
        minutes % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calendar_year_follows_utc() {
        assert_eq!(year_of_ms(1_700_000_000_000), 2023, "the oracle clock");
        assert_eq!(
            year_of_ms(1_767_225_599_999),
            2025,
            "the last millisecond of 2025"
        );
        assert_eq!(
            year_of_ms(1_767_225_600_000),
            2026,
            "the first millisecond of 2026"
        );
        assert_eq!(year_of_ms(0), 1970);
        assert_eq!(year_of_ms(-1), 1969);
    }

    /// The last millisecond of 2025 and the first of 2026 in UTC. The values
    /// were read from `new Date(ms).getFullYear()` under the named zones.
    const LAST_OF_2025: i64 = 1_767_225_599_999;
    const FIRST_OF_2026: i64 = 1_767_225_600_000;
    const MINUTE: i64 = 60_000;

    #[test]
    fn the_local_year_runs_ahead_of_utc_east_of_greenwich() {
        // Pacific/Auckland (+13:00 in January), Asia/Kolkata (+05:30).
        assert_eq!(year_of_ms(LAST_OF_2025), 2025, "UTC still counts 2025");
        assert_eq!(local_year_of_ms(LAST_OF_2025, 13 * 60), 2026);
        assert_eq!(local_year_of_ms(LAST_OF_2025, 330), 2026);
        // Local midnight in Kolkata is 18:30 UTC of the day before.
        let midnight = FIRST_OF_2026 - 330 * MINUTE;
        assert_eq!(local_year_of_ms(midnight - 1, 330), 2025);
        assert_eq!(local_year_of_ms(midnight, 330), 2026);
    }

    #[test]
    fn the_local_year_runs_behind_utc_west_of_greenwich() {
        // America/Los_Angeles (-08:00 in January), Pacific/Pago_Pago (-11:00).
        assert_eq!(year_of_ms(FIRST_OF_2026), 2026, "UTC already counts 2026");
        assert_eq!(local_year_of_ms(FIRST_OF_2026, -8 * 60), 2025);
        assert_eq!(local_year_of_ms(FIRST_OF_2026, -11 * 60), 2025);
        let midnight = FIRST_OF_2026 + 8 * 60 * MINUTE;
        assert_eq!(local_year_of_ms(midnight - 1, -8 * 60), 2025);
        assert_eq!(local_year_of_ms(midnight, -8 * 60), 2026);
    }

    #[test]
    fn a_zero_offset_is_utc() {
        for ms in [0, -1, LAST_OF_2025, FIRST_OF_2026, 1_700_000_000_000] {
            assert_eq!(local_year_of_ms(ms, 0), year_of_ms(ms));
        }
    }

    #[test]
    fn the_fallback_date_names_the_minute() {
        assert_eq!(format_utc_minute(1_700_000_000_000), "2023-11-14 22:13");
        assert_eq!(format_utc_minute(0), "1970-01-01 00:00");
    }

    #[test]
    fn an_instant_outside_the_date_range_is_unknown() {
        assert_eq!(
            valid_instant(Some(1_750_050_000_000.0)),
            Some(1_750_050_000_000)
        );
        assert_eq!(valid_instant(Some(f64::NAN)), None);
        assert_eq!(valid_instant(Some(8.64e15 + 1.0)), None);
        assert_eq!(valid_instant(None), None);
    }
}
