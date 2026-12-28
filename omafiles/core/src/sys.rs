//! Folder handles and the system calls made relative to them.
//!
//! Work inside a tree goes through these, so swapping a folder for a symlink
//! half-way cannot send a delete or a copy somewhere else.

#![allow(clippy::unnecessary_cast)] // stat field types differ by architecture

use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;

const DIR_FLAGS: i32 = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;

pub fn cstr(s: &OsStr) -> io::Result<CString> {
    CString::new(s.as_bytes()).map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))
}

fn check(r: i32) -> io::Result<i32> {
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(r)
    }
}

pub fn is_errno(e: &io::Error, codes: &[i32]) -> bool {
    e.raw_os_error().is_some_and(|c| codes.contains(&c))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    pub dev: u64,
    pub ino: u64,
    pub mode: u32,
    pub size: u64,
    pub mtime: i64,
    pub mtime_ns: i64,
    pub atime: i64,
    pub atime_ns: i64,
    pub uid: u32,
    pub gid: u32,
}

impl Stat {
    fn from(s: &libc::stat) -> Self {
        Stat {
            dev: s.st_dev as u64,
            ino: s.st_ino as u64,
            mode: s.st_mode as u32,
            size: s.st_size as u64,
            mtime: s.st_mtime as i64,
            mtime_ns: s.st_mtime_nsec as i64,
            atime: s.st_atime as i64,
            atime_ns: s.st_atime_nsec as i64,
            uid: s.st_uid as u32,
            gid: s.st_gid as u32,
        }
    }

    fn fmt(&self) -> u32 {
        self.mode & libc::S_IFMT as u32
    }
    pub fn is_dir(&self) -> bool {
        self.fmt() == libc::S_IFDIR as u32
    }
    pub fn is_link(&self) -> bool {
        self.fmt() == libc::S_IFLNK as u32
    }
    pub fn is_file(&self) -> bool {
        self.fmt() == libc::S_IFREG as u32
    }
    pub fn id(&self) -> (u64, u64) {
        (self.dev, self.ino)
    }
    /// The same item with the same contents, as far as can be told. Not the
    /// change time: unlinking one hard link touches that of the others.
    pub fn unchanged(&self, o: &Stat) -> bool {
        self.id() == o.id()
            && self.fmt() == o.fmt()
            && (self.is_dir()
                || (self.size, self.mtime, self.mtime_ns) == (o.size, o.mtime, o.mtime_ns))
    }

    fn times(&self) -> [libc::timespec; 2] {
        // Built by assignment: some targets have padding fields.
        let mut t: [libc::timespec; 2] = unsafe { std::mem::zeroed() };
        t[0].tv_sec = self.atime as _;
        t[0].tv_nsec = self.atime_ns as _;
        t[1].tv_sec = self.mtime as _;
        t[1].tv_nsec = self.mtime_ns as _;
        t
    }
}

pub fn fstat(fd: RawFd) -> io::Result<Stat> {
    let mut s: libc::stat = unsafe { std::mem::zeroed() };
    check(unsafe { libc::fstat(fd, &mut s) })?;
    Ok(Stat::from(&s))
}

/// Which item this is. Inode numbers are used again right after a delete, so
/// the time of birth, where the drive keeps one, is part of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ident {
    id: (u64, u64),
    born: Option<(i64, u32)>,
}

/// Details only statx gives.
#[derive(Default)]
pub struct Extra {
    pub mount_root: Option<bool>,
    pub mount_id: Option<u64>,
    pub created: Option<i64>,
    born: Option<(i64, u32)>,
}

