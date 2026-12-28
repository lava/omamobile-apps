//! Ways in which files could get lost although nobody chose that.

mod common;
use common::*;
use omafiles_core::testing::knobs;
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{mpsc, Mutex};

fn copy(from: &[&Path], to: &Path) -> Value {
    json!({"op": "copy", "ids": ids(from), "dest": id(to)})
}
fn mv(from: &[&Path], to: &Path) -> Value {
    json!({"op": "move", "ids": ids(from), "dest": id(to)})
}
fn trash(what: &[&Path]) -> Value {
    json!({"op": "trash", "ids": ids(what)})
}
fn undo() -> Value {
    run(json!({"op": "undo"}))
}
fn empty() {
    run(json!({"op": "empty_trash", "confirmed": true}));
}
fn trashed(e: &Env) -> PathBuf {
    e.home.join(".local/share/Trash/files")
}

/// Runs a job that waits while `f` looks at an event.
fn run_held(v: Value, f: impl FnMut(&Value) + Send + 'static) -> Value {
    let (tx, rx) = mpsc::channel();
    let f = Mutex::new(f);
    omafiles_core::start(&v.to_string(), move |_, s| {
        let v: Value = serde_json::from_str(s).unwrap();
        (f.lock().unwrap())(&v);
        if v["type"] == "done" {
            tx.send(v).unwrap();
        }
    });
    rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap()
}

#[test]
fn a_replaced_item_is_kept_and_undo_brings_it_back() {
    let (e, _g) = env();
    for plain in [false, true] {
        for moving in [false, true] {
            let mut places = vec![(e.dir(), e.dir())];
            if let (Some(o), Some(p)) = (e.other_dir(), e.other_dir()) {
                places.extend([(e.dir(), o), (p, e.dir())]);
            }
            for (a, b) in &places {
                empty();
                write(&a.join("f"), "new");
                write(&b.join("f"), "old");
                write(&a.join("d/in"), "new");
                write(&b.join("d/was"), "old");
                let what = [&*a.join("f"), &*a.join("d")];
                let req = if moving { mv(&what, b) } else { copy(&what, b) };
                knobs::PLAIN_RENAME.store(plain, SeqCst);
                let done = run_answering(req, &[ans("replace"), ans("replace")]);
                assert_ok(&done, 2);
                assert_eq!(names(b), ["d", "f"]);
                assert_eq!(
                    (read(&b.join("f")), names(&b.join("d"))),
                    ("new".into(), vec!["in".into()])
                );
                assert_eq!(row_names(&list("trash:", json!({}))), ["d", "f"]);
                assert_ok(&undo(), 2);
                knobs::PLAIN_RENAME.store(false, SeqCst);
                assert_eq!(read(&b.join("f")), "old");
                assert_eq!(read(&b.join("d/was")), "old");
                assert_eq!(names(&b.join("d")), ["was"]);
                assert_eq!(read(&a.join("f")), "new");
                assert_eq!(read(&a.join("d/in")), "new");
                for d in [a, b] {
                    assert_eq!(names(d), ["d", "f"]);
                }
            }
        }
    }
}

#[test]
fn undo_does_not_leave_neither_version() {
    let (e, _g) = env();
    empty();
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("f"), "new");
    write(&b.join("f"), "old");
    assert_ok(
        &run_answering(copy(&[&a.join("f")], &b), &[ans("replace")]),
        1,
    );
    empty(); // the old one is gone for good now
    assert_eq!(undo()["failed"][0]["code"], "not_found");
    assert_eq!(read(&b.join("f")), "new");
}

#[test]
fn replace_all_does_not_replace_what_the_job_brought_itself() {
    let (e, _g) = env();
    for moving in [false, true] {
        let (a, b) = (e.dir(), e.dir());
        for (n, d) in ["p", "q"].iter().enumerate() {
            write(&a.join(d).join("IMG.jpg"), n.to_string());
            write(&a.join(d).join("dir/f"), n.to_string());
        }
        write(&b.join("IMG.jpg"), "old");
        write(&b.join("other/dir/f"), "old");
        let req = |what: &[&Path], to: &Path| if moving { mv(what, to) } else { copy(what, to) };
        let what = [&*a.join("p/IMG.jpg"), &*a.join("q/IMG.jpg")];
        assert_ok(&run_answering(req(&what, &b), &[ans_all("replace")]), 2);
        assert_eq!(read(&b.join("IMG.jpg")), "0");
        assert_eq!(read(&b.join("IMG (2).jpg")), "1");

        // The same one level down, in merged folders.
        let what = [&*a.join("p/dir"), &*a.join("q/dir")];
        let answers = [ans_all("merge"), ans_all("replace")];
        assert_ok(&run_answering(req(&what, &b.join("other")), &answers), 2);
        assert_eq!(read(&b.join("other/dir/f")), "0");
        assert_eq!(read(&b.join("other/dir/f (2)")), "1");
    }
}

