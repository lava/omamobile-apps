// Derived from Loaf (https://github.com/m-uvex/loaf-fm), src/apps.rs.
// Copyright (c) 2026 Musa Murad and Loaf contributors. MIT, see
// docs/LICENSE.loaf. Changed for Omafiles.
//! Which apps open a file, and starting them. No shell is involved.

use crate::error::{Code, Error, Res};
use crate::ids;
use crate::kinds;
use crate::util::{self, lock};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

#[derive(Clone, Debug, Default)]
struct App {
    /// Desktop file id with `.desktop`.
    id: String,
    name: String,
    /// As written in the file, still escaped.
    exec: String,
    icon: String,
    mimes: Vec<String>,
    terminal: bool,
    listed: bool,
    work_dir: Option<PathBuf>,
    file: PathBuf,
}

/// `de_DE`, then `de`.
fn languages() -> Vec<String> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.is_empty())
        .unwrap_or_default();
    let raw = raw.split(['.', '@']).next().unwrap_or("");
    if raw.is_empty() || raw == "C" || raw == "POSIX" {
        return Vec::new();
    }
    let mut out = vec![raw.to_string()];
    if let Some((lang, _)) = raw.split_once('_') {
        out.push(lang.to_string());
    }
    out
}

/// Undoes the escapes every string value may have: `\s \n \t \r \\`.
fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            // Not an escape at this level (`\"`): leave it to the next one.
            Some(o) => out.extend(['\\', o]),
            None => out.push('\\'),
        }
    }
    out
}

fn parse(content: &str, file: &Path, id: &str) -> Option<App> {
    let mut inside = false;
    let mut kv: HashMap<&str, &str> = HashMap::new();
    for line in content.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
        } else if inside && !line.starts_with('#') {
            if let Some((k, v)) = line.split_once('=') {
                kv.entry(k.trim()).or_insert(v.trim());
            }
        }
    }
    let get = |k: &str| kv.get(k).copied().filter(|v| !v.is_empty());
    let yes = |k: &str| get(k) == Some("true");
    if get("Type") != Some("Application") || yes("Hidden") {
        return None;
    }
    if let Some(program) = get("TryExec") {
        util::which(OsStr::new(&unescape(program)))?;
    }
    let name = languages()
        .iter()
        .find_map(|l| get(&format!("Name[{l}]")))
        .or_else(|| get("Name"))?;
    Some(App {
        id: id.to_string(),
        name: unescape(name),
        exec: get("Exec")?.to_string(),
        icon: get("Icon").map(unescape).unwrap_or_default(),
        mimes: get("MimeType")
            .unwrap_or("")
            .split(';')
            .map(|m| m.trim().to_lowercase())
            .filter(|m| !m.is_empty())
            .collect(),
        terminal: yes("Terminal"),
        listed: !yes("NoDisplay"),
        work_dir: get("Path").map(|p| PathBuf::from(unescape(p))),
        file: file.to_path_buf(),
    })
}

fn scan(dir: &Path, prefix: &str, depth: u8, seen: &mut HashSet<String>, out: &mut Vec<App>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        let path = e.path();
        if !name.ends_with(".desktop") {
            // `kde/foo.desktop` has the id `kde-foo.desktop`.
            if depth < 4 && path.is_dir() {
                scan(&path, &format!("{prefix}{name}-"), depth + 1, seen, out);
            }
            continue;
        }
        let id = format!("{prefix}{name}");
        // The first folder owns an id, even with an entry that hides it.
        if seen.insert(id.clone()) {
            let raw = util::read_small(&path).unwrap_or_default();
            out.extend(parse(&String::from_utf8_lossy(&raw), &path, &id));
        }
    }
}

type Stamp = Vec<(PathBuf, Option<SystemTime>)>;
static CACHE: Mutex<Option<(Stamp, Vec<App>)>> = Mutex::new(None);

/// All installed apps. Read again when an applications folder has changed.
fn all() -> Vec<App> {
    let dirs: Stamp = util::data_dirs()
        .into_iter()
        .map(|d| d.join("applications"))
        .map(|d| {
            let t = std::fs::metadata(&d).and_then(|m| m.modified()).ok();
            (d, t)
        })
        .collect();
    let mut cache = lock(&CACHE);
    if let Some((stamp, apps)) = cache.as_ref() {
        if *stamp == dirs {
            return apps.clone();
        }
    }
    let (mut seen, mut apps) = (HashSet::new(), Vec::new());
    for (d, _) in &dirs {
        scan(d, "", 0, &mut seen, &mut apps);
    }
    // Opening a file with this very app would go round in circles.
    apps.retain(|a| !a.id.to_lowercase().contains("omafiles"));
    apps.sort_by_key(|a| a.name.to_lowercase());
    *cache = Some((dirs, apps.clone()));
    apps
}

