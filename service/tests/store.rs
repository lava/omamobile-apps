// SPDX-License-Identifier: MIT
//! The state file, whole and damaged.
use jiff::tz::TimeZone;
use omalarm::request::handle;
use omalarm::speaker::Kept;
use omalarm::store::{State, Store};
use omalarm::time::Now;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("omalarm-store-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }
    fn file(&self) -> PathBuf {
        self.0.join("alarms.jsonl")
    }
    fn load(&self) -> (State, Option<String>) {
        Store::new(self.file()).load()
    }
    fn damaged(&self) -> usize {
        fs::read_dir(&self.0).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains(".damaged-")).count()
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn now() -> Now {
    Now { wall: 1_798_455_600_000, boot: 5, boot_id: "b".into() }
}
fn ask(state: &mut State, request: serde_json::Value) {
    handle(&mut state.core, &request, &now(), &TimeZone::UTC).unwrap();
}
/// Two saved versions: five alarms, then a sixth and a timer.
fn filled(folder: &Folder) -> State {
    let store = Store::new(folder.file());
    let mut state = State::default();
    for i in 0..5 {
        ask(&mut state, json!({"op": "add", "time": format!("0{i}:30"), "label": format!("Nr {i} \u{1f514} \"x\""), "days": "mon-fri"}));
    }
    ask(&mut state, json!({"op": "settings", "volume": 55}));
    store.save(&state).unwrap();
    ask(&mut state, json!({"op": "add", "time": "08:00"}));
    ask(&mut state, json!({"op": "timer", "length": "10m"}));
    state.speaker = Some(Kept { sink: "s".into(), percent: 20, muted: true, raised: 80 });
    store.save(&state).unwrap();
    state
}

#[test]
fn round_trip() {
    let f = Folder::new("round");
    assert_eq!(f.load(), (State::default(), None));
    let state = filled(&f);
    assert_eq!(f.load(), (state, None));
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(fs::metadata(f.file()).unwrap().permissions().mode() & 0o777, 0o600);
}

/// Cut anywhere, as after a power failure on a bad disk: nothing the version before had is lost.
#[test]
fn cut_at_every_byte() {
    let f = Folder::new("cut");
    let state = filled(&f);
    let whole = fs::read(f.file()).unwrap();
    for at in 0..whole.len() - 1 {
        fs::write(f.file(), &whole[..at]).unwrap();
        let (got, words) = f.load();
        assert!(words.is_some(), "cut at {at}");
        assert!(got.core.alarms.len() >= 5, "cut at {at}: {} alarms", got.core.alarms.len());
        assert_eq!(got.core.settings.volume, 55, "cut at {at}");
        assert!(got.core.last_id >= 5);
        for a in &got.core.alarms {
            assert!(state.core.alarms.contains(a));
        }
        // The damaged file is still there, byte for byte.
        let copy = f.0.join("alarms.jsonl.damaged-0");
        assert_eq!(fs::read(&copy).unwrap(), &whole[..at]);
        fs::remove_file(copy).unwrap();
    }
}

#[test]
fn one_bad_line_costs_only_itself() {
    let f = Folder::new("line");
    filled(&f);
    fs::remove_file(f.0.join("alarms.jsonl.bak")).unwrap();
    let whole = fs::read_to_string(f.file()).unwrap();
    let lines: Vec<&str> = whole.lines().collect();
    for bad in 0..lines.len() {
        let mut lines = lines.clone();
        let junk = lines[bad].replace(':', "\u{0}");
        lines[bad] = &junk;
        fs::write(f.file(), lines.join("\n")).unwrap();
        let (got, words) = f.load();
        assert!(words.is_some());
        assert!(got.core.alarms.len() + got.core.timers.len() >= 6, "line {bad}");
        assert!(got.core.last_id >= 6, "ids are not given twice");
    }
    assert_eq!(f.damaged(), lines.len());
}

#[test]
fn bytes_that_are_no_text() {
    let f = Folder::new("bytes");
    filled(&f);
    fs::write(f.file(), [0u8; 4096]).unwrap();
    assert_eq!(f.load().0.core.alarms.len(), 5);
    fs::write(f.file(), [0xffu8, b'\n', 0xfe]).unwrap();
    assert_eq!(f.load().0.core.alarms.len(), 5);
    assert_eq!(f.damaged(), 2);
}

#[test]
fn a_removed_alarm_does_not_come_back() {
    let f = Folder::new("removed");
    let mut state = filled(&f);
    ask(&mut state, json!({"op": "remove", "id": "a1"}));
    Store::new(f.file()).save(&state).unwrap();
    let text = fs::read_to_string(f.file()).unwrap().replace("\"a2\",\"time\"", "\"a2\",\"tme\"");
    fs::write(f.file(), text).unwrap();
    let ids: Vec<String> = f.load().0.core.alarms.into_iter().map(|a| a.id).collect();
    assert!(!ids.contains(&"a1".to_string()) && ids.contains(&"a2".to_string()), "{ids:?}");
}

#[test]
fn a_vanished_file_is_replaced_by_the_one_before() {
    let f = Folder::new("gone");
    filled(&f);
    fs::remove_file(f.file()).unwrap();
    let (got, words) = f.load();
    assert!(got.core.alarms.len() == 5 && words.is_some());
}

#[test]
fn an_unreadable_file_is_never_overwritten() {
    let f = Folder::new("locked");
    fs::create_dir(f.file()).unwrap(); // reading a folder fails, whoever one is
    let mut store = Store::new(f.file());
    let (state, words) = store.load();
    assert!(words.is_some());
    assert!(store.save(&state).is_err());
    assert!(f.file().is_dir());
}

#[test]
fn a_full_or_missing_disk_is_an_error() {
    let store = Store::new(Path::new("/proc/omalarm/alarms.jsonl").into());
    assert!(store.save(&State::default()).is_err());
}
