// Derived from Loaf (https://github.com/m-uvex/loaf-fm), src/fsops.rs and
// src/transfer.rs. Copyright (c) 2026 Musa Murad and Loaf contributors. MIT,
// see docs/LICENSE.loaf. Rewritten on folder handles for Omafiles.
//! Copying and moving with questions, and everything built on that.

use crate::error::{Code, Error, Res};
use crate::ids::{self, label};
use crate::job::{Action, Job};
use crate::sys::{self, Dir, Ident, Stat};
use crate::testing;
use crate::trash::{self, Trashed};
use crate::tree::{self, Progress, Totals};
use crate::{undo, util};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// The outcome of a job over several items.
#[derive(Default)]
pub struct Outcome {
    pub ok: u64,
    pub skipped: u64,
    pub failed: Vec<(String, Error)>,
    pub cancelled: bool,
    pub undoable: bool,
}

impl Outcome {
    pub fn fail(&mut self, name: &OsStr, e: Error) {
        self.failed.push((label(name), e));
    }

    /// Notes the result of one item; false when the job should stop.
    pub fn note(&mut self, name: &OsStr, r: Res<bool>) -> bool {
        match r {
            Ok(true) => self.ok += 1,
            Ok(false) => self.skipped += 1,
            Err(e) if e.code == Code::Cancelled => {
                self.cancelled = true;
                return false;
            }
            Err(e) => self.fail(name, e),
        }
        true
    }

    pub fn json(&self) -> Value {
        let failed: Vec<Value> = self
            .failed
            .iter()
            .map(|(name, e)| json!({"name": name, "code": e.code.as_str(), "message": e.message}))
            .collect();
        json!({
            "ok": self.ok,
            "skipped": self.skipped,
            "failed": failed,
            "cancelled": self.cancelled,
            "undoable": self.undoable,
        })
    }
}

/// An item as the user named it: its folder (opened) and its own name.
pub struct Item {
    pub dir: Dir,
    pub name: OsString,
    pub path: PathBuf,
}

impl Item {
    pub fn open(path: &Path) -> Res<Item> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(protected("/"));
        };
        let dir = Dir::open(parent).map_err(|e| Error::io(&e, &ids::name_label(path)))?;
        Ok(Item {
            dir,
            name: name.to_os_string(),
            path: path.to_path_buf(),
        })
    }

    pub fn stat(&self) -> Res<Stat> {
        self.dir
            .stat(&self.name)
            .map_err(|e| Error::io(&e, &label(&self.name)))
    }
}

fn protected(what: &str) -> Error {
    Error::unsupported(format!(
        "“{what}” is needed by the system and is left alone."
    ))
}

/// Whether changes in `folder` are allowed; see [`util::sandbox`].
pub fn in_sandbox(folder: &Path) -> Res<()> {
    let Some(roots) = util::sandbox() else {
        return Ok(());
    };
    match std::fs::canonicalize(folder) {
        Ok(real) if roots.iter().any(|r| real.starts_with(r)) => Ok(()),
        _ => Err(Error::unsupported(format!(
            "“{}” is outside the test folder.",
            ids::name_label(folder)
        ))),
    }
}

/// Folders no operation may take away.
pub struct Guard {
    home: Vec<(u64, u64)>,
    chain: HashSet<(u64, u64)>,
}

impl Guard {
    pub fn new() -> Guard {
        let ancestry = |p: &Path| Dir::open(p).and_then(|d| d.ancestry()).unwrap_or_default();
        let home = ancestry(&util::home());
        let mut chain: HashSet<_> = home.iter().copied().collect();
        for t in trash::all_dirs() {
            for d in [&t.files, &t.info] {
                chain.extend(d.ancestry().unwrap_or_default());
            }
        }
        Guard {
            home: home.into_iter().take(1).collect(),
            chain,
        }
    }

    /// Refuses `/`, home and mount points; when the item would `leave` its
    /// place also everything that contains home or the trash.
    pub fn check(&self, item: &Item, st: &Stat, leaves: bool) -> Res<()> {
        let shown = label(&item.name);
        if item.path == util::home()
            || self.home.contains(&st.id())
            || (leaves && self.chain.contains(&st.id()))
        {
            return Err(protected(&shown));
        }
        if item.dir.is_mount(&item.name, st) {
            return Err(tree::mounted(&item.name));
        }
        if leaves {
            in_sandbox(item.path.parent().unwrap_or(Path::new("/")))?;
        }
        Ok(())
    }
}