fn statx(fd: RawFd, name: &CStr, flags: i32) -> Extra {
    const MNT_ID: u32 = 0x1000;
    const ATTR_MOUNT_ROOT: u64 = 0x2000;
    let mut x: libc::statx = unsafe { std::mem::zeroed() };
    let r = unsafe {
        libc::statx(
            fd,
            name.as_ptr(),
            flags | libc::AT_NO_AUTOMOUNT,
            libc::STATX_BTIME | MNT_ID,
            &mut x,
        )
    };
    if r != 0 {
        return Extra::default();
    }
    Extra {
        mount_root: (x.stx_attributes_mask & ATTR_MOUNT_ROOT != 0)
            .then_some(x.stx_attributes & ATTR_MOUNT_ROOT != 0),
        mount_id: (x.stx_mask & MNT_ID != 0).then_some(x.stx_mnt_id),
        created: (x.stx_mask & libc::STATX_BTIME != 0).then_some(x.stx_btime.tv_sec),
        born: (x.stx_mask & libc::STATX_BTIME != 0)
            .then_some((x.stx_btime.tv_sec, x.stx_btime.tv_nsec)),
    }
}

/// statx for a path, following links.
pub fn extra(path: &Path) -> Extra {
    cstr(path.as_os_str()).map_or_else(|_| Extra::default(), |c| statx(libc::AT_FDCWD, &c, 0))
}

/// An open folder.
pub struct Dir(OwnedFd);

