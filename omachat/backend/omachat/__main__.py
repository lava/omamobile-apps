# SPDX-License-Identifier: MIT
"""python -m omachat serve          the app's other half: JSON lines on stdin and stdout
python -m omachat ask MODEL TEXT... one conversation in a terminal, one message per argument
"""

from __future__ import annotations

import json
import queue
import signal
import sys
import threading
from typing import Any

from .agent import Agent
from .models import MODELS, by_id
from .server import Server, Stopped
from .tools import Toolbox

_lock = threading.Lock()


def emit(event: str, **fields: Any) -> None:
    with _lock:
        sys.stdout.write(json.dumps({"event": event, **fields}, ensure_ascii=False) + "\n")
        sys.stdout.flush()


def serve() -> None:
    server = Server()
    work: queue.Queue[dict[str, Any] | None] = queue.Queue()
    answers: queue.Queue[bool] = queue.Queue()

    def confirm(title: str, message: str, accept: str) -> bool:
        while not answers.empty():
            answers.get_nowait()
        emit("confirm", title=title, message=message, accept=accept)
        return answers.get()

    def listen() -> None:
        for line in sys.stdin:
            command = json.loads(line)
            if command["do"] == "answer":
                answers.put(bool(command["yes"]))
            elif command["do"] == "stop":
                server.interrupt()
                answers.put(False)
            else:
                if command["do"] == "load":  # a new choice ends what the old model was doing
                    server.interrupt()
                    answers.put(False)
                work.put(command)
        server.interrupt()
        answers.put(False)
        work.put(None)

    agent = Agent(server, Toolbox(confirm), emit)
    emit("models", models=[m.describe() for m in MODELS])
    threading.Thread(target=listen, daemon=True).start()
    while (command := work.get()) is not None:
        server.stop.clear()
        try:
            if command["do"] == "load":
                model = by_id(command["model"])
                emit("loading", model=model.id)
                seconds = server.load(model)
                emit("reading", model=model.id)
                agent.warm()
                emit("ready", model=model.id, seconds=round(seconds, 1))
            elif command["do"] == "unload":
                server.unload()
                emit("unloaded")
            elif command["do"] == "clear":
                agent.messages.clear()
            elif command["do"] == "ask":
                agent.ask(command["text"])
        except Stopped:
            emit("stopped")
        except Exception as error:  # noqa: BLE001 - the app shows it, and goes on
            emit("error", text=str(error) or type(error).__name__)
        emit("idle", model=server.model.id if server.model else "", more=not work.empty())
    server.unload()


def ask(model: str, texts: list[str]) -> None:
    def confirm(title: str, message: str, accept: str) -> bool:
        return input(f"\n{title}\n{message}\n{accept}? [y/N] ").strip().lower() == "y"

    def show(event: str, **fields: Any) -> None:
        if event == "text":
            print(fields["text"], end="", flush=True)
        elif event != "thinking":
            print(f"\n  <{event}> {json.dumps(fields, ensure_ascii=False)}")

    server = Server()
    print(f"loaded in {server.load(by_id(model)):.1f} s")
    try:
        agent = Agent(server, Toolbox(confirm), show)
        for text in texts:
            print(f"\n> {text}")
            agent.ask(text)
    finally:
        server.unload()


def main() -> None:
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    if sys.argv[1:] == ["serve"]:
        serve()
    elif len(sys.argv) > 3 and sys.argv[1] == "ask":
        ask(sys.argv[2], sys.argv[3:])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
