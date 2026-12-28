// Derived from Loaf (https://github.com/m-uvex/loaf-fm), src/trash.rs.
// Copyright (c) 2026 Musa Murad and Loaf contributors. MIT, see
// docs/LICENSE.loaf. Rewritten on folder handles for Omafiles.
//! The freedesktop.org trash, version 1.0.
//!
//! * Home trash: `$XDG_DATA_HOME/Trash`.
//! * Other filesystems: `$top/.Trash/$uid` where `.Trash` is a real, sticky
//!   folder, else `$top/.Trash-$uid`. Trashing never copies.
//! * The `.trashinfo` is reserved with O_EXCL before the item moves.

use crate::error::{Code, Error, Res};
use crate::ids::{self, label};
use crate::job::Job;
use crate::sys::{self, Dir, Stat};
use crate::transfer::{
    clip, confirmed, outermost, paths, Done, Guard, Item, Outcome, Spot, Transfer,
};
use crate::tree::{self, Progress, Totals};
use crate::{undo, util};
use serde_json::Value;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};

const INFO: &[u8] = b".trashinfo";

pub struct TrashDir {
    pub root: PathBuf,
    /// What `Path=` is relative to; None for the home trash.
    pub top: Option<PathBuf>,
    pub files: Dir,
    pub info: Dir,
}

#[derive(Clone, Debug)]
pub struct Trashed {
    pub root: PathBuf,
    /// The name inside `files`.
    pub name: OsString,
    /// Where it came from; None when there is no usable record.
    pub original: Option<PathBuf>,
    /// Unix seconds, 0 when unknown.
    pub deleted: i64,
}

impl Trashed {
    pub fn path(&self) -> PathBuf {
        self.root.join("files").join(&self.name)
    }

    pub fn label(&self) -> String {
        self.original
            .as_deref()
            .map_or_else(|| label(&self.name), ids::name_label)
    }
}

fn info_name(name: &OsStr) -> OsString {
    OsString::from_vec([name.as_bytes(), INFO].concat())
}

/// A folder of ours and not a link. On a removable drive someone else may
/// have put `files -> ~/Documents` there for "empty trash" to follow.
fn own_dir(parent: &Dir, name: &OsStr) -> io::Result<Dir> {
    let d = parent.open_dir(name)?;
    if d.stat_self()?.uid != sys::uid() {
        return Err(io::Error::from_raw_os_error(libc::EACCES));
    }
    Ok(d)
}

fn open_or_make(parent: &Dir, name: &OsStr, create: bool) -> io::Result<Dir> {
    if create {
        match parent.mkdir(name, 0o700) {
            Err(e) if !sys::is_errno(&e, &[libc::EEXIST]) => return Err(e),
            _ => {}
        }
    }
    own_dir(parent, name)
}

fn open_parts(
    dir: &Dir,
    root: PathBuf,
    top: Option<PathBuf>,
    create: bool,
) -> io::Result<TrashDir> {
    Ok(TrashDir {
        files: open_or_make(dir, OsStr::new("files"), create)?,
        info: open_or_make(dir, OsStr::new("info"), create)?,
        root,
        top,
    })
}

pub fn home_root() -> PathBuf {
    util::data_home().join("Trash")
}

pub fn home_trash(create: bool) -> io::Result<TrashDir> {
    let root = home_root();
    if create {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&root)?;
    }
    open_parts(&Dir::open(&root)?, root, None, create)
}

fn drive_trash(top: &Path, create: bool) -> io::Result<TrashDir> {
    let dir = Dir::open(top)?;
    let uid = sys::uid().to_string();
    let shared = OsStr::new(".Trash");
    let sticky = dir
        .stat(shared)
        .is_ok_and(|s| s.is_dir() && s.mode & 0o1000 != 0);
    if sticky {
        let name = OsStr::new(&uid);
        let found = dir
            .open_dir(shared)
            .and_then(|s| open_or_make(&s, name, create))
            .and_then(|mine| {
                let root = top.join(shared).join(name);
                open_parts(&mine, root, Some(top.to_path_buf()), create)
            });
        if found.is_ok() {
            return found;
        }
    }
    let name = OsString::from(format!(".Trash-{uid}"));
    let mine = open_or_make(&dir, &name, create)?;
    open_parts(&mine, top.join(name), Some(top.to_path_buf()), create)
}

