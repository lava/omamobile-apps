//! Omafiles core: all file work behind a small C ABI.
//! The specification is docs/CONTRACT.md; the header is omafiles_core.h.

mod apps;
mod error;
pub mod ids;
mod job;
mod kinds;
mod listing;
mod places;
mod prefs;
mod props;
mod search;
#[doc(hidden)]
pub mod sys;
#[doc(hidden)]
pub mod testing;
mod transfer;
mod trash;
mod tree;
mod undo;
mod util;
mod watch;

use error::{Error, Res};
use job::Job;
use serde_json::{json, Value};
use std::ffi::{c_char, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Answers a quick request.
pub fn call(request: &str) -> String {
    let reply = catch_unwind(|| {
        let v: Value = serde_json::from_str(request)
            .map_err(|_| Error::unsupported("The request could not be understood."))?;
        dispatch_call(&v)
    })
    .unwrap_or_else(|_| Err(job::internal()));
    reply.unwrap_or_else(|e| e.json()).to_string()
}

fn dispatch_call(v: &Value) -> Res<Value> {
    let id = v["id"].as_str().unwrap_or("");
    match v["op"].as_str().unwrap_or("") {
        "places" => Ok(places::places()),
        "crumbs" => places::crumbs(id),
        "parent" => places::parent(id),
        "check_name" => check_name(v),
        "exists" => {
            if id == ids::TRASH {
                return Ok(json!({"exists": true, "is_dir": true}));
            }
            let p = ids::decode(id)?;
            Ok(json!({"exists": p.symlink_metadata().is_ok(), "is_dir": p.is_dir()}))
        }
        "bookmark_add" => places::set_bookmark(id, true),
        "bookmark_remove" => places::set_bookmark(id, false),
        "apps" => apps::apps(v),
        "open" => apps::open(v),
        "prefs_get" => Ok(prefs::get()),
        "prefs_set" => prefs::set(v),
        "undo_info" => Ok(undo::info()),
        op => Err(unknown(op)),
    }
}

fn unknown(op: &str) -> Error {
    Error::unsupported(format!("The operation “{op}” is not known."))
}

fn check_name(v: &Value) -> Res<Value> {
    let text = v["name"].as_str().unwrap_or("");
    let name = transfer::valid_name(text)?;
    let dir = ids::decode(v["dir"].as_str().unwrap_or(""))?;
    match std::fs::symlink_metadata(dir.join(name)) {
        Ok(_) => Err(Error::new(
            error::Code::Exists,
            format!("“{text}” already exists."),
        )),
        Err(_) => Ok(json!({"ok": true})),
    }
}

fn dispatch_job(job: &Job, v: &Value) -> Res<Value> {
    match v["op"].as_str().unwrap_or("") {
        "list" => listing::run(job, v),
        "watch" => watch::run(job, v),
        "search" => search::run(job, v),
        "properties" => props::run(job, v),
        "copy" => transfer::run(job, v, false),
        "move" => transfer::run(job, v, true),
        "trash" => trash::run_trash(job, v),
        "restore" => trash::run_restore(job, v),
        "delete" => transfer::delete(job, v),
        "empty_trash" => trash::run_empty(job, v),
        "rename" => transfer::rename(v),
        "mkdir" => transfer::create(v, true),
        "mkfile" => transfer::create(v, false),
        "undo" => undo::run(job),
        #[cfg(debug_assertions)]
        "panic" => panic!("asked to"),
        op => Err(unknown(op)),
    }
}

/// Starts a job; the Rust side of `omf_start`.
pub fn start(request: &str, sink: impl Fn(u64, &str) + Send + 'static) -> u64 {
    job::start(request, Box::new(sink), dispatch_job)
}

pub fn answer(id: u64, json: &str) -> bool {
    job::answer(id, json)
}

pub fn cancel(id: u64) {
    job::cancel(id);
}

/// Text from C; anything unusable becomes "", which no request parses as.
///
/// # Safety
/// `p` is NULL or a NUL-terminated string.
unsafe fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    CStr::from_ptr(p).to_str().unwrap_or("").to_string()
}

pub type EventCallback = extern "C" fn(job: u64, json: *const c_char, user: *mut c_void);

/// # Safety
/// `json` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn omf_call(json: *const c_char) -> *mut c_char {
    let request = text(json);
    let reply = catch_unwind(AssertUnwindSafe(|| call(&request)));
    let reply = reply.unwrap_or_else(|_| job::internal().json().to_string());
    // JSON text never holds a NUL byte.
    CString::new(reply).unwrap_or_default().into_raw()
}

/// # Safety
/// `json` is NULL or a NUL-terminated string; `cb` may be called with `user`
/// from another thread until the "done" event has returned.
#[no_mangle]
pub unsafe extern "C" fn omf_start(
    json: *const c_char,
    cb: Option<EventCallback>,
    user: *mut c_void,
) -> u64 {
    let Some(cb) = cb else { return 0 };
    let request = text(json);
    struct User(*mut c_void);
    // The caller promises that its callback may run on another thread.
    unsafe impl Send for User {}
    let user = User(user);
    let sink = move |id: u64, event: &str| {
        let user = &user;
        if let Ok(c) = CString::new(event) {
            cb(id, c.as_ptr(), user.0);
        }
    };
    catch_unwind(AssertUnwindSafe(|| start(&request, sink))).unwrap_or(0)
}

/// # Safety
/// `json` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn omf_answer(job: u64, json: *const c_char) -> bool {
    let json = text(json);
    catch_unwind(|| answer(job, &json)).unwrap_or(false)
}

#[no_mangle]
pub extern "C" fn omf_cancel(job: u64) {
    let _ = catch_unwind(|| cancel(job));
}

/// # Safety
/// `s` is NULL or came from `omf_call`, and is not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn omf_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}