fn find<'a>(apps: &'a [App], id: &str) -> Option<&'a App> {
    apps.iter()
        .find(|a| a.id == id || a.id.strip_suffix(".desktop") == Some(id))
}

/// `mimeapps.list` files, the ones that count most first.
fn association_files() -> Vec<PathBuf> {
    let desktops: Vec<String> = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .filter(|s| !s.is_empty() && !s.contains('/'))
        .map(str::to_lowercase)
        .collect();
    let dirs = util::config_dirs().into_iter().chain(
        util::data_dirs()
            .into_iter()
            .map(|d| d.join("applications")),
    );
    dirs.flat_map(|d| {
        let mut files: Vec<PathBuf> = desktops
            .iter()
            .map(|n| d.join(format!("{n}-mimeapps.list")))
            .collect();
        files.push(d.join("mimeapps.list"));
        files
    })
    .collect()
}

fn values(content: &str, group: &str, mime: &str) -> Vec<String> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in content.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == group;
        } else if inside {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim().eq_ignore_ascii_case(mime) {
                    out.extend(v.split(';').map(str::trim).map(str::to_string));
                }
            }
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

fn covers(declared: &str, mime: &str) -> bool {
    const ALIASES: [(&str, &str); 6] = [
        ("image/jpg", "image/jpeg"),
        ("application/x-zip-compressed", "application/zip"),
        ("text/xml", "application/xml"),
        ("text/x-markdown", "text/markdown"),
        ("application/x-pdf", "application/pdf"),
        ("application/x-yaml", "application/yaml"),
    ];
    declared == mime
        || declared
            .strip_suffix("/*")
            .is_some_and(|c| mime.split('/').next() == Some(c))
        || ALIASES
            .iter()
            .any(|&(a, b)| (declared, mime) == (a, b) || (declared, mime) == (b, a))
}

/// Apps for a type, best first: the chosen default, then those associated by
/// the user, then those that declare the type, then its more general types.
fn for_mime(apps: &[App], files: &[String], mime: &str) -> Vec<App> {
    let mut out: Vec<App> = Vec::new();
    for m in kinds::with_parents(mime) {
        let mut removed: HashSet<String> = HashSet::new();
        let mut defaults = Vec::new();
        let mut added = Vec::new();
        for f in files {
            defaults.extend(values(f, "[Default Applications]", &m));
            for id in values(f, "[Added Associations]", &m) {
                if !removed.contains(&id) {
                    added.push(id);
                }
            }
            removed.extend(values(f, "[Removed Associations]", &m));
        }
        let mut declared: Vec<&App> = apps
            .iter()
            .filter(|a| !removed.contains(&a.id) && a.mimes.iter().any(|d| covers(d, &m)))
            .collect();
        // Nobody chose these, and a phone's user hardly means a terminal.
        declared.sort_by_key(|a| a.terminal);
        let declared = declared.into_iter().map(|a| a.id.clone());
        for id in defaults.into_iter().chain(added).chain(declared) {
            if let Some(a) = find(apps, &id) {
                if !out.iter().any(|o| o.id == a.id) {
                    out.push(a.clone());
                }
            }
        }
    }
    out
}

fn handlers(mime: &str) -> (Vec<App>, Vec<App>) {
    let apps = all();
    let files: Vec<String> = association_files()
        .iter()
        .filter_map(|p| util::read_small(p).ok())
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect();
    let list = for_mime(&apps, &files, mime);
    (apps, list)
}

fn existing(req: &Value) -> Res<PathBuf> {
    let path = ids::decode(req["id"].as_str().unwrap_or(""))?;
    std::fs::metadata(&path).map_err(|e| Error::io(&e, &ids::name_label(&path)))?;
    Ok(path)
}

