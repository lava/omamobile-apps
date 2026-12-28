// SPDX-License-Identifier: MIT
//! Which output an alarm uses and how loud it is, through `pactl`.
//!
//! An alarm plays on the phone's own speaker, also while a headset is connected: one that lies in a
//! drawer must not swallow it, and one that is worn must not get an alarm at full volume. If the
//! speaker is muted or low it is raised to the alarm volume, and put back afterwards unless
//! somebody has changed it in the meantime.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub sink: String,
    pub percent: u32,
    pub muted: bool,
    /// What it was raised to.
    pub raised: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sink {
    pub name: String,
    pub percent: u32,
    pub muted: bool,
}

/// Runs a small command and gives up on it after a while: a hung sound server must not hang an alarm.
pub fn ask(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        pipe.read_to_string(&mut text).map(|_| text)
    });
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return reader.join().ok()?.ok().filter(|_| status.success()),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// The phone's speaker in what `pactl -f json list sinks` says.
pub fn find(json: &str) -> Option<Sink> {
    let list: Value = serde_json::from_str(json).ok()?;
    let score = |s: &Value| {
        let text = |v: &Value| v.as_str().unwrap_or("").to_lowercase();
        let props = &s["properties"];
        if text(&props["device.api"]).contains("bluez") || text(&props["device.bus"]) == "bluetooth" || text(&s["name"]).starts_with("bluez") {
            return 0;
        }
        let port = text(&s["active_port"]).contains("speaker");
        let words = text(&s["description"]).contains("speaker") || text(&s["name"]).contains("speaker");
        let built_in = matches!(text(&props["device.form_factor"]).as_str(), "internal" | "speaker" | "handset");
        // Usb and other cards with a "speaker" port count only if there is nothing better.
        i32::from(port || words) * 2 + i32::from(built_in)
    };
    let best = list.as_array()?.iter().filter(|s| score(s) >= 2).max_by_key(|s| score(s))?;
    let percent = best["volume"].as_object()?.values()
        .filter_map(|v| v["value_percent"].as_str()?.trim().trim_end_matches('%').parse::<u32>().ok()).max()?;
    Some(Sink { name: best["name"].as_str()?.into(), percent, muted: best["mute"].as_bool().unwrap_or(false) })
}

pub fn speaker() -> Option<Sink> {
    find(&ask("pactl", &["-f", "json", "list", "sinks"])?)
}

/// What to remember before raising this speaker to `level`, if that is needed.
pub fn plan(sink: &Sink, level: u32) -> Option<Kept> {
    (sink.muted || sink.percent < level)
        .then(|| Kept { sink: sink.name.clone(), percent: sink.percent, muted: sink.muted, raised: sink.percent.max(level) })
}

pub fn raise(kept: &Kept) -> bool {
    // Volume first: unmuting must not let anything out at a level nobody chose.
    let volume = ask("pactl", &["set-sink-volume", &kept.sink, &format!("{}%", kept.raised)]).is_some();
    ask("pactl", &["set-sink-mute", &kept.sink, "0"]).is_some() && volume
}

/// False if it has to be tried again later. A speaker that somebody has set since is left alone.
pub fn put_back(kept: &Kept) -> bool {
    let Some(list) = ask("pactl", &["-f", "json", "list", "sinks"]) else { return false };
    let Some(now) = find(&list).filter(|s| s.name == kept.sink) else { return true };
    if now.muted || now.percent.abs_diff(kept.raised) > 1 {
        return true;
    }
    if kept.muted && ask("pactl", &["set-sink-mute", &kept.sink, "1"]).is_none() {
        return false;
    }
    ask("pactl", &["set-sink-volume", &kept.sink, &format!("{}%", kept.percent)]).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sink(name: &str, text: &str, port: &str, api: &str, form: &str, percent: u32, mute: bool) -> Value {
        serde_json::json!({"name": name, "description": text, "active_port": port, "mute": mute,
            "volume": {"front-left": {"value_percent": format!("{percent}%")}, "front-right": {"value_percent": "10%"}},
            "properties": {"device.api": api, "device.form_factor": form}})
    }
    #[test]
    fn finds_the_built_in_speaker() {
        let speaker = sink("alsa_output.platform-aoc.HiFi__Speaker__sink", "Built-in Audio Speaker", "[Out] Speaker", "alsa", "internal", 35, true);
        let headset = sink("bluez_output.AA", "Loud Speaker", "headset-output", "bluez5", "headset", 90, false);
        let usb = sink("alsa_output.usb", "USB Speaker", "analog-output-speaker", "alsa", "", 90, false);
        let hdmi = sink("alsa_output.hdmi", "HDMI", "hdmi-output-0", "alsa", "internal", 90, false);
        let found = find(&Value::from(vec![headset.clone(), usb, hdmi.clone(), speaker]).to_string()).unwrap();
        assert_eq!((found.name.as_str(), found.percent, found.muted), ("alsa_output.platform-aoc.HiFi__Speaker__sink", 35, true));
        assert_eq!(find(&Value::from(vec![headset, hdmi]).to_string()), None);
        assert_eq!(find("[]"), None);
        assert_eq!(find("nonsense"), None);
    }
    #[test]
    fn only_ever_raises() {
        let at = |percent, muted| Sink { name: "s".into(), percent, muted };
        assert_eq!(plan(&at(90, false), 80), None);
        assert_eq!(plan(&at(90, true), 80).unwrap().raised, 90);
        assert_eq!(plan(&at(0, false), 80).unwrap().raised, 80);
    }
}
