//! `Carbon::parse($value)->format($format)` for the values admin records hold: PHP `date()`
//! format tokens over a parsed moment, without Carbon. Mirrors Node's `phpDate.ts`.

use std::fmt::Write as _;
use std::sync::LazyLock;

use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Utc};
use regex::Regex;

/// A date, optional time, optional fraction and optional offset (`2024-03-15 10:30:00+02:00`).
static DATE_TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,9}))?)?)?\s*(Z|[+-]\d{2}:?\d{2})?$",
    )
    .expect("valid date-time pattern")
});
/// A bare wall-clock time (`10:30`, `10:30:15.5`): today at that time.
static TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,9}))?)?$").expect("valid time pattern")
});

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// How the parsed value named its zone: none (a UTC wall clock), `Z`, or a numeric offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zone {
    Naive,
    Zulu,
    Offset,
}

#[derive(Debug, Clone, Copy)]
struct Moment {
    at: DateTime<FixedOffset>,
    zone: Zone,
}

/// Formats `raw` with PHP `date()` tokens (`d.m.Y`, `Y-m-d H:i`, `D, d M Y`, `\T` escapes).
/// A value without an offset is a wall clock in UTC; one with an offset keeps it. A value
/// that does not parse comes back unchanged, as PHP's `KindFormat` leaves it.
#[must_use]
pub fn format_php_date(raw: &str, format: &str) -> String {
    match parse(raw) {
        Some(moment) => render(&moment, format),
        None => raw.to_string(),
    }
}

fn parse(raw: &str) -> Option<Moment> {
    let text = raw.trim();
    if let Some(caps) = DATE_TIME.captures(text) {
        let num = |i: usize| caps.get(i).map_or(Ok(0), |m| m.as_str().parse::<u32>());
        let date = NaiveDate::from_ymd_opt(num(1).ok()? as i32, num(2).ok()?, num(3).ok()?)?;
        let time = NaiveTime::from_hms_micro_opt(
            num(4).ok()?,
            num(5).ok()?,
            num(6).ok()?,
            micros(caps.get(7).map(|m| m.as_str())),
        )?;
        return with_offset(date.and_time(time), caps.get(8).map(|m| m.as_str()));
    }
    if let Some(caps) = TIME.captures(text) {
        let num = |i: usize| caps.get(i).map_or(Ok(0), |m| m.as_str().parse::<u32>());
        let time = NaiveTime::from_hms_micro_opt(
            num(1).ok()?,
            num(2).ok()?,
            num(3).ok()?,
            micros(caps.get(4).map(|m| m.as_str())),
        )?;
        return with_offset(Utc::now().date_naive().and_time(time), None);
    }
    DateTime::parse_from_rfc2822(text).ok().map(|at| Moment {
        at,
        zone: Zone::Offset,
    })
}

fn micros(fraction: Option<&str>) -> u32 {
    let digits: String = fraction.unwrap_or("").chars().take(6).collect();
    format!("{digits:0<6}").parse().unwrap_or(0)
}

fn with_offset(clock: NaiveDateTime, offset: Option<&str>) -> Option<Moment> {
    let (seconds, zone) = match offset {
        None => (0, Zone::Naive),
        Some(z) if z.eq_ignore_ascii_case("z") => (0, Zone::Zulu),
        Some(text) => (offset_seconds(text)?, Zone::Offset),
    };
    let fixed = FixedOffset::east_opt(seconds)?;
    let at = clock.and_local_timezone(fixed).single()?;
    Some(Moment { at, zone })
}

fn offset_seconds(text: &str) -> Option<i32> {
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let digits: String = text[1..].chars().filter(char::is_ascii_digit).collect();
    let hours: i32 = digits.get(..2)?.parse().ok()?;
    let minutes: i32 = digits.get(2..4)?.parse().ok()?;
    Some(sign * (hours * 3600 + minutes * 60))
}

fn render(m: &Moment, format: &str) -> String {
    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.extend(chars.next()),
            'c' => out.push_str(&render(m, "Y-m-d\\TH:i:sP")),
            'r' => out.push_str(&render(m, "D, d M Y H:i:s O")),
            other => token(&mut out, m, other),
        }
    }
    out
}

