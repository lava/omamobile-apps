// SPDX-License-Identifier: MIT
//! The state file: one JSON object per line, so that damage costs a line and not the file. It is
//! replaced as a whole and never written in place, and the version before is kept as `.bak`.
use crate::model::{Alarm, Core, Missed, Ring, Settings, Timer};
use crate::speaker::Kept;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    /// First. `ids` and the number of `lines` after this one tell what a damaged file has lost.
    Omalarm { format: u32, last_id: u64, ids: Vec<String>, lines: usize },
    Settings(Settings),
    Alarm(Alarm),
    Timer(Timer),
    Ring(Ring),
    Missed(Missed),
    /// The speaker's volume before an alarm raised it.
    Speaker(Kept),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub core: Core,
    pub speaker: Option<Kept>,
}

pub struct Store {
    path: PathBuf,
    /// The file is there but cannot be read: it must not be replaced by an empty one.
    locked: Option<String>,
}

#[derive(Default)]
struct Read {
    state: State,
    ids: Option<Vec<String>>,
    settings: bool,
    bad: usize,
    lines: usize,
    expected: usize,
}

fn read(bytes: &[u8]) -> Read {
    let mut out = Read::default();
    let core = &mut out.state.core;
    for line in bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        out.lines += 1;
        match serde_json::from_slice::<Line>(line) {
            Ok(Line::Omalarm { last_id, ids, lines, .. }) => {
                out.expected = lines + 1;
                core.last_id = last_id;
                out.ids = Some(ids);
            }
            Ok(Line::Settings(s)) => {
                core.settings = s;
                out.settings = true;
            }
            Ok(Line::Alarm(a)) if !core.alarms.iter().any(|b| b.id == a.id) => core.alarms.push(a),
            Ok(Line::Timer(t)) if !core.timers.iter().any(|b| b.id == t.id) => core.timers.push(t),
            Ok(Line::Ring(r)) if !core.rings.iter().any(|b| b.id == r.id) => core.rings.push(r),
            Ok(Line::Missed(m)) => core.missed.push(m),
            Ok(Line::Speaker(k)) => out.state.speaker = Some(k),
            Ok(_) | Err(_) => out.bad += 1,
        }
    }
    let highest = core.alarms.iter().map(|a| &a.id).chain(core.timers.iter().map(|t| &t.id)).chain(core.rings.iter().map(|r| &r.id))
        .filter_map(|id| id.get(1..)?.parse().ok()).max().unwrap_or(0);
    core.last_id = core.last_id.max(highest);
    out
}

fn has(core: &Core, id: &str) -> bool {
    core.alarms.iter().any(|a| a.id == id) || core.timers.iter().any(|t| t.id == id) || core.rings.iter().any(|r| r.id == id)
}

impl Store {
    pub fn new(path: PathBuf) -> Self {
        Store { path, locked: None }
    }
    fn beside(&self, suffix: &str) -> PathBuf {
        let mut name = self.path.clone().into_os_string();
        name.push(suffix);
        name.into()
    }

    /// What was kept, and a sentence for the user if something was wrong with it.
    pub fn load(&mut self) -> (State, Option<String>) {
        let bak = self.beside(".bak");
        let before = || fs::read(&bak).ok().map(|b| read(&b));
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return match before() {
                    Some(b) if b.ids.is_some() => (b.state, Some("The alarm file was gone. The copy from before its last change is in use.".into())),
                    _ => (State::default(), None),
                };
            }
            Err(e) => {
                let words = format!("The alarm file cannot be read ({e}). Alarms are not saved until this is put right: {}", self.path.display());
                self.locked = Some(words.clone());
                return (before().map(|b| b.state).unwrap_or_default(), Some(words));
            }
        };
        let mut now = read(&bytes);
        let whole = now.bad == 0 && now.lines == now.expected && now.ids.as_ref().is_some_and(|ids| ids.iter().all(|id| has(&now.state.core, id)));
        if whole {
            return (now.state, None);
        }
        // Keep it before anything replaces it, then fill the gaps from the version before.
        let copy = (0..).map(|i| self.beside(&format!(".damaged-{i}"))).find(|p| !p.exists()).unwrap();
        let kept = fs::copy(&self.path, &copy).and_then(|_| File::open(&copy)?.sync_all());
        if let Err(e) = &kept {
            self.locked = Some(format!("The alarm file is damaged and no copy of it could be made ({e})."));
        }
        let core = &mut now.state.core;
        let mut restored = 0;
        if let Some(old) = before() {
            let lost = |id: &String| now.ids.as_ref().is_none_or(|ids| ids.contains(id));
            let missing = |core: &Core, id: &String| lost(id) && !has(core, id);
            for a in old.state.core.alarms {
                if missing(core, &a.id) { core.alarms.push(a); restored += 1; }
            }
            for t in old.state.core.timers {
                if missing(core, &t.id) { core.timers.push(t); restored += 1; }
            }
            if !now.settings {
                core.settings = old.state.core.settings;
            }
            core.last_id = core.last_id.max(old.state.core.last_id);
            now.state.speaker = now.state.speaker.or(old.state.speaker);
        }
        let gone = now.ids.iter().flatten().filter(|id| !has(core, id)).count();
        let words = format!(
            "The alarm file was damaged. {} alarms and timers are here, {restored} of them from the version before the last change{}. Look through them. The damaged file is {}.",
            core.alarms.len() + core.timers.len(),
            if gone > 0 { format!("; {gone} could not be saved") } else { String::new() },
            copy.display()
        );
        (now.state, Some(words))
    }

    pub fn save(&self, state: &State) -> io::Result<()> {
        if let Some(words) = &self.locked {
            return Err(io::Error::other(words.clone()));
        }
        let core = &state.core;
        let ids = core.alarms.iter().map(|a| a.id.clone()).chain(core.timers.iter().map(|t| t.id.clone())).chain(core.rings.iter().map(|r| r.id.clone())).collect();
        let mut lines = vec![Line::Omalarm { format: 1, last_id: core.last_id, ids, lines: 0 }, Line::Settings(core.settings.clone())];
        lines.extend(core.alarms.iter().cloned().map(Line::Alarm));
        lines.extend(core.timers.iter().cloned().map(Line::Timer));
        lines.extend(core.rings.iter().cloned().map(Line::Ring));
        lines.extend(core.missed.iter().cloned().map(Line::Missed));
        lines.extend(state.speaker.iter().cloned().map(Line::Speaker));
        let count = lines.len() - 1;
        if let Line::Omalarm { lines, .. } = &mut lines[0] {
            *lines = count;
        }
        let mut text = Vec::new();
        for line in &lines {
            serde_json::to_writer(&mut text, line)?;
            text.push(b'\n');
        }
        let dir = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(dir)?;
        let new = self.beside(".new");
        let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
        file.write_all(&text)?;
        file.sync_all()?;
        // The old version gets a second name first, so that there is a whole file at every moment.
        let bak = self.beside(".bak");
        let link = self.beside(".bak.new");
        let _ = fs::remove_file(&link);
        if fs::hard_link(&self.path, &link).is_ok() {
            fs::rename(&link, &bak)?;
        }
        fs::rename(&new, &self.path)?;
        File::open(dir)?.sync_all()
    }
}
