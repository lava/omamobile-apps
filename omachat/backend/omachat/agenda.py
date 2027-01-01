# SPDX-License-Identifier: MIT
"""The calendar: khal's local store, which the home screen's Calendar widget shows too.

khal lists (it works out repeating events); single events are written here as .ics files.
"""

from __future__ import annotations

import hashlib
import os
import subprocess
from collections.abc import Callable
from datetime import date, datetime, time, timedelta, timezone
from pathlib import Path
from typing import Any
from uuid import uuid4

from icalendar import Calendar, Component, Event

from .when import alike

CONFIG = """# Written by Omachat because there was none.
[calendars]
[[personal]]
path = {store}
type = calendar

[locale]
timeformat = %H:%M
dateformat = %Y-%m-%d
longdateformat = %Y-%m-%d
datetimeformat = %Y-%m-%d %H:%M
longdatetimeformat = %Y-%m-%d %H:%M

[default]
default_calendar = personal
"""
FIELDS = ["uid", "start-date-long", "start-time", "end-time", "title", "location"]


def moment(event: Component, name: str) -> Any:
    """A date or a datetime, or None. icalendar's own types allow much more here."""
    return getattr(event[name], "dt") if name in event else None


def short_id(uid: str) -> str:
    return "e" + hashlib.sha1(uid.encode()).hexdigest()[:4]


class Agenda:
    def __init__(self, config: Path, store: Path, today: Callable[[], date] = date.today) -> None:
        self.config, self.store, self.today = config, store, today

    def prepare(self) -> None:
        self.store.mkdir(parents=True, exist_ok=True)
        if not self.config.exists():
            self.config.parent.mkdir(parents=True, exist_ok=True)
            self.config.write_text(CONFIG.format(store=self.store))

    def list(self, first: date, days: int) -> list[dict[str, str]]:
        self.prepare()
        form = "\x1f".join("{" + f + "}" for f in FIELDS) + "\x1e"
        done = subprocess.run(
            ["khal", "-c", str(self.config), "list", "--once", "--day-format", "", "--format", form,
             first.isoformat(), f"{max(1, min(days, 366))}d"],
            capture_output=True, text=True, timeout=60, env={**os.environ, "NO_COLOR": "1"})
        if done.returncode:
            raise RuntimeError("The calendar cannot be read: " + (done.stderr.strip().splitlines() or ["?"])[-1])
        events = []
        for record in done.stdout.split("\x1e"):
            parts = record.strip("\n").split("\x1f")
            if len(parts) != len(FIELDS):
                continue
            uid, day, start, end, title, location = (p.strip() for p in parts)
            event = {"id": short_id(uid), "title": title, "date": day,
                     "time": f"{start}-{end}" if start else "all day"}
            if location:
                event["location"] = location
            events.append(event)
        return events

    def _write(self, path: Path, calendar: Calendar) -> None:
        new = path.with_name(f".{path.name}.new")
        new.write_bytes(calendar.to_ical())
        new.replace(path)

    def add(self, title: str, day: date, at: time | None, minutes: int, location: str) -> dict[str, Any]:
        self.prepare()
        if not title.strip():
            raise ValueError("The event needs a title")
        uid = f"{uuid4()}@omachat"
        event = Event()
        event.add("uid", uid)
        event.add("dtstamp", datetime.now(timezone.utc))
        event.add("summary", title.strip())
        if location:
            event.add("location", location)
        self._time(event, day, at, minutes)
        calendar = Calendar()
        calendar.add("prodid", "-//Omamobile//Omachat//EN")
        calendar.add("version", "2.0")
        calendar.add_component(event)
        self._write(self.store / f"{uid}.ics", calendar)
        return self._tell(event)

    @staticmethod
    def _time(event: Component, day: date, at: time | None, minutes: int) -> None:
        for name in ("DTSTART", "DTEND", "DURATION"):
            event.pop(name, None)
        if at is None:
            event.add("dtstart", day)
            event.add("dtend", day + timedelta(days=1))
        else:
            start = datetime.combine(day, at).astimezone()
            event.add("dtstart", start.astimezone(timezone.utc))
            event.add("dtend", (start + timedelta(minutes=minutes)).astimezone(timezone.utc))

    @staticmethod
    def _tell(event: Component) -> dict[str, Any]:
        start, end = moment(event, "DTSTART"), moment(event, "DTEND")
        told = {"id": short_id(str(event["UID"])), "title": str(event.get("SUMMARY", ""))}
        if isinstance(start, datetime):
            told["date"] = f"{start.astimezone():%a %Y-%m-%d}"
            told["time"] = f"{start.astimezone():%H:%M}" + (f"-{end.astimezone():%H:%M}" if end else "")
        else:
            told["date"], told["time"] = f"{start:%a %Y-%m-%d}", "all day"
        return told

    def _find(self, which: str) -> tuple[Path, Calendar, Component]:
        """By id, or by the title if only one coming event has it."""
        near = []
        for path in self.store.glob("*.ics"):
            try:
                calendar = Calendar.from_ical(path.read_bytes())
            except ValueError:
                continue
            for event in calendar.walk("VEVENT"):
                if short_id(str(event.get("UID", ""))) == which.strip():
                    return path, calendar, event
                start = moment(event, "DTSTART")
                day = start.astimezone().date() if isinstance(start, datetime) else start
                if alike(which, str(event.get("SUMMARY", ""))) and day >= self.today():
                    near.append((path, calendar, event))
        if len(near) == 1:
            return near[0]
        raise ValueError(f'No single event "{which}" in the local calendar. Use calendar_list to get its id')

    def describe(self, which: str) -> dict[str, Any]:
        return self._tell(self._find(which)[2])

    def edit(self, which: str, title: str, day: date | None, at: time | None, minutes: int | None,
             location: str) -> dict[str, Any]:
        path, calendar, event = self._find(which)
        if "RRULE" in event or len(calendar.walk("VEVENT")) > 1:
            raise ValueError("That event repeats. Repeating events cannot be changed here")
        if title:
            event.pop("SUMMARY", None)
            event.add("summary", title)
        if location:
            event.pop("LOCATION", None)
            event.add("location", location)
        if day or at or minutes:
            start = moment(event, "DTSTART")
            timed = isinstance(start, datetime)
            local = start.astimezone() if timed else None
            if minutes is None:
                end = moment(event, "DTEND")
                minutes = int((end - start).total_seconds() // 60) if timed and end else 60
            self._time(event, day or (local.date() if local else start), at or (local.time() if local else None), minutes)
        self._write(path, calendar)
        return self._tell(event)

    def delete(self, which: str, old: Path) -> dict[str, Any]:
        path, calendar, event = self._find(which)
        told = self._tell(event)
        old.mkdir(parents=True, exist_ok=True)
        (old / path.name).write_bytes(path.read_bytes())
        path.unlink()
        return told
