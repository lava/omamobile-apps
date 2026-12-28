// SPDX-License-Identifier: MIT
//! Omagallery core: finds the photos, and passes file work on to the file
//! manager's core. The specification is docs/CONTRACT.md; the header is
//! omagallery_core.h.

#[doc(hidden)]
pub mod date;
mod library;
mod share;

use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Our own app in the lists of apps.
const SELF: &str = "org.omamobile.Gallery";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn home_dir(key: &str, below: &str) -> PathBuf {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(below))
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map_or_else(|| "/".into(), |p| p.components().collect())
}

fn failure(message: &str) -> Value {
    json!({"error": {"code": "unsupported", "message": message}})
}

/// Answers a quick request.
pub fn call(request: &str) -> String {
    let answer = || -> String {
        let Ok(v) = serde_json::from_str::<Value>(request) else {
            return failure("The request could not be understood.").to_string();
        };
        match v["op"].as_str().unwrap_or("") {
            "look" => library::look(&v),
            "can_share" => json!({"possible": share::possible()}).to_string(),
            "share" => share::share(&v).unwrap_or_else(|e| failure(&e)).to_string(),
            "apps" => apps(request).to_string(),
            "play" => play(&v).to_string(),
            "open" | "undo_info" => omafiles_core::call(request),
            _ => failure("This operation is not known.").to_string(),
        }
    };
    catch_unwind(AssertUnwindSafe(answer))
        .unwrap_or_else(|_| failure("Something went wrong inside the gallery.").to_string())
}

fn is_self(app: &Value) -> bool {
    app["id"].as_str().map(|s| s.trim_end_matches(".desktop")) == Some(SELF)
}

/// The apps for a file, without this one.
fn apps(request: &str) -> Value {
    let mut v: Value = serde_json::from_str(&omafiles_core::call(request)).unwrap_or_default();
    if let Some(list) = v["apps"].as_array_mut() {
        list.retain(|a| !is_self(a));
    }
    if v["default"]
        .as_str()
        .map(|s| s.trim_end_matches(".desktop"))
        == Some(SELF)
    {
        v["default"] = v["apps"][0]["id"].clone();
    }
    v
}

/// Opens a file in its default app; if that is us, in the next best one.
fn play(v: &Value) -> Value {
    let found = apps(&json!({"op": "apps", "id": v["id"]}).to_string());
    if found["error"].is_object() {
        return found;
    }
    match found["default"].as_str() {
        Some(app) => {
            let reply =
                omafiles_core::call(&json!({"op": "open", "id": v["id"], "app": app}).to_string());
            serde_json::from_str(&reply).unwrap_or_default()
        }
        None => failure("No app is installed that opens this file."),
    }
}

// ---- Jobs ------------------------------------------------------------------

type Sink = Box<dyn Fn(u64, &str) + Send>;

/// The library job, seen from outside: it can be cancelled and poked.
struct Handle {
    cancel: AtomicBool,
    /// An eventfd that becomes readable on either.
    wake: OwnedFd,
}

impl Handle {
    fn new() -> std::io::Result<Handle> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Handle {
            cancel: AtomicBool::new(false),
            wake: unsafe { OwnedFd::from_raw_fd(fd) },
        })
    }
    fn ring(&self) {
        let one = 1u64;
        unsafe { libc::write(self.wake.as_raw_fd(), (&one as *const u64).cast(), 8) };
    }
}

struct Running {
    id: u64,
    handle: Arc<Handle>,
    sink: Sink,
}

impl library::Host for Running {
    fn cancelled(&self) -> bool {
        self.handle.cancel.load(Ordering::SeqCst)
    }
    fn wake_fd(&self) -> RawFd {
        self.handle.wake.as_raw_fd()
    }
    fn heard(&self) {
        let mut n = 0u64;
        unsafe { libc::read(self.wake_fd(), (&mut n as *mut u64).cast(), 8) };
    }
    fn emit(&self, event: &str) {
        (self.sink)(self.id, event);
    }
}

/// The file manager's core counts its jobs from 1; ours are up here.
const OURS: u64 = 1 << 62;
static NEXT: AtomicU64 = AtomicU64::new(OURS);
static JOBS: Mutex<Option<HashMap<u64, Arc<Handle>>>> = Mutex::new(None);

fn forget(id: u64) {
    if let Some(m) = lock(&JOBS).as_mut() {
        m.remove(&id);
    }
}

/// Starts a job; the Rust side of `omg_start`.
pub fn start(request: &str, sink: impl Fn(u64, &str) + Send + 'static) -> u64 {
    let v: Value = serde_json::from_str(request).unwrap_or_default();
    let op = v["op"].as_str().unwrap_or("");
    if op == "trash" || op == "undo" {
        // All that the gallery ever does to a file. Nothing else is passed on.
        return omafiles_core::start(request, sink);
    }
    let library = op == "library";
    let Ok(handle) = Handle::new() else { return 0 };
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let handle = Arc::new(handle);
    lock(&JOBS)
        .get_or_insert_with(HashMap::new)
        .insert(id, handle.clone());
    let running = Running {
        id,
        handle,
        sink: Box::new(sink),
    };
    let worker = move || {
        let ended = catch_unwind(AssertUnwindSafe(|| {
            if library {
                library::run(&running);
                json!({})
            } else {
                failure("This operation is not known.")
            }
        }));
        let mut done =
            ended.unwrap_or_else(|_| failure("Something went wrong inside the gallery."));
        done["type"] = json!("done");
        forget(id);
        (running.sink)(id, &done.to_string());
    };
    let spawned = std::thread::Builder::new()
        .name("omg-library".into())
        .stack_size(4 << 20)
        .spawn(worker);
    if spawned.is_err() {
        forget(id);
        return 0;
    }
    id
}

fn handle(id: u64) -> Option<Arc<Handle>> {
    lock(&JOBS).as_ref()?.get(&id).cloned()
}

pub fn cancel(id: u64) {
    if id < OURS {
        omafiles_core::cancel(id);
    } else if let Some(h) = handle(id) {
        h.cancel.store(true, Ordering::SeqCst);
        h.ring();
    }
}

/// Makes the library look again now.
pub fn poke(id: u64) {
    if let Some(h) = handle(id) {
        h.ring();
    }
}

// ---- The C ABI -------------------------------------------------------------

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
pub unsafe extern "C" fn omg_call(json: *const c_char) -> *mut c_char {
    // JSON text never holds a NUL byte.
    CString::new(call(&text(json)))
        .unwrap_or_default()
        .into_raw()
}

/// # Safety
/// `json` is NULL or a NUL-terminated string; `cb` may be called with `user`
/// from another thread until the "done" event has returned.
#[no_mangle]
pub unsafe extern "C" fn omg_start(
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

#[no_mangle]
pub extern "C" fn omg_poke(job: u64) {
    let _ = catch_unwind(|| poke(job));
}

#[no_mangle]
pub extern "C" fn omg_cancel(job: u64) {
    let _ = catch_unwind(|| cancel(job));
}

/// # Safety
/// `s` is NULL or came from `omg_call`, and is not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn omg_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}
