//! Telling when a folder changes, by inotify. Sleeps until something happens.

use crate::error::{Error, Res};
use crate::ids;
use crate::job::Job;
use crate::sys;
use crate::trash;
use serde_json::{json, Value};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// At most four "changed" a second.
const GAP: Duration = Duration::from_millis(250);

const GONE: u32 = libc::IN_DELETE_SELF | libc::IN_MOVE_SELF | libc::IN_UNMOUNT;
const CHANGED: u32 = libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO
    | libc::IN_CLOSE_WRITE
    | libc::IN_ATTRIB;

fn add(fd: i32, path: &Path) -> io::Result<()> {
    let c = sys::cstr(path.as_os_str())?;
    let mask = CHANGED | GONE | libc::IN_ONLYDIR;
    if unsafe { libc::inotify_add_watch(fd, c.as_ptr(), mask) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn run(job: &Job, req: &Value) -> Res<Value> {
    let id = req["dir"].as_str().unwrap_or("");
    let in_trash = id == ids::TRASH;
    let dirs: Vec<PathBuf> = if in_trash {
        // Made now, so that the first item trashed is noticed.
        let _ = trash::home_trash(true);
        trash::all_dirs()
            .into_iter()
            .map(|t| t.root.join("files"))
            .collect()
    } else {
        vec![ids::decode(id)?]
    };
    let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
    if fd < 0 {
        return Err(cannot_watch());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    for d in &dirs {
        add(fd.as_raw_fd(), d).map_err(|e| {
            // ENOSPC here means the watch limit, not the disk.
            if sys::is_errno(&e, &[libc::ENOSPC, libc::EMFILE, libc::ENOMEM]) {
                cannot_watch()
            } else {
                Error::io(&e, &ids::name_label(d))
            }
        })?;
    }

    let mut pending = false;
    let mut last: Option<Instant> = None;
    let mut gone = false;
    while !job.cancelled() {
        let wait = match (pending, last) {
            (true, Some(t)) => GAP.saturating_sub(t.elapsed()),
            (true, None) => Duration::ZERO,
            (false, _) => Duration::MAX,
        };
        if pending && wait.is_zero() {
            pending = false;
            last = Some(Instant::now());
            job.emit(&json!({"type": "changed"}));
            continue;
        }
        let ms = if pending {
            wait.as_millis() as i32 + 1
        } else {
            -1
        };
        let mut p = [
            libc::pollfd {
                fd: job.wake_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                // Nothing more to hear from a folder that is gone.
                fd: if gone { -1 } else { fd.as_raw_fd() },
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        if unsafe { libc::poll(p.as_mut_ptr(), 2, ms) } < 0 {
            let e = io::Error::last_os_error();
            if !sys::is_errno(&e, &[libc::EINTR]) {
                return Err(Error::io(&e, "watch"));
            }
            continue;
        }
        if p[1].revents == 0 {
            continue;
        }
        let mask = drain(&fd);
        if mask & GONE != 0 && !in_trash {
            gone = true;
            pending = false;
            job.emit(&json!({"type": "gone"}));
        } else if mask & (CHANGED | GONE | libc::IN_Q_OVERFLOW) != 0 {
            pending = true;
        }
    }
    Ok(json!({}))
}

fn cannot_watch() -> Error {
    Error::unsupported("The system cannot watch any more folders for changes.")
}

/// Reads all waiting events and returns their masks combined.
fn drain(fd: &OwnedFd) -> u32 {
    let mut all = 0;
    let mut buf = [0u8; 16 * 1024];
    const HEAD: usize = 16;
    loop {
        let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            return all;
        }
        let mut at = 0;
        while at + HEAD <= n as usize {
            let word = |o: usize| u32::from_ne_bytes(buf[at + o..at + o + 4].try_into().unwrap());
            all |= word(4);
            at += HEAD + word(12) as usize;
        }
    }
}
