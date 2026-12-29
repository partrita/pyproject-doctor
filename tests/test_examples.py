import json
from pathlib import Path

from pyproject_doctor.cli import main

ROOT = Path(__file__).resolve().parents[1]


def run(argv, monkeypatch, capsys):
    monkeypatch.chdir(ROOT)
    code = main(argv)
    captured = capsys.readouterr()
    return code, captured.out


def test_committed_reports_match_fresh_runs(monkeypatch, capsys):
    examples = ROOT / "examples"
    cases = [
        (["check", "examples/broken_project", "--format", "text"], "report.txt", 1),
        (["check", "examples/broken_project", "--format", "markdown"], "report.md", 1),
        (["check", "examples/broken_project", "--format", "json"], "report.json", 1),
        (["check", "examples/clean_project", "--fail-on", "low", "--format", "text"], "clean_report.txt", 0),
    ]
    for argv, filename, expected_code in cases:
        code, out = run(argv, monkeypatch, capsys)
        assert code == expected_code, filename
        committed = (examples / filename).read_text(encoding="utf-8")
        assert out == committed, f"examples/{filename} is stale - run examples/run_demo.sh"


def test_broken_example_report_numbers(monkeypatch, capsys):
    code, out = run(["check", "examples/broken_project", "--format", "json"], monkeypatch, capsys)
    assert code == 1
    data = json.loads(out)
    summary = data["summary"]
    assert summary["total"] == 28
    assert summary["high"] == 2
    assert summary["medium"] == 12
    assert summary["low"] == 14
    assert summary["status"] == "FAIL"
    assert data["stats"]["python_files"] == 3
    assert data["stats"]["dependencies"] == 5
    assert data["stats"]["uv_lock_packages"] == 3
    rules = [finding["rule"] for finding in data["findings"]]
    for rule in ("PDC203", "PDC303", "PDC108", "PDC301", "PDC302", "PDC305", "PDC306", "PDC308", "PDC403", "PDC404", "PDC405", "PDC307"):
        assert rule in rules, rule
    assert rules.count("PDC308") == 2
    assert rules.count("PDC307") == 3
    assert rules.count("PDC304") == 2
    severities = [finding["severity"] for finding in data["findings"]]
    # findings are sorted by severity (high -> medium -> low)
    order = {"high": 0, "medium": 1, "low": 2}
    assert severities == sorted(severities, key=lambda s: order[s])
    assert all(finding["hint"] for finding in data["findings"])


def test_clean_example_report_numbers(monkeypatch, capsys):
    code, out = run(["check", "examples/clean_project", "--fail-on", "low", "--format", "json"], monkeypatch, capsys)
    assert code == 0
    data = json.loads(out)
    assert data["summary"]["total"] == 0
    assert data["summary"]["status"] == "PASS"
    assert data["findings"] == []
    assert data["warnings"] == []
    assert data["stats"]["python_files"] == 3
    assert data["stats"]["dependencies"] == 1
    assert data["stats"]["uv_lock_packages"] == 6