#[test]
fn files_added_to_a_folder_being_replaced_are_kept() {
    let (e, _g) = env();
    empty();
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("d/f"), "new");
    write(&b.join("d/f"), "old");
    let late = b.join("d/late");
    *knobs::BEFORE_PUT.lock().unwrap() = Some(Box::new(move || fs::write(late, "p").unwrap()));
    assert_ok(
        &run_answering(copy(&[&a.join("d")], &b), &[ans("replace")]),
        1,
    );
    assert_eq!(read(&trashed(e).join("d/late")), "p");
}

#[test]
fn emptying_spares_what_is_trashed_meanwhile() {
    let (e, _g) = env();
    empty();
    let d = e.dir();
    let all = |sub: &str| -> Vec<PathBuf> {
        (0..20).map(|i| d.join(sub).join(format!("f{i}"))).collect()
    };
    let refs = |v: &[PathBuf]| ids(&v.iter().map(|p| &**p).collect::<Vec<_>>());
    let (junk, good) = (all("junk"), all("good"));
    for (j, g) in junk.iter().zip(&good) {
        write(j, "junk");
        write(g, "good");
    }
    assert_ok(&run(json!({"op": "trash", "ids": refs(&junk)})), 20);
    let t = trashed(e);
    let mut first = true;
    let again = json!({"op": "trash", "ids": refs(&good)});
    run_held(json!({"op": "empty_trash", "confirmed": true}), move |ev| {
        if ev["type"] == "progress" && std::mem::take(&mut first) {
            // The user takes the rest back and trashes others of these names.
            let left: Vec<_> = names(&t).iter().map(|n| t.join(n)).collect();
            run(json!({"op": "restore", "ids": refs(&left)}));
            assert_ok(&run(again.clone()), 20);
        }
    });
    let kept = names(&trashed(e));
    let good = kept.iter().filter(|n| read(&trashed(e).join(n)) == "good");
    assert_eq!(good.count(), 20);
}

#[test]
fn undo_knows_a_new_file_with_a_used_inode() {
    let (e, _g) = env();
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("f"), "x");
    for _ in 0..5 {
        assert_ok(&run(copy(&[&a.join("f")], &b)), 1);
        // Drives keep times by the tick of the kernel's clock.
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::remove_file(b.join("f")).unwrap();
        write(&b.join("f"), "written by hand");
        assert_eq!(undo()["failed"][0]["code"], "not_found");
        assert_eq!(read(&b.join("f")), "written by hand");
        fs::remove_file(b.join("f")).unwrap();
    }
}

#[test]
fn nothing_follows_the_destination_into_the_trash() {
    let (e, _g) = env();
    empty();
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("1"), "one");
    write(&a.join("2"), "two");
    write(&b.join("1"), "old");
    let done = run_with(mv(&[&a.join("1"), &a.join("2")], &b), |job, ev| {
        if ev["type"] == "ask" {
            assert_ok(&run(trash(&[&b])), 1);
            omafiles_core::answer(job, &ans("keep_both").to_string());
        }
    })
    .pop()
    .unwrap();
    assert_eq!(done["ok"], 0);
    assert_eq!(done["failed"][1]["code"], "not_found");
    assert_eq!(
        (read(&a.join("1")), read(&a.join("2"))),
        ("one".into(), "two".into())
    );
}

#[test]
fn a_folder_that_cannot_leave_its_place_is_replaced_all_the_same() {
    let (e, _g) = env();
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("d/f"), "new");
    fs::create_dir(b.join("d")).unwrap();
    chmod(&b.join("d"), 0o555);
    knobs::PLAIN_RENAME.store(true, SeqCst);
    let done = run_answering(mv(&[&a.join("d")], &b), &[ans("replace")]);
    knobs::PLAIN_RENAME.store(false, SeqCst);
    assert_ok(&done, 1);
    assert_eq!((names(&a).len(), names(&b)), (0, vec!["d".into()]));
}