pub fn apps(req: &Value) -> Res<Value> {
    let mime = kinds::mime_of_file(&existing(req)?);
    let (every, mut list) = handlers(&mime);
    let default = list.first().map(|a| a.id.clone());
    if list.is_empty() {
        // Nothing claims it: let the user pick any app that takes files.
        list = every
            .into_iter()
            .filter(|a| a.listed && ["%f", "%F", "%u", "%U"].iter().any(|c| a.exec.contains(c)))
            .collect();
    }
    let list: Vec<Value> = list
        .iter()
        .map(|a| json!({"id": a.id, "name": a.name, "icon": a.icon}))
        .collect();
    Ok(json!({"mime": mime, "default": default, "apps": list}))
}

pub fn open(req: &Value) -> Res<Value> {
    let path = existing(req)?;
    let mime = kinds::mime_of_file(&path);
    let (every, list) = handlers(&mime);
    let app = match req["app"].as_str() {
        Some(id) => find(&every, id)
            .cloned()
            .ok_or_else(|| Error::new(Code::NotFound, "This app is no longer installed."))?,
        None => list
            .into_iter()
            .next()
            .ok_or_else(|| Error::unsupported("No app is installed that opens this file."))?,
    };
    launch(&app, &path)?;
    if req["remember"] == json!(true) && req["app"].is_string() {
        remember(&mime, &app.id).map_err(|e| Error::io(&e, "mimeapps.list"))?;
    }
    Ok(json!({}))
}

fn remember(mime: &str, id: &str) -> std::io::Result<()> {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = lock(&WRITING);
    let file = util::config_home().join("mimeapps.list");
    let raw = util::read_small(&file)?;
    let new = set_default(&raw, mime, id);
    if new != raw {
        util::write_atomic(&file, &new)?;
    }
    Ok(())
}

/// Sets one default and leaves every other line, byte for byte, alone.
fn set_default(raw: &[u8], mime: &str, id: &str) -> Vec<u8> {
    const GROUP: &[u8] = b"[Default Applications]";
    let entry = format!("{mime}={id}\n").into_bytes();
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut inside = false;
    let mut at = None;
    for line in raw.split_inclusive(|&b| b == b'\n') {
        let t = line.trim_ascii();
        if t.starts_with(b"[") {
            inside = t == GROUP;
        } else if inside {
            let key = t.split(|&b| b == b'=').next().unwrap_or(b"").trim_ascii();
            if key.eq_ignore_ascii_case(mime.as_bytes()) {
                continue;
            }
        }
        out.push(line.to_vec());
        if inside && at.is_none() {
            at = Some(out.len()); // right below the group's title
        }
    }
    if let Some(last) = out.last_mut() {
        if !last.ends_with(b"\n") {
            last.push(b'\n');
        }
    }
    match at {
        Some(i) => out.insert(i, entry),
        None => {
            if !out.is_empty() {
                out.push(b"\n".to_vec());
            }
            out.push([GROUP, b"\n"].concat());
            out.push(entry);
        }
    }
    out.concat()
}

/// Splits an Exec value into arguments. None when a quote is left open.
fn split_exec(s: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match (quote, c) {
            (Some('"') | None, '\\') => cur.get_or_insert_with(String::new).push(it.next()?),
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.get_or_insert_with(String::new).push(c),
            // Single quotes are not in the specification but are in use.
            (None, '"' | '\'') => {
                quote = Some(c);
                cur.get_or_insert_with(String::new);
            }
            (None, c) if c.is_whitespace() => out.extend(cur.take()),
            (None, c) => cur.get_or_insert_with(String::new).push(c),
        }
    }
    out.extend(cur);
    quote.is_none().then_some(out)
}

/// The command line for one file. The file is always a single argument,
/// whatever its name contains, and is never looked at for codes itself.
fn expand(app: &App, path: &Path) -> Option<Vec<OsString>> {
    let args = split_exec(&unescape(&app.exec))?;
    let uri = OsString::from(format!("file://{}", ids::encode(path)));
    let mut has_file = false;
    let mut out: Vec<OsString> = Vec::new();
    for arg in args {
        if arg == "%i" {
            if !app.icon.is_empty() {
                out.extend(["--icon".into(), OsString::from(&app.icon)]);
            }
            continue;
        }
        let whole_code = arg.len() == 2 && arg.starts_with('%');
        let mut built: Vec<u8> = Vec::new();
        let mut it = arg.chars();
        while let Some(c) = it.next() {
            if c != '%' {
                built.extend(c.encode_utf8(&mut [0; 4]).as_bytes());
                continue;
            }
            match it.next() {
                Some('f' | 'F') => {
                    has_file = true;
                    built.extend(path.as_os_str().as_bytes());
                }
                Some('u' | 'U') => {
                    has_file = true;
                    built.extend(uri.as_bytes());
                }
                Some('c') => built.extend(app.name.as_bytes()),
                Some('k') => built.extend(app.file.as_os_str().as_bytes()),
                Some('%') => built.push(b'%'),
                _ => {} // retired codes stand for nothing
            }
        }
        if !(built.is_empty() && whole_code) {
            out.push(OsString::from_vec(built));
        }
    }
    if !has_file {
        // As other launchers do, or the app would start without the file.
        out.push(path.as_os_str().to_os_string());
    }
    (!out.first()?.is_empty()).then_some(out)
}

