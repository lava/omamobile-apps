//! Copying, moving, renaming, creating and deleting.

mod common;
use common::*;
use omafiles_core::testing::knobs;
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;

fn copy(from: &[&Path], to: &Path) -> Value {
    json!({"op": "copy", "ids": ids(from), "dest": id(to)})
}
fn mv(from: &[&Path], to: &Path) -> Value {
    json!({"op": "move", "ids": ids(from), "dest": id(to)})
}
fn code(done: &Value) -> &str {
    done["failed"][0]["code"].as_str().unwrap_or("none")
}

/// A folder with a bit of everything in it.
fn tree(at: &Path) {
    write(&at.join("a.txt"), "aaa");
    write(&at.join("sub/b.txt"), "bbbb");
    write(&at.join("sub/ro/c.txt"), "c");
    fs::create_dir(at.join("empty")).unwrap();
    symlink("a.txt", at.join("link")).unwrap();
    symlink("nowhere", at.join("broken")).unwrap();
    symlink("..", at.join("sub/loop")).unwrap();
    write(&at.join(OsStr::from_bytes(b"raw-\xff\xfe")), "raw");
    chmod(&at.join("a.txt"), 0o640);
    chmod(&at.join("sub/ro"), 0o555);
}
fn check_tree(at: &Path) {
    assert_eq!(read(&at.join("a.txt")), "aaa");
    assert_eq!(
        fs::metadata(at.join("a.txt")).unwrap().mode() & 0o777,
        0o640
    );
    assert_eq!(read(&at.join("sub/b.txt")), "bbbb");
    assert_eq!(read(&at.join("sub/ro/c.txt")), "c");
    assert_eq!(
        fs::metadata(at.join("sub/ro")).unwrap().mode() & 0o777,
        0o555
    );
    assert!(at.join("empty").is_dir());
    assert_eq!(fs::read_link(at.join("link")).unwrap(), Path::new("a.txt"));
    assert_eq!(
        fs::read_link(at.join("broken")).unwrap(),
        Path::new("nowhere")
    );
    assert_eq!(fs::read_link(at.join("sub/loop")).unwrap(), Path::new(".."));
    assert_eq!(read(&at.join(OsStr::from_bytes(b"raw-\xff\xfe"))), "raw");
}

#[test]
fn copies_a_tree_and_undoes_it() {
    let (e, _g) = env();
    let d = e.dir();
    tree(&d.join("src"));
    fs::create_dir(d.join("to")).unwrap();
    let done = run(copy(&[&d.join("src")], &d.join("to")));
    assert_ok(&done, 1);
    assert_eq!(done["undoable"], true);
    check_tree(&d.join("src"));
    check_tree(&d.join("to/src"));
    assert_eq!(names(&d.join("to")), ["src"]);
    let undone = run(json!({"op": "undo"}));
    assert_ok(&undone, 1);
    assert_eq!(undone["label"], "Copy “src”");
    assert!(names(&d.join("to")).is_empty());
    check_tree(&d.join("src"));
}

#[test]
fn keeps_times() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("f"), "x");
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(d.join("f"))
        .unwrap()
        .set_modified(t)
        .unwrap();
    fs::create_dir(d.join("to")).unwrap();
    assert_ok(&run(copy(&[&d.join("f")], &d.join("to"))), 1);
    assert_eq!(fs::metadata(d.join("to/f")).unwrap().mtime(), 1_000_000_000);
}

#[test]
fn copy_into_the_own_folder_numbers_without_asking() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("a.tar.gz"), "x");
    write(&d.join("dir/in"), "y");
    let what = [&*d.join("a.tar.gz"), &*d.join("dir")];
    assert_ok(&run(copy(&what, &d)), 2);
    assert_ok(&run(copy(&what, &d)), 2);
    assert_eq!(
        names(&d),
        [
            "a (2).tar.gz",
            "a (3).tar.gz",
            "a.tar.gz",
            "dir",
            "dir (2)",
            "dir (3)"
        ]
    );
    assert_eq!(read(&d.join("dir (2)/in")), "y");
    // The same folder reached through a link is still the same folder.
    symlink(&d, e.home.join("way-round")).unwrap();
    assert_ok(&run(copy(&[&d.join("dir")], &e.home.join("way-round"))), 1);
    assert!(d.join("dir (4)").is_dir());
    fs::remove_file(e.home.join("way-round")).unwrap();
    // Moving to where it is does nothing.
    let done = run(mv(&[&d.join("dir")], &d));
    assert_eq!((&done["ok"], &done["skipped"]), (&json!(0), &json!(1)));
    assert_eq!(done["undoable"], false);
}

