// SPDX-License-Identifier: MIT
//! What rings when, on a clock that only moves when told.
use jiff::{civil, tz::TimeZone};
use omalarm::model::{Core, Event, Kind, Reason, GRACE};
use omalarm::request::{handle, Then};
use omalarm::time::{stamp, Now, DAY, HOUR, MINUTE, SECOND};
use serde_json::{json, Value};

/// Asking the system's database each time is slow.
fn tz(name: &str) -> TimeZone {
    thread_local!(static KNOWN: std::cell::RefCell<std::collections::HashMap<String, TimeZone>> = Default::default());
    KNOWN.with_borrow_mut(|known| known.entry(name.into()).or_insert_with(|| TimeZone::get(name).unwrap()).clone())
}

struct Phone {
    core: Core,
    now: Now,
    zone: TimeZone,
    /// (id, local time when it rang)
    rang: Vec<(String, String)>,
    missed: Vec<String>,
}

fn at(zone: &str, text: &str) -> i64 {
    let zone = tz(zone);
    zone.to_ambiguous_timestamp(text.parse::<civil::DateTime>().unwrap()).compatible().unwrap().as_millisecond()
}

impl Phone {
    fn new(zone: &str, start: &str) -> Phone {
        let wall = at(zone, start);
        Phone { core: Core::default(), now: Now { wall, boot: 1000, boot_id: "one".into() }, zone: tz(zone), rang: vec![], missed: vec![] }
    }
    fn ask(&mut self, request: Value) -> Value {
        self.tick();
        handle(&mut self.core, &request, &self.now, &self.zone).unwrap_or_else(|e| panic!("{request}: {e:?}")).0
    }
    fn refused(&mut self, request: Value) -> &'static str {
        handle(&mut self.core, &request, &self.now, &self.zone).unwrap_err().code
    }
    fn add(&mut self, time: &str, more: Value) -> String {
        let mut r = json!({"op": "add", "time": time});
        r.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.ask(r)["alarm"]["id"].as_str().unwrap().into()
    }
    fn local(&self) -> String {
        stamp(self.now.wall).to_zoned(self.zone.clone()).strftime("%Y-%m-%d %H:%M %Z").to_string()
    }
    fn tick(&mut self) {
        for event in self.core.tick(&self.now, &self.zone) {
            match event {
                Event::Rings(id) => self.rang.push((id, self.local())),
                Event::Missed(id) => self.missed.push(id),
                Event::Moved => {}
            }
        }
        // Whatever is left lies in the future, or the service would spin.
        if let Some(next) = self.core.deadline(&self.now, &self.zone) {
            assert!(next > self.now.wall, "due at {next}, now {}", self.now.wall);
        }
    }
    fn sleep(&mut self, ms: i64) {
        self.now.wall += ms;
        self.now.boot += ms;
    }
    /// Lets time pass the way the service does: from deadline to deadline.
    fn pass(&mut self, ms: i64) {
        let end = self.now.wall + ms;
        self.tick();
        while let Some(next) = self.core.deadline(&self.now, &self.zone).filter(|n| *n <= end) {
            self.sleep(next - self.now.wall);
            self.tick();
        }
        self.sleep(end - self.now.wall);
        self.tick();
    }
    /// The same, with somebody who dismisses at once.
    fn live(&mut self, ms: i64) {
        let end = self.now.wall + ms;
        self.tick();
        self.core.rings.clear();
        while let Some(next) = self.core.deadline(&self.now, &self.zone).filter(|n| *n <= end) {
            self.sleep(next - self.now.wall);
            self.tick();
            self.core.rings.retain(|r| r.snoozed);
        }
        self.sleep(end - self.now.wall);
        self.tick();
    }
    fn times(&self) -> Vec<&str> {
        self.rang.iter().map(|(_, t)| t.as_str()).collect()
    }
    fn reboot(&mut self, off: i64) {
        self.now.wall += off;
        self.now.boot = 500;
        self.now.boot_id = format!("{}+", self.now.boot_id);
        self.tick();
    }
}

const BERLIN: &str = "Europe/Berlin";

