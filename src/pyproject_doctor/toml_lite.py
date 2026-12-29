"""A small, dependency-free TOML reader covering the subset used by pyproject.toml and uv.lock.

Python 3.11+ ships ``tomllib`` and pyproject-doctor prefers it (see :mod:`tomlio`).
On Python 3.10 this reader is the fallback so the tool stays dependency-free.

Supported: bare / quoted / dotted keys, ``[table]`` and ``[[array.of.tables]]``
headers, basic and literal strings (single-line and multi-line, with escapes),
integers (decimal / hex / oct / bin / underscores), floats (including ``inf`` /
``nan``), booleans, arrays (multi-line, trailing commas, comments), inline
tables, and ISO-8601 dates/times kept as strings.

Not supported (rare in packaging metadata): a space-separated date+time literal
(use ``T``), and exotic TOML 1.1 additions.
"""

from __future__ import annotations

import re


class TomlError(ValueError):
    """Raised when TOML text cannot be parsed."""

    def __init__(self, message: str, line: int | None = None, col: int | None = None):
        self.message = message
        self.line = line
        self.col = col
        if line is not None and col is not None:
            where = f" (at line {line}, column {col})"
        elif line is not None:
            where = f" (at line {line})"
        else:
            where = ""
        super().__init__(f"{message}{where}")


_BARE_KEY_RE = re.compile(r"[A-Za-z0-9_-]+")
_INT_RE = re.compile(r"^[+-]?(?:0|[1-9](?:_?[0-9])*)$")
_HEX_RE = re.compile(r"^0x[0-9A-Fa-f](?:_?[0-9A-Fa-f])*$")
_OCT_RE = re.compile(r"^0o[0-7](?:_?[0-7])*$")
_BIN_RE = re.compile(r"^0b[01](?:_?[01])*$")
_FLOAT_RE = re.compile(
    r"^[+-]?(?:(?:0|[1-9](?:_?[0-9])*)(?:\.[0-9](?:_?[0-9])*)?(?:[eE][+-]?[0-9](?:_?[0-9])*)?|inf|nan)$"
)
_DATETIME_RE = re.compile(
    r"^\d{4}-\d{2}-\d{2}(?:[Tt]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:[Zz]|[+-]\d{2}:\d{2})?)?$"
)
_TIME_RE = re.compile(r"^\d{2}:\d{2}:\d{2}(?:\.\d+)?$")

_ESCAPES = {"b": "\b", "t": "\t", "n": "\n", "f": "\f", "r": "\r", '"': '"', "\\": "\\"}