#[test]
fn moves_and_undoes_without_replacing() {
    let (e, _g) = env();
    let d = e.dir();
    tree(&d.join("src"));
    write(&d.join("f"), "1");
    fs::create_dir(d.join("to")).unwrap();
    assert_ok(&run(mv(&[&d.join("src"), &d.join("f")], &d.join("to"))), 2);
    assert_eq!(names(&d), ["to"]);
    check_tree(&d.join("to/src"));
    // Something new took the old name: undo leaves both alone.
    write(&d.join("f"), "new");
    let undone = run(json!({"op": "undo"}));
    assert_eq!(undone["ok"], 1);
    assert_eq!(code(&undone), "exists");
    assert_eq!(read(&d.join("f")), "new");
    assert_eq!(read(&d.join("to/f")), "1");
    check_tree(&d.join("src"));
}

#[test]
fn undo_leaves_an_item_alone_that_took_the_place() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("f"), "1");
    fs::create_dir(d.join("to")).unwrap();
    assert_ok(&run(copy(&[&d.join("f")], &d.join("to"))), 1);
    write(&d.join("to/other"), "mine");
    fs::rename(d.join("to/other"), d.join("to/f")).unwrap();
    let undone = run(json!({"op": "undo"}));
    assert_eq!(code(&undone), "not_found");
    assert_eq!(read(&d.join("to/f")), "mine");
}

/// Source and target with the same names, for conflicts.
fn clash(e: &Env) -> (PathBuf, PathBuf) {
    let (a, b) = (e.dir(), e.dir());
    for (d, s) in [(&a, "new"), (&b, "old")] {
        write(&d.join("f.txt"), s);
        write(&d.join("dir/both"), s);
        write(&d.join(format!("dir/only-{s}")), s);
        write(&d.join(format!("dir/deep/{s}")), s);
    }
    (a, b)
}

#[test]
fn each_answer_does_what_it_says() {
    let (e, _g) = env();
    for moving in [false, true] {
        let req = |a: &Path, b: &Path, n: &str| {
            if moving {
                mv(&[&a.join(n)], b)
            } else {
                copy(&[&a.join(n)], b)
            }
        };
        let (a, b) = clash(e);
        let done = run_answering(req(&a, &b, "f.txt"), &[ans("skip")]);
        assert_eq!((&done["ok"], &done["skipped"]), (&json!(0), &json!(1)));
        assert_eq!(read(&a.join("f.txt")), "new");
        assert_eq!(read(&b.join("f.txt")), "old");

        let done = run_answering(req(&a, &b, "f.txt"), &[ans("cancel")]);
        assert_eq!(done["cancelled"], true);
        assert_eq!(read(&b.join("f.txt")), "old");

        assert_ok(&run_answering(req(&a, &b, "f.txt"), &[ans("keep_both")]), 1);
        assert_eq!(read(&b.join("f.txt")), "old");
        assert_eq!(read(&b.join("f (2).txt")), "new");
        assert_eq!(a.join("f.txt").exists(), !moving);

        write(&a.join("f.txt"), "new");
        assert_ok(&run_answering(req(&a, &b, "f.txt"), &[ans("replace")]), 1);
        assert_eq!(read(&b.join("f.txt")), "new");
        assert_eq!(a.join("f.txt").exists(), !moving);

        let done = run_answering(req(&a, &b, "dir"), &[ans("merge"), ans("skip")]);
        assert_eq!((&done["ok"], &done["skipped"]), (&json!(1), &json!(1)));
        assert_eq!(read(&b.join("dir/both")), "old");
        assert_eq!(
            names(&b.join("dir")),
            ["both", "deep", "only-new", "only-old"]
        );
        assert_eq!(names(&b.join("dir/deep")), ["new", "old"]);
        // What was skipped stays where it was.
        assert_eq!(read(&a.join("dir/both")), "new");
        assert_eq!(a.join("dir/deep").exists(), !moving);

        assert_ok(&run_answering(req(&a, &b, "dir"), &[ans("replace")]), 1);
        assert_eq!(read(&b.join("dir/both")), "new");
        assert!(!b.join("dir/only-old").exists());
        assert_eq!(a.join("dir").exists(), !moving);
        assert_eq!(names(&b), ["dir", "f (2).txt", "f.txt"]);
    }
}