/// Answers given "for all", per kind of conflict. A "replace" given for two
/// files must not go on to replace whole folders.
#[derive(Default)]
struct Policy {
    any: Option<Action>,
    folders: Option<Action>,
    files: Option<Action>,
    mixed: Option<Action>,
    /// Never ask, fail instead (undo).
    fail: bool,
}

pub enum Done {
    /// In place.
    Placed,
    Skipped,
    /// Put into an existing folder; true when nothing in it failed.
    Merged(bool),
}

/// An item put in place, for undo.
pub struct Placed {
    pub from: PathBuf,
    pub to: PathBuf,
    pub id: Ident,
    pub replaced: Replaced,
}

/// What became of the item that was in the way.
#[derive(Clone)]
pub enum Replaced {
    Nothing,
    Kept(Trashed),
    /// It could not be put into the trash and was deleted.
    Gone,
}

pub struct Transfer<'a> {
    pub progress: Progress<'a>,
    pub out: Outcome,
    pub placed: Vec<Placed>,
    guard: &'a Guard,
    moving: bool,
    policy: Policy,
    /// What this job put in place itself.
    mine: HashSet<(u64, u64)>,
    /// The folder the user chose, as long as there is only one.
    dest: Option<(PathBuf, (u64, u64))>,
}

enum Target {
    Exact,
    Unique,
    Replace(Stat),
}

/// A finished copy waiting under a temporary name.
struct Staged {
    name: OsString,
    id: (u64, u64),
    /// What it was made from.
    node: tree::Node,
}

/// One end of a transfer.
#[derive(Clone, Copy)]
pub struct Spot<'a> {
    pub dir: &'a Dir,
    pub name: &'a OsStr,
    pub path: &'a Path,
}

impl<'a> Transfer<'a> {
    pub fn new(job: &'a Job, guard: &'a Guard, moving: bool, may_ask: bool) -> Self {
        Transfer {
            progress: Progress::new(job),
            out: Outcome::default(),
            placed: Vec::new(),
            guard,
            moving,
            policy: Policy {
                fail: !may_ask,
                ..Policy::default()
            },
            mine: HashSet::new(),
            dest: None,
        }
    }

    /// The open folder stays usable when it is moved, also into the trash.
    /// What is put there then would be thrown away with it.
    fn dest_there(&self) -> Res<()> {
        let Some((path, id)) = &self.dest else {
            return Ok(());
        };
        match Dir::open(path).and_then(|d| d.stat_self()) {
            Ok(s) if s.id() == *id => Ok(()),
            _ => Err(Error::new(
                Code::NotFound,
                format!("The folder “{}” is no longer there.", ids::name_label(path)),
            )),
        }
    }

    /// Whether an existing target came from this very job.
    fn is_mine(&self, dir: &Dir, there: &Stat) -> bool {
        !self.mine.is_empty()
            && (self.mine.contains(&there.id())
                || dir
                    .ancestry()
                    .is_ok_and(|up| up.iter().any(|id| self.mine.contains(id))))
    }

    /// Copies or moves one item. `depth` is 0 for what the user picked.
    pub fn item(&mut self, src: Spot, dst: Spot, depth: usize) -> Res<Done> {
        let shown = label(src.name);
        let fail = |e: std::io::Error| Error::io(&e, &shown);
        self.progress.job.check()?;
        let st = src.dir.stat(src.name).map_err(fail)?;
        let src_dir = src.dir.stat_self().map_err(fail)?;
        let dst_dir = dst.dir.stat_self().map_err(fail)?;
        let own_folder = src_dir.id() == dst_dir.id() && src.name == dst.name;
        if own_folder && self.moving {
            return Ok(Done::Skipped);
        }
        if depth == 0 && st.is_dir() {
            let above = dst.dir.ancestry().map_err(fail)?;
            if above.contains(&st.id()) {
                return Err(Error::unsupported(format!(
                    "The folder “{shown}” cannot be put into itself."
                )));
            }
        }

        // A copy waits under a temporary name in the target folder until it
        // is complete, and is thrown away on every way out but success.
        let mut staged: Option<Staged> = None;
        // Across drives a rename cannot work, so it is not even tried.
        let must_copy = !self.moving || st.dev != dst_dir.dev;
        let how = (own_folder, must_copy);
        let result = self.settle(src, dst, &st, how, depth, &mut staged);
        if let Some(tmp) = &staged {
            // Only if that name is still our copy: after a swap that could
            // not be taken back it would be the user's file.
            if dst.dir.stat(&tmp.name).is_ok_and(|s| s.id() == tmp.id) {
                let _ = tree::remove(dst.dir, &tmp.name, true, &mut |_, _, _| Ok(()));
            }
        }
        result
    }

