//! Listing, searching, watching, properties, places, settings and apps.

mod common;
use common::*;
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::time::{Duration, Instant};

#[test]
fn entries_describe_items() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("Photo.JPG"), "1234");
    write(&d.join("dir/a"), "");
    write(&d.join("dir/.b"), "");
    write(&d.join("dir/c"), "");
    write(&d.join("dir/.hidden"), "c\n");
    symlink("dir", d.join("to-dir")).unwrap();
    symlink("nope", d.join("broken")).unwrap();
    symlink("self", d.join("self")).unwrap();
    write(&d.join(".dot"), "");
    write(&d.join("listed"), "");
    write(&d.join(".hidden"), "listed\n");
    let raw = d.join(OsStr::from_bytes(b"b\xe4d.txt"));
    write(&raw, "");
    let rows = list(&id(&d), json!({}));
    assert_eq!(
        row_names(&rows),
        [
            "dir",
            "to-dir",
            "broken",
            "b\u{fffd}d.txt",
            "Photo.JPG",
            "self"
        ]
    );
    let by = |n: &str| rows.iter().find(|r| r["name"] == n).unwrap();
    assert_eq!(by("dir")["items"], 1);
    assert_eq!(by("dir")["kind"], "folder");
    let l = by("to-dir");
    assert_eq!(
        (&l["is_dir"], &l["is_link"], &l["broken"]),
        (&json!(true), &json!(true), &json!(false))
    );
    for n in ["broken", "self"] {
        assert_eq!(by(n)["broken"], true);
        assert_eq!(by(n)["is_dir"], false);
    }
    let p = by("Photo.JPG");
    assert_eq!(
        (&p["kind"], &p["mime"], &p["size"]),
        (&json!("image"), &json!("image/jpeg"), &json!(4))
    );
    assert_eq!(p["writable"], true);
    // The id of a name that is not UTF-8 leads back to exactly that file.
    let done = run(json!({"op": "rename", "id": by("b\u{fffd}d.txt")["id"], "name": "good.txt"}));
    assert_ok(&done, 1);
    assert!(!exists(&raw) && exists(&d.join("good.txt")));

    let all = list(&id(&d), json!({"show_hidden": true}));
    assert_eq!(all.len(), 9);
    assert_eq!(all.iter().filter(|r| r["hidden"] == true).count(), 3);
    let dir = all.iter().find(|r| r["name"] == "dir").unwrap();
    assert_eq!(dir["items"], 4);
}

#[test]
fn unreadable_and_wrong_folders() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("locked/f"), "");
    write(&d.join("file"), "");
    chmod(&d.join("locked"), 0);
    let rows = list(&id(&d), json!({}));
    assert!(rows[0].get("items").is_none());
    let code = |p: &Path| {
        let done = run(json!({"op": "list", "dir": id(p)}));
        done["error"]["code"].as_str().unwrap().to_string()
    };
    assert_eq!(code(&d.join("locked")), "permission");
    assert_eq!(code(&d.join("file")), "unsupported");
    assert_eq!(code(&d.join("none")), "not_found");
    chmod(&d.join("locked"), 0o700);
}

#[test]
fn sorting() {
    let (e, _g) = env();
    let d = e.dir();
    for (n, size, time) in [("b10.txt", 1, 30), ("b2.png", 3, 10), ("A.txt", 2, 20)] {
        write(&d.join(n), "x".repeat(size));
        let t = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000 + time);
        let f = fs::File::options().write(true).open(d.join(n)).unwrap();
        f.set_modified(t).unwrap();
    }
    fs::create_dir(d.join("z")).unwrap();
    let order = |sort: &str, up: bool, first: bool| {
        let rows = list(
            &id(&d),
            json!({"sort": sort, "ascending": up, "folders_first": first}),
        );
        row_names(&rows).join(" ")
    };
    assert_eq!(order("name", true, true), "z A.txt b2.png b10.txt");
    assert_eq!(order("name", true, false), "A.txt b2.png b10.txt z");
    assert_eq!(order("name", false, true), "z b10.txt b2.png A.txt");
    assert_eq!(order("size", false, true), "z b2.png A.txt b10.txt");
    assert_eq!(order("date", true, true), "z b2.png A.txt b10.txt");
    assert_eq!(order("type", true, true), "z b2.png A.txt b10.txt");
}