#[test]
fn undo_of_a_merge_restores_the_emptied_folders() {
    let (e, _g) = env();
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("dir/deep/new"), "n");
    write(&b.join("dir/deep/old"), "o");
    assert_ok(
        &run_answering(mv(&[&a.join("dir")], &b), &[ans("merge")]),
        1,
    );
    assert!(names(&a).is_empty());
    assert_ok(&run(json!({"op": "undo"})), 1);
    assert_eq!(read(&a.join("dir/deep/new")), "n");
    assert_eq!(names(&b.join("dir/deep")), ["old"]);
}

#[test]
fn file_replaces_folder_and_the_reverse() {
    let (e, _g) = env();
    for plain in [false, true] {
        knobs::PLAIN_RENAME.store(plain, SeqCst);
        for moving in [false, true] {
            let (a, b) = (e.dir(), e.dir());
            write(&a.join("x"), "file");
            write(&b.join("x/in"), "folder");
            write(&a.join("y/in"), "folder");
            write(&b.join("y"), "file");
            let what = [&*a.join("x"), &*a.join("y")];
            let req = if moving {
                mv(&what, &b)
            } else {
                copy(&what, &b)
            };
            let done = run_with(req, |job, ev| {
                if ev["type"] == "ask" {
                    // Merging is not possible, and the job goes on waiting.
                    assert!(!omafiles_core::answer(job, &ans("merge").to_string()));
                    assert_ne!(ev["src"]["is_dir"], ev["dst"]["is_dir"]);
                    assert!(omafiles_core::answer(job, &ans("replace").to_string()));
                }
            })
            .pop()
            .unwrap();
            assert_ok(&done, 2);
            assert_eq!(read(&b.join("x")), "file");
            assert_eq!(read(&b.join("y/in")), "folder");
            assert_eq!(names(&b), ["x", "y"]);
            assert_eq!(names(&a).len(), if moving { 0 } else { 2 });
        }
    }
    knobs::PLAIN_RENAME.store(false, SeqCst);
}

#[test]
fn answers_for_all_stay_within_their_kind() {
    let (e, _g) = env();
    let (a, b) = (e.dir(), e.dir());
    for d in [&a, &b] {
        write(&d.join("1"), d.to_str().unwrap());
        write(&d.join("2"), d.to_str().unwrap());
        write(&d.join("3dir/keep"), d.to_str().unwrap());
    }
    write(&b.join("3dir/precious"), "p");
    let what = [&*a.join("1"), &*a.join("2"), &*a.join("3dir")];
    // "Replace all" said about files must not replace the folder unasked.
    let done = run_answering(copy(&what, &b), &[ans_all("replace"), ans("merge")]);
    assert_ok(&done, 3);
    assert_eq!(read(&b.join("3dir/precious")), "p");
    assert_eq!(read(&b.join("3dir/keep")), a.to_str().unwrap());
    // Skipping is harmless and holds for everything.
    let done = run_answering(copy(&what, &b), &[ans_all("skip")]);
    assert_eq!(done["skipped"], 3);
}

