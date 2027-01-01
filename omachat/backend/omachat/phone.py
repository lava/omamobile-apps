# SPDX-License-Identifier: MIT
"""Call history, contacts and outgoing calls. omatel's agent owns all three: the first two are only read here, and
it is asked over D-Bus to dial."""

from __future__ import annotations

import re
import shutil
import sqlite3
import subprocess
from collections.abc import Iterator
from contextlib import closing
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path

from .when import telling

KINDS = {"mobile": "mobile", "cell": "mobile", "home": "home", "work": "work", "office": "work"}
# The agent refuses these too, and more that the SIM card names. Here they are refused before anything is asked.
EMERGENCY = {"000", "110", "112", "118", "119", "911", "999"}
HELP = {"emergency", "police", "ambulance", "firefighters", "fire", "notruf", "polizei", "feuerwehr", "rettungsdienst",
        "department", "service", "services"}
NO_EMERGENCY = "Emergency calls do not work on this phone yet. Use another phone, now"
OUTCOMES = {"missed": "missed", "rejected": "declined", "blocked": "blocked", "unanswered": "no answer",
            "failed": "failed"}


@dataclass(frozen=True)
class Line:
    """One number of a contact."""
    name: str
    number: str
    kind: str


def digits(text: str) -> str:
    return re.sub(r"\D", "", text)


def same(a: str, b: str) -> bool:
    """+49 30 23125456 and 030 23125456 are one line: the last digits decide, unless a number is short."""
    a, b = digits(a), digits(b)
    size = min(len(a), len(b))
    return a == b if size < 7 else a[-min(size, 9):] == b[-min(size, 9):]


def numbers_in(text: str) -> set[str]:
    return {digits(m) for m in re.findall(r"\+?\d[\d ()/.\-]*\d", text)}


def properties(text: str) -> Iterator[tuple[str, str, str]]:
    """Key, options and value as it is written, of each line of a vCard."""
    for line in re.sub(r"\r?\n[ \t]", "", text).splitlines():
        if m := re.match(r'(?:[\w-]+\.)?([\w-]+)((?:;(?:"[^"]*"|[^":])*)?):(.*)', line):
            yield m[1].upper(), m[2].lower(), m[3]


def read_card(text: str) -> list[Line]:
    name, found = "", []
    for key, options, raw in properties(text):
        value = re.sub(r"\\(.)", r"\1", raw).strip()
        if key == "FN" or (key == "N" and not name):
            name = value if key == "FN" else " ".join(p for p in reversed(value.split(";")[:2]) if p)
        elif key == "TEL" and "fax" not in options and value:
            kind = next((k for word, k in KINDS.items() if word in options), "")
            found.append((re.sub(r"^tel:|;.*$", "", value), kind))
    return [Line(name, number, kind) for number, kind in found]


DETAILS = {"NICKNAME": "nickname", "EMAIL": "email", "ORG": "company", "TITLE": "job", "ADR": "address",
           "BDAY": "birthday", "URL": "web", "NOTE": "note"}
# What is asked about a contact, and so no part of the name: "Anna's work number".
ASKED = {"s", "of", "number", "numbers", "phone", "telephone", "contact", "contacts", "details", "info",
         "mail", "emails", *KINDS, *DETAILS.values()}


def read_details(text: str) -> dict[str, str]:
    """All that a card tells about someone, for people to read. Pictures and the like are left out."""
    name, parts, found = "", "", {}  # type: str, str, dict[str, list[str]]
    for key, options, raw in properties(text):
        pieces = [re.sub(r"\\(.)", r"\1", re.sub(r"\\[nN]", ", ", p)).strip() for p in re.split(r"(?<!\\);", raw)]
        value = ", ".join(p for p in pieces if p)
        if key == "FN":
            name = name or value
        elif key == "N":
            parts = " ".join(p for p in reversed(pieces[:2]) if p)
        elif key == "BDAY" and (m := re.match(r"(\d{4}|--)-?(\d\d)-?(\d\d)", value)):
            found["birthday"] = [f"{m[1]}-{m[2]}-{m[3]}".removeprefix("---")]  # without a year: month and day
        elif key in DETAILS and value and "base64" not in options:
            found.setdefault(DETAILS[key], []).append(value.removeprefix("mailto:")[:300])
    numbers = [f"{line.kind} {line.number}".strip() for line in read_card(text)]
    return {"name": name or parts, **({"numbers": ", ".join(numbers)} if numbers else {}),
            **{label: ", ".join(found[label]) for label in DETAILS.values() if label in found}}


