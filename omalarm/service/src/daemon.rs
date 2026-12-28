// SPDX-License-Identifier: MIT
//! The service's one loop: wait for the clock, a request or news, bring everything up to date, save,
//! and then ring or stop.
use crate::bus::{self, Session};
use crate::clock::{Clock, Wake};
use crate::model::{clock_is_lost, Event, Kind, Reason, Ring};
use crate::outputs::{self, Out, Show};
use crate::request::{self, fail, Then};
use crate::sound::{self, Heard, Playing};
use crate::speaker::{self, Kept};
use crate::store::{State, Store};
use crate::time::{stamp, Now};
use crate::tones;
use rustix::event::{eventfd, poll, EventfdFlags, PollFd, PollFlags, Timespec};
use serde_json::{json, Value};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender, SyncSender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub enum Inbox {
    Request(String, SyncSender<String>),
    /// The bus is there (again).
    Bus,
    Notified(u32, bool),
    Action(u32, String),
    Heard(Heard),
    /// The speaker is about to be raised: keep this first, then answer.
    Raise(Kept, SyncSender<Kept>),
    PutBack,
}

/// Sends into the loop, from any thread.
#[derive(Clone)]
pub struct Post(Sender<Inbox>, Arc<OwnedFd>);
impl Post {
    pub fn send(&self, what: Inbox) {
        let _ = self.0.send(what);
        let _ = rustix::io::write(&*self.1, &1u64.to_ne_bytes());
    }
}

enum Play {
    /// `before`: the speaker is still raised, from before a crash.
    Ring { sound: String, level: u32, ramp: Duration, before: Option<Kept> },
    Sample(String),
    Stop,
    PutBack(Kept),
}

/// Starts and ends sound in order, as finding and setting the speaker can take a while.
fn sound_worker(post: Post) -> (Sender<Play>, JoinHandle<()>) {
    let (sender, inbox) = channel::<Play>();
    let thread = std::thread::spawn(move || {
        let mut playing: Option<Playing> = None;
        let mut kept: Option<Kept> = None;
        for order in inbox {
            match order {
                Play::Ring { sound, level, ramp, before } => {
                    kept = before;
                    drop(playing.take());
                    let sink = speaker::speaker();
                    if let Some(plan) = sink.as_ref().and_then(|s| speaker::plan(s, level)) {
                        let (reply, answer) = std::sync::mpsc::sync_channel(1);
                        post.send(Inbox::Raise(plan.clone(), reply));
                        let plan = answer.recv_timeout(Duration::from_secs(5)).unwrap_or(plan);
                        if !speaker::raise(&plan) {
                            eprintln!("omalarmd: the speaker's volume could not be set");
                        }
                        kept = Some(plan);
                    }
                    let wave = tones::load(&sound).unwrap_or_else(|e| {
                        eprintln!("omalarmd: {e} Using dawn instead.");
                        tones::render("dawn").unwrap()
                    });
                    let post = post.clone();
                    let players = sound::players(sink.as_ref().map(|s| s.name.as_str()));
                    playing = Some(sound::play(wave, players, ramp, None, move |h| post.send(Inbox::Heard(h))));
                }
                Play::Sample(sound) => {
                    drop(playing.take());
                    if let Ok(wave) = tones::load(&sound) {
                        let sink = speaker::speaker();
                        let players = sound::players(sink.as_ref().map(|s| s.name.as_str()));
                        playing = Some(sound::play(wave, players, Duration::ZERO, Some(Duration::from_secs(6)), |_| {}));
                    }
                }
                Play::Stop => {
                    drop(playing.take());
                    if kept.take().is_some_and(|k| speaker::put_back(&k)) {
                        post.send(Inbox::PutBack);
                    }
                }
                Play::PutBack(k) => {
                    if speaker::put_back(&k) {
                        post.send(Inbox::PutBack);
                    }
                }
            }
        }
        drop(playing);
    });
    (sender, thread)
}

struct Daemon {
    clock: Clock,
    store: Store,
    state: State,
    /// What was last written, or None if writing failed since.
    saved: Option<State>,
    save_error: Option<String>,
    damage: Option<String>,
    session: Session,
    play: Sender<Play>,
    out: Sender<Out>,
    ringing: bool,
    shown: Option<Show>,
    heard: Option<Heard>,
    ring_note: u32,
    notes: Vec<u32>,
    told: Option<State>,
    tell_again: bool,
}

