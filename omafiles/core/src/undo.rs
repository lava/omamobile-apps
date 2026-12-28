//! What can be taken back, for as long as this process runs.
//!
//! Undo never destroys anything: copies go to the trash, moves go back only
//! to a free name, and an item that is not the one we put there is left alone.

use crate::error::{Code, Error, Res};
use crate::ids::{self, label};
use crate::job::Job;
use crate::sys::Dir;
use crate::transfer::{in_sandbox, Done, Guard, Item, Outcome, Placed, Replaced, Spot, Transfer};
use crate::trash::{self, Trashed};
use crate::tree::Totals;
use crate::util::lock;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::Path;
use std::sync::Mutex;

const KEEP: usize = 20;

enum What {
    /// New items; undone by trashing them.
    Made(Vec<Placed>),
    /// Undone by moving them back.
    Moved(Vec<Placed>),
    Trashed(Vec<Trashed>),
}

struct Record {
    label: String,
    what: What,
}

static RECORDS: Mutex<Vec<Record>> = Mutex::new(Vec::new());

fn describe(verb: &str, first: &str, count: usize) -> String {
    if count == 1 {
        format!("{verb} “{first}”")
    } else {
        format!("{verb} {count} items")
    }
}

fn push(record: Record) -> bool {
    let mut all = lock(&RECORDS);
    if all.len() == KEEP {
        all.remove(0);
    }
    all.push(record);
    true
}

/// Remembers new items. False when there is nothing to undo. An item whose
/// predecessor is gone for good is not taken away: neither would be left.
pub fn made(verb: &str, mut items: Vec<Placed>) -> bool {
    items.retain(|p| !matches!(p.replaced, Replaced::Gone));
    items
        .first()
        .map(|p| ids::name_label(&p.to))
        .is_some_and(|first| {
            push(Record {
                label: describe(verb, &first, items.len()),
                what: What::Made(items),
            })
        })
}

pub fn moved(verb: &str, items: Vec<Placed>) -> bool {
    items
        .first()
        .map(|p| ids::name_label(&p.from))
        .is_some_and(|first| {
            push(Record {
                label: describe(verb, &first, items.len()),
                what: What::Moved(items),
            })
        })
}

pub fn trashed(items: Vec<Trashed>) -> bool {
    items.first().map(Trashed::label).is_some_and(|first| {
        push(Record {
            label: describe("Delete", &first, items.len()),
            what: What::Trashed(items),
        })
    })
}

pub fn info() -> Value {
    match lock(&RECORDS).last() {
        Some(r) => json!({"available": true, "label": r.label}),
        None => json!({"available": false, "label": ""}),
    }
}

/// Checks that the item is still the one that was put there.
fn same(p: &Placed) -> Res<Item> {
    let item = Item::open(&p.to)?;
    let now = item
        .dir
        .ident(&item.name)
        .map_err(|e| Error::io(&e, &label(&item.name)))?;
    if now != p.id {
        return Err(Error::new(
            Code::NotFound,
            format!(
                "“{}” has been replaced since, so it was left alone.",
                label(&item.name)
            ),
        ));
    }
    Ok(item)
}

fn move_back(t: &mut Transfer, p: &Placed) -> Res<bool> {
    let item = same(p)?;
    let shown = label(&item.name);
    let fail = |e: std::io::Error| Error::io(&e, &shown);
    let (Some(folder), Some(name)) = (p.from.parent(), p.from.file_name()) else {
        return Err(Error::unsupported("This cannot be undone."));
    };
    let existing = folder.ancestors().find(|a| a.exists());
    in_sandbox(existing.unwrap_or(Path::new("/")))?;
    // Merging removed the folders it emptied.
    std::fs::create_dir_all(folder).map_err(fail)?;
    let dir = Dir::open(folder).map_err(fail)?;
    let one = Totals {
        files: 1,
        ..Totals::default()
    };
    let dst = Spot {
        dir: &dir,
        name,
        path: &p.from,
    };
    if !matches!(t.run_top(&item, dst, one)?, Done::Placed) {
        return Ok(false);
    }
    match &p.replaced {
        // Emptied since: then there is only this one to put back.
        Replaced::Kept(old) if trash::still_there(old).is_ok() => put_back(t, old),
        _ => Ok(true),
    }
}

fn put_back(t: &mut Transfer, old: &Trashed) -> Res<bool> {
    trash::restore_one(t, old).map(|d| matches!(d, Done::Placed))
}

/// Works through `items` last first; what a cancel leaves over is returned.
fn each<T>(
    out: &mut Outcome,
    items: Vec<T>,
    name: impl Fn(&T) -> OsString,
    mut f: impl FnMut(&T) -> Res<bool>,
) -> Vec<T> {
    let mut left = items;
    while let Some(item) = left.pop() {
        if !out.note(&name(&item), f(&item)) {
            left.push(item);
            break;
        }
    }
    left
}

pub fn run(job: &Job) -> Res<Value> {
    let Some(record) = lock(&RECORDS).pop() else {
        return Err(Error::unsupported("There is nothing to undo."));
    };
    let guard = Guard::new();
    let mut t = Transfer::new(job, &guard, true, false);
    let mut out = Outcome::default();
    let base = |p: &Path| p.file_name().unwrap_or_default().to_os_string();
    let rest = match record.what {
        What::Made(items) => {
            t.progress.total.1 = items.len() as u64;
            What::Made(each(
                &mut out,
                items,
                |p| base(&p.to),
                |p| {
                    t.progress.add(0, 0, &base(&p.to))?;
                    same(p)?;
                    if let Replaced::Kept(old) = &p.replaced {
                        trash::still_there(old)?;
                    }
                    trash::trash_one(&guard, &p.to)?;
                    t.progress.done.1 += 1;
                    match &p.replaced {
                        Replaced::Kept(old) => put_back(&mut t, old),
                        _ => Ok(true),
                    }
                },
            ))
        }
        What::Moved(items) => {
            t.progress.total.1 = items.len() as u64;
            What::Moved(each(
                &mut out,
                items,
                |p| base(&p.to),
                |p| move_back(&mut t, p),
            ))
        }
        What::Trashed(items) => {
            t.progress.total.1 = items.len() as u64;
            What::Trashed(each(
                &mut out,
                items,
                |i| i.label().into(),
                |i| {
                    trash::still_there(i)?;
                    put_back(&mut t, i)
                },
            ))
        }
    };
    out.failed.append(&mut t.out.failed);
    let left = match &rest {
        What::Made(v) | What::Moved(v) => v.len(),
        What::Trashed(v) => v.len(),
    };
    if left > 0 {
        push(Record {
            label: record.label.clone(),
            what: rest,
        });
    }
    let mut v = out.json();
    v["label"] = json!(record.label);
    Ok(v)
}