class Phone:
    def __init__(self, data: Path) -> None:
        self.log, self.book = data / "omatel/calls.db", data / "contacts"

    def lines(self) -> list[Line]:
        return [line for card in self._cards() for line in read_card(card)]

    def _cards(self) -> list[str]:
        return [path.read_text(encoding="utf-8", errors="replace") for path in sorted(self.book.glob("*/*.vcf"))
                if not path.name.startswith(".")]

    def contacts(self, who: str = "") -> list[dict[str, str]] | dict[str, str]:
        """Those with the words in their name, or else anywhere in the card. Many are told by name only, as a small
        model has little room."""
        people = sorted((c for c in map(read_details, self._cards()) if c["name"]), key=lambda c: c["name"].casefold())
        words = telling(who)
        if words and not re.search(r"[^\W\d_]", who):
            found = [c for c in people if any(same(who, n) for n in c.get("numbers", "").split(", "))]
        else:
            found = []
            for wanted in (words, words - ASKED):
                for keys in (("name", "nickname"), tuple(DETAILS.values())):
                    found = found or [c for c in people if wanted and wanted <= telling(
                        " ".join(c.get(k, "") for k in ("name", *keys)))]
            if not words - ASKED:
                found = found or people
        if len(found) <= 3:
            return found
        names = [c["name"] for c in found]
        more = f", and {len(names) - 40} more" if len(names) > 40 else ""
        return {"count": str(len(names)), "names": ", ".join(names[:40]) + more}

    def _rows(self) -> list[tuple[str, str, str, int, int]]:
        """Newest first: number, direction, outcome, start in ms, seconds talked."""
        if not self.log.is_file():
            return []
        with closing(sqlite3.connect(f"{self.log.as_uri()}?mode=ro", uri=True, timeout=5)) as db:
            try:
                return db.execute("SELECT number, direction, outcome, started_at, duration FROM calls "
                                  "ORDER BY started_at DESC LIMIT 500").fetchall()
            except sqlite3.Error as error:
                raise RuntimeError(f"The call history could not be read: {error}") from None

    def history(self, kind: str = "", who: str = "", limit: int = 10) -> list[dict[str, str]]:
        lines, found = self.lines(), []
        for number, direction, outcome, started, seconds in self._rows():
            way = "incoming" if direction == "in" else "outgoing"
            name = next((x.name for x in lines if same(x.number, number)), "")
            if kind and kind not in (way, outcome):
                continue
            if who and not (telling(who) <= telling(name) or (digits(who) and same(who, number))):
                continue
            how = OUTCOMES.get(outcome) or (f"{seconds // 60} min {seconds % 60} s" if seconds else "answered")
            found.append({"who": name or number or "hidden number", **({"number": number} if name else {}),
                          "call": f"{way}, {how}", "when": f"{datetime.fromtimestamp(started / 1000):%a %Y-%m-%d %H:%M}"})
            if len(found) == limit:
                break
        return found

    def find(self, who: str, heard: str) -> Line:
        """The one number that is meant. A small model makes numbers up, so one that it did not get from the user,
        the contacts or the history is refused. The messages do not repeat it, or it would count as heard."""
        if (telling(who) and telling(who) <= HELP) or telling(who) == {"emergency", "number"} or digits(who) in EMERGENCY:
            raise ValueError(NO_EMERGENCY)
        lines = self.lines()
        if not re.search(r"[^\W\d_]", who):
            if re.search(r"[*#,;]", who):
                raise ValueError("Service codes cannot be dialed from here, only in the Phone app")
            number = ("+" if who.strip().startswith("+") else "") + digits(who)
            if not 3 <= len(digits(who)) <= 15:
                raise ValueError("That is not a phone number")
            said = digits(who) in numbers_in(heard)
            for line in lines:
                if same(line.number, number):
                    return Line(line.name, number, line.kind) if said else line
            if not said and not any(same(row[0], number) for row in self._rows()):
                raise ValueError("That number is not from the user, the contacts or the history. Ask for the number")
            return Line("", number, "")
        words = telling(who)
        exact = [x for x in lines if telling(x.name) == words]
        kinds = {KINDS[w] for w in words if w in KINDS}
        if not exact and kinds and words - KINDS.keys():
            words -= KINDS.keys()
            exact = [x for x in lines if telling(x.name) == words]
        else:
            kinds = set()
        close = exact or [x for x in lines if words and words <= telling(x.name)]
        if not close:
            raise ValueError(f'No contact called "{who}" has a number. Ask the user for the number')
        if len(names := sorted({x.name for x in close})) > 1:
            raise ValueError(f"Ask the user which one: {', '.join(names[:8])}")
        close = [x for x in close if x.kind in kinds] or close
        if len({digits(x.number) for x in close}) > 1:
            raise ValueError(f"Ask the user which number of {names[0]}: "
                             + ", ".join(f"{x.kind or 'other'} {x.number}" for x in close[:6]))
        if digits(close[0].number) in EMERGENCY:
            raise ValueError(NO_EMERGENCY)
        if re.search(r"[*#,;]", close[0].number):
            raise ValueError("Service codes cannot be dialed from here, only in the Phone app")
        return close[0]

    def dial(self, number: str) -> None:
        try:
            done = subprocess.run(
                ["busctl", "--user", "--timeout=30", "call", "org.omamobile.Phone1", "/org/omamobile/Phone1",
                 "org.omamobile.Phone1", "Dial", "s", number], capture_output=True, text=True, timeout=40)
        except subprocess.TimeoutExpired:
            done = None
        if done is None or "timed out" in done.stderr.lower():
            raise RuntimeError("It is not known whether the call started. Look at the Phone app before trying again")
        if done.returncode:
            raise RuntimeError("Not called. " + (done.stderr.strip().removeprefix("Call failed: ") or "No reason given"))
        # The Phone app shows the call, and can hang up. The call goes on without it.
        show = ["omaphone", "--in-call"]
        if shutil.which("omamobile-launch"):
            show = ["omamobile-launch", "cmd", "--", *show]
        if shutil.which(show[0]):
            subprocess.Popen(show, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                             start_new_session=True)
