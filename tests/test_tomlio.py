import pytest

from pyproject_doctor import toml_lite
from pyproject_doctor.tomlio import TomlParseError, active_parser, loads


def test_active_parser_name():
    assert active_parser() in ("tomllib", "toml-lite")


def test_loads_basic_document():
    data = loads('[project]\nname = "demo"\nversion = "0.1.0"\ndependencies = ["requests>=2.31"]\n')
    assert data == {"project": {"name": "demo", "version": "0.1.0", "dependencies": ["requests>=2.31"]}}


def test_bom_is_stripped():
    assert loads("\ufeff[project]\nname = 'x'\n") == {"project": {"name": "x"}}


def test_parse_error_carries_line_and_column():
    with pytest.raises(TomlParseError) as excinfo:
        loads("[project]\nname = \n")
    error = excinfo.value
    assert error.message
    assert error.line == 2
    assert "line 2" in str(error)


def test_parse_error_duplicate_key():
    with pytest.raises(TomlParseError) as excinfo:
        loads("a = 1\na = 2\n")
    assert "duplicate key" in str(excinfo.value).lower() or "cannot overwrite" in str(excinfo.value).lower()


def test_lite_parser_handles_example_pyproject():
    from pathlib import Path

    root = Path(__file__).resolve().parents[1]
    text = (root / "examples" / "broken_project" / "pyproject.toml").read_text(encoding="utf-8")
    lite = toml_lite.loads(text)
    assert lite["project"]["name"] == "broken-app"
    assert lite["project"]["dependencies"][0] == "requests>=2.31"
    assert lite["dependency-groups"]["docs"] == [{"include-group": "doc"}]
    assert loads(text) == lite


def test_lite_parser_handles_example_uv_lock():
    from pathlib import Path

    root = Path(__file__).resolve().parents[1]
    text = (root / "examples" / "clean_project" / "uv.lock").read_text(encoding="utf-8")
    lite = toml_lite.loads(text)
    names = [pkg["name"] for pkg in lite["package"]]
    assert "clean-app" in names and "requests" in names
    assert lite["package"][2]["metadata"]["requires-dev"]["dev"][0]["name"] == "pytest"
    assert loads(text) == lite
