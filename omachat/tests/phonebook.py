# SPDX-License-Identifier: MIT
"""Made-up contacts and calls, in the files that omatel's agent keeps."""
import sqlite3
from datetime import datetime, timedelta
from pathlib import Path

CARDS = {
    "anna": "FN:Anna Berg\nTEL;TYPE=CELL:+49 171 3920020\nEMAIL;TYPE=HOME:anna@example.com\n"
            "ADR;TYPE=HOME:;;Lindenweg 4;Potsdam;;14467;Germany\nBDAY:19900314\nNOTE:Allergic to nuts\\, and cats",
    "tom": "FN:Tom Huber\nitem1.TEL;type=HOME;type=VOICE:030 23125101\nTEL;VALUE=uri;TYPE=\"work,voice\":tel:+49-30-23125102",
    "ben": "N:Adler;Ben;;;\nTEL;TYPE=FAX:030 1\nTEL:+49 171 39\n 20030", "ben2": "FN:Ben Stein\nTEL:+49 171 3920040",
}


def fill(data: Path, now: datetime) -> None:
    book = data / "contacts/default"
    book.mkdir(parents=True)
    for name, body in CARDS.items():
        text = f"BEGIN:VCARD\nVERSION:3.0\n{body}\nEND:VCARD\n"
        (book / f"{name}.vcf").write_text(text.replace("\n", "\r\n"), newline="")
    (data / "omatel").mkdir()
    with sqlite3.connect(data / "omatel/calls.db") as db:
        db.execute("CREATE TABLE calls (id INTEGER PRIMARY KEY, number TEXT NOT NULL, raw_number TEXT NOT NULL, "
                   "direction TEXT NOT NULL, outcome TEXT NOT NULL, started_at INTEGER NOT NULL, answered_at INTEGER, "
                   "ended_at INTEGER, duration INTEGER NOT NULL DEFAULT 0, seen INTEGER NOT NULL DEFAULT 1)")
        for number, way, outcome, hours, seconds in (
                ("+491713920020", "in", "missed", 2, 0), ("+493023125101", "out", "answered", 5, 185),
                ("+493023125999", "in", "missed", 26, 0), ("+491713920020", "out", "unanswered", 30, 0)):
            at = int((now - timedelta(hours=hours)).timestamp() * 1000)
            db.execute("INSERT INTO calls (number, raw_number, direction, outcome, started_at, duration) "
                       "VALUES (?, ?, ?, ?, ?, ?)", (number, number, way, outcome, at, seconds))
    db.close()
