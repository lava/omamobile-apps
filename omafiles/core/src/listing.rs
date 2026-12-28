// Derived from Loaf (https://github.com/m-uvex/loaf-fm), src/listing.rs.
// Copyright (c) 2026 Musa Murad and Loaf contributors. MIT, see
// docs/LICENSE.loaf. Changed for Omafiles.
//! Listing folders and the trash, sorted, in batches.

use crate::error::{Error, Res};
use crate::ids::{self, label};
use crate::job::Job;
use crate::kinds;
use crate::sys::{Dir, Stat};
use crate::{trash, util};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::ffi::OsStringExt;
use std::path::Path;

/// What a listing shows about one item.
pub struct Row {
    pub name: OsString,
    pub is_dir: bool,
    pub is_link: bool,
    pub broken: bool,
    pub size: u64,
    pub modified: i64,
}

impl Row {
    /// A link is described by what it points at, as long as that exists.
    pub fn read(dir: &Dir, name: &OsStr) -> Option<Row> {
        let own = dir.stat(name).ok()?;
        let target: Option<Stat> = if own.is_link() {
            dir.stat_follow(name).ok()
        } else {
            Some(own)
        };
        let st = target.unwrap_or(own);
        Some(Row {
            name: name.to_os_string(),
            is_dir: st.is_dir(),
            is_link: own.is_link(),
            broken: target.is_none(),
            size: if st.is_dir() { 0 } else { st.size },
            modified: st.mtime,
        })
    }

    /// The Entry of the contract. `path` is the item's full path.
    pub fn json(
        &self,
        dir: &Dir,
        path: &Path,
        hidden: bool,
        show_hidden: bool,
        stop: &dyn Fn() -> bool,
    ) -> Value {
        let mime = if self.is_dir {
            kinds::FOLDER
        } else if self.broken {
            "inode/symlink"
        } else {
            kinds::mime_of_name(&self.name)
        };
        let kind = if self.broken {
            "other"
        } else if self.is_dir {
            "folder"
        } else {
            kinds::kind_of(&self.name, mime)
        };
        let mut v = json!({
            "id": ids::encode(path),
            "name": label(&self.name),
            "is_dir": self.is_dir,
            "is_link": self.is_link,
            "broken": self.broken,
            "size": self.size,
            "modified": self.modified,
            "kind": kind,
            "mime": mime,
            "hidden": hidden,
            "writable": dir.access(&self.name, libc::W_OK).is_ok(),
        });
        if self.is_dir {
            if let Some(n) = count(dir, &self.name, show_hidden, stop) {
                v["items"] = json!(n);
            }
        }
        v
    }
}

/// How many items a folder shows, or None when it cannot be read.
fn count(dir: &Dir, name: &OsStr, show_hidden: bool, stop: &dyn Fn() -> bool) -> Option<u64> {
    let sub = dir.open_dir_follow(name).ok()?;
    let hidden = if show_hidden {
        HashSet::new()
    } else {
        hidden_names(&sub)
    };
    let mut n = 0u64;
    let mut seen = 0u64;
    let read = sub.each(|name, _| {
        if show_hidden || !(kinds::dotted(name) || hidden.contains(name)) {
            n += 1;
        }
        seen += 1;
        !seen.is_multiple_of(512) || !stop()
    });
    read.ok().map(|_| n)
}

