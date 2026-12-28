// SPDX-License-Identifier: MIT
//! The photos: found below the Pictures and Videos folders, remembered in a
//! cache file, and looked for again whenever something there changes.
//!
//! Every look lists all folders and asks for each file's size and time, which
//! is cheap. Only files that are new or changed are opened, for their date.

use crate::{date, home, home_dir};
use omafiles_core::ids;
use omafiles_core::sys::{self, Dir};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::io::{self, Read, Write as _};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Deeper folders are not looked into, and no more files than this are shown.
const DEEPEST: usize = 32;
const MOST: usize = 200_000;
const CACHE_VERSION: u64 = 1;
const CACHE_LIMIT: u64 = 128 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image,
    Video,
}

/// By name only: what the viewer then accepts depends on the contents.
pub fn kind_of(name: &OsStr) -> Option<Kind> {
    let bytes = name.as_bytes();
    let dot = bytes.iter().rposition(|&b| b == b'.')?;
    if dot == 0 {
        return None;
    }
    match bytes[dot + 1..].to_ascii_lowercase().as_slice() {
        b"jpg" | b"jpeg" | b"jpe" | b"png" | b"webp" | b"gif" | b"bmp" | b"tif" | b"tiff"
        | b"heic" | b"heif" | b"avif" | b"jxl" => Some(Kind::Image),
        b"mp4" | b"m4v" | b"mov" | b"mkv" | b"webm" | b"3gp" | b"avi" | b"ogv" | b"mpg"
        | b"mpeg" => Some(Kind::Video),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Taken {
    /// Not looked at yet.
    Unread,
    /// The file has no date of its own.
    Unknown,
    At(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Shot {
    name: OsString,
    size: u64,
    mtime: i64,
    mtime_ns: i64,
    ino: u64,
    taken: Taken,
}

impl Shot {
    fn same_file(&self, o: &Shot) -> bool {
        (self.ino, self.size, self.mtime, self.mtime_ns) == (o.ino, o.size, o.mtime, o.mtime_ns)
    }
    /// The date to sort by, and whether the picture itself says so.
    fn when(&self) -> (i64, bool) {
        match self.taken {
            Taken::At(t) => (t, true),
            _ => (date::wall_clock(self.mtime), false),
        }
    }
}

/// Shots by folder, each folder sorted by name.
type Folders = BTreeMap<PathBuf, Vec<Shot>>;

/// What the job that owns the library lets it do and hear.
pub trait Host {
    fn cancelled(&self) -> bool;
    /// Becomes readable on a cancel or a poke.
    fn wake_fd(&self) -> RawFd;
    /// Resets the wake-up.
    fn heard(&self);
    fn emit(&self, event: &str);
}

pub fn roots() -> Vec<(PathBuf, String)> {
    let reply = omafiles_core::call(r#"{"op":"places"}"#);
    let reply: Value = serde_json::from_str(&reply).unwrap_or(Value::Null);
    let places = reply["places"].as_array().cloned().unwrap_or_default();
    ["pictures", "videos"]
        .iter()
        .filter_map(|kind| places.iter().find(|p| p["kind"] == *kind))
        .filter_map(|p| {
            let path = ids::decode(p["id"].as_str()?).ok()?;
            Some((path, p["label"].as_str()?.to_string()))
        })
        .collect()
}

// ---- Looking ---------------------------------------------------------------

struct Walk<'a> {
    old: &'a Folders,
    new: Folders,
    seen: HashSet<(u64, u64)>,
    count: usize,
    watch: Option<&'a OwnedFd>,
    host: &'a dyn Host,
}

const WATCHED: u32 = libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO
    | libc::IN_CLOSE_WRITE
    | libc::IN_DELETE_SELF
    | libc::IN_MOVE_SELF
    | libc::IN_ONLYDIR;

impl Walk<'_> {
    /// Whatever cannot be read, or is gone by the time we get to it, is left out.
    fn visit(&mut self, dir: &Dir, path: &Path, depth: usize) {
        if self.host.cancelled() || depth > DEEPEST {
            return;
        }
        match dir.stat_self() {
            // Seen already: one root lies in the other, or a mount goes in circles.
            Ok(st) if self.seen.insert(st.id()) => {}
            _ => return,
        }
        if let Some(watch) = self.watch {
            // Before listing, so that nothing slips between the two. It may
            // fail when there are too many; `poke` then still finds changes.
            if let Ok(c) = std::ffi::CString::new(format!("/proc/self/fd/{}", dir.fd())) {
                unsafe { libc::inotify_add_watch(watch.as_raw_fd(), c.as_ptr(), WATCHED) };
            }
        }
        let mut names = Vec::new();
        if dir
            .each(|name, kind| {
                names.push((name.to_os_string(), kind));
                true
            })
            .is_err()
            || names.iter().any(|(n, _)| n == ".nomedia")
        {
            return;
        }
        names.sort_unstable();
        let known = self.old.get(path).map(Vec::as_slice).unwrap_or_default();
        let mut shots = Vec::new();
        let mut below = Vec::new();
        for (name, kind) in names {
            if name.as_bytes().starts_with(b".") {
                continue;
            }
            let media = kind_of(&name);
            let maybe_folder = kind == libc::DT_DIR || kind == libc::DT_UNKNOWN;
            let maybe_file = kind == libc::DT_REG || kind == libc::DT_UNKNOWN;
            if !(maybe_folder || maybe_file && media.is_some()) {
                continue; // links too: they could lead anywhere
            }
            if kind == libc::DT_DIR {
                below.push(name);
                continue;
            }
            let Ok(st) = dir.stat(&name) else { continue };
            if st.is_dir() {
                below.push(name);
            } else if st.is_file() && media.is_some() && st.size > 0 && self.count < MOST {
                let mut shot = Shot {
                    name,
                    size: st.size,
                    mtime: st.mtime,
                    mtime_ns: st.mtime_ns,
                    ino: st.ino,
                    taken: match media {
                        Some(Kind::Image) => Taken::Unread,
                        _ => Taken::Unknown,
                    },
                };
                if let Ok(i) = known.binary_search_by(|k| k.name.cmp(&shot.name)) {
                    if known[i].same_file(&shot) {
                        shot.taken = known[i].taken;
                    }
                }
                shots.push(shot);
                self.count += 1;
            }
        }
        if !shots.is_empty() {
            self.new.insert(path.to_path_buf(), shots);
        }
        for name in below {
            if let Ok(d) = dir.open_dir(&name) {
                self.visit(&d, &path.join(&name), depth + 1);
            }
        }
    }
}

fn walk(
    roots: &[(PathBuf, String)],
    old: &Folders,
    watch: Option<&OwnedFd>,
    host: &dyn Host,
) -> Folders {
    let mut w = Walk {
        old,
        new: Folders::new(),
        seen: HashSet::new(),
        count: 0,
        watch,
        host,
    };
    for (root, _) in roots {
        if let Ok(d) = Dir::open(root) {
            w.visit(&d, root, 0);
        }
    }
    w.new
}

/// Reads the dates of the files not looked at yet, newest first. Calls `show`
/// now and then so that something is there to see meanwhile.
fn read_dates(all: &mut Folders, host: &dyn Host, mut show: impl FnMut(&Folders, usize)) {
    let mut waiting: Vec<(i64, PathBuf, usize)> = all
        .iter()
        .flat_map(|(p, shots)| {
            shots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.taken == Taken::Unread)
                .map(move |(i, s)| (s.mtime, p.clone(), i))
        })
        .collect();
    waiting.sort_unstable_by(|a, b| b.cmp(a));
    let total = waiting.len();
    let mut next = Instant::now() + Duration::from_millis(250);
    let mut dir: Option<(PathBuf, io::Result<Dir>)> = None;
    for (done, (_, path, i)) in waiting.into_iter().enumerate() {
        if host.cancelled() {
            return;
        }
        if dir.as_ref().is_none_or(|(p, _)| *p != path) {
            dir = Some((path.clone(), Dir::open(&path)));
        }
        let Some(shot) = all.get_mut(&path).and_then(|s| s.get_mut(i)) else {
            continue;
        };
        let found = match &dir {
            Some((_, Ok(d))) => d.open_file(&shot.name).ok(),
            _ => None,
        };
        // A crash in the parser costs one picture its date and no more.
        shot.taken = found
            .and_then(|(f, _)| std::panic::catch_unwind(|| date::taken(f)).ok().flatten())
            .map_or(Taken::Unknown, Taken::At);
        if Instant::now() >= next {
            show(all, total - done - 1);
            next = Instant::now() + Duration::from_millis(1000);
        }
    }
}

// ---- Telling ---------------------------------------------------------------

/// The whole library as one event, newest first (docs/CONTRACT.md, "items").
/// Names are ids and so need no escaping.
fn describe(all: &Folders, roots: &[(PathBuf, String)], waiting: usize, complete: bool) -> String {
    let mut order: Vec<(i64, &Shot, usize, bool)> = Vec::new();
    let mut folders = Vec::new();
    for (n, (path, shots)) in all.iter().enumerate() {
        let label = roots
            .iter()
            .find(|(r, _)| r == path)
            .map_or_else(|| ids::name_label(path), |(_, l)| l.clone());
        folders.push(json!({"id": ids::encode(path), "label": label, "where": place(path)}));
        for s in shots.iter().filter(|s| s.taken != Taken::Unread) {
            let (when, own) = s.when();
            order.push((when, s, n, own));
        }
    }
    order.sort_unstable_by(|a, b| (b.0, &b.1.name, b.2).cmp(&(a.0, &a.1.name, a.2)));
    let mut out = String::with_capacity(order.len() * 72 + 256);
    let _ = write!(
        out,
        r#"{{"type":"items","complete":{complete},"waiting":{waiting},"roots":{},"folders":{},"items":["#,
        roots.len(),
        Value::from(folders)
    );
    for (n, (when, s, folder, own)) in order.into_iter().enumerate() {
        let video = kind_of(&s.name) == Some(Kind::Video);
        let _ = write!(
            out,
            r#"{}[{folder},"{}",{when},{},{},{},{}]"#,
            if n == 0 { "" } else { "," },
            ids::encode_bytes(s.name.as_bytes()),
            s.mtime,
            s.size,
            video as u8,
            own as u8
        );
    }
    out.push_str("]}");
    out
}

/// How a folder is named to the user: `~/Pictures/Trips`.
fn place(p: &Path) -> String {
    match p.strip_prefix(home()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.to_string_lossy()),
        Err(_) => p.to_string_lossy().into_owned(),
    }
}

/// Files from outside the library, in the same form.
pub fn look(req: &Value) -> String {
    let mut all = Folders::new();
    for id in req["ids"].as_array().into_iter().flatten() {
        let Ok(path) = ids::decode(id.as_str().unwrap_or("")) else {
            continue;
        };
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            continue;
        };
        // The user named this one, so a link is followed.
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(&path);
        let Ok(file) = file else { continue };
        let Ok(st) = sys::fstat(file.as_raw_fd()) else {
            continue;
        };
        if !st.is_file() {
            continue;
        }
        all.entry(folder.to_path_buf()).or_default().push(Shot {
            name: name.to_os_string(),
            size: st.size,
            mtime: st.mtime,
            mtime_ns: st.mtime_ns,
            ino: st.ino,
            taken: date::taken(file).map_or(Taken::Unknown, Taken::At),
        });
    }
    describe(&all, &roots(), 0, true)
}

