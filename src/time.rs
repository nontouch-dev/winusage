//! ISO-8601 parsing and short "time until reset" formatting.
//! Adapted from Claude Code Usage Monitor (MIT), see THIRD_PARTY.md.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Parse `YYYY-MM-DDTHH:MM:SS[.fraction][Z|±HH:MM]` into a `SystemTime`.
pub fn parse_iso8601(s: &str) -> Option<SystemTime> {
    let unix_secs = parse_datetime_to_unix(s)?;
    UNIX_EPOCH.checked_add(Duration::from_secs(unix_secs))
}

fn parse_datetime_to_unix(s: &str) -> Option<u64> {
    let (datetime, offset_seconds) = split_timezone(s)?;
    let datetime = match datetime.split_once('.') {
        Some((base, fraction))
            if !fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit()) =>
        {
            base
        }
        Some(_) => return None,
        None => datetime,
    };
    let bytes = datetime.as_bytes();
    if bytes.len() != 19
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }

    let year = parse_digits(&bytes[0..4])?;
    let month = parse_digits(&bytes[5..7])?;
    let day = parse_digits(&bytes[8..10])?;
    let hour = parse_digits(&bytes[11..13])?;
    let minute = parse_digits(&bytes[14..16])?;
    let second = parse_digits(&bytes[17..19])?;
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }

    let mut days: u64 = 0;
    for y in 1970..year {
        days += if is_leap(y) { 366 } else { 365 };
    }
    let month_days = [0, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    for m in 1..month {
        days += month_days[m as usize];
        if m == 2 && is_leap(year) {
            days += 1;
        }
    }
    days += day - 1;

    let local_seconds = days
        .checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + second)?;
    u64::try_from(
        i64::try_from(local_seconds)
            .ok()?
            .checked_sub(offset_seconds)?,
    )
    .ok()
}

fn split_timezone(s: &str) -> Option<(&str, i64)> {
    if let Some(datetime) = s.strip_suffix('Z') {
        return Some((datetime, 0));
    }
    if s.len() >= 25 {
        let offset_start = s.len() - 6;
        let offset = &s.as_bytes()[offset_start..];
        if matches!(offset[0], b'+' | b'-') && offset[3] == b':' {
            let hours = parse_digits(&offset[1..3])?;
            let minutes = parse_digits(&offset[4..6])?;
            if hours > 23 || minutes > 59 {
                return None;
            }
            let seconds = i64::try_from(hours * 3_600 + minutes * 60).ok()?;
            return Some((
                &s[..offset_start],
                if offset[0] == b'+' { seconds } else { -seconds },
            ));
        }
    }
    Some((s, 0))
}

fn parse_digits(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    bytes.iter().try_fold(0_u64, |value, byte| {
        value.checked_mul(10)?.checked_add(u64::from(byte - b'0'))
    })
}

fn days_in_month(year: u64, month: u64) -> u64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => 0,
    }
}

fn is_leap(y: u64) -> bool {
    (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400)
}

/// Seconds from `now` until `at`, floored at zero.
pub fn seconds_until(at: SystemTime, now: SystemTime) -> u64 {
    at.duration_since(now).map(|d| d.as_secs()).unwrap_or(0)
}

fn format_half_step(val: f64, suffix: &str) -> String {
    let rounded = (val * 2.0).round() / 2.0;
    if rounded.fract().abs() < 1e-4 {
        format!("{rounded:.0}{suffix}")
    } else {
        format!("{rounded:.1}{suffix}")
    }
}

/// Compact countdown such as `45s`, `59m`, `1.5h`, `18h`, `6.5d`, `12d` or `now`.
pub fn format_duration_short(seconds: u64) -> String {
    if seconds >= 86_400 {
        if seconds >= 864_000 {
            let days = seconds / 86_400 + u64::from(seconds % 86_400 >= 43_200);
            format!("{days}d")
        } else {
            format_half_step(seconds as f64 / 86_400.0, "d")
        }
    } else if seconds >= 3_600 {
        if seconds >= 36_000 {
            let hours = (seconds + 1800) / 3600;
            if hours >= 24 {
                "1d".to_string()
            } else {
                format!("{hours}h")
            }
        } else {
            format_half_step(seconds as f64 / 3600.0, "h")
        }
    } else if seconds >= 60 {
        let minutes = ((seconds + 30) / 60).min(59);
        format!("{minutes}m")
    } else if seconds > 0 {
        format!("{seconds}s")
    } else {
        "now".to_string()
    }
}

