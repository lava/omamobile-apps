// SPDX-License-Identifier: MIT
//! The command line. It only asks the service and shows the answer. docs/CLI.md.
use clap::{Args, Parser, Subcommand, ValueEnum};
use omalarm::{CARD, PATH, SERVICE, VERSION};
use serde_json::{json, Value};
use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;
use zbus::blocking::{connection, Connection, MessageIterator};

#[derive(Parser)]
#[command(name = "omalarm", version = VERSION, about = "Alarms and timers of this phone", max_term_width = 100, after_help = "\
Every command answers when something will ring next, and takes --json.
Exit codes: 0 done, 1 internal error, 2 wrong usage, 3 the service cannot be reached,
4 no such alarm or nothing is ringing, 5 refused (a value makes no sense), 6 not saved.")]
struct Cli {
    /// Answer in JSON, errors too, on standard output
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Clone, Copy, ValueEnum)]
enum OnOff { On, Off }

#[derive(Args, Default)]
struct Look {
    /// What it is for; shown while it rings
    #[arg(long)]
    label: Option<String>,
    /// A name from `omalarm sounds`, or the absolute path of a WAV file
    #[arg(long)]
    sound: Option<String>,
    #[arg(long, value_name = "on|off")]
    vibrate: Option<OnOff>,
}
#[derive(Args)]
struct When {
    /// mon-fri, or mon,wed,sat, daily, weekdays, weekend, or once
    #[arg(long)]
    days: Option<String>,
    /// Only on this day: 2027-01-31, today or tomorrow
    #[arg(long, conflicts_with = "days")]
    date: Option<String>,
    /// Minutes that a snooze lasts
    #[arg(long, value_name = "MINUTES")]
    snooze: Option<u32>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Set an alarm. Without --days and --date it rings once, the next time it is that late
    Add {
        /// 07:30, or 7:30pm
        time: String,
        #[command(flatten)]
        when: When,
        #[command(flatten)]
        look: Look,
        /// Keep it switched off
        #[arg(long)]
        disabled: bool,
    },
    /// Show alarms and timers
    #[command(visible_alias = "ls")]
    List,
    /// Change an alarm. A new time, days or date also switches it on
    Edit {
        id: String,
        #[arg(long)]
        time: Option<String>,
        #[command(flatten)]
        when: When,
        #[command(flatten)]
        look: Look,
    },
    /// Delete an alarm or timer
    #[command(visible_alias = "rm")]
    Remove { id: String },
    /// Switch an alarm on
    Enable { id: String },
    /// Switch an alarm off, and silence it if it rings
    Disable { id: String },
    /// Leave out the next time of a repeating alarm (without an id: of the alarm that is next)
    SkipNext {
        id: Option<String>,
        /// Ring after all
        #[arg(long)]
        undo: bool,
    },
    /// Silence what rings (or only this) and ring again in a while
    Snooze {
        id: Option<String>,
        #[arg(long)]
        minutes: Option<u32>,
    },
    /// End what rings (or only this). If nothing rings, end what is snoozed
    Dismiss { id: Option<String> },
    /// Start a timer: 10m, 1h30m, 90s
    Timer {
        length: String,
        #[command(flatten)]
        look: Look,
    },
    /// Hold a timer
    Pause { id: String },
    /// Go on with a held timer
    Resume { id: String },
    /// Start a timer again from its full length
    Restart { id: String },
    /// Give a timer more time
    Extend { id: String, length: String },
    /// What rings next, and when
    Next,
    /// Everything about the service, and what is wrong
    Status,
    /// Alarms that nobody heard
    Missed {
        /// Forget them
        #[arg(long)]
        clear: bool,
    },
    /// Show the settings, or change one: volume, ramp_seconds, ring_minutes, snooze_minutes, sound
    Settings {
        #[arg(requires = "value")]
        name: Option<String>,
        value: Option<String>,
    },
    /// The sounds there are
    Sounds,
    /// Print the state as one line of JSON now and after every change, until stopped
    Watch {
        /// Say that whoever reads this shows ringing alarms, so that the app is not opened
        #[arg(long)]
        card: bool,
    },
}

