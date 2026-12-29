"""Exercise the full check engine through the bundled toml-lite parser (the Python 3.10 path)."""

from helpers import rule_ids

from pyproject_doctor import tomlio
from pyproject_doctor.checks import run_checks
from pyproject_doctor.project import load_project


def force_lite(monkeypatch):
    monkeypatch.setattr(tomlio, "_tomllib", None)


def test_lite_parser_is_reported(monkeypatch, clean_project):
    force_lite(monkeypatch)
    project = load_project(str(clean_project))
    assert project.toml_parser == "toml-lite"
    result = run_checks(project)
    assert result.stats["toml_parser"] == "toml-lite"
    assert result.findings == []


def test_lite_and_default_parser_agree_on_broken_example(monkeypatch, tmp_path):
    import shutil

    from helpers import ROOT

    broken = tmp_path / "broken"
    shutil.copytree(ROOT / "examples" / "broken_project", broken)
    reference = rule_ids(run_checks(load_project(str(broken))))

    force_lite(monkeypatch)
    project = load_project(str(broken))
    assert project.toml_parser == "toml-lite"
    lite_ids = rule_ids(run_checks(project))
    assert lite_ids == reference
    assert len(lite_ids) == 28


def test_lite_parser_error_has_line(monkeypatch, tmp_path):
    force_lite(monkeypatch)
    root = tmp_path / "p"
    root.mkdir()
    (root / "pyproject.toml").write_text("[project]\nname = nope\n", encoding="utf-8")
    project = load_project(str(root))
    assert project.parse_error is not None
    assert project.parse_error.line == 2
    result = run_checks(project)
    assert "PDC102" in rule_ids(result)
