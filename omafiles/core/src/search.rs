// Derived from Loaf (https://github.com/m-uvex/loaf-fm), src/search.rs.
// Copyright (c) 2026 Musa Murad and Loaf contributors. MIT, see
// docs/LICENSE.loaf. Reduced to names and changed for Omafiles.
//! Searching a folder and everything below it by name.

use crate::error::{Error, Res};
use crate::ids::{self, label};
use crate::job::Job;
use crate::kinds;
use crate::listing::{self, fold, Batches, Row};
use crate::sys::Dir;
use crate::{trash, util};
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const MAX: usize = 2000;

/// Every word must be somewhere in the name; case and accents do not matter.
struct Words(Vec<String>);

impl Words {
    fn new(text: &str) -> Words {
        Words(fold(text).split_whitespace().map(str::to_string).collect())
    }
    fn matches(&self, name: &str) -> bool {
        let name = fold(name);
        self.0.iter().all(|w| name.contains(w))
    }
}

pub fn run(job: &Job, req: &Value) -> Res<Value> {
    let id = req["dir"].as_str().unwrap_or("");
    let show_hidden = req["show_hidden"].as_bool().unwrap_or(false);
    let words = Words::new(req["text"].as_str().unwrap_or(""));
    let mut out = Batches::new(job, 20);
    let done = |out: &mut Batches, truncated: bool| {
        out.flush();
        Ok(json!({"count": out.sent, "truncated": truncated}))
    };
    if id == ids::TRASH {
        for item in trash::list() {
            job.check()?;
            if !words.0.is_empty() && words.matches(&item.label()) {
                if let Some(mut v) = listing::trash_entry(job, &item) {
                    v["where"] = v["origin"].clone();
                    out.push(v);
                }
            }
        }
        return done(&mut out, false);
    }

    let root = ids::decode(id)?;
    // The folder itself must be readable; below it, what is not is left out.
    Dir::open(&root)
        .and_then(|d| d.each(|_, _| false))
        .map_err(|e| Error::io(&e, &ids::name_label(&root)))?;
    if words.0.is_empty() {
        return done(&mut out, false);
    }
    let skip = util::pseudo_devs();
    let mut seen = HashSet::new();
    let mut found = 0;
    let mut last = Instant::now();
    // Nearest folders first.
    let mut queue: VecDeque<PathBuf> = VecDeque::from([root]);
    while let Some(path) = queue.pop_front() {
        job.check()?;
        let Ok(dir) = Dir::open(&path) else { continue };
        // A bind mount can put a folder inside itself.
        match dir.stat_self() {
            Ok(st) if !skip.contains(&st.dev) && seen.insert(st.id()) => {}
            _ => continue,
        }
        let hidden = listing::hidden_names(&dir);
        let mut names = Vec::new();
        let _ = dir.each(|n, t| {
            let is_hidden = kinds::dotted(n) || hidden.contains(n);
            if show_hidden || !is_hidden {
                names.push((n.to_os_string(), t, is_hidden));
            }
            !job.cancelled()
        });
        names.sort();
        for (name, t, is_hidden) in names {
            job.check()?;
            let full = path.join(&name);
            if words.matches(&label(&name)) {
                if let Some(row) = Row::read(&dir, &name) {
                    if found == MAX {
                        return done(&mut out, true);
                    }
                    found += 1;
                    let mut v = row.json(&dir, &full, is_hidden, show_hidden, &|| job.cancelled());
                    v["where"] = json!(util::folder_label(&path));
                    out.push(v);
                }
            }
            if is_real_dir(&dir, &name, t) {
                queue.push_back(full);
            }
            if last.elapsed() > Duration::from_millis(200) {
                last = Instant::now();
                out.flush();
            }
        }
    }
    done(&mut out, false)
}

/// Links to folders are found but not entered.
fn is_real_dir(dir: &Dir, name: &OsStr, d_type: u8) -> bool {
    match d_type {
        libc::DT_DIR => true,
        libc::DT_UNKNOWN => dir.stat(name).is_ok_and(|s| s.is_dir()),
        _ => false,
    }
}