type Failure = (u8, &'static str, String);

/// println! would panic when the reader has gone, as with `| head -1`.
fn say(line: impl std::fmt::Display) {
    let _ = writeln!(std::io::stdout(), "{line}");
}

fn bus() -> Result<Connection, Failure> {
    connection::Builder::session().and_then(|b| b.method_timeout(Duration::from_secs(15)).build())
        .map_err(|e| (3, "unreachable", format!("There is no session bus: {e}")))
}

fn ask(bus: &Connection, request: &Value) -> Result<Value, Failure> {
    let down = |e: String| (3, "unreachable", format!("The alarm service does not answer: {e}\nIs it running? systemctl --user status omalarmd"));
    let reply = bus.call_method(Some(SERVICE), PATH, Some(SERVICE), "Request", &(request.to_string(),)).map_err(|e| down(e.to_string()))?;
    let text: String = reply.body().deserialize().map_err(|e| down(e.to_string()))?;
    let value: Value = serde_json::from_str(&text).map_err(|e| down(e.to_string()))?;
    let Some(error) = value.get("error") else { return Ok(value) };
    let message = error["message"].as_str().unwrap_or("unknown").to_string();
    Err(match error["code"].as_str() {
        Some("not_found") => (4, "not_found", message),
        Some("invalid") => (5, "invalid", message),
        Some("not_saved") => (6, "not_saved", message),
        _ => (1, "internal", message),
    })
}

fn put(request: &mut Value, name: &str, value: impl serde::Serialize) {
    let value = json!(value);
    if !value.is_null() {
        request[name] = value;
    }
}
fn put_look(r: &mut Value, look: &Look) {
    put(r, "label", &look.label);
    put(r, "sound", &look.sound);
    put(r, "vibrate", look.vibrate.map(|v| matches!(v, OnOff::On)));
}
fn put_when(r: &mut Value, when: &When) {
    put(r, "days", &when.days);
    put(r, "date", &when.date);
    put(r, "snooze_minutes", when.snooze);
}

fn request(command: &Cmd) -> Result<Value, Failure> {
    let with = |op: &str, id: Option<&String>| { let mut r = json!({"op": op}); put(&mut r, "id", id); r };
    Ok(match command {
        Cmd::Add { time, when, look, disabled } => {
            let mut r = json!({"op": "add", "time": time, "enabled": !disabled});
            put_when(&mut r, when);
            put_look(&mut r, look);
            r
        }
        Cmd::Edit { id, time, when, look } => {
            let mut r = with("edit", Some(id));
            put(&mut r, "time", time);
            put_when(&mut r, when);
            put_look(&mut r, look);
            if r.as_object().unwrap().len() == 2 {
                return Err((2, "usage", "Say what to change: --time, --days, --date, --label, --sound, --vibrate or --snooze.".into()));
            }
            r
        }
        Cmd::Remove { id } => with("remove", Some(id)),
        Cmd::Enable { id } => with("enable", Some(id)),
        Cmd::Disable { id } => with("disable", Some(id)),
        Cmd::SkipNext { id, undo } => { let mut r = with("skip_next", id.as_ref()); r["undo"] = json!(undo); r }
        Cmd::Snooze { id, minutes } => { let mut r = with("snooze", id.as_ref()); put(&mut r, "minutes", minutes); r }
        Cmd::Dismiss { id } => with("dismiss", id.as_ref()),
        Cmd::Timer { length, look } => { let mut r = json!({"op": "timer", "length": length}); put_look(&mut r, look); r }
        Cmd::Pause { id } => with("pause", Some(id)),
        Cmd::Resume { id } => with("resume", Some(id)),
        Cmd::Restart { id } => with("restart", Some(id)),
        Cmd::Extend { id, length } => { let mut r = with("extend", Some(id)); r["length"] = json!(length); r }
        Cmd::Missed { clear: true } => json!({"op": "clear_missed"}),
        Cmd::Settings { name, value } => {
            let mut r = json!({"op": "settings"});
            if let (Some(name), Some(value)) = (name, value) {
                let number = || value.parse::<u32>().map_err(|_| (5, "invalid", format!("{name} is a number, not \"{value}\".")));
                r[name] = match name.as_str() {
                    "sound" => json!(value),
                    "volume" | "ramp_seconds" | "ring_minutes" | "snooze_minutes" => json!(number()?),
                    _ => return Err((2, "usage", format!("There is no setting {name}. There are volume, ramp_seconds, ring_minutes, snooze_minutes and sound."))),
                };
            }
            r
        }
        Cmd::Sounds => json!({"op": "sounds"}),
        Cmd::List | Cmd::Next | Cmd::Status | Cmd::Missed { .. } | Cmd::Watch { .. } => json!({"op": "state"}),
    })
}

// --- For people

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |a| a)
}
fn duration(seconds: i64) -> String {
    if seconds < 60 {
        return format!("{} s", seconds.max(0));
    }
    let minutes = (seconds + 59) / 60;
    let (d, h, m) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    [(d, "d"), (h, "h"), (m, "min")].iter().filter(|(n, _)| *n > 0).map(|(n, u)| format!("{n} {u}")).collect::<Vec<_>>().join(" ")
}
fn moment(v: &Value) -> String {
    format!("{} (in {})", text(&v["text"]), duration(v["in_seconds"].as_i64().unwrap_or(0)))
}
fn labelled(v: &Value) -> String {
    if text(&v["label"]).is_empty() { String::new() } else { format!("  {}", text(&v["label"])) }
}
fn days(a: &Value) -> String {
    if let Some(date) = a["date"].as_str() {
        return format!("on {date}");
    }
    let names: Vec<&str> = list(&a["days"]).iter().map(text).collect();
    match names.join(",").as_str() {
        "" => "once".into(),
        "mon,tue,wed,thu,fri" => "mon-fri".into(),
        "sat,sun" => "weekend".into(),
        "mon,tue,wed,thu,fri,sat,sun" => "daily".into(),
        other => other.into(),
    }
}
fn alarm(a: &Value) -> String {
    let mut out = format!("{:<5} {}  {}{}\n      ", text(&a["id"]), text(&a["time"]), days(a), labelled(a));
    out += &match (text(&a["state"]), &a["next"]) {
        ("ringing", _) => "is ringing now".to_string(),
        ("snoozed", _) => "is snoozed".to_string(),
        (_, Value::Null) => "off, will not ring".to_string(),
        (_, next) => format!("rings {}", moment(next)),
    };
    if !a["skipped"].is_null() {
        out += &format!("\n      skips {}", text(&a["skipped"]["text"]));
    }
    if let Some(note) = a["note"].as_str() {
        out += &format!("\n      {note}");
    }
    out
}
fn timer(t: &Value) -> String {
    let left = duration(t["remaining_ms"].as_i64().unwrap_or(0) / 1000);
    format!("{:<5} timer of {}{}\n      {}", text(&t["id"]), duration(t["length_ms"].as_i64().unwrap_or(0) / 1000), labelled(t),
        if t["state"] == "paused" { format!("held, {left} left") } else { format!("rings in {left}, at {}", text(&t["next"]["text"])) })
}
fn ringing(r: &Value) -> String {
    let what = if r["kind"] == "timer" { "timer".to_string() } else { format!("alarm of {}", text(&r["due"]["text"])) };
    let state = if r["state"] == "snoozed" { format!("snoozed until {}", moment(&r["until"])) } else { "RINGING".into() };
    format!("{:<5} {what}{}\n      {state}", text(&r["id"]), labelled(r))
}
fn missed(m: &Value) -> String {
    let why = if m["reason"] == "not_answered" { "it rang and nobody answered" } else { "the phone was off or asleep, or its clock was changed" };
    let times = m["times"].as_i64().filter(|n| *n > 1).map_or(String::new(), |n| format!(", {n} times"));
    format!("{:<5} missed {}{}\n      {why}{times}", text(&m["id"]), text(&m["due"]["text"]), labelled(m))
}
fn next(v: &Value) -> String {
    let next = &v["next"];
    if next.is_null() { "Nothing is set to ring.".into() } else { format!("Next: {} {} rings {}", text(&next["kind"]), text(&next["id"]), moment(next)) }
}