fn token(out: &mut String, m: &Moment, ch: char) {
    let at = &m.at;
    let weekday = at.weekday().num_days_from_sunday() as usize;
    let month = at.month0() as usize;
    let hour12 = match at.hour() % 12 {
        0 => 12,
        h => h,
    };
    // Writing to a String cannot fail.
    let _ = match ch {
        'd' => write!(out, "{:02}", at.day()),
        'D' => write!(out, "{}", &DAYS[weekday][..3]),
        'j' => write!(out, "{}", at.day()),
        'l' => write!(out, "{}", DAYS[weekday]),
        'N' => write!(out, "{}", at.weekday().number_from_monday()),
        'S' => write!(out, "{}", ordinal_suffix(at.day())),
        'w' => write!(out, "{weekday}"),
        'z' => write!(out, "{}", at.ordinal0()),
        'W' => write!(out, "{:02}", at.iso_week().week()),
        'F' => write!(out, "{}", MONTHS[month]),
        'm' => write!(out, "{:02}", at.month()),
        'M' => write!(out, "{}", &MONTHS[month][..3]),
        'n' => write!(out, "{}", at.month()),
        't' => write!(out, "{}", days_in_month(at.year(), at.month())),
        'L' => write!(out, "{}", u8::from(is_leap(at.year()))),
        'o' => write!(out, "{}", at.iso_week().year()),
        'Y' => write!(out, "{}", at.year()),
        'y' => write!(out, "{:02}", at.year().rem_euclid(100)),
        'a' => write!(out, "{}", if at.hour() < 12 { "am" } else { "pm" }),
        'A' => write!(out, "{}", if at.hour() < 12 { "AM" } else { "PM" }),
        'g' => write!(out, "{hour12}"),
        'G' => write!(out, "{}", at.hour()),
        'h' => write!(out, "{hour12:02}"),
        'H' => write!(out, "{:02}", at.hour()),
        'i' => write!(out, "{:02}", at.minute()),
        's' => write!(out, "{:02}", at.second()),
        'u' => write!(out, "{:06}", at.timestamp_subsec_micros()),
        'v' => write!(out, "{:03}", at.timestamp_subsec_millis()),
        'e' | 'T' => write!(out, "{}", zone_name(m)),
        'O' => write!(out, "{}", offset_text(m, false)),
        'P' => write!(out, "{}", offset_text(m, true)),
        'p' => match at.offset().local_minus_utc() {
            0 => write!(out, "Z"),
            _ => write!(out, "{}", offset_text(m, true)),
        },
        'Z' => write!(out, "{}", at.offset().local_minus_utc()),
        'U' => write!(out, "{}", at.timestamp()),
        other => write!(out, "{other}"),
    };
}

fn zone_name(m: &Moment) -> String {
    match m.zone {
        Zone::Naive => "UTC".into(),
        Zone::Zulu => "Z".into(),
        Zone::Offset => offset_text(m, true),
    }
}

/// `+02:00`, or `+0200` without the colon.
fn offset_text(m: &Moment, colon: bool) -> String {
    let seconds = m.at.offset().local_minus_utc();
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.abs() / 60;
    let sep = if colon { ":" } else { "" };
    format!("{sign}{:02}{sep}{:02}", minutes / 60, minutes % 60)
}

fn ordinal_suffix(day: u32) -> &'static str {
    if (11..=13).contains(&(day % 100)) {
        return "th";
    }
    match day % 10 {
        1 => "st",
        2 => "nd",
        3 => "rd",
        _ => "th",
    }
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|first| first.pred_opt())
        .map_or(31, |last| last.day())
}

#[cfg(test)]
mod tests {
    use super::format_php_date;

    #[test]
    fn formats_php_tokens() {
        let at = "2024-03-05 09:07:03";
        assert_eq!(format_php_date(at, "d.m.Y"), "05.03.2024");
        assert_eq!(format_php_date(at, "Y-m-d H:i:s"), "2024-03-05 09:07:03");
        assert_eq!(format_php_date(at, "j M Y, g:i A"), "5 Mar 2024, 9:07 AM");
        assert_eq!(format_php_date(at, "l jS F"), "Tuesday 5th March");
        assert_eq!(
            format_php_date(at, "D N w z t L W o y"),
            "Tue 2 2 64 31 1 10 2024 24"
        );
        assert_eq!(format_php_date(at, "\\Y\\-Y"), "Y-2024");
        assert_eq!(format_php_date(at, "c"), "2024-03-05T09:07:03+00:00");
        assert_eq!(format_php_date(at, "e T U"), "UTC UTC 1709629623");
    }

    #[test]
    fn parses_record_shapes() {
        assert_eq!(
            format_php_date("2024-03-05", "d.m.Y H:i"),
            "05.03.2024 00:00"
        );
        assert_eq!(
            format_php_date("2024-03-05T09:07:03.250Z", "H:i:s.v e"),
            "09:07:03.250 Z"
        );
        assert_eq!(
            format_php_date("2024-03-05T09:07:03+02:00", "H:i O P Z"),
            "09:07 +0200 +02:00 7200"
        );
        assert_eq!(format_php_date("14:30", "g:i a"), "2:30 pm");
    }

    #[test]
    fn unparseable_values_pass_through() {
        assert_eq!(format_php_date("not a date", "Y"), "not a date");
        assert_eq!(format_php_date("2024-13-01", "Y"), "2024-13-01");
    }
}
