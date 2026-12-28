// Derived from Loaf (https://github.com/m-uvex/loaf-fm), src/util.rs.
// Copyright (c) 2026 Musa Murad and Loaf contributors. MIT, see
// docs/LICENSE.loaf. Changed for Omafiles.
//! Small helpers: XDG folders, program lookup, atomic file writes, mounts.

use crate::ids;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

/// Locks even if a previous holder panicked: what is guarded here is always
/// in a usable state.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn env_path(key: &str) -> Option<PathBuf> {
    // The base directory spec says to ignore relative values.
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

pub fn home() -> PathBuf {
    let h = env_path("HOME").unwrap_or_else(|| PathBuf::from("/"));
    h.components().collect() // drops a trailing slash
}

pub fn config_home() -> PathBuf {
    env_path("XDG_CONFIG_HOME").unwrap_or_else(|| home().join(".config"))
}

pub fn data_home() -> PathBuf {
    env_path("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local/share"))
}

fn path_list(key: &str, default: &str) -> Vec<PathBuf> {
    let raw = std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.into());
    std::env::split_paths(&raw)
        .filter(|p| p.is_absolute())
        .collect()
}

/// `$XDG_DATA_HOME`, `$XDG_DATA_DIRS` and the Flatpak exports, best first.
/// The exports are added because a session started without the Flatpak
/// profile script does not have them in `XDG_DATA_DIRS`.
pub fn data_dirs() -> Vec<PathBuf> {
    let mut v = vec![data_home()];
    v.extend(path_list("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
    v.push(data_home().join("flatpak/exports/share"));
    v.push("/var/lib/flatpak/exports/share".into());
    let mut seen = HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

pub fn config_dirs() -> Vec<PathBuf> {
    let mut v = vec![config_home()];
    v.extend(path_list("XDG_CONFIG_DIRS", "/etc/xdg"));
    v
}

/// Finds a program on `$PATH`, or checks an absolute one.
pub fn which(name: &OsStr) -> Option<PathBuf> {
    let runnable = |p: &PathBuf| {
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if name.is_empty() {
        return None;
    }
    if name.as_bytes().contains(&b'/') {
        return Some(PathBuf::from(name)).filter(runnable);
    }
    path_list("PATH", "/usr/local/bin:/usr/bin:/bin")
        .into_iter()
        .map(|d| d.join(name))
        .find(runnable)
}

/// Reads a small settings file. A missing one is empty; any other failure is
/// an error, so that it is never mistaken for empty and written back so.
pub fn read_small(path: &Path) -> io::Result<Vec<u8>> {
    let f = match std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    const MAX: u64 = 8 * 1024 * 1024;
    let m = f.metadata()?;
    if !m.is_file() || m.len() > MAX {
        return Err(io::Error::from_raw_os_error(libc::EFBIG));
    }
    let mut out = Vec::new();
    f.take(MAX).read_to_end(&mut out)?;
    Ok(out)
}

/// Replaces a settings file in one step. A link (dotfile managers) is written
/// through rather than replaced.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let parent = path.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(temp_name());
    let mode = std::fs::metadata(&path).map_or(0o600, |m| m.permissions().mode() & 0o777);
    let write = || {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        std::fs::rename(&tmp, &path)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A hidden name nobody else uses, for unfinished files.
pub fn temp_name() -> OsString {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    format!(
        ".omafiles-{}-{:x}-{}.part",
        std::process::id(),
        nanos,
        SEQ.fetch_add(1, Ordering::Relaxed)
    )
    .into()
}

pub struct Mount {
    pub path: PathBuf,
    pub fstype: String,
    pub dev: u64,
}

impl Mount {
    /// Kernel interfaces and mounts that must not be poked.
    pub fn is_pseudo(&self) -> bool {
        matches!(
            self.fstype.as_str(),
            "proc"
                | "sysfs"
                | "devtmpfs"
                | "devpts"
                | "cgroup"
                | "cgroup2"
                | "securityfs"
                | "pstore"
                | "debugfs"
                | "tracefs"
                | "configfs"
                | "fusectl"
                | "mqueue"
                | "hugetlbfs"
                | "bpf"
                | "autofs"
                | "binfmt_misc"
                | "efivarfs"
                | "rpc_pipefs"
                | "nsfs"
                | "selinuxfs"
                | "fuse.portal"
                | "fuse.gvfsd-fuse"
        )
    }

    pub fn is_network(&self) -> bool {
        matches!(
            self.fstype.as_str(),
            "nfs" | "nfs4" | "cifs" | "smb3" | "9p" | "fuse.sshfs" | "fuse.rclone"
        )
    }

    /// Where removable drives are mounted.
    pub fn is_drive(&self) -> bool {
        !self.is_pseudo()
            && ["/run/media", "/media", "/mnt"]
                .iter()
                .any(|b| self.path.starts_with(b) && self.path != Path::new(b))
    }
}

pub fn mounts() -> Vec<Mount> {
    parse_mounts(&std::fs::read("/proc/self/mountinfo").unwrap_or_default())
}

fn parse_mounts(raw: &[u8]) -> Vec<Mount> {
    let mut out: Vec<Mount> = Vec::new();
    for line in raw.split(|&b| b == b'\n') {
        let f: Vec<&[u8]> = line.split(|&b| b == b' ').collect();
        let Some(sep) = f.iter().position(|p| *p == b"-") else {
            continue;
        };
        if sep < 6 || f.len() <= sep + 1 {
            continue;
        }
        let dev = std::str::from_utf8(f[2])
            .ok()
            .and_then(|s| s.split_once(':'))
            .and_then(|(a, b)| Some(libc::makedev(a.parse().ok()?, b.parse().ok()?)))
            .unwrap_or(0);
        let path = PathBuf::from(unescape_octal(f[4]));
        // A later mount on the same place hides the earlier one.
        out.retain(|m| m.path != path);
        out.push(Mount {
            path,
            fstype: String::from_utf8_lossy(f[sep + 1]).into_owned(),
            dev,
        });
    }
    out
}

/// The mount table writes a space as `\040`.
fn unescape_octal(b: &[u8]) -> OsString {
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() {
            let d = &b[i + 1..i + 4];
            if d.iter().all(|c| (b'0'..=b'7').contains(c)) {
                let v = d.iter().fold(0u32, |a, c| a * 8 + (c - b'0') as u32);
                out.push(v as u8);
                i += 4;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    OsString::from_vec(out)
}

/// Devices behind /proc, /sys and the like, which no walk should enter.
pub fn pseudo_devs() -> HashSet<u64> {
    mounts()
        .iter()
        .filter(|m| m.is_pseudo())
        .map(|m| m.dev)
        .collect()
}

/// When set, the folders this process may trash, delete and move in. Tests
/// and the dev tool set it, so that they can never reach real files or the
/// trash of a real drive. It only ever restricts.
pub fn sandbox() -> Option<Vec<PathBuf>> {
    let v = std::env::var_os("OMAFILES_SANDBOX")?;
    Some(
        std::env::split_paths(&v)
            .filter(|p| p.is_absolute() && p.parent().is_some())
            .collect(),
    )
}

/// How a folder is named to the user: `~/Music`, `/srv/data`.
pub fn folder_label(p: &Path) -> String {
    match p.strip_prefix(home()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", ids::label(rest.as_os_str())),
        Err(_) => ids::label(p.as_os_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_table() {
        let t =
            b"36 35 98:0 / /run/media/me/USB\\040STICK rw,noatime shared:1 - vfat /dev/sdb1 rw\n\
                  37 35 0:21 / /proc rw - proc proc rw\nbroken line\n";
        let m = parse_mounts(t);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].path, Path::new("/run/media/me/USB STICK"));
        assert!(m[0].is_drive() && !m[0].is_pseudo());
        assert!(m[1].is_pseudo() && !m[1].is_drive());
    }

    #[test]
    fn temp_names_differ() {
        assert_ne!(temp_name(), temp_name());
    }
}