// ---- The cache -------------------------------------------------------------

fn cache_file() -> PathBuf {
    home_dir("XDG_CACHE_HOME", ".cache").join("omagallery/index.json")
}

/// Anything unexpected in it makes it empty: it can always be made again.
fn load() -> Folders {
    let read = || -> Option<Folders> {
        let f = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(cache_file())
            .ok()?;
        if !f.metadata().ok()?.is_file() {
            return None;
        }
        let mut raw = Vec::new();
        f.take(CACHE_LIMIT).read_to_end(&mut raw).ok()?;
        let v: Value = serde_json::from_slice(&raw).ok()?;
        if v["version"] != json!(CACHE_VERSION) {
            return None;
        }
        let mut out = Folders::new();
        for folder in v["folders"].as_array()? {
            let path = ids::decode(folder[0].as_str()?).ok()?;
            let mut shots = Vec::new();
            for s in folder[1].as_array()? {
                let name = ids::decode_lenient(s[0].as_str()?.as_bytes());
                kind_of(&name).filter(|_| !name.as_bytes().contains(&b'/'))?;
                shots.push(Shot {
                    name,
                    size: s[1].as_u64()?,
                    mtime: s[2].as_i64()?,
                    mtime_ns: s[3].as_i64()?,
                    ino: s[4].as_u64()?,
                    taken: s[5].as_i64().map_or(Taken::Unknown, Taken::At),
                });
            }
            shots.sort_unstable_by(|a, b| a.name.cmp(&b.name));
            out.insert(path, shots);
        }
        Some(out)
    };
    read().unwrap_or_default()
}

