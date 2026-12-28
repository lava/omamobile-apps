// SPDX-License-Identifier: MIT
//! A service of our own: private bus, pretend clock, and a stand-in for everything it could reach.
//! PATH holds only stand-ins and the sound goes to a file, so nothing is ever heard, and neither the
//! real notification server nor the real login manager is asked anything.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::blocking::{connection, Connection};
use zbus::zvariant::{OwnedFd, OwnedValue};

pub type Log = Arc<Mutex<Vec<String>>>;

pub struct Rig {
    pub dir: PathBuf,
    pub env: Vec<(String, String)>,
    pub log: Log,
    pub wall: i64,
    bus: Option<Child>,
    pub daemon: Option<Child>,
    pub fakes: Option<Connection>,
}

struct Notifications(Log, AtomicU32);
#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(&self, app: String, replaces: u32, _icon: String, title: String, body: String, actions: Vec<String>, hints: HashMap<String, OwnedValue>, _ms: i32) -> u32 {
        let id = if replaces > 0 { replaces } else { self.1.fetch_add(1, Ordering::Relaxed) };
        let urgency = u8::try_from(&hints["urgency"]).unwrap();
        self.0.lock().unwrap().push(format!("notify {id} {app} u{urgency} [{title}] [{body}] {}", actions.join(",")));
        id
    }
    fn close_notification(&self, id: u32) {
        self.0.lock().unwrap().push(format!("close {id}"));
    }
}
struct Feedback(Log);
#[zbus::interface(name = "org.sigxcpu.Feedback")]
impl Feedback {
    fn trigger_feedback(&self, app: String, event: String, hints: HashMap<String, OwnedValue>, seconds: i32) -> u32 {
        let profile = hints["profile"].to_string();
        self.0.lock().unwrap().push(format!("feedback {app} {event} {profile} {}", seconds > 0));
        7
    }
    fn end_feedback(&self, id: u32) {
        self.0.lock().unwrap().push(format!("still {id}"));
    }
}
struct Login(Log);
#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Login {
    fn inhibit(&self, what: String, _who: String, _why: String, mode: String) -> OwnedFd {
        let (theirs, mut ours) = std::os::unix::net::UnixStream::pair().unwrap();
        let log = self.0.clone();
        log.lock().unwrap().push(format!("inhibit {what} {mode}"));
        std::thread::spawn(move || {
            let _ = std::io::Read::read(&mut ours, &mut [0u8; 1]);
            log.lock().unwrap().push("released".into());
        });
        std::os::fd::OwnedFd::from(theirs).into()
    }
}
struct App(Log);
#[zbus::interface(name = "org.omamobile.Clock")]
impl App {
    fn open(&self, what: String, _token: String) {
        self.0.lock().unwrap().push(format!("open {what}"));
    }
}

static COUNT: AtomicU32 = AtomicU32::new(0);

