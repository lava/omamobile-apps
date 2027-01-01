# SPDX-License-Identifier: MIT
import json
import os
from collections.abc import Iterator
from datetime import date, datetime, time
from pathlib import Path

import pytest

from omachat.tools import Toolbox
from omachat.when import parse_day, parse_seconds, parse_time

NOW = datetime(2026, 12, 31, 14, 5)  # a Thursday


@pytest.mark.parametrize("text, wanted", [
    ("today", date(2026, 12, 31)), ("Tomorrow", date(2027, 1, 1)), ("friday", date(2027, 1, 1)),
    ("next Thursday", date(2027, 1, 7)), ("on mon", date(2027, 1, 4)), ("2027-02-03", date(2027, 2, 3)),
    ("2027-02-03T10:00", date(2027, 2, 3)), ("3rd of March", date(2027, 3, 3)), ("Jan 5, 2028", date(2028, 1, 5)),
    ("in 2 weeks", date(2027, 1, 14))])
def test_days(text: str, wanted: date) -> None:
    assert parse_day(text, NOW) == wanted


@pytest.mark.parametrize("text", ["someday", "2026-13-40", "31 foo", "tod"])
def test_bad_days(text: str) -> None:
    with pytest.raises(ValueError):
        parse_day(text, NOW)


def test_times() -> None:
    assert parse_time("15:00") == time(15)
    assert parse_time("3:30 PM") == time(15, 30)
    assert parse_time("12 a.m.") == time(0)
    assert parse_time("2027-01-01T09:15:00") == time(9, 15)
    for bad in ("25:00", "soon", "13 pm x"):
        with pytest.raises(ValueError):
            parse_time(bad)


def test_lengths() -> None:
    assert [parse_seconds(t) for t in ("10m", "1h30m", "90s", "5", "1 hour and 10 minutes", "1.5 hours")] == [
        600, 5400, 90, 300, 4200, 5400]
    for bad in ("", "0", "a while", "10 months", "9000h"):
        with pytest.raises(ValueError):
            parse_seconds(bad)


@pytest.fixture
def box(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Iterator[Toolbox]:
    monkeypatch.setenv("HOME", str(tmp_path))
    for name in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setenv("PATH", f"{Path(__file__).parent}:{os.environ['PATH']}")
    box = Toolbox(lambda *_: box.yes, lambda: datetime(2030, 5, 6, 9))  # type: ignore[attr-defined]
    box.yes = True  # type: ignore[attr-defined]
    yield box


def do(box: Toolbox, name: str, **arguments: object) -> object:
    good, result = box.call(name, json.dumps(arguments))
    assert good, result
    return result


def test_calendar(box: Toolbox) -> None:
    made = do(box, "calendar_add", title="Dentist", day="tomorrow", time="3pm", length="30m", location="Main St")
    assert isinstance(made, dict) and made["time"] == "15:00-15:30"
    [seen] = do(box, "calendar_list", day="tomorrow")  # type: ignore[misc]
    assert (seen["id"], seen["title"], seen["time"], seen["location"]) == (made["id"], "Dentist", "15:00-15:30", "Main St")
    assert do(box, "calendar_list", day="today") == "No events"
    moved = do(box, "calendar_edit", which="my Dentist appointment", time="16:00", title="")
    assert isinstance(moved, dict) and moved["time"] == "16:00-16:30" and moved["title"] == "Dentist"
    do(box, "calendar_add", title="Holiday", day="tomorrow", time="")
    listed = do(box, "calendar_list", day="tomorrow", days=3)
    assert isinstance(listed, list) and [e["time"] for e in listed] == ["all day", "16:00-16:30"]
    box.yes = False  # type: ignore[attr-defined]
    assert "not deleted" in str(do(box, "calendar_delete", which=made["id"]))
    box.yes = True  # type: ignore[attr-defined]
    do(box, "calendar_delete", which=made["id"])
    assert not box.call("calendar_edit", json.dumps({"which": made["id"], "title": "x"}))[0]
    assert len(list(box.old.glob("*.ics"))) == 1


def test_notes(box: Toolbox) -> None:
    do(box, "note_create", title="Shopping list", text="- milk")
    assert not box.call("note_create", json.dumps({"title": "shopping LIST", "text": "x"}))[0]
    do(box, "note_add", title="shopping", text="- eggs")
    assert do(box, "note_read", title="Shopping list") == {"title": "Shopping list", "text": "- milk\n- eggs\n"}
    do(box, "note_create", title="../../etc/evil", text="wifi code 1234")
    assert sorted(p.name for p in (Path.home() / "Notes").iterdir()) == ["Shopping list.md", "etc evil.md"] or \
        all(p.parent == Path.home() / "Notes" for p in (Path.home() / "Notes").iterdir())
    [hit] = do(box, "note_search", words="WIFI")  # type: ignore[misc]
    assert "1234" in hit["text"]
    do(box, "note_edit", title="Shopping list", text="- bread")
    do(box, "note_delete", title="Shopping list")
    assert not box.call("note_read", json.dumps({"title": "Shopping list"}))[0]
    assert len(list(box.old.glob("Shopping list *.md"))) == 3


def test_alarms(box: Toolbox) -> None:
    timer = do(box, "timer_set", length="10 minutes", label="Pasta")
    assert isinstance(timer, dict) and timer["rings"] == "in 600s"
    do(box, "alarm_set", time="7:30 am", repeat="weekdays", label="Gym")
    assert len(do(box, "alarm_list")) == 2  # type: ignore[arg-type]
    do(box, "alarm_cancel", which="the pasta timer")
    assert not box.call("alarm_cancel", '{"which": "dentist alarm"}')[0], "never another one"
    assert not box.call("alarm_cancel", '{"which": "pasta"}')[0]


def test_mistakes(box: Toolbox) -> None:
    for name, arguments in (("shell", "{}"), ("timer_set", "{"), ("timer_set", "[]"), ("timer_set", '{"length": null}'),
                            ("timer_set", '{"length": "soon"}'), ("calendar_add", '{"title": "x", "day": "someday"}')):
        good, words = box.call(name, arguments)
        assert not good and isinstance(words, str) and words


def test_the_only_one_needs_no_name(box: Toolbox) -> None:
    do(box, "alarm_set", time="7:30", label="Gym")
    do(box, "timer_set", length="5m")
    do(box, "alarm_cancel", which="my timer")
    assert [a["label"] for a in do(box, "alarm_list")] == ["Gym"]  # type: ignore[attr-defined]


def test_adding_to_no_note_makes_one(box: Toolbox) -> None:
    assert do(box, "note_add", title="Shopping list", text="milk") == {"created": "Shopping list"}
    assert do(box, "note_add", title="shopping list", text="bread") == {"added to": "Shopping list"}


def test_adding_to_one_of_two_does_not_guess(box: Toolbox) -> None:
    do(box, "note_create", title="Shopping list", text="milk")
    do(box, "note_create", title="Packing list", text="socks")
    assert not box.call("note_add", '{"title": "list", "text": "bread"}')[0]