fn save(all: &Folders) -> io::Result<()> {
    let mut out = format!(r#"{{"version":{CACHE_VERSION},"folders":["#);
    for (n, (path, shots)) in all.iter().enumerate() {
        let _ = write!(
            out,
            r#"{}["{}",["#,
            if n == 0 { "" } else { "," },
            ids::encode(path)
        );
        let mut first = true;
        for s in shots {
            let taken = match s.taken {
                Taken::Unread => continue,
                Taken::Unknown => "null".to_string(),
                Taken::At(t) => t.to_string(),
            };
            let _ = write!(
                out,
                r#"{}["{}",{},{},{},{},{taken}]"#,
                if first { "" } else { "," },
                ids::encode_bytes(s.name.as_bytes()),
                s.size,
                s.mtime,
                s.mtime_ns,
                s.ino
            );
            first = false;
        }
        out.push_str("]]");
    }
    out.push_str("]}\n");
    let file = cache_file();
    let dir = file.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("index.{}.part", std::process::id()));
    let write = || {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .custom_flags(libc::O_NOFOLLOW)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(out.as_bytes())?;
        std::fs::rename(&tmp, &file)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

// ---- The job ---------------------------------------------------------------

/// Tells of the library and of every change to it, until cancelled.
pub fn run(host: &dyn Host) {
    let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
    let watch = (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) });

    let mut places = roots();
    let mut all = load();
    all.retain(|p, _| places.iter().any(|(r, _)| p.starts_with(r)));
    // Something to look at while the folders are read.
    if !all.is_empty() {
        host.emit(&describe(&all, &places, 0, false));
    }
    let mut first = true;
    let mut unsaved = false;
    while !host.cancelled() {
        let began = Instant::now();
        if let Some(w) = &watch {
            drain(w); // what is known by now is found by this look
        }
        let now = roots();
        let mut new = walk(&now, &all, watch.as_ref(), host);
        let walked = began.elapsed();
        if host.cancelled() {
            break;
        }
        if first || new != all || now != places {
            read_dates(&mut new, host, |part, waiting| {
                host.emit(&describe(part, &now, waiting, false));
            });
            unsaved |= new != all;
            all = new;
            places = now;
            if host.cancelled() {
                break;
            }
            host.emit(&describe(&all, &places, 0, true));
            first = false;
        }
        // A folder that is being filled must not keep us looking all the time.
        let rest = (walked * 4).clamp(Duration::from_millis(150), Duration::from_secs(5));
        wait(host, watch.as_ref(), rest, &mut || {
            if std::mem::take(&mut unsaved) {
                let _ = save(&all);
            }
        });
    }
    if unsaved {
        let _ = save(&all);
    }
}

