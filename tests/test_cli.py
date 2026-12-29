import json
import subprocess
import sys

from helpers import append_to, replace_in

from pyproject_doctor import __version__
from pyproject_doctor.cli import main

ROOT_EXAMPLES = "examples"


def test_version_command(capsys):
    assert main(["version"]) == 0
    assert capsys.readouterr().out == f"pyproject-doctor {__version__}\n"


def test_version_flag(capsys):
    assert main(["--version"]) == 0
    assert __version__ in capsys.readouterr().out


def test_help(capsys):
    assert main(["--help"]) == 0
    out = capsys.readouterr().out
    assert "check" in out
    assert "rules" in out


def test_no_arguments_is_usage_error(capsys):
    assert main([]) == 2
    assert "error" in capsys.readouterr().err


def test_unknown_command_is_usage_error(capsys):
    assert main(["nope"]) == 2
    assert capsys.readouterr().err


def test_rules_text(capsys):
    assert main(["rules"]) == 0
    out = capsys.readouterr().out
    assert "48 rules" in out
    assert "PDC101" in out
    assert "missing-pyproject" in out


def test_rules_json(capsys):
    assert main(["rules", "--format", "json"]) == 0
    data = json.loads(capsys.readouterr().out)
    assert data["tool"] == "pyproject-doctor"
    assert len(data["rules"]) == 48
    ids = [rule["id"] for rule in data["rules"]]
    assert len(ids) == len(set(ids))
    assert all(set(rule) == {"id", "name", "severity", "title", "description"} for rule in data["rules"])


def test_rules_markdown_and_severity_filter(capsys):
    assert main(["rules", "--format", "markdown", "--severity", "high"]) == 0
    out = capsys.readouterr().out
    assert out.startswith("# pyproject-doctor rules")
    assert "| high |" in out
    assert "| medium |" not in out


def test_rules_invalid_severity(capsys):
    assert main(["rules", "--severity", "critical"]) == 2
    assert capsys.readouterr().err


def test_check_clean_exit_0(capsys):
    assert main(["check", f"{ROOT_EXAMPLES}/clean_project", "--fail-on", "low"]) == 0
    out = capsys.readouterr().out
    assert "0 finding(s)" in out
    assert "PASS" in out
    assert "No findings" in out


def test_check_broken_exit_1(capsys):
    assert main(["check", f"{ROOT_EXAMPLES}/broken_project"]) == 1
    out = capsys.readouterr().out
    assert "finding(s)" in out
    assert "FAIL" in out
    assert "PDC203" in out


def test_check_json_format(capsys):
    assert main(["check", f"{ROOT_EXAMPLES}/broken_project", "--format", "json"]) == 1
    data = json.loads(capsys.readouterr().out)
    assert data["tool"] == "pyproject-doctor"
    assert data["target"] == "examples/broken_project"
    assert data["summary"]["status"] == "FAIL"
    assert data["summary"]["fail_on"] == "medium"
    assert data["rules"]["total"] == 48
    finding = data["findings"][0]
    assert set(finding) == {"rule", "name", "severity", "title", "message", "path", "line", "hint"}
    assert finding["severity"] == "high"


def test_check_markdown_format(capsys):
    assert main(["check", f"{ROOT_EXAMPLES}/broken_project", "--format", "markdown"]) == 1
    out = capsys.readouterr().out
    assert out.startswith("# pyproject-doctor report")
    assert "## Summary" in out
    assert "## Findings" in out
    assert "**Fix**:" in out


def test_check_output_file(tmp_path, capsys):
    target = tmp_path / "report.md"
    assert main(["check", f"{ROOT_EXAMPLES}/broken_project", "--format", "markdown", "--output", str(target)]) == 1
    captured = capsys.readouterr()
    assert captured.out == ""
    assert "wrote markdown report" in captured.err
    assert target.read_text(encoding="utf-8").startswith("# pyproject-doctor report")