fn show(command: &Cmd, v: &Value) -> String {
    let mut out: Vec<String> = Vec::new();
    match command {
        Cmd::List => {
            out.extend(list(&v["ringing"]).iter().map(ringing));
            out.extend(list(&v["alarms"]).iter().map(alarm));
            out.extend(list(&v["timers"]).iter().map(timer));
            out.push(next(v));
        }
        Cmd::Next => out.push(next(v)),
        Cmd::Status => {
            let on = list(&v["alarms"]).iter().filter(|a| a["enabled"] == true).count();
            out.push(format!("omalarmd {}, {} ({})", text(&v["version"]), text(&v["now"]["text"]), text(&v["zone"])));
            out.push(format!("{} alarms, {on} of them on; {} timers", list(&v["alarms"]).len(), list(&v["timers"]).len()));
            out.extend(list(&v["ringing"]).iter().map(ringing));
            out.extend(list(&v["missed"]).iter().map(missed));
            out.push(next(v));
            out.push(match v["wakes_phone"]["why_not"].as_str() {
                None => "Wakes the phone from sleep: allowed".into(),
                Some(why) => format!("Wakes the phone from sleep: NO. {why}"),
            });
            out.extend(list(&v["problems"]).iter().map(|p| format!("PROBLEM: {}", text(p))));
        }
        Cmd::Missed { clear: false } => {
            out.extend(list(&v["missed"]).iter().map(missed));
            if out.is_empty() { out.push("No alarm was missed.".into()); }
        }
        Cmd::Settings { .. } => out.extend(v["settings"].as_object().into_iter().flatten().map(|(k, v)| format!("{k:<15} {}", v.as_str().map_or(v.to_string(), String::from)))),
        Cmd::Sounds => out.extend(list(&v["sounds"]).iter().map(|s| text(&s["name"]).into())),
        _ => {
            if v["alarm"].is_object() { out.push(alarm(&v["alarm"])); }
            if v["timer"].is_object() { out.push(timer(&v["timer"])); }
            out.extend(list(&v["snoozed"]).iter().map(ringing));
            if let Some(ids) = v["dismissed"].as_array() { out.push(format!("Dismissed {}", ids.iter().map(text).collect::<Vec<_>>().join(", "))); }
            if let Some(id) = v["removed"].as_str() { out.push(format!("Removed {id}")); }
            if let Some(why) = v["warning"].as_str() { out.push(format!("WARNING: {why}")); }
            out.push(next(v));
        }
    }
    out.join("\n")
}