#[test]
fn refuses_what_would_lose_data() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("x/x/f"), "1");
    for req in [
        copy(&[&d.join("x")], &d.join("x")),
        copy(&[&d.join("x")], &d.join("x/x")),
        mv(&[&d.join("x")], &d.join("x/x")),
        copy(&[&e.home], &d),
        mv(&[&e.home], &e.root),
        mv(&[Path::new("/")], &d),
        mv(&[&e.home.join(".local")], &d), // has the trash in it
        mv(&[Path::new("/proc")], &d),
        json!({"op": "delete", "ids": ids(&[&e.home]), "confirmed": true}),
        json!({"op": "delete", "ids": ids(&[&e.root]), "confirmed": true}),
        json!({"op": "trash", "ids": ids(&[&e.home])}),
        json!({"op": "trash", "ids": ids(&[Path::new("/dev/shm")])}),
        json!({"op": "delete", "ids": ids(&[Path::new("/dev/shm")]), "confirmed": true}),
        json!({"op": "trash", "ids": ids(&[Path::new("/")])}),
    ] {
        let done = run(req.clone());
        assert_eq!(code(&done), "unsupported", "{req} {done}");
        assert_eq!(done["ok"], 0);
    }
    for req in [
        json!({"op": "copy", "ids": ids(&[&d.join("x")]), "dest": "trash:"}),
        json!({"op": "copy", "ids": ids(&[&d.join("x")]), "dest": id(&e.home.join(".local/share/Trash/files"))}),
        json!({"op": "delete", "ids": ids(&[&d.join("x")])}),
        json!({"op": "delete", "ids": ids(&[&d.join("x")]), "confirmed": "true"}),
        json!({"op": "empty_trash"}),
        json!({"op": "copy", "ids": [], "dest": id(&d)}),
        json!({"op": "copy", "ids": ["relative"], "dest": id(&d)}),
        json!({"op": "mkdir", "dir": "trash:", "name": "x"}),
        json!({"op": "rename", "id": id(&d.join("x")), "name": "a/b"}),
        json!({"op": "nonsense"}),
    ] {
        assert!(run(req.clone()).get("error").is_some(), "{req}");
    }
    // The folder in the way contains the very item: replacing it is refused.
    let done = run_answering(mv(&[&d.join("x/x")], &d), &[ans("replace")]);
    assert_eq!(code(&done), "unsupported");
    let done = run_answering(copy(&[&d.join("x/x")], &d), &[ans("merge")]);
    assert_eq!(code(&done), "unsupported");
    assert_eq!(read(&d.join("x/x/f")), "1");
    assert_eq!(names(&d), ["x"]);
}

#[test]
fn a_name_taken_at_the_last_moment_is_not_replaced() {
    let (e, _g) = env();
    for plain in [false, true] {
        for moving in [false, true] {
            let (a, b) = (e.dir(), e.dir());
            write(&a.join("f"), "mine");
            let squat = b.join("f");
            knobs::PLAIN_RENAME.store(plain, SeqCst);
            *knobs::BEFORE_PUT.lock().unwrap() =
                Some(Box::new(move || fs::write(squat, "squatter").unwrap()));
            let what = [&*a.join("f")];
            let req = if moving {
                mv(&what, &b)
            } else {
                copy(&what, &b)
            };
            let done = run_answering(req, &[ans("keep_both")]);
            knobs::PLAIN_RENAME.store(false, SeqCst);
            assert_ok(&done, 1);
            assert_eq!(read(&b.join("f")), "squatter");
            assert_eq!(read(&b.join("f (2)")), "mine");
        }
    }
}

#[test]
fn replace_asks_again_when_the_target_changed() {
    let (e, _g) = env();
    let (a, b) = (e.dir(), e.dir());
    write(&a.join("f"), "mine");
    write(&b.join("f"), "old");
    let target = b.join("f");
    *knobs::BEFORE_PUT.lock().unwrap() = Some(Box::new(move || {
        fs::write(target, "changed since").unwrap()
    }));
    let done = run_answering(mv(&[&a.join("f")], &b), &[ans("replace"), ans("skip")]);
    assert_eq!(done["skipped"], 1);
    assert_eq!(read(&b.join("f")), "changed since");
    assert_eq!(read(&a.join("f")), "mine");
}

#[test]
fn moves_across_filesystems() {
    let (e, _g) = env();
    let Some(o) = e.other_dir() else { return };
    let d = e.dir();
    tree(&d.join("ok"));
    chmod(&d.join("ok/sub/ro"), 0o755);
    write(&d.join("f"), "x");
    let done = run(mv(&[&d.join("ok"), &d.join("f")], &o));
    assert_ok(&done, 2);
    assert!(names(&d).is_empty());
    chmod(&o.join("ok/sub/ro"), 0o555);
    check_tree(&o.join("ok"));
    chmod(&o.join("ok/sub/ro"), 0o755);
    assert_eq!(names(&o), ["f", "ok"]);
    // And all the way back.
    assert_ok(&run(json!({"op": "undo"})), 2);
    assert_eq!(names(&d), ["f", "ok"]);
    assert!(names(&o).is_empty());

    // Merge and replace across filesystems.
    write(&o.join("ok/a.txt"), "theirs");
    write(&o.join("ok/theirs"), "t");
    let done = run_answering(mv(&[&d.join("ok")], &o), &[ans("merge"), ans("replace")]);
    assert_ok(&done, 1);
    assert_eq!(read(&o.join("ok/a.txt")), "aaa");
    assert_eq!(read(&o.join("ok/theirs")), "t");
    assert_eq!(names(&d), ["f"]);
}

