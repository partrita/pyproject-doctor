"""Render check results and the rule catalog as text, Markdown or JSON."""

from __future__ import annotations

import json

from . import __version__
from .checks import CheckResult, Finding
from .rules import RULES, RULES_BY_ID, SEVERITIES, Rule


def _count_rules(findings: list[Finding]) -> list[tuple[Rule, int]]:
    counts: dict[str, int] = {}
    for finding in findings:
        counts[finding.rule] = counts.get(finding.rule, 0) + 1
    ordered: list[tuple[Rule, int]] = []
    seen: set[str] = set()
    for finding in findings:
        if finding.rule in seen:
            continue
        seen.add(finding.rule)
        ordered.append((RULES_BY_ID[finding.rule], counts[finding.rule]))
    return ordered


def _location(finding: Finding) -> str:
    if finding.line:
        return f"{finding.path}:{finding.line}"
    return finding.path


def result_to_dict(result: CheckResult, target: str) -> dict:
    counts = result.count_by_severity()
    return {
        "tool": "pyproject-doctor",
        "version": __version__,
        "target": target,
        "summary": {
            "total": len(result.findings),
            "high": counts["high"],
            "medium": counts["medium"],
            "low": counts["low"],
            "fail_on": result.fail_on,
            "status": result.status,
        },
        "rules": {
            "total": len(RULES),
            "disabled": list(result.disabled),
        },
        "stats": dict(result.stats),
        "findings": [
            {
                "rule": finding.rule,
                "name": finding.name,
                "severity": finding.severity,
                "title": finding.title,
                "message": finding.message,
                "path": finding.path,
                "line": finding.line,
                "hint": finding.hint,
            }
            for finding in result.findings
        ],
        "warnings": list(result.warnings),
    }


def render_json(result: CheckResult, target: str) -> str:
    return json.dumps(result_to_dict(result, target), indent=2, ensure_ascii=False) + "\n"


def render_text(result: CheckResult, target: str) -> str:
    counts = result.count_by_severity()
    stats = result.stats
    lines: list[str] = []
    lines.append(f"pyproject-doctor {__version__} · target: {target}")
    lines.append(
        f"TOML parser: {stats.get('toml_parser', '?')} · {len(RULES)} rules "
        f"({len(result.disabled)} disabled) · {stats.get('python_files', 0)} Python file(s) scanned · "
        f"{stats.get('dependencies', 0)} core dependency(ies) · {stats.get('uv_lock_packages', 0)} uv.lock package(s)"
    )
    lines.append("")
    summary_line = (
        f"Summary: {len(result.findings)} finding(s) — {counts['high']} high, {counts['medium']} medium, "
        f"{counts['low']} low · fail-on: {result.fail_on} → {result.status}"
    )
    lines.append(summary_line)
    lines.append("")

    rule_rows = _count_rules(result.findings)
    if rule_rows:
        width_id = max(len(rule.id) for rule, _ in rule_rows)
        width_name = max(len(rule.name) for rule, _ in rule_rows)
        for rule, count in rule_rows:
            lines.append(
                f"  {rule.id:<{width_id}}  {rule.name:<{width_name}}  {rule.severity:<6}  x{count:<3} {rule.title}"
            )
        lines.append("")
        lines.append("Findings")
        lines.append("")
        for finding in result.findings:
            lines.append(f"[{finding.severity}] {finding.rule} {finding.name} — {_location(finding)}")
            lines.append(f"  {finding.message}")
            if finding.hint:
                for index, hint_line in enumerate(finding.hint.splitlines()):
                    lines.append(f"  fix: {hint_line}" if index == 0 else f"       {hint_line}")
            lines.append("")
    else:
        lines.append("No findings. This project looks healthy.")
        lines.append("")

    if result.warnings:
        lines.append(f"Warnings ({len(result.warnings)})")
        for warning in result.warnings:
            lines.append(f"  - {warning}")
        lines.append("")
    return "\n".join(lines).rstrip("\n") + "\n"