/// The top folder of the drive holding `folder`, or None where no trash
/// belongs. `folder` has no links in it.
fn top_of(folder: &Path) -> Option<PathBuf> {
    if let Some(roots) = util::sandbox() {
        return roots.into_iter().find(|r| folder.starts_with(r));
    }
    let mut best: Option<util::Mount> = None;
    for m in util::mounts() {
        if folder.starts_with(&m.path)
            && best
                .as_ref()
                .is_none_or(|b| m.path.as_os_str().len() >= b.path.as_os_str().len())
        {
            best = Some(m);
        }
    }
    best.filter(|m| !m.is_pseudo()).map(|m| m.path)
}

/// Every trash that exists: home's, and one per mounted drive.
pub fn all_dirs() -> Vec<TrashDir> {
    let mut out: Vec<TrashDir> = home_trash(false).into_iter().collect();
    let tops: Vec<PathBuf> = match util::sandbox() {
        Some(roots) => roots,
        None => util::mounts()
            .into_iter()
            .filter(|m| !m.is_pseudo())
            .map(|m| m.path)
            .collect(),
    };
    let mut seen: HashSet<(u64, u64)> = out
        .iter()
        .filter_map(|t| t.files.stat_self().ok())
        .map(|s| s.id())
        .collect();
    for top in tops {
        // Both kinds may exist, if `.Trash` was made later on.
        for t in drive_trashes(&top) {
            // The same drive may be mounted twice.
            if t.files.stat_self().is_ok_and(|s| seen.insert(s.id())) {
                out.push(t);
            }
        }
    }
    out
}

fn drive_trashes(top: &Path) -> Vec<TrashDir> {
    let mut out: Vec<TrashDir> = drive_trash(top, false).into_iter().collect();
    let name = format!(".Trash-{}", sys::uid());
    let plain = top.join(&name);
    if out.first().is_some_and(|t| t.root != plain) {
        let other = Dir::open(top)
            .and_then(|d| own_dir(&d, OsStr::new(&name)))
            .and_then(|d| open_parts(&d, plain, Some(top.to_path_buf()), false));
        out.extend(other);
    }
    out
}

/// The trash a path lies in, judged by its text.
pub fn root_of(path: &Path) -> Option<PathBuf> {
    let home = home_root();
    if path.starts_with(home.join("files")) {
        return Some(home);
    }
    let mut cur = path;
    // Only drives' trashes are looked for by name, then confirmed.
    while let Some(parent) = cur.parent() {
        if cur.file_name() == Some(OsStr::new("files")) {
            let personal = format!(".Trash-{}", sys::uid());
            let uid = sys::uid().to_string();
            let named = parent.file_name() == Some(OsStr::new(&personal))
                || (parent.file_name() == Some(OsStr::new(&uid))
                    && parent.parent().and_then(Path::file_name) == Some(OsStr::new(".Trash")));
            if named && all_dirs().iter().any(|t| t.root == parent) {
                return Some(parent.to_path_buf());
            }
        }
        cur = parent;
    }
    None
}

fn local_time() -> String {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&now, &mut t) };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        t.tm_year + 1900,
        t.tm_mon + 1,
        t.tm_mday,
        t.tm_hour,
        t.tm_min,
        t.tm_sec
    )
}

