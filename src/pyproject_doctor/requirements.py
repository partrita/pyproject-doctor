"""Tolerant PEP 508 requirement string parsing (names, extras, specifiers, markers, URLs)."""

from __future__ import annotations

import re
from dataclasses import dataclass

from .specifiers import SpecifierError, parse_specifier


class RequirementError(ValueError):
    """Raised when a dependency string cannot be parsed as a PEP 508 requirement."""


@dataclass(frozen=True)
class Requirement:
    raw: str
    name: str
    key: str
    extras: tuple[str, ...] = ()
    specifier: str = ""
    marker: str | None = None
    url: str | None = None

    @property
    def has_constraint(self) -> bool:
        return bool(self.specifier.strip() or self.url)


def normalize_name(name: str) -> str:
    """PEP 503 normalization: lowercase, runs of ``-_.`` collapsed to ``-``."""
    return re.sub(r"[-_.]+", "-", name.strip()).lower()


_NAME_RE = re.compile(r"^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?")
_EXTRA_RE = re.compile(r"^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?$")


def parse_requirement(raw: object) -> Requirement:
    """Parse ``"requests[security]>=2.31,<3; python_version >= '3.10'"``.

    Direct references (``name @ https://...``) are accepted as well.
    """
    if not isinstance(raw, str):
        raise RequirementError(f"requirement must be a string, got {type(raw).__name__}")
    text = raw.strip()
    if not text:
        raise RequirementError("empty requirement string")

    marker: str | None = None
    if ";" in text:
        head, marker_text = text.split(";", 1)
        text = head.strip()
        marker = marker_text.strip()
        if not marker:
            raise RequirementError(f"invalid requirement {raw!r}: empty environment marker")
        if not text:
            raise RequirementError(f"invalid requirement {raw!r}: missing package name")

    match = _NAME_RE.match(text)
    if not match:
        raise RequirementError(f"invalid requirement {raw!r}: expected a package name")
    name = match.group(0)
    rest = text[match.end() :].lstrip()

    extras: tuple[str, ...] = ()
    if rest.startswith("["):
        close = rest.find("]")
        if close == -1:
            raise RequirementError(f"invalid requirement {raw!r}: unclosed '[' in extras")
        extras_text = rest[1:close].strip()
        rest = rest[close + 1 :].strip()
        if extras_text:
            items = [item.strip() for item in extras_text.split(",")]
            if any(not item or not _EXTRA_RE.match(item) for item in items):
                raise RequirementError(f"invalid requirement {raw!r}: malformed extras")
            extras = tuple(items)

    url: str | None = None
    specifier = ""
    if rest.startswith("@"):
        url = rest[1:].strip()
        if not url or any(ch.isspace() for ch in url):
            raise RequirementError(f"invalid requirement {raw!r}: malformed URL")
    elif rest.startswith("(") and rest.endswith(")"):
        specifier = rest[1:-1].strip()
        try:
            parse_specifier(specifier)
        except SpecifierError as exc:
            raise RequirementError(f"invalid requirement {raw!r}: {exc}") from exc
    elif rest:
        if rest[0] not in "=<>!~":
            raise RequirementError(
                f"invalid requirement {raw!r}: expected a version operator after the name "
                "(for example 'requests>=2.31')"
            )
        specifier = rest
        try:
            parse_specifier(specifier)
        except SpecifierError as exc:
            raise RequirementError(f"invalid requirement {raw!r}: {exc}") from exc

    return Requirement(
        raw=raw.strip(),
        name=name,
        key=normalize_name(name),
        extras=extras,
        specifier=specifier,
        marker=marker,
        url=url,
    )