/// Names listed in a folder's `.hidden` file, as other file managers do it.
pub fn hidden_names(dir: &Dir) -> HashSet<OsString> {
    let mut raw = Vec::new();
    if let Ok((f, _)) = dir.open_file(OsStr::new(".hidden")) {
        let _ = f.take(256 * 1024).read_to_end(&mut raw);
    }
    raw.split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
        .filter(|l| !l.is_empty())
        .map(|l| OsString::from_vec(l.to_vec()))
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum By {
    Name,
    Size,
    Date,
    Type,
}

pub struct Sort {
    by: By,
    ascending: bool,
    folders_first: bool,
}

impl Sort {
    fn from(req: &Value) -> Sort {
        Sort {
            by: match req["sort"].as_str() {
                Some("size") => By::Size,
                Some("date") => By::Date,
                Some("type") => By::Type,
                _ => By::Name,
            },
            ascending: req["ascending"].as_bool().unwrap_or(true),
            folders_first: req["folders_first"].as_bool().unwrap_or(true),
        }
    }
}

/// Everything the order depends on.
struct Key {
    name: OsString,
    folded: String,
    shown: String,
    is_dir: bool,
    size: u64,
    date: i64,
    kind: String,
}

impl Key {
    fn new(name: OsString, shown: String, is_dir: bool, size: u64, date: i64, by: By) -> Key {
        let kind = if by == By::Type && !is_dir {
            let mime = kinds::mime_of_name(OsStr::new(&shown));
            format!("{} {}", kinds::kind_of(OsStr::new(&shown), mime), mime)
        } else {
            String::new()
        };
        Key {
            folded: fold(&shown),
            name,
            shown,
            is_dir,
            size,
            date,
            kind,
        }
    }

    fn cmp(&self, o: &Key, s: &Sort) -> Ordering {
        if s.folders_first && self.is_dir != o.is_dir {
            return o.is_dir.cmp(&self.is_dir);
        }
        let main = match s.by {
            By::Name => Ordering::Equal,
            By::Size => self.size.cmp(&o.size),
            By::Date => self.date.cmp(&o.date),
            By::Type => self.kind.cmp(&o.kind),
        };
        let turn = |c: Ordering| if s.ascending { c } else { c.reverse() };
        let name = natural_cmp(&self.folded, &o.folded)
            .then_with(|| natural_cmp(&self.shown, &o.shown))
            .then_with(|| self.name.cmp(&o.name));
        // Within the same size, date or type names always run from A to Z.
        turn(main).then(if s.by == By::Name { turn(name) } else { name })
    }
}

/// Emits rows in batches: a first screenful at once, then larger ones.
pub struct Batches<'a> {
    job: &'a Job,
    rows: Vec<Value>,
    size: usize,
    pub sent: usize,
}

impl<'a> Batches<'a> {
    pub fn new(job: &'a Job, first: usize) -> Self {
        Batches {
            job,
            rows: Vec::new(),
            size: first,
            sent: 0,
        }
    }

    pub fn push(&mut self, row: Value) {
        self.rows.push(row);
        if self.rows.len() >= self.size {
            self.flush();
            self.size = 400;
        }
    }

    pub fn flush(&mut self) {
        if !self.rows.is_empty() {
            self.sent += self.rows.len();
            let rows = std::mem::take(&mut self.rows);
            self.job.emit(&json!({"type": "entries", "entries": rows}));
        }
    }
}

const FIRST: usize = 60;

pub fn run(job: &Job, req: &Value) -> Res<Value> {
    let id = req["dir"].as_str().unwrap_or("");
    let sort = Sort::from(req);
    if id == ids::TRASH {
        return run_trash(job, &sort);
    }
    let show_hidden = req["show_hidden"].as_bool().unwrap_or(false);
    let path = ids::decode(id)?;
    let fail = |e: std::io::Error| Error::io(&e, &ids::name_label(&path));
    let dir = Dir::open(&path).map_err(fail)?;
    let hidden = hidden_names(&dir);
    let is_hidden = |n: &OsStr| kinds::dotted(n) || hidden.contains(n);

    // Names first. Only an order by size or date needs to look at every item
    // before the first batch can go out.
    let mut found: Vec<(OsString, u8)> = Vec::new();
    dir.each(|n, t| {
        if show_hidden || !is_hidden(n) {
            found.push((n.to_os_string(), t));
        }
        !job.cancelled()
    })
    .map_err(fail)?;
    let stat_all = matches!(sort.by, By::Size | By::Date);
    let mut keys = Vec::with_capacity(found.len());
    for (name, t) in found {
        job.check()?;
        let shown = label(&name);
        let (is_dir, size, date) = match t {
            libc::DT_DIR if !stat_all => (true, 0, 0),
            libc::DT_REG if !stat_all => (false, 0, 0),
            _ => match Row::read(&dir, &name) {
                Some(r) => (r.is_dir, r.size, r.modified),
                None => continue,
            },
        };
        keys.push(Key::new(name, shown, is_dir, size, date, sort.by));
    }
    keys.sort_by(|a, b| a.cmp(b, &sort));

    let mut out = Batches::new(job, FIRST);
    for k in &keys {
        job.check()?;
        if let Some(row) = Row::read(&dir, &k.name) {
            out.push(row.json(
                &dir,
                &path.join(&k.name),
                is_hidden(&k.name),
                show_hidden,
                &|| job.cancelled(),
            ));
        }
    }
    job.check()?;
    out.flush();
    Ok(json!({"count": out.sent}))
}

