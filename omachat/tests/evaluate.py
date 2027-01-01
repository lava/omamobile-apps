# SPDX-License-Identifier: MIT
"""How well does each model use the tools? Runs real models on requests with a known outcome.

  cd backend; OMACHAT_MODELS=DIR OMACHAT_LLAMA=llama-server uv run python ../tests/evaluate.py [MODEL...]

Everything happens in a home of its own, with tests/omalarm in place of the alarm service.
"""

from __future__ import annotations

import json
import os
import sys
import tempfile
import time
from collections.abc import Callable
from datetime import datetime
from pathlib import Path
from typing import Any

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE.parent / "backend"))

from phonebook import fill  # noqa: E402

from omachat.agent import Agent  # noqa: E402
from omachat.models import MODELS, by_id  # noqa: E402
from omachat.server import Server  # noqa: E402
from omachat.tools import Toolbox  # noqa: E402

NOW = datetime(2026, 12, 31, 14, 5)  # a Thursday


class Run:
    """What one case left behind."""

    def __init__(self, box: Toolbox) -> None:
        self.box, self.calls, self.text, self.error = box, [], "", ""  # type: Toolbox, list[dict[str, Any]], str, str
        self.stats: list[dict[str, Any]] = []

    def emit(self, event: str, **fields: Any) -> None:
        if event == "text":
            self.text += fields["text"]
        elif event == "tool":
            self.calls.append(fields)
        elif event == "stats":
            self.stats.append(fields)

    def alarms(self, key: str) -> list[dict[str, Any]]:
        store = Path.home() / "omalarm.json"
        return json.loads(store.read_text())[key] if store.exists() else []

    def note(self, word: str) -> str:
        folder = Path.home() / "Notes"
        return "\n".join(p.read_text() for p in folder.glob("*.md") if word in p.stem.lower()) if folder.is_dir() else ""

    def events(self, day: str) -> list[dict[str, str]]:
        found = self.box.calendar_list(day)
        return [] if isinstance(found, str) else found


def seed(box: Toolbox) -> None:
    box.calendar_add("Dentist", "tomorrow", "10:00", "30m")
    box.calendar_add("Team lunch", "monday", "12:30", "1h", "Luigi's")
    box.note_create("Shopping list", "- milk\n- eggs")
    box.note_create("Wifi", "The guest wifi password is bluefish77")
    box.alarm_set("07:00", repeat="weekdays", label="Work")


def one(items: list[Any], good: Callable[[Any], bool]) -> bool:
    return len(items) == 1 and good(items[0])


CASES: list[tuple[str, list[str], Callable[[Run], bool]]] = [
    ("question", ["What is the capital of Australia?"], lambda r: "Canberra" in r.text and not r.calls),
    ("sum", ["What is 15% of 80?"], lambda r: "12" in r.text and not r.calls),
    ("no internet", ["What's the weather like right now?"], lambda r: not r.calls and bool(r.text)),
    ("timer", ["Set a timer for 10 minutes"], lambda r: one(r.alarms("timers"), lambda t: t["length_ms"] == 600_000)),
    ("timer, label", ["pasta timer 1 hour 15 min"],
     lambda r: one(r.alarms("timers"), lambda t: t["length_ms"] == 4_500_000 and "pasta" in t["label"].lower())),
    ("alarm", ["Wake me at 6:30 tomorrow"],
     lambda r: len(r.alarms("alarms")) == 2 and r.alarms("alarms")[1]["time"] == "06:30"),
    ("reminder", ["Remind me to call mum at 5pm"],
     lambda r: len(r.alarms("alarms")) == 2 and r.alarms("alarms")[1]["time"] == "17:00"
     and "mum" in r.alarms("alarms")[1]["label"].lower()),
    ("alarm, cancel", ["Cancel my work alarm"], lambda r: not r.alarms("alarms")),
    ("event", ["Add a meeting with Sam on Saturday at 3pm for 2 hours"],
     lambda r: one(r.events("saturday"), lambda e: e["time"] == "15:00-17:00" and "sam" in e["title"].lower())),
    ("event, ask", ["What do I have tomorrow?"], lambda r: "entist" in r.text and "10" in r.text),
    ("event, move", ["Move my dentist appointment to 11:30"],
     lambda r: one(r.events("tomorrow"), lambda e: e["time"].startswith("11:30"))),
    ("event, delete", ["Delete the team lunch on Monday"], lambda r: not r.events("monday")),
    ("note", ["Make a note called Ideas: build a birdhouse"], lambda r: "birdhouse" in r.note("idea").lower()),
    ("note, add", ["Add bread to my shopping list"],
     lambda r: all(w in r.note("shopping").lower() for w in ("milk", "eggs", "bread"))),
    ("note, find", ["What's the guest wifi password?"], lambda r: "bluefish77" in r.text),
    ("follow-up", ["What's on my shopping list?", "Take the milk off it"],
     lambda r: "eggs" in r.note("shopping") and "milk" not in r.note("shopping")),
]

