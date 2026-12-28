// SPDX-License-Identifier: MIT
//! The real programs, omalarmd and omalarm, end to end (see rig).
mod rig;
use rig::Rig;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MINUTE: i64 = 60;

fn loudest(sound: &[i16]) -> i32 {
    sound.iter().map(|v| i32::from(*v).abs()).max().unwrap_or(0)
}

#[test]
fn the_command_line() {
    let rig = Rig::new();
    let (code, text) = rig.cli(&["add", "07:30", "--label", "Gym", "--days", "mon-fri"]);
    assert_eq!(code, 0);
    assert!(text.contains("a1") && text.contains("rings Mon 28 Dec 2026 07:30 (in 30 min)"), "{text}");
    let v = rig.json(&["add", "6:15pm", "--date", "2027-01-31", "--sound", "bells", "--vibrate", "off", "--snooze", "5"]);
    let a = &v["alarm"];
    assert_eq!((&a["id"], &a["time"], &a["date"], &a["vibrate"], &a["snooze_minutes"]), (&json!("a2"), &json!("18:15"), &json!("2027-01-31"), &json!(false), &json!(5)));
    assert_eq!(a["next"]["at"], "2027-01-31T18:15:00+01:00");
    assert_eq!(v["next"]["id"], "a1", "every answer says what is next overall");

    let list = rig.json(&["list"]);
    assert_eq!(list["alarms"].as_array().unwrap().len(), 2);
    assert_eq!(list["alarms"][0]["days"], json!(["mon", "tue", "wed", "thu", "fri"]));
    assert_eq!(rig.json(&["next"])["next"]["unix_ms"], 1_798_439_400_000i64);
    assert_eq!(rig.json(&["next"])["next"]["in_seconds"], 1800);

    assert_eq!(rig.json(&["skip-next"])["alarm"]["next"]["at"], "2026-12-29T07:30:00+01:00");
    assert!(rig.cli(&["list"]).1.contains("skips Mon 28 Dec 2026 07:30"));
    assert_eq!(rig.json(&["skip-next", "--undo"])["alarm"]["skipped"], Value::Null);
    assert_eq!(rig.json(&["edit", "a1", "--time", "08:00", "--label", "Swim"])["alarm"]["label"], "Swim");
    assert_eq!(rig.json(&["disable", "a1"])["alarm"]["next"], Value::Null);
    assert_eq!(rig.json(&["next"])["next"]["id"], "a2");
    assert_eq!(rig.json(&["enable", "a1"])["alarm"]["enabled"], true);
    assert_eq!(rig.json(&["remove", "a2"])["removed"], "a2");
    // An id is never used twice.
    assert_eq!(rig.json(&["add", "09:00"])["alarm"]["id"], "a3");

    let t = rig.json(&["timer", "1h30m", "--label", "Bread"]);
    assert_eq!((&t["timer"]["id"], &t["timer"]["remaining_ms"], &t["next"]["kind"]), (&json!("t4"), &json!(5_400_000), &json!("alarm")));
    assert_eq!(rig.json(&["pause", "t4"])["timer"]["state"], "paused");
    assert_eq!(rig.json(&["extend", "t4", "10m"])["timer"]["remaining_ms"], 6_000_000);
    assert_eq!(rig.json(&["resume", "t4"])["timer"]["state"], "running");
    assert_eq!(rig.json(&["restart", "t4"])["timer"]["state"], "running");
    assert_eq!(rig.json(&["settings", "volume", "60"])["settings"]["volume"], 60);
    assert_eq!(rig.json(&["sounds"])["sounds"][0]["name"], "dawn");
    assert_eq!(rig.json(&["missed"])["missed"], json!([]));
    let status = rig.json(&["status"]);
    assert_eq!((&status["zone"], &status["problems"], &status["wakes_phone"]["permitted"]), (&json!("Europe/Berlin"), &json!([]), &json!(false)));
    for command in ["list", "next", "status", "missed", "settings", "sounds"] {
        assert_eq!(rig.cli(&[command]).0, 0);
    }
}

#[test]
fn exit_codes() {
    let mut rig = Rig::new();
    for (args, code, name) in [
        (&["list"][..], 0, ""), (&["frobnicate"], 2, "usage"), (&["add"], 2, "usage"), (&["edit", "a1"], 2, "usage"), (&["settings", "volume"], 2, "usage"),
        (&["add", "07:30", "--days", "mon", "--date", "today"], 2, "usage"), (&["settings", "colour", "3"], 2, "usage"),
        (&["remove", "a9"], 4, "not_found"), (&["dismiss"], 4, "not_found"), (&["snooze", "a1"], 4, "not_found"), (&["skip-next"], 4, "not_found"),
        (&["add", "25:00"], 5, "invalid"), (&["timer", "10"], 5, "invalid"), (&["add", "07:30", "--days", "someday"], 5, "invalid"), (&["settings", "volume", "x"], 5, "invalid"),
    ] {
        assert_eq!(rig.cli(args).0, code, "{args:?}");
        let (json_code, text) = rig.cli(&[args, &["--json"]].concat());
        assert_eq!(json_code, code);
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|_| panic!("{args:?}: {text}"));
        assert_eq!(v["error"]["code"].as_str().unwrap_or(""), name, "{args:?}");
    }
    rig.kill();
    let (code, text) = rig.cli(&["next", "--json"]);
    assert_eq!(code, 3);
    assert!(text.contains("unreachable"));
}