#[test]
fn once_rings_once_and_switches_off() {
    let mut p = Phone::new(BERLIN, "2026-12-28T22:00");
    p.add("07:30", json!({}));
    p.live(5 * DAY);
    assert_eq!(p.times(), ["2026-12-29 07:30 CET"]);
    assert!(!p.core.alarms[0].enabled);
}

#[test]
fn the_same_minute_means_tomorrow() {
    let mut p = Phone::new(BERLIN, "2026-12-28T07:30");
    p.add("07:30", json!({}));
    p.live(2 * DAY);
    assert_eq!(p.times(), ["2026-12-29 07:30 CET"]);
}

#[test]
fn weekdays() {
    let mut p = Phone::new(BERLIN, "2026-12-31T12:00"); // a Thursday
    p.add("06:15", json!({"days": "mon-fri"}));
    p.live(7 * DAY);
    assert_eq!(p.times(), ["2027-01-01 06:15 CET", "2027-01-04 06:15 CET", "2027-01-05 06:15 CET", "2027-01-06 06:15 CET", "2027-01-07 06:15 CET"]);
}

#[test]
fn a_date() {
    let mut p = Phone::new(BERLIN, "2026-12-28T12:00");
    p.add("06:15", json!({"date": "2027-02-03"}));
    assert_eq!(p.refused(json!({"op": "add", "time": "06:15", "date": "2026-12-28"})), "invalid");
    assert_eq!(p.refused(json!({"op": "add", "time": "06:15", "date": "2027-02-03", "days": "mon"})), "invalid");
    p.live(60 * DAY);
    assert_eq!(p.times(), ["2027-02-03 06:15 CET"]);
    assert!(!p.core.alarms[0].enabled);
    assert_eq!(p.refused(json!({"op": "enable", "id": "a1"})), "invalid");
}

#[test]
fn a_skipped_hour_rings_once_after_the_change() {
    let mut p = Phone::new(BERLIN, "2026-03-28T12:00");
    p.add("02:30", json!({"days": "daily"}));
    let once = p.add("02:15", json!({}));
    let view = p.ask(json!({"op": "edit", "id": once, "label": "x"}));
    assert_eq!(view["alarm"]["next"]["at"], "2026-03-29T03:15:00+02:00");
    assert!(view["alarm"]["note"].as_str().unwrap().contains("rings at 03:15"));
    p.live(2 * DAY);
    assert_eq!(p.times(), ["2026-03-29 03:15 CEST", "2026-03-29 03:30 CEST", "2026-03-30 02:30 CEST"]);
}

#[test]
fn a_doubled_hour_rings_the_first_time_only() {
    let mut p = Phone::new(BERLIN, "2026-10-24T12:00");
    p.add("02:30", json!({"days": "daily"}));
    p.live(2 * DAY);
    assert_eq!(p.times(), ["2026-10-25 02:30 CEST", "2026-10-26 02:30 CET"]);
}

#[test]
fn set_between_the_two_doubled_hours() {
    let mut p = Phone::new(BERLIN, "2026-10-25T02:45"); // the first 02:45
    p.sleep(HOUR); // the second
    assert_eq!(p.local(), "2026-10-25 02:45 CET");
    p.add("02:50", json!({}));
    // The first 02:50 has passed, so it is tomorrow's; the answer says so.
    p.live(2 * DAY);
    assert_eq!(p.times(), ["2026-10-26 02:50 CET"]);
}

