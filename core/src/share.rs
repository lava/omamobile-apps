// SPDX-License-Identifier: MIT
//! Handing files to LocalSend, on a screen of its own.

use omafiles_core::ids;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const APP: &str = "org.localsend.localsend_app";

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into());
    std::env::split_paths(&path)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(name))
        .find(|p| {
            std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// What starts LocalSend, and what goes after the files.
fn command() -> Option<(Vec<OsString>, Option<OsString>)> {
    if let Some(p) = which("localsend").or_else(|| which("localsend_app")) {
        return Some((vec![p.into()], None));
    }
    let flatpak = which("flatpak")?;
    let mine = crate::home_dir("XDG_DATA_HOME", ".local/share").join("flatpak/app");
    [mine, "/var/lib/flatpak/app".into()]
        .iter()
        .any(|d| d.join(APP).exists())
        .then(|| {
            let mut v = vec![flatpak.into_os_string()];
            v.extend(["run", "--file-forwarding", APP, "@@"].map(OsString::from));
            (v, Some("@@".into()))
        })
}

pub fn possible() -> bool {
    command().is_some()
}

/// Omamobile's launcher; a window opened without it would share our screen.
fn own_screen() -> Vec<OsString> {
    let desktop = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some_and(|v| !v.is_empty());
    match which("omamobile-launch") {
        Some(p) if desktop => vec![p.into(), "cmd".into(), "--".into()],
        _ => Vec::new(),
    }
}

pub fn share(req: &Value) -> Result<Value, String> {
    let mut files = Vec::new();
    let mut left_out = 0;
    for id in req["ids"].as_array().into_iter().flatten() {
        // LocalSend takes text; another name would arrive as a different one.
        match ids::decode(id.as_str().unwrap_or("")) {
            Ok(p) if p.to_str().is_some() && p.is_file() => files.push(p.into_os_string()),
            _ => left_out += 1,
        }
    }
    if files.is_empty() {
        return Err("LocalSend cannot take these files.".into());
    }
    let (start, end) = command().ok_or("LocalSend is not installed.")?;
    let mut argv = own_screen();
    argv.extend(start);
    argv.extend(files);
    argv.extend(end);
    run(&argv).map_err(|_| "LocalSend could not be started.")?;
    Ok(json!({ "left_out": left_out }))
}

fn run(argv: &[OsString]) -> std::io::Result<()> {
    let home = crate::home();
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .current_dir(if home.is_dir() { &home } else { Path::new("/") });
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = cmd.spawn()?;
    // Collected when it ends, or it would stay behind as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}
