# SPDX-License-Identifier: MIT
"""The models to choose from, and where their files are."""

from __future__ import annotations

import os
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

DEFAULT_DIR = "/usr/local/share/omachat/models"


@dataclass(frozen=True)
class Model:
    id: str
    name: str
    file: str
    note: str
    sampling: dict[str, Any] = field(default_factory=dict)
    template: dict[str, Any] = field(default_factory=dict)  # chat_template_kwargs
    resident: int = 0  # bytes it keeps in memory, if that is less than the file

    @property
    def path(self) -> Path:
        return Path(os.environ.get("OMACHAT_MODELS", DEFAULT_DIR)) / self.file

    @property
    def needs(self) -> int:
        """Bytes of memory that must be available to load it."""
        return (self.resident or self.path.stat().st_size) + 300_000_000

    def describe(self) -> dict[str, Any]:
        there = self.path.is_file()
        size = self.path.stat().st_size if there else 0
        return {"id": self.id, "name": self.name, "note": self.note, "installed": there, "bytes": size}


_LIQUID = {"temperature": 0.1, "top_k": 50, "repeat_penalty": 1.05}

MODELS = [
    Model("lfm3-1.7b", "LFM3 1.7B", "LFM3-1.7B-Q4_K_M.gguf", "Liquid AI", _LIQUID, {"enable_thinking": False}),
    Model("lfm2.5-2.6b", "LFM2.5 2.6B", "LFM2.5-2.6B-Q4_K_M.gguf", "Liquid AI, thinks first", _LIQUID),
    Model("qwen3.5-2b", "Qwen3.5 2B", "Qwen3.5-2B-Q4_K_M.gguf", "Alibaba",
          {"temperature": 0.2, "top_p": 0.8, "top_k": 20}, {"enable_thinking": False}),
    Model("gemma4-e2b", "Gemma 4 E2B", "gemma-4-E2B-it-qat-UD-Q4_K_XL.gguf", "Google",
          {"temperature": 0.2, "top_p": 0.95, "top_k": 64}, {"enable_thinking": False},
          resident=1_900_000_000),  # measured on a Pixel 6a: a part of the file is seldom read, and can stay on flash
]


def by_id(model_id: str) -> Model:
    for model in MODELS:
        if model.id == model_id:
            return model
    raise KeyError(model_id)
