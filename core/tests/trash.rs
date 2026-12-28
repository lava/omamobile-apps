//! The trash: home's, a drive's, restoring and emptying.

mod common;
use common::*;
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::Path;

fn trash(p: &[&Path]) -> Value {
    json!({"op": "trash", "ids": ids(p)})
}
fn empty(e: &Env) {
    let done = run(json!({"op": "empty_trash", "confirmed": true}));
    assert_eq!(done["failed"], json!([]), "{done}");
    let t = e.home.join(".local/share/Trash");
    if t.exists() {
        assert!(names(&t.join("files")).is_empty() && names(&t.join("info")).is_empty());
    }
}
fn restore(rows: &[Value]) -> Value {
    let ids: Vec<_> = rows.iter().map(|r| r["id"].clone()).collect();
    json!({"op": "restore", "ids": ids})
}

#[test]
fn there_and_back() {
    let (e, _g) = env();
    empty(e);
    let d = e.dir();
    let raw = d.join(OsStr::from_bytes(b"100% \xff.txt"));
    write(&raw, "raw");
    write(&d.join("dir/in"), "in");
    symlink("dir", d.join("link")).unwrap();
    let done = run(trash(&[&raw, &d.join("dir"), &d.join("link")]));
    assert_ok(&done, 3);
    assert!(names(&d).is_empty());

    let rows = list("trash:", json!({}));
    assert_eq!(row_names(&rows), ["dir", "link", "100% \u{fffd}.txt"]);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    for r in &rows {
        assert_eq!(
            r["origin"],
            format!("~/{}", d.file_name().unwrap().to_str().unwrap())
        );
        assert!((now - r["deleted"].as_i64().unwrap()).abs() < 60, "{r}");
    }
    // Inside the trash one can look around and find the way back.
    let inside = list(rows[0]["id"].as_str().unwrap(), json!({}));
    assert_eq!(row_names(&inside), ["in"]);
    let crumbs = call(json!({"op": "crumbs", "id": inside[0]["id"]}));
    let labels: Vec<_> = crumbs["crumbs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["label"])
        .collect();
    assert_eq!(labels, ["Trash", "dir", "in"]);
    assert_eq!(
        call(json!({"op": "parent", "id": inside[0]["id"]}))["id"],
        rows[0]["id"]
    );
    assert_eq!(
        call(json!({"op": "parent", "id": rows[0]["id"]}))["id"],
        "trash:"
    );

    // The folder they were in is gone as well.
    fs::remove_dir(&d).unwrap();
    assert_ok(&run(restore(&rows)), 3);
    assert_eq!(read(&raw), "raw");
    assert_eq!(read(&d.join("dir/in")), "in");
    assert_eq!(fs::read_link(d.join("link")).unwrap(), Path::new("dir"));
    assert!(names(&e.home.join(".local/share/Trash/info")).is_empty());
    // Undoing the restore trashes them again.
    assert_ok(&run(json!({"op": "undo"})), 3);
    assert!(names(&d).is_empty());
    assert_eq!(list("trash:", json!({})).len(), 3);
}

#[test]
fn undo_and_same_names() {
    let (e, _g) = env();
    empty(e);
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("same.txt"), "a");
    write(&b.join("same.txt"), "b");
    assert_ok(&run(trash(&[&a.join("same.txt"), &b.join("same.txt")])), 2);
    assert_eq!(
        row_names(&list("trash:", json!({}))),
        ["same.txt", "same.txt"]
    );
    let info = call(json!({"op": "undo_info"}));
    assert_eq!(info, json!({"available": true, "label": "Delete 2 items"}));
    assert_ok(&run(json!({"op": "undo"})), 2);
    assert_eq!(
        (read(&a.join("same.txt")), read(&b.join("same.txt"))),
        ("a".into(), "b".into())
    );

    // The name is taken by the time of the undo: nothing is replaced.
    assert_ok(&run(trash(&[&a.join("same.txt")])), 1);
    write(&a.join("same.txt"), "newer");
    let undone = run(json!({"op": "undo"}));
    assert_eq!(undone["failed"][0]["code"], "exists");
    assert_eq!(read(&a.join("same.txt")), "newer");
    assert_eq!(list("trash:", json!({})).len(), 1);
}

