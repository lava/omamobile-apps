# SPDX-License-Identifier: MIT
"""Keeps a busy process from overheating the phone.

On a Pixel 6a two big cores at full speed go from 65 to 115 degrees in about three seconds, at which the kernel shuts
the phone down; its own throttling is too slow for that. So the process is halted while any core is hotter than HOT.

python -m omachat.heat COMMAND...   runs a command that way, and tells how hot it got
"""

from __future__ import annotations

import os
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

HOT, COOL = 90_000, 78_000  # millidegrees
EVERY = 0.05


def core_sensors(root: Path = Path("/sys/class/thermal")) -> list[Path]:
    """The CPU's own sensors, which are the quick ones: big-thermal, mid-thermal, little-thermal and the like."""
    found = []
    for zone in sorted(root.glob("thermal_zone*")):
        try:
            kind = (zone / "type").read_text().strip()
        except OSError:
            continue
        if kind in ("big-thermal", "mid-thermal", "little-thermal") or kind.startswith("cpu"):
            found.append(zone / "temp")
    return found


def cool_cores(root: Path = Path("/sys/devices/system/cpu/cpufreq")) -> str:
    """The cores to compute on, as taskset takes them: the second fastest kind if there are three, else any ("").

    Measured on a Pixel 6a with LFM3 1.7B: the two mid cores write 7.8 tokens/s at 62 degrees. With one big core
    added it is 8.7 at 99 degrees, and with two and no guard the phone shut down."""
    kinds = []
    for policy in root.glob("policy*"):
        try:
            kinds.append((int((policy / "cpuinfo_max_freq").read_text()), (policy / "related_cpus").read_text().split()))
        except (OSError, ValueError):
            return ""
    return ",".join(sorted(kinds)[-2][1]) if len(kinds) == 3 else ""


class Guard:
    """Watches from start() until the process ends or stop()."""

    def __init__(self, process: subprocess.Popen[bytes], sensors: list[Path] | None = None) -> None:
        self.process, self.sensors = process, core_sensors() if sensors is None else sensors
        self.hottest, self.halted, self.halts = 0, 0.0, 0
        self._done = threading.Event()
        self._thread = threading.Thread(target=self._watch, daemon=True)

    def start(self) -> None:
        if self.sensors:
            self._thread.start()

    def stop(self) -> None:
        self._done.set()
        if self._thread.is_alive():
            self._thread.join()

    def _now(self) -> int:
        """The hottest core. A sensor that cannot be read counts as hot: better slow than off."""
        hottest = 0
        for sensor in self.sensors:
            try:
                hottest = max(hottest, int(sensor.read_text()))
            except (OSError, ValueError):
                return HOT
        return hottest

    def _signal(self, number: signal.Signals) -> None:
        if self.process.poll() is None:
            self.process.send_signal(number)

    def _watch(self) -> None:
        try:
            while not self._done.wait(EVERY) and self.process.poll() is None:
                now = self._now()
                self.hottest = max(self.hottest, now)
                if now < HOT:
                    continue
                self._signal(signal.SIGSTOP)
                self.halts += 1
                began = time.monotonic()
                while not self._done.wait(EVERY) and self._now() > COOL and time.monotonic() - began < 30:
                    pass
                self.halted += time.monotonic() - began
                self._signal(signal.SIGCONT)
        finally:
            self._signal(signal.SIGCONT)


def main() -> None:
    guard = Guard(subprocess.Popen(sys.argv[1:]))
    if not guard.sensors:
        guard.process.kill()
        sys.exit("No temperature sensors here")
    guard.start()
    code = guard.process.wait()
    guard.stop()
    print(f"hottest {guard.hottest / 1000:.0f} C, halted {guard.halts} times for {guard.halted:.1f} s", file=sys.stderr)
    sys.exit(code)


if __name__ == "__main__":
    os.nice(-10) if os.geteuid() == 0 else None
    main()
