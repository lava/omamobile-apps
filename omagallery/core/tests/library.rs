// SPDX-License-Identifier: MIT
//! The library against real folders. Every test has a home of its own in a
//! new temporary folder, and OMAFILES_SANDBOX keeps the file core inside it.

use omafiles_core::ids;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

struct Home {
    path: PathBuf,
    _one_at_a_time: MutexGuard<'static, ()>,
}

fn home() -> Home {
    static ONE: Mutex<()> = Mutex::new(());
    let guard = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let mut template = *b"/tmp/omagallery-test.XXXXXX\0";
    assert!(!unsafe { libc::mkdtemp(template.as_mut_ptr().cast()) }.is_null());
    let path = PathBuf::from(OsStr::from_bytes(&template[..template.len() - 1]));
    for (k, below) in [
        ("HOME", ""),
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_CACHE_HOME", ".cache"),
        ("XDG_STATE_HOME", ".local/state"),
        ("XDG_RUNTIME_DIR", "run"),
        ("XDG_DATA_DIRS", "share"),
        ("XDG_CONFIG_DIRS", "etc"),
        ("PATH", "bin"),
        ("OMAFILES_SANDBOX", ""),
    ] {
        let dir = path.join(below);
        fs::create_dir_all(&dir).unwrap();
        std::env::set_var(k, &dir);
    }
    std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
    std::env::set_var("TZ", "UTC");
    fs::create_dir(path.join("Pictures")).unwrap();
    Home {
        path,
        _one_at_a_time: guard,
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        assert!(self.path.starts_with("/tmp"));
        let _ = fs::set_permissions(
            self.path.join("Pictures/closed"),
            PermissionsExt::from_mode(0o700),
        );
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The start of a JPEG whose only content is a date.
fn jpeg(date: &str) -> Vec<u8> {
    let mut tiff = b"II\x2a\0\x08\0\0\0".to_vec();
    // One entry that points to the Exif part, which has one entry: the date.
    tiff.extend(b"\x01\0\x69\x87\x04\0\x01\0\0\0\x1a\0\0\0\0\0\0\0");
    tiff.extend(b"\x01\0\x03\x90\x02\0\x14\0\0\0\x2c\0\0\0\0\0\0\0");
    assert_eq!((tiff.len(), date.len()), (44, 19));
    tiff.extend(date.as_bytes());
    tiff.push(0);
    let mut out = b"\xff\xd8\xff\xe0\0\x04\0\0\xff\xe1".to_vec();
    out.extend(((tiff.len() + 8) as u16).to_be_bytes());
    out.extend(b"Exif\0\0");
    out.extend(tiff);
    out.extend(b"\xff\xd9");
    out
}

fn put(path: impl AsRef<Path>, data: &[u8], modified: i64) {
    let path = path.as_ref();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
    touch(path, modified);
}

fn touch(path: &Path, modified: i64) {
    let f = fs::File::options().write(true).open(path).unwrap();
    let t = std::time::UNIX_EPOCH + Duration::from_secs(modified as u64);
    f.set_modified(t).unwrap();
}

struct Watching {
    job: u64,
    events: Receiver<Value>,
}

fn watching() -> Watching {
    let (tx, events) = channel();
    let job = omagallery_core::start(r#"{"op":"library"}"#, move |_, e| {
        let _ = tx.send(serde_json::from_str(e).unwrap());
    });
    assert!(job > 0);
    Watching { job, events }
}

/// (name, taken, video, own date) in the order given.
fn shown(v: &Value) -> Vec<(String, i64, bool, bool)> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            let name = i[1].as_str().unwrap().to_string();
            (name, i[2].as_i64().unwrap(), i[5] == 1, i[6] == 1)
        })
        .collect()
}
fn names(v: &Value) -> Vec<String> {
    shown(v).into_iter().map(|s| s.0).collect()
}

impl Watching {
    fn next(&self) -> Value {
        self.events
            .recv_timeout(Duration::from_secs(20))
            .expect("an event")
    }
    fn complete(&self) -> Value {
        loop {
            let v = self.next();
            if v["complete"] == true {
                return v;
            }
        }
    }
    fn until(&self, what: impl Fn(&Value) -> bool) -> Value {
        loop {
            let v = self.complete();
            if what(&v) {
                return v;
            }
        }
    }
    fn quiet(&self) {
        let more = self.events.recv_timeout(Duration::from_millis(700));
        assert!(more.is_err(), "{more:?}");
    }
    fn stop(self) {
        omagallery_core::cancel(self.job);
        loop {
            if self.next()["type"] == "done" {
                return;
            }
        }
    }
}