impl Dir {
    /// Opens a folder the user named; links on the way are followed.
    pub fn open(path: &Path) -> io::Result<Dir> {
        let c = cstr(path.as_os_str())?;
        let fd = match check(unsafe { libc::open(c.as_ptr(), DIR_FLAGS) }) {
            // Its items can still be reached by name, it just cannot be read.
            Err(e) if is_errno(&e, &[libc::EACCES]) => {
                check(unsafe { libc::open(c.as_ptr(), DIR_FLAGS | libc::O_PATH) })?
            }
            r => r?,
        };
        Ok(Dir(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    /// Another handle on the same folder; works where it cannot be read.
    pub fn try_clone(&self) -> io::Result<Dir> {
        Ok(Dir(self.0.try_clone()?))
    }

    /// Opens a child folder, never through a link.
    pub fn open_dir(&self, name: &OsStr) -> io::Result<Dir> {
        Ok(Dir(self
            .open_at(name, DIR_FLAGS | libc::O_NOFOLLOW, 0)?
            .into()))
    }

    /// Opens a child folder; `name` itself may be a link.
    pub fn open_dir_follow(&self, name: &OsStr) -> io::Result<Dir> {
        Ok(Dir(self.open_at(name, DIR_FLAGS, 0)?.into()))
    }

    fn open_at(&self, name: &OsStr, flags: i32, mode: u32) -> io::Result<File> {
        let c = cstr(name)?;
        let fd = check(unsafe {
            libc::openat(
                self.fd(),
                c.as_ptr(),
                flags | libc::O_CLOEXEC,
                mode as libc::c_uint,
            )
        })?;
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    /// Opens a regular file for reading. Never follows a link and never
    /// blocks on a pipe.
    pub fn open_file(&self, name: &OsStr) -> io::Result<(File, Stat)> {
        let f = self.open_at(
            name,
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY,
            0,
        )?;
        let st = fstat(f.as_raw_fd())?;
        if !st.is_file() {
            return Err(io::Error::from_raw_os_error(libc::EOPNOTSUPP));
        }
        Ok((f, st))
    }

    /// Creates a file that must not exist yet.
    pub fn create_file(&self, name: &OsStr, mode: u32) -> io::Result<File> {
        self.open_at(name, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL, mode)
    }

    pub fn fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }

    pub fn stat_self(&self) -> io::Result<Stat> {
        fstat(self.fd())
    }

    fn stat_flags(&self, name: &OsStr, flags: i32) -> io::Result<Stat> {
        let c = cstr(name)?;
        let mut s: libc::stat = unsafe { std::mem::zeroed() };
        check(unsafe { libc::fstatat(self.fd(), c.as_ptr(), &mut s, flags) })?;
        Ok(Stat::from(&s))
    }

    /// The item itself, not what a link points at.
    pub fn stat(&self, name: &OsStr) -> io::Result<Stat> {
        self.stat_flags(name, libc::AT_SYMLINK_NOFOLLOW)
    }

    pub fn ident(&self, name: &OsStr) -> io::Result<Ident> {
        let id = self.stat(name)?.id();
        let born = statx(self.fd(), &cstr(name)?, libc::AT_SYMLINK_NOFOLLOW).born;
        Ok(Ident { id, born })
    }

    pub fn stat_follow(&self, name: &OsStr) -> io::Result<Stat> {
        self.stat_flags(name, 0)
    }

    /// None only when it certainly does not exist.
    pub fn try_stat(&self, name: &OsStr) -> io::Result<Option<Stat>> {
        match self.stat(name) {
            Ok(s) => Ok(Some(s)),
            Err(e) if is_errno(&e, &[libc::ENOENT]) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Whether something is mounted on `name`.
    pub fn is_mount(&self, name: &OsStr, st: &Stat) -> bool {
        let flagged = cstr(name)
            .ok()
            .and_then(|c| statx(self.fd(), &c, libc::AT_SYMLINK_NOFOLLOW).mount_root);
        flagged.unwrap_or_else(|| self.stat_self().is_ok_and(|me| me.dev != st.dev))
    }

    pub fn access(&self, name: &OsStr, mode: i32) -> io::Result<()> {
        let c = cstr(name)?;
        check(unsafe { libc::faccessat(self.fd(), c.as_ptr(), mode, libc::AT_EACCESS) }).map(|_| ())
    }

    /// Calls `f` with each name and its d_type until it returns false.
    pub fn each(&self, mut f: impl FnMut(&OsStr, u8) -> bool) -> io::Result<()> {
        // A fresh descriptor, so the read position is not shared.
        let fd = check(unsafe { libc::openat(self.fd(), c".".as_ptr(), DIR_FLAGS) })?;
        let dir = unsafe { libc::fdopendir(fd) };
        if dir.is_null() {
            let e = io::Error::last_os_error();
            unsafe { libc::close(fd) };
            return Err(e);
        }
        struct Close(*mut libc::DIR);
        impl Drop for Close {
            fn drop(&mut self) {
                unsafe { libc::closedir(self.0) };
            }
        }
        let _close = Close(dir);
        loop {
            unsafe { *libc::__errno_location() = 0 };
            let e = unsafe { libc::readdir64(dir) };
            if e.is_null() {
                let err = io::Error::last_os_error();
                return if err.raw_os_error() == Some(0) {
                    Ok(())
                } else {
                    Err(err)
                };
            }
            let (name, kind) =
                unsafe { (CStr::from_ptr((*e).d_name.as_ptr()).to_bytes(), (*e).d_type) };
            if name != b"." && name != b".." && !f(OsStr::from_bytes(name), kind) {
                return Ok(());
            }
        }
    }

    pub fn names(&self) -> io::Result<Vec<OsString>> {
        let mut v = Vec::new();
        self.each(|n, _| {
            v.push(n.to_os_string());
            true
        })?;
        Ok(v)
    }

    pub fn mkdir(&self, name: &OsStr, mode: u32) -> io::Result<()> {
        let c = cstr(name)?;
        check(unsafe { libc::mkdirat(self.fd(), c.as_ptr(), mode as libc::mode_t) }).map(|_| ())
    }

    /// Removes a file or a link (never what it points at).
    pub fn unlink(&self, name: &OsStr) -> io::Result<()> {
        let c = cstr(name)?;
        check(unsafe { libc::unlinkat(self.fd(), c.as_ptr(), 0) }).map(|_| ())
    }

    /// Removes an empty folder.
    pub fn rmdir(&self, name: &OsStr) -> io::Result<()> {
        let c = cstr(name)?;
        check(unsafe { libc::unlinkat(self.fd(), c.as_ptr(), libc::AT_REMOVEDIR) }).map(|_| ())
    }

    pub fn read_link(&self, name: &OsStr) -> io::Result<OsString> {
        let c = cstr(name)?;
        let mut buf = vec![0u8; libc::PATH_MAX as usize + 1];
        let n =
            unsafe { libc::readlinkat(self.fd(), c.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        buf.truncate(n as usize);
        Ok(OsString::from_vec(buf))
    }

    pub fn symlink(&self, target: &OsStr, name: &OsStr) -> io::Result<()> {
        let (t, c) = (cstr(target)?, cstr(name)?);
        check(unsafe { libc::symlinkat(t.as_ptr(), self.fd(), c.as_ptr()) }).map(|_| ())
    }

    pub fn set_times(&self, name: &OsStr, st: &Stat) -> io::Result<()> {
        let c = cstr(name)?;
        let t = st.times();
        check(unsafe {
            libc::utimensat(self.fd(), c.as_ptr(), t.as_ptr(), libc::AT_SYMLINK_NOFOLLOW)
        })
        .map(|_| ())
    }

    /// Flushes this folder's own names to the device.
    pub fn sync(&self) -> io::Result<()> {
        ignore_unsupported(check(unsafe { libc::fsync(self.fd()) }).map(|_| ()))
    }

    /// Flushes the whole filesystem. Ok(false) when that says nothing: FUSE
    /// answers "fine" without asking the program behind it.
    pub fn sync_fs(&self) -> io::Result<bool> {
        const FUSE_MAGIC: i64 = 0x6573_5546;
        let mut s: libc::statfs = unsafe { std::mem::zeroed() };
        check(unsafe { libc::fstatfs(self.fd(), &mut s) })?;
        if s.f_type as i64 == FUSE_MAGIC {
            return Ok(false);
        }
        match check(unsafe { libc::syncfs(self.fd()) }) {
            Ok(_) => Ok(true),
            Err(e) if is_errno(&e, UNSUPPORTED) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// (device, inode) of this folder and of each folder above it.
    pub fn ancestry(&self) -> io::Result<Vec<(u64, u64)>> {
        let mut out = vec![self.stat_self()?.id()];
        let mut cur: Dir = Dir(self
            .open_at(OsStr::new("."), libc::O_PATH | libc::O_DIRECTORY, 0)?
            .into());
        loop {
            let up = Dir(cur
                .open_at(OsStr::new(".."), libc::O_PATH | libc::O_DIRECTORY, 0)?
                .into());
            let id = up.stat_self()?.id();
            if out.last() == Some(&id) {
                return Ok(out);
            }
            out.push(id);
            cur = up;
        }
    }
}

/// EBADF: the folder could only be opened as a path, see [`Dir::open`].
const UNSUPPORTED: &[i32] = &[libc::EINVAL, libc::ENOSYS, libc::EOPNOTSUPP, libc::EBADF];

pub fn ignore_unsupported(r: io::Result<()>) -> io::Result<()> {
    match r {
        Err(e) if is_errno(&e, UNSUPPORTED) => Ok(()),
        r => r,
    }
}

fn renameat2(a: &Dir, an: &OsStr, b: &Dir, bn: &OsStr, flags: libc::c_uint) -> io::Result<()> {
    let (ac, bc) = (cstr(an)?, cstr(bn)?);
    if flags != 0 && crate::testing::plain_rename() {
        return Err(io::Error::from_raw_os_error(libc::EINVAL));
    }
    check(unsafe { libc::renameat2(a.fd(), ac.as_ptr(), b.fd(), bc.as_ptr(), flags) }).map(|_| ())
}

/// Renames; fails with EEXIST rather than replace anything.
pub fn rename_noreplace(a: &Dir, an: &OsStr, b: &Dir, bn: &OsStr) -> io::Result<()> {
    match renameat2(a, an, b, bn, libc::RENAME_NOREPLACE) {
        Err(e) if is_errno(&e, UNSUPPORTED) => rename_reserved(a, an, b, bn),
        r => r,
    }
}

/// For filesystems without RENAME_NOREPLACE (many FUSE ones): take the name
/// with an exclusive create, then rename over our own empty placeholder.
pub fn rename_reserved(a: &Dir, an: &OsStr, b: &Dir, bn: &OsStr) -> io::Result<()> {
    let exists = || io::Error::from_raw_os_error(libc::EEXIST);
    if a.stat(an)?.is_dir() {
        // A folder can only ever replace an empty folder. mkdir reserves the
        // name and the rename replaces that.
        b.mkdir(bn, 0o700)?;
        return renameat2(a, an, b, bn, 0).inspect_err(|_| {
            let _ = b.rmdir(bn);
        });
    }
    let mine = fstat(b.create_file(bn, 0o600)?.as_raw_fd())?;
    let still_mine = || {
        b.stat(bn)
            .is_ok_and(|s| s.id() == mine.id() && s.size == 0 && s.is_file())
    };
    if !still_mine() {
        return Err(exists());
    }
    renameat2(a, an, b, bn, 0).inspect_err(|_| {
        if still_mine() {
            let _ = b.unlink(bn);
        }
    })
}

/// Swaps two names atomically. Ok(false) when the filesystem cannot.
pub fn exchange(a: &Dir, an: &OsStr, b: &Dir, bn: &OsStr) -> io::Result<bool> {
    match renameat2(a, an, b, bn, libc::RENAME_EXCHANGE) {
        Ok(()) => Ok(true),
        Err(e) if is_errno(&e, UNSUPPORTED) => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn set_file_times(f: &File, st: &Stat) {
    let t = st.times();
    unsafe { libc::futimens(f.as_raw_fd(), t.as_ptr()) };
}

pub fn set_mode(fd: RawFd, mode: u32) -> io::Result<()> {
    check(unsafe { libc::fchmod(fd, mode as libc::mode_t) }).map(|_| ())
}

/// Closes a file and reports errors: network drives deliver theirs here.
pub fn close(f: File) -> io::Result<()> {
    use std::os::fd::IntoRawFd;
    match check(unsafe { libc::close(f.into_raw_fd()) }) {
        Err(e) if !is_errno(&e, &[libc::EINTR]) => Err(e),
        _ => Ok(()),
    }
}

/// Copies the `user.` extended attributes and the access lists, as far as the
/// target allows. False when an access list could not be kept: then the group
/// bits of the mode are its mask, and say nothing about the group.
pub fn copy_xattrs(from: RawFd, to: RawFd) -> bool {
    const ACL: &[u8] = b"system.posix_acl_";
    let mut list = vec![0u8; 64 * 1024];
    let n = unsafe { libc::flistxattr(from, list.as_mut_ptr().cast(), list.len()) };
    if n <= 0 {
        return true;
    }
    list.truncate(n as usize);
    let mut value = vec![0u8; 64 * 1024];
    let mut kept = true;
    let wanted = |n: &&[u8]| n.starts_with(b"user.") || n.starts_with(ACL);
    for name in list.split(|&b| b == 0).filter(wanted) {
        let Ok(c) = CString::new(name) else { continue };
        unsafe {
            let n = libc::fgetxattr(from, c.as_ptr(), value.as_mut_ptr().cast(), value.len());
            let set = n >= 0
                && libc::fsetxattr(to, c.as_ptr(), value.as_ptr().cast(), n as usize, 0) == 0;
            kept &= set || !name.starts_with(ACL);
        }
    }
    kept
}

/// (free for us, total) bytes.
pub fn space(path: &Path) -> Option<(u64, u64)> {
    let c = cstr(path.as_os_str()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let unit = s.f_frsize as u64;
    Some((s.f_bavail as u64 * unit, s.f_blocks as u64 * unit))
}

pub fn uid() -> u32 {
    unsafe { libc::getuid() }
}
