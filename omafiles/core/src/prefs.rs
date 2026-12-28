//! The view settings, in `$XDG_CONFIG_HOME/omafiles/prefs.json`.

use crate::error::{Error, Res};
use crate::util::{self, lock};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;

static WRITING: Mutex<()> = Mutex::new(());

fn file() -> PathBuf {
    util::config_home().join("omafiles/prefs.json")
}

fn defaults() -> Value {
    json!({
        "sort": "name",
        "ascending": true,
        "folders_first": true,
        "show_hidden": false,
        "view": "list",
        "ask_open": true,
    })
}

fn valid(key: &str, v: &Value) -> bool {
    match key {
        "sort" => ["name", "size", "date", "type"].iter().any(|s| v == s),
        "view" => ["list", "grid"].iter().any(|s| v == s),
        "ascending" | "folders_first" | "show_hidden" | "ask_open" => v.is_boolean(),
        _ => false,
    }
}

fn load() -> Value {
    let raw = util::read_small(&file()).unwrap_or_default();
    let saved: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    let mut out = defaults();
    for (k, slot) in out.as_object_mut().into_iter().flatten() {
        if valid(k, &saved[k]) {
            *slot = saved[k].clone();
        }
    }
    out
}

pub fn get() -> Value {
    json!({"prefs": load()})
}

/// Takes all settings or only those that change, and returns all.
pub fn set(req: &Value) -> Res<Value> {
    let new = req["prefs"]
        .as_object()
        .ok_or_else(|| Error::unsupported("No settings were given."))?;
    let _one_at_a_time = lock(&WRITING);
    let mut all = load();
    for (k, v) in new {
        if !valid(k, v) {
            return Err(Error::unsupported(format!(
                "“{k}” cannot be set to that value."
            )));
        }
        all[k] = v.clone();
    }
    let text = format!("{all:#}\n");
    util::write_atomic(&file(), text.as_bytes()).map_err(|e| Error::io(&e, "prefs.json"))?;
    Ok(json!({"prefs": all}))
}
