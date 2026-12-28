//! Jobs: one worker thread each, with cancelling and questions.

use crate::error::{Error, Res};
use crate::util::lock;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub type Sink = Box<dyn Fn(u64, &str) + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Replace,
    KeepBoth,
    Skip,
    Merge,
    Cancel,
}

#[derive(Default)]
struct Ask {
    /// Some(can_merge) while a question is open.
    open: Option<bool>,
    answer: Option<(Action, bool)>,
}

pub struct Job {
    pub id: u64,
    cancel: AtomicBool,
    ask: Mutex<Ask>,
    answered: Condvar,
    /// An eventfd that becomes readable on cancel, for poll().
    wake: OwnedFd,
    sink: Mutex<Sink>,
}

static JOBS: Mutex<Option<HashMap<u64, Arc<Job>>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

impl Job {
    fn new(id: u64, sink: Sink) -> io::Result<Job> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Job {
            id,
            cancel: AtomicBool::new(false),
            ask: Mutex::default(),
            answered: Condvar::new(),
            wake: unsafe { OwnedFd::from_raw_fd(fd) },
            sink: Mutex::new(sink),
        })
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn check(&self) -> Res<()> {
        if self.cancelled() {
            Err(Error::cancelled())
        } else {
            Ok(())
        }
    }

    pub fn wake_fd(&self) -> RawFd {
        self.wake.as_raw_fd()
    }

    /// Sends an event. Only the job's own thread does this, so the lock is
    /// never contended and a callback may answer or cancel right away.
    pub fn emit(&self, event: &Value) {
        (lock(&self.sink))(self.id, &event.to_string());
    }

    /// Asks the user and waits. Cancelling the job ends the wait.
    pub fn ask(&self, event: &Value, can_merge: bool) -> Res<(Action, bool)> {
        {
            let mut a = lock(&self.ask);
            a.open = Some(can_merge);
            a.answer = None;
        }
        // No lock is held here: the answer may come from inside the callback.
        self.emit(event);
        let mut a = lock(&self.ask);
        loop {
            if self.cancelled() {
                a.open = None;
                return Err(Error::cancelled());
            }
            if let Some(answer) = a.answer.take() {
                a.open = None;
                return Ok(answer);
            }
            a = self.answered.wait(a).unwrap_or_else(|p| p.into_inner());
        }
    }

    fn do_cancel(&self) {
        // Taking the lock means the flag cannot be set between the check and
        // the wait in `ask`, which would lose the wake-up.
        let guard = lock(&self.ask);
        self.cancel.store(true, Ordering::SeqCst);
        drop(guard);
        self.answered.notify_all();
        let one = 1u64;
        unsafe { libc::write(self.wake.as_raw_fd(), (&one as *const u64).cast(), 8) };
    }

    fn do_answer(&self, v: &Value) -> bool {
        let action = match v["action"].as_str() {
            Some("replace") => Action::Replace,
            Some("keep_both") => Action::KeepBoth,
            Some("skip") => Action::Skip,
            Some("merge") => Action::Merge,
            Some("cancel") => Action::Cancel,
            _ => return false,
        };
        let mut a = lock(&self.ask);
        match a.open {
            Some(can_merge) if a.answer.is_none() && (action != Action::Merge || can_merge) => {
                a.answer = Some((action, v["all"].as_bool().unwrap_or(false)));
            }
            _ => return false,
        }
        drop(a);
        self.answered.notify_all();
        true
    }
}

fn find(id: u64) -> Option<Arc<Job>> {
    lock(&JOBS).as_ref()?.get(&id).cloned()
}

pub fn answer(id: u64, json: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return false;
    };
    find(id).is_some_and(|j| j.do_answer(&v))
}

pub fn cancel(id: u64) {
    if let Some(j) = find(id) {
        j.do_cancel();
    }
}

/// Runs a request; the value becomes the "done" event.
pub type Runner = fn(&Job, &Value) -> Res<Value>;

struct Gate(Mutex<bool>, Condvar);

/// Starts a job. Returns 0 only when the system refuses a thread.
pub fn start(request: &str, sink: Sink, run: Runner) -> u64 {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let Ok(job) = Job::new(id, sink) else {
        return 0;
    };
    let job = Arc::new(job);
    lock(&JOBS)
        .get_or_insert_with(HashMap::new)
        .insert(id, job.clone());
    let gate = Arc::new(Gate(Mutex::new(false), Condvar::new()));
    let request = serde_json::from_str::<Value>(request);
    let worker = {
        let gate = gate.clone();
        move || {
            let mut open = lock(&gate.0);
            while !*open {
                open = gate.1.wait(open).unwrap_or_else(|p| p.into_inner());
            }
            drop(open);
            // The starter still has a few instructions to go before it is
            // back in its caller. See the header for the full guarantee.
            std::thread::sleep(Duration::from_millis(1));
            let result = catch_unwind(AssertUnwindSafe(|| match &request {
                Ok(v) => run(&job, v),
                Err(_) => Err(Error::unsupported("The request could not be understood.")),
            }))
            .unwrap_or_else(|_| Err(internal()));
            let mut done = match result {
                Ok(v) => v,
                Err(e) => e.json(),
            };
            done["type"] = json!("done");
            if let Some(m) = lock(&JOBS).as_mut() {
                m.remove(&id);
            }
            job.emit(&done);
        }
    };
    let spawned = std::thread::Builder::new()
        .name(format!("omf-job-{id}"))
        // Room for the deepest tree the recursion limit allows.
        .stack_size(8 * 1024 * 1024)
        .spawn(worker);
    if spawned.is_err() {
        if let Some(m) = lock(&JOBS).as_mut() {
            m.remove(&id);
        }
        return 0;
    }
    *lock(&gate.0) = true;
    gate.1.notify_all();
    id
}

pub fn internal() -> Error {
    Error::new(
        crate::error::Code::Io,
        "Something went wrong inside the file manager.",
    )
}