/// A terminal and the arguments that go before the command.
fn terminal() -> Option<Vec<OsString>> {
    let known: [(&str, &[&str]); 11] = [
        ("xdg-terminal-exec", &[]),
        ("foot", &[]),
        ("alacritty", &["-e"]),
        ("ghostty", &["-e"]),
        ("kitty", &[]),
        ("wezterm", &["start", "--"]),
        ("kgx", &["--"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("xfce4-terminal", &["-x"]),
        ("xterm", &["-e"]),
    ];
    known.iter().find_map(|(name, args)| {
        let mut v = vec![util::which(OsStr::new(name))?.into_os_string()];
        v.extend(args.iter().map(OsString::from));
        Some(v)
    })
}

/// `systemd-run` and its arguments when a user manager is running. In a scope
/// of its own the app survives the file manager's unit being stopped.
fn scope() -> Option<Vec<OsString>> {
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    if !runtime.join("systemd/private").exists() {
        return None;
    }
    let bin = util::which(OsStr::new("systemd-run"))?;
    // Newer versions would replace `${X}` inside a file name.
    static KEEPS: OnceLock<bool> = OnceLock::new();
    let version_254 = *KEEPS.get_or_init(|| {
        Command::new(&bin)
            .arg("--version")
            .stdin(Stdio::null())
            .output()
            .ok()
            .and_then(|o| {
                let text = String::from_utf8_lossy(&o.stdout).into_owned();
                let digits: String = text
                    .split_whitespace()
                    .nth(1)?
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                digits.parse::<u32>().ok()
            })
            .is_some_and(|v| v >= 254)
    });
    let mut v = vec![bin.into_os_string()];
    v.extend(["--user", "--scope", "--quiet", "--collect"].map(OsString::from));
    if version_254 {
        v.push("--expand-environment=no".into());
    }
    v.push("--".into());
    Some(v)
}

/// Omamobile's launcher, which gives what it starts a screen of its own. A
/// window opened without it would share ours. None where there is no such
/// desktop.
fn own_screen() -> Option<Vec<OsString>> {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").filter(|v| !v.is_empty())?;
    let bin = util::which(OsStr::new("omamobile-launch"))?;
    Some(vec![bin.into_os_string(), "cmd".into(), "--".into()])
}

fn launch(app: &App, path: &Path) -> Res<()> {
    let cannot =
        |why: &str| Error::unsupported(format!("“{}” cannot be started: {why}.", app.name));
    let mut argv = expand(app, path).ok_or_else(|| cannot("its entry is damaged"))?;
    if util::which(&argv[0]).is_none() {
        return Err(cannot("its program is missing"));
    }
    if app.terminal {
        let mut t = terminal().ok_or_else(|| cannot("no terminal is installed"))?;
        t.append(&mut argv);
        argv = t;
    }
    // The launcher makes a scope as well.
    if let Some(mut s) = own_screen().or_else(scope) {
        s.append(&mut argv);
        argv = s;
    }
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Not the file's folder: that would keep a drive from being unmounted.
    let dir = app.work_dir.clone().filter(|d| d.is_dir());
    cmd.current_dir(dir.unwrap_or_else(|| {
        let home = util::home();
        if home.is_dir() {
            home
        } else {
            "/".into()
        }
    }));
    unsafe {
        cmd.pre_exec(|| {
            // Away from our terminal and process group.
            libc::setsid();
            Ok(())
        });
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| cannot(&format!("the system says “{e}”")))?;
    // Collected when it ends, or it would stay behind as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(exec: &str) -> App {
        App {
            id: "a.desktop".into(),
            name: "An App".into(),
            exec: exec.into(),
            icon: "ico".into(),
            ..App::default()
        }
    }

    fn run(exec: &str, path: &[u8]) -> Vec<String> {
        expand(&app(exec), Path::new(OsStr::from_bytes(path)))
            .unwrap()
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn field_codes() {
        assert_eq!(run("p %f", b"/a b;$(x)%u"), ["p", "/a b;$(x)%u"]);
        assert_eq!(run("p %U", "/ä b".as_bytes()), ["p", "file:///%C3%A4%20b"]);
        assert_eq!(run("p --x=%f -%% %d", b"/a"), ["p", "--x=/a", "-%"]);
        assert_eq!(run("p", b"/a"), ["p", "/a"]);
        assert_eq!(
            run("p %i %c %F", b"/a"),
            ["p", "--icon", "ico", "An App", "/a"]
        );
        assert_eq!(
            run(r#""/x y/p" "a \\"b\\" \\$c" "" %f"#, b"/a"),
            ["/x y/p", "a \"b\" $c", "", "/a"]
        );
        assert_eq!(
            run("flatpak run --file-forwarding org.x @@u %U @@", b"/a"),
            [
                "flatpak",
                "run",
                "--file-forwarding",
                "org.x",
                "@@u",
                "file:///a",
                "@@"
            ]
        );
        assert!(expand(&app("p \"open"), Path::new("/a")).is_none());
        let raw = OsStr::from_bytes(b"/\xff");
        assert_eq!(expand(&app("p %f"), Path::new(raw)).unwrap()[1], raw);
    }

    #[test]
    fn desktop_entries() {
        let p = Path::new("/x.desktop");
        let a = parse(
            "[Desktop Entry]\nType=Application\nName=N\\sx\nExec=true %f\nMimeType=a/B;c/d;\nTerminal=true\n[Desktop Action x]\nExec=no\n",
            p,
            "x.desktop",
        )
        .unwrap();
        assert_eq!((a.name.as_str(), a.exec.as_str()), ("N x", "true %f"));
        assert_eq!(a.mimes, ["a/b", "c/d"]);
        assert!(a.terminal && a.listed);
        for bad in [
            "",
            "[Desktop Entry]\nType=Link\nName=x\nExec=y",
            "[Desktop Entry]\nType=Application\nHidden=true\nName=x\nExec=y",
            "[Desktop Entry]\nType=Application\nName=x",
            "[Desktop Entry]\nType=Application\nName=x\nExec=y\nTryExec=/no/such/thing",
        ] {
            assert!(parse(bad, p, "x.desktop").is_none());
        }
    }

    #[test]
    fn defaults_keep_other_lines() {
        let raw = b"# \xff mine\n[Added Associations]\na/b=x.desktop;\n\n[Default Applications]\na/b=old.desktop\nc/d=y.desktop";
        let new = set_default(raw, "a/b", "new.desktop");
        assert_eq!(
            new,
            b"# \xff mine\n[Added Associations]\na/b=x.desktop;\n\n[Default Applications]\na/b=new.desktop\nc/d=y.desktop\n"
        );
        assert_eq!(set_default(&new, "a/b", "new.desktop"), new);
        assert_eq!(
            set_default(b"", "a/b", "n.desktop"),
            b"[Default Applications]\na/b=n.desktop\n"
        );
    }

    #[test]
    fn best_first() {
        let mk = |id: &str, m: &str| App {
            id: id.into(),
            mimes: vec![m.into()],
            ..app("p")
        };
        let apps = [
            mk("a.desktop", "x/y"),
            mk("b.desktop", "x/*"),
            mk("c.desktop", "q/q"),
        ];
        let ids = |f: &str| {
            for_mime(&apps, &[f.to_string()], "x/y")
                .into_iter()
                .map(|a| a.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(""), ["a.desktop", "b.desktop"]);
        let mut shells = apps.clone();
        shells[0].terminal = true;
        let first = &for_mime(&shells, &[], "x/y")[0];
        assert_eq!(first.id, "b.desktop");
        assert_eq!(
            ids("[Default Applications]\nx/y=gone.desktop;b.desktop"),
            ["b.desktop", "a.desktop"]
        );
        assert_eq!(
            ids("[Added Associations]\nx/y=c.desktop\n[Removed Associations]\nx/y=a.desktop"),
            ["c.desktop", "b.desktop"]
        );
    }
}