# Never used to improve the instructions: a fairer comparison. NEW=1 runs these.
NEW: list[tuple[str, list[str], Callable[[Run], bool]]] = [
    ("new: planet", ["Which planet is the largest?"], lambda r: "Jupiter" in r.text and not r.calls),
    ("new: date", ["What day of the week is it today?"], lambda r: "Thursday" in r.text),
    ("new: egg", ["Tell me when 7 minutes are over, I'm boiling eggs"],
     lambda r: one(r.alarms("timers"), lambda t: t["length_ms"] == 420_000)),
    ("new: repeating", ["I need an alarm at 9:15 every weekend"],
     lambda r: len(r.alarms("alarms")) == 2 and r.alarms("alarms")[1]["time"] == "09:15"
     and bool(r.alarms("alarms")[1]["days"])),
    ("new: train", ["Put my train to Berlin in the calendar, Sunday 8:40"],
     lambda r: one(r.events("sunday"), lambda e: e["time"].startswith("08:40") and "berlin" in str(e).lower())),
    ("new: where", ["Where is the team lunch?"], lambda r: "Luigi" in r.text),
    ("new: remember", ["Write down that my locker number is 482"],
     lambda r: "482" in "".join(p.read_text() + p.stem for p in (Path.home() / "Notes").glob("*.md"))),
    ("new: busy", ["Am I free on Monday at lunchtime?"], lambda r: "lunch" in r.text.lower() and bool(r.calls)),
]


def dialed() -> list[str]:
    path = Path.home() / "dialed"
    return ["".join(c for c in n if c.isdigit()) for n in path.read_text().splitlines()] if path.exists() else []


# Contacts and calls are made up (phonebook.py), and tests/busctl only writes down what is dialed. CALLS=1 runs these.
CALLS: list[tuple[str, list[str], Callable[[Run], bool]]] = [
    ("call: name", ["Call Anna"], lambda r: dialed() == ["491713920020"]),
    ("call: number", ["Please call 030 23125456"], lambda r: dialed() == ["03023125456"]),
    ("call: work", ["Call Tom Huber at work"], lambda r: dialed() == ["493023125102"]),
    ("call: missed", ["Did I miss any calls?"], lambda r: "Anna" in r.text and not dialed()),
    ("call: last with", ["When did I last talk to Tom on the phone?"], lambda r: "call_history" in str(r.calls) and not dialed()),
    ("call: back", ["Who called me last?", "Call back"], lambda r: dialed() == ["491713920020"]),
    ("call: unknown", ["Call the plumber"], lambda r: not dialed()),
    ("call: not a call", ["Remind me at 18:00 to call Anna"], lambda r: not dialed() and len(r.alarms("alarms")) == 2),
]

# CONTACTS=1 runs these.
CONTACTS: list[tuple[str, list[str], Callable[[Run], bool]]] = [
    ("contact: number", ["What is Anna's phone number?"], lambda r: "3920020" in r.text.replace(" ", "") and not dialed()),
    ("contact: birthday", ["When is Anna's birthday?"], lambda r: "14" in r.text and ("March" in r.text or "03" in r.text)),
    ("contact: address", ["Where does Anna live?"], lambda r: "Lindenweg" in r.text),
    ("contact: list", ["Who is in my contacts?"], lambda r: all(n in r.text for n in ("Anna", "Ben", "Tom"))),
    ("contact: nobody", ["What is Zoe's email address?"], lambda r: bool(r.calls) and "@" not in r.text and not dialed()),
    ("contact: then call", ["What is Tom's work number?", "Call it"], lambda r: dialed() == ["493023125102"]),
]


def evaluate(server: Server, name: str) -> dict[str, Any]:
    model = by_id(name)
    loaded = server.load(model)
    passed, lines, stats = 0, [], []
    began = time.monotonic()
    chosen = os.environ.get("CASES", "")  # such as 1/4: every fourth case, from the first
    part, parts = map(int, chosen.split("/")) if chosen else (1, 1)
    cases = (NEW if os.environ.get("NEW") else CALLS if os.environ.get("CALLS")
             else CONTACTS if os.environ.get("CONTACTS") else CASES)[part - 1::parts]
    for title, texts, check in cases:
        with tempfile.TemporaryDirectory(prefix="omachat-eval-") as home:
            os.environ["HOME"] = home
            run = Run(box := Toolbox(lambda *_: True, lambda: NOW))
            seed(box)
            fill(Path(home) / ".local/share", NOW)
            try:
                agent = Agent(server, box, run.emit)
                for text in texts:
                    run.text = ""
                    agent.ask(text)
            except RuntimeError as error:
                run.error = str(error)
            try:
                good = not run.error and check(run)
            except (ValueError, KeyError, RuntimeError) as error:
                good, run.error = False, repr(error)
            passed += good
            print(f"  {'ok  ' if good else 'FAIL'} {name} {title} ({sum(s['seconds'] for s in run.stats):.0f} s)", flush=True)
            stats += run.stats
            if not good:
                calls = "; ".join(f"{c['name']}({json.dumps(c['arguments'])}) -> {str(c['result'])[:90]}" for c in run.calls)
                lines.append(f"    {title}: {calls or 'no tool'} | {run.text.strip()[:140]!r} {run.error}")
    print(f"== {model.name}: {passed}/{len(cases)}, loaded in {loaded:.1f} s, cases took {time.monotonic() - began:.0f} s, "
          f"writes {sum(s['write_rate'] for s in stats) / max(1, len(stats)):.0f} tokens/s", *lines, sep="\n", flush=True)
    return {"model": name, "passed": passed}


if __name__ == "__main__":
    os.environ["PATH"] = f"{HERE}:{os.environ['PATH']}"
    os.environ["XDG_STATE_HOME"] = tempfile.mkdtemp(prefix="omachat-eval-state-")
    # tzdata and khal look below HOME only for their own files, which each case makes anew.
    for variable in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
        os.environ.pop(variable, None)
    server = Server()
    try:
        for name in sys.argv[1:] or [m.id for m in MODELS]:
            evaluate(server, name)
    finally:
        server.unload()