/// Every alarm rings exactly once for each of its days, at its own time where that exists, in
/// zones with every kind of change: half hours, at midnight, a day that was left out.
#[test]
fn exactly_once_a_day_everywhere() {
    let zones = [
        (BERLIN, "2026-03-20T00:00"), (BERLIN, "2026-10-18T00:00"), ("America/New_York", "2026-03-01T00:00"), ("America/New_York", "2026-10-25T00:00"),
        ("Australia/Lord_Howe", "2026-03-28T00:00"), ("Australia/Lord_Howe", "2026-09-28T00:00"), ("America/Santiago", "2026-08-30T00:00"),
        ("America/Havana", "2026-03-01T00:00"), ("America/Havana", "2026-10-25T00:00"), ("Asia/Kathmandu", "2026-01-01T00:00"),
        ("Pacific/Apia", "2011-12-20T00:00"), ("Africa/Casablanca", "2026-02-08T00:00"), ("America/Scoresbysund", "2024-03-25T00:00"),
        ("Asia/Tehran", "2022-03-15T00:00"), ("UTC", "2026-02-20T00:00"),
    ];
    for (name, start) in zones {
        let zone = tz(name);
        let begin = at(name, start) - 1;
        let quarters: Vec<(i64, civil::DateTime)> = (0..=21 * 96).map(|i| begin / (15 * MINUTE) * (15 * MINUTE) + i * 15 * MINUTE)
            .filter(|t| *t > begin && *t <= begin + 21 * DAY).map(|t| (t, zone.to_datetime(stamp(t)))).collect();
        for quarter in 0..96i64 {
            for days in ["daily", "sun", "mon-fri"] {
                let mut p = Phone::new(name, start);
                p.sleep(-1);
                let time = format!("{:02}:{:02}", quarter / 4, quarter % 4 * 15);
                p.add(&time, json!({"days": days}));
                let alarm = p.core.alarms[0].clone();
                let mut rings = Vec::new();
                let end = p.now.wall + 21 * DAY;
                while let Some(next) = p.core.deadline(&p.now, &p.zone).filter(|n| *n <= end) {
                    p.sleep(next - p.now.wall);
                    p.tick();
                    p.core.rings.clear();
                    rings.push(next);
                }
                assert!(p.missed.is_empty());
                assert!(rings.windows(2).all(|w| w[0] < w[1]), "{name} {time} {days}");
                // Independently: look at the clock on the wall at every quarter of an hour.
                let mut expected = Vec::new();
                let mut seen: Option<civil::Date> = None;
                for (t, local) in &quarters {
                    if local.time() == alarm.time && alarm.days.has(local.weekday()) && seen != Some(local.date()) {
                        expected.push(*t);
                        seen = Some(local.date());
                    }
                }
                for t in &expected {
                    assert!(rings.contains(t), "{name} {time} {days}: did not ring at {}", stamp(*t).to_zoned(zone.clone()));
                }
                // What is left are days without this time: one ring each, within the day after the change.
                let odd: Vec<_> = rings.iter().filter(|t| !expected.contains(t)).collect();
                assert!(odd.len() <= 1, "{name} {time} {days}: {odd:?}");
                for t in odd {
                    let shown = zone.to_datetime(stamp(*t));
                    assert!(shown.time() != alarm.time || name == "Pacific/Apia", "{name} {time}: rang twice at {shown}");
                    assert!(!expected.iter().any(|e| zone.to_datetime(stamp(*e)).date() == shown.date()) || quarter / 4 == 23 || name == "Pacific/Apia", "{name} {time} {days} {shown}");
                }
            }
        }
    }
}

#[test]
fn travelling_west_and_east() {
    // In the evening before: the alarm follows the clock on the wall.
    let mut p = Phone::new(BERLIN, "2026-12-28T22:00");
    p.add("07:30", json!({"days": "daily"}));
    p.pass(HOUR);
    p.zone = tz("America/New_York");
    p.live(DAY);
    assert_eq!(p.times(), ["2026-12-29 07:30 EST"]);
    // Rung in Berlin, then 07:30 comes again in New York: it is on that clock too, so it rings.
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({"days": "daily"}));
    p.live(HOUR);
    p.zone = tz("America/New_York");
    p.live(8 * HOUR);
    assert_eq!(p.times(), ["2026-12-28 07:30 CET", "2026-12-28 07:30 EST"]);
    // East past the alarm: it is reported and not dropped, and the next day rings.
    let mut p = Phone::new("America/New_York", "2026-12-27T22:00");
    p.add("07:30", json!({"days": "daily"}));
    p.live(4 * HOUR);
    p.zone = tz(BERLIN); // 08:00
    p.live(DAY);
    assert_eq!((p.times(), p.missed.len()), (vec!["2026-12-29 07:30 CET"], 1));
}