/// Longer countdown for tooltips: `2d 4h`, `3h 12m`, `45m`, `30s` or `now`.
pub fn format_duration_long(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else if seconds > 0 {
        format!("{seconds}s")
    } else {
        "now".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_utc_and_offsets() {
        let utc = parse_iso8601("2027-01-15T10:15:00Z").unwrap();
        assert_eq!(utc.duration_since(UNIX_EPOCH).unwrap().as_secs(), 1_800_008_100);
        let frac = parse_iso8601("2027-01-15T10:15:00.123456Z").unwrap();
        assert_eq!(frac, utc);
        let plus = parse_iso8601("2027-01-15T17:15:00+07:00").unwrap();
        assert_eq!(plus, utc);
        let minus = parse_iso8601("2027-01-15T05:15:00.5-05:00").unwrap();
        assert_eq!(minus, utc);
    }

    #[test]
    fn rejects_bad_timestamps() {
        for bad in ["", "2027-01-15", "2027-02-30T00:00:00Z", "2027-01-15T24:00:00Z", "2027-01-15T10:15:00.xZ"] {
            assert!(parse_iso8601(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn short_duration_matches_reference_boundaries() {
        for (seconds, expected) in [
            (0, "now"),
            (45, "45s"),
            (59, "59s"),
            (60, "1m"),
            (89, "1m"),
            (90, "2m"),
            (3580, "59m"),
            (3599, "59m"),
            (3600, "1h"),
            (3900, "1h"),
            (4499, "1h"),
            (4500, "1.5h"),
            (9300, "2.5h"),
            (34200, "9.5h"),
            (35100, "10h"),
            (37800, "11h"),
            (66300, "18h"),
            (84599, "23h"),
            (84600, "1d"),
            (86400, "1d"),
            (107999, "1d"),
            (108000, "1.5d"),
            (532800, "6d"),
            (565200, "6.5d"),
            (604800, "7d"),
            (842400, "10d"),
            (892800, "10d"),
            (907200, "11d"),
            (u64::MAX, "213503982334601d"),
        ] {
            assert_eq!(format_duration_short(seconds), expected, "seconds = {seconds}");
        }
    }

    #[test]
    fn long_duration() {
        assert_eq!(format_duration_long(0), "now");
        assert_eq!(format_duration_long(30), "30s");
        assert_eq!(format_duration_long(45 * 60 + 10), "45m");
        assert_eq!(format_duration_long(3 * 3600 + 12 * 60), "3h 12m");
        assert_eq!(format_duration_long(2 * 86400 + 4 * 3600 + 59), "2d 4h");
    }
}

/// Wall-clock parts of a moment in the user's time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    /// 0 = Sunday.
    pub weekday: u16,
    pub hour: u16,
    pub minute: u16,
}

/// Convert to local time with the Windows time-zone rules (DST included).
pub fn local_time(t: SystemTime) -> Option<LocalTime> {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

    // FILETIME counts 100 ns ticks since 1601-01-01.
    let ticks = t.duration_since(UNIX_EPOCH).ok()?.as_nanos() / 100 + 116_444_736_000_000_000;
    let ticks = u64::try_from(ticks).ok()?;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: valid in/out pointers to plain structs.
    unsafe {
        FileTimeToSystemTime(&file, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    Some(LocalTime {
        year: local.wYear,
        month: local.wMonth,
        day: local.wDay,
        weekday: local.wDayOfWeek,
        hour: local.wHour,
        minute: local.wMinute,
    })
}

const WEEKDAYS_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAYS_TH: [&str; 7] = ["อา.", "จ.", "อ.", "พ.", "พฤ.", "ศ.", "ส."];
const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_TH: [&str; 12] = ["ม.ค.", "ก.พ.", "มี.ค.", "เม.ย.", "พ.ค.", "มิ.ย.", "ก.ค.", "ส.ค.", "ก.ย.", "ต.ค.", "พ.ย.", "ธ.ค."];

/// When a reset happens, as a reader would say it: "14:30" today, "Thu 09:00"
/// within a week, otherwise "1 Dec".
pub fn when_text(at: LocalTime, now: LocalTime, seconds_away: u64, thai: bool) -> String {
    let same_day = (at.year, at.month, at.day) == (now.year, now.month, now.day);
    let clock = format!("{:02}:{:02}", at.hour, at.minute);
    if same_day {
        clock
    } else if seconds_away < 6 * 86_400 {
        let day = if thai { WEEKDAYS_TH } else { WEEKDAYS_EN }[usize::from(at.weekday % 7)];
        format!("{day} {clock}")
    } else {
        let month = if thai { MONTHS_TH } else { MONTHS_EN }[usize::from(at.month.clamp(1, 12) - 1)];
        format!("{} {month}", at.day)
    }
}

#[cfg(test)]
mod local_tests {
    use super::*;

    fn lt(month: u16, day: u16, weekday: u16, hour: u16, minute: u16) -> LocalTime {
        LocalTime { year: 2026, month, day, weekday, hour, minute }
    }

    #[test]
    fn reset_wording() {
        let now = lt(11, 30, 1, 15, 0);
        assert_eq!(when_text(lt(11, 30, 1, 18, 5), now, 3 * 3600, false), "18:05");
        assert_eq!(when_text(lt(12, 3, 4, 9, 0), now, 3 * 86_400, false), "Thu 09:00");
        assert_eq!(when_text(lt(12, 3, 4, 9, 0), now, 3 * 86_400, true), "พฤ. 09:00");
        assert_eq!(when_text(lt(12, 31, 4, 0, 0), now, 31 * 86_400, false), "31 Dec");
        assert_eq!(when_text(lt(12, 31, 4, 0, 0), now, 31 * 86_400, true), "31 ธ.ค.");
    }

    #[test]
    fn local_time_converts() {
        let t = local_time(SystemTime::now()).expect("local time");
        assert!((1..=12).contains(&t.month) && t.hour < 24 && t.weekday < 7);
    }
}
