# SPDX-License-Identifier: MIT
"""Notes: plain Markdown files in ~/Notes, one per note, the title as the file name."""

from __future__ import annotations

import os
import re
import shutil
from datetime import datetime
from pathlib import Path


class Notes:
    def __init__(self, folder: Path, old: Path) -> None:
        self.folder, self.old = folder, old

    def _all(self) -> list[Path]:
        if not self.folder.is_dir():
            return []
        found = [p for p in self.folder.glob("*.md") if p.is_file() and not p.name.startswith(".")]
        return sorted(found, key=lambda p: p.stat().st_mtime, reverse=True)

    @staticmethod
    def _clean(title: str) -> str:
        name = re.sub(r"[/\\\x00-\x1f]", " ", title)
        name = " ".join(name.split()).removesuffix(".md").strip(". ")
        while len(name.encode()) > 120:
            name = name[:-1]
        if not name:
            raise ValueError("The note needs a title")
        return name

    def matches(self, title: str) -> list[Path]:
        """The note with this title, or else all whose titles have all its words."""
        name = self._clean(title).casefold()
        notes = self._all()
        same = [p for p in notes if p.stem.casefold() == name]
        return same[:1] or [p for p in notes if all(w in p.stem.casefold() for w in name.split())]

    def find(self, title: str) -> Path | None:
        close = self.matches(title)
        return close[0] if len(close) == 1 else None

    def get(self, title: str) -> Path:
        path = self.find(title)
        if path is None:
            names = ", ".join(p.stem for p in self._all()[:10]) or "none"
            raise ValueError(f'No note called "{title}". Notes: {names}')
        return path

    def _keep(self, path: Path) -> None:
        """What a change or a deletion replaces stays in the state folder."""
        self.old.mkdir(parents=True, exist_ok=True)
        shutil.copy2(path, self.old / f"{path.stem} {datetime.now():%Y%m%d-%H%M%S-%f}.md")

    def _write(self, path: Path, text: str) -> None:
        self.folder.mkdir(parents=True, exist_ok=True)
        new = path.with_name(f".{path.name}.new")
        with open(new, "w", encoding="utf-8") as f:
            f.write(text.rstrip() + "\n")
            f.flush()
            os.fsync(f.fileno())
        new.replace(path)

    def create(self, title: str, text: str) -> str:
        name = self._clean(title)
        if any(p.stem.casefold() == name.casefold() for p in self._all()):
            raise ValueError(f'There is already a note "{name}". Use note_edit to change it')
        self._write(self.folder / f"{name}.md", text)
        return name

    def append(self, title: str, text: str) -> str:
        path = self.get(title)
        self._keep(path)
        self._write(path, path.read_text(encoding="utf-8").rstrip() + "\n" + text)
        return path.stem

    def replace(self, title: str, text: str) -> str:
        path = self.get(title)
        self._keep(path)
        self._write(path, text)
        return path.stem

    def read(self, title: str) -> dict[str, str]:
        path = self.get(title)
        return {"title": path.stem, "text": path.read_text(encoding="utf-8")[:4000]}

    def search(self, query: str) -> list[dict[str, str]]:
        words = [w for w in re.findall(r"\w+", query.casefold())]
        found = []
        for path in self._all():
            text = path.read_text(encoding="utf-8", errors="replace")
            if all(w in f"{path.stem}\n{text}".casefold() for w in words):
                found.append({"title": path.stem, "text": " ".join(text.split())[:160]})
        return found[:8]

    def delete(self, title: str) -> str:
        path = self.get(title)
        self._keep(path)
        path.unlink()
        return path.stem