#[test]
fn it_rings_and_stops() {
    let mut rig = Rig::new();
    rig.cli(&["settings", "ramp_seconds", "2"]);
    rig.cli(&["add", "07:30", "--label", "Gym <b>&"]);
    rig.clock(30 * MINUTE);
    rig.wait_for("inhibit sleep block");
    rig.wait_for("notify 1 Clock u2 [Alarm] [07:30 Gym &lt;b&gt;&amp;] default,Open,snooze,Snooze,dismiss,Dismiss");
    rig.wait_for("feedback org.omamobile.Clock alarm-clock-elapsed \"quiet\" true");
    rig.wait_for("open ringing");
    assert!(rig.read("home/shell.log").contains("lock wake"));
    // The muted speaker was raised, not the headset, and volume came before unmuting.
    rig.until("the volume", || rig.read("home/pactl.log") == "set-sink-volume aoc 80%\nset-sink-mute aoc 0\n");
    rig.until("three seconds of sound", || rig.heard().len() > 3 * 48_000);
    let sound = rig.heard();
    let (soft, loud) = (loudest(&sound[..24_000]), loudest(&sound[120_000..]));
    assert!(soft > 50 && soft < loud / 8, "from soft ({soft}) to loud ({loud})");
    rig.until("the player's name", || rig.json(&["status"])["playing_with"].as_str().is_some_and(|p| p.ends_with("player")));
    assert_eq!(rig.json(&["list"])["ringing"][0]["state"], "ringing");

    let begin = Instant::now();
    assert_eq!(rig.json(&["dismiss"])["dismissed"], json!(["a1"]));
    rig.wait_for("released");
    rig.wait_for("still 7");
    rig.wait_for("close 1");
    rig.until("the old volume", || rig.volume() == ("15".into(), "1".into()));
    assert!(begin.elapsed() < Duration::from_secs(3));
    let heard = rig.heard().len();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.heard().len(), heard, "silence");
    assert_eq!(rig.logged("Missed"), 0);
}

#[test]
fn a_volume_changed_by_hand_is_left_alone() {
    let mut rig = Rig::new();
    rig.cli(&["add", "07:30"]);
    rig.clock(30 * MINUTE);
    rig.until("the volume", || rig.volume() == ("80".into(), "0".into()));
    rig.speaker(40, false);
    rig.cli(&["dismiss"]);
    rig.wait_for("released");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.volume(), ("40".into(), "0".into()));
}

