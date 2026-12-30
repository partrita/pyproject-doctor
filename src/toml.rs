//! A small, dependency-free TOML reader covering the subset used by pyproject.toml and uv.lock.
//!
//! Faithful port of the v0.1.0 Python `toml_lite` module: bare / quoted / dotted keys,
//! `[table]` and `[[array.of.tables]]` headers, basic and literal strings (single-line and
//! multi-line, with escapes), integers (decimal / hex / oct / bin / underscores), floats
//! (including `inf` / `nan`), booleans, arrays (multi-line, trailing commas, comments),
//! inline tables, and ISO-8601 dates/times kept as strings.

use crate::json::JsonValue;
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TomlError {
    pub message: String,
    pub line: Option<usize>,
    pub col: Option<usize>,
}

impl TomlError {
    pub fn new(message: impl Into<String>, line: Option<usize>, col: Option<usize>) -> TomlError {
        TomlError {
            message: message.into(),
            line,
            col,
        }
    }
}

impl std::fmt::Display for TomlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)?;
        match (self.line, self.col) {
            (Some(line), Some(col)) => write!(f, " (at line {}, column {})", line, col),
            (Some(line), None) => write!(f, " (at line {})", line),
            _ => Ok(()),
        }
    }
}

fn re_int() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[+-]?(?:0|[1-9](?:_?[0-9])*)$").unwrap())
}
fn re_hex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^0x[0-9A-Fa-f](?:_?[0-9A-Fa-f])*$").unwrap())
}
fn re_oct() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^0o[0-7](?:_?[0-7])*$").unwrap())
}
fn re_bin() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^0b[01](?:_?[01])*$").unwrap())
}
fn re_float() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^[+-]?(?:(?:0|[1-9](?:_?[0-9])*)(?:\.[0-9](?:_?[0-9])*)?(?:[eE][+-]?[0-9](?:_?[0-9])*)?|inf|nan)$").unwrap()
    })
}
fn re_datetime() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^\d{4}-\d{2}-\d{2}(?:[Tt]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:[Zz]|[+-]\d{2}:\d{2})?)?$",
        )
        .unwrap()
    })
}
fn re_time() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d{2}:\d{2}:\d{2}(?:\.\d+)?$").unwrap())
}

fn escape_char(code: char) -> Option<char> {
    Some(match code {
        'b' => '\u{08}',
        't' => '\t',
        'n' => '\n',
        'f' => '\u{0c}',
        'r' => '\r',
        '"' => '"',
        '\\' => '\\',
        _ => return None,
    })
}

/// A location inside the document tree: a table key or an index into an array of tables.
#[derive(Clone, Debug)]
enum Loc {
    Key(String),
    Index(usize),
}

struct Parser {
    s: Vec<char>,
    i: usize,
    n: usize,
}

impl Parser {
    fn new(text: &str) -> Parser {
        let s: Vec<char> = text.chars().collect();
        let n = s.len();
        Parser { s, i: 0, n }
    }

    fn err(&self, message: impl Into<String>, pos: Option<usize>) -> TomlError {
        let p = pos.unwrap_or(self.i);
        let mut line = 1usize;
        let mut last_nl: Option<usize> = None;
        for (idx, ch) in self.s.iter().take(p.min(self.n)).enumerate() {
            if *ch == '\n' {
                line += 1;
                last_nl = Some(idx);
            }
        }
        let col = match last_nl {
            Some(nl) => p - nl,
            None => p + 1,
        };
        TomlError::new(message, Some(line), Some(col))
    }

    fn eof_err(&self, message: &str) -> TomlError {
        TomlError::new(format!("{message} (at end of document)"), None, None)
    }

    fn peek(&self, offset: usize) -> Option<char> {
        let j = self.i + offset;
        if j < self.n {
            Some(self.s[j])
        } else {
            None
        }
    }

    fn starts_with(&self, text: &str) -> bool {
        for (j, ch) in (self.i..).zip(text.chars()) {
            if j >= self.n || self.s[j] != ch {
                return false;
            }
        }
        self.i + text.chars().count() <= self.n
    }

