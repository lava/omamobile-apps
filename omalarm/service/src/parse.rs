// SPDX-License-Identifier: MIT
//! What people and agents write for times, days and lengths. Anything that could be read two ways
//! is refused.
use crate::time::{Days, DAY_NAMES, HOUR, MINUTE, SECOND};
use jiff::civil;

pub fn time(text: &str) -> Result<civil::Time, String> {
    let bad = || format!("\"{text}\" is not a time of day. Write it as 07:30, or 7:30pm.");
    let lower = text.trim().to_ascii_lowercase();
    let (digits, noon) = match (lower.strip_suffix("am"), lower.strip_suffix("pm")) {
        (Some(rest), _) => (rest.trim_end(), Some(false)),
        (_, Some(rest)) => (rest.trim_end(), Some(true)),
        _ => (lower.as_str(), None),
    };
    let number = |s: &str| -> Option<i8> { (matches!(s.len(), 1 | 2) && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok())? };
    let (hour, minute) = match digits.split_once(':') {
        Some((h, m)) if m.len() == 2 => (number(h), number(m)),
        None if noon.is_some() => (number(digits), Some(0)),
        _ => (None, None),
    };
    let (Some(mut hour), Some(minute)) = (hour, minute) else { return Err(bad()) };
    if let Some(pm) = noon {
        if !(1..=12).contains(&hour) {
            return Err(bad());
        }
        hour = hour % 12 + if pm { 12 } else { 0 };
    }
    civil::Time::new(hour, minute, 0, 0).map_err(|_| bad())
}

pub fn days(text: &str) -> Result<Days, String> {
    let lower = text.trim().to_ascii_lowercase();
    match lower.as_str() {
        "once" | "none" => return Ok(Days(0)),
        "daily" | "everyday" => return Ok(Days::ALL),
        _ => {}
    }
    let day = |name: &str| {
        let full = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
        DAY_NAMES.iter().position(|d| *d == name).or_else(|| full.iter().position(|d| *d == name))
            .ok_or_else(|| format!("\"{name}\" is not a day. Write mon,wed,fri or mon-fri, daily, weekdays, weekend or once."))
    };
    let mut out = 0;
    for part in lower.split(',').map(str::trim) {
        match part {
            "weekdays" => out |= 0b001_1111,
            "weekend" | "weekends" => out |= 0b110_0000,
            _ => {
                let (from, to) = match part.split_once('-') {
                    Some((a, b)) => (day(a.trim())?, day(b.trim())?),
                    None => (day(part)?, day(part)?),
                };
                let mut i = from;
                out |= 1 << i;
                while i != to {
                    i = (i + 1) % 7;
                    out |= 1 << i;
                }
            }
        }
    }
    Ok(Days(out))
}

/// `today` and `tomorrow` count from the given day.
pub fn date(text: &str, today: civil::Date) -> Result<civil::Date, String> {
    let bad = || format!("\"{text}\" is not a date. Write it as 2027-01-31, today or tomorrow.");
    match text.trim().to_ascii_lowercase().as_str() {
        "today" => Ok(today),
        "tomorrow" => today.tomorrow().map_err(|_| bad()),
        iso if iso.len() == 10 => iso.parse().map_err(|_| bad()),
        _ => Err(bad()),
    }
}

/// 10m, 1h30m, 90s. A bare number is refused: nobody can know its unit.
pub fn length(text: &str) -> Result<i64, String> {
    let bad = || format!("\"{text}\" is not a length of time. Write it as 10m, 1h30m or 90s.");
    let lower = text.trim().to_ascii_lowercase();
    let (mut total, mut number, mut last) = (0i64, String::new(), i64::MAX);
    for c in lower.chars().filter(|c| *c != ' ') {
        if c.is_ascii_digit() {
            number.push(c);
            continue;
        }
        let unit = match c {
            'h' => HOUR,
            'm' => MINUTE,
            's' => SECOND,
            _ => return Err(bad()),
        };
        if unit >= last || number.len() > 6 {
            return Err(bad());
        }
        last = unit;
        total += number.parse::<i64>().map_err(|_| bad())? * unit;
        number.clear();
    }
    if !number.is_empty() || !(SECOND..=100 * HOUR).contains(&total) {
        return Err(bad());
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        for (text, h, m) in [("07:30", 7, 30), ("7:30", 7, 30), ("0:00", 0, 0), ("23:59", 23, 59), ("7:30pm", 19, 30), ("7 PM", 19, 0), ("12am", 0, 0), ("12:15pm", 12, 15)] {
            assert_eq!(time(text).unwrap(), civil::time(h, m, 0, 0), "{text}");
        }
        for text in ["", "7", "24:00", "07:60", "7:3", "0730", "13pm", "0am", "-1:30", "07:30:00", "x", "+7:30"] {
            assert!(time(text).is_err(), "{text}");
        }
    }
    #[test]
    fn weekdays() {
        for (text, bits) in [("mon-fri", 0b11111), ("weekdays", 0b11111), ("sat-mon", 0b1100001), ("mon,wed,Friday", 0b10101), ("daily", 127), ("weekend", 0b1100000), ("once", 0), ("sun", 64)] {
            assert_eq!(days(text).unwrap().0, bits, "{text}");
        }
        for text in ["", "m", "mon-", "mon;tue", "mo"] {
            assert!(days(text).is_err(), "{text}");
        }
    }
    #[test]
    fn lengths() {
        for (text, ms) in [("10m", 10 * MINUTE), ("1h30m", 90 * MINUTE), ("90s", 90 * SECOND), ("1h 5s", HOUR + 5 * SECOND)] {
            assert_eq!(length(text).unwrap(), ms, "{text}");
        }
        for text in ["", "10", "5:00", "0m", "m", "10m5", "5s1h", "1m1m", "101h", "9999999999999m", "1.5h"] {
            assert!(length(text).is_err(), "{text}");
        }
    }
    #[test]
    fn dates() {
        let today = civil::date(2026, 12, 31);
        assert_eq!(date("tomorrow", today).unwrap(), civil::date(2027, 1, 1));
        assert_eq!(date("2027-02-03", today).unwrap(), civil::date(2027, 2, 3));
        for text in ["2027-02-30", "3.2.2027", "friday", "20270203"] {
            assert!(date(text, today).is_err(), "{text}");
        }
    }
}
