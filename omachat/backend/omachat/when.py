# SPDX-License-Identifier: MIT
"""Days, times, lengths and names as a small model writes them. The arithmetic is done here, not by the model."""

from __future__ import annotations

import re
from datetime import date, datetime, time, timedelta

DAYS = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]
MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]


# Words that people and models add to a name: "my dentist appointment" is "Dentist".
FILLER = {"the", "my", "a", "an", "for", "with", "on", "at", "appointment", "event", "meeting", "alarm", "timer"}


def telling(text: str) -> set[str]:
    return {w for w in re.findall(r"\w+", text.casefold()) if w not in FILLER}


def alike(said: str, name: str) -> bool:
    """Whether one of the two has all the telling words of the other."""
    a, b = telling(said), telling(name)
    return bool(a and b) and (a <= b or b <= a)


def parse_day(text: str, now: datetime) -> date:
    words = text.strip().lower().rstrip(".")
    today = now.date()
    if words in ("", "today", "tonight", "now"):
        return today
    if words == "tomorrow":
        return today + timedelta(days=1)
    if words == "day after tomorrow":
        return today + timedelta(days=2)
    if m := re.fullmatch(r"in (\d+) (day|week)s?", words):
        return today + timedelta(days=int(m[1]) * (7 if m[2] == "week" else 1))
    if m := re.fullmatch(r"(?:(?:on|this|next|coming) )*([a-z]{3,9})", words):
        for i, name in enumerate(DAYS):
            if name.startswith(m[1]):
                return today + timedelta(days=(i - today.weekday() - 1) % 7 + 1)
    if m := re.match(r"(\d{4})-(\d{1,2})-(\d{1,2})(?:$|[t ])", words):
        return date(int(m[1]), int(m[2]), int(m[3]))
    day_month = re.fullmatch(r"(\d{1,2})(?:st|nd|rd|th)?\.? (?:of )?([a-z]{3,9})(?:,? (\d{4}))?", words)
    month_day = re.fullmatch(r"([a-z]{3,9}) (\d{1,2})(?:st|nd|rd|th)?(?:,? (\d{4}))?", words)
    if m := day_month or month_day:
        day, month = (m[1], m[2]) if day_month else (m[2], m[1])
        if month[:3] in MONTHS:
            found = date(int(m[3] or today.year), MONTHS.index(month[:3]) + 1, int(day))
            return found if m[3] or found >= today else found.replace(year=today.year + 1)
    raise ValueError(f'"{text}" is not a day. Use today, tomorrow, a weekday, or YYYY-MM-DD')


def parse_time(text: str) -> time:
    words = text.strip().lower().replace(".", "")
    if words in ("noon", "midday"):
        return time(12)
    if words == "midnight":
        return time(0)
    if "t" in words:  # an ISO moment
        words = words.rsplit("t", 1)[1]
    if m := re.fullmatch(r"(\d{1,2})(?::(\d{2})(?::\d{2})?)? ?(am|pm)?", words):
        hour, minute = int(m[1]), int(m[2] or 0)
        if m[3] and hour <= 12:
            hour = hour % 12 + (12 if m[3] == "pm" else 0)
        if hour < 24 and minute < 60:
            return time(hour, minute)
    raise ValueError(f'"{text}" is not a time. Use HH:MM')


def parse_seconds(text: str | int | float) -> int:
    words = str(text).strip().lower()
    if re.fullmatch(r"\d+(\.\d+)?", words):
        seconds = float(words) * 60
    else:
        parts = re.findall(r"(\d+(?:\.\d+)?)\s*(hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)(?![a-z])", words)
        if not parts or re.sub(r"[\d\s.,]|and|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s", "", words):
            raise ValueError(f'"{text}" is not a length. Use 10m, 1h30m or 90s')
        seconds = sum(float(n) * {"h": 3600, "m": 60, "s": 1}[unit[0]] for n, unit in parts)
    if not 1 <= seconds <= 7 * 86400:
        raise ValueError("The length must be between 1 second and 7 days")
    return round(seconds)