    fn eof(&self) -> bool {
        self.i >= self.n
    }

    fn skip_ws(&mut self) {
        while self.i < self.n && (self.s[self.i] == ' ' || self.s[self.i] == '\t') {
            self.i += 1;
        }
    }

    fn skip_comment(&mut self) {
        if self.peek(0) == Some('#') {
            while self.i < self.n && self.s[self.i] != '\n' {
                self.i += 1;
            }
        }
    }

    fn skip_ws_newlines_comments(&mut self) {
        while self.i < self.n {
            let c = self.s[self.i];
            if c == ' ' || c == '\t' || c == '\r' || c == '\n' {
                self.i += 1;
            } else if c == '#' {
                self.skip_comment();
            } else {
                break;
            }
        }
    }

    fn expect_line_end(&mut self) -> Result<(), TomlError> {
        self.skip_ws();
        self.skip_comment();
        if self.eof() {
            return Ok(());
        }
        if self.s[self.i] == '\r' {
            self.i += 1;
        }
        if self.peek(0) == Some('\n') {
            self.i += 1;
            return Ok(());
        }
        if self.eof() {
            return Ok(());
        }
        Err(self.err(
            "Expected newline or end of document after a statement",
            None,
        ))
    }

    fn parse(&mut self) -> Result<JsonValue, TomlError> {
        let mut root = JsonValue::Object(Vec::new());
        let mut current: Vec<Loc> = Vec::new();
        loop {
            self.skip_ws_newlines_comments();
            if self.eof() {
                break;
            }
            if self.s[self.i] == '[' {
                current = self.parse_header(&mut root)?;
            } else {
                let stmt_pos = self.i;
                let path = self.parse_key_path()?;
                self.skip_ws();
                if self.peek(0) != Some('=') {
                    return Err(self.err("Expected '=' after a key in a key/value pair", None));
                }
                self.i += 1;
                self.skip_ws();
                let value = self.parse_value()?;
                self.expect_line_end()?;
                let table = nav_mut(&mut root, &current);
                self.assign(table, &path, value, stmt_pos)?;
            }
        }
        Ok(root)
    }

    fn parse_header(&mut self, root: &mut JsonValue) -> Result<Vec<Loc>, TomlError> {
        let header_pos = self.i;
        self.i += 1; // [
        let mut is_array = false;
        if self.peek(0) == Some('[') {
            is_array = true;
            self.i += 1;
        }
        self.skip_ws();
        let path = self.parse_key_path()?;
        self.skip_ws();
        if is_array {
            if !self.starts_with("]]") {
                return Err(self.err("Expected ']]' at the end of an array declaration", None));
            }
            self.i += 2;
        } else {
            if self.peek(0) != Some(']') {
                return Err(self.err("Expected ']' at the end of a table declaration", None));
            }
            self.i += 1;
        }
        self.expect_line_end()?;
        self.open_table(root, &path, is_array, header_pos)
    }

    fn open_table(
        &self,
        root: &mut JsonValue,
        path: &[String],
        is_array: bool,
        header_pos: usize,
    ) -> Result<Vec<Loc>, TomlError> {
        let mut locs: Vec<Loc> = Vec::new();
        self.open_table_rec(root, path, is_array, &mut locs, header_pos)?;
        Ok(locs)
    }

