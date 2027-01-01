# SPDX-License-Identifier: MIT
import subprocess
import time
from collections.abc import Callable
from pathlib import Path

from omachat.heat import Guard, cool_cores, core_sensors


def state(process: subprocess.Popen[bytes]) -> str:
    return Path(f"/proc/{process.pid}/stat").read_text().rsplit(")", 1)[1].split()[0]


def soon(check: Callable[[], bool]) -> bool:
    end = time.monotonic() + 3
    while time.monotonic() < end:
        if check():
            return True
        time.sleep(0.02)
    return False


def test_halts_when_hot_and_goes_on(tmp_path: Path) -> None:
    for number, kind in enumerate(("big-thermal", "max170xx_battery")):
        zone = tmp_path / f"thermal_zone{number}"
        zone.mkdir()
        (zone / "type").write_text(kind)
        (zone / "temp").write_text("60000")
    sensors = core_sensors(tmp_path)
    assert sensors == [tmp_path / "thermal_zone0/temp"]
    process = subprocess.Popen(["sleep", "60"])
    guard = Guard(process, sensors)
    guard.start()
    try:
        time.sleep(0.2)
        assert state(process) == "S"
        sensors[0].write_text("95000")
        assert soon(lambda: state(process) == "T")
        sensors[0].write_text("85000")
        time.sleep(0.2)
        assert state(process) == "T", "not before it has cooled"
        sensors[0].write_text("70000")
        assert soon(lambda: state(process) == "S")
        sensors[0].unlink()
        assert soon(lambda: state(process) == "T"), "a sensor that is gone counts as hot"
        guard.stop()
        assert state(process) == "S", "never left halted"
        assert (guard.halts, guard.hottest) == (2, 95000)
    finally:
        guard.stop()
        process.kill()
        process.wait()


def test_cores(tmp_path: Path) -> None:
    for first, cores, speed in ((0, "0 1 2 3", 1803000), (4, "4 5", 2253000), (6, "6 7", 2802000)):
        policy = tmp_path / f"policy{first}"
        policy.mkdir()
        (policy / "related_cpus").write_text(cores + "\n")
        (policy / "cpuinfo_max_freq").write_text(f"{speed}\n")
    assert cool_cores(tmp_path) == "4,5"
    (tmp_path / "policy6/cpuinfo_max_freq").unlink()
    assert cool_cores(tmp_path) == ""
