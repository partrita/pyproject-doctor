import pytest

from pyproject_doctor.specifiers import (
    SpecifierError,
    normalize_specifier_text,
    parse_specifier,
    parse_version,
)


def test_parse_version_variants():
    assert parse_version("3.10").release == (3, 10)
    assert parse_version("3.12.1").release == (3, 12, 1)
    assert parse_version("3.13.0rc1").is_prerelease is True
    assert parse_version("3.13.0").is_prerelease is False
    assert parse_version("3.13.0.post1").is_prerelease is False
    assert parse_version("v3.11").release == (3, 11)


@pytest.mark.parametrize("bad", ["", "abc", "3.x", "3.10.foo", "3..10"])
def test_parse_version_invalid(bad):
    with pytest.raises(SpecifierError):
        parse_version(bad)


@pytest.mark.parametrize(
    ("spec", "version", "expected"),
    [
        (">=3.10", "3.10", True),
        (">=3.10", "3.10.0", True),
        (">=3.10", "3.9.18", False),
        (">=3.10", "3.12.1", True),
        (">=3.10,<3.13", "3.12.9", True),
        (">=3.10,<3.13", "3.13.0", False),
        (">=3.10,<3.13", "3.14.0rc1", False),
        ("<3.13", "3.12.0", True),
        ("<3.13", "3.13.0", False),
        ("<=3.12", "3.12.0", True),
        ("<=3.12", "3.12.1", False),
        (">3.10", "3.10.0", False),
        (">3.10", "3.10.1", True),
        ("==3.11", "3.11.0", True),
        ("==3.11", "3.11.1", False),
        ("==3.11.*", "3.11.4", True),
        ("==3.11.*", "3.12.0", False),
        ("!=3.11.*", "3.11.4", False),
        ("!=3.11.*", "3.12.0", True),
        ("!=3.9", "3.10.0", True),
        ("!=3.9", "3.9.0", False),
        ("~=3.10", "3.10.0", True),
        ("~=3.10", "3.12.5", True),
        ("~=3.10", "4.0.0", False),
        ("~=3.10", "3.9.0", False),
        ("~=3.10.1", "3.10.5", True),
        ("~=3.10.1", "3.11.0", False),
        ("~=3.10.1", "3.10.0", False),
        ("===3.10", "3.10", True),
        ("===3.10", "3.10.0", False),
        (">=3.10, !=3.11.*", "3.11.2", False),
    ],
)
def test_specifier_contains(spec, version, expected):
    assert parse_specifier(spec).contains(version) is expected


@pytest.mark.parametrize(
    ("spec", "expected"),
    [
        (">=3.10", True),
        (">=3.10,<3.13", True),
        (">3.9", True),
        ("~=3.10", True),
        ("==3.11", True),
        ("==3.11.*", True),
        ("===3.11", True),
        ("<3.13", False),
        ("!=3.9", False),
        ("<3.13,!=3.10.*", False),
    ],
)
def test_has_lower_bound(spec, expected):
    assert parse_specifier(spec).has_lower_bound is expected


@pytest.mark.parametrize(
    "bad",
    [
        ">=",
        ">=abc",
        "==3.*.1",
        ">=3.10,",
        ",>=3.10",
        "~=3",
        ">==3.10",
        "3.10",
        "<>=1.0",
        "==1.*.*",
        "!=*",
        "==*",
        "~=3.10.*",
        ">= 3.10 extra",
    ],
)
def test_invalid_specifiers(bad):
    with pytest.raises(SpecifierError):
        parse_specifier(bad)


def test_normalize_specifier_text():
    assert normalize_specifier_text(">= 3.10, < 3.13") == "<3.13,>=3.10"
    assert normalize_specifier_text("<3.13,>=3.10") == "<3.13,>=3.10"
    assert normalize_specifier_text(">=3.10") != normalize_specifier_text(">=3.11")
