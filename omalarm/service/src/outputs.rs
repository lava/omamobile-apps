// SPDX-License-Identifier: MIT
//! What a ringing alarm does besides its sound: keeps the phone awake, lights the screen, vibrates,
//! notifies and brings up the ringing screen. All of it may be slow or missing, so it happens in a
//! thread of its own, and what fails is tried again while the alarm rings.
use crate::bus::Session;
use crate::daemon::{Inbox, Post};
use crate::speaker::ask;
use crate::{APP, CARD};
use std::collections::HashMap;
use std::fs::File;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use zbus::blocking::Connection;
use zbus::zvariant::Value;

/// How often the screen is lit again and failed things are tried again.
const AGAIN: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Show {
    pub title: String,
    pub body: String,
    pub vibrate: bool,
    /// No player works: use everything else there is.
    pub silent: bool,
    pub seconds: i32,
}

#[derive(Debug)]
pub enum Out {
    /// What rings now, or that nothing does.
    Ring(Option<Show>),
    /// Something to read later: title and text.
    Tell(String, String),
    OpenApp(String),
    /// The session bus has just been found.
    Bus,
}

/// Ids of notifications, kept over a crash so that the old one is replaced and not left behind.
struct Notes {
    ring: u32,
    file: Option<PathBuf>,
}

struct Outputs {
    session: Session,
    post: Post,
    notes: Notes,
    awake: Option<OwnedFd>,
    feedback: Vec<u32>,
    /// What this ringing already has.
    noted: bool,
    opened: bool,
}