fn parse_time(s: &str) -> Option<i64> {
    let b = s.trim().as_bytes();
    if b.len() < 19 {
        return None;
    }
    let n = |r: std::ops::Range<usize>| std::str::from_utf8(&b[r]).ok()?.parse::<i32>().ok();
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    t.tm_year = n(0..4)? - 1900;
    t.tm_mon = n(5..7)? - 1;
    t.tm_mday = n(8..10)?;
    t.tm_hour = n(11..13)?;
    t.tm_min = n(14..16)?;
    t.tm_sec = n(17..19)?;
    t.tm_isdst = -1;
    let v = unsafe { libc::mktime(&mut t) };
    #[allow(clippy::unnecessary_cast)] // time_t differs by target
    (v != -1).then_some(v as i64)
}

/// `Path` and `DeletionDate` of a `.trashinfo`; the first of each counts.
fn parse_info(raw: &[u8]) -> Option<(PathBuf, i64)> {
    let mut inside = false;
    let (mut path, mut date) = (None, None);
    for line in raw.split(|&b| b == b'\n') {
        let line = line.trim_ascii();
        if line.starts_with(b"[") {
            inside = line == b"[Trash Info]";
        } else if !inside {
        } else if let Some(v) = line.strip_prefix(b"Path=") {
            path.get_or_insert_with(|| PathBuf::from(ids::decode_lenient(v)));
        } else if let Some(v) = line.strip_prefix(b"DeletionDate=") {
            date.get_or_insert_with(|| {
                std::str::from_utf8(v)
                    .ok()
                    .and_then(parse_time)
                    .unwrap_or(0)
            });
        }
    }
    path.filter(|p| p.file_name().is_some() && !p.as_os_str().as_bytes().contains(&0))
        .map(|p| (p, date.unwrap_or(0)))
}

impl TrashDir {
    fn read(&self, name: &OsStr) -> Trashed {
        let mut raw = Vec::new();
        if let Ok((f, _)) = self.info.open_file(&info_name(name)) {
            let _ = f.take(64 * 1024).read_to_end(&mut raw);
        }
        let (original, deleted) = match parse_info(&raw) {
            Some((p, when)) => (self.resolve(p), when),
            None => (None, 0),
        };
        Trashed {
            root: self.root.clone(),
            name: name.to_os_string(),
            original,
            deleted,
        }
    }

    /// A record may only lead back to its own drive, and never climbs.
    fn resolve(&self, p: PathBuf) -> Option<PathBuf> {
        if p.components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        {
            return None;
        }
        match (&self.top, p.is_absolute()) {
            (None, true) => Some(p),
            (None, false) => None,
            (Some(top), false) => Some(top.join(p)),
            (Some(top), true) => p.starts_with(top).then_some(p),
        }
    }

    /// Moves an item in, recorded as coming from `real`. `Err(EXDEV)` when it
    /// is on another filesystem.
    fn take(&self, item: &Item, real: &Path) -> io::Result<Trashed> {
        let shown = match &self.top {
            Some(top) => real.strip_prefix(top).unwrap_or(real),
            None => real,
        };
        let body = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            ids::encode(shown),
            local_time()
        );
        let called = real.file_name().unwrap_or(&item.name).as_bytes();
        for n in 1..100_000u32 {
            // Leaves room for ".trashinfo", which makes the name longer.
            let base = OsStr::from_bytes(clip(called, 255 - INFO.len() - 8));
            let name = crate::transfer::numbered(base, n);
            let info = info_name(&name);
            if self.files.try_stat(&name)?.is_some() {
                continue;
            }
            let mut f = match self.info.create_file(&info, 0o600) {
                Ok(f) => f,
                Err(e) if sys::is_errno(&e, &[libc::EEXIST]) => continue,
                Err(e) => return Err(e),
            };
            let moved = f
                .write_all(body.as_bytes())
                .and_then(|_| sys::rename_noreplace(&item.dir, &item.name, &self.files, &name));
            match moved {
                Ok(()) => return Ok(self.read(&name)),
                Err(e) => {
                    let _ = self.info.unlink(&info);
                    if !sys::is_errno(&e, &[libc::EEXIST, libc::ENOTEMPTY]) {
                        return Err(e);
                    }
                }
            }
        }
        Err(io::Error::from_raw_os_error(libc::EEXIST))
    }
}

