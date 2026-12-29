import math

import pytest

from pyproject_doctor.toml_lite import TomlError, loads

try:
    import tomllib as _tomllib
except ModuleNotFoundError:  # pragma: no cover - Python 3.10
    _tomllib = None

SAMPLE = '''
# top-level comment
title = "TOML \\"example\\" \\u00e9 tab\\tend"
literal = 'C:\\Users\\nodejs\\templates'
"quoted key" = 1
'literal key' = 2
dotted.key = "dotted value"
empty_array = []
flags = [true, false]
numbers = [1, 2, 3, 0x10, 0o10, 0b1010, 1_000, 1.5, 1e3, -0.5, +7]
inline = { a = 1, b = "two", c = [3, 4] }
multiline = """
line one
line two \\
   continued"""
literal_multi = \'\'\'
raw \\n text\'\'\'
date = 2026-12-29
timestamp = 2026-12-29T10:00:00Z

[table]
key = "value"
nested.array = [1, 2]

[table.sub]
x = 10
y = -3

[[items]]
name = "first"
tags = ["a", "b"]

[[items]]
name = "second"

[items.meta]
note = "attaches to the second item"

[database]
ports = [
  8000,
  8001,  # trailing comment
]
enabled = true
'''


def test_full_sample_matches_tomllib():
    data = loads(SAMPLE)
    assert data["title"] == 'TOML "example" é tab\tend'
    assert data["literal"] == "C:\\Users\\nodejs\\templates"
    assert data["quoted key"] == 1
    assert data["literal key"] == 2
    assert data["dotted"] == {"key": "dotted value"}
    assert data["empty_array"] == []
    assert data["flags"] == [True, False]
    assert data["numbers"] == [1, 2, 3, 16, 8, 10, 1000, 1.5, 1000.0, -0.5, 7]
    assert data["inline"] == {"a": 1, "b": "two", "c": [3, 4]}
    assert data["multiline"] == "line one\nline two continued"
    assert data["literal_multi"] == "raw \\n text"
    assert data["date"] == "2026-12-29"
    assert data["timestamp"] == "2026-12-29T10:00:00Z"
    assert data["table"]["key"] == "value"
    assert data["table"]["nested"] == {"array": [1, 2]}
    assert data["table"]["sub"] == {"x": 10, "y": -3}
    assert [item["name"] for item in data["items"]] == ["first", "second"]
    assert data["items"][0]["tags"] == ["a", "b"]
    assert data["items"][1]["meta"] == {"note": "attaches to the second item"}
    assert data["database"] == {"ports": [8000, 8001], "enabled": True}
    if _tomllib is not None:
        reference = dict(_tomllib.loads(SAMPLE))
        # tomllib returns date/datetime objects; toml-lite keeps ISO strings
        reference["date"] = reference["date"].isoformat()
        reference["timestamp"] = reference["timestamp"].isoformat().replace("+00:00", "Z")
        assert data == reference


def test_special_floats():
    data = loads("a = inf\nb = -inf\nc = nan\nd = +1.5e-2\n")
    assert math.isinf(data["a"]) and data["a"] > 0
    assert math.isinf(data["b"]) and data["b"] < 0
    assert math.isnan(data["c"])
    assert data["d"] == pytest.approx(0.015)


def test_bom_is_ignored():
    assert loads("\ufeffname = 'x'\n") == {"name": "x"}


def test_nested_array_of_tables_like_uv_lock():
    text = '''
version = 1
requires-python = ">=3.10"

[[package]]
name = "pkg-a"
version = "1.0.0"
dependencies = [
    { name = "pkg-b", extra = ["dev"] },
]

[package.metadata]
requires-dist = [{ name = "pkg-b", specifier = ">=1.0" }]

[package.metadata.requires-dev]
dev = [{ name = "pytest", specifier = ">=8.0" }]

[[package]]
name = "pkg-b"
version = "1.0.0"
'''
    data = loads(text)
    assert data["version"] == 1
    assert len(data["package"]) == 2
    first = data["package"][0]
    assert first["name"] == "pkg-a"
    assert first["dependencies"] == [{"name": "pkg-b", "extra": ["dev"]}]
    assert first["metadata"]["requires-dist"] == [{"name": "pkg-b", "specifier": ">=1.0"}]
    assert first["metadata"]["requires-dev"]["dev"] == [{"name": "pytest", "specifier": ">=8.0"}]
    assert data["package"][1] == {"name": "pkg-b", "version": "1.0.0"}
    if _tomllib is not None:
        assert data == _tomllib.loads(text)


def test_lines_after_array_of_tables_table_header_reopen():
    text = '''
[[tool.things]]
a = 1

[tool.other]
b = 2

[[tool.things]]
a = 3
'''
    data = loads(text)
    assert data["tool"]["things"] == [{"a": 1}, {"a": 3}]
    assert data["tool"]["other"] == {"b": 2}


def test_trailing_newline_optional_and_no_newline_at_eof():
    assert loads("a = 1") == {"a": 1}


def test_comments_inside_arrays_and_inline_tables():
    text = "a = [ # c1\n 1, # c2\n 2 # c3\n ]\nb = { x = 1, y = 2 }\n"
    assert loads(text) == {"a": [1, 2], "b": {"x": 1, "y": 2}}


@pytest.mark.parametrize(
    ("text", "fragment"),
    [
        ('a = "unterminated', "unterminated string"),
        ('a = "line\nbreak"\n', "newline inside a single-line string"),
        ("a = 'no end\n", "unterminated literal string"),
        ('a = """never closed\n', "unterminated multi-line string"),
        ("a = [1, 2\n", "expected ',' or ']' in array"),
        ("a = { x = 1\n", "expected ',' or '}' in inline table"),
        ("a = 1\na = 2\n", "duplicate key"),
        ("a 1\n", "expected '=' after key"),
        ("= 1\n", "expected a key"),
        ("a = nope\n", "invalid value"),
        ("a = 01\n", "invalid value"),
        ("a = 1.\n", "invalid value"),
        ('a = "\\q"\n', "invalid escape"),
        ('a = "\\u12"\n', "invalid unicode escape"),
        ("[table\n", "expected ']'"),
        ("[[table]\n", "expected ']]'"),
        ("a = 1 trailing\n", "unexpected character"),
        ("[a]\nb = 1\n[a.b]\n", "not a table"),
    ],
)
def test_invalid_toml_raises_with_line(text, fragment):
    with pytest.raises(TomlError) as excinfo:
        loads(text)
    assert fragment in str(excinfo.value)
    assert excinfo.value.line is not None


def test_error_line_and_column_numbers():
    with pytest.raises(TomlError) as excinfo:
        loads("ok = 1\n\nbad = nope\n")
    assert excinfo.value.line == 3
    assert "line 3" in str(excinfo.value)


def test_key_conflict_with_value():
    with pytest.raises(TomlError) as excinfo:
        loads("a = 1\na.b = 2\n")
    assert "cannot use 'a' as a table" in str(excinfo.value)


def test_array_of_tables_conflicts_with_table():
    with pytest.raises(TomlError) as excinfo:
        loads("[a]\nx = 1\n[[a]]\ny = 2\n")
    assert "cannot redefine" in str(excinfo.value)
