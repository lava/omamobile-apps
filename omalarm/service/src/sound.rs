// SPDX-License-Identifier: MIT
//! Plays a loop on a player program's standard input. The gain is worked out here, sample by
//! sample, so getting louder needs no help from the sound server. A player that cannot be started,
//! ends or stops taking sound is replaced by the next way of the list, over and over.
use crate::tones::RATE;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};
use std::io::{ErrorKind, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Sound goes out in pieces this long.
const PIECE: usize = RATE as usize / 20;
/// A player that takes nothing for this long is stuck.
const STUCK: Duration = Duration::from_secs(4);
/// Once this much has been taken in real time, the player is taken to work.
const PROOF: Duration = Duration::from_millis(1500);
/// Where the ramp begins, in decibels.
const SOFTEST: f32 = -34.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// The player's name.
    Playing(String),
    /// Every way has failed. It goes on trying.
    Silent(String),
}

pub struct Playing {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Playing {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
    pub fn ended(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }
}
impl Drop for Playing {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The ways to play, best first. OMALARM_PLAYER (paths joined by `:`) replaces them, for tests.
pub fn players(sink: Option<&str>) -> Vec<Vec<String>> {
    if let Ok(list) = std::env::var("OMALARM_PLAYER") {
        return list.split(':').filter(|p| !p.is_empty()).map(|p| vec![p.to_string()]).collect();
    }
    let rate = RATE.to_string();
    // WirePlumber would otherwise give the stream the volume, mute or output it had some other time.
    let pw = ["pw-cat", "--playback", "--raw", "--format=s16", "--channels=1", "--media-role=Alarm", "--volume=1.0",
              "--properties={ state.restore-props = false, state.restore-target = false, application.name = Clock }"];
    let pa = ["pacat", "--playback", "--raw", "--format=s16le", "--channels=1", "--latency-msec=200", "--volume=65536", "--client-name=Clock",
              "--property=media.role=alarm", "--property=state.restore-props=false", "--property=state.restore-target=false"];
    let mut out = Vec::new();
    for (base, target) in [(&pw[..], "--target="), (&pa[..], "--device=")] {
        for sink in sink.map(Some).into_iter().chain([None]) {
            let mut args: Vec<String> = base.iter().map(|s| s.to_string()).collect();
            args.push(format!("--rate={rate}"));
            args.extend(sink.map(|s| format!("{target}{s}")));
            if base[0] == "pw-cat" {
                args.push("-".into());
            }
            out.push(args);
        }
    }
    out
}

pub fn gain(since: Duration, ramp: Duration) -> f32 {
    if ramp.is_zero() || since >= ramp {
        return 1.0;
    }
    10f32.powf(SOFTEST * (1.0 - since.as_secs_f32() / ramp.as_secs_f32()) / 20.0)
}

fn spawn(player: &[String]) -> std::io::Result<Child> {
    let child = Command::new(&player[0]).args(&player[1..]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    let pipe = child.stdin.as_ref().unwrap();
    fcntl_setfl(pipe, fcntl_getfl(pipe)? | OFlags::NONBLOCK)?;
    // A small pipe, so that a change of loudness is heard at once.
    let _ = rustix::pipe::fcntl_setpipe_size(pipe, 16384);
    Ok(child)
}

/// Plays until stopped, and tells `heard` how it goes. `limit` ends a sample in the sound picker.
pub fn play(sound: Vec<i16>, players: Vec<Vec<String>>, ramp: Duration, limit: Option<Duration>, heard: impl Fn(Heard) + Send + 'static) -> Playing {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = std::thread::spawn(move || {
        let begin = Instant::now();
        let over = || flag.load(Ordering::Relaxed) || limit.is_some_and(|l| begin.elapsed() >= l);
        let mut at = 0;
        while !over() {
            let mut why = String::from("There is no program to play sound.");
            for player in &players {
                match feed(player, &sound, &mut at, begin, ramp, &over, &heard) {
                    Ok(()) => return,
                    Err(e) => why = format!("{}: {e}", player[0]),
                }
            }
            heard(Heard::Silent(why));
            for _ in 0..30 {
                if over() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
    Playing { stop, thread: Some(thread) }
}

/// Ok when stopped, Err when this player is of no use (any more).
fn feed(player: &[String], sound: &[i16], at: &mut usize, begin: Instant, ramp: Duration, over: &dyn Fn() -> bool, heard: &dyn Fn(Heard)) -> Result<(), String> {
    let mut child = spawn(player).map_err(|e| e.to_string())?;
    let result = pour(&mut child, sound, at, begin, ramp, over, || heard(Heard::Playing(player[0].clone())));
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn pour(child: &mut Child, sound: &[i16], at: &mut usize, begin: Instant, ramp: Duration, over: &dyn Fn() -> bool, works: impl Fn()) -> Result<(), String> {
    let mut pipe = child.stdin.take().unwrap();
    let start = Instant::now();
    let (mut given, mut proven, mut taken) = (Duration::ZERO, false, Instant::now());
    let mut bytes = Vec::with_capacity(PIECE * 2);
    while !over() {
        // A player that swallows everything at once must not make us spin.
        if let Some(ahead) = given.checked_sub(start.elapsed() + Duration::from_millis(500)) {
            std::thread::sleep(ahead.min(Duration::from_millis(50)));
            continue;
        }
        let loud = gain(begin.elapsed(), ramp);
        bytes.clear();
        for _ in 0..PIECE {
            bytes.extend_from_slice(&((f32::from(sound[*at % sound.len()]) * loud) as i16).to_le_bytes());
            *at = (*at + 1) % sound.len();
        }
        let mut rest = &bytes[..];
        while !rest.is_empty() {
            if over() {
                return Ok(());
            }
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!("it ended ({status})"));
            }
            match pipe.write(rest) {
                Ok(n) => {
                    rest = &rest[n..];
                    taken = Instant::now();
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if taken.elapsed() > STUCK {
                        return Err("it takes no sound".into());
                    }
                    let wait = Timespec { tv_sec: 0, tv_nsec: 50_000_000 };
                    let _ = poll(&mut [PollFd::new(&pipe, PollFlags::OUT)], Some(&wait));
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        given += Duration::from_secs_f64(PIECE as f64 / f64::from(RATE));
        if !proven && given >= PROOF && start.elapsed() >= PROOF / 2 {
            proven = true;
            works();
        }
    }
    Ok(())
}