pub fn folder() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").filter(|d| !d.is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into())).join(".local/state"));
    base.join("omalarm")
}

fn name(kind: Kind, label: &str) -> String {
    match (kind, label) {
        (Kind::Alarm, "") => "Alarm".into(),
        (Kind::Timer, "") => "Timer".into(),
        (_, label) => label.into(),
    }
}

impl Daemon {
    fn hhmm(&self, ms: i64) -> String {
        stamp(ms).to_zoned(self.clock.zone().clone()).strftime("%H:%M").to_string()
    }
    fn day_and_time(&self, ms: i64) -> String {
        stamp(ms).to_zoned(self.clock.zone().clone()).strftime("%a %-d %b, %H:%M").to_string()
    }

    /// Lets time pass, and saves what came of it.
    fn catch_up(&mut self, now: &Now) {
        let events = self.state.core.tick(now, self.clock.zone());
        // Saved before it rings: after a crash it goes on ringing, and is not started twice.
        self.save();
        let mut missed = Vec::new();
        for event in events {
            match event {
                Event::Rings(id) => eprintln!("omalarmd: {id} rings"),
                Event::Missed(id) => {
                    eprintln!("omalarmd: {id} was missed");
                    missed.extend(self.state.core.missed.iter().find(|m| m.id == id).cloned());
                }
                Event::Moved => {}
            }
        }
        for m in missed {
            let title = if m.kind == Kind::Alarm { "Missed alarm" } else { "Missed timer" };
            let why = match m.reason {
                Reason::NotAnswered => "It rang, and nobody answered.",
                Reason::TooLate => "The phone was off or asleep, or its clock was changed.",
            };
            let times = if m.times > 1 { format!(" Missed {} times.", m.times) } else { String::new() };
            let _ = self.out.send(Out::Tell(title.into(), format!("{}, {}. {why}{times}", name(m.kind, &m.label), self.day_and_time(m.due))));
        }
    }

    fn save(&mut self) {
        if self.saved.as_ref() == Some(&self.state) {
            return;
        }
        match self.store.save(&self.state) {
            Ok(()) => {
                self.saved = Some(self.state.clone());
                self.save_error = None;
            }
            Err(e) => {
                let words = format!("Alarms cannot be saved: {e}");
                if self.save_error.as_ref() != Some(&words) {
                    eprintln!("omalarmd: {words}");
                    let _ = self.out.send(Out::Tell("Clock has a problem".into(), words.clone()));
                }
                self.save_error = Some(words);
                self.saved = None;
            }
        }
    }

    /// Makes sound and screen fit what rings.
    fn ring(&mut self, now: &Now) {
        let rings: Vec<Ring> = self.state.core.rings.iter().filter(|r| !r.snoozed).cloned().collect();
        let Some(first) = rings.first() else {
            if self.ringing {
                self.ringing = false;
                self.shown = None;
                self.heard = None;
                let _ = self.play.send(Play::Stop);
                let _ = self.out.send(Out::Ring(None));
            }
            return;
        };
        if !self.ringing {
            self.ringing = true;
            let s = &self.state.core.settings;
            let _ = self.play.send(Play::Ring { sound: first.sound.clone(), level: s.volume, ramp: Duration::from_secs(s.ramp_seconds.into()), before: self.state.speaker.clone() });
        }
        let silent = matches!(self.heard, Some(Heard::Silent(_)));
        let mut body = rings.iter().map(|r| match r.kind {
            Kind::Alarm => self.hhmm(r.due),
            Kind::Timer => "Time is up".into(),
        } + &if r.label.is_empty() { String::new() } else { format!(" {}", r.label) }).collect::<Vec<_>>().join("\n");
        if silent {
            body += "\nThe sound cannot be played.";
        }
        let left = rings.iter().map(|r| r.count.remaining(now)).max().unwrap_or(0);
        let show = Show {
            title: if rings.len() > 1 { format!("{} alarms", rings.len()) } else if first.kind == Kind::Alarm { "Alarm".into() } else { "Timer".into() },
            body, vibrate: rings.iter().any(|r| r.vibrate), silent, seconds: 0,
        };
        if self.shown.as_ref() != Some(&show) {
            self.shown = Some(show.clone());
            let _ = self.out.send(Out::Ring(Some(Show { seconds: (left / 1000).clamp(1, 3600) as i32, ..show })));
        }
    }