#[test]
fn a_failed_move_across_filesystems_leaves_the_source_whole() {
    let (e, _g) = env();
    let Some(o) = e.other_dir() else { return };
    let d = e.dir();
    tree(&d.join("t"));

    // A folder that could not be emptied afterwards: refused beforehand.
    let done = run(mv(&[&d.join("t")], &o));
    assert_eq!(code(&done), "permission");
    chmod(&d.join("t/sub/ro"), 0o755);

    // Something that cannot be copied.
    let fifo = std::ffi::CString::new(d.join("t/pipe").as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let done = run(mv(&[&d.join("t")], &o));
    assert_eq!(code(&done), "unsupported");
    fs::remove_file(d.join("t/pipe")).unwrap();

    // An unreadable file.
    chmod(&d.join("t/a.txt"), 0);
    let done = run(mv(&[&d.join("t")], &o));
    assert_eq!(code(&done), "permission");
    chmod(&d.join("t/a.txt"), 0o640);

    // A full disk, a read error; with and without something to replace.
    for errno in [libc::ENOSPC, libc::EIO] {
        knobs::FAIL_AFTER.store(1, SeqCst);
        knobs::FAIL_WITH.store(errno, SeqCst);
        let done = run(mv(&[&d.join("t")], &o));
        fs::create_dir(o.join("t")).unwrap();
        let replaced = run_answering(mv(&[&d.join("t")], &o), &[ans("replace")]);
        knobs::FAIL_WITH.store(0, SeqCst);
        fs::remove_dir(o.join("t")).unwrap(); // still there and still empty
        let want = if errno == libc::EIO { "io" } else { "no_space" };
        assert_eq!((code(&done), code(&replaced)), (want, want));
    }
    assert!(names(&o).is_empty(), "{:?}", names(&o));
    chmod(&d.join("t/sub/ro"), 0o555);
    check_tree(&d.join("t"));
}

#[test]
fn files_added_during_a_move_across_filesystems_survive() {
    let (e, _g) = env();
    let Some(o) = e.other_dir() else { return };
    let d = e.dir();
    write(&d.join("t/a"), "a");
    write(&d.join("t/b"), "b");
    let t = d.join("t");
    *knobs::BEFORE_PUT.lock().unwrap() = Some(Box::new(move || {
        fs::write(t.join("new"), "new").unwrap();
        fs::write(t.join("b"), "b, edited").unwrap();
    }));
    let done = run(mv(&[&d.join("t")], &o));
    assert_eq!(done["failed"].as_array().unwrap().len(), 1, "{done}");
    assert_eq!(names(&d.join("t")), ["b", "new"]);
    assert_eq!(read(&d.join("t/b")), "b, edited");
    assert_eq!(names(&o.join("t")), ["a", "b"]);
}

#[test]
fn full_disk_while_copying_leaves_nothing_behind() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("big/one"), "1");
    write(&d.join("big/two"), "22");
    write(&d.join("small"), "s");
    fs::create_dir(d.join("to")).unwrap();
    knobs::FAIL_AFTER.store(2, SeqCst);
    knobs::FAIL_WITH.store(libc::ENOSPC, SeqCst);
    let done = run(copy(&[&d.join("big"), &d.join("small")], &d.join("to")));
    knobs::FAIL_WITH.store(0, SeqCst);
    assert_eq!(done["ok"], 1);
    assert_eq!(code(&done), "no_space");
    assert_eq!(done["failed"][0]["name"], "big");
    assert_eq!(names(&d.join("to")), ["small"]);
}

