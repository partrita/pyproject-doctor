"""Load a target project directory: pyproject.toml, its tool config and small file helpers."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path

from . import tomlio
from .tomlio import TomlParseError


class ProjectError(ValueError):
    """Raised when the target path itself cannot be inspected (CLI exit code 2)."""


@dataclass
class DoctorConfig:
    disable: tuple[str, ...] = ()
    unused_ignore: tuple[str, ...] = ()
    undeclared_ignore: tuple[str, ...] = ()
    warnings: list[str] = field(default_factory=list)


@dataclass
class Project:
    target: Path
    display: str
    pyproject_path: Path | None
    pyproject_text: str
    pyproject: dict | None
    parse_error: TomlParseError | None
    config: DoctorConfig
    toml_parser: str

    @property
    def has_pyproject(self) -> bool:
        return self.pyproject_path is not None

    def read_text(self, relative: str) -> str | None:
        path = self.target / relative
        try:
            return path.read_text(encoding="utf-8-sig")
        except (OSError, UnicodeDecodeError):
            return None


def find_line(text: str, pattern: str, *, start: int = 1) -> int | None:
    """Return the 1-based line number of the first line (at/after ``start``) matching ``pattern``."""
    if not text or not pattern:
        return None
    try:
        regex = re.compile(pattern, re.MULTILINE)
    except re.error:
        return None
    for number, line in enumerate(text.splitlines(), start=1):
        if number < start:
            continue
        if regex.search(line):
            return number
    return None


def _load_config(pyproject: dict | None) -> DoctorConfig:
    if not isinstance(pyproject, dict):
        return DoctorConfig()
    tool = pyproject.get("tool")
    if not isinstance(tool, dict):
        return DoctorConfig()
    raw = tool.get("pyproject-doctor")
    if raw is None:
        return DoctorConfig()
    if not isinstance(raw, dict):
        return DoctorConfig(warnings=["[tool.pyproject-doctor] is not a table - config ignored"])
    config = DoctorConfig()
    warnings: list[str] = []
    known = {"disable", "unused-ignore", "undeclared-ignore"}
    for key in raw:
        if key not in known:
            warnings.append(f"[tool.pyproject-doctor] ignores unknown key '{key}'")
    for key, attr in (("disable", "disable"), ("unused-ignore", "unused_ignore"), ("undeclared-ignore", "undeclared_ignore")):
        value = raw.get(key)
        if value is None:
            continue
        if not isinstance(value, list) or any(not isinstance(item, str) for item in value):
            warnings.append(f"[tool.pyproject-doctor].{key} must be a list of strings - ignored")
            continue
        setattr(config, attr, tuple(value))
    config.warnings = warnings
    return config


def load_project(path_arg: str) -> Project:
    """Inspect ``path_arg`` (a directory) and read its pyproject.toml if present."""
    target = Path(path_arg)
    if not target.exists():
        raise ProjectError(f"target path does not exist: {path_arg}")
    if not target.is_dir():
        raise ProjectError(f"target must be a directory, not a file: {path_arg}")
    display = target.as_posix() if str(target) != "." else "."
    pyproject_path = target / "pyproject.toml"
    text = ""
    data: dict | None = None
    parse_error: TomlParseError | None = None
    has_file = pyproject_path.is_file()
    if has_file:
        try:
            text = pyproject_path.read_text(encoding="utf-8-sig")
        except (OSError, UnicodeDecodeError) as exc:
            parse_error = TomlParseError(f"cannot read pyproject.toml: {exc.__class__.__name__}")
            text = ""
        else:
            try:
                parsed = tomlio.loads(text)
            except TomlParseError as exc:
                parse_error = exc
            else:
                data = parsed if isinstance(parsed, dict) else None
    config = _load_config(data)
    return Project(
        target=target,
        display=display,
        pyproject_path=pyproject_path if has_file else None,
        pyproject_text=text,
        pyproject=data,
        parse_error=parse_error,
        config=config,
        toml_parser=tomlio.active_parser(),
    )
