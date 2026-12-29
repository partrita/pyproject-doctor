import pytest

from pyproject_doctor.requirements import RequirementError, normalize_name, parse_requirement


def test_simple_name():
    req = parse_requirement("requests")
    assert req.name == "requests"
    assert req.key == "requests"
    assert req.extras == ()
    assert req.specifier == ""
    assert req.url is None
    assert req.marker is None
    assert req.has_constraint is False


def test_full_requirement_with_extras_specifier_marker():
    req = parse_requirement("Requests[security,socks]>=2.31, <3 ; python_version >= '3.10'")
    assert req.name == "Requests"
    assert req.key == "requests"
    assert req.extras == ("security", "socks")
    assert req.specifier == ">=2.31, <3"
    assert req.marker == "python_version >= '3.10'"
    assert req.has_constraint is True


def test_name_normalization():
    assert normalize_name("My_Pkg.Extra") == "my-pkg-extra"
    assert normalize_name("zope.interface") == "zope-interface"
    assert parse_requirement("my_pkg.extra==1.0").key == "my-pkg-extra"


def test_parenthesised_specifier():
    req = parse_requirement("pkg (>=1.0,<2)")
    assert req.specifier == ">=1.0,<2"


def test_direct_url_requirement():
    req = parse_requirement("pkg @ https://example.com/pkg-1.0-py3-none-any.whl")
    assert req.url == "https://example.com/pkg-1.0-py3-none-any.whl"
    assert req.has_constraint is True


def test_url_with_marker():
    req = parse_requirement("pkg @ https://example.com/pkg.whl ; sys_platform == 'linux'")
    assert req.url == "https://example.com/pkg.whl"
    assert req.marker == "sys_platform == 'linux'"


def test_whitespace_is_tolerated():
    req = parse_requirement("  requests >= 2.31  ")
    assert req.key == "requests"
    assert req.specifier == ">= 2.31"


@pytest.mark.parametrize(
    ("raw", "fragment"),
    [
        ("", "empty requirement"),
        ("   ", "empty requirement"),
        ("pkg!!", "invalid requirement"),
        ("-pkg>=1", "expected a package name"),
        ("pkg 1.0", "expected a version operator"),
        ("flask >= ", "invalid specifier clause"),
        ("pkg>=abc", "invalid specifier clause"),
        ("pkg>=1.0,", "empty clause"),
        ("pkg[unclosed>=1", "unclosed '['"),
        ("pkg[bad extra]>=1", "malformed extras"),
        ("pkg[a b]>=1", "malformed extras"),
        ("pkg ; ", "empty environment marker"),
        ("pkg @ ", "malformed URL"),
        ("pkg @ https://example.com/a b", "malformed URL"),
    ],
)
def test_invalid_requirements(raw, fragment):
    with pytest.raises(RequirementError) as excinfo:
        parse_requirement(raw)
    assert fragment in str(excinfo.value)


def test_non_string_requirement():
    with pytest.raises(RequirementError) as excinfo:
        parse_requirement(123)
    assert "must be a string" in str(excinfo.value)


def test_marker_only_is_rejected():
    with pytest.raises(RequirementError):
        parse_requirement("; python_version >= '3.10'")