#[test]
fn cancelling_is_prompt_and_clean() {
    let (e, _g) = env();
    let d = e.dir();
    fs::File::create(d.join("huge"))
        .unwrap()
        .set_len(3 << 30)
        .unwrap();
    let mut targets = vec![(false, e.dir())];
    if let Some(o) = e.other_dir() {
        targets.extend([(false, o.clone()), (true, o)]);
    }
    for (moving, to) in targets {
        let what = [&*d.join("huge")];
        let mut at = None;
        let done = run_with(
            if moving {
                mv(&what, &to)
            } else {
                copy(&what, &to)
            },
            |job, ev| {
                if ev["type"] == "progress" && ev["bytes"].as_u64() > Some(0) && at.is_none() {
                    at = Some(std::time::Instant::now());
                    omafiles_core::cancel(job);
                }
            },
        )
        .pop()
        .unwrap();
        let took = at.expect("it was too fast to cancel").elapsed();
        assert!(took.as_secs_f32() < 3.0, "{took:?}");
        assert_eq!(done["cancelled"], true);
        assert_eq!(done["undoable"], false);
        assert!(names(&to).is_empty(), "{:?}", names(&to));
        assert_eq!(fs::metadata(d.join("huge")).unwrap().len(), 3 << 30);
    }
}

#[test]
fn progress_is_rare_and_adds_up() {
    let (e, _g) = env();
    let d = e.dir();
    for i in 0..500 {
        write(&d.join(format!("src/{i}")), vec![b'x'; 1000]);
    }
    fs::create_dir(d.join("to")).unwrap();
    let start = std::time::Instant::now();
    let all = run_with(copy(&[&d.join("src")], &d.join("to")), |_, _| {});
    let most = start.elapsed().as_millis() / 100 + 2;
    let progress: Vec<_> = all.iter().filter(|e| e["type"] == "progress").collect();
    assert!(!progress.is_empty() && progress.len() as u128 <= most);
    for p in progress {
        assert_eq!(
            (&p["total_bytes"], &p["total_files"]),
            (&json!(500_000), &json!(500))
        );
        assert!(p["bytes"].as_u64() <= Some(500_000));
    }
}

#[test]
fn cancelling_ends_a_question() {
    let (e, _g) = env();
    let (a, b) = clash(e);
    let done = run_with(copy(&[&a.join("f.txt")], &b), |job, ev| {
        if ev["type"] == "ask" {
            assert_eq!(ev["name"], "f.txt");
            assert_eq!(ev["dst"]["size"], 3);
            std::thread::sleep(std::time::Duration::from_millis(30));
            assert!(!omafiles_core::answer(job, "junk"));
            assert!(!omafiles_core::answer(job, r#"{"action":"explode"}"#));
            omafiles_core::cancel(job);
        }
    })
    .pop()
    .unwrap();
    assert_eq!(done["cancelled"], true);
    assert_eq!(read(&b.join("f.txt")), "old");
}

#[test]
fn read_only_and_missing_targets() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("f"), "x");
    fs::create_dir(d.join("ro")).unwrap();
    chmod(&d.join("ro"), 0o555);
    for req in [
        copy(&[&d.join("f")], &d.join("ro")),
        mv(&[&d.join("f")], &d.join("ro")),
    ] {
        assert_eq!(code(&run(req)), "permission");
    }
    let done = run(json!({"op": "mkdir", "dir": id(&d.join("ro")), "name": "x"}));
    assert_eq!(done["error"]["code"], "permission");
    chmod(&d.join("ro"), 0o755);
    assert_eq!(
        run(copy(&[&d.join("f")], &d.join("no")))["error"]["code"],
        "not_found"
    );
    assert_eq!(
        code(&run(copy(&[&d.join("no")], &d.join("ro")))),
        "not_found"
    );
    assert_eq!(
        run(copy(&[&d.join("f")], &d.join("f")))["error"]["code"],
        "unsupported"
    );
    assert_eq!(read(&d.join("f")), "x");
}

#[test]
fn special_files_are_reported_when_copying() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("t/a"), "a");
    let fifo = std::ffi::CString::new(d.join("t/pipe").as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    fs::create_dir(d.join("to")).unwrap();
    let done = run(copy(&[&d.join("t")], &d.join("to")));
    assert_eq!(done["ok"], 1);
    assert_eq!(done["failed"][0]["name"], "pipe");
    assert_eq!(names(&d.join("to/t")), ["a"]);
}