#[test]
fn a_new_zone_just_past_the_alarm_rings_late() {
    let mut p = Phone::new("Europe/London", "2026-12-27T22:35");
    p.add("07:30", json!({}));
    p.live(8 * HOUR);
    p.zone = tz(BERLIN); // 07:35
    p.live(HOUR);
    assert_eq!(p.times(), ["2026-12-28 07:35 CET"]);
}

#[test]
fn clock_set_forward() {
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({"days": "daily"}));
    p.now.wall += 35 * MINUTE; // five minutes past it
    p.live(HOUR);
    assert_eq!(p.times(), ["2026-12-28 07:35 CET"]);

    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({"days": "daily"}));
    p.now.wall += 3 * HOUR;
    p.live(DAY);
    assert_eq!((p.times(), p.missed.len()), (vec!["2026-12-29 07:30 CET"], 1));
    assert_eq!(p.core.missed[0].reason, Reason::TooLate);
}

#[test]
fn clock_set_back() {
    // By a little, after it rang: not again.
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({"days": "daily"}));
    p.live(31 * MINUTE);
    p.now.wall -= 2 * MINUTE;
    p.live(HOUR);
    assert_eq!(p.times(), ["2026-12-28 07:30 CET"]);
    // By an hour: the clock had been wrong, so the real 07:30 is still to come.
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({"days": "daily"}));
    p.live(31 * MINUTE);
    p.now.wall -= HOUR;
    p.live(HOUR);
    assert_eq!(p.times(), ["2026-12-28 07:30 CET", "2026-12-28 07:30 CET"]);
    // A year ahead and back again must not silence it for a year.
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({"days": "daily"}));
    p.now.wall += 365 * DAY;
    p.live(HOUR);
    p.now.wall -= 365 * DAY;
    p.rang.clear();
    p.live(DAY);
    assert_eq!(p.times(), ["2026-12-29 07:30 CET"]);
}

#[test]
fn a_clock_that_starts_in_1970() {
    let mut p = Phone::new(BERLIN, "2026-12-28T22:00");
    p.add("07:30", json!({"days": "daily"}));
    p.add("08:00", json!({}));
    let real = p.now.wall;
    p.reboot(-real); // dead hardware clock
    p.live(MINUTE);
    p.now.wall += real; // the network has the time
    p.live(DAY);
    assert_eq!((p.times(), p.missed.len()), (vec!["2026-12-29 07:30 CET", "2026-12-29 08:00 CET"], 0));
}

#[test]
fn off_for_a_while() {
    for (minutes, rings) in [(1, true), (9, true), (10, true), (11, false), (600, false)] {
        let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
        p.add("07:30", json!({"label": "Gym"}));
        p.reboot((30 + minutes) * MINUTE);
        assert_eq!((p.rang.len(), p.missed.len()), if rings { (1, 0) } else { (0, 1) }, "{minutes} min late");
        assert!(!p.core.alarms[0].enabled);
        p.live(DAY);
        assert_eq!(p.rang.len() + p.missed.len(), 1, "never twice");
    }
    assert_eq!(GRACE, 10 * MINUTE);
}

#[test]
fn off_for_a_week_is_one_note_with_a_count() {
    let mut p = Phone::new(BERLIN, "2026-12-28T12:00");
    p.add("07:30", json!({"days": "daily"}));
    p.reboot(7 * DAY - 4 * HOUR - 25 * MINUTE); // comes back at 07:35
    assert_eq!(p.times(), ["2027-01-04 07:35 CET"]);
    assert_eq!((p.core.missed.len(), p.core.missed[0].times, p.missed.len()), (1, 6, 1));
    p.ask(json!({"op": "clear_missed"}));
    assert!(p.core.missed.is_empty());
}

#[test]
fn a_date_that_passed_long_ago_is_reported() {
    let mut p = Phone::new(BERLIN, "2026-01-01T12:00");
    p.add("07:30", json!({"date": "2026-01-05"}));
    p.reboot(300 * DAY);
    assert_eq!((p.missed.len(), p.rang.len(), p.core.alarms[0].enabled), (1, 0, false));
}