def test_check_unwritable_output_is_exit_2(tmp_path, capsys):
    target = tmp_path / "no-such-dir" / "report.txt"
    assert main(["check", f"{ROOT_EXAMPLES}/clean_project", "--output", str(target)]) == 2
    assert "cannot write" in capsys.readouterr().err


def test_check_missing_path_is_exit_2(tmp_path, capsys):
    assert main(["check", str(tmp_path / "missing-project")]) == 2
    assert "does not exist" in capsys.readouterr().err


def test_check_file_as_target_is_exit_2(tmp_path, capsys):
    file_path = tmp_path / "file.txt"
    file_path.write_text("x", encoding="utf-8")
    assert main(["check", str(file_path)]) == 2
    assert "must be a directory" in capsys.readouterr().err


def test_fail_on_thresholds(clean_project, capsys):
    (clean_project / ".python-version").unlink()  # PDC201 low only
    args = ["check", str(clean_project)]
    assert main(args) == 0  # default fail-on medium ignores low
    assert "low" in capsys.readouterr().out
    assert main([*args, "--fail-on", "low"]) == 1
    capsys.readouterr()
    assert main([*args, "--fail-on", "medium"]) == 0
    capsys.readouterr()
    assert main([*args, "--fail-on", "high"]) == 0
    capsys.readouterr()


def test_fail_on_high_with_broken(clean_project, capsys):
    (clean_project / ".python-version").write_text("3.9\n", encoding="utf-8")
    assert main(["check", str(clean_project), "--fail-on", "high"]) == 1
    capsys.readouterr()


def test_invalid_option_values_exit_2(capsys):
    assert main(["check", f"{ROOT_EXAMPLES}/clean_project", "--fail-on", "critical"]) == 2
    assert capsys.readouterr().err
    assert main(["check", f"{ROOT_EXAMPLES}/clean_project", "--format", "yaml"]) == 2
    assert capsys.readouterr().err


def test_disable_flag(clean_project, capsys):
    (clean_project / ".python-version").write_text("3.9\n", encoding="utf-8")
    args = ["check", str(clean_project)]
    assert main(args) == 1
    capsys.readouterr()
    assert main([*args, "--disable", "PDC203"]) == 0
    out = capsys.readouterr().out
    assert "PDC203" not in out
    assert main([*args, "--disable", "python-version-mismatch"]) == 0
    capsys.readouterr()


def test_unknown_disable_rule_warns_but_does_not_fail(clean_project, capsys):
    assert main(["check", str(clean_project), "--disable", "PDC999"]) == 0
    out = capsys.readouterr().out
    assert "Warnings (1)" in out
    assert "PDC999" in out


def test_default_path_is_current_directory(clean_project, monkeypatch, capsys):
    monkeypatch.chdir(clean_project)
    assert main(["check"]) == 0
    out = capsys.readouterr().out
    assert "target: ." in out


def test_module_entry_point_subprocess():
    result = subprocess.run(
        [sys.executable, "-m", "pyproject_doctor", "version"],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0
    assert result.stdout.strip() == f"pyproject-doctor {__version__}"


def test_json_warnings_included(clean_project, capsys):
    append_to(clean_project / "pyproject.toml", '\n[tool.pyproject-doctor]\ndisable = ["BAD"]\n')
    assert main(["check", str(clean_project), "--format", "json"]) == 0
    data = json.loads(capsys.readouterr().out)
    assert any("BAD" in warning for warning in data["warnings"])


def test_clean_config_still_works_with_replace(clean_project, capsys):
    replace_in(clean_project / "pyproject.toml", 'requires-python = ">=3.10"', 'requires-python = ">=3.10,<3.14"')
    replace_in(clean_project / "uv.lock", 'requires-python = ">=3.10"', 'requires-python = ">=3.10,<3.14"')
    assert main(["check", str(clean_project), "--fail-on", "low"]) == 0
    capsys.readouterr()
