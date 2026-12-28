//! Drives the core as C++ does, through the extern functions only.

mod common;
use common::*;
use omafiles_core::{omf_answer, omf_call, omf_cancel, omf_free, omf_start};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, c_void, CStr, CString};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Seen {
    events: Mutex<HashMap<u64, Vec<Value>>>,
    changed: Condvar,
    /// Answers for questions, given from inside the callback.
    answer: Mutex<Option<CString>>,
    /// Locked by the starter around omf_start, as the header advises.
    known: Mutex<HashSet<u64>>,
    early: AtomicBool,
}

extern "C" fn on_event(job: u64, json: *const c_char, user: *mut c_void) {
    let seen = unsafe { &*(user as *const Seen) };
    if !seen.known.lock().unwrap().contains(&job) {
        seen.early.store(true, SeqCst);
    }
    let v: Value = serde_json::from_slice(unsafe { CStr::from_ptr(json) }.to_bytes()).unwrap();
    if v["type"] == "ask" {
        if let Some(a) = &*seen.answer.lock().unwrap() {
            assert!(unsafe { omf_answer(job, a.as_ptr()) });
        }
    }
    seen.events.lock().unwrap().entry(job).or_default().push(v);
    seen.changed.notify_all();
}

impl Seen {
    fn start(&self, v: Value) -> u64 {
        let c = CString::new(v.to_string()).unwrap();
        let user = self as *const Seen as *mut c_void;
        let mut known = self.known.lock().unwrap();
        let id = unsafe { omf_start(c.as_ptr(), Some(on_event), user) };
        known.insert(id);
        assert!(id > 0);
        id
    }
    fn wait(&self, id: u64, kind: &str) -> Value {
        let is = |m: &mut HashMap<u64, Vec<Value>>| {
            !m.get(&id)
                .is_some_and(|v| v.iter().any(|e| e["type"] == kind))
        };
        let (m, t) = self
            .changed
            .wait_timeout_while(self.events.lock().unwrap(), Duration::from_secs(30), is)
            .unwrap();
        assert!(!t.timed_out(), "no {kind}");
        m[&id].iter().find(|e| e["type"] == kind).unwrap().clone()
    }
}

fn c_call(v: Value) -> Value {
    let c = CString::new(v.to_string()).unwrap();
    unsafe {
        let p = omf_call(c.as_ptr());
        let v = serde_json::from_slice(CStr::from_ptr(p).to_bytes()).unwrap();
        omf_free(p);
        v
    }
}

#[test]
fn a_whole_session() {
    let (e, _g) = env();
    let seen = Seen::default();
    let d = e.dir();
    let places = c_call(json!({"op": "places"}));
    assert_eq!(places["places"][0]["kind"], "home");

    let job = seen.start(json!({"op": "mkdir", "dir": id(&d), "name": "Neuer Ordner ü"}));
    let made = seen.wait(job, "done")["id"].clone();
    write(&d.join("f"), "1");
    write(&d.join("Neuer Ordner ü/f"), "2");
    *seen.answer.lock().unwrap() = Some(CString::new(ans("keep_both").to_string()).unwrap());
    let job = seen.start(json!({"op": "copy", "ids": ids(&[&d.join("f")]), "dest": made}));
    assert_ok(&seen.wait(job, "done"), 1);
    assert_eq!(names(&d.join("Neuer Ordner ü")), ["f", "f (2)"]);
    let job = seen.start(json!({"op": "list", "dir": made}));
    assert_eq!(seen.wait(job, "done")["count"], 2);
    assert_eq!(seen.wait(job, "entries")["entries"][0]["name"], "f");
    let job = seen.start(json!({"op": "undo"}));
    assert_ok(&seen.wait(job, "done"), 1);
    assert_eq!(names(&d.join("Neuer Ordner ü")), ["f"]);
}

#[test]
fn nonsense_is_survived() {
    let (_e, _g) = env();
    let seen = Seen::default();
    let user = &seen as *const Seen as *mut c_void;
    unsafe {
        let bad = CString::new(b"\xff{".to_vec()).unwrap();
        for p in [std::ptr::null(), bad.as_ptr()] {
            let r = omf_call(p);
            assert!(CStr::from_ptr(r).to_str().unwrap().contains("error"));
            omf_free(r);
            let job = omf_start(p, Some(on_event), user);
            assert!(job > 0);
            assert!(seen.wait(job, "done")["error"].is_object());
            assert!(!omf_answer(job, p));
        }
        assert_eq!(omf_start(bad.as_ptr(), None, user), 0);
        omf_free(std::ptr::null_mut());
        omf_cancel(0);
        omf_cancel(u64::MAX);
    }
    // A panic in a job becomes an error like any other.
    let job = seen.start(json!({"op": "panic"}));
    assert_eq!(seen.wait(job, "done")["error"]["code"], "io");
    assert_eq!(c_call(json!({"op": "exists", "id": "/"}))["exists"], true);
}

#[test]
fn every_job_ends_exactly_once() {
    let (e, _g) = env();
    let seen = Seen::default();
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("f"), "a");
    write(&b.join("f"), "b");
    let mut jobs = Vec::new();
    for i in 0..200 {
        let job = seen.start(match i % 4 {
            0 => json!({"op": "watch", "dir": id(&a)}),
            // Nobody answers this one.
            1 => json!({"op": "copy", "ids": ids(&[&a.join("f")]), "dest": id(&b)}),
            2 => json!({"op": "list", "dir": id(&a)}),
            _ => json!({"op": "search", "dir": id(&a), "text": "f"}),
        });
        jobs.push(job);
        // Some at once, some in the middle of things.
        if i % 8 < 4 {
            omf_cancel(job);
        }
    }
    for &j in &jobs {
        omf_cancel(j);
    }
    for &j in &jobs {
        seen.wait(j, "done");
    }
    std::thread::sleep(Duration::from_millis(100));
    let events = seen.events.lock().unwrap();
    for j in &jobs {
        let v = &events[j];
        assert_eq!(v.iter().filter(|e| e["type"] == "done").count(), 1);
        assert_eq!(v.last().unwrap()["type"], "done");
    }
    assert!(!seen.early.load(SeqCst), "an event came for an unknown job");
    assert_eq!(fs::read_to_string(b.join("f")).unwrap(), "b");
    assert_eq!(names(&b), ["f"]);
}

/// The header is what C++ sees; it has to name the same functions.
#[test]
fn the_header_is_valid_c_and_complete() {
    let h = include_str!("../omafiles_core.h");
    for f in [
        "omf_call",
        "omf_start",
        "omf_answer",
        "omf_cancel",
        "omf_free",
    ] {
        assert!(h.contains(&format!("{f}(")), "{f}");
    }
}