#[test]
fn nobody_answers() {
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({}));
    p.pass(30 * MINUTE);
    assert_eq!(p.core.rings.len(), 1);
    p.pass(10 * MINUTE - SECOND);
    assert_eq!(p.core.rings.len(), 1);
    p.pass(SECOND);
    assert!(p.core.rings.is_empty());
    assert_eq!(p.core.missed[0].reason, Reason::NotAnswered);
    assert_eq!(p.core.missed[0].due, at(BERLIN, "2026-12-28T07:30"));
}

#[test]
fn snooze_and_dismiss() {
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    let id = p.add("07:30", json!({"snooze_minutes": 5}));
    assert_eq!(p.refused(json!({"op": "snooze"})), "not_found");
    assert_eq!(p.refused(json!({"op": "dismiss"})), "not_found");
    p.pass(30 * MINUTE);
    p.ask(json!({"op": "snooze"}));
    assert_eq!(p.refused(json!({"op": "snooze"})), "not_found");
    p.pass(5 * MINUTE);
    p.ask(json!({"op": "snooze", "id": id, "minutes": 20}));
    // The clock is set meanwhile: a snooze is a length of time.
    p.now.wall += 2 * HOUR;
    p.pass(20 * MINUTE);
    assert_eq!(p.times(), ["2026-12-28 07:30 CET", "2026-12-28 07:35 CET", "2026-12-28 09:55 CET"]);
    p.ask(json!({"op": "dismiss"}));
    p.pass(20 * HOUR);
    assert_eq!((p.rang.len(), p.missed.len()), (3, 0));
}

#[test]
fn dismissing_a_snoozed_one() {
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({}));
    p.pass(30 * MINUTE);
    p.ask(json!({"op": "snooze"}));
    assert_eq!(p.ask(json!({"op": "dismiss"}))["dismissed"], json!(["a1"]));
    p.pass(HOUR);
    assert_eq!(p.rang.len(), 1);
}

#[test]
fn two_at_once() {
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({"label": "one"}));
    p.add("07:30", json!({"label": "two", "days": "daily"}));
    p.add("07:32", json!({"label": "three"}));
    p.pass(32 * MINUTE);
    assert_eq!(p.rang.len(), 3);
    assert_eq!(p.ask(json!({"op": "dismiss", "id": "a2"}))["dismissed"], json!(["a2"]));
    p.ask(json!({"op": "snooze", "id": "a1"}));
    // Without an id only what rings goes, the snoozed one stays.
    assert_eq!(p.ask(json!({"op": "dismiss"}))["dismissed"], json!(["a3"]));
    p.pass(9 * MINUTE);
    assert_eq!(p.rang.last().unwrap().0, "a1");
}

#[test]
fn crash_and_restart_while_it_rings() {
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({}));
    p.pass(32 * MINUTE);
    p.reboot(3 * MINUTE);
    assert_eq!((p.core.rings.len(), p.rang.len()), (1, 1), "goes on ringing");
    p.reboot(30 * MINUTE);
    assert_eq!((p.core.rings.len(), p.missed.len()), (0, 1));
    // Snoozed over a restart.
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({}));
    p.pass(30 * MINUTE);
    p.ask(json!({"op": "snooze"}));
    p.reboot(5 * MINUTE);
    p.pass(4 * MINUTE);
    assert_eq!(p.times(), ["2026-12-28 07:30 CET", "2026-12-28 07:39 CET"]);
}

