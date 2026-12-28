// SPDX-License-Identifier: MIT
//! The clocks of the machine, and being woken by them. A changed clock or time zone also wakes.
use crate::time::Now;
use jiff::tz::TimeZone;
use rustix::fs::inotify;
use rustix::io::Errno;
use rustix::time::{
    clock_gettime, timerfd_create, timerfd_settime, ClockId, Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec,
};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::PathBuf;

/// Whether an alarm can get the phone out of its sleep.
#[derive(Clone, Debug, PartialEq)]
pub enum Wake {
    Yes,
    No(String),
}

/// What a test uses instead of time: a file with a `Now` in it.
struct Pretend(PathBuf);

pub struct Clock {
    /// Goes off while the phone is awake, and whenever its clock is set.
    awake: OwnedFd,
    /// The same moment, through the hardware clock. Needs CAP_WAKE_ALARM.
    asleep: Option<OwnedFd>,
    pub wake: Wake,
    watch: OwnedFd,
    pretend: Option<Pretend>,
    localtime: PathBuf,
    zone: (Vec<u8>, String, TimeZone),
    boot_id: String,
}

fn millis(clock: ClockId) -> i64 {
    let t = clock_gettime(clock);
    t.tv_sec * 1000 + t.tv_nsec / 1_000_000
}

impl Clock {
    /// OMALARM_CLOCK and OMALARM_LOCALTIME stand in for the clock and /etc/localtime, for tests.
    pub fn new() -> std::io::Result<Clock> {
        let flags = TimerfdFlags::NONBLOCK | TimerfdFlags::CLOEXEC;
        let pretend = std::env::var_os("OMALARM_CLOCK").map(|p| Pretend(p.into()));
        let localtime: PathBuf = std::env::var_os("OMALARM_LOCALTIME").map_or("/etc/localtime".into(), Into::into);
        let (asleep, wake) = match pretend {
            Some(_) => (None, Wake::No("This is a test.".into())),
            None => match timerfd_create(TimerfdClockId::RealtimeAlarm, flags) {
                Ok(fd) if !std::path::Path::new("/sys/class/rtc/rtc0").exists() => {
                    drop(fd);
                    (None, Wake::No("The system has no hardware clock to wake it.".into()))
                }
                Ok(fd) => (Some(fd), Wake::Yes),
                Err(Errno::PERM) => (None, Wake::No("The service may not set wake-up timers (CAP_WAKE_ALARM). Alarms ring only while the phone is awake.".into())),
                Err(e) => (None, Wake::No(format!("The system offers no wake-up timers ({e})."))),
            },
        };
        let watch = inotify::init(inotify::CreateFlags::NONBLOCK | inotify::CreateFlags::CLOEXEC)?;
        // The folders, as both files are replaced and not written to.
        let events = inotify::WatchFlags::MOVED_TO | inotify::WatchFlags::CREATE | inotify::WatchFlags::CLOSE_WRITE | inotify::WatchFlags::DELETE;
        for file in std::iter::once(&localtime).chain(pretend.as_ref().map(|p| &p.0)) {
            if let Some(dir) = file.parent() {
                let _ = inotify::add_watch(&watch, dir, events);
            }
        }
        let mut clock = Clock {
            awake: timerfd_create(TimerfdClockId::Realtime, flags)?, asleep, wake, watch, pretend, localtime,
            zone: (Vec::new(), String::new(), TimeZone::UTC),
            boot_id: std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default().trim().into(),
        };
        clock.look_at_zone();
        Ok(clock)
    }

    pub fn now(&self) -> Now {
        if let Some(Pretend(path)) = &self.pretend {
            if let Some(now) = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
                return now;
            }
        }
        Now { wall: millis(ClockId::Realtime), boot: millis(ClockId::Boottime), boot_id: self.boot_id.clone() }
    }

    /// Reads the zone again if the file differs. True if it is another one.
    pub fn look_at_zone(&mut self) -> bool {
        let bytes = std::fs::read(&self.localtime).unwrap_or_default();
        let target = std::fs::canonicalize(&self.localtime).unwrap_or_default();
        let target = target.to_string_lossy();
        let name = target.split_once("/zoneinfo/").map_or("local", |(_, name)| name).to_string();
        if bytes == self.zone.0 && (name == self.zone.1 || bytes.is_empty()) && !self.zone.1.is_empty() {
            return false;
        }
        // Without the file the system is on UTC. One that cannot be read may be half way through a change.
        let zone = if bytes.is_empty() { Some((TimeZone::UTC, "UTC".into())) } else { TimeZone::tzif(&name, &bytes).ok().map(|z| (z, name)) };
        let Some((zone, name)) = zone else { return false };
        self.zone = (bytes, name, zone);
        true
    }
    pub fn zone(&self) -> &TimeZone {
        &self.zone.2
    }
    pub fn zone_name(&self) -> &str {
        &self.zone.1
    }

    /// Asks to be woken at this moment, or only when the clock is set. False if the clock was set
    /// just now, so that `at` may be wrong.
    #[must_use]
    pub fn arm(&self, at: Option<i64>) -> bool {
        if self.pretend.is_some() {
            return true;
        }
        let mut right = true;
        // 0 would turn the timer off, and with it the news about a set clock.
        let at = at.unwrap_or(i64::MAX).clamp(1, 253_402_300_799_000);
        let time = Itimerspec {
            it_interval: Timespec { tv_sec: 0, tv_nsec: 0 },
            it_value: Timespec { tv_sec: at / 1000, tv_nsec: at % 1000 * 1_000_000 },
        };
        let flags = TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET;
        for fd in std::iter::once(&self.awake).chain(&self.asleep) {
            match timerfd_settime(fd, flags, &time) {
                Ok(_) => {}
                Err(Errno::CANCELED) => right = false,
                Err(e) => eprintln!("omalarmd: a timer could not be set: {e}"),
            }
        }
        right
    }

    pub fn fds(&self) -> Vec<BorrowedFd<'_>> {
        [&self.awake, &self.watch].into_iter().chain(&self.asleep).map(|fd| fd.as_fd()).collect()
    }
    /// Takes what has arrived, so that waiting works again.
    pub fn drain(&self) {
        let mut bytes = [0u8; 4096];
        for fd in self.fds() {
            while rustix::io::read(fd, &mut bytes).is_ok_and(|n| n > 0) {}
        }
    }
}