    fn settle(
        &mut self,
        src: Spot,
        dst: Spot,
        st: &Stat,
        (own_folder, mut must_copy): (bool, bool),
        depth: usize,
        staged: &mut Option<Staged>,
    ) -> Res<Done> {
        let shown = label(src.name);
        let mut answered: Option<(Stat, Action)> = None;
        let mut final_name = dst.name.to_os_string();
        // Bounded, for drives that never describe an item the same way twice.
        for _ in 0..50 {
            let there = dst
                .dir
                .try_stat(dst.name)
                .map_err(|e| Error::create(&e, &shown))?;
            let action = match (&there, answered) {
                (None, _) => None,
                (Some(_), _) if own_folder => Some(Action::KeepBoth),
                // An answer holds as long as the item asked about is there.
                (Some(d), Some((seen, a))) if seen.unchanged(d) => Some(a),
                (Some(d), _) => Some(self.decide(dst, st, d, depth)?),
            };
            answered = there.zip(action);
            let target = match answered {
                None => Target::Exact,
                Some((_, Action::Skip)) => return Ok(Done::Skipped),
                Some((_, Action::KeepBoth)) => Target::Unique,
                Some((_, Action::Cancel)) => return Err(Error::cancelled()),
                Some((d, Action::Merge)) => {
                    self.may_touch(src, dst, &d)?;
                    return self.merge(src, dst, depth);
                }
                Some((d, Action::Replace)) => {
                    self.may_touch(src, dst, &d)?;
                    self.may_replace(dst, &d)?;
                    Target::Replace(d)
                }
            };

            if must_copy && staged.is_none() {
                self.stage(src, dst, staged)?;
            }
            let (from_dir, from_name) = match &*staged {
                Some(tmp) => (dst.dir, tmp.name.clone()),
                None => (src.dir, src.name.to_os_string()),
            };
            if let (Target::Replace(_), false, Some(tmp)) = (&target, self.moving, &*staged) {
                // The old one is deleted next; a power cut must not take both.
                tree::sync_item(dst.dir, &tmp.name)?;
            }
            testing::before_put();
            self.dest_there()?;
            let mut old_at = None;
            let put = match &target {
                Target::Exact => {
                    sys::rename_noreplace(from_dir, &from_name, dst.dir, dst.name).map(|_| true)
                }
                Target::Unique => put_unique(from_dir, &from_name, dst.dir, dst.name).map(|n| {
                    final_name = n;
                    true
                }),
                Target::Replace(old) => replace(from_dir, &from_name, dst, old).map(|at| {
                    old_at = at;
                    old_at.is_some()
                }),
            };
            match put {
                Ok(true) => {
                    let copy = staged.take();
                    let replaced = match old_at {
                        None => Replaced::Nothing,
                        Some(Old::Swapped) => self.drop_old(from_dir, &from_name, dst),
                        Some(Old::Aside(name)) => self.drop_old(dst.dir, &name, dst),
                    };
                    let to = dst.path.with_file_name(&final_name);
                    return self.finish(src, dst.dir, &final_name, to, copy, replaced);
                }
                // Taken or changed since it was looked at: look again.
                Ok(false) => continue,
                Err(e) if sys::is_errno(&e, &[libc::EEXIST, libc::ENOTEMPTY]) => continue,
                Err(e) if sys::is_errno(&e, &[libc::EXDEV]) && staged.is_none() => {
                    must_copy = true;
                }
                Err(e) => return Err(Error::create(&e, &shown)),
            }
        }
        Err(Error::new(
            Code::Io,
            format!("“{shown}” keeps being changed by another program."),
        ))
    }

    /// Copies the source next to its target under a temporary name.
    fn stage(&mut self, src: Spot, dst: Spot, staged: &mut Option<Staged>) -> Res<()> {
        if self.moving {
            // Find out now whether the original can be deleted afterwards.
            let shown = label(src.name);
            let job = self.progress.job;
            src.dir
                .access(OsStr::new("."), libc::W_OK | libc::X_OK)
                .map_err(|e| Error::io(&e, &shown))?;
            let t = tree::measure(src.dir, src.name, &HashSet::new(), &mut |_| job.check())?;
            if t.mount {
                return Err(tree::mounted(src.name));
            }
            if t.locked {
                return Err(Error::new(
                    Code::Permission,
                    format!("“{shown}” holds a folder that you may not change."),
                ));
            }
        }
        let tmp = util::temp_name();
        let mut remarks = Vec::new();
        let copied = tree::copy(
            src.dir,
            src.name,
            dst.dir,
            &tmp,
            self.moving,
            &mut self.progress,
            &mut remarks,
        )
        .and_then(|node| {
            if self.moving {
                tree::sync(dst.dir, &tmp)?;
                self.progress.job.check()?;
            }
            let id = dst
                .dir
                .stat(&tmp)
                .map_err(|e| Error::io(&e, &label(src.name)))?
                .id();
            Ok(Staged {
                name: tmp.clone(),
                id,
                node,
            })
        });
        match copied {
            Ok(copy) => {
                *staged = Some(copy);
                for (name, e) in remarks {
                    self.out.fail(&name, e);
                }
                Ok(())
            }
            Err(e) => {
                let _ = tree::remove(dst.dir, &tmp, true, &mut |_, _, _| Ok(()));
                Err(e)
            }
        }
    }

