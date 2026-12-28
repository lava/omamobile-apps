// SPDX-License-Identifier: MIT
//! All alarms and timers and what happens to them as time goes by. No clock, file or sound in here:
//! `tick` is told the time and says what changed.
use crate::time::{local_date, occurrence, resolve, Countdown, Days, Now, DAY, MINUTE};
use jiff::{civil, tz::TimeZone};
use serde::{Deserialize, Serialize};

/// An alarm found late by up to this much still rings; one found later is reported as missed.
pub const GRACE: i64 = 10 * MINUTE;
/// A clock set back by less than this does not repeat an alarm that has just rung.
const JITTER: i64 = 5 * MINUTE;
/// How far back alarms are looked for after a long time off, or a clock that was years behind.
const LOOK_BACK: i64 = 40 * DAY;
pub const MOST: usize = 200;
/// Before 2010 a clock has lost its battery and says nothing about what is due. Alarms wait then.
const NO_TIME: i64 = 1_262_304_000_000;
pub fn clock_is_lost(now: &Now) -> bool {
    now.wall < NO_TIME
}

mod hhmm {
    use jiff::civil::Time;
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(t: &Time, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&format_args!("{:02}:{:02}", t.hour(), t.minute()))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Time, D::Error> {
        crate::parse::time(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
mod iso {
    use jiff::civil::Date;
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(d: &Option<Date>, s: S) -> Result<S::Ok, S::Error> {
        match d {
            Some(d) => s.collect_str(d),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Date>, D::Error> {
        Option::<String>::deserialize(d)?.map(|t| t.parse().map_err(serde::de::Error::custom)).transpose()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alarm {
    pub id: String,
    #[serde(with = "hhmm")]
    pub time: civil::Time,
    #[serde(default)]
    pub days: Days,
    /// Only on this day. Without days and date: the next time it is that late.
    #[serde(with = "iso", default)]
    pub date: Option<civil::Date>,
    #[serde(default)]
    pub label: String,
    pub sound: String,
    pub vibrate: bool,
    pub snooze_minutes: u32,
    pub enabled: bool,
    /// Do not ring on this day.
    #[serde(with = "iso", default)]
    pub skip: Option<civil::Date>,
    /// Everything up to this moment is settled: only later occurrences count.
    pub floor: i64,
}

impl Alarm {
    /// The next moment this rings, leaving out the skipped day.
    pub fn next(&self, zone: &TimeZone) -> Option<i64> {
        if !self.enabled {
            return None;
        }
        let (date, at) = self.after(self.floor, zone)?;
        if self.skip != Some(date) {
            return Some(at);
        }
        if self.days.once() { None } else { self.after(at, zone).map(|(_, at)| at) }
    }
    pub fn after(&self, floor: i64, zone: &TimeZone) -> Option<(civil::Date, i64)> {
        occurrence(self.time, self.days, self.date, floor, zone)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// As it was set, for a restart.
    pub ms: i64,
    pub run: Countdown,
    /// What was left when it was paused.
    pub paused: Option<i64>,
    pub sound: String,
    pub vibrate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Alarm,
    Timer,
}

/// Something that is ringing, or snoozed and about to again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ring {
    pub id: String,
    pub kind: Kind,
    #[serde(default)]
    pub label: String,
    pub due: i64,
    pub sound: String,
    pub vibrate: bool,
    pub snooze_minutes: u32,
    pub snoozed: bool,
    /// While it rings: until it gives up. While snoozed: until it rings again.
    pub count: Countdown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// It rang for as long as it may, and nobody came.
    NotAnswered,
    /// It was noticed too late: the phone was off or asleep, or its clock was set past it.
    TooLate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Missed {
    pub id: String,
    pub kind: Kind,
    #[serde(default)]
    pub label: String,
    /// The latest one.
    pub due: i64,
    pub reason: Reason,
    pub times: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Of the phone's speaker while an alarm rings, in percent.
    pub volume: u32,
    /// From soft to that.
    pub ramp_seconds: u32,
    pub ring_minutes: u32,
    pub snooze_minutes: u32,
    pub sound: String,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { volume: 80, ramp_seconds: 30, ring_minutes: 10, snooze_minutes: 9, sound: "dawn".into() }
    }
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Rings(String),
    Missed(String),
    /// Something else that has to be saved and told.
    Moved,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Core {
    pub alarms: Vec<Alarm>,
    pub timers: Vec<Timer>,
    pub rings: Vec<Ring>,
    pub missed: Vec<Missed>,
    pub settings: Settings,
    pub last_id: u64,
}

impl Core {
    pub fn new_id(&mut self, letter: char) -> String {
        self.last_id += 1;
        format!("{letter}{}", self.last_id)
    }

    /// Brings everything up to `now`.
    pub fn tick(&mut self, now: &Now, zone: &TimeZone) -> Vec<Event> {
        let mut events = Vec::new();
        let limit = i64::from(self.settings.ring_minutes) * MINUTE;

        for i in 0..self.rings.len() {
            let ring = &mut self.rings[i];
            let left = ring.count.remaining(now);
            if left > 0 {
                continue;
            }
            if ring.snoozed && left >= -GRACE {
                ring.snoozed = false;
                ring.count = Countdown::new(now, limit);
                events.push(Event::Rings(ring.id.clone()));
            } else {
                let reason = if ring.snoozed { Reason::TooLate } else { Reason::NotAnswered };
                let ring = ring.clone();
                self.miss(&ring, reason, &mut events);
            }
        }
        let missed = |ring: &Ring| ring.count.remaining(now) <= 0;
        self.rings.retain(|r| !missed(r));

        for i in 0..if clock_is_lost(now) { 0 } else { self.alarms.len() } {
            let alarm = &mut self.alarms[i];
            // The clock was far ahead and has been put right: what it settled in that future is open again.
            if alarm.floor > now.wall + JITTER {
                alarm.floor = now.wall;
                events.push(Event::Moved);
            }
            if !alarm.enabled {
                continue;
            }
            if alarm.skip.is_some_and(|d| d < local_date(now.wall - 2 * DAY, zone)) {
                alarm.skip = None;
            }
            let mut due = Vec::new();
            alarm.floor = alarm.floor.max(now.wall - LOOK_BACK);
            while alarm.enabled {
                let Some((date, at)) = alarm.after(alarm.floor, zone).filter(|(_, at)| *at <= now.wall) else { break };
                alarm.floor = at;
                alarm.enabled = !alarm.days.once();
                if alarm.skip == Some(date) {
                    alarm.skip = None;
                    events.push(Event::Moved);
                } else {
                    due.push(at);
                }
            }
            // A single day that the clock went past while it was wrong, or before the look back.
            if let Some(date) = alarm.date.filter(|_| alarm.enabled && alarm.after(alarm.floor, zone).is_none()) {
                alarm.enabled = false;
                due.push(resolve(date, alarm.time, zone));
            }
            let alarm = alarm.clone();
            for at in due {
                let ring = Ring {
                    id: alarm.id.clone(), kind: Kind::Alarm, label: alarm.label.clone(), due: at, sound: alarm.sound.clone(),
                    vibrate: alarm.vibrate, snooze_minutes: alarm.snooze_minutes, snoozed: false, count: Countdown::new(now, limit),
                };
                self.start(ring, now, &mut events);
            }
        }

        let (over, going): (Vec<Timer>, Vec<Timer>) = std::mem::take(&mut self.timers).into_iter()
            .partition(|t| t.paused.is_none() && t.run.remaining(now) <= 0);
        self.timers = going;
        for timer in over {
            let ring = Ring {
                id: timer.id, kind: Kind::Timer, label: timer.label, due: now.wall + timer.run.remaining(now), sound: timer.sound,
                vibrate: timer.vibrate, snooze_minutes: self.settings.snooze_minutes, snoozed: false, count: Countdown::new(now, limit),
            };
            self.start(ring, now, &mut events);
        }
        events
    }

    fn start(&mut self, ring: Ring, now: &Now, events: &mut Vec<Event>) {
        if now.wall - ring.due > GRACE {
            self.miss(&ring, Reason::TooLate, events);
            return;
        }
        self.rings.retain(|r| r.id != ring.id);
        events.push(Event::Rings(ring.id.clone()));
        self.rings.push(ring);
    }

    fn miss(&mut self, ring: &Ring, reason: Reason, events: &mut Vec<Event>) {
        let before = self.missed.iter().position(|m| m.id == ring.id).map(|i| self.missed.remove(i));
        let times = 1 + before.as_ref().map_or(0, |m| m.times);
        let due = ring.due.max(before.map_or(i64::MIN, |m| m.due));
        self.missed.push(Missed { id: ring.id.clone(), kind: ring.kind, label: ring.label.clone(), due, reason, times });
        if !events.contains(&Event::Missed(ring.id.clone())) {
            events.push(Event::Missed(ring.id.clone()));
        }
    }

    /// The wall-clock moment `tick` is needed next.
    pub fn deadline(&self, now: &Now, zone: &TimeZone) -> Option<i64> {
        let alarms = self.alarms.iter().filter(|a| a.enabled && !clock_is_lost(now)).filter_map(|a| a.after(a.floor, zone)).map(|(_, at)| at);
        let timers = self.timers.iter().filter(|t| t.paused.is_none()).map(|t| now.wall + t.run.remaining(now));
        let rings = self.rings.iter().map(|r| now.wall + r.count.remaining(now));
        alarms.chain(timers).chain(rings).min()
    }

    /// What makes a sound next, and when: alarms, timers and the end of a snooze.
    pub fn next(&self, now: &Now, zone: &TimeZone) -> Option<(i64, Kind, String)> {
        let alarms = self.alarms.iter().filter_map(|a| Some((a.next(zone)?, Kind::Alarm, a.id.clone())));
        let timers = self.timers.iter().filter(|t| t.paused.is_none()).map(|t| (now.wall + t.run.remaining(now), Kind::Timer, t.id.clone()));
        let rings = self.rings.iter().filter(|r| r.snoozed).map(|r| (now.wall + r.count.remaining(now), r.kind, r.id.clone()));
        alarms.chain(timers).chain(rings).min_by_key(|(at, ..)| *at)
    }
}
