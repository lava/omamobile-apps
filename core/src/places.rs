// Derived from Loaf (https://github.com/m-uvex/loaf-fm), src/xdg.rs.
// Copyright (c) 2026 Musa Murad and Loaf contributors. MIT, see
// docs/LICENSE.loaf. Changed for Omafiles.
//! Places, bookmarks and the way up from a folder.

use crate::error::{Error, Res};
use crate::ids::{self, label, name_label};
use crate::{sys, trash, util};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

const ROOT_LABEL: &str = "File system";

/// Reads `XDG_MUSIC_DIR="$HOME/Musik"` lines.
fn parse_user_dirs(content: &[u8], home: &Path) -> Vec<(Vec<u8>, PathBuf)> {
    let mut out = Vec::new();
    for line in content.split(|&b| b == b'\n') {
        let line = line.trim_ascii();
        let Some(eq) = line.iter().position(|&b| b == b'=') else {
            continue;
        };
        let Some(key) = line[..eq]
            .strip_prefix(b"XDG_")
            .and_then(|k| k.trim_ascii().strip_suffix(b"_DIR"))
        else {
            continue;
        };
        let v = line[eq + 1..].trim_ascii();
        let v = v.strip_prefix(b"\"").unwrap_or(v);
        let v = v.strip_suffix(b"\"").unwrap_or(v);
        let text = |b: &[u8]| OsString::from_vec(b.to_vec());
        let path = match v.strip_prefix(b"$HOME") {
            Some(rest) => home.join(text(rest.strip_prefix(b"/").unwrap_or(rest))),
            None if v.starts_with(b"/") => PathBuf::from(text(v)),
            None => continue,
        };
        out.push((key.to_vec(), path.components().collect()));
    }
    out
}

pub fn places() -> Value {
    let home = util::home();
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut out: Vec<Value> = Vec::new();
    let mut add = |path: PathBuf, text: String, kind: &str| -> bool {
        if seen.contains(&path) || !path.is_dir() {
            return false;
        }
        out.push(json!({"id": ids::encode(&path), "label": text, "kind": kind}));
        seen.push(path);
        true
    };
    add(home.clone(), "Home".into(), "home");
    let raw = util::read_small(&util::config_home().join("user-dirs.dirs")).unwrap_or_default();
    let user = parse_user_dirs(&raw, &home);
    for (key, name, kind) in [
        ("DOCUMENTS", "Documents", "documents"),
        ("DOWNLOAD", "Downloads", "downloads"),
        ("MUSIC", "Music", "music"),
        ("PICTURES", "Pictures", "pictures"),
        ("VIDEOS", "Videos", "videos"),
    ] {
        // A folder set to $HOME itself is switched off, and `seen` has home.
        let path = user
            .iter()
            .find(|(k, _)| k == key.as_bytes())
            .map_or_else(|| home.join(name), |(_, p)| p.clone());
        let text = name_label(&path);
        add(path, text, kind);
    }
    for name in ["Projects", "projects", "Code", "code", "Dev", "dev", "src"] {
        if add(home.join(name), name.into(), "projects") {
            break;
        }
    }
    let mut drives = Vec::new();
    for m in util::mounts().into_iter().filter(|m| m.is_drive()) {
        if add(m.path.clone(), name_label(&m.path), "drive") {
            drives.push(m);
        }
    }
    for path in bookmarks() {
        let text = name_label(&path);
        add(path, text, "bookmark");
    }
    add("/".into(), ROOT_LABEL.into(), "root");
    for m in drives {
        // A server that is gone would block here for minutes.
        if let Some((free, total)) = (!m.is_network()).then(|| sys::space(&m.path)).flatten() {
            let id = json!(ids::encode(&m.path));
            if let Some(v) = out.iter_mut().find(|v| v["id"] == id) {
                v["free"] = json!(free);
                v["total"] = json!(total);
            }
        }
    }
    out.push(json!({"id": ids::TRASH, "label": "Trash", "kind": "trash"}));
    json!({"places": out})
}

/// The place a folder belongs to: the closest of home, a drive and `/`.
fn base_of(path: &Path) -> (PathBuf, String) {
    let home = util::home();
    let mut best = (PathBuf::from("/"), ROOT_LABEL.to_string());
    let drives = util::mounts().into_iter().filter(|m| m.is_drive());
    for p in drives.map(|m| m.path).chain([home.clone()]) {
        if path.starts_with(&p) && p.as_os_str().len() > best.0.as_os_str().len() {
            let text = if p == home {
                "Home".into()
            } else {
                name_label(&p)
            };
            best = (p, text);
        }
    }
    best
}

