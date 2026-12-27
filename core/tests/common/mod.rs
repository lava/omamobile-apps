//! A sandbox for the whole test process: HOME and every XDG folder are in a
//! fresh temporary folder, and OMAFILES_SANDBOX keeps the core inside it.
#![allow(dead_code)]

use omafiles_core::testing::knobs;
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

pub struct Env {
    pub root: PathBuf,
    pub home: PathBuf,
    /// A folder on another filesystem, if this machine has one.
    pub other: Option<PathBuf>,
}

static ENV: OnceLock<Env> = OnceLock::new();
static ONE: Mutex<()> = Mutex::new(());

fn mktemp(base: &str) -> Option<PathBuf> {
    let mut t = format!("{base}/omafiles-test-XXXXXX\0").into_bytes();
    let p = unsafe { libc::mkdtemp(t.as_mut_ptr().cast()) };
    if p.is_null() {
        return None;
    }
    t.pop();
    fs::canonicalize(OsStr::from_bytes(&t)).ok()
}

extern "C" fn clean() {
    if let Some(e) = ENV.get() {
        for d in e.other.iter().chain([&e.root]) {
            unlock(d);
            let _ = fs::remove_dir_all(d);
        }
    }
}

fn unlock(d: &Path) {
    if fs::symlink_metadata(d).is_ok_and(|m| m.is_dir()) {
        let _ = fs::set_permissions(d, fs::Permissions::from_mode(0o700));
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            unlock(&e.path());
        }
    }
}

/// The sandbox, and the right to be the only test using it.
pub fn env() -> (&'static Env, MutexGuard<'static, ()>) {
    let guard = ONE.lock().unwrap_or_else(|p| p.into_inner());
    // A test that failed may have left these on.
    knobs::FAIL_WITH.store(0, Ordering::SeqCst);
    knobs::PLAIN_RENAME.store(false, Ordering::SeqCst);
    *knobs::BEFORE_PUT.lock().unwrap_or_else(|p| p.into_inner()) = None;
    let e = ENV.get_or_init(|| {
        let root = mktemp("/tmp").expect("a temporary folder");
        let home = root.join("home");
        let dev = |p: &Path| fs::metadata(p).unwrap().dev();
        let other = mktemp("/dev/shm").filter(|o| {
            let differs = dev(o) != dev(&root);
            if !differs {
                let _ = fs::remove_dir(o);
            }
            differs
        });
        for (k, v) in [
            ("HOME", home.clone()),
            ("XDG_CONFIG_HOME", home.join(".config")),
            ("XDG_DATA_HOME", home.join(".local/share")),
            ("XDG_STATE_HOME", home.join(".local/state")),
            ("XDG_CACHE_HOME", home.join(".cache")),
            ("XDG_RUNTIME_DIR", root.join("run")),
            ("XDG_DATA_DIRS", root.join("share")),
            ("XDG_CONFIG_DIRS", root.join("etc")),
        ] {
            fs::create_dir_all(&v).unwrap();
            std::env::set_var(k, v);
        }
        std::env::set_var("LC_ALL", "C");
        let roots = std::env::join_paths(other.iter().chain([&root])).unwrap();
        std::env::set_var("OMAFILES_SANDBOX", roots);
        unsafe { libc::atexit(clean) };
        Env { root, home, other }
    });
    assert!(std::env::var_os("HOME").is_some_and(|h| Path::new(&h) == e.home));
    (e, guard)
}

impl Env {
    /// A new empty folder in home.
    pub fn dir(&self) -> PathBuf {
        fresh(&self.home)
    }
    /// A new empty folder on the other filesystem; says so when there is none.
    pub fn other_dir(&self) -> Option<PathBuf> {
        if self.other.is_none() {
            eprintln!("SKIPPED: /dev/shm is not another filesystem here");
        }
        self.other.as_deref().map(fresh)
    }
}

fn fresh(base: &Path) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let d = base.join(format!("t{}", N.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir(&d).unwrap();
    d
}

pub fn id(p: &Path) -> String {
    omafiles_core::ids::encode(p)
}

pub fn ids(ps: &[&Path]) -> Value {
    ps.iter().map(|p| json!(id(p))).collect()
}

pub fn write(p: &Path, s: impl AsRef<[u8]>) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}

pub fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

pub fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

pub fn chmod(p: &Path, mode: u32) {
    fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
}

/// The names in a folder, sorted, dot files included.
pub fn names(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

pub fn call(v: Value) -> Value {
    serde_json::from_str(&omafiles_core::call(&v.to_string())).unwrap()
}

/// Runs a job, giving each event to `f`; returns all of them.
pub fn run_with(v: Value, mut f: impl FnMut(u64, &Value)) -> Vec<Value> {
    let (tx, rx) = mpsc::channel::<Value>();
    let job = omafiles_core::start(&v.to_string(), move |_, e| {
        let _ = tx.send(serde_json::from_str(e).unwrap());
    });
    assert!(job > 0);
    let mut all = Vec::new();
    loop {
        let e = rx
            .recv_timeout(Duration::from_secs(60))
            .expect("the job hangs");
        f(job, &e);
        let done = e["type"] == "done";
        all.push(e);
        if done {
            break;
        }
    }
    // The sink is dropped with the job: nothing can follow "done".
    assert!(rx.recv_timeout(Duration::from_secs(5)).is_err());
    all
}

/// Runs a job that asks nothing; returns its "done".
pub fn run(v: Value) -> Value {
    run_with(v, |_, e| assert_ne!(e["type"], "ask", "{e}"))
        .pop()
        .unwrap()
}

/// Runs a job and answers its questions in turn; all must be used.
pub fn run_answering(v: Value, answers: &[Value]) -> Value {
    let mut it = answers.iter();
    let done = run_with(v, |job, e| {
        if e["type"] == "ask" {
            let a = it.next().unwrap_or_else(|| panic!("unexpected {e}"));
            assert!(omafiles_core::answer(job, &a.to_string()));
        }
    })
    .pop()
    .unwrap();
    assert_eq!(it.count(), 0, "questions were not asked");
    done
}

pub fn ans(action: &str) -> Value {
    json!({"action": action, "all": false})
}

pub fn ans_all(action: &str) -> Value {
    json!({"action": action, "all": true})
}

#[track_caller]
pub fn assert_ok(done: &Value, n: u64) {
    assert!(done.get("error").is_none(), "{done}");
    assert_eq!(done["ok"], n, "{done}");
    assert_eq!(done["failed"], json!([]), "{done}");
    assert_eq!(done["cancelled"], false, "{done}");
}

pub fn list(dir: &str, extra: Value) -> Vec<Value> {
    let mut req = json!({"op": "list", "dir": dir});
    for (k, v) in extra.as_object().unwrap() {
        req[k] = v.clone();
    }
    let all = run_with(req, |_, _| {});
    assert!(all.last().unwrap().get("error").is_none(), "{all:?}");
    let rows: Vec<Value> = all
        .iter()
        .filter(|e| e["type"] == "entries")
        .flat_map(|e| e["entries"].as_array().unwrap().clone())
        .collect();
    assert_eq!(all.last().unwrap()["count"], rows.len());
    rows
}

pub fn row_names(rows: &[Value]) -> Vec<&str> {
    rows.iter().map(|r| r["name"].as_str().unwrap()).collect()
}