    /// The new item is in place; for a move across drives the original goes.
    fn finish(
        &mut self,
        src: Spot,
        dst_dir: &Dir,
        name: &OsStr,
        to: PathBuf,
        copy: Option<Staged>,
        replaced: Replaced,
    ) -> Res<Done> {
        if let Ok(st) = dst_dir.stat(name) {
            self.mine.insert(st.id());
        }
        if let (true, Some(copy)) = (self.moving, copy) {
            let removed = dst_dir
                .sync()
                .map_err(|e| Error::io(&e, &label(name)))
                .and_then(|_| tree::remove_copied(src.dir, &copy.node));
            if let Err(e) = removed {
                return Err(Error::new(
                    e.code,
                    format!(
                        "“{}” was copied, but the original could not be removed. {}",
                        label(src.name),
                        e.message
                    ),
                ));
            }
        }
        if let Ok(id) = dst_dir.ident(name) {
            self.placed.push(Placed {
                from: src.path.to_path_buf(),
                to,
                id,
                replaced,
            });
        }
        Ok(Done::Placed)
    }

    /// Puts the replaced item, now called `name`, into the trash. Where that
    /// is not possible it is deleted, as "replace" says.
    fn drop_old(&mut self, dir: &Dir, name: &OsStr, dst: Spot) -> Replaced {
        if let Ok(t) = trash::keep_replaced(dir, name, dst.path) {
            return Replaced::Kept(t);
        }
        let shown = dst.name;
        // Not cancellable: the user chose to replace it and it is out of place.
        if let Err(e) = tree::remove(dir, name, false, &mut |_, _, _| Ok(())) {
            self.out.fail(
                shown,
                Error::new(
                    e.code,
                    format!(
                        "“{}” was replaced, but the old one could not be removed completely; the rest is in “{}”.",
                        label(shown),
                        label(name)
                    ),
                ),
            );
        }
        Replaced::Gone
    }

    /// Whether the existing target may be replaced or merged into.
    fn may_touch(&self, src: Spot, dst: Spot, old: &Stat) -> Res<()> {
        let shown = label(dst.name);
        if !old.is_dir() {
            return Ok(());
        }
        let above = src.dir.ancestry().map_err(|e| Error::io(&e, &shown))?;
        if above.contains(&old.id()) {
            return Err(Error::unsupported(format!(
                "The folder “{shown}” contains the item itself."
            )));
        }
        Ok(())
    }

    fn may_replace(&self, dst: Spot, old: &Stat) -> Res<()> {
        let item = Item {
            dir: dst
                .dir
                .open_dir(OsStr::new("."))
                .map_err(|e| Error::io(&e, &label(dst.name)))?,
            name: dst.name.to_os_string(),
            path: dst.path.to_path_buf(),
        };
        self.guard.check(&item, old, true)?;
        if old.is_dir() {
            let job = self.progress.job;
            let t = tree::measure(dst.dir, dst.name, &HashSet::new(), &mut |_| job.check())?;
            if t.mount {
                return Err(tree::mounted(dst.name));
            }
            if t.locked {
                return Err(Error::new(
                    Code::Permission,
                    format!(
                        "“{}” holds a folder that you may not change.",
                        label(dst.name)
                    ),
                ));
            }
        }
        Ok(())
    }