#[test]
fn rename_never_replaces() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("a"), "a");
    write(&d.join("b"), "b");
    let raw = d.join(OsStr::from_bytes(b"\xff"));
    write(&raw, "raw");
    let rename = |p: &Path, n: &str| run(json!({"op": "rename", "id": id(p), "name": n}));
    for plain in [false, true] {
        knobs::PLAIN_RENAME.store(plain, SeqCst);
        let done = rename(&d.join("a"), "b");
        knobs::PLAIN_RENAME.store(false, SeqCst);
        assert_eq!(done["error"]["code"], "exists");
    }
    assert_eq!(
        (read(&d.join("a")), read(&d.join("b"))),
        ("a".into(), "b".into())
    );
    // Two hard links whose names differ in case are two items.
    fs::hard_link(d.join("a"), d.join("A")).unwrap();
    assert_eq!(rename(&d.join("a"), "A")["error"]["code"], "exists");
    fs::remove_file(d.join("A")).unwrap();

    let done = rename(&d.join("a"), "ü c");
    assert_ok(&done, 1);
    assert_eq!(done["id"], id(&d.join("ü c")));
    assert_eq!(run(json!({"op": "undo"}))["label"], "Rename “a”");
    assert_eq!(read(&d.join("a")), "a");
    // An unreadable name left as shown is not "corrected".
    let done = rename(&raw, "\u{fffd}");
    assert_eq!(
        (&done["id"], &done["undoable"]),
        (&json!(id(&raw)), &json!(false))
    );
    assert_eq!(read(&raw), "raw");
    assert_ok(&rename(&raw, "fixed"), 1);
    assert_eq!(names(&d), ["a", "b", "fixed"]);
    assert_eq!(rename(&d.join("gone"), "x")["error"]["code"], "not_found");
}

#[test]
fn creates_and_undoes() {
    let (e, _g) = env();
    let d = e.dir();
    for op in ["mkdir", "mkfile"] {
        let req = json!({"op": op, "dir": id(&d), "name": op});
        let done = run(req.clone());
        assert_ok(&done, 1);
        assert_eq!(done["id"], id(&d.join(op)));
        assert_eq!(run(req)["error"]["code"], "exists");
    }
    // What was put in since goes to the trash with it, not away.
    write(&d.join("mkfile"), "written since");
    assert_ok(&run(json!({"op": "undo"})), 1);
    assert_eq!(names(&d), ["mkdir"]);
    let kept = e.home.join(".local/share/Trash/files/mkfile");
    assert_eq!(read(&kept), "written since");
    let bad = run(json!({"op": "mkdir", "dir": id(&d), "name": "x".repeat(256)}));
    assert_eq!(bad["error"]["code"], "invalid_name");
}

#[test]
fn delete_does_not_follow_links() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("precious/f"), "p");
    write(&d.join("t/x/y"), "1");
    symlink(d.join("precious"), d.join("t/x/link")).unwrap();
    symlink(d.join("precious"), d.join("top")).unwrap();
    let raw = d.join(OsStr::from_bytes(b"t/\xf0"));
    write(&raw, "");
    let req =
        json!({"op": "delete", "ids": ids(&[&d.join("t"), &d.join("top")]), "confirmed": true});
    let done = run(req);
    assert_ok(&done, 2);
    assert_eq!(done["undoable"], false);
    assert_eq!(names(&d), ["precious"]);
    assert_eq!(read(&d.join("precious/f")), "p");
    // A locked folder is an error, not something to unlock.
    write(&d.join("l/ro/f"), "1");
    chmod(&d.join("l/ro"), 0o555);
    let done = run(json!({"op": "delete", "ids": ids(&[&d.join("l")]), "confirmed": true}));
    assert_eq!(code(&done), "permission");
    assert_eq!(read(&d.join("l/ro/f")), "1");
}

#[test]
fn very_deep_trees_fail_cleanly() {
    let (e, _g) = env();
    let d = e.dir();
    let deep = |n: usize| (0..n).fold(d.join("deep"), |p, _| p.join("d"));
    fs::create_dir_all(deep(150)).unwrap();
    fs::create_dir(d.join("to")).unwrap();
    assert_ok(&run(copy(&[&d.join("deep")], &d.join("to"))), 1);
    fs::create_dir_all(deep(400)).unwrap();
    let done = run_answering(copy(&[&d.join("deep")], &d.join("to")), &[ans("replace")]);
    assert_eq!(code(&done), "unsupported");
    assert_eq!(names(&d.join("to")), ["deep"]);
    assert_eq!(
        fs::metadata(d.join("deep")).unwrap().permissions().mode() & 0o700,
        0o700
    );
}
