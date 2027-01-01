# SPDX-License-Identifier: MIT
"""What the model may do. A fixed list: no shell, no network, no files besides notes, the calendar and, to read, the contacts.
Calls are placed without asking, so that it works hands-free: phone.py decides which numbers are acceptable."""

from __future__ import annotations

import json
import os
import subprocess
from collections.abc import Callable
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from typing import Any

from .agenda import Agenda
from .notes import Notes
from .phone import Phone
from .when import alike, parse_day, parse_seconds, parse_time, telling

Confirm = Callable[[str, str, str], bool]  # title, message, the button's word


@dataclass(frozen=True)
class Tool:
    name: str
    description: str
    parameters: dict[str, str]
    required: tuple[str, ...]
    run: Callable[..., Any]

    def schema(self) -> dict[str, Any]:
        properties = {k: {"type": "string", "description": v} for k, v in self.parameters.items()}
        return {"type": "function", "function": {
            "name": self.name, "description": self.description,
            "parameters": {"type": "object", "properties": properties, "required": list(self.required)}}}


class Toolbox:
    def __init__(self, confirm: Confirm, clock: Callable[[], datetime] = datetime.now) -> None:
        home = Path.home()
        config = Path(os.environ.get("XDG_CONFIG_HOME") or home / ".config")
        data = Path(os.environ.get("XDG_DATA_HOME") or home / ".local/share")
        state = Path(os.environ.get("XDG_STATE_HOME") or home / ".local/state")
        self.confirm, self.clock, self.old = confirm, clock, state / "omachat/replaced"
        self.phone = Phone(data)
        self.heard = ""  # what the user said and wrote down; a number to call must come from somewhere
        self.called = False  # one call for each message of the user, whatever the model does
        self.notes = Notes(home / "Notes", self.old)
        self.agenda = Agenda(config / "khal/config", data / "khal/calendars/personal",
                             lambda: self.clock().date())
        day = "today, tomorrow, a weekday, or YYYY-MM-DD"
        listed = [
            Tool("timer_set", "Start a countdown timer that rings after a length of time.",
                 {"length": "Such as 10m, 1h30m or 90s", "label": "What it is for"}, ("length",), self.timer_set),
            Tool("alarm_set", "Set an alarm or reminder that rings at a clock time.",
                 {"time": "HH:MM, 24 hours", "day": f"{day}. Leave out for the next time it is that late",
                  "repeat": "Only for a repeating alarm: daily, weekdays, weekend, or days like mon,wed",
                  "label": "What it is for"}, ("time",), self.alarm_set),
            Tool("alarm_list", "List the alarms and running timers.", {}, (), self.alarm_list),
            Tool("alarm_cancel", "Remove an alarm or stop a timer.",
                 {"which": "In the user's words, such as work or pasta"}, ("which",), self.alarm_cancel),
            Tool("calendar_list", "List calendar events. Use it for any question about plans or appointments.",
                 {"day": f"First day: {day}", "days": "How many days, 1 if left out"}, ("day",), self.calendar_list),
            Tool("calendar_add", "Add an event to the calendar.",
                 {"title": "The event", "day": day, "time": "Start, HH:MM. Leave out for a whole day",
                  "length": "Such as 1h or 30m. 1h if left out", "location": "Where"},
                 ("title", "day"), self.calendar_add),
            Tool("calendar_edit", "Change or move an event. Give only what changes.",
                 {"which": "The event in the user's words, such as dentist", "title": "New title", "day": f"New day: {day}",
                  "time": "New start, HH:MM", "length": "New length", "location": "New place"},
                 ("which",), self.calendar_edit),
            Tool("calendar_delete", "Delete an event.", {"which": "The event in the user's words, such as dentist"}, ("which",),
                 self.calendar_delete),
            Tool("note_create", "Write a new note.", {"title": "Short title", "text": "The whole text"},
                 ("title", "text"), self.note_create),
            Tool("note_add", "Add lines to the end of an existing note, such as items to a list.",
                 {"title": "The note's title", "text": "Only the new lines"}, ("title", "text"), self.note_add),
            Tool("note_edit", "Replace the text of an existing note. Read it first.",
                 {"title": "The note's title", "text": "The whole new text"}, ("title", "text"), self.note_edit),
            Tool("note_read", "Read one note in full.", {"title": "The note's title"}, ("title",), self.note_read),
            Tool("note_search", "Look up something the user wrote down, such as a password, number, list or idea.",
                 {"words": "One or two words to look for. Leave out to list the newest notes"}, (), self.note_search),
            Tool("now", "The current date, weekday and time.", {}, (), self.now),
            Tool("note_delete", "Delete a note.", {"title": "The note's title"}, ("title",), self.note_delete),
            Tool("call_history", "List recent phone calls, newest first, such as who called or which calls were missed.",
                 {"kind": "missed, incoming or outgoing. Leave out for all", "who": "Only calls with this person or number"},
                 (), self.call_history),
            Tool("call_start", "Call someone on the phone, at once.",
                 {"who": "The person in the user's words, such as Anna or Anna work, or a number exactly as the user gave it"},
                 ("who",), self.call_start),
            Tool("contact_find", "Look up a person's number, email, address or birthday in the contacts.",
                 {"who": "The person's name. Leave out to list everyone"}, (), self.contact_find),
        ]
        self.tools = {tool.name: tool for tool in listed}

    def schemas(self) -> list[dict[str, Any]]:
        return [tool.schema() for tool in self.tools.values()]

    def call(self, name: str, arguments: str) -> tuple[bool, Any]:
        """Runs a tool with JSON as the model wrote it. Mistakes come back as words the model can act on."""
        tool = self.tools.get(name)
        if tool is None:
            return False, f"There is no tool {name}. Tools: {', '.join(self.tools)}"
        try:
            given = json.loads(arguments or "{}")
        except json.JSONDecodeError:
            return False, "The arguments are not valid JSON"
        if not isinstance(given, dict):
            return False, "The arguments must be a JSON object"
        # Small models fill in every field; an empty one means it was not given.
        values = {k: str(v).strip() for k, v in given.items() if k in tool.parameters and v is not None}
        values = {k: v for k, v in values.items() if v and v.lower() not in ("none", "null")}
        if missing := [k for k in tool.required if k not in values]:
            return False, f"Missing: {', '.join(missing)}"
        try:
            return True, tool.run(**values)
        except (ValueError, RuntimeError, OSError, subprocess.SubprocessError) as error:
            return False, str(error)

    # Alarms and timers: Omalarm does the work, and rings with this app closed.
    @staticmethod
    def _omalarm(*arguments: str) -> dict[str, Any]:
        done = subprocess.run(["omalarm", *arguments, "--json"], capture_output=True, text=True, timeout=15)
        try:
            answer = json.loads(done.stdout)
        except json.JSONDecodeError:
            raise RuntimeError("The alarm service did not answer. Nothing was changed") from None
        if "error" in answer:
            raise ValueError(answer["error"]["message"])
        return dict(answer)

    def timer_set(self, length: str, label: str = "") -> Any:
        options = [f"--label={label}"] if label else []
        timer = self._omalarm("timer", f"{parse_seconds(length)}s", *options)["timer"]
        return {"id": timer["id"], "label": timer["label"], "rings": timer["next"]["text"]}

    def alarm_set(self, time: str, day: str = "", repeat: str = "", label: str = "") -> Any:
        options = [f"--label={label}"] if label else []
        if repeat and repeat.lower() not in ("once", "no", "never", "false"):
            options.append(f"--days={repeat.lower().replace(' ', '')}")
        elif day:
            options.append(f"--date={parse_day(day, self.clock()).isoformat()}")
        alarm = self._omalarm("add", f"{parse_time(time):%H:%M}", *options)["alarm"]
        return {"id": alarm["id"], "label": alarm["label"], "rings": alarm["next"]["text"]}

    def alarm_list(self) -> Any:
        state = self._omalarm("status")
        return [{"id": a["id"], "kind": kind, "label": a["label"],
                 "rings": a["next"]["text"] if a.get("next") else "off",
                 **({"repeats": ",".join(a["days"])} if a.get("days") else {})}
                for kind, key in (("alarm", "alarms"), ("timer", "timers")) for a in state[key]] or "None are set"

    def alarm_cancel(self, which: str) -> Any:
        state = self._omalarm("status")
        every = state["alarms"] + state["timers"]
        found = [a for a in every if a["id"] == which] or [a for a in every if alike(which, a["label"])]
        if not found and not telling(which):  # "the timer" is enough if there is only one, "gym timer" is not
            found = state["timers"] if "timer" in which.lower() else state["alarms"] if "alarm" in which.lower() else []
        if len(found) != 1:
            names = ", ".join(f"{a['id']} {a['label']}".strip() for a in every) or "none"
            raise ValueError(f'"{which}" is not one alarm or timer. There are: {names}')
        self._omalarm("remove", found[0]["id"])
        return {"removed": found[0]["id"], "label": found[0]["label"]}

    def calendar_list(self, day: str, days: str = "1") -> Any:
        count = int(days) if days.isdigit() else 1
        return self.agenda.list(parse_day(day, self.clock()), count) or "No events"

    def calendar_add(self, title: str, day: str, time: str = "", length: str = "1h", location: str = "") -> Any:
        at = parse_time(time) if time and time.lower() != "all day" else None
        return self.agenda.add(title, parse_day(day, self.clock()), at, max(1, parse_seconds(length) // 60), location)

    def calendar_edit(self, which: str, title: str = "", day: str = "", time: str = "", length: str = "",
                      location: str = "") -> Any:
        return self.agenda.edit(which, title, parse_day(day, self.clock()) if day else None,
                                parse_time(time) if time else None,
                                max(1, parse_seconds(length) // 60) if length else None, location)

    def calendar_delete(self, which: str) -> Any:
        event = self.agenda.describe(which)
        if not self.confirm("Delete this event?", f"{event['title']}\n{event['date']}, {event['time']}", "Delete"):
            return "The user said no. It was not deleted"
        return {"deleted": self.agenda.delete(which, self.old)["title"]}

    def contact_find(self, who: str = "") -> Any:
        return self.phone.contacts(who) or f'No contact matches "{who}"'

    def call_history(self, kind: str = "", who: str = "") -> Any:
        kind = kind.lower().removesuffix(" calls")
        if kind in ("all", "any", "recent"):
            kind = ""
        if kind not in ("", "missed", "incoming", "outgoing"):
            raise ValueError("The kind is missed, incoming or outgoing")
        return self.phone.history(kind, who) or "No such calls"

    def call_start(self, who: str) -> Any:
        if self.called:
            raise ValueError("A call was already placed for this request. Do not call again")
        line = self.phone.find(who, self.heard)
        self.called = True  # even if it fails: the call may have started
        self.phone.dial(line.number)
        return {"calling": line.name or line.number, **({"number": line.number} if line.name else {})}

    def now(self) -> Any:
        return f"{self.clock():%A %Y-%m-%d %H:%M}"

    def note_create(self, title: str, text: str) -> Any:
        return {"created": self.notes.create(title, text)}

    def note_add(self, title: str, text: str) -> Any:
        if not self.notes.matches(title):  # what small models call for a new list, too
            return self.note_create(title, text)
        return {"added to": self.notes.append(title, text)}

    def note_edit(self, title: str, text: str) -> Any:
        name = self.notes.get(title).stem
        if not self.confirm(f'Replace "{name}"?', text[:600], "Replace"):
            return "The user said no. It was not changed"
        return {"changed": self.notes.replace(name, text)}

    def note_read(self, title: str) -> Any:
        return self.notes.read(title)

    def note_search(self, words: str = "") -> Any:
        return self.notes.search(words) or "No notes found"

    def note_delete(self, title: str) -> Any:
        name = self.notes.get(title).stem
        if not self.confirm("Delete this note?", name, "Delete"):
            return "The user said no. It was not deleted"
        return {"deleted": self.notes.delete(name)}