/// Moves one item to the trash of its own drive.
pub fn trash_one(guard: &Guard, path: &Path) -> Res<Trashed> {
    let item = Item::open(path)?;
    let st = item.stat()?;
    guard.check(&item, &st, true)?;
    let shown = label(&item.name);
    let fail = |e: io::Error| Error::io(&e, &shown);
    let folder = std::fs::canonicalize(path.parent().unwrap_or(Path::new("/"))).map_err(fail)?;
    let real = folder.join(&item.name);
    if root_of(path).is_some() || root_of(&real).is_some() {
        return Err(Error::unsupported(format!(
            "“{shown}” is in the trash already."
        )));
    }
    store(&item, &st, &real)
}

/// Keeps an item that was just replaced. It now has a name of our making, but
/// is recorded as what it was: `was`, in a folder of the same drive.
pub fn keep_replaced(dir: &Dir, name: &OsStr, was: &Path) -> Res<Trashed> {
    let fail = |e: io::Error| Error::io(&e, &ids::name_label(was));
    let folder = was.parent().unwrap_or(Path::new("/"));
    let real = std::fs::canonicalize(folder)
        .map_err(fail)?
        .join(was.file_name().unwrap_or_default());
    let item = Item {
        dir: dir.try_clone().map_err(fail)?,
        name: name.to_os_string(),
        path: was.with_file_name(name),
    };
    let st = item.stat()?;
    store(&item, &st, &real)
}

fn store(item: &Item, st: &Stat, real: &Path) -> Res<Trashed> {
    let shown = ids::name_label(real);
    let fail = |e: io::Error| Error::io(&e, &shown);
    if let Ok(t) = home_trash(true) {
        if t.files.stat_self().is_ok_and(|s| s.dev == st.dev) {
            match t.take(item, real) {
                Err(e) if sys::is_errno(&e, &[libc::EXDEV]) => {}
                r => return r.map_err(fail),
            }
        }
    }
    let no_trash = || {
        Error::unsupported(format!(
            "“{shown}” is on a drive without a trash; it can only be deleted for good."
        ))
    };
    let top = top_of(real.parent().unwrap_or(Path::new("/"))).ok_or_else(no_trash)?;
    let t = drive_trash(&top, true).map_err(|e| {
        if sys::is_errno(&e, &[libc::EROFS, libc::ENOSPC]) {
            fail(e)
        } else {
            no_trash()
        }
    })?;
    match t.take(item, real) {
        Err(e) if sys::is_errno(&e, &[libc::EXDEV]) => Err(no_trash()),
        r => r.map_err(fail),
    }
}

/// Drops the record of an item that has left the trash.
pub fn forget(root: &Path, name: &OsStr) {
    if let Some(t) = all_dirs().into_iter().find(|t| t.root == root) {
        if matches!(t.files.try_stat(name), Ok(None)) {
            let _ = t.info.unlink(&info_name(name));
        }
    }
}

/// Whether the item is still in the trash. The trash may have been emptied
/// and the name used again.
pub fn still_there(item: &Trashed) -> Res<()> {
    if find(&item.path()).is_some_and(|n| n.original == item.original && n.deleted == item.deleted)
    {
        return Ok(());
    }
    Err(Error::new(
        Code::NotFound,
        format!("“{}” is no longer in the trash.", item.label()),
    ))
}

/// Everything in every trash. Items without a record are listed too, or they
/// would take up space without anyone seeing them.
pub fn list() -> Vec<Trashed> {
    let mut out = Vec::new();
    for t in all_dirs() {
        for name in t.files.names().unwrap_or_default() {
            out.push(t.read(&name));
        }
    }
    out
}

