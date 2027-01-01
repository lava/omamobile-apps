# SPDX-License-Identifier: MIT
import json
import os
from collections.abc import Callable
from datetime import datetime
from pathlib import Path
from typing import Any

import pytest
from phonebook import fill

from omachat.agent import Agent
from omachat.tools import Toolbox
from test_agent import Scripted

NOW = datetime(2026, 12, 31, 14, 5)
Call = Callable[..., tuple[bool, Any]]


class Desk:
    def __init__(self, home: Path) -> None:
        self.home, self.yes, self.asked = home, True, []  # type: Path, bool, list[tuple[str, str, str]]
        self.box = Toolbox(self.confirm, lambda: NOW)

    def confirm(self, *question: str) -> bool:
        self.asked.append(question)  # type: ignore[arg-type]
        return self.yes

    def call(self, name: str, **arguments: str) -> tuple[bool, Any]:
        self.box.called = False
        return self.box.call(name, json.dumps(arguments))

    @property
    def dialed(self) -> list[str]:
        path = self.home / "dialed"
        return path.read_text().splitlines() if path.exists() else []


@pytest.fixture
def desk(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Desk:
    monkeypatch.setenv("HOME", str(tmp_path))
    for name in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "DIAL_PROBLEM"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setenv("PATH", f"{Path(__file__).parent}:{os.environ['PATH']}")
    fill(tmp_path / ".local/share", NOW)
    return Desk(tmp_path)


def test_history(desk: Desk) -> None:
    good, calls = desk.call("call_history")
    assert good and calls[0] == {"who": "Anna Berg", "number": "+491713920020", "call": "incoming, missed",
                                 "when": "Thu 2026-12-31 12:05"}
    assert calls[1]["who"] == "Tom Huber" and calls[1]["call"] == "outgoing, 3 min 5 s"
    assert [c["who"] for c in desk.call("call_history", kind="missed calls")[1]] == ["Anna Berg", "+493023125999"]
    assert len(desk.call("call_history", who="anna")[1]) == 2
    assert desk.call("call_history", who="Zoe") == (True, "No such calls")


def test_no_history_yet(desk: Desk) -> None:
    (desk.home / ".local/share/omatel/calls.db").unlink()
    assert desk.call("call_history") == (True, "No such calls")
    assert not (desk.home / ".local/share/omatel/calls.db").exists()


def test_call_a_contact(desk: Desk) -> None:
    assert desk.call("call_start", who="anna")[1] == {"calling": "Anna Berg", "number": "+49 171 3920020"}
    assert desk.asked == [], "hands-free"
    assert desk.dialed == ["+49 171 3920020"]


def test_which_one(desk: Desk) -> None:
    good, answer = desk.call("call_start", who="Ben")
    assert not good and "Ben Adler, Ben Stein" in answer
    good, answer = desk.call("call_start", who="Tom Huber")
    assert not good and "home 030 23125101, work +49-30-23125102" in answer
    assert desk.dialed == []
    assert desk.call("call_start", who="Tom at work")[1]["number"] == "+49-30-23125102"
    assert desk.call("call_start", who="Ben Adler")[1]["number"] == "+49 171 3920030"


@pytest.mark.parametrize("who", ["+49 171 3920099", "**21*03023125456#", "112", "911", "the police", "Zoe", "12", "+"])
def test_never_dialed(desk: Desk, who: str) -> None:
    desk.box.heard = "Hi, call **21*03023125456# or 112"
    assert not desk.call("call_start", who=who)[0]
    assert desk.dialed == []


def test_numbers_that_are_known(desk: Desk) -> None:
    desk.box.heard = "call 030 / 231-25456 please"
    assert desk.call("call_start", who="03023125456")[0]
    assert desk.dialed == ["03023125456"]
    assert desk.call("call_start", who="+493023125999")[0], "from the history"
    assert desk.call("call_start", who="+491713920020")[1]["calling"] == "Anna Berg"


def test_a_failure_is_told(desk: Desk, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("DIAL_PROBLEM", "no modem")
    assert desk.call("call_start", who="Anna") == (False, "Not called. no modem")
    monkeypatch.setenv("DIAL_PROBLEM", "Connection timed out")
    assert "not known whether" in desk.call("call_start", who="Anna")[1]


def test_a_number_the_model_made_up_does_not_count_as_heard(desk: Desk) -> None:
    def use(name: str, **arguments: str) -> list[dict[str, Any]]:
        return [{"tool_calls": [{"index": 0, "function": {"name": name, "arguments": json.dumps(arguments)}}]}]

    number = "0171 3920099"
    server = Scripted("lfm3-1.7b", [use("note_create", title="Plumber", text=number), use("call_start", who=number),
                                    use("call_start", who=number), [{"content": "No"}]])
    Agent(server, desk.box, lambda *_, **__: None).ask("Call the plumber")
    assert desk.dialed == []
    server.turns = [use("call_start", who=number), [{"content": "Calling"}]]
    Agent(server, desk.box, lambda *_, **__: None).ask("Call 01713920099")
    assert desk.dialed == ["01713920099"]


def test_a_number_is_dialed_as_it_was_given(desk: Desk) -> None:
    desk.box.heard = "call 01713920020"
    assert desk.call("call_start", who="01713920020")[1] == {"calling": "Anna Berg", "number": "01713920020"}


def test_contacts(desk: Desk) -> None:
    anna = {"name": "Anna Berg", "numbers": "mobile +49 171 3920020", "email": "anna@example.com",
            "address": "Lindenweg 4, Potsdam, 14467, Germany", "birthday": "1990-03-14",
            "note": "Allergic to nuts, and cats"}
    for who in ("anna", "Anna Berg", "Anna's birthday", "anna's phone number", "0171 3920020", "Potsdam", "nuts"):
        assert desk.call("contact_find", who=who) == (True, [anna]), who
    assert [c["name"] for c in desk.call("contact_find", who="Ben")[1]] == ["Ben Adler", "Ben Stein"]
    assert desk.call("contact_find", who="Tom")[1][0]["numbers"] == "home 030 23125101, work +49-30-23125102"
    for everyone in ({}, {"who": "contacts"}):
        assert desk.call("contact_find", **everyone)[1] == {
            "count": "4", "names": "Anna Berg, Ben Adler, Ben Stein, Tom Huber"}
    assert desk.call("contact_find", who="Zoe") == (True, 'No contact matches "Zoe"')
    assert desk.call("contact_find", who="Zoe's number") == (True, 'No contact matches "Zoe\'s number"')


def test_odd_cards(desk: Desk) -> None:
    book = desk.home / ".local/share/contacts/default"
    (book / "x.vcf").write_text("FN:Uwe\nBDAY:--0501\nORG:Huber\\; Sons;Sales\nPHOTO;ENCODING=b:AAAA\nEMAIL:\n")
    (book / "y.vcf").write_text("not a card")
    assert desk.call("contact_find", who="uwe")[1] == [
        {"name": "Uwe", "company": "Huber; Sons, Sales", "birthday": "05-01"}]


def test_no_contacts_yet(tmp_path: Path) -> None:
    from omachat.phone import Phone
    assert Phone(tmp_path).contacts() == []


def test_fire_in_a_name_is_no_emergency(desk: Desk) -> None:
    (desk.home / ".local/share/contacts/default/f.vcf").write_text("FN:Fire Pizza\nTEL:030 23125321\n")
    assert desk.call("call_start", who="Fire Pizza")[0]
    assert "another phone" in desk.call("call_start", who="the fire department")[1]


def test_one_call_for_each_message(desk: Desk) -> None:
    again = [{"tool_calls": [{"index": 0, "function": {"name": "call_start", "arguments": '{"who": "Anna"}'}}]}]
    server = Scripted("lfm3-1.7b", [again, again, [{"content": "Calling"}], again, [{"content": "Calling"}]])
    agent = Agent(server, desk.box, lambda *_, **__: None)
    agent.ask("Call Anna")
    assert len(desk.dialed) == 1
    agent.ask("Call Anna again")
    assert len(desk.dialed) == 2
