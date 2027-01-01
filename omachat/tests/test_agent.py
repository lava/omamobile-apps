# SPDX-License-Identifier: MIT
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from omachat.agent import Agent
from omachat.models import by_id
from omachat.server import Server
from omachat.tools import Toolbox


class Scripted(Server):
    """Says what it is told to, one list of deltas for each turn."""

    def __init__(self, model: str, turns: list[list[dict[str, Any]]]) -> None:
        super().__init__()
        self.model, self.turns, self.asked = by_id(model), turns, []  # type: ignore[assignment]

    def chat(self, body: dict[str, Any]) -> Iterator[dict[str, Any]]:
        self.asked.append(body)  # type: ignore[attr-defined]
        for delta in self.turns.pop(0):
            yield {"choices": [{"delta": delta}]}


@pytest.fixture
def events(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> list[tuple[str, Any]]:
    monkeypatch.setenv("HOME", str(tmp_path))
    return []


def agent(server: Server, events: list[tuple[str, Any]]) -> Agent:
    return Agent(server, Toolbox(lambda *_: True), lambda event, **f: events.append((event, f)))


def test_native_call_in_pieces(events: list[tuple[str, Any]]) -> None:
    part = [{"tool_calls": [{"index": 0, "id": "x", "function": {"name": "note_create", "arguments": '{"title": "A'}}]},
            {"tool_calls": [{"index": 0, "function": {"arguments": '", "text": "b"}'}}]}]
    server = Scripted("lfm3-1.7b", [part, [{"content": "Do"}, {"content": "ne"}]])
    agent(server, events).ask("note")
    assert [e for e, _ in events] == ["tool", "text", "text", "stats"]
    assert events[0][1]["result"] == {"created": "A"}


def test_a_failure_leaves_the_conversation(events: list[tuple[str, Any]]) -> None:
    bad = [{"tool_calls": [{"index": 0, "function": {"name": "x", "arguments": "{"}}]}]
    helper = agent(Scripted("lfm3-1.7b", [bad]), events)
    with pytest.raises(RuntimeError):
        helper.ask("?")
    assert helper.messages == []


def test_a_failed_tool_is_never_passed_over_in_silence(events: list[tuple[str, Any]]) -> None:
    call = [{"tool_calls": [{"index": 0, "function": {"name": "note_read", "arguments": '{"title": "none"}'}}]}]
    agent(Scripted("gemma4-e2b", [call, []]), events).ask("read it")
    assert [e for e, _ in events] == ["tool", "text", "stats"]