#[test]
fn a_huge_folder_starts_fast_and_cancels_promptly() {
    let (e, _g) = env();
    let d = e.dir();
    for i in 0..10_000 {
        fs::write(d.join(format!("file {i}.txt")), "").unwrap();
    }
    let start = Instant::now();
    let mut first = None;
    let all = run_with(json!({"op": "list", "dir": id(&d)}), |_, ev| {
        if ev["type"] == "entries" && first.is_none() {
            first = Some((start.elapsed(), ev["entries"].as_array().unwrap().len()));
        }
    });
    let total = start.elapsed();
    assert_eq!(all.last().unwrap()["count"], 10_000);
    let (t, n) = first.unwrap();
    eprintln!("first {n} entries after {t:?}, all after {total:?}");
    assert!(n < 100 && t < Duration::from_millis(500), "{t:?}");
    let last = &all[all.len() - 2]["entries"];
    assert_eq!(
        last.as_array().unwrap().last().unwrap()["name"],
        "file 9999.txt"
    );

    let mut batches = 0;
    let all = run_with(json!({"op": "list", "dir": id(&d)}), |job, ev| {
        if ev["type"] == "entries" {
            batches += 1;
            omafiles_core::cancel(job);
        }
    });
    assert_eq!(all.last().unwrap()["error"]["code"], "cancelled");
    assert!(batches < 26, "{batches}");
}

#[test]
fn search_by_words() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("a/Übung zwei.txt"), "");
    write(&d.join("a/b/zwei UBUNG.md"), "");
    write(&d.join("a/.secret/ubung zwei"), "");
    symlink(&d, d.join("a/loop")).unwrap();
    let search = |text: &str, hidden: bool| {
        let all = run_with(
            json!({"op": "search", "dir": id(&d), "text": text, "show_hidden": hidden}),
            |_, _| {},
        );
        let rows: Vec<Value> = all
            .iter()
            .filter(|e| e["type"] == "entries")
            .flat_map(|e| e["entries"].as_array().unwrap().clone())
            .collect();
        (rows, all.last().unwrap().clone())
    };
    let (rows, done) = search("  ZWEI übung ", false);
    assert_eq!(row_names(&rows), ["Übung zwei.txt", "zwei UBUNG.md"]);
    assert_eq!(
        (&done["count"], &done["truncated"]),
        (&json!(2), &json!(false))
    );
    let t = d.file_name().unwrap().to_str().unwrap();
    assert_eq!(rows[1]["where"], format!("~/{t}/a/b"));
    assert_eq!(search("ubung", true).0.len(), 3);
    assert_eq!(search("loop", false).0.len(), 1); // found, not entered
    assert_eq!(search(" ", false).0.len(), 0);
    for i in 0..2001 {
        fs::write(d.join(format!("many{i}")), "").unwrap();
    }
    let (rows, done) = search("many", false);
    assert_eq!((rows.len(), &done["truncated"]), (2000, &json!(true)));
}