#[test]
fn buttons_of_the_notification() {
    let mut rig = Rig::new();
    rig.cli(&["add", "07:30"]);
    rig.clock(30 * MINUTE);
    rig.wait_for("notify 1 Clock");
    let press = |id: u32, action: &str| {
        let bus = rig.fakes.as_ref().unwrap();
        bus.emit_signal(None::<&str>, "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "ActionInvoked", &(id, action)).unwrap();
    };
    press(99, "dismiss"); // somebody else's
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.json(&["list"])["ringing"][0]["state"], "ringing");
    rig.until("the snooze", || {
        press(1, "snooze");
        rig.json(&["list"])["ringing"][0]["state"] == "snoozed"
    });
    assert_eq!(rig.json(&["next"])["next"]["at"], "2026-12-28T07:39:00+01:00");
    rig.clock(9 * MINUTE);
    rig.wait_for("notify 2 Clock");
    let press = |id: u32, action: &str| {
        let bus = rig.fakes.as_ref().unwrap();
        bus.emit_signal(None::<&str>, "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "ActionInvoked", &(id, action)).unwrap();
    };
    rig.until("the end", || {
        press(2, "dismiss");
        rig.json(&["list"])["ringing"] == json!([])
    });
}

#[test]
fn players_that_fail() {
    let mut rig = Rig::empty();
    let bin = rig.dir.join("bin").to_string_lossy().into_owned();
    rig.script("ends", "exit 1");
    rig.script("stuck", "exec /bin/sleep 1000");
    for (k, v) in &mut rig.env {
        if k == "OMALARM_PLAYER" {
            *v = format!("{bin}/missing:{bin}/ends:{bin}/stuck:{bin}/player");
        }
    }
    rig.start_bus();
    rig.start();
    rig.cli(&["add", "07:30"]);
    rig.clock(30 * MINUTE);
    rig.until("the last player", || rig.json(&["status"])["playing_with"].as_str().is_some_and(|p| p.ends_with("/player")));
    assert_eq!(rig.json(&["status"])["problems"], json!([]));
}

#[test]
fn no_player_at_all() {
    let mut rig = Rig::empty();
    fs::remove_file(rig.dir.join("bin/player")).unwrap();
    fs::remove_file(rig.dir.join("bin/pactl")).unwrap();
    rig.start_bus();
    rig.start();
    // Not even vibration was wanted, but something has to happen.
    rig.cli(&["add", "07:30", "--vibrate", "off"]);
    rig.clock(30 * MINUTE);
    rig.wait_for("alarm-clock-elapsed \"full\"");
    rig.wait_for("The sound cannot be played.");
    assert!(rig.json(&["status"])["problems"][0].as_str().unwrap().contains("cannot be played"));
    // It is tried again, and plays once it can.
    rig.script("player", "exec /bin/cat > \"$HOME/heard.raw\"");
    rig.until("sound after all", || !rig.heard().is_empty());
    rig.until("no problem", || rig.json(&["status"])["problems"] == json!([]));
}

#[test]
fn a_sound_file_that_disappears() {
    let mut rig = Rig::new();
    let file = rig.dir.join("mine.wav");
    fs::write(&file, omalarm::tones::to_wav(&omalarm::tones::render("beacon").unwrap())).unwrap();
    let path = file.to_str().unwrap();
    assert_eq!(rig.cli(&["add", "07:30", "--sound", path]).0, 0);
    assert_eq!(rig.cli(&["add", "07:30", "--sound", "/etc/passwd"]).0, 5);
    fs::remove_file(&file).unwrap();
    assert!(rig.cli(&["status"]).1.contains("PROBLEM: The sound of alarm a1 is gone"));
    rig.clock(30 * MINUTE);
    rig.until("sound", || rig.heard().len() > 48_000);
}

#[test]
fn killed_while_ringing() {
    let mut rig = Rig::new();
    rig.cli(&["add", "07:30"]);
    rig.clock(30 * MINUTE);
    rig.wait_for("open ringing");
    rig.until("the volume", || rig.volume().0 == "80");
    rig.kill(); // SIGKILL
    fs::remove_file(rig.dir.join("home/heard.raw")).ok();
    rig.start();
    assert_eq!(rig.json(&["list"])["ringing"][0]["id"], "a1");
    rig.until("sound again", || rig.heard().len() > 24_000);
    // The same notification, not a second one.
    rig.until("the notification", || rig.logged("notify 1 Clock") == 2);
    rig.cli(&["dismiss"]);
    rig.until("the volume from before it all", || rig.volume() == ("15".into(), "1".into()));
}

#[test]
fn killed_and_overslept() {
    let mut rig = Rig::new();
    rig.cli(&["add", "07:30", "--label", "Train"]);
    rig.kill();
    rig.clock(3 * 60 * MINUTE);
    rig.start();
    rig.wait_for("[Missed alarm] [Train, Mon 28 Dec, 07:30. The phone was off or asleep, or its clock was changed.]");
    assert!(rig.heard().is_empty());
    let (_, text) = rig.cli(&["missed"]);
    assert!(text.contains("missed Mon 28 Dec 2026 07:30  Train"), "{text}");
    rig.cli(&["missed", "--clear"]);
    assert_eq!(rig.json(&["missed"])["missed"], json!([]));
}

#[test]
fn nobody_comes() {
    let mut rig = Rig::new();
    rig.cli(&["add", "07:30"]);
    rig.clock(30 * MINUTE);
    rig.wait_for("notify 1 Clock");
    rig.clock(10 * MINUTE);
    rig.wait_for("[Missed alarm] [Alarm, Mon 28 Dec, 07:30. It rang, and nobody answered.]");
    rig.wait_for("released");
    assert_eq!(rig.json(&["missed"])["missed"][0]["reason"], "not_answered");
}

#[test]
fn another_time_zone() {
    let rig = Rig::new();
    rig.cli(&["add", "07:30", "--days", "daily"]);
    rig.zone("America/New_York");
    // Noticed without anybody asking for something first.
    std::thread::sleep(Duration::from_millis(300));
    let status = rig.json(&["status"]);
    assert_eq!((&status["zone"], &status["next"]["at"]), (&json!("America/New_York"), &json!("2026-12-28T07:30:00-05:00")));
}

#[test]
fn without_a_bus() {
    let mut rig = Rig::new();
    rig.cli(&["add", "07:30"]);
    rig.kill();
    // Again, with nothing there but the clock and a player.
    let mut alone = Rig::empty();
    fs::create_dir_all(alone.dir.join("state/omalarm")).unwrap();
    fs::copy(rig.dir.join("state/omalarm/alarms.jsonl"), alone.dir.join("state/omalarm/alarms.jsonl")).unwrap();
    alone.start();
    std::thread::sleep(Duration::from_millis(200));
    alone.clock(30 * MINUTE);
    alone.until("sound without a bus", || alone.heard().len() > 24_000);
    // The bus comes later, and the rest with it.
    alone.start_bus();
    alone.until("the service", || alone.cli(&["dismiss"]).0 == 0);
}

#[test]
fn a_shell_that_shows_alarms_itself() {
    let mut rig = Rig::new();
    let mut watch = rig.command(env!("CARGO_BIN_EXE_omalarm")).args(["watch", "--card"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut lines = BufReader::new(watch.stdout.take().unwrap()).lines().map(|l| serde_json::from_str::<Value>(&l.unwrap()).unwrap());
    assert_eq!(lines.next().unwrap()["ringing"], json!([]));
    rig.cli(&["add", "07:30"]);
    assert_eq!(lines.next().unwrap()["alarms"][0]["id"], "a1");
    rig.clock(30 * MINUTE);
    assert_eq!(lines.find(|v| v["ringing"] != json!([])).unwrap()["ringing"][0]["state"], "ringing");
    rig.wait_for("notify 1 Clock");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.logged("open ringing"), 0, "the app stays closed");
    let _ = watch.kill();
    let _ = watch.wait();
}

#[test]
fn only_one_service() {
    let rig = Rig::new();
    let second = rig.command(env!("CARGO_BIN_EXE_omalarmd")).output().unwrap();
    assert_eq!(second.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&second.stderr).contains("running already"));
}

#[test]
fn a_damaged_file_is_reported() {
    let mut rig = Rig::new();
    rig.cli(&["add", "07:30"]);
    rig.cli(&["add", "08:30"]);
    rig.kill();
    let file = rig.dir.join("state/omalarm/alarms.jsonl");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, &text[..text.len() - 40]).unwrap();
    rig.start();
    rig.wait_for("[Look through your alarms]");
    assert!(rig.cli(&["status"]).1.contains("PROBLEM: The alarm file was damaged. 1 alarms"));
    assert!(rig.dir.join("state/omalarm/alarms.jsonl.damaged-0").exists());
    assert_eq!(rig.json(&["list"])["alarms"][0]["id"], "a1");
}