impl Rig {
    /// Everything but the service itself. The clock shows 07:00 in Berlin on Monday, 28 December 2026.
    pub fn empty() -> Rig {
        let dir = std::env::temp_dir().join(format!("omalarm-test-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        for sub in ["bin", "run", "state", "home", "etc", "clock"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let at = |p: &str| dir.join(p).to_string_lossy().into_owned();
        let bus = format!("unix:path={}", at("run/bus"));
        let env = [("PATH", at("bin")), ("HOME", at("home")), ("XDG_STATE_HOME", at("state")), ("XDG_RUNTIME_DIR", at("run")), ("DBUS_SESSION_BUS_ADDRESS", bus.clone()),
            ("DBUS_SYSTEM_BUS_ADDRESS", bus), ("OMALARM_CLOCK", at("clock/now")), ("OMALARM_LOCALTIME", at("etc/localtime")), ("OMALARM_PLAYER", at("bin/player"))]
            .map(|(k, v)| (k.to_string(), v)).to_vec();
        let mut rig = Rig { dir, env, log: Log::default(), wall: 1_798_437_600_000, bus: None, daemon: None, fakes: None };
        rig.script("player", "exec /bin/cat > \"$HOME/heard.raw\"");
        rig.script("omarchy-shell", "echo \"$@\" >> \"$HOME/shell.log\"; echo ok");
        rig.script("pactl", r#"
case "$*" in
"-f json list sinks") v=$(/bin/cat "$HOME/volume"); m=$(/bin/cat "$HOME/mute"); [ "$m" = 1 ] && m=true || m=false
  echo "[{\"name\":\"bluez_output.1\",\"description\":\"Headset\",\"mute\":false,\"volume\":{\"mono\":{\"value_percent\":\"30%\"}},\"properties\":{\"device.api\":\"bluez5\"}},{\"name\":\"aoc\",\"description\":\"Built-in Audio Speaker\",\"mute\":$m,\"volume\":{\"mono\":{\"value_percent\":\"$v%\"}},\"properties\":{}}]";;
"set-sink-volume aoc "*) echo "${3%\%}" > "$HOME/volume"; echo "$*" >> "$HOME/pactl.log";;
"set-sink-mute aoc "*) echo "$3" > "$HOME/mute"; echo "$*" >> "$HOME/pactl.log";;
*) exit 1;;
esac"#);
        rig.speaker(15, true);
        rig.zone("Europe/Berlin");
        rig.clock(0);
        rig
    }
    pub fn new() -> Rig {
        let mut rig = Rig::empty();
        rig.start_bus();
        rig.start();
        rig
    }
    pub fn script(&self, name: &str, body: &str) {
        let file = self.dir.join("bin").join(name);
        fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    pub fn speaker(&self, percent: u32, muted: bool) {
        fs::write(self.dir.join("home/volume"), percent.to_string()).unwrap();
        fs::write(self.dir.join("home/mute"), if muted { "1" } else { "0" }).unwrap();
    }
    pub fn volume(&self) -> (String, String) {
        (self.read("home/volume").trim().into(), self.read("home/mute").trim().into())
    }
    pub fn read(&self, file: &str) -> String {
        fs::read_to_string(self.dir.join(file)).unwrap_or_default()
    }
    pub fn zone(&self, name: &str) {
        let new = self.dir.join("etc/new");
        symlink(format!("/usr/share/zoneinfo/{name}"), &new).unwrap();
        fs::rename(new, self.dir.join("etc/localtime")).unwrap();
    }
    /// Lets this many seconds pass.
    pub fn clock(&mut self, seconds: i64) {
        self.wall += seconds * 1000;
        let new = self.dir.join("clock/new");
        fs::write(&new, json!({"wall": self.wall, "boot": self.wall - 1_798_000_000_000i64, "boot_id": "x"}).to_string()).unwrap();
        fs::rename(new, self.dir.join("clock/now")).unwrap();
    }
    pub fn start_bus(&mut self) {
        let config = self.dir.join("bus.conf");
        fs::write(&config, format!(r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:path={}</listen><auth>EXTERNAL</auth><policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>"#,
            self.dir.join("run/bus").display())).unwrap();
        let _ = fs::remove_file(self.dir.join("run/bus"));
        self.bus = Some(Command::new("/usr/bin/dbus-daemon").arg("--nofork").arg(format!("--config-file={}", config.display())).stdout(Stdio::null()).spawn().unwrap());
        self.until("the bus", || self.dir.join("run/bus").exists());
        let address = self.env.iter().find(|(k, _)| k == "DBUS_SESSION_BUS_ADDRESS").unwrap().1.clone();
        let l = || self.log.clone();
        let fakes = connection::Builder::address(address.as_str()).unwrap()
            .serve_at("/org/freedesktop/Notifications", Notifications(l(), AtomicU32::new(1))).unwrap()
            .serve_at("/org/sigxcpu/Feedback", Feedback(l())).unwrap()
            .serve_at("/org/freedesktop/login1", Login(l())).unwrap()
            .serve_at("/Clock", App(l())).unwrap()
            .name("org.freedesktop.Notifications").unwrap().name("org.sigxcpu.Feedback").unwrap()
            .name("org.freedesktop.login1").unwrap().name("org.omamobile.Clock").unwrap()
            .build().unwrap();
        self.fakes = Some(fakes);
    }
    pub fn command(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.env_clear().envs(self.env.iter().cloned()).stdin(Stdio::null());
        c
    }
    pub fn start(&mut self) {
        let errors = fs::File::options().create(true).append(true).open(self.dir.join("daemon.log")).unwrap();
        self.daemon = Some(self.command(env!("CARGO_BIN_EXE_omalarmd")).stderr(errors).spawn().unwrap());
        if self.bus.is_some() {
            self.until("the service", || self.cli(&["status"]).0 == 0);
        }
    }
    pub fn kill(&mut self) {
        if let Some(mut d) = self.daemon.take() {
            let _ = d.kill();
            let _ = d.wait();
        }
    }
    pub fn cli(&self, args: &[&str]) -> (i32, String) {
        let out = self.command(env!("CARGO_BIN_EXE_omalarm")).args(args).output().unwrap();
        (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap())
    }
    /// The answer as JSON; the command must have worked.
    pub fn json(&self, args: &[&str]) -> Value {
        let (code, text) = self.cli(&[args, &["--json"]].concat());
        assert_eq!(code, 0, "{args:?}: {text}");
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{args:?}: {e}: {text}"))
    }
    pub fn until(&self, what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < end, "waited in vain for {what}\nlog: {:#?}\nservice: {}", self.log.lock().unwrap(), self.read("daemon.log"));
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    pub fn logged(&self, part: &str) -> usize {
        self.log.lock().unwrap().iter().filter(|l| l.contains(part)).count()
    }
    pub fn wait_for(&self, part: &str) {
        self.until(part, || self.logged(part) > 0);
    }
    pub fn heard(&self) -> Vec<i16> {
        fs::read(self.dir.join("home/heard.raw")).unwrap_or_default().chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.kill();
        if let Some(mut bus) = self.bus.take() {
            let _ = bus.kill();
            let _ = bus.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}