    fn merge(&mut self, src: Spot, dst: Spot, depth: usize) -> Res<Done> {
        let shown = label(src.name);
        let fail = |e: std::io::Error| Error::io(&e, &shown);
        let from = src.dir.open_dir(src.name).map_err(fail)?;
        let into = dst.dir.open_dir(dst.name).map_err(fail)?;
        if depth >= 100 {
            return Err(Error::unsupported(format!(
                "“{shown}” is nested too deeply to be merged."
            )));
        }
        let mut clean = true;
        for n in from.names().map_err(fail)? {
            let (sp, dp) = (src.path.join(&n), dst.path.join(&n));
            let r = self.item(
                Spot {
                    dir: &from,
                    name: &n,
                    path: &sp,
                },
                Spot {
                    dir: &into,
                    name: &n,
                    path: &dp,
                },
                depth + 1,
            );
            match r {
                Ok(Done::Placed) => {}
                Ok(Done::Skipped) => self.out.skipped += 1,
                Ok(Done::Merged(ok)) => clean &= ok,
                Err(e) if e.code == Code::Cancelled => return Err(e),
                Err(e) => {
                    clean = false;
                    self.out.fail(&n, e);
                }
            }
        }
        if self.moving {
            // Goes only if empty by now; what was skipped keeps its folder.
            let _ = src.dir.rmdir(src.name);
        }
        Ok(Done::Merged(clean))
    }

    fn decide(&mut self, at: Spot, src: &Stat, dst: &Stat, depth: usize) -> Res<Action> {
        let name = at.name;
        if self.policy.fail {
            return Err(Error::new(
                Code::Exists,
                format!("“{}” already exists.", label(name)),
            ));
        }
        let folders = src.is_dir() && dst.is_dir();
        if folders && depth > 0 {
            return Ok(Action::Merge);
        }
        let slot = if folders {
            &mut self.policy.folders
        } else if src.is_dir() || dst.is_dir() {
            &mut self.policy.mixed
        } else {
            &mut self.policy.files
        };
        if let Some(a) = self.policy.any.or(*slot) {
            // "Replace all" is about what was there before. Two picked items
            // of the same name must not replace each other.
            if a == Action::Replace && self.is_mine(at.dir, dst) {
                return Ok(Action::KeepBoth);
            }
            return Ok(a);
        }
        let side = |s: &Stat| {
            json!({
                "size": if s.is_dir() { 0 } else { s.size },
                "modified": s.mtime,
                "is_dir": s.is_dir(),
            })
        };
        let event = json!({
            "type": "ask", "name": label(name), "src": side(src), "dst": side(dst),
        });
        let (action, all) = self.progress.job.ask(&event, folders)?;
        if all {
            match action {
                Action::Skip | Action::KeepBoth => self.policy.any = Some(action),
                _ => *slot = Some(action),
            }
        }
        Ok(action)
    }

    /// Runs one picked item with its accounting. `size` is what was measured.
    pub fn run_top(&mut self, src: &Item, dst: Spot, size: Totals) -> Res<Done> {
        let base = self.progress.done;
        let r = self.item(
            Spot {
                dir: &src.dir,
                name: &src.name,
                path: &src.path,
            },
            dst,
            0,
        );
        self.progress.done = (base.0 + size.bytes, base.1 + size.files);
        r
    }
}