#[test]
fn undo_does_not_restore_a_stranger() {
    let (e, _g) = env();
    empty(e);
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("n"), "a");
    write(&b.join("n"), "b");
    assert_ok(&run(trash(&[&a.join("n")])), 1);
    // Another program empties the trash and trashes something else.
    let t = e.home.join(".local/share/Trash");
    fs::remove_file(t.join("files/n")).unwrap();
    fs::remove_file(t.join("info/n.trashinfo")).unwrap();
    fs::rename(b.join("n"), t.join("files/n")).unwrap();
    write(
        &t.join("info/n.trashinfo"),
        format!(
            "[Trash Info]\nPath={}\nDeletionDate=2020-01-01T00:00:00\n",
            id(&b.join("n"))
        ),
    );
    let undone = run(json!({"op": "undo"}));
    assert_eq!(undone["failed"][0]["code"], "not_found");
    assert!(names(&a).is_empty());
    assert_eq!(read(&t.join("files/n")), "b");
}

#[test]
fn restore_onto_an_existing_name_asks() {
    let (e, _g) = env();
    empty(e);
    let d = e.dir();
    let again = || {
        write(&d.join("f.txt"), "old");
        assert_ok(&run(trash(&[&d.join("f.txt")])), 1);
        write(&d.join("f.txt"), "new");
        list("trash:", json!({}))
    };
    let rows = again();
    let done = run_answering(restore(&rows), &[ans("skip")]);
    assert_eq!(done["skipped"], 1);
    assert_eq!(list("trash:", json!({})).len(), 1); // with its record
    assert_ok(&run_answering(restore(&rows), &[ans("keep_both")]), 1);
    assert_eq!(read(&d.join("f.txt")), "new");
    assert_eq!(read(&d.join("f (2).txt")), "old");
    assert_ok(&run_answering(restore(&again()), &[ans("replace")]), 1);
    assert_eq!(read(&d.join("f.txt")), "old");
    // The replaced one took its place in the trash.
    let rows = list("trash:", json!({}));
    assert_eq!(row_names(&rows), ["f.txt"]);
    assert_eq!(
        rows[0]["origin"],
        format!("~/{}", d.file_name().unwrap().to_str().unwrap())
    );
    let t = e.home.join(".local/share/Trash");
    assert_eq!(
        (names(&t.join("files")).len(), names(&t.join("info")).len()),
        (1, 1)
    );
    empty(e);

    // Folders can be merged; what is skipped stays in the trash.
    write(&d.join("dir/both"), "old");
    write(&d.join("dir/a"), "a");
    assert_ok(&run(trash(&[&d.join("dir")])), 1);
    write(&d.join("dir/both"), "new");
    let rows = list("trash:", json!({}));
    let done = run_answering(restore(&rows), &[ans("merge"), ans("skip")]);
    assert_eq!((&done["ok"], &done["skipped"]), (&json!(1), &json!(1)));
    assert_eq!(names(&d.join("dir")), ["a", "both"]);
    assert_eq!(read(&d.join("dir/both")), "new");
    let left = list("trash:", json!({}));
    assert_eq!(row_names(&left), ["dir"]);
    assert_ne!(left[0]["origin"], "");
}

#[test]
fn emptying_removes_locked_folders_but_follows_no_link() {
    let (e, _g) = env();
    empty(e);
    let d = e.dir();
    write(&d.join("precious/f"), "p");
    write(&d.join("t/none/f"), "1");
    write(&d.join("t/ro/f"), "1");
    symlink(d.join("precious"), d.join("t/ro/link")).unwrap();
    symlink(d.join("precious"), d.join("link")).unwrap();
    chmod(&d.join("t/ro"), 0o555);
    chmod(&d.join("t/none"), 0);
    assert_ok(&run(trash(&[&d.join("t"), &d.join("link")])), 2);
    assert_eq!(list("trash:", json!({})).len(), 2);
    let done = run(json!({"op": "empty_trash", "confirmed": true}));
    assert_ok(&done, 2);
    assert_eq!(done["undoable"], false);
    assert!(list("trash:", json!({})).is_empty());
    assert_eq!(read(&d.join("precious/f")), "p");
}