#[test]
fn watching() {
    let (e, _g) = env();
    let d = e.dir().join("w");
    fs::create_dir(&d).unwrap();
    let mut seen = Vec::new();
    let dd = d.clone();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        for i in 0..300 {
            fs::write(dd.join(format!("{i}")), "x").unwrap();
            std::thread::sleep(Duration::from_millis(3));
        }
        std::thread::sleep(Duration::from_millis(400));
        fs::remove_dir_all(&dd).unwrap();
    });
    let start = Instant::now();
    let all = run_with(json!({"op": "watch", "dir": id(&d)}), |job, ev| {
        seen.push(start.elapsed());
        if ev["type"] == "gone" {
            omafiles_core::cancel(job);
        }
    });
    writer.join().unwrap();
    let changed = all.iter().filter(|e| e["type"] == "changed").count();
    let most = start.elapsed().as_millis() / 250 + 2;
    assert!(
        changed >= 3 && changed as u128 <= most,
        "{changed} of {most}"
    );
    assert_eq!(all[all.len() - 2]["type"], "gone");
    assert_eq!(all.last().unwrap(), &json!({"type": "done"}));
    let done = run(json!({"op": "watch", "dir": id(&d)}));
    assert_eq!(done["error"]["code"], "not_found");
}

#[test]
fn watching_the_trash() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("f"), "");
    let ids = ids(&[&d.join("f")]);
    let trasher = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        run(json!({"op": "trash", "ids": ids}))
    });
    let all = run_with(json!({"op": "watch", "dir": "trash:"}), |job, ev| {
        if ev["type"] == "changed" {
            omafiles_core::cancel(job);
        }
    });
    assert_ok(&trasher.join().unwrap(), 1);
    assert_eq!(all[0]["type"], "changed");
}

#[test]
fn properties() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("p/a"), "123");
    write(&d.join("p/s/b"), "4567");
    symlink("a", d.join("p/l")).unwrap();
    chmod(&d.join("p"), 0o750);
    let one = run(json!({"op": "properties", "ids": ids(&[&d.join("p")])}));
    assert_eq!(one["bytes"], 7);
    assert_eq!((&one["files"], &one["folders"]), (&json!(3), &json!(1)));
    assert_eq!(
        (&one["name"], &one["kind"]),
        (&json!("p"), &json!("folder"))
    );
    assert_eq!(one["mode"], "rwxr-x---");
    assert!(one["owner"].as_str().is_some_and(|s| !s.is_empty()));
    let link = run(json!({"op": "properties", "ids": ids(&[&d.join("p/l")])}));
    assert_eq!(link["link_target"], "a");
    let two = run(json!({"op": "properties", "ids": ids(&[&d.join("p/a"), &d.join("p/s")])}));
    assert_eq!(
        (&two["name"], &two["bytes"]),
        (&json!("2 items"), &json!(7))
    );
    assert_eq!((&two["files"], &two["folders"]), (&json!(2), &json!(1)));
    let none = run(json!({"op": "properties", "ids": ids(&[&d.join("no")])}));
    assert_eq!(none["error"]["code"], "not_found");
}