/// Only what the command was about.
fn cut(command: &Cmd, v: Value) -> Value {
    let only = |names: &[&str]| names.iter().map(|n| (n.to_string(), v[*n].clone())).collect::<serde_json::Map<_, _>>().into();
    match command {
        Cmd::List => only(&["alarms", "timers", "ringing", "next"]),
        Cmd::Next => only(&["next"]),
        Cmd::Missed { clear: false } => only(&["missed"]),
        Cmd::Settings { .. } => only(&["settings"]),
        Cmd::Sounds => only(&["sounds"]),
        _ => v,
    }
}

fn watch(card: bool) -> Result<(), Failure> {
    let down = |e: zbus::Error| (3, "unreachable", e.to_string());
    let mut last = String::new();
    loop {
        let bus = bus()?;
        let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).path(PATH).map_err(down)?.interface(SERVICE).map_err(down)?.build();
        let news = MessageIterator::for_match_rule(rule, &bus, Some(64)).map_err(down)?;
        if card && bus.request_name_with_flags(CARD, zbus::fdo::RequestNameFlags::DoNotQueue.into()).is_err() {
            eprintln!("omalarm: another card is shown already");
        }
        let first = ask(&bus, &json!({"op": "state"}))?.to_string();
        for line in std::iter::once(first).chain(news.filter_map(|m| m.ok()?.body().deserialize::<String>().ok())) {
            if line != last && writeln!(std::io::stdout(), "{line}").and_then(|()| std::io::stdout().flush()).is_err() {
                return Ok(());
            }
            last = line;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn main() -> ExitCode {
    let as_json = std::env::args().any(|a| a == "--json");
    let fail = |(code, name, message): Failure| {
        if as_json { say(json!({"error": {"code": name, "message": message}})) } else { eprintln!("omalarm: {message}") }
        ExitCode::from(code)
    };
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) if e.use_stderr() && as_json => return fail((2, "usage", e.render().to_string().trim().to_string())),
        Err(e) => e.exit(),
    };
    if let Cmd::Watch { card } = cli.command {
        return watch(card).map_or_else(fail, |()| ExitCode::SUCCESS);
    }
    let answer = request(&cli.command).and_then(|r| ask(&bus()?, &r));
    match answer {
        Ok(v) if as_json => say(cut(&cli.command, v)),
        Ok(v) => say(show(&cli.command, &v)),
        Err(e) => return fail(e),
    }
    ExitCode::SUCCESS
}
