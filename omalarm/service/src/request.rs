// SPDX-License-Identifier: MIT
//! What can be asked of the service, and how it answers: JSON both ways, the same for the command
//! line, the app and the shell. docs/CONTRACT.md lists it.
use crate::model::{Alarm, Core, Kind, Ring, Timer, MOST};
use crate::time::{local_date, resolve, stamp, Countdown, Days, Now, MINUTE, SECOND};
use crate::{parse, tones};
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, PartialEq)]
pub struct Fail {
    pub code: &'static str,
    pub message: String,
}
pub fn fail(code: &'static str, message: impl Into<String>) -> Fail {
    Fail { code, message: message.into() }
}
impl Fail {
    pub fn json(&self) -> Value {
        json!({"error": {"code": self.code, "message": self.message}})
    }
}
fn invalid(message: String) -> Fail {
    fail("invalid", message)
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub id: Option<String>,
    pub time: Option<String>,
    pub days: Option<String>,
    pub date: Option<String>,
    pub label: Option<String>,
    pub sound: Option<String>,
    pub vibrate: Option<bool>,
    pub snooze_minutes: Option<u32>,
    pub enabled: Option<bool>,
    /// For timers and samples.
    pub length: Option<String>,
    pub minutes: Option<u32>,
    pub undo: Option<bool>,
    pub volume: Option<u32>,
    pub ramp_seconds: Option<u32>,
    pub ring_minutes: Option<u32>,
}

/// What the service has to do besides keeping the change.
#[derive(Debug, PartialEq)]
pub enum Then {
    Nothing,
    /// Something was changed that must hold even if it cannot be saved, as a dismissed alarm must.
    Anyway,
    Sample(String),
    StopSample,
}

fn within(what: &str, value: u32, from: u32, to: u32) -> Result<u32, Fail> {
    if (from..=to).contains(&value) { Ok(value) } else { Err(invalid(format!("{what} must be from {from} to {to}."))) }
}
fn label(text: String) -> Result<String, Fail> {
    let text = text.trim();
    if text.chars().count() > 200 || text.chars().any(char::is_control) {
        return Err(invalid("A label is one line of at most 200 characters.".into()));
    }
    Ok(text.into())
}
fn sound(name: String) -> Result<String, Fail> {
    // Making one of our own takes a while, and it cannot fail.
    if !tones::NAMES.iter().any(|(n, _)| *n == name) {
        tones::load(&name).map_err(invalid)?;
    }
    Ok(name)
}
fn alarm_mut<'a>(core: &'a mut Core, id: &str) -> Result<&'a mut Alarm, Fail> {
    core.alarms.iter_mut().find(|a| a.id == id).ok_or_else(|| fail("not_found", format!("There is no alarm {id}.")))
}

/// Puts `when` fields into an alarm. True if any was given.
fn set_when(alarm: &mut Alarm, f: &mut Fields, now: &Now, zone: &TimeZone) -> Result<bool, Fail> {
    if f.time.is_none() && f.days.is_none() && f.date.is_none() {
        return Ok(false);
    }
    if let Some(text) = f.time.take() {
        alarm.time = parse::time(&text).map_err(invalid)?;
    }
    let days = f.days.take().map(|t| parse::days(&t)).transpose().map_err(invalid)?;
    if let Some(days) = days {
        alarm.days = days;
        alarm.date = None;
    }
    if let Some(text) = f.date.take() {
        if days.is_some_and(|d| !d.once()) {
            return Err(invalid("Give either days or a date, not both.".into()));
        }
        alarm.days = Days(0);
        alarm.date = Some(parse::date(&text, local_date(now.wall, zone)).map_err(invalid)?);
    }
    alarm.floor = now.wall;
    alarm.skip = None;
    Ok(true)
}
fn must_ring(alarm: &Alarm, now: &Now, zone: &TimeZone) -> Result<(), Fail> {
    if alarm.after(now.wall, zone).is_some() {
        return Ok(());
    }
    Err(invalid(match alarm.date {
        Some(date) => format!("{date} {:02}:{:02} has passed.", alarm.time.hour(), alarm.time.minute()),
        None => "This would never ring.".into(),
    }))
}