#[test]
fn skip_next() {
    let mut p = Phone::new(BERLIN, "2026-12-28T12:00");
    let id = p.add("07:30", json!({"days": "daily"}));
    let v = p.ask(json!({"op": "skip_next"}));
    assert_eq!(v["alarm"]["next"]["at"], "2026-12-30T07:30:00+01:00");
    assert_eq!(v["alarm"]["skipped"]["at"], "2026-12-29T07:30:00+01:00");
    assert_eq!(p.refused(json!({"op": "skip_next", "id": id})), "invalid");
    p.live(2 * DAY);
    assert_eq!(p.times(), ["2026-12-30 07:30 CET"]);
    assert!(p.core.alarms[0].skip.is_none());
    // Taken back.
    p.ask(json!({"op": "skip_next", "id": id}));
    p.ask(json!({"op": "skip_next", "id": id, "undo": true}));
    p.live(DAY);
    assert_eq!(p.rang.len(), 2);
    // One that rings only once is simply off.
    let once = p.add("08:00", json!({}));
    assert_eq!(p.ask(json!({"op": "skip_next", "id": once}))["alarm"]["enabled"], false);
}

#[test]
fn skipping_while_off_is_not_a_miss() {
    let mut p = Phone::new(BERLIN, "2026-12-28T12:00");
    p.add("07:30", json!({"days": "daily"}));
    p.ask(json!({"op": "skip_next"}));
    p.reboot(DAY);
    assert_eq!((p.rang.len(), p.missed.len()), (0, 0));
    p.live(DAY);
    assert_eq!(p.rang.len(), 1);
}

#[test]
fn timers_count_real_time() {
    let mut p = Phone::new(BERLIN, "2026-12-28T12:00");
    let id = p.ask(json!({"op": "timer", "length": "10m", "label": "Tea"}))["timer"]["id"].as_str().unwrap().to_string();
    p.pass(MINUTE);
    p.now.wall -= 5 * HOUR; // set back, then on
    p.pass(MINUTE);
    p.now.wall += 9 * HOUR;
    p.pass(8 * MINUTE - SECOND);
    assert!(p.rang.is_empty());
    p.pass(SECOND);
    assert_eq!(p.rang.len(), 1);
    assert_eq!(p.core.rings[0].kind, Kind::Timer);
    // A little longer, please.
    p.ask(json!({"op": "extend", "id": id, "length": "1m"}));
    assert!(p.core.rings.is_empty());
    p.pass(MINUTE);
    assert_eq!(p.rang.len(), 2);
}

#[test]
fn timers_pause_extend_and_survive_a_restart() {
    let mut p = Phone::new(BERLIN, "2026-12-28T12:00");
    p.ask(json!({"op": "timer", "length": "10m"}));
    p.pass(4 * MINUTE);
    assert_eq!(p.ask(json!({"op": "pause", "id": "t1"}))["timer"]["remaining_ms"], 6 * MINUTE);
    p.reboot(DAY);
    assert_eq!(p.ask(json!({"op": "extend", "id": "t1", "length": "1m"}))["timer"]["remaining_ms"], 7 * MINUTE);
    p.ask(json!({"op": "resume", "id": "t1"}));
    p.reboot(3 * MINUTE);
    assert_eq!(p.ask(json!({"op": "state"})), json!({}));
    assert_eq!(p.core.deadline(&p.now, &p.zone).unwrap() - p.now.wall, 4 * MINUTE);
    p.reboot(5 * MINUTE);
    assert_eq!(p.rang.len(), 1, "a minute late");
    // One that ended long ago is reported.
    p.ask(json!({"op": "timer", "length": "10m"}));
    p.reboot(HOUR);
    assert_eq!(p.missed, ["t1", "t2"]);
}

#[test]
fn editing() {
    let mut p = Phone::new(BERLIN, "2026-12-28T12:00");
    let id = p.add("07:30", json!({"enabled": false}));
    assert_eq!(p.ask(json!({"op": "edit", "id": id, "label": "Gym"}))["alarm"]["enabled"], false);
    let v = p.ask(json!({"op": "edit", "id": id, "time": "12:30"}));
    assert_eq!(v["alarm"]["next"]["at"], "2026-12-28T12:30:00+01:00");
    // While it rings, a new time ends that.
    p.pass(30 * MINUTE);
    assert_eq!(p.core.rings.len(), 1);
    p.ask(json!({"op": "edit", "id": id, "time": "12:45", "days": "daily"}));
    assert!(p.core.rings.is_empty());
    p.pass(15 * MINUTE);
    assert_eq!(p.core.rings.len(), 1);
    p.ask(json!({"op": "disable", "id": id}));
    assert!(p.core.rings.is_empty());
    p.ask(json!({"op": "enable", "id": id}));
    p.ask(json!({"op": "edit", "id": id, "days": "once"}));
    assert!(p.core.alarms[0].days.once());
}