/// The Entry of something in the trash: named as before, dated both ways.
pub fn trash_entry(job: &Job, item: &trash::Trashed) -> Option<Value> {
    let files = Dir::open(&item.root.join("files")).ok()?;
    let row = Row::read(&files, &item.name)?;
    let shown = item.label();
    let mut v = row.json(&files, &item.path(), false, false, &|| job.cancelled());
    if !row.is_dir && !row.broken {
        // The name inside the trash may have been changed; judge by the old.
        let name = OsStr::new(&shown);
        let mime = kinds::mime_of_name(name);
        v["mime"] = json!(mime);
        v["kind"] = json!(kinds::kind_of(name, mime));
    }
    v["name"] = json!(shown);
    v["origin"] = json!(item
        .original
        .as_deref()
        .and_then(Path::parent)
        .map(util::folder_label)
        .unwrap_or_default());
    v["deleted"] = json!(item.deleted);
    Some(v)
}

fn run_trash(job: &Job, sort: &Sort) -> Res<Value> {
    let mut rows = Vec::new();
    for item in trash::list() {
        job.check()?;
        let Some(v) = trash_entry(job, &item) else {
            continue;
        };
        let key = Key::new(
            item.name.clone(),
            item.label(),
            v["is_dir"] == json!(true),
            v["size"].as_u64().unwrap_or(0),
            // In the trash the date that matters is when it got there.
            item.deleted,
            sort.by,
        );
        rows.push((key, v));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0, sort));
    let mut out = Batches::new(job, FIRST);
    for (_, v) in rows {
        job.check()?;
        out.push(v);
    }
    out.flush();
    Ok(json!({"count": out.sent}))
}

/// Natural comparison: "file2" before "file10".
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let run = |s: &[u8], i: usize| {
        i + s[i..]
            .iter()
            .position(|c| !c.is_ascii_digit())
            .unwrap_or(s.len() - i)
    };
    let (mut i, mut j) = (0, 0);
    loop {
        match (a.get(i), b.get(j)) {
            (None, None) => return a.cmp(b), // "a1" and "a01"
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (ei, ej) = (run(a, i), run(b, j));
                let trim = |s: &[u8]| s.iter().position(|&c| c != b'0').unwrap_or(s.len());
                let (na, nb) = (&a[i..ei], &b[j..ej]);
                let (na, nb) = (&na[trim(na)..], &nb[trim(nb)..]);
                let c = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
                if c != Ordering::Equal {
                    return c;
                }
                (i, j) = (ei, ej);
            }
            // UTF-8 sorts bytewise as its characters do.
            (Some(x), Some(y)) if x == y => (i, j) = (i + 1, j + 1),
            (Some(x), Some(y)) => return x.cmp(y),
        }
    }
}

/// Lowercase Latin letters with an accent and the plain letter they match.
const ACCENTS: [(&str, char); 19] = [
    ("àáâãäåāăąǎ", 'a'),
    ("çćĉċč", 'c'),
    ("ďđ", 'd'),
    ("èéêëēĕėęě", 'e'),
    ("ĝğġģ", 'g'),
    ("ĥħḥ", 'h'),
    ("ìíîïĩīĭįı", 'i'),
    ("ĵ", 'j'),
    ("ķ", 'k'),
    ("ĺļľŀł", 'l'),
    ("ñńņň", 'n'),
    ("òóôõöøōŏőơ", 'o'),
    ("ŕŗř", 'r'),
    ("śŝşšșṣ", 's'),
    ("ţťŧț", 't'),
    ("ùúûüũūŭůűųư", 'u'),
    ("ŵ", 'w'),
    ("ýÿŷ", 'y'),
    ("źżž", 'z'),
];

/// Lowercase without accents, for sorting and searching.
pub fn fold(s: &str) -> String {
    let lower = s.to_lowercase();
    if lower.is_ascii() {
        return lower;
    }
    lower
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| {
            if c.is_ascii() {
                return c;
            }
            ACCENTS
                .iter()
                .find(|(set, _)| set.contains(c))
                .map_or(c, |(_, plain)| *plain)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    #[test]
    fn natural_order() {
        let mut v = ["file10", "file2", "file02", "a", "file", "file2b", "é", "z"].map(fold);
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            ["a", "e", "file", "file02", "file2", "file2b", "file10", "z"]
        );
    }

    #[test]
    fn order_is_total() {
        let set = [
            "a1", "a01", "a001b", "a1b", "a", "1", "01", "1a", "", "a-1", "a10", "ä1",
        ];
        for a in set {
            for b in set {
                assert_eq!(natural_cmp(a, b), natural_cmp(b, a).reverse());
                for c in set {
                    if natural_cmp(a, b).is_le() && natural_cmp(b, c).is_le() {
                        assert!(natural_cmp(a, c).is_le(), "{a} {b} {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn folding() {
        assert_eq!(fold("Ödev İstanbul"), "odev istanbul");
        assert!(kinds::dotted(OsStr::from_bytes(b".\xff")));
    }
}