pub fn handle(core: &mut Core, request: &Value, now: &Now, zone: &TimeZone) -> Result<(Value, Then), Fail> {
    let mut fields = request.as_object().cloned().ok_or_else(|| invalid("A request is a JSON object.".into()))?;
    let op = fields.remove("op").and_then(|v| v.as_str().map(String::from)).ok_or_else(|| invalid("A request needs an \"op\".".into()))?;
    let mut f: Fields = serde_json::from_value(Value::Object(fields)).map_err(|e| invalid(format!("{op}: {e}")))?;
    let need = |id: &Option<String>| id.clone().ok_or_else(|| invalid(format!("{op} needs an id.")));
    let done = |v: Value| Ok((v, Then::Nothing));

    match op.as_str() {
        "state" => done(json!({})),
        "sounds" => done(json!({"sounds": tones::NAMES.iter().map(|(name, label)| json!({"name": name, "label": label})).collect::<Vec<_>>()})),

        "add" => {
            if core.alarms.len() >= MOST {
                return Err(invalid(format!("There can be {MOST} alarms at most.")));
            }
            let time = f.time.as_deref().ok_or_else(|| invalid("add needs a time.".into()))?;
            let mut alarm = Alarm {
                id: String::new(), time: parse::time(time).map_err(invalid)?, days: Days(0), date: None,
                label: label(f.label.take().unwrap_or_default())?, sound: sound(f.sound.take().unwrap_or_else(|| core.settings.sound.clone()))?,
                vibrate: f.vibrate.unwrap_or(true), snooze_minutes: within("The snooze time", f.snooze_minutes.unwrap_or(core.settings.snooze_minutes), 1, 60)?,
                enabled: f.enabled.unwrap_or(true), skip: None, floor: now.wall,
            };
            set_when(&mut alarm, &mut f, now, zone)?;
            if alarm.enabled {
                must_ring(&alarm, now, zone)?;
            }
            alarm.id = core.new_id('a');
            core.alarms.push(alarm.clone());
            done(json!({"alarm": alarm_view(core, &alarm, now, zone)}))
        }
        "edit" => {
            let id = need(&f.id)?;
            let mut alarm = alarm_mut(core, &id)?.clone();
            if let Some(text) = f.label.take() { alarm.label = label(text)?; }
            if let Some(name) = f.sound.take() { alarm.sound = sound(name)?; }
            if let Some(on) = f.vibrate { alarm.vibrate = on; }
            if let Some(n) = f.snooze_minutes { alarm.snooze_minutes = within("The snooze time", n, 1, 60)?; }
            if set_when(&mut alarm, &mut f, now, zone)? {
                // Whoever sets a time wants it to ring.
                alarm.enabled = f.enabled.unwrap_or(true);
                if alarm.enabled { must_ring(&alarm, now, zone)?; }
                core.rings.retain(|r| r.id != id);
            } else if let Some(on) = f.enabled {
                switch(&mut alarm, on, now, zone)?;
                if !on { core.rings.retain(|r| r.id != id); }
            }
            *alarm_mut(core, &id)? = alarm.clone();
            done(json!({"alarm": alarm_view(core, &alarm, now, zone)}))
        }
        "enable" | "disable" => {
            let id = need(&f.id)?;
            let on = op == "enable";
            let alarm = alarm_mut(core, &id)?;
            switch(alarm, on, now, zone)?;
            let alarm = alarm.clone();
            if !on { core.rings.retain(|r| r.id != id); }
            Ok((json!({"alarm": alarm_view(core, &alarm, now, zone)}), if on { Then::Nothing } else { Then::Anyway }))
        }
        "remove" => {
            let id = need(&f.id)?;
            let known = core.alarms.iter().any(|a| a.id == id) || core.timers.iter().any(|t| t.id == id) || core.rings.iter().any(|r| r.id == id);
            if !known {
                return Err(fail("not_found", format!("There is no alarm or timer {id}.")));
            }
            core.alarms.retain(|a| a.id != id);
            core.timers.retain(|t| t.id != id);
            core.rings.retain(|r| r.id != id);
            done(json!({"removed": id}))
        }
        "skip_next" => {
            let id = match f.id.take() {
                Some(id) => id,
                None if f.undo == Some(true) => core.alarms.iter().find(|a| a.enabled && a.skip.is_some()).map(|a| a.id.clone())
                    .ok_or_else(|| fail("not_found", "No alarm is being skipped."))?,
                None => core.alarms.iter().filter_map(|a| Some((a.next(zone)?, &a.id))).min().map(|(_, id)| id.clone())
                    .ok_or_else(|| fail("not_found", "No alarm is set."))?,
            };
            let alarm = alarm_mut(core, &id)?;
            if f.undo == Some(true) {
                alarm.skip = None;
            } else if !alarm.enabled {
                return Err(invalid(format!("Alarm {id} is off, so there is nothing to skip.")));
            } else if alarm.skip.is_some() {
                return Err(invalid(format!("Alarm {id} already skips its next time.")));
            } else if alarm.days.once() {
                // Without its only day nothing is left.
                alarm.enabled = false;
            } else {
                alarm.skip = alarm.after(alarm.floor, zone).map(|(date, _)| date);
            }
            let alarm = alarm.clone();
            done(json!({"alarm": alarm_view(core, &alarm, now, zone)}))
        }

        "timer" => {
            if core.timers.len() >= MOST {
                return Err(invalid(format!("There can be {MOST} timers at most.")));
            }
            let ms = parse::length(f.length.as_deref().unwrap_or("")).map_err(invalid)?;
            let timer = Timer {
                id: core.new_id('t'), label: label(f.label.take().unwrap_or_default())?, ms, run: Countdown::new(now, ms), paused: None,
                sound: sound(f.sound.take().unwrap_or_else(|| "marimba".into()))?, vibrate: f.vibrate.unwrap_or(true),
            };
            core.timers.push(timer.clone());
            done(json!({"timer": timer_view(&timer, now, zone)}))
        }
        "pause" | "resume" | "restart" | "extend" => {
            let id = need(&f.id)?;
            let more = if op == "extend" { parse::length(f.length.as_deref().unwrap_or("")).map_err(invalid)? } else { 0 };
            // One that is ringing goes on for a while more.
            if op == "extend" {
                if let Some(at) = core.rings.iter().position(|r| r.id == id && r.kind == Kind::Timer) {
                    let r = core.rings.remove(at);
                    core.timers.push(Timer { id: r.id, label: r.label, ms: more, run: Countdown::new(now, more), paused: None, sound: r.sound, vibrate: r.vibrate });
                    return done(json!({"timer": timer_view(core.timers.last().unwrap(), now, zone)}));
                }
            }
            let timer = core.timers.iter_mut().find(|t| t.id == id).ok_or_else(|| fail("not_found", format!("There is no timer {id}.")))?;
            let left = timer.paused.unwrap_or_else(|| timer.run.remaining(now)).max(0);
            match op.as_str() {
                "pause" => timer.paused = Some(left),
                "resume" => if timer.paused.take().is_some() { timer.run = Countdown::new(now, left) },
                "restart" => { timer.paused = None; timer.run = Countdown::new(now, timer.ms) }
                _ if left + more > 100 * crate::time::HOUR => return Err(invalid("A timer runs for at most 100 hours.".into())),
                _ => {
                    timer.ms = timer.ms.max(left + more);
                    if timer.paused.is_some() { timer.paused = Some(left + more) } else { timer.run = Countdown::new(now, left + more) }
                }
            }
            done(json!({"timer": timer_view(timer, now, zone)}))
        }

        "snooze" => {
            let minutes = f.minutes.map(|m| within("The snooze time", m, 1, 720)).transpose()?;
            let rings: Vec<&mut Ring> = core.rings.iter_mut().filter(|r| !r.snoozed && f.id.as_ref().is_none_or(|id| r.id == *id)).collect();
            if rings.is_empty() {
                return Err(nothing(&f.id));
            }
            let mut out = Vec::new();
            for r in rings {
                r.snoozed = true;
                r.count = Countdown::new(now, i64::from(minutes.unwrap_or(r.snooze_minutes)) * MINUTE);
                out.push(ring_view(r, now, zone));
            }
            Ok((json!({"snoozed": out}), Then::Anyway))
        }
        "dismiss" => {
            let snoozed = f.id.is_some() || core.rings.iter().all(|r| r.snoozed);
            let fits = |r: &Ring| f.id.as_ref().is_none_or(|id| r.id == *id) && (snoozed || !r.snoozed);
            let gone: Vec<String> = core.rings.iter().filter(|r| fits(r)).map(|r| r.id.clone()).collect();
            if gone.is_empty() {
                return Err(nothing(&f.id));
            }
            core.rings.retain(|r| !gone.contains(&r.id));
            Ok((json!({"dismissed": gone}), Then::Anyway))
        }
        "clear_missed" => {
            core.missed.retain(|m| f.id.as_ref().is_some_and(|id| m.id != *id));
            done(json!({}))
        }

        "settings" => {
            let s = &mut core.settings;
            if let Some(v) = f.volume { s.volume = within("volume", v, 10, 100)?; }
            if let Some(v) = f.ramp_seconds { s.ramp_seconds = within("ramp_seconds", v, 0, 300)?; }
            if let Some(v) = f.ring_minutes { s.ring_minutes = within("ring_minutes", v, 1, 60)?; }
            if let Some(v) = f.snooze_minutes { s.snooze_minutes = within("snooze_minutes", v, 1, 60)?; }
            if let Some(v) = f.sound { s.sound = sound(v)?; }
            done(json!({"settings": s}))
        }
        "sample" => match f.sound {
            Some(name) => Ok((json!({}), Then::Sample(sound(name)?))),
            None => Ok((json!({}), Then::StopSample)),
        },
        _ => Err(invalid(format!("There is no \"{op}\"."))),
    }
}