    fn view(&self, now: &Now) -> Value {
        let mut v = request::state_view(&self.state.core, now, self.clock.zone(), self.clock.zone_name());
        let mut problems: Vec<String> = self.damage.iter().chain(&self.save_error).cloned().collect();
        if let Some(Heard::Silent(why)) = &self.heard {
            problems.push(format!("The sound cannot be played. {why}"));
        }
        if clock_is_lost(now) {
            problems.push("The phone's clock is wrong. Alarms wait until it is set.".into());
        }
        for a in self.state.core.alarms.iter().filter(|a| a.enabled && a.sound.starts_with('/')) {
            if !std::path::Path::new(&a.sound).is_file() {
                problems.push(format!("The sound of alarm {} is gone. It will ring with another one.", a.id));
            }
        }
        v["problems"] = json!(problems);
        v["wakes_phone"] = json!({"permitted": self.clock.wake == Wake::Yes, "why_not": match &self.clock.wake { Wake::Yes => None, Wake::No(why) => Some(why) }});
        v["playing_with"] = json!(match &self.heard { Some(Heard::Playing(p)) => Some(p), _ => None });
        v
    }

    fn answer(&mut self, text: &str, now: &Now) -> Value {
        let request: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => return fail("invalid", format!("This is not JSON: {e}")).json(),
        };
        if request["op"] == "state" {
            return self.view(now);
        }
        let before = self.state.core.clone();
        let (mut value, then) = match request::handle(&mut self.state.core, &request, now, self.clock.zone()) {
            Ok(done) => done,
            Err(e) => {
                self.state.core = before;
                return e.json();
            }
        };
        if self.state.core != before {
            self.save();
            if let Some(why) = self.save_error.clone() {
                if then != Then::Anyway {
                    // An alarm that is gone after a restart is worse than none.
                    self.state.core = before;
                    self.saved = None;
                    return fail("not_saved", why).json();
                }
                value["warning"] = json!(why);
            }
        }
        match then {
            Then::Sample(sound) if !self.ringing => drop(self.play.send(Play::Sample(sound))),
            Then::StopSample if !self.ringing => drop(self.play.send(Play::Stop)),
            _ => {}
        }
        if request["op"] == "clear_missed" {
            self.damage = None;
            self.tell_again = true;
        }
        value["next"] = self.view(now)["next"].clone();
        value
    }

    fn take(&mut self, what: Inbox) {
        let now = self.clock.now();
        match what {
            Inbox::Request(text, reply) => {
                self.catch_up(&now);
                let answer = self.answer(&text, &now);
                let _ = reply.send(answer.to_string());
            }
            Inbox::Bus => {
                self.tell_again = true;
                let _ = self.out.send(Out::Bus);
            }
            Inbox::Notified(id, true) => self.ring_note = id,
            Inbox::Notified(id, false) => self.notes.push(id),
            Inbox::Action(id, action) if id == self.ring_note && id != 0 => match action.as_str() {
                "snooze" | "dismiss" => drop(self.answer(&json!({"op": action}).to_string(), &now)),
                _ => drop(self.out.send(Out::OpenApp("ringing".into()))),
            },
            Inbox::Action(id, _) if self.notes.contains(&id) => drop(self.out.send(Out::OpenApp("alarms".into()))),
            Inbox::Action(..) => {}
            Inbox::Heard(heard) => {
                if self.ringing && self.heard.as_ref() != Some(&heard) {
                    if let Heard::Silent(why) = &heard {
                        eprintln!("omalarmd: no sound: {why}");
                    }
                    self.heard = Some(heard);
                    self.tell_again = true;
                }
            }
            Inbox::Raise(plan, reply) => {
                // Left over from before a crash: that is the volume the user had chosen.
                let kept = match self.state.speaker.take() {
                    Some(old) if old.sink == plan.sink => Kept { raised: plan.raised, ..old },
                    _ => plan,
                };
                self.state.speaker = Some(kept.clone());
                self.save();
                let _ = reply.send(kept);
            }
            Inbox::PutBack => {
                self.state.speaker = None;
                self.save();
            }
        }
    }

    fn step(&mut self) {
        // The clock can be set while this runs; then what was worked out may be wrong.
        for _ in 0..5 {
            self.clock.look_at_zone();
            let now = self.clock.now();
            self.catch_up(&now);
            self.ring(&now);
            if self.clock.arm(self.state.core.deadline(&now, self.clock.zone())) {
                break;
            }
            self.tell_again = true;
        }
        if self.tell_again || self.told.as_ref() != Some(&self.state) {
            self.tell_again = false;
            self.told = Some(self.state.clone());
            self.session.changed(&self.view(&self.clock.now()).to_string());
        }
    }
}

