// SPDX-License-Identifier: MIT
//! Clocks and calendars, without reading any clock: `Now` comes from outside.
use jiff::{civil, tz::TimeZone, Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

pub const SECOND: i64 = 1000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

/// One look at the clocks, in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Now {
    /// Since 1970, and may jump.
    pub wall: i64,
    /// Since the phone started, sleep included. Never jumps.
    pub boot: i64,
    /// Tells one start of the phone from another.
    pub boot_id: String,
}

/// A length of time that began at some moment. While the phone runs, setting its clock does not
/// change how long this lasts; across a restart the wall clock is all there is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Countdown {
    pub start: Now,
    pub ms: i64,
}

impl Countdown {
    pub fn new(now: &Now, ms: i64) -> Self {
        Countdown { start: now.clone(), ms }
    }
    pub fn elapsed(&self, now: &Now) -> i64 {
        let gone = if self.start.boot_id == now.boot_id { now.boot - self.start.boot } else { now.wall - self.start.wall };
        gone.max(0)
    }
    /// Negative once it is over.
    pub fn remaining(&self, now: &Now) -> i64 {
        self.ms - self.elapsed(now)
    }
}

/// Days of the week, Monday first. None at all means "once".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Days(pub u8);

pub const DAY_NAMES: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

impl Days {
    pub const ALL: Days = Days(0b111_1111);
    pub fn once(self) -> bool {
        self.0 == 0
    }
    pub fn has(self, day: civil::Weekday) -> bool {
        self.0 >> day.to_monday_zero_offset() & 1 == 1
    }
    pub fn names(self) -> Vec<&'static str> {
        (0..7).filter(|i| self.0 >> i & 1 == 1).map(|i| DAY_NAMES[i]).collect()
    }
}

impl Serialize for Days {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.names().serialize(s)
    }
}
impl<'de> Deserialize<'de> for Days {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut out = 0;
        for name in Vec::<String>::deserialize(d)? {
            let i = DAY_NAMES.iter().position(|n| *n == name).ok_or_else(|| serde::de::Error::custom(format!("no such day: {name}")))?;
            out |= 1 << i;
        }
        Ok(Days(out))
    }
}

pub fn stamp(ms: i64) -> Timestamp {
    Timestamp::from_millisecond(ms).unwrap_or(if ms < 0 { Timestamp::MIN } else { Timestamp::MAX })
}
pub fn local_date(ms: i64, zone: &TimeZone) -> civil::Date {
    zone.to_datetime(stamp(ms)).date()
}

/// When the clocks on the wall show this. A time that is skipped in spring counts from before the
/// change (02:30 becomes 03:30); of one that comes twice in autumn, the first.
pub fn resolve(date: civil::Date, time: civil::Time, zone: &TimeZone) -> i64 {
    zone.to_ambiguous_timestamp(date.to_datetime(time)).compatible().map_or(i64::MAX, |t| t.as_millisecond())
}

/// The first moment later than `floor` at which an alarm at `time` is due.
pub fn occurrence(time: civil::Time, days: Days, only: Option<civil::Date>, floor: i64, zone: &TimeZone) -> Option<(civil::Date, i64)> {
    if let Some(date) = only {
        let at = resolve(date, time, zone);
        return (at > floor && at < i64::MAX).then_some((date, at));
    }
    // A day early, as `resolve` can land on the next day where a zone skips midnight or a whole day.
    let mut date = local_date(floor, zone).checked_sub(2.days()).ok()?;
    for _ in 0..12 {
        if days.once() || days.has(date.weekday()) {
            let at = resolve(date, time, zone);
            if at > floor && at < i64::MAX {
                return Some((date, at));
            }
        }
        date = date.tomorrow().ok()?;
    }
    None
}
