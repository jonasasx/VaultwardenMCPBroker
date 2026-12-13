//! Time: an injectable clock and RFC 3339 helpers (no external time crate).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Source of the current time. Tests inject a [`ManualClock`] to cross the expiry of a stored key.
pub trait Clock: Send + Sync {
    /// The current time.
    fn now(&self) -> SystemTime;
}

/// The system clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// A clock that moves only when told to.
#[derive(Debug)]
pub struct ManualClock {
    ms: AtomicU64,
}

impl ManualClock {
    /// Starts at the current system time.
    #[must_use]
    pub fn new() -> Self {
        ManualClock {
            ms: AtomicU64::new(millis(SystemTime::now())),
        }
    }

    /// Moves the clock forward.
    pub fn advance(&self, d: Duration) {
        let add = u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
        self.ms.fetch_add(add, Ordering::SeqCst);
    }
}

impl Default for ManualClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for ManualClock {
    fn now(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(self.ms.load(Ordering::SeqCst))
    }
}

fn millis(t: SystemTime) -> u64 {
    u64::try_from(t.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis()).unwrap_or(0)
}

/// Whole seconds since the epoch.
#[must_use]
pub fn unix_secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// The time from whole seconds since the epoch.
#[must_use]
pub fn from_unix_secs(s: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(s)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// UTC calendar date of `t`.
#[must_use]
pub fn ymd(t: SystemTime) -> (i64, u32, u32) {
    let secs = i64::try_from(unix_secs(t)).unwrap_or(0);
    civil_from_days(secs.div_euclid(86_400))
}

/// `YYYY-MM-DD` (UTC).
#[must_use]
pub fn date_string(t: SystemTime) -> String {
    let (y, m, d) = ymd(t);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Parses `YYYY-MM-DD` into the start of that UTC day.
#[must_use]
pub fn parse_date(s: &str) -> Option<SystemTime> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i64 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_civil(y, m, d);
    u64::try_from(days * 86_400).ok().map(from_unix_secs)
}

/// RFC 3339 UTC with second precision.
#[must_use]
pub fn rfc3339(t: SystemTime) -> String {
    let secs = i64::try_from(unix_secs(t)).unwrap_or(0);
    let (y, mo, d) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    format!(
        "{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Parses RFC 3339 (`Z` or a numeric offset, optional fraction); `None` for anything else.
#[must_use]
pub fn parse_rfc3339(s: &str) -> Option<SystemTime> {
    let (date, rest) = s.split_once('T')?;
    let day = parse_date(date)?;
    let rest = rest.trim();
    let time_end = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (time, zone) = rest.split_at(time_end);
    let time = time.split('.').next()?;
    let mut parts = time.split(':');
    let h: u64 = parts.next()?.parse().ok()?;
    let mi: u64 = parts.next()?.parse().ok()?;
    let se: u64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let mut secs = unix_secs(day) + h * 3600 + mi * 60 + se;
    if zone.starts_with(['+', '-']) {
        let sign_neg = zone.starts_with('-');
        let (zh, zm) = zone[1..].split_once(':')?;
        let off = zh.parse::<u64>().ok()? * 3600 + zm.parse::<u64>().ok()? * 60;
        secs = if sign_neg {
            secs + off
        } else {
            secs.checked_sub(off)?
        };
    } else if !zone.eq_ignore_ascii_case("z") {
        return None;
    }
    Some(from_unix_secs(secs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let t = from_unix_secs(1_700_000_000);
        assert_eq!(rfc3339(t), "2023-11-14T22:13:20Z");
        assert_eq!(parse_rfc3339("2023-11-14T22:13:20Z"), Some(t));
        assert_eq!(parse_rfc3339("2023-11-15T01:13:20.5+03:00"), Some(t));
        assert_eq!(date_string(t), "2023-11-14");
        assert_eq!(
            parse_date("2023-11-14"),
            Some(from_unix_secs(1_699_920_000))
        );
        assert_eq!(parse_rfc3339("nope"), None);
        assert_eq!(parse_date("2023-13-01"), None);
    }

    #[test]
    fn manual_clock_moves() {
        let c = ManualClock::new();
        let a = c.now();
        c.advance(Duration::from_secs(3600));
        assert_eq!(
            c.now().duration_since(a).unwrap(),
            Duration::from_secs(3600)
        );
    }
}