fn nothing(id: &Option<String>) -> Fail {
    fail("not_found", match id {
        Some(id) => format!("{id} is not ringing."),
        None => "Nothing is ringing.".into(),
    })
}

fn switch(alarm: &mut Alarm, on: bool, now: &Now, zone: &TimeZone) -> Result<(), Fail> {
    if on && !alarm.enabled {
        must_ring(alarm, now, zone)?;
        alarm.floor = now.wall;
        alarm.skip = None;
    }
    alarm.enabled = on;
    Ok(())
}

/// A moment, for machines and for people.
pub fn moment(at: i64, now: &Now, zone: &TimeZone) -> Value {
    let local = stamp(at).to_zoned(zone.clone());
    json!({
        "at": local.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        "text": local.strftime("%a %-d %b %Y %H:%M").to_string(),
        "unix_ms": at,
        "in_seconds": (at - now.wall).div_euclid(SECOND),
    })
}

pub fn alarm_view(core: &Core, a: &Alarm, now: &Now, zone: &TimeZone) -> Value {
    let ring = core.rings.iter().find(|r| r.id == a.id);
    let next = a.next(zone);
    let written = format!("{:02}:{:02}", a.time.hour(), a.time.minute());
    let shifted = next.map(|at| zone.to_datetime(stamp(at)).time()).filter(|t| *t != a.time)
        .map(|t| format!("There is no {written} on that day, as the clocks change. It rings at {:02}:{:02}.", t.hour(), t.minute()));
    json!({
        "id": a.id, "time": written, "days": a.days, "date": a.date.map(|d| d.to_string()), "label": a.label, "sound": a.sound,
        "vibrate": a.vibrate, "snooze_minutes": a.snooze_minutes, "enabled": a.enabled,
        "state": ring.map_or("waiting", |r| if r.snoozed { "snoozed" } else { "ringing" }),
        "next": next.map(|at| moment(at, now, zone)),
        "skipped": a.skip.map(|d| moment(resolve(d, a.time, zone), now, zone)),
        "note": shifted,
    })
}
pub fn timer_view(t: &Timer, now: &Now, zone: &TimeZone) -> Value {
    let left = t.paused.unwrap_or_else(|| t.run.remaining(now)).max(0);
    json!({
        "id": t.id, "label": t.label, "length_ms": t.ms, "remaining_ms": left, "sound": t.sound, "vibrate": t.vibrate,
        "state": if t.paused.is_some() { "paused" } else { "running" },
        "next": t.paused.is_none().then(|| moment(now.wall + left, now, zone)),
    })
}
pub fn ring_view(r: &Ring, now: &Now, zone: &TimeZone) -> Value {
    json!({
        "id": r.id, "kind": r.kind, "label": r.label, "due": moment(r.due, now, zone), "snooze_minutes": r.snooze_minutes,
        "state": if r.snoozed { "snoozed" } else { "ringing" },
        "until": moment(now.wall + r.count.remaining(now), now, zone),
    })
}

/// Everything there is to know.
pub fn state_view(core: &Core, now: &Now, zone: &TimeZone, zone_name: &str) -> Value {
    json!({
        "version": crate::VERSION,
        "now": moment(now.wall, now, zone),
        "zone": zone_name,
        "alarms": core.alarms.iter().map(|a| alarm_view(core, a, now, zone)).collect::<Vec<_>>(),
        "timers": core.timers.iter().map(|t| timer_view(t, now, zone)).collect::<Vec<_>>(),
        "ringing": core.rings.iter().map(|r| ring_view(r, now, zone)).collect::<Vec<_>>(),
        "missed": core.missed.iter().map(|m| json!({"id": m.id, "kind": m.kind, "label": m.label, "due": moment(m.due, now, zone), "reason": m.reason, "times": m.times})).collect::<Vec<_>>(),
        "next": core.next(now, zone).map(|(at, kind, id)| {
            let mut v = moment(at, now, zone);
            v["kind"] = json!(kind);
            v["id"] = json!(id);
            v
        }),
        "settings": core.settings,
    })
}
