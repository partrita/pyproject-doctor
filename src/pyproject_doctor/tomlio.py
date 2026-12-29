"""TOML loading with ``tomllib`` (Python 3.11+) and a bundled fallback parser for 3.10."""

from __future__ import annotations

import re

from . import toml_lite

try:  # Python 3.11+
    import tomllib as _tomllib
except ModuleNotFoundError:  # pragma: no cover - exercised on Python 3.10
    _tomllib = None


class TomlParseError(ValueError):
    """Unified TOML parse error carrying a line and column when available."""

    def __init__(self, message: str, line: int | None = None, col: int | None = None):
        self.message = message
        self.line = line
        self.col = col
        if line is not None and col is not None:
            where = f" (at line {line}, column {col})"
        elif line is not None:
            where = f" (at line {line})"
        else:
            where = ""
        super().__init__(f"{message}{where}")


_LOCATION_RE = re.compile(r"at line (\d+), column (\d+)")


def active_parser() -> str:
    """Return the parser in use: ``"tomllib"`` or ``"toml-lite"``."""
    return "tomllib" if _tomllib is not None else "toml-lite"


def loads(text: str) -> dict:
    """Parse TOML text with the best available parser."""
    if text.startswith("\ufeff"):
        text = text[1:]
    if _tomllib is not None:
        try:
            return _tomllib.loads(text)
        except _tomllib.TOMLDecodeError as exc:
            message = str(exc)
            match = _LOCATION_RE.search(message)
            base = message.split(" (at line")[0]
            if match:
                raise TomlParseError(base, int(match.group(1)), int(match.group(2))) from exc
            raise TomlParseError(base) from exc
    try:
        return toml_lite.loads(text)
    except toml_lite.TomlError as exc:
        raise TomlParseError(exc.message, exc.line, exc.col) from exc
