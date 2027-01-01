# SPDX-License-Identifier: MIT
"""Runs llama-server for one model at a time, on loopback, and streams chat completions from it."""

from __future__ import annotations

import ctypes
import http.client
import json
import os
import secrets
import signal
import socket
import subprocess
import threading
import time
from collections.abc import Iterator
from pathlib import Path
from typing import Any

from .heat import Guard, cool_cores
from .models import Model


class Stopped(Exception):
    """The user asked to stop."""


def _child() -> None:
    """In the new process: it ends with us, and goes first if memory runs out, before the phone's shell."""
    ctypes.CDLL(None).prctl(1, signal.SIGTERM)
    Path("/proc/self/oom_score_adj").write_text("900")


def available_bytes() -> int:
    for line in Path("/proc/meminfo").read_text().splitlines():
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) * 1024
    return 0


class Server:
    def __init__(self) -> None:
        self.model: Model | None = None
        self.stop = threading.Event()
        self.guard: Guard | None = None
        self._process: subprocess.Popen[bytes] | None = None
        self._connection: http.client.HTTPConnection | None = None
        self._port, self._key = 0, ""
        cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
        self.kept = cache / "omachat"  # what a model has read, see slot()

    def _headers(self) -> dict[str, str]:
        return {"Authorization": f"Bearer {self._key}", "Content-Type": "application/json"}

    def interrupt(self) -> None:
        """From another thread: ends what is being loaded or answered."""
        self.stop.set()
        connection = self._connection
        if connection is not None and connection.sock is not None:
            try:
                connection.sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def unload(self) -> None:
        process, self._process, self.model = self._process, None, None
        if self.guard is not None:
            self.guard.stop()  # and so it is not halted, and can end
            self.guard = None
        if process is not None and process.poll() is None:
            process.terminate()
            try:
                process.wait(8)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()

    def load(self, model: Model) -> float:
        """Call it from a thread that lives as long as the server should: _child ties them together."""
        self.unload()
        if not model.path.is_file():
            raise RuntimeError(f"{model.path} is missing")
        need = model.needs
        if (free := available_bytes()) < need:
            raise RuntimeError(f"{model.name} needs {need / 1e9:.1f} GB of memory and {free / 1e9:.1f} GB is free. "
                               "Close some apps and try again")
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            self._port = probe.getsockname()[1]
        self._key = secrets.token_hex(16)
        cores = os.environ.get("OMACHAT_CORES", cool_cores())
        threads = os.environ.get("OMACHAT_THREADS") or str(len(cores.split(",")) if cores else 4)
        command = ["taskset", "-c", cores] if cores else []
        ours = Path("/usr/local/lib/omachat/llama-server")
        program = os.environ.get("OMACHAT_LLAMA") or (str(ours) if ours.is_file() else "llama-server")
        command += [program, "--model", str(model.path),
                    "--host", "127.0.0.1", "--port", str(self._port), "--threads", threads,
                    "-c", "6144", "-np", "1", "--jinja", "--no-webui", "--slot-save-path", str(self.kept)]
        state = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state") / "omachat"
        state.mkdir(parents=True, exist_ok=True)
        self.kept.mkdir(parents=True, exist_ok=True)
        began = time.monotonic()
        with open(state / "llama.log", "wb") as log:
            self._process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                                             preexec_fn=_child, env={**os.environ, "LLAMA_API_KEY": self._key})
        self.guard = Guard(self._process)
        self.guard.start()
        while True:
            if self.stop.is_set():
                self.unload()
                raise Stopped
            if self._process.poll() is not None:
                self._process = None
                raise RuntimeError(f"{model.name} did not start. See {state / 'llama.log'}")
            try:
                connection = http.client.HTTPConnection("127.0.0.1", self._port, timeout=5)
                connection.request("GET", "/health")
                if connection.getresponse().status == 200:
                    self.model = model
                    return time.monotonic() - began
            except OSError:
                pass
            time.sleep(0.1)

    def slot(self, action: str, name: str) -> bool:
        """Saves what the model has read so far to a file, or restores it, which is much quicker than reading."""
        if action == "restore" and not (self.kept / name).is_file():
            return False
        connection = http.client.HTTPConnection("127.0.0.1", self._port, timeout=60)
        try:
            connection.request("POST", f"/slots/0?action={action}", json.dumps({"filename": name}), self._headers())
            return connection.getresponse().status == 200
        except (OSError, http.client.HTTPException):
            return False
        finally:
            connection.close()

    def chat(self, body: dict[str, Any]) -> Iterator[dict[str, Any]]:
        """The chunks of a streamed completion."""
        if self.model is None or self._process is None or self._process.poll() is not None:
            raise RuntimeError("The model is not running. Choose it again")
        body = {**self.model.sampling, "chat_template_kwargs": self.model.template, "cache_prompt": True,
                "stream": True, "stream_options": {"include_usage": True}, **body}
        connection = http.client.HTTPConnection("127.0.0.1", self._port, timeout=600)
        try:
            connection.connect()
            self._connection = connection
            if self.stop.is_set():
                raise Stopped
            connection.request("POST", "/v1/chat/completions", json.dumps(body), self._headers())
            response = connection.getresponse()
            if response.status != 200:
                text = response.read().decode(errors="replace")
                try:
                    text = json.loads(text)["error"]["message"]
                except (ValueError, KeyError, TypeError):
                    pass
                raise RuntimeError(f"The model refused: {text[:300]}")
            while line := response.readline():
                if self.stop.is_set():
                    raise Stopped
                if line.startswith(b"data: ") and line.strip() != b"data: [DONE]":
                    chunk = json.loads(line[6:])
                    if "error" in chunk:
                        raise RuntimeError(str(chunk["error"].get("message", chunk["error"])))
                    yield chunk
            if self.stop.is_set():
                raise Stopped
        except (OSError, http.client.HTTPException) as error:
            if self.stop.is_set():
                raise Stopped from None
            raise RuntimeError(f"The model stopped answering ({error}). It may have run out of memory") from None
        finally:
            self._connection = None
            connection.close()