#[test]
fn a_copy_of_a_file_being_written_is_not_called_good() {
    let (e, _g) = env();
    let Some(o) = e.other_dir() else { return };
    let d = e.dir();
    let size = 400 << 20;
    write(&d.join("db"), vec![b'a'; size]);
    let db = d.join("db");
    let mut first = true;
    let done = run_held(copy(&[&d.join("db")], &o), move |ev| {
        if ev["bytes"].as_u64() > Some(0) && std::mem::take(&mut first) {
            let mut f = fs::File::options().write(true).open(&db).unwrap();
            f.write_all(&vec![b'b'; size]).unwrap();
        }
    });
    let got = fs::read(o.join("db")).unwrap();
    fs::remove_file(o.join("db")).unwrap();
    fs::remove_file(d.join("db")).unwrap();
    let mixed = got.contains(&b'a') && got.contains(&b'b');
    if mixed {
        assert_eq!(done["failed"][0]["code"], "io", "{done}");
    } else {
        eprintln!("SKIPPED: copying was too fast");
    }
}

#[test]
fn nested_picks_are_one() {
    let (e, _g) = env();
    for op in ["move", "trash", "delete"] {
        let (d, to) = (e.dir(), e.dir());
        write(&d.join("x/f"), "f");
        for what in [[d.join("x/f"), d.join("x")], [d.join("x"), d.join("x/f")]] {
            write(&d.join("x/f"), "f");
            let _ = fs::remove_dir_all(to.join("x"));
            let what = [&*what[0], &*what[1]];
            let req = json!({"op": op, "ids": ids(&what), "dest": id(&to), "confirmed": true});
            assert_ok(&run(req), 1);
            assert!(names(&d).is_empty());
            assert_eq!(exists(&to.join("x/f")), op == "move");
        }
    }
}

/// Sets "user: rw, uid 1: rw, group: nothing, mask: rw".
fn set_acl(p: &Path) -> bool {
    let mut v = 2u32.to_le_bytes().to_vec();
    let none = u32::MAX;
    for (tag, perm, who) in [
        (1u16, 6u16, none),
        (2, 6, 1),
        (4, 0, none),
        (16, 6, none),
        (32, 0, none),
    ] {
        v.extend(tag.to_le_bytes());
        v.extend(perm.to_le_bytes());
        v.extend(who.to_le_bytes());
    }
    let p = std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
    let n = c"system.posix_acl_access";
    unsafe { libc::setxattr(p.as_ptr(), n.as_ptr(), v.as_ptr().cast(), v.len(), 0) == 0 }
}
fn acl(p: &Path) -> Vec<u8> {
    let p = std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
    let n = c"system.posix_acl_access";
    let mut v = vec![0; 1024];
    let len = unsafe { libc::getxattr(p.as_ptr(), n.as_ptr(), v.as_mut_ptr().cast(), v.len()) };
    v.truncate(len.max(0) as usize);
    v
}

#[test]
fn access_lists_are_kept() {
    let (e, _g) = env();
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("d/f"), "secret");
    chmod(&a.join("d/f"), 0o600);
    if !set_acl(&a.join("d/f")) || !set_acl(&a.join("d")) {
        eprintln!("SKIPPED: no access lists here");
        return;
    }
    chmod(&a.join("d"), 0o770);
    assert_ok(&run(copy(&[&a.join("d")], &b)), 1);
    for n in ["d", "d/f"] {
        assert!(!acl(&a.join(n)).is_empty());
        assert_eq!(acl(&a.join(n)), acl(&b.join(n)));
        let mode = |p: PathBuf| fs::metadata(p).unwrap().mode();
        assert_eq!(mode(a.join(n)), mode(b.join(n)));
    }
}

#[test]
fn a_long_name_that_is_no_text_can_be_trashed() {
    let (e, _g) = env();
    let d = e.dir();
    let p = d.join(OsStr::from_bytes(&[0x81; 255]));
    write(&p, "x");
    assert_ok(&run(trash(&[&p])), 1);
    assert_ok(&undo(), 1);
    assert_eq!(read(&p), "x");
}