    fn open_table_rec(
        &self,
        node: &mut JsonValue,
        path: &[String],
        is_array: bool,
        locs: &mut Vec<Loc>,
        header_pos: usize,
    ) -> Result<(), TomlError> {
        let part = &path[0];
        let last = path.len() == 1;
        enum Action {
            Done,
            DescendSelf,
            DescendIndex(usize),
        }
        let action = {
            let entries = match node {
                JsonValue::Object(entries) => entries,
                _ => unreachable!("table node must be an object"),
            };
            let pos = match entries.iter().position(|(k, _)| k == part) {
                Some(p) => p,
                None => {
                    let fresh = if last && is_array {
                        JsonValue::Array(Vec::new())
                    } else {
                        JsonValue::Object(Vec::new())
                    };
                    entries.push((part.clone(), fresh));
                    entries.len() - 1
                }
            };
            match &mut entries[pos].1 {
                JsonValue::Array(items) => {
                    if last && is_array {
                        items.push(JsonValue::Object(Vec::new()));
                        locs.push(Loc::Key(part.clone()));
                        locs.push(Loc::Index(items.len() - 1));
                        Action::Done
                    } else if matches!(items.last(), Some(JsonValue::Object(_))) {
                        let idx = items.len() - 1;
                        locs.push(Loc::Key(part.clone()));
                        locs.push(Loc::Index(idx));
                        if last {
                            Action::Done
                        } else {
                            Action::DescendIndex(idx)
                        }
                    } else {
                        return Err(self.err("Cannot overwrite a value", Some(header_pos)));
                    }
                }
                JsonValue::Object(_) => {
                    if last && is_array {
                        return Err(self.err("Cannot overwrite a value", Some(header_pos)));
                    }
                    locs.push(Loc::Key(part.clone()));
                    if last {
                        Action::Done
                    } else {
                        Action::DescendSelf
                    }
                }
                _ => {
                    return Err(self.err("Cannot overwrite a value", Some(header_pos)));
                }
            }
        };
        match action {
            Action::Done => Ok(()),
            Action::DescendSelf => {
                if let JsonValue::Object(entries) = node {
                    let pos = entries.iter().position(|(k, _)| k == part).unwrap();
                    let child = &mut entries[pos].1;
                    self.open_table_rec(child, &path[1..], is_array, locs, header_pos)
                } else {
                    unreachable!()
                }
            }
            Action::DescendIndex(idx) => {
                if let JsonValue::Object(entries) = node {
                    let pos = entries.iter().position(|(k, _)| k == part).unwrap();
                    if let JsonValue::Array(items) = &mut entries[pos].1 {
                        let child = &mut items[idx];
                        self.open_table_rec(child, &path[1..], is_array, locs, header_pos)
                    } else {
                        unreachable!()
                    }
                } else {
                    unreachable!()
                }
            }
        }
    }

    fn assign(
        &self,
        table: &mut JsonValue,
        path: &[String],
        value: JsonValue,
        stmt_pos: usize,
    ) -> Result<(), TomlError> {
        let mut node = table;
        for part in &path[..path.len() - 1] {
            let entries = match node {
                JsonValue::Object(entries) => entries,
                _ => unreachable!("table node must be an object"),
            };
            if !entries.iter().any(|(k, _)| k == part) {
                entries.push((part.clone(), JsonValue::Object(Vec::new())));
            }
            let pos = entries.iter().position(|(k, _)| k == part).unwrap();
            node = &mut entries[pos].1;
            if !matches!(node, JsonValue::Object(_)) {
                return Err(self.err("Cannot overwrite a value", Some(stmt_pos)));
            }
        }
        let key = &path[path.len() - 1];
        let entries = match node {
            JsonValue::Object(entries) => entries,
            _ => unreachable!("table node must be an object"),
        };
        if entries.iter().any(|(k, _)| k == key) {
            return Err(self.err("Cannot overwrite a value", Some(stmt_pos)));
        }
        entries.push((key.clone(), value));
        Ok(())
    }

    fn parse_key_path(&mut self) -> Result<Vec<String>, TomlError> {
        let mut parts = vec![self.parse_simple_key()?];
        loop {
            self.skip_ws();
            if self.peek(0) == Some('.') {
                self.i += 1;
                self.skip_ws();
                parts.push(self.parse_simple_key()?);
            } else {
                break;
            }
        }
        Ok(parts)
    }

