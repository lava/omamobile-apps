# SPDX-License-Identifier: MIT
"""The conversation: asks the model, runs the tools it calls, and tells what happens as events."""

from __future__ import annotations

import hashlib
import json
import time
from collections.abc import Callable
from datetime import datetime
from typing import Any

from .server import Server, Stopped
from .tools import Toolbox

ROUNDS = 6
# Where a phone number may come from, besides the contacts and the call history. Not from what the model wrote.
SOURCES = ("note_read", "note_search", "calendar_list")
KEEP = 24  # messages; older ones are forgotten so that the context never fills up
SYSTEM = """You are the assistant on the user's phone, and you act through your tools. Answer briefly, in plain text.
When the user wants something that a tool does, call it at once. Do not ask back for what can be looked up or left out. \
Pass days and times on in the user's words, such as tomorrow or friday, and only those the user gave.
If the user asks for something personal, such as a password or a list, look it up in the notes.
Never say that something was done unless a tool did it.
Questions of general knowledge and sums you answer yourself, without a tool. \
You have no internet, so no news, weather or live information."""

Emit = Callable[..., None]


class Agent:
    def __init__(self, server: Server, tools: Toolbox, emit: Emit) -> None:
        self.server, self.tools, self.emit = server, tools, emit
        self.messages: list[dict[str, Any]] = []

    def _body(self, messages: list[dict[str, Any]], limit: int) -> dict[str, Any]:
        return {"messages": [{"role": "system", "content": SYSTEM}, *messages],
                "tools": self.tools.schemas(), "max_tokens": limit}

    def warm(self) -> bool:
        """Has the model read the instructions and tools now, so that the first answer comes sooner. That is
        kept in a file for the next time; True if it was there."""
        model = self.server.model
        assert model is not None
        body = self._body([{"role": "user", "content": "."}], 1)
        size = model.path.stat().st_size
        name = f"{model.id}-{hashlib.sha256(json.dumps([body, size]).encode()).hexdigest()[:16]}.bin"
        restored = self.server.slot("restore", name)
        for _ in self.server.chat(body):  # nearly nothing to do when restored
            pass
        if not restored:
            for old in self.server.kept.glob(f"{model.id}-*.bin"):
                old.unlink()
            self.server.slot("save", name)
        return restored

    def _trim(self) -> None:
        while len(self.messages) > KEEP or (self.messages and self.messages[0]["role"] != "user"):
            self.messages.pop(0)

    def ask(self, text: str) -> None:
        before = list(self.messages)
        guard = self.server.guard
        if guard is not None:
            guard.hottest = guard.halts = 0
        self._trim()
        self.messages.append({"role": "user", "content": text})
        began, first, read, written, read_ms, write_ms = time.monotonic(), 0.0, 0, 0, 0.0, 0.0
        good, self.tools.called = True, False
        try:
            for turn in range(ROUNDS):
                said = ""
                calls: dict[int, dict[str, str]] = {}
                for chunk in self.server.chat(self._body(self.messages, 700)):
                    if timing := chunk.get("timings"):
                        read, written = read + timing["prompt_n"], written + timing["predicted_n"]
                        read_ms, write_ms = read_ms + timing["prompt_ms"], write_ms + timing["predicted_ms"]
                    for choice in chunk.get("choices", []):
                        delta = choice.get("delta", {})
                        if not first and (delta.get("content") or delta.get("tool_calls")):
                            first = time.monotonic() - began
                        if delta.get("reasoning_content"):
                            self.emit("thinking")
                        if delta.get("content"):
                            said += delta["content"]
                            self.emit("text", text=delta["content"])
                        for part in delta.get("tool_calls") or []:
                            call = calls.setdefault(part.get("index", 0), {"id": "", "name": "", "arguments": ""})
                            call["id"] = part.get("id") or call["id"]
                            call["name"] += part.get("function", {}).get("name") or ""
                            call["arguments"] += part.get("function", {}).get("arguments") or ""
                if not calls:
                    if not said.strip() and not good:  # some models say nothing then
                        said = "That did not work."
                        self.emit("text", text=said)
                    self.messages.append({"role": "assistant", "content": said})
                    break
                wanted: list[dict[str, Any]] = [{"id": c["id"] or f"call{turn}{i}", "type": "function",
                           "function": {"name": c["name"], "arguments": c["arguments"] or "{}"}}
                          for i, c in sorted(calls.items())]
                try:  # the chat template needs arguments that parse
                    for asked in wanted:
                        json.loads(asked["function"]["arguments"])
                except json.JSONDecodeError:
                    raise RuntimeError("The model wrote a tool call that makes no sense. Try other words") from None
                self.messages.append({"role": "assistant", "content": said, "tool_calls": wanted})
                for asked in wanted:
                    if self.server.stop.is_set():
                        raise Stopped
                    name, arguments = asked["function"]["name"], asked["function"]["arguments"]
                    self.tools.heard = "\n".join(m["content"] for m in self.messages if m["role"] == "user"
                                                 or m.get("name") in SOURCES)
                    good, result = self.tools.call(name, arguments)
                    self.emit("tool", name=name, arguments=json.loads(arguments), ok=good, result=result)
                    answer = json.dumps(result if good else {"error": result}, ensure_ascii=False)
                    self.messages.append({"role": "tool", "tool_call_id": asked["id"], "name": name, "content": answer})
            else:
                raise RuntimeError("The model kept calling tools without coming to an end")
        except (Stopped, RuntimeError):
            self.messages = before
            raise
        self.emit("stats", seconds=round(time.monotonic() - began, 1), first=round(first, 1), read=read, written=written,
                  read_rate=round(1000 * read / read_ms, 1) if read_ms else 0,
                  write_rate=round(1000 * written / write_ms, 1) if write_ms else 0,
                  hottest=round(guard.hottest / 1000) if guard else 0, halts=guard.halts if guard else 0)


def fixed_clock(text: str) -> Callable[[], datetime]:
    moment = datetime.fromisoformat(text)
    return lambda: moment