#[test]
fn places_crumbs_and_bookmarks() {
    let (e, _g) = env();
    fs::create_dir_all(e.home.join("Musik")).unwrap();
    fs::create_dir_all(e.home.join("Projects")).unwrap();
    write(
        &e.home.join(".config/user-dirs.dirs"),
        "XDG_MUSIC_DIR=\"$HOME/Musik\"\nXDG_VIDEOS_DIR=\"$HOME/\"\n",
    );
    let d = e.dir().join("my marks");
    fs::create_dir(&d).unwrap();
    let file = e.home.join(".config/gtk-3.0/bookmarks");
    write(&file, "sftp://host/ Server\n");
    assert_eq!(call(json!({"op": "bookmark_add", "id": id(&d)})), json!({}));
    let places = || {
        let v = call(json!({"op": "places"}));
        v["places"].as_array().unwrap().clone()
    };
    let p = places();
    let find = |k: &str| p.iter().find(|p| p["kind"] == k);
    assert_eq!(
        p[0],
        json!({"id": id(&e.home), "label": "Home", "kind": "home"})
    );
    assert_eq!(find("music").unwrap()["label"], "Musik");
    assert_eq!(find("projects").unwrap()["label"], "Projects");
    assert_eq!(find("bookmark").unwrap()["label"], "my marks");
    assert_eq!(find("trash").unwrap()["id"], "trash:");
    assert!(find("videos").is_none() && find("pictures").is_none());
    call(json!({"op": "bookmark_remove", "id": id(&d)}));
    assert_eq!(read(&file), "sftp://host/ Server\n");
    assert!(!places().iter().any(|p| p["kind"] == "bookmark"));

    let crumbs = |p: &Path| {
        let v = call(json!({"op": "crumbs", "id": id(p)}));
        let v = v["crumbs"].as_array().unwrap().clone();
        assert_eq!(v.last().unwrap()["id"], id(p));
        v.iter()
            .map(|c| c["label"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let t = d.parent().unwrap().file_name().unwrap().to_str().unwrap();
    assert_eq!(crumbs(&d), ["Home", t, "my marks"]);
    assert_eq!(crumbs(Path::new("/usr/bin")), ["File system", "usr", "bin"]);
    assert_eq!(crumbs(Path::new("/")), ["File system"]);
    let parent = |p: &str| call(json!({"op": "parent", "id": p}))["id"].clone();
    assert_eq!(parent(&id(&d)), id(d.parent().unwrap()));
    assert_eq!(parent(&id(&e.home)), Value::Null);
    assert_eq!(parent("/usr"), "/");
    assert_eq!(parent("/"), Value::Null);
}

#[test]
fn quick_checks_and_settings() {
    let (e, _g) = env();
    let d = e.dir();
    write(&d.join("f"), "");
    let check = |n: &str| call(json!({"op": "check_name", "dir": id(&d), "name": n}));
    assert_eq!(check("new"), json!({"ok": true}));
    assert_eq!(check("f")["error"]["code"], "exists");
    assert_eq!(check("..")["error"]["code"], "invalid_name");
    assert_eq!(
        call(json!({"op": "exists", "id": id(&d)})),
        json!({"exists": true, "is_dir": true})
    );
    assert_eq!(
        call(json!({"op": "exists", "id": "/no/thing"}))["exists"],
        false
    );
    for bad in [
        "",
        "null",
        "{",
        "[1]",
        "{\"op\":7}",
        "{\"op\":\"crumbs\",\"id\":\"x\"}",
    ] {
        let r: Value = serde_json::from_str(&omafiles_core::call(bad)).unwrap();
        assert!(r["error"]["message"].is_string(), "{bad}");
    }

    let file = e.home.join(".config/omafiles/prefs.json");
    let get = || call(json!({"op": "prefs_get"}))["prefs"].clone();
    assert_eq!(get()["sort"], "name");
    call(json!({"op": "prefs_set", "prefs": {"sort": "date", "ascending": false}}));
    assert_eq!(
        (&get()["sort"], &get()["view"]),
        (&json!("date"), &json!("list"))
    );
    let bad = call(json!({"op": "prefs_set", "prefs": {"view": "spiral"}}));
    assert!(bad["error"].is_object());
    write(&file, "{\"sort\": 7, \"view\": \"grid\"");
    assert_eq!(get()["view"], "list");
    // A settings file kept elsewhere through a link stays a link.
    let real = d.join("dotfiles.json");
    fs::remove_file(&file).unwrap();
    write(&real, "{}");
    symlink(&real, &file).unwrap();
    call(json!({"op": "prefs_set", "prefs": {"view": "grid"}}));
    assert!(fs::symlink_metadata(&file).unwrap().is_symlink());
    assert!(read(&real).contains("grid"));
}

#[test]
fn apps_and_opening() {
    let (e, _g) = env();
    let d = e.dir();
    let log = d.join("log");
    let tool = d.join("tool.sh");
    // Writes its arguments and where it runs, one per line.
    write(
        &tool,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$@\" > '{0}.tmp'\nmv '{0}.tmp' '{0}'\n",
            log.display()
        ),
    );
    chmod(&tool, 0o755);
    let apps = e.home.join(".local/share/applications");
    let entry = |name: &str, exec: &str, more: &str| {
        write(
            &apps.join(format!("{name}.desktop")),
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\n{more}\n"),
        );
    };
    entry(
        "viewer",
        &format!("{} --v %f", tool.display()),
        "MimeType=application/pdf;",
    );
    entry(
        "other",
        &format!("{} --o %U", tool.display()),
        "MimeType=application/pdf;",
    );
    entry("hidden", "true %f", "NoDisplay=true");
    entry("broken", "/no/such/program %f", "");
    let name = OsStr::from_bytes(b"it's $(touch x) \xff `a` %f.pdf");
    let f = d.join(name);
    write(&f, "%PDF-");
    let ran = || {
        let start = Instant::now();
        while !log.exists() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "it was not started"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let raw = fs::read(&log).unwrap();
        fs::remove_file(&log).unwrap();
        raw
    };
    let expect = |arg: &str, file: &[u8]| {
        let mut v = format!("{}\n{arg}\n", e.home.display()).into_bytes();
        v.extend(file);
        v.push(b'\n');
        v
    };

    // The system's real Flatpak exports may add further apps at the end.
    let a = call(json!({"op": "apps", "id": id(&f)}));
    assert_eq!(a["mime"], "application/pdf");
    assert_eq!(a["default"], "other.desktop");
    assert_eq!(
        a["apps"][1],
        json!({"id": "viewer.desktop", "name": "viewer", "icon": ""})
    );

    let open = |more: Value| {
        let mut r = json!({"op": "open", "id": id(&f)});
        for (k, v) in more.as_object().unwrap() {
            r[k] = v.clone();
        }
        call(r)
    };
    assert_eq!(open(json!({})), json!({}));
    assert_eq!(
        ran(),
        expect("--o", format!("file://{}", id(&f)).as_bytes())
    );
    assert_eq!(
        open(json!({"app": "viewer.desktop", "remember": true})),
        json!({})
    );
    assert_eq!(ran(), expect("--v", f.as_os_str().as_bytes()));
    assert!(!e.home.join("x").exists() && !d.join("x").exists());
    assert!(read(&e.home.join(".config/mimeapps.list")).contains("application/pdf=viewer.desktop"));
    assert_eq!(open(json!({})), json!({}));
    assert_eq!(ran(), expect("--v", f.as_os_str().as_bytes()));

    assert_eq!(
        open(json!({"app": "gone.desktop"}))["error"]["code"],
        "not_found"
    );
    assert_eq!(
        open(json!({"app": "broken.desktop"}))["error"]["code"],
        "unsupported"
    );
    let odd = d.join("data.zzz");
    write(&odd, b"\0\x01\x02");
    let r = call(json!({"op": "apps", "id": id(&odd)}));
    if r["default"].is_null() {
        // Nobody claims it: all visible apps that take files are offered.
        let names: Vec<_> = r["apps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| &a["id"])
            .collect();
        assert!(names.contains(&&json!("viewer.desktop")));
        assert!(!names.contains(&&json!("hidden.desktop")));
        let r = call(json!({"op": "open", "id": id(&odd)}));
        assert_eq!(r["error"]["code"], "unsupported");
    }

    // A program for the terminal runs in one.
    let bin = d.join("bin");
    write(
        &bin.join("xdg-terminal-exec"),
        "#!/bin/sh\nexec \"$1\" in-terminal \"$3\"\n",
    );
    chmod(&bin.join("xdg-terminal-exec"), 0o755);
    entry(
        "term",
        &format!("{} --t %f", tool.display()),
        "Terminal=true",
    );
    let path = std::env::var_os("PATH").unwrap();
    let mut dirs = vec![bin];
    dirs.extend(std::env::split_paths(&path));
    std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());
    let r = open(json!({"app": "term"}));
    std::env::set_var("PATH", path);
    assert_eq!(r, json!({}));
    assert_eq!(ran(), expect("in-terminal", f.as_os_str().as_bytes()));
}