/// Sleeps until something changes and then, unless poked, `rest` longer.
fn wait(host: &dyn Host, watch: Option<&OwnedFd>, rest: Duration, idle: &mut dyn FnMut()) {
    let mut until: Option<Instant> = None;
    let mut quiet = false;
    while !host.cancelled() {
        let ms = match until {
            Some(t) => match t.saturating_duration_since(Instant::now()) {
                Duration::ZERO => return,
                d => d.as_millis() as i32 + 1,
            },
            None if quiet => -1,
            None => 2000,
        };
        let pollfd = |fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let mut p = [
            pollfd(host.wake_fd()),
            // Once a change is known, the others can wait for the look itself.
            pollfd(
                watch
                    .filter(|_| until.is_none())
                    .map_or(-1, |w| w.as_raw_fd()),
            ),
        ];
        let n = unsafe { libc::poll(p.as_mut_ptr(), 2, ms) };
        if n == 0 && until.is_none() {
            quiet = true;
            idle();
        }
        if p[0].revents != 0 {
            host.heard();
            return;
        }
        if p[1].revents != 0 && watch.is_some_and(drain) {
            until = Some(Instant::now() + rest);
        }
    }
}

/// Reads all waiting events. True if one of them can matter here.
fn drain(fd: &OwnedFd) -> bool {
    const HEAD: usize = 16;
    let mut buf = [0u8; 16 * 1024];
    let mut matters = false;
    loop {
        let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            return matters;
        }
        let mut at = 0;
        while at + HEAD <= n as usize {
            let word = |o: usize| {
                u32::from_ne_bytes([
                    buf[at + o],
                    buf[at + o + 1],
                    buf[at + o + 2],
                    buf[at + o + 3],
                ])
            };
            let (mask, len) = (word(4), word(12) as usize);
            let name = buf.get(at + HEAD..at + HEAD + len).unwrap_or_default();
            let name = name.split(|&b| b == 0).next().unwrap_or_default();
            let folder = mask & libc::IN_ISDIR != 0;
            matters |= mask & libc::IN_IGNORED == 0
                && (name.is_empty()
                    || folder
                    || name == b".nomedia"
                    || (!name.starts_with(b".") && kind_of(OsStr::from_bytes(name)).is_some()));
            at += HEAD + len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        let k = |s: &str| kind_of(OsStr::new(s));
        assert_eq!(k("a.JPG"), Some(Kind::Image));
        assert_eq!(k("a.b.webm"), Some(Kind::Video));
        for no in ["a.svg", "a.pdf", "jpg", ".jpg", "a.", "a.jpg.part", ""] {
            assert_eq!(k(no), None, "{no}");
        }
        assert_eq!(
            kind_of(OsStr::from_bytes(b"\xff\xfe.png")),
            Some(Kind::Image)
        );
    }
}