    fn parse_simple_key(&mut self) -> Result<String, TomlError> {
        self.skip_ws();
        let c = self.peek(0);
        if c == Some('"') {
            return self.parse_basic_string();
        }
        if c == Some('\'') {
            return self.parse_literal_string();
        }
        let start = self.i;
        while self.i < self.n {
            let ch = self.s[self.i];
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                self.i += 1;
            } else {
                break;
            }
        }
        if self.i == start {
            return Err(self.err("Invalid statement", None));
        }
        Ok(self.s[start..self.i].iter().collect())
    }

    fn parse_value(&mut self) -> Result<JsonValue, TomlError> {
        let c = self.peek(0);
        if c == Some('"') {
            return Ok(JsonValue::Str(self.parse_basic_string()?));
        }
        if c == Some('\'') {
            return Ok(JsonValue::Str(self.parse_literal_string()?));
        }
        if c == Some('[') {
            return self.parse_array();
        }
        if c == Some('{') {
            return self.parse_inline_table();
        }
        self.parse_literal()
    }

    fn parse_basic_string(&mut self) -> Result<String, TomlError> {
        if self.starts_with("\"\"\"") {
            self.i += 3;
            if self.starts_with("\r\n") {
                self.i += 2;
            } else if self.peek(0) == Some('\n') {
                self.i += 1;
            }
            let mut out = String::new();
            loop {
                if self.eof() {
                    return Err(self.eof_err("Unterminated string"));
                }
                if self.starts_with("\"\"\"") {
                    self.i += 3;
                    break;
                }
                let ch = self.s[self.i];
                if ch == '\\' {
                    if let Some(next) = self.peek(1) {
                        if next == ' ' || next == '\t' || next == '\r' || next == '\n' {
                            let mut j = self.i + 1;
                            while j < self.n
                                && (self.s[j] == ' '
                                    || self.s[j] == '\t'
                                    || self.s[j] == '\r'
                                    || self.s[j] == '\n')
                            {
                                j += 1;
                            }
                            self.i = j;
                            continue;
                        }
                    }
                    out.push(self.escape()?);
                } else {
                    out.push(ch);
                    self.i += 1;
                }
            }
            return Ok(out);
        }
        self.i += 1;
        let mut out = String::new();
        loop {
            if self.eof() {
                return Err(self.eof_err("Unterminated string"));
            }
            let ch = self.s[self.i];
            if ch == '"' {
                self.i += 1;
                break;
            }
            if ch == '\n' {
                return Err(self.err("Illegal character '\\n'", None));
            }
            if ch == '\\' {
                out.push(self.escape()?);
            } else {
                out.push(ch);
                self.i += 1;
            }
        }
        Ok(out)
    }

    fn escape(&mut self) -> Result<char, TomlError> {
        self.i += 1; // backslash
        if self.eof() {
            return Err(self.eof_err("Unescaped '\\' in a string"));
        }
        let code = self.s[self.i];
        self.i += 1;
        if let Some(ch) = escape_char(code) {
            return Ok(ch);
        }
        if code == 'u' || code == 'U' {
            let length = if code == 'u' { 4 } else { 8 };
            if self.i + length > self.n {
                return Err(self.err("Invalid hex value", None));
            }
            let digits: String = self.s[self.i..self.i + length].iter().collect();
            if !digits.chars().all(|h| h.is_ascii_hexdigit()) {
                return Err(self.err("Invalid hex value", None));
            }
            self.i += length;
            let value = u32::from_str_radix(&digits, 16).unwrap_or(0);
            return char::from_u32(value).ok_or_else(|| self.err("Invalid hex value", None));
        }
        Err(self.err("Unescaped '\\' in a string", None))
    }

    fn parse_literal_string(&mut self) -> Result<String, TomlError> {
        if self.starts_with("'''") {
            self.i += 3;
            if self.starts_with("\r\n") {
                self.i += 2;
            } else if self.peek(0) == Some('\n') {
                self.i += 1;
            }
            let mut out = String::new();
            loop {
                if self.i >= self.n {
                    return Err(self.eof_err("Expected \"'''\""));
                }
                if self.starts_with("'''") {
                    self.i += 3;
                    break;
                }
                out.push(self.s[self.i]);
                self.i += 1;
            }
            return Ok(out);
        }
        self.i += 1;
        let start = self.i;
        let mut end = None;
        let mut j = start;
        while j < self.n {
            if self.s[j] == '\'' {
                end = Some(j);
                break;
            }
            j += 1;
        }
        let end = match end {
            Some(e) => e,
            None => return Err(self.eof_err("Expected \"'\"")),
        };
        let value: String = self.s[start..end].iter().collect();
        if value.contains('\n') {
            return Err(self.err("Found invalid character '\\n'", None));
        }
        self.i = end + 1;
        Ok(value)
    }

    fn parse_array(&mut self) -> Result<JsonValue, TomlError> {
        self.i += 1; // [
        let mut items: Vec<JsonValue> = Vec::new();
        loop {
            self.skip_ws_newlines_comments();
            if self.eof() {
                return Err(self.eof_err("Unclosed array"));
            }
            if self.peek(0) == Some(']') {
                self.i += 1;
                return Ok(JsonValue::Array(items));
            }
            let value = self.parse_value()?;
            items.push(value);
            self.skip_ws_newlines_comments();
            let c = self.peek(0);
            if c == Some(',') {
                self.i += 1;
                continue;
            }
            if c == Some(']') {
                self.i += 1;
                return Ok(JsonValue::Array(items));
            }
            if c.is_none() {
                return Err(self.eof_err("Unclosed array"));
            }
            return Err(self.err("Unclosed array", None));
        }
    }

    fn parse_inline_table(&mut self) -> Result<JsonValue, TomlError> {
        self.i += 1; // {
        let mut table = JsonValue::Object(Vec::new());
        loop {
            self.skip_ws();
            if self.eof() {
                return Err(self.eof_err("Unclosed inline table"));
            }
            if self.peek(0) == Some('}') {
                self.i += 1;
                return Ok(table);
            }
            if self.peek(0) == Some('\n') {
                return Err(self.err("Unclosed inline table", None));
            }
            let path = self.parse_key_path()?;
            self.skip_ws();
            if self.peek(0) != Some('=') {
                return Err(self.err("Expected '=' after a key in a key/value pair", None));
            }
            self.i += 1;
            self.skip_ws();
            let value = self.parse_value()?;
            self.assign(&mut table, &path, value, self.i)?;
            self.skip_ws();
            let c = self.peek(0);
            if c == Some(',') {
                self.i += 1;
                continue;
            }
            if c == Some('}') {
                self.i += 1;
                return Ok(table);
            }
            if c.is_none() {
                return Err(self.eof_err("Unclosed inline table"));
            }
            return Err(self.err("Unclosed inline table", None));
        }
    }

    fn parse_literal(&mut self) -> Result<JsonValue, TomlError> {
        let start = self.i;
        while self.i < self.n {
            let c = self.s[self.i];
            if c == ' '
                || c == '\t'
                || c == '\r'
                || c == '\n'
                || c == ','
                || c == ']'
                || c == '}'
                || c == '#'
            {
                break;
            }
            self.i += 1;
        }
        let token: String = self.s[start..self.i].iter().collect();
        if token.is_empty() {
            return Err(self.err("Invalid value", None));
        }
        if token == "true" {
            return Ok(JsonValue::Bool(true));
        }
        if token == "false" {
            return Ok(JsonValue::Bool(false));
        }
        if re_datetime().is_match(&token) || re_time().is_match(&token) {
            return Ok(JsonValue::Str(token));
        }
        if re_hex().is_match(&token) {
            return Ok(parse_int_radix(&token.replace('_', "")[2..], 16));
        }
        if re_oct().is_match(&token) {
            return Ok(parse_int_radix(&token.replace('_', "")[2..], 8));
        }
        if re_bin().is_match(&token) {
            return Ok(parse_int_radix(&token.replace('_', "")[2..], 2));
        }
        if re_int().is_match(&token) {
            return Ok(parse_int_radix(&token.replace('_', ""), 10));
        }
        if re_float().is_match(&token) {
            let cleaned = token.replace('_', "");
            if let Ok(v) = cleaned.parse::<f64>() {
                return Ok(JsonValue::Float(v));
            }
            let lower = cleaned.to_ascii_lowercase();
            match lower.as_str() {
                "inf" | "+inf" => return Ok(JsonValue::Float(f64::INFINITY)),
                "-inf" => return Ok(JsonValue::Float(f64::NEG_INFINITY)),
                "nan" | "+nan" | "-nan" => return Ok(JsonValue::Float(f64::NAN)),
                _ => {}
            }
        }
        // A value that starts like a number but leaves trailing characters (01, 1., 1__0)
        // is reported like tomllib: the number parses, the rest is unexpected.
        if token
            .chars()
            .next()
            .map(|c| c.is_ascii_digit() || c == '+' || c == '-')
            .unwrap_or(false)
        {
            let body = token.trim_start_matches(['+', '-']);
            if body
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
                && !body.starts_with("inf")
                && !body.starts_with("nan")
                && (body.starts_with('0') || body.contains('.') || body.contains('_'))
            {
                return Err(self.err(
                    "Expected newline or end of document after a statement",
                    Some((start + 1).min(self.n)),
                ));
            }
        }
        Err(self.err("Invalid value", Some(start)))
    }
}