pub fn run(session: Session, post: Post) -> Sender<Out> {
    let (sender, inbox) = channel();
    std::thread::spawn(move || {
        let file = std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("omalarm.notification"));
        let ring = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        let mut out = Outputs { session, post, notes: Notes { ring, file }, awake: None, feedback: Vec::new(), noted: false, opened: false };
        let (mut show, mut last, mut waiting) = (None::<Show>, Instant::now(), Vec::new());
        loop {
            let message = inbox.recv_timeout(Duration::from_secs(5));
            match message {
                Ok(Out::Ring(next)) => {
                    let first = show.is_none();
                    show = next;
                    match &show {
                        Some(s) => out.ring(s, first),
                        None => out.quiet(),
                    }
                    last = Instant::now();
                }
                Ok(Out::Tell(title, body)) => waiting.push((title, body)),
                Ok(Out::OpenApp(what)) => drop(out.open(&what)),
                Ok(Out::Bus) => {
                    if let Some(s) = &show {
                        out.complete(s);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            waiting.retain(|(title, body)| !out.tell(title, body));
            if let Some(s) = show.as_ref().filter(|_| last.elapsed() >= AGAIN) {
                last = Instant::now();
                out.again(s);
            }
        }
    });
    sender
}

impl Outputs {
    fn ring(&mut self, show: &Show, first: bool) {
        self.stay_awake();
        if first {
            light();
        }
        self.vibrate(show);
        self.noted = self.notify_ring(show);
        if first {
            self.opened = self.open_ringing();
        }
    }
    /// Does what could not be done before, for want of a bus or of the program that does it.
    fn complete(&mut self, show: &Show) {
        self.stay_awake();
        if self.feedback.is_empty() {
            self.vibrate(show);
        }
        if !self.noted {
            self.noted = self.notify_ring(show);
        }
        if !self.opened {
            self.opened = self.open_ringing();
        }
    }
    fn again(&mut self, show: &Show) {
        light();
        self.complete(show);
        // Closed or crashed meanwhile.
        self.opened = self.open_ringing();
    }
    fn quiet(&mut self) {
        self.awake = None;
        (self.noted, self.opened) = (false, false);
        self.still();
        if self.notes.ring != 0 {
            if let Some(bus) = self.session.get() {
                let _ = bus.call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "CloseNotification", &self.notes.ring);
            }
            self.keep_ring(0);
        }
    }
    fn keep_ring(&mut self, id: u32) {
        self.notes.ring = id;
        if let Some(file) = &self.notes.file {
            let _ = if id == 0 { std::fs::remove_file(file) } else { std::fs::write(file, id.to_string()) };
        }
    }

    /// logind's block on sleep, as a call holds it (omamobile-call-watch).
    fn stay_awake(&mut self) {
        if self.awake.is_some() {
            return;
        }
        let take = || -> zbus::Result<OwnedFd> {
            let system = zbus::blocking::connection::Builder::system()?.method_timeout(Duration::from_secs(3)).build()?;
            let reply = system.call_method(Some("org.freedesktop.login1"), "/org/freedesktop/login1", Some("org.freedesktop.login1.Manager"), "Inhibit",
                &("sleep", "Clock", "An alarm is ringing", "block"))?;
            let fd: zbus::zvariant::OwnedFd = reply.body().deserialize()?;
            Ok(fd.into())
        };
        match take() {
            Ok(fd) => self.awake = Some(fd),
            Err(e) => eprintln!("omalarmd: sleep is not held off: {e}"),
        }
    }

    /// feedbackd is the standard way to the motor. "quiet" is its level that vibrates without a
    /// sound; `important` is honoured for apps on its allow-important list (packaging/).
    fn vibrate(&mut self, show: &Show) {
        self.still();
        let Some(bus) = self.session.get() else { return };
        let levels: &[&str] = match (show.vibrate || show.silent, show.silent) {
            (_, true) => &["quiet", "full"],
            (true, _) => &["quiet"],
            _ => &[],
        };
        for level in levels {
            let hints: HashMap<&str, Value> = HashMap::from([("important", true.into()), ("profile", (*level).into())]);
            let reply = bus.call_method(Some("org.sigxcpu.Feedback"), "/org/sigxcpu/Feedback", Some("org.sigxcpu.Feedback"), "TriggerFeedback",
                &(APP, "alarm-clock-elapsed", hints, show.seconds));
            match reply.and_then(|r| r.body().deserialize::<u32>()) {
                Ok(id) => self.feedback.push(id),
                Err(e) => eprintln!("omalarmd: no vibration: {e}"),
            }
        }
    }
    fn still(&mut self) {
        let bus = self.session.get();
        for id in self.feedback.drain(..) {
            if let Some(bus) = &bus {
                let _ = bus.call_method(Some("org.sigxcpu.Feedback"), "/org/sigxcpu/Feedback", Some("org.sigxcpu.Feedback"), "EndFeedback", &id);
            }
        }
    }

    fn notify(bus: &Connection, replaces: u32, title: &str, body: &str, actions: &[&str]) -> zbus::Result<u32> {
        // Servers may read the text as markup, and labels come from anybody.
        let body = body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let hints: HashMap<&str, Value> = HashMap::from([("urgency", 2u8.into()), ("desktop-entry", APP.into()), ("category", "alarm".into())]);
        bus.call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "Notify",
            &("Clock", replaces, APP, title, body, actions, hints, 0i32))?.body().deserialize()
    }
    fn notify_ring(&mut self, show: &Show) -> bool {
        let Some(bus) = self.session.get() else { return false };
        match Self::notify(&bus, self.notes.ring, &show.title, &show.body, &["default", "Open", "snooze", "Snooze", "dismiss", "Dismiss"]) {
            Ok(id) => {
                self.keep_ring(id);
                self.post.send(Inbox::Notified(id, true));
                true
            }
            Err(e) => {
                eprintln!("omalarmd: no notification: {e}");
                false
            }
        }
    }
    fn tell(&mut self, title: &str, body: &str) -> bool {
        let Some(bus) = self.session.get() else { return false };
        match Self::notify(&bus, 0, title, body, &["default", "Open"]) {
            Ok(id) => {
                self.post.send(Inbox::Notified(id, false));
                true
            }
            // Without a server yet (the shell is still starting) it is sent later.
            Err(_) => false,
        }
    }

    /// The shell's own card, which also works over the lock screen, else the app.
    fn open_ringing(&self) -> bool {
        let Some(bus) = self.session.get() else { return false };
        let card = zbus::blocking::fdo::DBusProxy::new(&bus).ok()
            .and_then(|d| d.name_has_owner(CARD.try_into().ok()?).ok()).unwrap_or(false);
        card || self.open("ringing")
    }
    fn open(&self, what: &str) -> bool {
        let Some(bus) = self.session.get() else { return false };
        // D-Bus starts it if it is not running (org.omamobile.Clock.service).
        let opened = bus.call_method(Some(APP), "/Clock", Some(APP), "Open", &(what, ""));
        if let Err(e) = &opened {
            eprintln!("omalarmd: the Clock app does not open: {e}");
        }
        opened.is_ok()
    }
}

/// Lights a locked screen as the power key does, else just the display (as omamobile-call-watch).
fn light() {
    if ask("omarchy-shell", &["lock", "wake"]).is_none_or(|t| t.trim() != "ok") {
        let _ = ask("omarchy-brightness-display", &["on"]);
    }
}

/// Held for as long as the service runs, so that there is only ever one.
pub fn only_one(file: PathBuf) -> std::io::Result<File> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let lock = File::options().create(true).append(true).open(file)?;
    rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive)?;
    Ok(lock)
}