pub fn crumbs(id: &str) -> Res<Value> {
    let trash_crumb = json!({"id": ids::TRASH, "label": "Trash"});
    if id == ids::TRASH {
        return Ok(json!({"crumbs": [trash_crumb]}));
    }
    let path = ids::decode(id)?;
    let (mut cur, mut out) = match trash::root_of(&path) {
        Some(root) => (root.join("files"), vec![trash_crumb]),
        None => {
            let (base, text) = base_of(&path);
            let first = json!({"id": ids::encode(&base), "label": text});
            (base, vec![first])
        }
    };
    if let Ok(rest) = path.strip_prefix(cur.clone()) {
        for part in rest {
            cur.push(part);
            // Directly in the trash the original name is shown.
            let text = trash::find(&cur).map_or_else(|| label(part), |t| t.label());
            out.push(json!({"id": ids::encode(&cur), "label": text}));
        }
    }
    Ok(json!({"crumbs": out}))
}

/// One step up within the same place, so that it agrees with the crumbs.
pub fn parent(id: &str) -> Res<Value> {
    if id == ids::TRASH {
        return Ok(json!({"id": null}));
    }
    let path = ids::decode(id)?;
    let up = path.parent();
    if let Some(root) = trash::root_of(&path) {
        let files = root.join("files");
        return Ok(match up {
            Some(p) if p != files && path != files => json!({"id": ids::encode(p)}),
            _ => json!({"id": ids::TRASH}),
        });
    }
    let top = base_of(&path).0 == path;
    Ok(json!({"id": up.filter(|_| !top).map(ids::encode)}))
}

fn bookmarks_file() -> PathBuf {
    util::config_home().join("gtk-3.0/bookmarks")
}

/// The local folder of a bookmark line: `file:///path optional label`.
fn bookmark_path(line: &[u8]) -> Option<PathBuf> {
    let uri = line.trim_ascii().split(|&b| b == b' ').next()?;
    let path = PathBuf::from(ids::decode_lenient(uri.strip_prefix(b"file://")?));
    (path.is_absolute() && !path.as_os_str().as_bytes().contains(&0))
        .then(|| path.components().collect())
}

fn bookmarks() -> Vec<PathBuf> {
    let raw = util::read_small(&bookmarks_file()).unwrap_or_default();
    raw.split(|&b| b == b'\n')
        .filter_map(bookmark_path)
        .collect()
}

/// Edits the bookmarks as bytes: lines of other programs, network addresses
/// among them, stay exactly as they are.
pub fn set_bookmark(id: &str, on: bool) -> Res<Value> {
    let path = ids::decode(id)?;
    let file = bookmarks_file();
    let fail = |e: io::Error| Error::io(&e, "bookmarks");
    let raw = util::read_small(&file).map_err(fail)?;
    let new = edit_bookmarks(&raw, &path, on);
    if on && !path.is_dir() {
        return Err(Error::unsupported("Only folders can be bookmarked."));
    }
    if new != raw {
        util::write_atomic(&file, &new).map_err(fail)?;
    }
    Ok(json!({}))
}

fn edit_bookmarks(raw: &[u8], path: &Path, on: bool) -> Vec<u8> {
    let is_it = |l: &[u8]| bookmark_path(l).as_deref() == Some(path);
    let lines = || raw.split_inclusive(|&b| b == b'\n');
    if !on {
        return lines().filter(|l| !is_it(l)).collect::<Vec<_>>().concat();
    }
    let mut out = raw.to_vec();
    if !lines().any(is_it) {
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.push(b'\n');
        }
        out.extend_from_slice(format!("file://{}\n", ids::encode(path)).as_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_dirs() {
        let d = parse_user_dirs(
            b"# x\nXDG_MUSIC_DIR=\"$HOME/Musik\"\nXDG_VIDEOS_DIR=\"/v\"\nXDG_PICTURES_DIR=\"$HOME/\"\nXDG_DOWNLOAD_DIR=\"rel\"\n",
            Path::new("/h"),
        );
        assert_eq!(d.len(), 3);
        assert_eq!(d[0], (b"MUSIC".to_vec(), PathBuf::from("/h/Musik")));
        assert_eq!(d[2].1, Path::new("/h"));
    }

    #[test]
    fn bookmarks_keep_foreign_lines() {
        let raw = b"sftp://host/x My server\nfile:///a%20b \xff label\nfile:///c";
        let p = Path::new("/new \u{e4}");
        let added = edit_bookmarks(raw, p, true);
        assert!(added.starts_with(raw));
        assert!(added.ends_with(b"\nfile:///new%20%C3%A4\n"));
        assert_eq!(edit_bookmarks(&added, p, true), added);
        let gone = edit_bookmarks(&added, Path::new("/a b"), false);
        assert_eq!(
            gone,
            b"sftp://host/x My server\nfile:///c\nfile:///new%20%C3%A4\n"
        );
    }
}
