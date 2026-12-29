from __future__ import annotations

from pathlib import Path

from pyproject_doctor.checks import CheckResult, run_checks
from pyproject_doctor.project import load_project

ROOT = Path(__file__).resolve().parents[1]


def check(path: Path | str, **kwargs) -> CheckResult:
    project = load_project(str(path))
    return run_checks(project, **kwargs)

def rule_ids(result: CheckResult) -> list[str]:
    return [finding.rule for finding in result.findings]


def by_rule(result: CheckResult, rule_id: str):
    return [finding for finding in result.findings if finding.rule == rule_id]


def replace_in(path: Path, old: str, new: str) -> None:
    text = path.read_text(encoding="utf-8")
    assert old in text, f"{old!r} not found in {path}"
    path.write_text(text.replace(old, new), encoding="utf-8")


def append_to(path: Path, extra: str) -> None:
    text = path.read_text(encoding="utf-8")
    path.write_text(text + extra, encoding="utf-8")