#[test]
fn nonsense_is_refused_and_changes_nothing() {
    let mut p = Phone::new(BERLIN, "2026-12-28T12:00");
    p.add("07:30", json!({}));
    let before = p.core.clone();
    for (request, code) in [
        (json!([]), "invalid"), (json!({}), "invalid"), (json!({"op": "explode"}), "invalid"), (json!({"op": "add"}), "invalid"),
        (json!({"op": "add", "time": "7"}), "invalid"), (json!({"op": "add", "time": "07:30", "when": "x"}), "invalid"),
        (json!({"op": "add", "time": "07:30", "snooze_minutes": 0}), "invalid"), (json!({"op": "add", "time": "07:30", "label": "a\nb"}), "invalid"),
        (json!({"op": "add", "time": "07:30", "label": "x".repeat(201)}), "invalid"), (json!({"op": "add", "time": "07:30", "sound": "/nowhere.wav"}), "invalid"),
        (json!({"op": "add", "time": "07:30", "sound": "loud"}), "invalid"), (json!({"op": "edit", "id": "a9", "time": "08:00"}), "not_found"),
        (json!({"op": "edit", "id": "a1", "time": "25:00"}), "invalid"), (json!({"op": "remove", "id": "a9"}), "not_found"), (json!({"op": "remove"}), "invalid"),
        (json!({"op": "timer", "length": "10"}), "invalid"), (json!({"op": "timer"}), "invalid"), (json!({"op": "pause", "id": "a1"}), "not_found"),
        (json!({"op": "settings", "volume": 5}), "invalid"), (json!({"op": "skip_next", "undo": true}), "not_found"),
    ] {
        assert_eq!(p.refused(request.clone()), code, "{request}");
        assert_eq!(p.core, before, "{request}");
    }
}

#[test]
fn dismissing_asks_to_go_through_without_saving() {
    let mut p = Phone::new(BERLIN, "2026-12-28T07:00");
    p.add("07:30", json!({}));
    p.pass(30 * MINUTE);
    assert_eq!(handle(&mut p.core, &json!({"op": "dismiss"}), &p.now, &p.zone).unwrap().1, Then::Anyway);
}

/// Months of anything at all: clocks and zones changed at random, restarts, long sleeps. Nothing may
/// spin (see `tick`), ring long before or after its time, or vanish.
#[test]
fn random_months() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut dice = |n: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % n };
    let zones = [BERLIN, "America/New_York", "Australia/Lord_Howe", "Asia/Kathmandu", "Pacific/Apia", "UTC"];
    for _ in 0..150 {
        let mut p = Phone::new(BERLIN, "2026-02-01T12:00");
        for i in 0..4 {
            p.add(&format!("{:02}:{:02}", dice(24), dice(60)), json!({"days": (["daily", "once", "mon-fri", "sun"][i])}));
        }
        for _ in 0..200 {
            let step = dice(9 * HOUR as u64) as i64;
            match dice(12) {
                0 => p.now.wall += dice(3 * HOUR as u64) as i64,
                1 => p.now.wall -= dice(3 * HOUR as u64) as i64,
                2 => p.zone = tz(zones[dice(6) as usize]),
                3 => p.reboot(step),
                4 => { p.sleep(step); p.tick(); }
                _ => p.live(step),
            }
            for r in &p.core.rings {
                assert!((0..=GRACE).contains(&(r.count.start.wall - r.due)) || r.snoozed, "{r:?}");
            }
            for a in p.core.alarms.iter().filter(|a| !a.days.once()) {
                let next = a.next(&p.zone).expect("a repeating alarm always has a next time");
                assert!(next - p.now.wall < 8 * DAY + 3 * HOUR, "{a:?}");
            }
        }
    }
}