#[test]
fn a_disk_that_takes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let mut rig = Rig::new();
    rig.cli(&["add", "07:30"]);
    let folder = rig.dir.join("state/omalarm");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();
    let (code, text) = rig.cli(&["add", "08:30"]);
    assert_eq!(code, 6, "{text}");
    assert_eq!(rig.json(&["list"])["alarms"].as_array().unwrap().len(), 1, "what is not saved is not promised");
    // Ringing and dismissing work all the same.
    rig.clock(30 * MINUTE);
    rig.wait_for("open ringing");
    assert!(rig.json(&["dismiss"])["warning"].as_str().unwrap().contains("cannot be saved"));
    rig.wait_for("released");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(rig.cli(&["add", "09:00"]).0, 0);
}

#[test]
fn ends_when_asked_and_goes_on_after() {
    let mut rig = Rig::new();
    rig.cli(&["add", "07:30"]);
    rig.clock(30 * MINUTE);
    rig.until("the volume", || rig.volume().0 == "80");
    let mut daemon = rig.daemon.take().unwrap();
    Command::new("/bin/kill").arg(daemon.id().to_string()).status().unwrap();
    let begin = Instant::now();
    assert!(daemon.wait().unwrap().success());
    assert!(begin.elapsed() < Duration::from_secs(3));
    assert_eq!(rig.volume(), ("15".into(), "1".into()));
    rig.start();
    assert_eq!(rig.json(&["list"])["ringing"][0]["state"], "ringing");
}

/// The kernel's timers instead of the pretend clock.
#[test]
fn with_the_real_clock() {
    let mut rig = Rig::empty();
    rig.env.retain(|(k, _)| k != "OMALARM_CLOCK");
    rig.start_bus();
    rig.start();
    let begin = Instant::now();
    rig.cli(&["timer", "2s", "--label", "Egg"]);
    rig.wait_for("[Timer] [Time is up Egg]");
    let took = begin.elapsed();
    assert!(took >= Duration::from_millis(1900) && took < Duration::from_millis(3500), "{took:?}");
    assert_eq!(rig.json(&["extend", "t1", "1h"])["timer"]["state"], "running");
    rig.wait_for("released");
    // It says plainly whether it could wake a sleeping phone.
    let wakes = &rig.json(&["status"])["wakes_phone"];
    assert_eq!(wakes["permitted"] == true, wakes["why_not"].is_null());
}
