//! The details of one or more items.

use crate::error::{Error, Res};
use crate::ids::{self, label};
use crate::job::Job;
use crate::kinds;
use crate::sys;
use crate::transfer::{paths, Item};
use crate::tree::{self, Totals};
use crate::{trash, util};
use serde_json::{json, Value};
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub fn run(job: &Job, req: &Value) -> Res<Value> {
    let everything_trashed = req["ids"] == json!([ids::TRASH]);
    let list: Vec<PathBuf> = if everything_trashed {
        trash::list().iter().map(|t| t.path()).collect()
    } else {
        paths(req)?
    };
    let single = list.len() == 1 && !everything_trashed;
    let skip = util::pseudo_devs();
    let mut sum = Totals::default();
    let mut last: Option<Instant> = None;
    let mut newest = 0;
    let mut all_kinds = Vec::new();
    for p in &list {
        // `/` has no folder it is in; it is measured as its own ".".
        let (dir, name) = match Item::open(p) {
            Ok(i) => (i.dir, i.name),
            Err(_) if p.parent().is_none() => (
                sys::Dir::open(p).map_err(|e| Error::io(&e, "/"))?,
                ".".into(),
            ),
            Err(e) => return Err(e),
        };
        let st = dir.stat(&name).map_err(|e| Error::io(&e, &label(&name)))?;
        newest = newest.max(st.mtime);
        let base = sum;
        let t = tree::measure(&dir, &name, &skip, &mut |t| {
            job.check()?;
            if last.is_none_or(|l| l.elapsed() >= Duration::from_millis(100)) {
                last = Some(Instant::now());
                job.emit(&json!({
                    "type": "progress",
                    "bytes": base.bytes + t.bytes,
                    "files": base.files + t.files,
                    "folders": base.folders + t.folders,
                }));
            }
            Ok(())
        })?;
        sum.bytes += t.bytes;
        sum.files += t.files;
        // Picked folders count among several; a single one is not inside itself.
        sum.folders += t.folders + u64::from(!single && st.is_dir());
        if !single {
            let kind = if st.is_dir() {
                "folder"
            } else {
                kinds::kind_of(&name, kinds::mime_of_name(&name))
            };
            if !all_kinds.contains(&kind) {
                all_kinds.push(kind);
            }
        }
    }
    let mut v = json!({
        "bytes": sum.bytes, "files": sum.files, "folders": sum.folders, "modified": newest,
    });
    if single {
        one(&list[0], &mut v)?;
        return Ok(v);
    }
    let first = list.first().and_then(|p| p.parent());
    let same = list.iter().all(|p| p.parent() == first);
    v["name"] = json!(if everything_trashed {
        "Trash".to_string()
    } else {
        format!("{} items", list.len())
    });
    v["where"] = json!(match first {
        Some(p) if same && !everything_trashed => util::folder_label(p),
        _ => String::new(),
    });
    v["kind"] = json!(match all_kinds[..] {
        [k] => k,
        _ => "other",
    });
    for key in ["mime", "mode", "owner", "group"] {
        v[key] = json!("");
    }
    Ok(v)
}

fn one(path: &Path, v: &mut Value) -> Res<()> {
    use std::os::unix::fs::MetadataExt;
    let shown = ids::name_label(path);
    let own = std::fs::symlink_metadata(path).map_err(|e| Error::io(&e, &shown))?;
    let is_link = own.file_type().is_symlink();
    let mime = if is_link && !path.exists() {
        "inode/symlink".to_string()
    } else {
        kinds::mime_of_file(path)
    };
    let kind = if mime == "inode/symlink" {
        "other"
    } else {
        kinds::kind_of(
            if mime == kinds::FOLDER {
                Default::default()
            } else {
                path.file_name().unwrap_or_default()
            },
            &mime,
        )
    };
    v["name"] = json!(shown);
    v["where"] = json!(path.parent().map(util::folder_label).unwrap_or_default());
    if let Some(t) = trash::find(path) {
        v["name"] = json!(t.label());
        let from = t.original.as_deref().and_then(Path::parent);
        v["where"] = json!(from.map(util::folder_label).unwrap_or_default());
    }
    v["mime"] = json!(mime);
    v["kind"] = json!(kind);
    v["modified"] = json!(own.mtime());
    if let Ok(t) = own.created() {
        if let Ok(d) = t.duration_since(std::time::UNIX_EPOCH) {
            v["created"] = json!(d.as_secs());
        }
    }
    v["mode"] = json!(mode_text(own.mode()));
    v["owner"] = json!(user_name(own.uid()));
    v["group"] = json!(group_name(own.gid()));
    if is_link {
        if let Ok(t) = std::fs::read_link(path) {
            v["link_target"] = json!(label(t.as_os_str()));
        }
    }
    Ok(())
}

/// "rwxr-xr-x"
fn mode_text(mode: u32) -> String {
    (0..9)
        .map(|i| {
            if mode & (0o400 >> i) != 0 {
                ['r', 'w', 'x'][i % 3]
            } else {
                '-'
            }
        })
        .collect()
}

fn user_name(id: u32) -> String {
    let mut buf = vec![0i8; 16 * 1024];
    let mut p: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found = std::ptr::null_mut();
    unsafe {
        libc::getpwuid_r(id, &mut p, buf.as_mut_ptr().cast(), buf.len(), &mut found);
        if found.is_null() {
            return id.to_string();
        }
        CStr::from_ptr(p.pw_name).to_string_lossy().into_owned()
    }
}

fn group_name(id: u32) -> String {
    let mut buf = vec![0i8; 64 * 1024];
    let mut g: libc::group = unsafe { std::mem::zeroed() };
    let mut found = std::ptr::null_mut();
    unsafe {
        libc::getgrgid_r(id, &mut g, buf.as_mut_ptr().cast(), buf.len(), &mut found);
        if found.is_null() {
            return id.to_string();
        }
        CStr::from_ptr(g.gr_name).to_string_lossy().into_owned()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn modes() {
        assert_eq!(super::mode_text(0o100754), "rwxr-xr--");
    }
}