fn parse_int_radix(digits: &str, radix: u32) -> JsonValue {
    let (neg, body) = if let Some(rest) = digits.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = digits.strip_prefix('+') {
        (false, rest)
    } else {
        (false, digits)
    };
    match i64::from_str_radix(body, radix) {
        Ok(v) => JsonValue::Int(if neg { -v } else { v }),
        Err(_) => {
            // Falls back to canonical decimal digits (Python ints are unbounded).
            let mut big = String::new();
            if neg {
                big.push('-');
            }
            big.push_str(&decimal_from_radix(body, radix));
            JsonValue::BigInt(big)
        }
    }
}

fn decimal_from_radix(digits: &str, radix: u32) -> String {
    // Simple arbitrary-precision base conversion.
    let mut acc: Vec<u8> = vec![0];
    for ch in digits.chars() {
        let d = ch.to_digit(radix).unwrap_or(0);
        let mut carry = d;
        for slot in acc.iter_mut().rev() {
            let v = (*slot as u32) * radix + carry;
            *slot = (v % 10) as u8;
            carry = v / 10;
        }
        while carry > 0 {
            acc.insert(0, (carry % 10) as u8);
            carry /= 10;
        }
    }
    acc.iter().map(|d| char::from(b'0' + *d)).collect()
}