def render_markdown(result: CheckResult, target: str) -> str:
    counts = result.count_by_severity()
    stats = result.stats
    lines: list[str] = []
    lines.append("# pyproject-doctor report")
    lines.append("")
    lines.append(f"- **Tool**: pyproject-doctor {__version__}")
    lines.append(f"- **Target**: `{target}`")
    lines.append(
        f"- **Result**: **{result.status}** (fail-on `{result.fail_on}`) · {stats.get('python_files', 0)} Python file(s) scanned · "
        f"TOML parser `{stats.get('toml_parser', '?')}`"
    )
    lines.append("")
    lines.append("## Summary")
    lines.append("")
    lines.append("| Severity | Count |")
    lines.append("|---|---:|")
    lines.append(f"| high | {counts['high']} |")
    lines.append(f"| medium | {counts['medium']} |")
    lines.append(f"| low | {counts['low']} |")
    lines.append(f"| **total** | **{len(result.findings)}** |")
    lines.append("")

    rule_rows = _count_rules(result.findings)
    if rule_rows:
        lines.append("## Rules triggered")
        lines.append("")
        lines.append("| Rule | Name | Severity | Count | Title |")
        lines.append("|---|---|---|---:|---|")
        for rule, count in rule_rows:
            lines.append(f"| `{rule.id}` | `{rule.name}` | {rule.severity} | {count} | {rule.title} |")
        lines.append("")
        lines.append("## Findings")
        lines.append("")
        for finding in result.findings:
            lines.append(f"### {finding.severity} · `{finding.rule}` {finding.name} — `{_location(finding)}`")
            lines.append("")
            lines.append(finding.message)
            lines.append("")
            if finding.hint:
                hint = finding.hint.replace("\n", " ")
                lines.append(f"**Fix**: {hint}")
                lines.append("")
    else:
        lines.append("## Findings")
        lines.append("")
        lines.append("No findings. This project looks healthy.")
        lines.append("")

    if result.warnings:
        lines.append(f"## Warnings ({len(result.warnings)})")
        lines.append("")
        for warning in result.warnings:
            lines.append(f"- {warning}")
        lines.append("")
    return "\n".join(lines).rstrip("\n") + "\n"


def rules_to_dict(rules: list[Rule]) -> dict:
    return {
        "tool": "pyproject-doctor",
        "version": __version__,
        "rules": [
            {
                "id": rule.id,
                "name": rule.name,
                "severity": rule.severity,
                "title": rule.title,
                "description": rule.description,
            }
            for rule in rules
        ],
    }


def render_rules_text(rules: list[Rule]) -> str:
    lines = [f"pyproject-doctor {__version__} · {len(rules)} rules", ""]
    width_id = max((len(r.id) for r in rules), default=6)
    width_name = max((len(r.name) for r in rules), default=10)
    for rule in rules:
        lines.append(f"{rule.id:<{width_id}}  {rule.severity:<6}  {rule.name:<{width_name}}  {rule.description}")
    return "\n".join(lines).rstrip("\n") + "\n"


def render_rules_markdown(rules: list[Rule]) -> str:
    lines = [
        "# pyproject-doctor rules",
        "",
        f"- **Rules**: {len(rules)}",
        "",
        "| Rule | Name | Severity | Description |",
        "|---|---|---|---|",
    ]
    for rule in rules:
        lines.append(f"| `{rule.id}` | `{rule.name}` | {rule.severity} | {rule.description} |")
    return "\n".join(lines).rstrip("\n") + "\n"


def render_rules_json(rules: list[Rule]) -> str:
    return json.dumps(rules_to_dict(rules), indent=2, ensure_ascii=False) + "\n"


def filter_rules(severity: str | None) -> list[Rule]:
    if severity is None:
        return list(RULES)
    return [rule for rule in RULES if rule.severity == severity]


__all__ = [
    "SEVERITIES",
    "filter_rules",
    "render_json",
    "render_markdown",
    "render_rules_json",
    "render_rules_markdown",
    "render_rules_text",
    "render_text",
    "result_to_dict",
]