/// Renames to `name`, or the first free "name (2)", and returns what it was.
pub fn put_unique(
    from: &Dir,
    from_name: &OsStr,
    into: &Dir,
    name: &OsStr,
) -> std::io::Result<OsString> {
    for n in 1..100_000u32 {
        let cand = numbered(name, n);
        // The look first only saves work on filesystems without a no-replace
        // rename; the rename is what decides.
        if into.try_stat(&cand)?.is_some() {
            continue;
        }
        match sys::rename_noreplace(from, from_name, into, &cand) {
            Ok(()) => return Ok(cand),
            Err(e) if sys::is_errno(&e, &[libc::EEXIST, libc::ENOTEMPTY]) => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::from_raw_os_error(libc::EEXIST))
}

/// "photo.jpg" → "photo (2).jpg", within the 255 bytes a name may have.
pub fn numbered(name: &OsStr, n: u32) -> OsString {
    if n <= 1 {
        return name.to_os_string();
    }
    let b = name.as_bytes();
    let lower = b.to_ascii_lowercase();
    let split = [".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2"]
        .iter()
        .find(|s| lower.ends_with(s.as_bytes()) && b.len() > s.len())
        .map(|s| b.len() - s.len())
        // A leading dot belongs to the name, and a long "extension" is none.
        .or_else(|| {
            b.iter()
                .rposition(|&c| c == b'.')
                .filter(|&i| i > 0 && b.len() - i <= 16)
        })
        .unwrap_or(b.len());
    let (stem, ext) = b.split_at(split);
    let mark = format!(" ({n})");
    let stem = clip(stem, 255 - ext.len() - mark.len());
    OsString::from_vec([stem, mark.as_bytes(), ext].concat())
}

/// At most `max` bytes, without cutting a UTF-8 character in half.
pub fn clip(b: &[u8], max: usize) -> &[u8] {
    if b.len() <= max {
        return b;
    }
    let mut end = max;
    // Never more than three back: this may not be UTF-8 at all.
    while end > max.saturating_sub(4) && b[end] & 0xC0 == 0x80 {
        end -= 1;
    }
    &b[..end]
}

/// Where a replaced item is waiting.
enum Old {
    /// Under the name the new one came from.
    Swapped,
    /// Next to the new one, under this name.
    Aside(OsString),
}

/// Puts `from` where `dst` is, provided `dst` is still `old`, and says where
/// the old item went. Ok(None): it is not `old` any more, and nothing has
/// changed.
fn replace(from_dir: &Dir, from: &OsStr, dst: Spot, old: &Stat) -> std::io::Result<Option<Old>> {
    let still = |d: &Dir, n: &OsStr| d.stat(n).is_ok_and(|s| s.unchanged(old));
    if !still(dst.dir, dst.name) {
        return Ok(None);
    }
    if sys::exchange(from_dir, from, dst.dir, dst.name)? {
        if still(from_dir, from) {
            return Ok(Some(Old::Swapped));
        }
        // Something else got there first; it goes back where it was.
        sys::exchange(from_dir, from, dst.dir, dst.name)?;
        return Ok(None);
    }
    // No atomic swap here: set the old one aside, and back if need be.
    let aside = util::temp_name();
    sys::rename_noreplace(dst.dir, dst.name, dst.dir, &aside)?;
    // Numbered if the name was taken meanwhile, rather than left hidden.
    let put_back = || put_unique(dst.dir, &aside, dst.dir, dst.name);
    if !still(dst.dir, &aside) {
        put_back()?;
        return Ok(None);
    }
    if let Err(e) = sys::rename_noreplace(from_dir, from, dst.dir, dst.name) {
        put_back()?;
        return Err(e);
    }
    Ok(Some(Old::Aside(aside)))
}

/// Opens a destination folder, refusing the trash.
fn open_dest(id: &str) -> Res<(PathBuf, Dir)> {
    if id == ids::TRASH {
        return Err(Error::unsupported(
            "Items cannot be put into the trash this way.",
        ));
    }
    let path = ids::decode(id)?;
    let dir = Dir::open(&path).map_err(|e| Error::io(&e, &ids::name_label(&path)))?;
    in_sandbox(&path)?;
    let above = dir.ancestry().unwrap_or_default();
    let in_trash = trash::all_dirs().iter().any(|t| {
        [&t.files, &t.info]
            .iter()
            .any(|d| d.stat_self().is_ok_and(|s| above.contains(&s.id())))
    });
    if in_trash {
        return Err(Error::unsupported(
            "Items cannot be put into the trash this way.",
        ));
    }
    Ok((path, dir))
}

/// The paths of a request, without repeats.
pub fn paths(req: &Value) -> Res<Vec<PathBuf>> {
    let list = req["ids"]
        .as_array()
        .ok_or_else(|| Error::unsupported("No items were given."))?;
    let mut out: Vec<PathBuf> = Vec::with_capacity(list.len());
    let mut seen = HashSet::new();
    for id in list {
        let p = ids::decode(id.as_str().unwrap_or(""))?;
        if seen.insert(p.clone()) {
            out.push(p);
        }
    }
    if out.is_empty() {
        return Err(Error::unsupported("No items were given."));
    }
    Ok(out)
}

/// Leaves out what goes along with a folder that is picked as well: search
/// results hold both.
pub fn outermost(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let all: HashSet<PathBuf> = paths.iter().cloned().collect();
    let inside = |p: &PathBuf| p.ancestors().skip(1).any(|a| all.contains(a));
    paths.into_iter().filter(|p| !inside(p)).collect()
}

/// `copy` and `move`.
pub fn run(job: &Job, req: &Value, moving: bool) -> Res<Value> {
    let mut paths = paths(req)?;
    if moving {
        paths = outermost(paths);
    }
    let (dest, dest_dir) = open_dest(req["dest"].as_str().unwrap_or(""))?;
    let guard = Guard::new();
    let mut t = Transfer::new(job, &guard, moving, true);
    let dest_dev = dest_dir.stat_self().map(|s| s.dev).unwrap_or(0);
    t.dest = dest_dir.stat_self().ok().map(|s| (dest.clone(), s.id()));

    let mut items = Vec::new();
    for p in &paths {
        let name = p.file_name().unwrap_or(OsStr::new("/"));
        let ready = Item::open(p).and_then(|item| {
            let st = item.stat()?;
            guard.check(&item, &st, moving)?;
            // A rename has nothing to count; a copy does.
            let size = if moving && st.dev == dest_dev {
                Totals {
                    files: 1,
                    ..Totals::default()
                }
            } else {
                tree::measure(&item.dir, &item.name, &HashSet::new(), &mut |_| job.check())?
            };
            Ok(size)
        });
        match ready {
            Ok(size) => {
                t.progress.total.0 += size.bytes;
                t.progress.total.1 += size.files;
                // Reopened below: thousands of open folders would not do.
                items.push((p, name, size));
            }
            Err(e) => {
                if !t.out.note(name, Err(e)) {
                    return Ok(t.out.json());
                }
            }
        }
    }
    for (path, name, size) in items {
        let to = dest.join(name);
        let failures = t.out.failed.len();
        let r = Item::open(path).and_then(|item| {
            guard.check(&item, &item.stat()?, moving)?;
            let dst = Spot {
                dir: &dest_dir,
                name,
                path: &to,
            };
            t.run_top(&item, dst, size)
        });
        let r = match r {
            Ok(Done::Placed) => Ok(true),
            Ok(Done::Skipped) => Ok(false),
            Ok(Done::Merged(true)) if t.out.failed.len() == failures => Ok(true),
            Ok(Done::Merged(_)) => continue, // its failures are listed
            Err(e) => Err(e),
        };
        if !t.out.note(name, r) {
            break;
        }
    }
    // A drive may be pulled out as soon as this says "done".
    let home_dev = Dir::open(&util::home())
        .and_then(|d| d.stat_self())
        .map(|s| s.dev);
    if !moving && t.out.ok > 0 && home_dev.is_ok_and(|d| d != dest_dev) {
        if let Err(e) = dest_dir.sync_fs() {
            let shown = ids::name_label(&dest);
            t.out.fail(OsStr::new(&shown), Error::io(&e, &shown));
        }
    }
    let what = if moving { "Move" } else { "Copy" };
    let placed = std::mem::take(&mut t.placed);
    t.out.undoable = if moving {
        undo::moved(what, placed)
    } else {
        undo::made(what, placed)
    };
    Ok(t.out.json())
}

/// Whether a name typed by the user can be a file name.
pub fn valid_name(name: &str) -> Res<&OsStr> {
    let bad = |m: &str| Err(Error::new(Code::InvalidName, m));
    if name.trim().is_empty() {
        return bad("Enter a name.");
    }
    if name == "." || name == ".." {
        return bad("This name is reserved.");
    }
    if name.contains('/') {
        return bad("A name cannot contain “/”.");
    }
    if name.chars().any(char::is_control) {
        return bad("A name cannot contain control characters.");
    }
    if name.len() > 255 {
        return bad("This name is too long.");
    }
    Ok(OsStr::new(name))
}

fn single(path: &Path, undoable: bool) -> Value {
    let mut v = Outcome {
        ok: 1,
        undoable,
        ..Outcome::default()
    }
    .json();
    v["id"] = json!(ids::encode(path));
    v
}

/// `mkdir` and `mkfile`.
pub fn create(req: &Value, folder: bool) -> Res<Value> {
    let text = req["name"].as_str().unwrap_or("");
    let name = valid_name(text)?;
    let (path, dir) = open_dest(req["dir"].as_str().unwrap_or(""))?;
    if folder {
        dir.mkdir(name, 0o777)
    } else {
        dir.create_file(name, 0o666).map(drop)
    }
    .map_err(|e| Error::create(&e, text))?;
    let path = path.join(name);
    let id = dir.ident(name).unwrap_or_default();
    let undoable = undo::made(
        "Create",
        vec![Placed {
            from: PathBuf::new(),
            to: path.clone(),
            id,
            replaced: Replaced::Nothing,
        }],
    );
    Ok(single(&path, undoable))
}

pub fn rename(req: &Value) -> Res<Value> {
    let path = ids::decode(req["id"].as_str().unwrap_or(""))?;
    let text = req["name"].as_str().unwrap_or("");
    let item = Item::open(&path)?;
    let st = item.stat()?;
    // Leaving the text as it was shown changes nothing, also for a name that
    // is not UTF-8 and could not be shown exactly.
    if text == label(&item.name) {
        return Ok(single(&path, false));
    }
    let name = valid_name(text)?;
    Guard::new().check(&item, &st, true)?;
    if trash::root_of(&path).is_some() {
        return Err(Error::unsupported(
            "Items in the trash cannot be renamed; restore them first.",
        ));
    }
    match sys::rename_noreplace(&item.dir, &item.name, &item.dir, name) {
        Err(e) if sys::is_errno(&e, &[libc::EEXIST]) && only_case(&item, &st, name) => {
            // "a" to "A" where case is ignored: the name in the way is ours.
            let tmp = util::temp_name();
            sys::rename_noreplace(&item.dir, &item.name, &item.dir, &tmp).and_then(|_| {
                sys::rename_noreplace(&item.dir, &tmp, &item.dir, name).inspect_err(|_| {
                    let _ = sys::rename_noreplace(&item.dir, &tmp, &item.dir, &item.name);
                })
            })
        }
        r => r,
    }
    .map_err(|e| Error::create(&e, text))?;
    let to = path.with_file_name(name);
    let undoable = undo::moved(
        "Rename",
        vec![Placed {
            from: path,
            to: to.clone(),
            id: item.dir.ident(name).unwrap_or_default(),
            replaced: Replaced::Nothing,
        }],
    );
    Ok(single(&to, undoable))
}

/// Whether `name` only seems taken because the drive ignores case. Two hard
/// links differing in case look alike, except that both are listed.
fn only_case(item: &Item, st: &Stat, name: &OsStr) -> bool {
    item.dir.stat(name).is_ok_and(|s| s.id() == st.id())
        && item
            .dir
            .names()
            .is_ok_and(|all| !all.iter().any(|n| n == name))
}

/// `delete`: for good.
pub fn delete(job: &Job, req: &Value) -> Res<Value> {
    confirmed(req)?;
    let paths = outermost(paths(req)?);
    let guard = Guard::new();
    let mut progress = Progress::new(job);
    let mut out = Outcome::default();
    let mut items = Vec::new();
    for p in &paths {
        let name = p.file_name().unwrap_or(OsStr::new("/"));
        let ready = Item::open(p).and_then(|item| {
            guard.check(&item, &item.stat()?, true)?;
            let t = tree::measure(&item.dir, &item.name, &HashSet::new(), &mut |_| job.check())?;
            if t.mount {
                return Err(tree::mounted(&item.name));
            }
            let ident = item.dir.ident(&item.name);
            Ok((t, ident.map_err(|e| Error::io(&e, &label(&item.name)))?))
        });
        match ready {
            Ok((t, ident)) => {
                progress.total.0 += t.bytes;
                progress.total.1 += t.files;
                items.push((p, name, ident));
            }
            Err(e) => {
                if !out.note(name, Err(e)) {
                    return Ok(out.json());
                }
            }
        }
    }
    for (path, name, ident) in items {
        let in_trash = trash::root_of(path);
        let r = Item::open(path).and_then(|item| {
            guard.check(&item, &item.stat()?, true)?;
            // The others may have taken long; the name can be another's now.
            progress.add(0, 0, name)?;
            if !item.dir.ident(name).is_ok_and(|now| now == ident) {
                return Err(Error::new(
                    Code::Io,
                    format!(
                        "“{}” has been replaced since, so it was left alone.",
                        label(name)
                    ),
                ));
            }
            tree::remove(&item.dir, name, in_trash.is_some(), &mut |b, f, n| {
                progress.add(b, f, n)
            })
        });
        if let (Ok(()), Some(root)) = (&r, in_trash) {
            // Only a direct child of the trash has a record of its own.
            if path.parent() == Some(&root.join("files")) {
                trash::forget(&root, name);
            }
        }
        if !out.note(name, r.map(|_| true)) {
            break;
        }
    }
    Ok(out.json())
}

pub fn confirmed(req: &Value) -> Res<()> {
    if req["confirmed"] == json!(true) {
        Ok(())
    } else {
        Err(Error::unsupported(
            "Deleting for good has to be confirmed first.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_names() {
        let n = |s: &str| numbered(OsStr::new(s), 2).into_string().unwrap();
        assert_eq!(n("a.txt"), "a (2).txt");
        assert_eq!(n("a.tar.gz"), "a (2).tar.gz");
        assert_eq!(n(".bashrc"), ".bashrc (2)");
        assert_eq!(n("plain"), "plain (2)");
        assert_eq!(
            n("v1. a long sentence here"),
            "v1. a long sentence here (2)"
        );
        let long = "ä".repeat(125) + ".txt";
        let got = n(&long);
        assert!(got.len() <= 255 && got.ends_with(" (2).txt"));
        let raw = OsStr::from_bytes(b"\xff\xfe.txt");
        assert_eq!(numbered(raw, 3).as_bytes(), b"\xff\xfe (3).txt");
    }

    #[test]
    fn names() {
        for ok in ["a", " a", ".x", "ä b", "a:b"] {
            assert!(valid_name(ok).is_ok());
        }
        let long = "x".repeat(256);
        for bad in ["", "  ", ".", "..", "a/b", "a\0", "a\nb", long.as_str()] {
            assert_eq!(valid_name(bad).unwrap_err().code, Code::InvalidName);
        }
    }
}
