// Derived from Loaf (https://github.com/m-uvex/loaf-fm), src/fsops.rs.
// Copyright (c) 2026 Musa Murad and Loaf contributors. MIT, see
// docs/LICENSE.loaf. Rewritten on folder handles for Omafiles.
//! Measuring, copying and deleting whole trees. No links are followed.

use crate::error::{Code, Error, Res};
use crate::ids::label;
use crate::job::Job;
use crate::sys::{self, Dir, Stat};
use crate::testing;
use serde_json::json;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

/// Two handles per level are open while copying; past this a tree is refused
/// rather than run out of handles half-way.
const MAX_DEPTH: usize = 200;

fn too_deep(name: &OsStr) -> Error {
    Error::unsupported(format!(
        "“{}” is nested too deeply to be handled.",
        label(name)
    ))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub bytes: u64,
    pub files: u64,
    /// Folders inside, not the item itself.
    pub folders: u64,
    /// Another filesystem is mounted somewhere inside.
    pub mount: bool,
    /// Holds a folder that cannot be emptied by us.
    pub locked: bool,
    /// Something inside could not be looked at.
    pub unreadable: bool,
}

/// Adds up a tree. What cannot be read is flagged, not an error. Folders on
/// the devices in `skip` are counted but not entered.
pub fn measure(
    dir: &Dir,
    name: &OsStr,
    skip: &HashSet<u64>,
    step: &mut dyn FnMut(&Totals) -> Res<()>,
) -> Res<Totals> {
    fn walk(
        dir: &Dir,
        name: &OsStr,
        skip: &HashSet<u64>,
        depth: usize,
        t: &mut Totals,
        step: &mut dyn FnMut(&Totals) -> Res<()>,
    ) -> Res<()> {
        step(t)?;
        let Ok(st) = dir.stat(name) else {
            t.unreadable = true;
            return Ok(());
        };
        if !st.is_dir() {
            t.files += 1;
            t.bytes += if st.is_file() { st.size } else { 0 };
            return Ok(());
        }
        if depth > 0 {
            t.folders += 1;
            t.mount |= dir.is_mount(name, &st);
        }
        if skip.contains(&st.dev) || depth >= MAX_DEPTH {
            t.unreadable = true;
            return Ok(());
        }
        let Ok((sub, names)) = dir
            .open_dir(name)
            .and_then(|d| d.names().map(|names| (d, names)))
        else {
            t.unreadable = true;
            return Ok(());
        };
        if !names.is_empty() && dir.access(name, libc::W_OK | libc::X_OK).is_err() {
            t.locked = true;
        }
        for n in names {
            walk(&sub, &n, skip, depth + 1, t, step)?;
        }
        Ok(())
    }
    let mut t = Totals::default();
    walk(dir, name, skip, 0, &mut t, step)?;
    Ok(t)
}

/// Counts work done and reports it, at most ten times a second.
pub struct Progress<'a> {
    pub job: &'a Job,
    pub total: (u64, u64),
    pub done: (u64, u64),
    last: Option<Instant>,
}

impl<'a> Progress<'a> {
    pub fn new(job: &'a Job) -> Self {
        Progress {
            job,
            total: (0, 0),
            done: (0, 0),
            last: None,
        }
    }

    /// Adds work, reports it if due, and stops a cancelled job.
    pub fn add(&mut self, bytes: u64, files: u64, name: &OsStr) -> Res<()> {
        self.done.0 += bytes;
        self.done.1 += files;
        if self
            .last
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(100))
        {
            self.last = Some(Instant::now());
            // The tree may have grown since it was measured.
            self.job.emit(&json!({
                "type": "progress",
                "bytes": self.done.0,
                "total_bytes": self.total.0.max(self.done.0),
                "files": self.done.1,
                "total_files": self.total.1.max(self.done.1),
                "name": label(name),
            }));
        }
        self.job.check()
    }
}

/// What was copied, so that a move deletes exactly that and nothing newer.
pub struct Node {
    name: OsString,
    st: Stat,
    kids: Vec<Node>,
}