#[test]
fn odd_records() {
    let (e, _g) = env();
    empty(e);
    let t = e.home.join(".local/share/Trash");
    write(&t.join("files/orphan"), "o");
    write(&t.join("files/climbs"), "c");
    write(
        &t.join("info/climbs.trashinfo"),
        "[Trash Info]\nPath=/tmp/../etc/x\nDeletionDate=2020-01-01T00:00:00\n",
    );
    let rows = list("trash:", json!({}));
    assert_eq!(row_names(&rows), ["climbs", "orphan"]);
    let done = run(restore(&rows));
    assert_eq!(done["failed"].as_array().unwrap().len(), 2);
    assert_eq!(names(&t.join("files")), ["climbs", "orphan"]);
    // Not an item of the trash at all.
    let d = e.dir();
    write(&d.join("f"), "x");
    let done = run(json!({"op": "restore", "ids": ids(&[&d.join("f")])}));
    assert_eq!(done["failed"][0]["code"], "not_found");
    // Trashing what is in the trash is refused; deleting drops the record.
    assert_eq!(
        run(trash(&[&t.join("files/orphan")]))["failed"][0]["code"],
        "unsupported"
    );
    let req = json!({"op": "delete", "ids": ids(&[&t.join("files/climbs")]), "confirmed": true});
    assert_ok(&run(req), 1);
    assert!(names(&t.join("info")).is_empty());
    let req = json!({"op": "delete", "ids": ids(&[&t.join("files")]), "confirmed": true});
    assert_eq!(run(req)["ok"], 0);
    empty(e);
}

#[test]
fn long_names_fit_with_their_record() {
    let (e, _g) = env();
    empty(e);
    let d = e.dir();
    let name = "ä".repeat(125) + ".txt";
    write(&d.join(&name), "long");
    assert_ok(&run(trash(&[&d.join(&name)])), 1);
    let rows = list("trash:", json!({}));
    assert_eq!(row_names(&rows), [name.as_str()]);
    assert_ok(&run(restore(&rows)), 1);
    assert_eq!(read(&d.join(&name)), "long");
}

#[test]
fn each_drive_has_its_own_trash() {
    let (e, _g) = env();
    empty(e);
    let Some(o) = e.other_dir() else { return };
    let top = e.other.as_deref().unwrap();
    let uid = unsafe { libc::getuid() };
    write(&o.join("f"), "f");
    assert_ok(&run(trash(&[&o.join("f")])), 1);
    let mine = top.join(format!(".Trash-{uid}"));
    assert_eq!(read(&mine.join("files/f")), "f");
    let rel = o.strip_prefix(top).unwrap().join("f");
    let info = read(&mine.join("info/f.trashinfo"));
    assert!(
        info.contains(&format!("\nPath={}\n", rel.display())),
        "{info}"
    );
    let rows = list("trash:", json!({}));
    assert_eq!(row_names(&rows), ["f"]);
    assert_eq!(rows[0]["origin"], o.to_str().unwrap());
    assert_ok(&run(restore(&rows)), 1);
    assert_eq!(read(&o.join("f")), "f");

    // A planted record must not lead off the drive, by path or by link.
    let out = e.dir();
    symlink(&out, top.join("way-out")).unwrap();
    write(&mine.join("files/evil"), "e");
    write(
        &mine.join("info/evil.trashinfo"),
        "[Trash Info]\nPath=way-out/evil\n",
    );
    write(&mine.join("files/evil2"), "e");
    write(
        &mine.join("info/evil2.trashinfo"),
        format!("[Trash Info]\nPath={}\n", id(&out.join("evil2"))),
    );
    let done = run(restore(&list("trash:", json!({}))));
    assert_eq!(done["failed"].as_array().unwrap().len(), 2, "{done}");
    assert!(names(&out).is_empty());
    fs::remove_file(top.join("way-out")).unwrap();

    // The shared kind is used only when it is sticky and no link.
    let shared = top.join(".Trash");
    fs::create_dir(&shared).unwrap();
    write(&o.join("g"), "g");
    assert_ok(&run(trash(&[&o.join("g")])), 1);
    assert!(mine.join("files/g").exists());
    chmod(&shared, 0o1777);
    write(&o.join("h"), "h");
    assert_ok(&run(trash(&[&o.join("h")])), 1);
    assert!(shared.join(format!("{uid}/files/h")).exists());
    assert_eq!(list("trash:", json!({})).len(), 4); // both are looked at

    // A `files` that is a link is never emptied through.
    write(&out.join("precious"), "p");
    fs::remove_dir_all(&mine).unwrap();
    fs::create_dir_all(mine.join("info")).unwrap();
    symlink(&out, mine.join("files")).unwrap();
    empty(e);
    assert_eq!(read(&out.join("precious")), "p");
    assert!(names(&shared.join(format!("{uid}/files"))).is_empty());
    fs::remove_dir_all(&shared).unwrap();
    fs::remove_dir_all(&mine).unwrap();
}