/// The trash item a path names, if it is a direct child of a trash.
pub fn find(path: &Path) -> Option<Trashed> {
    let root = root_of(path)?;
    if path.parent() != Some(&root.join("files")) {
        return None;
    }
    let t = all_dirs().into_iter().find(|t| t.root == root)?;
    Some(t.read(path.file_name()?))
}

pub fn run_trash(job: &Job, req: &Value) -> Res<Value> {
    let paths = outermost(paths(req)?);
    let guard = Guard::new();
    let mut progress = Progress::new(job);
    progress.total.1 = paths.len() as u64;
    let mut out = Outcome::default();
    let mut items = Vec::new();
    for p in &paths {
        let name = p.file_name().unwrap_or(OsStr::new("/"));
        let r = progress
            .add(0, 0, name)
            .and_then(|_| trash_one(&guard, p))
            .map(|t| items.push(t));
        progress.done.1 += 1;
        if !out.note(name, r.map(|_| true)) {
            break;
        }
    }
    out.undoable = undo::trashed(items);
    Ok(out.json())
}

/// Puts one item back. Its folder is made again if it is gone.
pub fn restore_one(t: &mut Transfer, item: &Trashed) -> Res<Done> {
    let shown = item.label();
    let to = item
        .original
        .as_deref()
        .ok_or_else(|| Error::unsupported(format!("It is not known where “{shown}” came from.")))?;
    let fail = |e: io::Error| Error::io(&e, &shown);
    let (Some(folder), Some(name)) = (to.parent(), to.file_name()) else {
        return Err(Error::unsupported("This item cannot be restored."));
    };
    let trash = all_dirs()
        .into_iter()
        .find(|d| d.root == item.root)
        .ok_or_else(|| Error::new(Code::NotFound, "This trash is no longer there."))?;
    let src = Item {
        dir: trash.files,
        name: item.name.clone(),
        path: item.path(),
    };
    src.stat()?;
    stays_inside(folder, trash.top.as_deref())?;
    std::fs::create_dir_all(folder).map_err(fail)?;
    // Again: now all of it exists.
    stays_inside(folder, trash.top.as_deref())?;
    let dir = Dir::open(folder).map_err(fail)?;
    let one = Totals {
        files: 1,
        ..Totals::default()
    };
    let r = t.run_top(
        &src,
        Spot {
            dir: &dir,
            name,
            path: to,
        },
        one,
    );
    // Partly merged or skipped items are still there and keep their record.
    if matches!(src.dir.try_stat(&src.name), Ok(None)) {
        let _ = trash.info.unlink(&info_name(&src.name));
    }
    r
}

/// Links on a foreign drive must not lead a restore off that drive.
fn stays_inside(folder: &Path, top: Option<&Path>) -> Res<()> {
    let existing = folder
        .ancestors()
        .find_map(|a| std::fs::canonicalize(a).ok())
        .unwrap_or_else(|| "/".into());
    crate::transfer::in_sandbox(&existing)?;
    let Some(top) = top else { return Ok(()) };
    if existing.starts_with(std::fs::canonicalize(top).unwrap_or_else(|_| top.into())) {
        Ok(())
    } else {
        Err(Error::unsupported(
            "The record of this item leads off its drive, so it was not restored.",
        ))
    }
}

pub fn run_restore(job: &Job, req: &Value) -> Res<Value> {
    let paths = paths(req)?;
    let guard = Guard::new();
    let mut t = Transfer::new(job, &guard, true, true);
    t.progress.total.1 = paths.len() as u64;
    for p in &paths {
        let Some(item) = find(p) else {
            let name = p.file_name().unwrap_or(OsStr::new("/"));
            t.out.fail(
                name,
                Error::new(
                    Code::NotFound,
                    format!("“{}” is not in the trash.", label(name)),
                ),
            );
            continue;
        };
        let name = OsString::from(item.label());
        let failures = t.out.failed.len();
        let r = match restore_one(&mut t, &item) {
            Ok(Done::Placed) => Ok(true),
            Ok(Done::Skipped) => Ok(false),
            Ok(Done::Merged(true)) if t.out.failed.len() == failures => Ok(true),
            Ok(Done::Merged(_)) => continue,
            Err(e) => Err(e),
        };
        if !t.out.note(&name, r) {
            break;
        }
    }
    let placed = std::mem::take(&mut t.placed);
    t.out.undoable = undo::made("Restore", placed);
    Ok(t.out.json())
}