#[test]
fn finds_sorts_and_dates() {
    let h = home();
    let p = h.path.join("Pictures");
    put(p.join("camera/new.jpg"), &jpeg("2026:12:24 18:00:00"), 5);
    put(
        p.join("camera/old.JPEG"),
        &jpeg("2001:01:01 00:00:00"),
        9_000_000_000,
    );
    put(
        p.join("Screenshots/shot.png"),
        b"\x89PNG\r\n\x1a\n",
        1_700_000_000,
    );
    put(
        p.join("zero.jpg"),
        &jpeg("0000:00:00 00:00:00"),
        1_600_000_000,
    );
    put(h.path.join("Videos/clip.mp4"), b"x", 1_650_000_000);
    put(p.join("notes.txt"), b"x", 1);
    put(p.join("empty.jpg"), b"", 1);
    put(p.join(".hidden.jpg"), b"x", 1);
    put(p.join(".thumbs/a.jpg"), b"x", 1);
    put(p.join("skip/.nomedia"), b"", 1);
    put(p.join("skip/deep/a.jpg"), b"x", 1);
    put(h.path.join("elsewhere.jpg"), b"x", 1);
    let w = watching();
    let v = w.complete();
    assert_eq!(
        shown(&v),
        [
            ("new.jpg".into(), 1_798_135_200, false, true),
            ("shot.png".into(), 1_700_000_000, false, false),
            ("clip.mp4".into(), 1_650_000_000, true, false),
            ("zero.jpg".into(), 1_600_000_000, false, false),
            ("old.JPEG".into(), 978_307_200, false, true),
        ]
    );
    let folders: Vec<_> = v["folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["label"].as_str().unwrap(), f["where"].as_str().unwrap()))
        .collect();
    assert_eq!(
        folders,
        [
            ("Pictures", "~/Pictures"),
            ("Screenshots", "~/Pictures/Screenshots"),
            ("camera", "~/Pictures/camera"),
            ("Videos", "~/Videos")
        ]
    );
    w.stop();
}

#[test]
fn user_dirs_are_respected() {
    let h = home();
    fs::write(
        h.path.join(".config/user-dirs.dirs"),
        "XDG_PICTURES_DIR=\"$HOME/Bilder\"\nXDG_VIDEOS_DIR=\"$HOME/\"\n",
    )
    .unwrap();
    put(h.path.join("Bilder/a.jpg"), b"x", 1);
    put(h.path.join("Pictures/b.jpg"), b"x", 1);
    let w = watching();
    // Videos is switched off by naming home itself; home is not searched.
    assert_eq!(names(&w.complete()), ["a.jpg"]);
    w.stop();
}

#[test]
fn odd_things_are_harmless() {
    let h = home();
    let p = h.path.join("Pictures");
    put(p.join("a.jpg"), b"x", 10);
    symlink(&p, p.join("loop")).unwrap();
    symlink("/", p.join("everything")).unwrap();
    symlink("a.jpg", p.join("link.jpg")).unwrap();
    symlink("nowhere", p.join("broken.jpg")).unwrap();
    fs::create_dir(p.join("folder.jpg")).unwrap();
    let odd = OsStr::from_bytes(b"caf\xe9 %41 \n\".jpg");
    put(p.join(odd), b"x", 20);
    let pipe = std::ffi::CString::new(p.join("pipe.jpg").as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    put(p.join("closed/secret.jpg"), b"x", 1);
    fs::set_permissions(p.join("closed"), PermissionsExt::from_mode(0o000)).unwrap();
    put(p.join("locked.jpg"), b"x", 5);
    fs::set_permissions(p.join("locked.jpg"), PermissionsExt::from_mode(0o000)).unwrap();
    // Deeper than we go.
    let mut deep = p.clone();
    for _ in 0..40 {
        deep.push("d");
    }
    put(deep.join("deep.jpg"), b"x", 1);
    let w = watching();
    let v = w.complete();
    let mut want = vec!["caf%E9%20%2541%20%0A%22.jpg", "a.jpg", "locked.jpg"];
    if unsafe { libc::geteuid() } == 0 {
        want.push("secret.jpg");
    }
    assert_eq!(names(&v), want);
    let id = format!("{}/{}", v["folders"][0]["id"].as_str().unwrap(), want[0]);
    assert_eq!(ids::decode(&id).unwrap(), p.join(odd));
    w.stop();
}

#[test]
fn a_root_inside_the_other_counts_once() {
    let h = home();
    fs::write(
        h.path.join(".config/user-dirs.dirs"),
        "XDG_VIDEOS_DIR=\"$HOME/Pictures/Videos\"\n",
    )
    .unwrap();
    put(h.path.join("Pictures/Videos/a.mp4"), b"x", 1);
    let w = watching();
    assert_eq!(names(&w.complete()), ["a.mp4"]);
    w.stop();
}

#[test]
fn follows_changes() {
    let h = home();
    let p = h.path.join("Pictures");
    put(p.join("a.jpg"), &jpeg("2020:01:01 00:00:00"), 1);
    let w = watching();
    assert_eq!(names(&w.complete()), ["a.jpg"]);
    // A new folder, and a file in it right after.
    put(p.join("new/b.jpg"), &jpeg("2021:01:01 00:00:00"), 1);
    w.until(|v| names(v) == ["b.jpg", "a.jpg"]);
    fs::rename(p.join("a.jpg"), p.join("new/z.jpg")).unwrap();
    w.until(|v| names(v) == ["b.jpg", "z.jpg"]);
    // New contents have a new date.
    fs::write(p.join("new/z.jpg"), jpeg("2030:01:01 00:00:00")).unwrap();
    w.until(|v| names(v) == ["z.jpg", "b.jpg"]);
    // Nothing of ours: no event at all.
    fs::write(p.join("notes.txt"), "x").unwrap();
    fs::write(p.join("new/.c.jpg"), "x").unwrap();
    w.quiet();
    fs::remove_dir_all(p.join("new")).unwrap();
    w.until(|v| names(v).is_empty());
    // The other place appears later; coming back to the app looks again.
    put(h.path.join("Videos/v.mp4"), b"x", 1);
    omagallery_core::poke(w.job);
    w.until(|v| names(v) == ["v.mp4"]);
    w.stop();
}

#[test]
fn no_places_at_all() {
    let h = home();
    fs::remove_dir(h.path.join("Pictures")).unwrap();
    let w = watching();
    let v = w.complete();
    assert_eq!((v["roots"].clone(), names(&v).len()), (json!(0), 0));
    w.stop();
}

#[test]
fn files_that_come_and_go_while_looking() {
    let h = home();
    let p = h.path.join("Pictures");
    for i in 0..300 {
        put(
            p.join(format!("{}/{i}.jpg", i % 10)),
            &jpeg("2020:01:01 00:00:00"),
            1,
        );
    }
    let w = watching();
    for i in 0..300 {
        if i % 2 == 0 {
            fs::remove_file(p.join(format!("{}/{i}.jpg", i % 10))).unwrap();
        }
    }
    fs::remove_dir_all(p.join("1")).unwrap();
    w.until(|v| names(v).len() == 120);
    w.stop();
}

#[test]
fn the_cache_saves_reading() {
    let h = home();
    let p = h.path.join("Pictures/a.jpg");
    put(&p, &jpeg("2020:01:01 00:00:00"), 100);
    let w = watching();
    let first = w.complete();
    w.stop();
    let cache = h.path.join(".cache/omagallery/index.json");
    assert_eq!(fs::metadata(&cache).unwrap().mode() & 0o777, 0o600);
    // Same size and time, other date: only a reader of the file would notice.
    let ino = fs::metadata(&p).unwrap().ino();
    fs::write(&p, jpeg("2021:01:01 00:00:00")).unwrap();
    touch(&p, 100);
    assert_eq!(fs::metadata(&p).unwrap().ino(), ino);
    let w = watching();
    let early = w.next();
    assert_eq!(early["complete"], false, "the cache is shown at once");
    assert_eq!(early["items"], first["items"]);
    assert_eq!(w.complete()["items"], first["items"]);
    w.stop();
    // A damaged or foreign cache is as good as none.
    let good = fs::read_to_string(&cache).unwrap();
    for bad in [
        "",
        "{",
        "[]",
        r#"{"version":1}"#,
        r#"{"version":99,"folders":[]}"#,
        r#"{"version":1,"folders":[["../x",[]]]}"#,
        &good[..good.len() / 2],
        &good.replace("a.jpg", "..%2Fa.jpg"),
    ] {
        fs::write(&cache, bad).unwrap();
        let w = watching();
        let v = w.next();
        assert_eq!(v["complete"], true, "{bad}");
        assert_eq!(shown(&v)[0].1, 1_609_459_200);
        w.stop();
    }
}

#[test]
fn broken_pictures_have_no_date() {
    let h = home();
    let p = h.path.join("Pictures");
    let good = jpeg("2020:01:01 00:00:00");
    // Every cut and many flipped bytes: never a crash, never a hang.
    let mut n = 0;
    for cut in 1..good.len() {
        put(p.join(format!("cut{cut}.jpg")), &good[..cut], 7);
        n += 1;
    }
    for at in 0..good.len() {
        for bits in [0xFF, 0x80, 0x01] {
            let mut bad = good.clone();
            bad[at] ^= bits;
            put(p.join(format!("bad{at}-{bits}.jpg")), &bad, 7);
            n += 1;
        }
    }
    for (i, start) in [
        &b"\0\0\0\x18ftypheic\0\0\0\0mif1heic\xff\xff\xff\xffmeta\0\0\0\0"[..],
        b"RIFF\xff\xff\xff\xffWEBPEXIF\xff\xff\xff\xff",
        b"\x89PNG\r\n\x1a\n\xff\xff\xff\xffeXIf",
        b"II*\0\xff\xff\xff\xff",
        b"MM\0*\0\0\0\x08\xff\xff",
    ]
    .iter()
    .enumerate()
    {
        let mut data = start.to_vec();
        data.resize(2000, 0xFF);
        put(p.join(format!("odd{i}.webp")), &data, 7);
        n += 1;
    }
    let w = watching();
    assert_eq!(names(&w.complete()).len(), n);
    w.stop();
}

#[test]
fn trash_and_undo() {
    let h = home();
    let p = h.path.join("Pictures/trip/a.jpg");
    put(&p, b"content", 1);
    let w = watching();
    w.complete();
    let run = |request: Value| {
        let (tx, rx) = channel();
        let id = omagallery_core::start(&request.to_string(), move |_, e| {
            let _ = tx.send(serde_json::from_str::<Value>(e).unwrap());
        });
        assert!(id > 0);
        loop {
            let v = rx.recv_timeout(Duration::from_secs(20)).unwrap();
            if v["type"] == "done" {
                return v;
            }
        }
    };
    let done = run(json!({"op": "trash", "ids": [ids::encode(&p)]}));
    assert_eq!((&done["ok"], &done["undoable"]), (&json!(1), &json!(true)));
    assert!(!p.exists());
    w.until(|v| names(v).is_empty());
    let info: Value =
        serde_json::from_str(&omagallery_core::call(r#"{"op":"undo_info"}"#)).unwrap();
    assert_eq!(info["available"], true);
    assert_eq!(run(json!({"op": "undo"}))["ok"], 1);
    assert_eq!(fs::read(&p).unwrap(), b"content");
    w.until(|v| names(v) == ["a.jpg"]);
    w.stop();
}

#[test]
fn nothing_else_changes_files() {
    let h = home();
    let p = h.path.join("Pictures/a.jpg");
    put(&p, b"content", 1);
    let (tx, rx) = channel();
    for op in [
        "delete",
        "empty_trash",
        "move",
        "copy",
        "rename",
        "mkdir",
        "mkfile",
        "restore",
        "",
    ] {
        let tx = tx.clone();
        let request = json!({"op": op, "ids": [ids::encode(&p)], "id": ids::encode(&p),
            "name": "b.jpg", "dir": ids::encode(&h.path), "dest": ids::encode(&h.path), "confirmed": true});
        omagallery_core::start(&request.to_string(), move |_, e| {
            let _ = tx.send(e.to_string());
        });
        assert!(rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .contains("not known"));
        assert!(omagallery_core::call(&request.to_string()).contains("not known"));
    }
    assert_eq!(fs::read(&p).unwrap(), b"content");
    assert_eq!(fs::read_dir(h.path.join("Pictures")).unwrap().count(), 1);
}

fn program(h: &Home, name: &str) -> PathBuf {
    let log = h.path.join(format!("{name}.log"));
    let file = h.path.join("bin").join(name);
    // Written whole and then renamed: a reader never sees half of it.
    fs::write(
        &file,
        format!(
            "#!/bin/sh\nfor a; do printf '%s\\n' \"$a\"; done > '{0}.part'\n/bin/mv '{0}.part' '{0}'\n",
            log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
    log
}

fn wait_for(p: &Path) -> String {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if let Ok(s) = fs::read_to_string(p) {
            return s;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("{} never came", p.display());
}

fn ask(request: Value) -> Value {
    serde_json::from_str(&omagallery_core::call(&request.to_string())).unwrap()
}

#[test]
fn sharing() {
    let h = home();
    let p = h.path.join("Pictures/a b.jpg");
    put(&p, b"x", 1);
    let bad = h.path.join("Pictures").join(OsStr::from_bytes(b"\xff.jpg"));
    put(&bad, b"x", 1);
    let all = json!({"op": "share", "ids": [ids::encode(&p), ids::encode(&bad), "/no/such"]});
    assert_eq!(ask(json!({"op": "can_share"})), json!({"possible": false}));
    assert_eq!(
        ask(all.clone())["error"]["message"],
        "LocalSend is not installed."
    );
    let log = program(&h, "localsend");
    assert_eq!(ask(json!({"op": "can_share"})), json!({"possible": true}));
    assert_eq!(ask(all.clone()), json!({"left_out": 2}));
    assert_eq!(wait_for(&log), format!("{}\n", p.display()));
    // On the phone it gets a screen of its own.
    let launcher = program(&h, "omamobile-launch");
    std::env::set_var("HYPRLAND_INSTANCE_SIGNATURE", "x");
    ask(all);
    let started = format!(
        "cmd\n--\n{}\n{}\n",
        h.path.join("bin/localsend").display(),
        p.display()
    );
    assert_eq!(wait_for(&launcher), started);
}

#[test]
fn apps_without_ourselves() {
    let h = home();
    let apps = h.path.join("share/applications");
    fs::create_dir_all(&apps).unwrap();
    for (id, name) in [
        ("org.omamobile.Gallery", "omagallery"),
        ("player", "player"),
    ] {
        fs::write(
            apps.join(format!("{id}.desktop")),
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec={name} %f\nMimeType=video/mp4;\n"),
        )
        .unwrap();
    }
    fs::write(
        h.path.join(".config/mimeapps.list"),
        "[Default Applications]\nvideo/mp4=org.omamobile.Gallery.desktop\n",
    )
    .unwrap();
    let ours = program(&h, "omagallery");
    let player = program(&h, "player");
    let p = h.path.join("Videos/a.mp4");
    put(&p, b"x", 1);
    let v = ask(json!({"op": "apps", "id": ids::encode(&p)}));
    let names: Vec<_> = v["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].clone())
        .collect();
    assert_eq!(names, ["player"]);
    assert_eq!(v["default"], v["apps"][0]["id"]);
    // We are the default for videos, and still it does not come back to us.
    assert_eq!(ask(json!({"op": "play", "id": ids::encode(&p)})), json!({}));
    assert_eq!(wait_for(&player), format!("{}\n", p.display()));
    assert!(!ours.exists());
}

#[test]
fn a_file_from_elsewhere() {
    let h = home();
    let p = h.path.join("Downloads/x.jpg");
    put(&p, &jpeg("2020:01:01 00:00:00"), 1);
    let v = ask(
        json!({"op": "look", "ids": [ids::encode(&p), "/no/such.jpg", "junk", ids::encode(&h.path)]}),
    );
    assert_eq!(shown(&v), [("x.jpg".into(), 1_577_836_800, false, true)]);
    assert_eq!(v["folders"][0]["id"], ids::encode(p.parent().unwrap()));
}

/// 10,000 files: how long each step takes. Prints; run with --nocapture.
#[test]
#[ignore]
fn ten_thousand() {
    let h = home();
    let p = h.path.join("Pictures");
    let filler = vec![0x55u8; 2 << 20];
    let big = std::env::var_os("BIG").is_some();
    for i in 0..10_000u32 {
        let mut data = jpeg(&format!(
            "20{:02}:{:02}:{:02} 12:{:02}:{:02}",
            10 + i % 16,
            1 + i % 12,
            1 + i % 28,
            i % 60,
            i / 200
        ));
        data.extend(&filler[..if big { filler.len() } else { 2000 }]);
        put(
            p.join(format!("album {}/IMG_{i:05}.jpg", i % 40)),
            &data,
            1_600_000_000 + i as i64,
        );
    }
    let mut out: HashMap<&str, Duration> = HashMap::new();
    let t = Instant::now();
    let w = watching();
    let first = w.next();
    out.insert("first scan: something to see", t.elapsed());
    let v = if first["complete"] == true {
        first
    } else {
        w.complete()
    };
    out.insert("first scan: complete", t.elapsed());
    assert_eq!(names(&v).len(), 10_000);
    println!("event: {} bytes", v.to_string().len());
    let t = Instant::now();
    put(p.join("album 1/new.jpg"), &jpeg("2030:01:01 00:00:00"), 1);
    w.until(|v| names(v).len() == 10_001);
    out.insert("one new file, until told", t.elapsed());
    w.stop();
    let t = Instant::now();
    let w = watching();
    let v = w.next();
    assert_eq!(
        (v["complete"].clone(), names(&v).len()),
        (json!(false), 10_001)
    );
    out.insert("later start: from the cache", t.elapsed());
    w.complete();
    out.insert("later start: checked", t.elapsed());
    w.stop();
    let mut out: Vec<_> = out.into_iter().collect();
    out.sort();
    for (what, time) in out {
        println!("{what}: {:.0} ms", time.as_secs_f64() * 1000.);
    }
}