fn copy_data(from: &mut File, to: &mut File, adv: &mut dyn FnMut(u64) -> Res<()>) -> Res<u64> {
    const CHUNK: usize = 2 * 1024 * 1024;
    let fail = |e: io::Error| Error::io(&e, "");
    let mut copied = 0u64;
    let mut buf = Vec::new();
    let mut by_range = true;
    loop {
        adv(0)?;
        testing::copy_fault(copied).map_err(fail)?;
        let n = if by_range {
            let n = unsafe {
                libc::copy_file_range(
                    from.as_raw_fd(),
                    std::ptr::null_mut(),
                    to.as_raw_fd(),
                    std::ptr::null_mut(),
                    CHUNK,
                    0,
                )
            };
            if n <= 0 {
                // Not possible here, a real error, or the end. Some
                // filesystems say 0 too early, so let read() decide.
                let e = io::Error::last_os_error();
                if n < 0 && sys::is_errno(&e, &[libc::ENOSPC, libc::EDQUOT, libc::EIO, libc::EFBIG])
                {
                    return Err(fail(e));
                }
                by_range = false;
                // After a ranged copy only the end is left to confirm.
                buf.resize(if copied == 0 { 512 * 1024 } else { 64 * 1024 }, 0);
                continue;
            }
            n as usize
        } else {
            match from.read(&mut buf) {
                Ok(0) => return Ok(copied),
                Ok(n) => {
                    to.write_all(&buf[..n]).map_err(fail)?;
                    n
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(fail(e)),
            }
        };
        copied += n as u64;
        adv(n as u64)?;
    }
}

/// Copies `name` to the new name `to`. On failure whatever was made is left
/// for the caller, who removes the whole unfinished copy.
///
/// `strict` is for moves: anything that cannot be copied faithfully fails.
/// Otherwise sockets, pipes and devices are left out. Those, and files whose
/// copy cannot be relied on, are listed in `remarks`.
pub fn copy(
    from: &Dir,
    name: &OsStr,
    into: &Dir,
    to: &OsStr,
    strict: bool,
    progress: &mut Progress,
    remarks: &mut Vec<(OsString, Error)>,
) -> Res<Node> {
    copy_level(from, name, into, to, strict, progress, remarks, 0)
}

#[allow(clippy::too_many_arguments)]
fn copy_level(
    from: &Dir,
    name: &OsStr,
    into: &Dir,
    to: &OsStr,
    strict: bool,
    progress: &mut Progress,
    remarks: &mut Vec<(OsString, Error)>,
    depth: usize,
) -> Res<Node> {
    let shown = label(name);
    let read = |e: io::Error| Error::io(&e, &shown);
    let made = |e: io::Error| Error::create(&e, &shown);
    progress.add(0, 0, name)?;
    let st = from.stat(name).map_err(read)?;
    let mut node = Node {
        name: name.to_os_string(),
        st,
        kids: Vec::new(),
    };
    if st.is_dir() {
        if depth >= MAX_DEPTH {
            return Err(too_deep(name));
        }
        let src = from.open_dir(name).map_err(read)?;
        let names = src.names().map_err(read)?;
        into.mkdir(to, 0o700).map_err(made)?;
        let dst = into.open_dir(to).map_err(made)?;
        for n in names {
            // Only a strict copy's nodes are used, and that leaves nothing out.
            let kid = copy_level(&src, &n, &dst, &n, strict, progress, remarks, depth + 1)?;
            node.kids.push(kid);
        }
        let acl = sys::copy_xattrs(src.fd(), dst.fd());
        // Last, or a read-only folder could not have been filled. Drives
        // without permissions refuse this, which loses nothing.
        let _ = sys::set_mode(dst.fd(), st.mode & if acl { 0o1777 } else { 0o1707 });
        let _ = into.set_times(to, &st);
    } else if st.is_link() {
        let target = from.read_link(name).map_err(read)?;
        into.symlink(&target, to).map_err(|e| {
            if sys::is_errno(&e, &[libc::EPERM, libc::EOPNOTSUPP]) {
                Error::unsupported(format!("The link “{shown}” cannot be kept on this drive."))
            } else {
                made(e)
            }
        })?;
        let _ = into.set_times(to, &st);
        progress.add(0, 1, name)?;
    } else if st.is_file() {
        let (mut src, before) = from.open_file(name).map_err(read)?;
        let mut dst = into.create_file(to, 0o600).map_err(made)?;
        let copied =
            copy_data(&mut src, &mut dst, &mut |n| progress.add(n, 0, name)).map_err(|mut e| {
                e.message = e.message.replace("“”", &format!("“{shown}”"));
                e
            })?;
        let after = sys::fstat(src.as_raw_fd()).map_err(read)?;
        // A log that grows meanwhile is fine to copy, but not to delete.
        if copied < before.size.min(after.size) || (strict && !before.unchanged(&after)) {
            return Err(Error::new(
                Code::Io,
                format!("“{shown}” was being changed by another program."),
            ));
        }
        if !before.unchanged(&after) && after.size <= before.size {
            remarks.push((
                name.to_os_string(),
                Error::new(
                    Code::Io,
                    format!(
                        "“{shown}” was being changed while it was copied; the copy may be damaged."
                    ),
                ),
            ));
        }
        node.st = after;
        let acl = sys::copy_xattrs(src.as_raw_fd(), dst.as_raw_fd());
        // Without setuid and setgid: the copy is ours, not the owner's.
        let _ = sys::set_mode(dst.as_raw_fd(), st.mode & if acl { 0o777 } else { 0o707 });
        sys::set_file_times(&dst, &after);
        sys::close(dst).map_err(made)?;
        progress.add(0, 1, name)?;
    } else {
        if strict || depth == 0 {
            return Err(Error::unsupported(format!(
                "“{shown}” is not a regular file and cannot be copied."
            )));
        }
        remarks.push((
            name.to_os_string(),
            Error::unsupported(format!("“{shown}” is not a regular file and was left out.")),
        ));
        progress.add(0, 1, name)?;
    }
    Ok(node)
}

/// Makes sure a finished copy is on the device and reports write errors that
/// only show up then.
pub fn sync(dir: &Dir, name: &OsStr) -> Res<()> {
    match dir.sync_fs() {
        Ok(true) => Ok(()),
        Ok(false) => sync_item(dir, name),
        Err(e) => Err(Error::io(&e, &label(name))),
    }
}

/// The same for this one item only, file by file.
pub fn sync_item(dir: &Dir, name: &OsStr) -> Res<()> {
    fn walk(dir: &Dir, name: &OsStr) -> io::Result<()> {
        let st = dir.stat(name)?;
        if st.is_dir() {
            // A read-only or unreadable copy cannot be opened again.
            let sub = match dir.open_dir(name) {
                Err(e) if sys::is_errno(&e, &[libc::EACCES]) => return Ok(()),
                r => r?,
            };
            for n in sub.names()? {
                walk(&sub, &n)?;
            }
            sub.sync()
        } else if st.is_file() {
            match dir.open_file(name) {
                Err(e) if sys::is_errno(&e, &[libc::EACCES]) => Ok(()),
                r => sys::ignore_unsupported(r?.0.sync_all()),
            }
        } else {
            Ok(())
        }
    }
    walk(dir, name).map_err(|e| Error::io(&e, &label(name)))
}

/// Deletes what `copy` recorded, and only where it is still the same. New or
/// changed files stay, and so do the folders around them.
pub fn remove_copied(dir: &Dir, node: &Node) -> Res<()> {
    let shown = label(&node.name);
    let fail = |e: io::Error| Error::io(&e, &shown);
    let st = dir.stat(&node.name).map_err(fail)?;
    if !st.unchanged(&node.st) {
        return Err(Error::new(
            Code::Io,
            format!("“{shown}” was changed meanwhile, so the original was kept."),
        ));
    }
    if !st.is_dir() {
        return dir.unlink(&node.name).map_err(fail);
    }
    let sub = dir.open_dir(&node.name).map_err(fail)?;
    let mut first = None;
    for kid in &node.kids {
        if let Err(e) = remove_copied(&sub, kid) {
            first.get_or_insert(e);
        }
    }
    match first {
        Some(e) => Err(e),
        None => dir.rmdir(&node.name).map_err(fail),
    }
}

/// Deletes a tree for good. `force` unlocks our own read-only folders, for
/// the trash and for unfinished copies. `step` runs before each removal.
pub fn remove(
    dir: &Dir,
    name: &OsStr,
    force: bool,
    step: &mut dyn FnMut(u64, u64, &OsStr) -> Res<()>,
) -> Res<()> {
    remove_level(dir, name, force, step, 0)
}

fn remove_level(
    dir: &Dir,
    name: &OsStr,
    force: bool,
    step: &mut dyn FnMut(u64, u64, &OsStr) -> Res<()>,
    depth: usize,
) -> Res<()> {
    let shown = label(name);
    let fail = |e: io::Error| Error::io(&e, &shown);
    let st = dir.stat(name).map_err(fail)?;
    if !st.is_dir() {
        step(st.size, 1, name)?;
        return dir.unlink(name).map_err(fail);
    }
    step(0, 0, name)?;
    if dir.is_mount(name, &st) {
        return Err(mounted(name));
    }
    if depth >= MAX_DEPTH {
        return Err(too_deep(name));
    }
    let sub = match dir.open_dir(name) {
        Ok(d) => d,
        Err(e) if force && sys::is_errno(&e, &[libc::EACCES]) => {
            unlock(dir, name, &st).map_err(fail)?;
            dir.open_dir(name).map_err(fail)?
        }
        Err(e) => return Err(fail(e)),
    };
    if force && st.mode & 0o300 != 0o300 {
        let _ = sys::set_mode(sub.fd(), (st.mode & 0o777) | 0o700);
    }
    let mut first = None;
    for n in sub.names().map_err(fail)? {
        match remove_level(&sub, &n, force, step, depth + 1) {
            Err(e) if e.code == Code::Cancelled => return Err(e),
            Err(e) => {
                first.get_or_insert(e);
            }
            Ok(()) => {}
        }
    }
    match first {
        Some(e) => Err(e),
        None => dir.rmdir(name).map_err(fail),
    }
}

/// Makes a folder of ours readable, without ever following a link: only an
/// O_PATH handle can be had on it, so go through /proc.
fn unlock(dir: &Dir, name: &OsStr, seen: &Stat) -> io::Result<()> {
    let c = sys::cstr(name)?;
    let fd = unsafe {
        libc::openat(
            dir.fd(),
            c.as_ptr(),
            libc::O_PATH | libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let handle = unsafe { <File as std::os::fd::FromRawFd>::from_raw_fd(fd) };
    if sys::fstat(fd)?.id() != seen.id() {
        return Err(io::Error::from_raw_os_error(libc::EACCES));
    }
    let path = format!("/proc/self/fd/{}", handle.as_raw_fd());
    std::fs::set_permissions(
        path,
        <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700),
    )
}

pub fn mounted(name: &OsStr) -> Error {
    Error::unsupported(format!("“{}” is or contains a mounted drive.", label(name)))
}
