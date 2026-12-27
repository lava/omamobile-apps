//! Dev tool: sends one request to the core, inside a sandbox folder.
//!
//!     cargo run --example omf -- /tmp/try '{"op":"list","dir":"/tmp/try/home"}'
//!
//! HOME and the XDG folders are set to places inside the given folder, and
//! nothing outside it can be moved, trashed or deleted. Questions ("ask") are
//! answered from standard input, one JSON answer per line; end of input
//! cancels. `{"op":"undo"}` only sees what this same run has done, so several
//! requests may be given.

use std::io::BufRead;
use std::sync::mpsc;

const QUICK: &[&str] = &[
    "places",
    "crumbs",
    "parent",
    "check_name",
    "exists",
    "bookmark_add",
    "bookmark_remove",
    "apps",
    "open",
    "prefs_get",
    "prefs_set",
    "undo_info",
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: omf SANDBOX_DIR REQUEST_JSON...");
        std::process::exit(2);
    }
    std::fs::create_dir_all(&args[0]).expect("sandbox folder");
    let root = std::fs::canonicalize(&args[0]).expect("sandbox folder");
    let real_home = std::env::var_os("HOME").unwrap_or_default();
    if std::path::Path::new(&real_home).starts_with(&root) {
        eprintln!("omf: the sandbox must not contain your home folder");
        std::process::exit(2);
    }
    let home = root.join("home");
    for (key, dir) in [
        ("HOME", home.clone()),
        ("XDG_CONFIG_HOME", home.join(".config")),
        ("XDG_DATA_HOME", home.join(".local/share")),
        ("XDG_STATE_HOME", home.join(".local/state")),
        ("XDG_CACHE_HOME", home.join(".cache")),
    ] {
        std::fs::create_dir_all(&dir).expect("sandbox home");
        std::env::set_var(key, dir);
    }
    std::env::set_var("OMAFILES_SANDBOX", &root);

    for request in &args[1..] {
        let v: serde_json::Value = serde_json::from_str(request).unwrap_or_default();
        if v["op"].as_str().is_some_and(|op| QUICK.contains(&op)) {
            println!("{}", omafiles_core::call(request));
            continue;
        }
        let (tx, rx) = mpsc::channel();
        let job = omafiles_core::start(request, move |_, e| {
            let _ = tx.send(e.to_string());
        });
        for event in rx {
            println!("{event}");
            let v: serde_json::Value = serde_json::from_str(&event).unwrap_or_default();
            match v["type"].as_str() {
                Some("done") => break,
                Some("ask") => loop {
                    let mut line = String::new();
                    if std::io::stdin().lock().read_line(&mut line).unwrap_or(0) == 0 {
                        omafiles_core::cancel(job);
                        break;
                    }
                    if omafiles_core::answer(job, &line) {
                        break;
                    }
                    eprintln!("omf: not a valid answer here");
                },
                _ => {}
            }
        }
    }
}
