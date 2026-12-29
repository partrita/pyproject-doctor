"""Minimal PEP 440 version and version-specifier handling without ``packaging``.

Covers what pyproject-doctor needs: validating ``requires-python`` and other
dependency specifiers, checking whether a Python version (from
``.python-version``) satisfies a specifier, and checking whether a specifier
has a lower bound at all.
"""

from __future__ import annotations

import re
from dataclasses import dataclass


class SpecifierError(ValueError):
    """Raised for malformed versions or version specifiers."""


_SUFFIX_RE = re.compile(
    r"^(?:[-_.]?(?:a|b|c|rc|alpha|beta|pre|preview|post|rev|r)[-_.]?\d*)*"
    r"(?:[-_.]?dev[-_.]?\d*)?$",
    re.IGNORECASE,
)
_PRE_RE = re.compile(r"(?:a|b|c|rc|alpha|beta|pre|preview|dev)\d*$", re.IGNORECASE)
_CLAUSE_RE = re.compile(r"^(===|~=|==|!=|<=|>=|<|>)\s*(\S+)$")
_OPERATORS = ("===", "~=", "==", "!=", "<=", ">=", "<", ">")


@dataclass(frozen=True)
class Version:
    release: tuple[int, ...]
    is_prerelease: bool = False
    raw: str = ""


def parse_version(text: str) -> Version:
    """Parse a version like ``3.10``, ``3.12.1``, ``3.13.0rc1``."""
    t = text.strip()
    if not t:
        raise SpecifierError("empty version")
    match = re.match(r"^v?(\d+(?:\.\d+)*)(.*)$", t)
    if not match:
        raise SpecifierError(f"invalid version {text!r}")
    release = tuple(int(part) for part in match.group(1).split("."))
    suffix = match.group(2)
    if suffix:
        if not _SUFFIX_RE.match(suffix):
            raise SpecifierError(f"invalid version {text!r}")
    is_pre = bool(_PRE_RE.search(suffix)) and "post" not in suffix.lower()
    return Version(release=release, is_prerelease=is_pre, raw=t)


def _pad(a: tuple[int, ...], b: tuple[int, ...]) -> tuple[tuple[int, ...], tuple[int, ...]]:
    width = max(len(a), len(b))
    return a + (0,) * (width - len(a)), b + (0,) * (width - len(b))


def compare_versions(left: Version, right: Version) -> int:
    """Return -1, 0 or 1 comparing release segments (pre-releases sort before releases)."""
    la, lb = _pad(left.release, right.release)
    if la != lb:
        return -1 if la < lb else 1
    if left.is_prerelease != right.is_prerelease:
        return -1 if left.is_prerelease else 1
    return 0


@dataclass(frozen=True)
class Clause:
    op: str
    version: str
    wildcard: bool = False


@dataclass(frozen=True)
class SpecifierSet:
    text: str
    clauses: tuple[Clause, ...]

    def contains(self, version: str | Version) -> bool:
        parsed = parse_version(version) if isinstance(version, str) else version
        raw = version if isinstance(version, str) else parsed.raw
        return all(_clause_matches(clause, parsed, raw) for clause in self.clauses)

    @property
    def has_lower_bound(self) -> bool:
        """True when at least one clause pins a minimum (``>=``, ``>``, ``~=``, ``==``, ``===``)."""
        for clause in self.clauses:
            if clause.op in (">=", ">", "~=", "==", "==="):
                return True
        return False


def _clause_matches(clause: Clause, version: Version, raw: str) -> bool:
    op = clause.op
    if op == "===":
        return raw.strip() == clause.version
    if clause.wildcard:
        prefix = tuple(int(part) for part in clause.version[:-2].split("."))
        matched = version.release[: len(prefix)] == prefix and len(version.release) >= len(prefix)
        return matched if op == "==" else not matched
    target = parse_version(clause.version)
    cmp = compare_versions(version, target)
    if op == "==":
        return cmp == 0
    if op == "!=":
        return cmp != 0
    if op == ">=":
        return cmp >= 0
    if op == "<=":
        return cmp <= 0
    if op == ">":
        return cmp > 0
    if op == "<":
        return cmp < 0
    if op == "~=":
        if cmp < 0:
            return False
        prefix = target.release[:-1]
        upper_release = prefix[:-1] + (prefix[-1] + 1,)
        upper = Version(release=upper_release)
        return compare_versions(version, upper) < 0
    raise SpecifierError(f"unsupported operator {op!r}")


def parse_clause(text: str) -> Clause:
    clause_text = text.strip()
    match = _CLAUSE_RE.match(clause_text)
    if not match:
        raise SpecifierError(f"invalid specifier clause {text!r}")
    op, version_text = match.group(1), match.group(2)
    if version_text.endswith(".*"):
        if op not in ("==", "!="):
            raise SpecifierError(f"wildcard is only allowed with '==' or '!=' ({text!r})")
        prefix_text = version_text[:-2]
        if not re.match(r"^\d+(?:\.\d+)*$", prefix_text):
            raise SpecifierError(f"invalid wildcard version {version_text!r}")
        return Clause(op=op, version=version_text, wildcard=True)
    if not version_text[:1].isdigit():
        raise SpecifierError(f"invalid specifier clause {text!r}")
    parse_version(version_text)
    if op == "~=":
        if len(version_text.split(".")) < 2:
            raise SpecifierError(f"'~=' needs at least two release segments ({text!r})")
    return Clause(op=op, version=version_text)


def parse_specifier(text: str) -> SpecifierSet:
    """Parse a comma-separated PEP 440 specifier set such as ``>=3.10,<3.13``."""
    if not isinstance(text, str):
        raise SpecifierError("specifier must be a string")
    stripped = text.strip()
    if not stripped:
        return SpecifierSet(text=text, clauses=())
    clauses: list[Clause] = []
    for part in stripped.split(","):
        if not part.strip():
            raise SpecifierError(f"empty clause in specifier {text!r}")
        clauses.append(parse_clause(part))
    return SpecifierSet(text=text, clauses=tuple(clauses))


def normalize_specifier_text(text: str) -> str:
    """Canonical form for comparisons: clauses stripped of spaces and sorted."""
    parts = [re.sub(r"\s+", "", part) for part in text.split(",") if part.strip()]
    return ",".join(sorted(parts))


def is_valid_specifier(text: str) -> bool:
    try:
        parse_specifier(text)
    except SpecifierError:
        return False
    return True