fn nav_mut<'a>(root: &'a mut JsonValue, locs: &[Loc]) -> &'a mut JsonValue {
    let mut node = root;
    for loc in locs {
        match loc {
            Loc::Key(key) => {
                if let JsonValue::Object(entries) = node {
                    let pos = entries.iter().position(|(k, _)| k == key).unwrap();
                    node = &mut entries[pos].1;
                }
            }
            Loc::Index(idx) => {
                if let JsonValue::Array(items) = node {
                    node = &mut items[*idx];
                }
            }
        }
    }
    node
}

/// Parse TOML text into nested objects/arrays. Raises [`TomlError`] with line/column.
pub fn loads(text: &str) -> Result<JsonValue, TomlError> {
    let stripped = text.strip_prefix('\u{feff}').unwrap_or(text);
    Parser::new(stripped).parse()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(v: &'a JsonValue, key: &str) -> &'a JsonValue {
        v.get(key).unwrap_or_else(|| panic!("missing key {key}"))
    }

    #[test]
    fn parses_basic_document() {
        let data = loads("[project]\nname = \"demo\"\nversion = \"0.1.0\"\ndependencies = [\"requests>=2.31\"]\n").unwrap();
        let project = get(&data, "project");
        assert_eq!(get(project, "name").as_str(), Some("demo"));
        assert_eq!(get(project, "version").as_str(), Some("0.1.0"));
        assert_eq!(get(project, "dependencies").as_array().unwrap().len(), 1);
    }

    #[test]
    fn handles_arrays_of_tables_like_uv_lock() {
        let text = r#"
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

[[package]]
name = "pkg-b"
version = "1.0.0"
"#;
        let data = loads(text).unwrap();
        assert_eq!(get(&data, "version"), &JsonValue::Int(1));
        let packages = get(&data, "package").as_array().unwrap();
        assert_eq!(packages.len(), 2);
        assert_eq!(get(&packages[0], "name").as_str(), Some("pkg-a"));
        let deps = get(&packages[0], "dependencies").as_array().unwrap();
        assert_eq!(deps.len(), 1);
        let meta = get(&packages[0], "metadata");
        let requires_dist = get(meta, "requires-dist").as_array().unwrap();
        assert_eq!(get(&requires_dist[0], "specifier").as_str(), Some(">=1.0"));
        assert_eq!(get(&packages[1], "name").as_str(), Some("pkg-b"));
    }

    #[test]
    fn parses_literals_and_strings() {
        let sample = "# comment\ntitle = \"TOML \\\"example\\\" \\u00e9 tab\\tend\"\nliteral = 'C:\\Users\\nodejs\\templates'\n\"quoted key\" = 1\n'literal key' = 2\ndotted.key = \"dotted value\"\nempty_array = []\nflags = [true, false]\nnumbers = [1, 2, 3, 0x10, 0o10, 0b1010, 1_000, 1.5, 1e3, -0.5, +7]\ninline = { a = 1, b = \"two\", c = [3, 4] }\ndate = 2026-12-29\ntimestamp = 2026-12-29T10:00:00Z\n";
        let data = loads(sample).unwrap();
        assert_eq!(
            get(&data, "title").as_str(),
            Some("TOML \"example\" é tab\tend")
        );
        assert_eq!(
            get(&data, "literal").as_str(),
            Some("C:\\Users\\nodejs\\templates")
        );
        assert_eq!(get(&data, "quoted key"), &JsonValue::Int(1));
        assert_eq!(get(&data, "literal key"), &JsonValue::Int(2));
        assert_eq!(
            get(get(&data, "dotted"), "key").as_str(),
            Some("dotted value")
        );
        assert_eq!(get(&data, "empty_array").as_array().unwrap().len(), 0);
        let numbers = get(&data, "numbers").as_array().unwrap();
        assert_eq!(numbers[3], JsonValue::Int(16));
        assert_eq!(numbers[4], JsonValue::Int(8));
        assert_eq!(numbers[5], JsonValue::Int(10));
        assert_eq!(numbers[6], JsonValue::Int(1000));
        assert_eq!(numbers[7], JsonValue::Float(1.5));
        assert_eq!(numbers[8], JsonValue::Float(1000.0));
        assert_eq!(numbers[9], JsonValue::Float(-0.5));
        assert_eq!(numbers[10], JsonValue::Int(7));
        assert_eq!(get(&data, "date").as_str(), Some("2026-12-29"));
        assert_eq!(
            get(&data, "timestamp").as_str(),
            Some("2026-12-29T10:00:00Z")
        );
    }

    #[test]
    fn parses_multiline_strings() {
        let sample = "multiline = \"\"\"\nline one\nline two \\\n   continued\"\"\"\nliteral_multi = '''\nraw \\n text'''\n";
        let data = loads(sample).unwrap();
        assert_eq!(
            get(&data, "multiline").as_str(),
            Some("line one\nline two continued")
        );
        assert_eq!(get(&data, "literal_multi").as_str(), Some("raw \\n text"));
    }

    #[test]
    fn special_floats() {
        let data = loads("a = inf\nb = -inf\nc = nan\nd = +1.5e-2\n").unwrap();
        assert!(
            get(&data, "a").as_f64().unwrap().is_infinite()
                && get(&data, "a").as_f64().unwrap() > 0.0
        );
        assert!(get(&data, "b").as_f64().unwrap() < 0.0);
        assert!(get(&data, "c").as_f64().unwrap().is_nan());
        assert!((get(&data, "d").as_f64().unwrap() - 0.015).abs() < 1e-12);
    }

    #[test]
    fn comments_inside_arrays_and_inline_tables() {
        let text = "a = [ # c1\n 1, # c2\n 2 # c3\n ]\nb = { x = 1, y = 2 }\n";
        let data = loads(text).unwrap();
        assert_eq!(get(&data, "a").as_array().unwrap().len(), 2);
        assert!(get(&data, "b").as_array().is_none());
        assert_eq!(get(get(&data, "b"), "x"), &JsonValue::Int(1));
    }

    #[test]
    fn trailing_newline_optional() {
        let data = loads("a = 1").unwrap();
        assert_eq!(get(&data, "a"), &JsonValue::Int(1));
    }

    #[test]
    fn invalid_documents_report_line_and_message() {
        let cases: &[(&str, &str)] = &[
            (
                "a = \"unterminated",
                "Unterminated string (at end of document)",
            ),
            ("a = \"line\nbreak\"\n", "Illegal character '\\n'"),
            ("a = 'no end\n", "Expected \"'\" (at end of document)"),
            (
                "a = \"\"\"never closed\n",
                "Unterminated string (at end of document)",
            ),
            ("a = [1, 2\n", "Unclosed array (at end of document)"),
            ("a = { x = 1\n", "Unclosed inline table"),
            ("a = 1\na = 2\n", "Cannot overwrite a value"),
            ("a 1\n", "Expected '=' after a key in a key/value pair"),
            ("= 1\n", "Invalid statement"),
            ("a = nope\n", "Invalid value"),
            (
                "a = 01\n",
                "Expected newline or end of document after a statement",
            ),
            (
                "a = 1.\n",
                "Expected newline or end of document after a statement",
            ),
            ("a = \"\\q\"\n", "Unescaped '\\' in a string"),
            ("a = \"\\u12\"\n", "Invalid hex value"),
            ("[table\n", "Expected ']' at the end of a table declaration"),
            (
                "[[table]\n",
                "Expected ']]' at the end of an array declaration",
            ),
            (
                "a = 1 trailing\n",
                "Expected newline or end of document after a statement",
            ),
            ("[a]\nb = 1\n[a.b]\n", "Cannot overwrite a value"),
        ];
        for (text, fragment) in cases {
            let err = loads(text).expect_err(text);
            assert!(err.to_string().contains(fragment), "{text:?}: {err}");
        }
        let err = loads("ok = 1\n\nbad = nope\n").unwrap_err();
        assert_eq!(err.line, Some(3));
        assert!(err.to_string().contains("line 3"));
        let err = loads("a = 1\na.b = 2\n").unwrap_err();
        assert_eq!(err.line, Some(2));
        assert!(err.to_string().contains("Cannot overwrite a value"));
        let err = loads("[a]\nx = 1\n[[a]]\ny = 2\n").unwrap_err();
        assert_eq!(err.line, Some(3));
        assert!(err.to_string().contains("Cannot overwrite a value"));
        let err = loads("[project\nname = 'x'\n").unwrap_err();
        assert_eq!(
            err.message,
            "Expected ']' at the end of a table declaration"
        );
        assert_eq!(err.line, Some(1));
        let err = loads("version = 1\n[[package\n").unwrap_err();
        assert_eq!(
            err.message,
            "Expected ']]' at the end of an array declaration"
        );
        assert_eq!(err.line, Some(2));
    }

    #[test]
    fn bom_is_ignored() {
        let data = loads("\u{feff}name = 'x'\n").unwrap();
        assert_eq!(get(&data, "name").as_str(), Some("x"));
    }

    #[test]
    fn array_of_tables_reopen() {
        let text = "[[tool.things]]\na = 1\n\n[tool.other]\nb = 2\n\n[[tool.things]]\na = 3\n";
        let data = loads(text).unwrap();
        let tool = get(&data, "tool");
        let things = get(tool, "things").as_array().unwrap();
        assert_eq!(things.len(), 2);
        assert_eq!(get(&things[0], "a"), &JsonValue::Int(1));
        assert_eq!(get(&things[1], "a"), &JsonValue::Int(3));
        assert_eq!(get(get(tool, "other"), "b"), &JsonValue::Int(2));
    }
}