/// Children must not inherit the right to wake the phone.
fn keep_right_to_ourselves() {
    let _ = rustix::thread::clear_ambient_capability_set();
}

pub fn run() -> Result<(), String> {
    keep_right_to_ourselves();
    let folder = folder();
    let _lock = outputs::only_one(folder.join("lock")).map_err(|e| format!("omalarmd is running already, or {} cannot be written: {e}", folder.display()))?;
    let (sender, inbox): (_, Receiver<Inbox>) = channel();
    let bell = Arc::new(eventfd(0, EventfdFlags::NONBLOCK | EventfdFlags::CLOEXEC).map_err(|e| e.to_string())?);
    let post = Post(sender, bell.clone());
    let (end, ended) = UnixStream::pair().map_err(|e| e.to_string())?;
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        let end = end.try_clone().map_err(|e| e.to_string())?;
        signal_hook::low_level::pipe::register(signal, end).map_err(|e| e.to_string())?;
    }

    let mut store = Store::new(folder.join("alarms.jsonl"));
    let (state, damage) = store.load();
    let session = Session::default();
    let (play, sound) = sound_worker(post.clone());
    let out = outputs::run(session.clone(), post.clone());
    if let Some(words) = &damage {
        eprintln!("omalarmd: {words}");
        let _ = out.send(Out::Tell("Look through your alarms".into(), words.clone()));
    }
    let clock = Clock::new().map_err(|e| format!("The clock cannot be used: {e}"))?;
    if let Wake::No(why) = &clock.wake {
        eprintln!("omalarmd: {why}");
    }
    let mut daemon = Daemon {
        clock, store, saved: damage.is_none().then(|| state.clone()), state, save_error: None, damage, session: session.clone(), play, out,
        ringing: false, shown: None, heard: None, ring_note: 0, notes: Vec::new(), told: None, tell_again: false,
    };
    daemon.step();
    if let (Some(kept), false) = (daemon.state.speaker.clone(), daemon.ringing) {
        let _ = daemon.play.send(Play::PutBack(kept));
    }
    bus::run(session, post);

    let mut looked = Instant::now();
    loop {
        {
            let clock_fds = daemon.clock.fds();
            let mut fds: Vec<PollFd> = clock_fds.iter().copied().chain([bell.as_fd(), ended.as_fd()]).map(|fd| PollFd::from_borrowed_fd(fd, PollFlags::IN)).collect();
            // Now and then without a reason, should any of the reasons to wake up fail.
            let wait = Timespec { tv_sec: if daemon.save_error.is_some() { 60 } else { 600 }, tv_nsec: 0 };
            let _ = poll(&mut fds, Some(&wait));
            if fds.last().is_some_and(|f| !f.revents().is_empty()) {
                break;
            }
        }
        daemon.clock.drain();
        let _ = rustix::io::read(&*bell, &mut [0u8; 8]);
        while let Ok(what) = inbox.try_recv() {
            daemon.take(what);
        }
        if looked.elapsed() > Duration::from_secs(60) {
            looked = Instant::now();
            daemon.tell_again = true; // a clock that was set without anybody saying so
        }
        daemon.step();
    }
    // What rings is kept and goes on when the service is back. The volume is put right now, which
    // may take a slow machine a while and still asks for answers.
    let _ = daemon.play.send(Play::Stop);
    daemon.play = channel().0;
    let end = Instant::now() + Duration::from_secs(10);
    while !sound.is_finished() && Instant::now() < end {
        if let Ok(what @ (Inbox::Raise(..) | Inbox::PutBack)) = inbox.recv_timeout(Duration::from_millis(20)) {
            daemon.take(what);
        }
    }
    while let Ok(what) = inbox.try_recv() {
        if matches!(what, Inbox::PutBack) {
            daemon.take(what);
        }
    }
    daemon.save();
    Ok(())
}