class _Parser:
    def __init__(self, text: str):
        self.s = text
        self.i = 0
        self.n = len(text)

    # ------------------------------------------------------------------ helpers
    def _err(self, message: str, pos: int | None = None) -> TomlError:
        p = self.i if pos is None else pos
        line = self.s.count("\n", 0, p) + 1
        last_nl = self.s.rfind("\n", 0, p)
        col = p - last_nl
        return TomlError(message, line, col)

    def peek(self, offset: int = 0) -> str:
        j = self.i + offset
        return self.s[j] if j < self.n else ""

    def eof(self) -> bool:
        return self.i >= self.n

    def skip_ws(self) -> None:
        while self.i < self.n and self.s[self.i] in " \t":
            self.i += 1

    def skip_comment(self) -> None:
        if self.peek() == "#":
            while self.i < self.n and self.s[self.i] != "\n":
                self.i += 1

    def skip_ws_newlines_comments(self) -> None:
        while self.i < self.n:
            c = self.s[self.i]
            if c in " \t\r\n":
                self.i += 1
            elif c == "#":
                self.skip_comment()
            else:
                break

    def expect_line_end(self) -> None:
        self.skip_ws()
        self.skip_comment()
        if self.eof():
            return
        if self.s[self.i] == "\r":
            self.i += 1
        if self.peek() == "\n":
            self.i += 1
            return
        if self.eof():
            return
        raise self._err(f"unexpected character {self.peek()!r} after value")

    # ------------------------------------------------------------------ top level
    def parse(self) -> dict:
        root: dict = {}
        current = root
        while True:
            self.skip_ws_newlines_comments()
            if self.eof():
                break
            if self.s[self.i] == "[":
                current = self._parse_header(root)
            else:
                path = self._parse_key_path()
                self.skip_ws()
                if self.peek() != "=":
                    raise self._err("expected '=' after key")
                self.i += 1
                self.skip_ws()
                value = self._parse_value()
                self.expect_line_end()
                self._assign(current, path, value)
        return root

    def _parse_header(self, root: dict) -> dict:
        self.i += 1  # [
        is_array = False
        if self.peek() == "[":
            is_array = True
            self.i += 1
        self.skip_ws()
        path = self._parse_key_path()
        self.skip_ws()
        if is_array:
            if self.s[self.i : self.i + 2] != "]]":
                raise self._err("expected ']]' to close an array-of-tables header")
            self.i += 2
        else:
            if self.peek() != "]":
                raise self._err("expected ']' to close a table header")
            self.i += 1
        self.expect_line_end()
        return self._open_table(root, path, is_array)

    def _open_table(self, root: dict, path: list[str], is_array: bool) -> dict:
        node: dict = root
        for index, part in enumerate(path):
            last = index == len(path) - 1
            if part not in node:
                node[part] = [] if (last and is_array) else {}
            existing = node[part]
            if isinstance(existing, list):
                if last and is_array:
                    fresh: dict = {}
                    existing.append(fresh)
                    node = fresh
                elif existing and isinstance(existing[-1], dict):
                    node = existing[-1]
                else:
                    raise self._err(f"cannot redefine {part!r} as a table")
            elif isinstance(existing, dict):
                if last and is_array:
                    raise self._err(f"cannot redefine table {part!r} as an array of tables")
                node = existing
            else:
                raise self._err(f"key {part!r} is not a table")
        return node

    def _assign(self, table: dict, path: list[str], value: object) -> None:
        node = table
        for part in path[:-1]:
            if part not in node:
                node[part] = {}
            nxt = node[part]
            if not isinstance(nxt, dict):
                raise self._err(f"cannot use {part!r} as a table")
            node = nxt
        key = path[-1]
        if key in node:
            raise self._err(f"duplicate key {key!r}")
        node[key] = value

    # ------------------------------------------------------------------ keys
    def _parse_key_path(self) -> list[str]:
        parts = [self._parse_simple_key()]
        while True:
            self.skip_ws()
            if self.peek() == ".":
                self.i += 1
                self.skip_ws()
                parts.append(self._parse_simple_key())
            else:
                break
        return parts

    def _parse_simple_key(self) -> str:
        self.skip_ws()
        c = self.peek()
        if c == '"':
            return self._parse_basic_string()
        if c == "'":
            return self._parse_literal_string()
        match = _BARE_KEY_RE.match(self.s, self.i)
        if not match:
            raise self._err("expected a key")
        self.i = match.end()
        return match.group(0)

    # ------------------------------------------------------------------ values
    def _parse_value(self) -> object:
        c = self.peek()
        if c == '"':
            return self._parse_basic_string()
        if c == "'":
            return self._parse_literal_string()
        if c == "[":
            return self._parse_array()
        if c == "{":
            return self._parse_inline_table()
        return self._parse_literal()

    def _parse_basic_string(self) -> str:
        if self.s.startswith('"""', self.i):
            self.i += 3
            if self.s.startswith("\r\n", self.i):
                self.i += 2
            elif self.peek() == "\n":
                self.i += 1
            out: list[str] = []
            while True:
                if self.eof():
                    raise self._err("unterminated multi-line string")
                if self.s.startswith('"""', self.i):
                    self.i += 3
                    break
                ch = self.s[self.i]
                if ch == "\\":
                    if self.peek(1) in " \t\r\n":
                        j = self.i + 1
                        while j < self.n and self.s[j] in " \t\r\n":
                            j += 1
                        self.i = j
                        continue
                    out.append(self._escape())
                else:
                    out.append(ch)
                    self.i += 1
            return "".join(out)
        self.i += 1
        out = []
        while True:
            if self.eof():
                raise self._err("unterminated string")
            ch = self.s[self.i]
            if ch == '"':
                self.i += 1
                break
            if ch == "\n":
                raise self._err("newline inside a single-line string")
            if ch == "\\":
                out.append(self._escape())
            else:
                out.append(ch)
                self.i += 1
        return "".join(out)

    def _escape(self) -> str:
        self.i += 1  # backslash
        if self.eof():
            raise self._err("unterminated escape sequence")
        code = self.s[self.i]
        self.i += 1
        if code in _ESCAPES:
            return _ESCAPES[code]
        if code in "uU":
            length = 4 if code == "u" else 8
            digits = self.s[self.i : self.i + length]
            if len(digits) != length or any(h not in "0123456789abcdefABCDEF" for h in digits):
                raise self._err("invalid unicode escape")
            self.i += length
            return chr(int(digits, 16))
        raise self._err(f"invalid escape sequence '\\{code}'")

    def _parse_literal_string(self) -> str:
        if self.s.startswith("'''", self.i):
            self.i += 3
            if self.s.startswith("\r\n", self.i):
                self.i += 2
            elif self.peek() == "\n":
                self.i += 1
            end = self.s.find("'''", self.i)
            if end == -1:
                raise self._err("unterminated multi-line literal string")
            value = self.s[self.i : end]
            self.i = end + 3
            return value
        self.i += 1
        end = self.s.find("'", self.i)
        if end == -1:
            raise self._err("unterminated literal string")
        value = self.s[self.i : end]
        if "\n" in value:
            raise self._err("newline inside a literal string")
        self.i = end + 1
        return value

    def _parse_array(self) -> list:
        self.i += 1  # [
        items: list = []
        while True:
            self.skip_ws_newlines_comments()
            if self.eof():
                raise self._err("unterminated array")
            if self.peek() == "]":
                self.i += 1
                return items
            items.append(self._parse_value())
            self.skip_ws_newlines_comments()
            c = self.peek()
            if c == ",":
                self.i += 1
                continue
            if c == "]":
                self.i += 1
                return items
            raise self._err("expected ',' or ']' in array")

    def _parse_inline_table(self) -> dict:
        self.i += 1  # {
        table: dict = {}
        while True:
            self.skip_ws_newlines_comments()
            if self.eof():
                raise self._err("unterminated inline table")
            if self.peek() == "}":
                self.i += 1
                return table
            path = self._parse_key_path()
            self.skip_ws()
            if self.peek() != "=":
                raise self._err("expected '=' in inline table")
            self.i += 1
            self.skip_ws()
            value = self._parse_value()
            self._assign(table, path, value)
            self.skip_ws_newlines_comments()
            c = self.peek()
            if c == ",":
                self.i += 1
                continue
            if c == "}":
                self.i += 1
                return table
            raise self._err("expected ',' or '}' in inline table")

    def _parse_literal(self) -> object:
        start = self.i
        while self.i < self.n and self.s[self.i] not in " \t\r\n,]}#":
            self.i += 1
        token = self.s[start : self.i]
        if not token:
            raise self._err("expected a value")
        if token == "true":
            return True
        if token == "false":
            return False
        if _DATETIME_RE.match(token) or _TIME_RE.match(token):
            return token
        if _HEX_RE.match(token):
            return int(token.replace("_", ""), 16)
        if _OCT_RE.match(token):
            return int(token.replace("_", ""), 8)
        if _BIN_RE.match(token):
            return int(token.replace("_", ""), 2)
        if _INT_RE.match(token):
            return int(token.replace("_", ""))
        if _FLOAT_RE.match(token):
            return float(token.replace("_", ""))
        raise self._err(f"invalid value {token!r}", start)


def loads(text: str) -> dict:
    """Parse TOML text into nested dicts/lists. Raises :class:`TomlError` with line/column."""
    if text.startswith("\ufeff"):
        text = text[1:]
    try:
        return _Parser(text).parse()
    except RecursionError as exc:
        raise TomlError("TOML nesting is too deep") from exc