pub fn run_empty(job: &Job, req: &Value) -> Res<Value> {
    confirmed(req)?;
    let mut progress = Progress::new(job);
    let mut out = Outcome::default();
    let dirs = all_dirs();
    // What is there now is what the user agreed to.
    let mut items = Vec::new();
    for t in &dirs {
        for name in t.files.names().unwrap_or_default() {
            let Ok(ident) = t.files.ident(&name) else {
                continue;
            };
            let size = match tree::measure(&t.files, &name, &HashSet::new(), &mut |_| job.check()) {
                Ok(s) => s,
                Err(e) => {
                    out.note(&name, Err(e));
                    return Ok(out.json());
                }
            };
            progress.total.0 += size.bytes;
            progress.total.1 += size.files;
            items.push((t, name, ident, size.mount));
        }
    }
    for (t, name, ident, mount) in items {
        // Reported first: that can take a while, and the check is about now.
        if let Err(e) = progress.add(0, 0, &name) {
            out.note(&name, Err(e));
            return Ok(out.json());
        }
        // Restored meanwhile, and perhaps something else trashed by that name.
        match t.files.ident(&name) {
            Ok(now) if now == ident => {}
            Ok(_) => {
                let e = "was put into the trash meanwhile and is still there.";
                out.fail(
                    &name,
                    Error::new(Code::Io, format!("“{}” {e}", label(&name))),
                );
                continue;
            }
            Err(_) => continue,
        }
        let r = if mount {
            Err(tree::mounted(&name))
        } else {
            tree::remove(&t.files, &name, true, &mut |b, f, n| progress.add(b, f, n))
        };
        // The record goes last, so what could not be deleted can be restored.
        if r.is_ok() {
            let _ = t.info.unlink(&info_name(&name));
        }
        if !out.note(&name, r.map(|_| true)) {
            return Ok(out.json());
        }
    }
    // Records whose item is long gone. Fresh ones may belong to a program
    // that is about to move its item in.
    let old = unsafe { libc::time(std::ptr::null_mut()) } - 3600;
    for t in &dirs {
        for info in t.info.names().unwrap_or_default() {
            let Some(name) = info.as_bytes().strip_suffix(INFO) else {
                continue;
            };
            let gone = matches!(t.files.try_stat(OsStr::from_bytes(name)), Ok(None));
            #[allow(clippy::unnecessary_cast)] // time_t differs by target
            if gone && t.info.stat(&info).is_ok_and(|s| s.mtime < old as i64) {
                let _ = t.info.unlink(&info);
            }
        }
    }
    Ok(out.json())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_files() {
        let (p, t) = parse_info(
            b"junk\nPath=/no\n[Trash Info]\nPath=/a%20b/%FF\nPath=/second\nDeletionDate=2024-02-03T04:05:06\n[X]\nPath=/no\n",
        )
        .unwrap();
        assert_eq!(p.as_os_str().as_bytes(), b"/a b/\xff");
        assert!(t > 1_700_000_000);
        assert!(parse_info(b"").is_none());
        assert!(parse_info(b"[Trash Info]\nPath=\n").is_none());
        assert_eq!(
            parse_info(b"[Trash Info]\nPath=/x\nDeletionDate=??")
                .unwrap()
                .1,
            0
        );
        // Multi-byte text where digits belong must not cut a character.
        assert!(parse_time("ääääääääääääääää").is_none());
    }
}
