//! A small Python source scanner that collects top-level imports without a full parser.
//!
//! Mirrors what the v0.1.0 Python implementation got from `ast`: `import x.y` and
//! `from x import y` record the top-level module `x`; relative imports are skipped;
//! imports inside a `try:` body whose `except` clause catches `ImportError`,
//! `ModuleNotFoundError`, `Exception` or `BaseException` (or is a bare `except:`) are
//! marked optional. Obvious lexical/structural problems (unterminated strings,
//! unclosed brackets, bad indentation, empty suites) are reported as syntax errors.

#[derive(Debug, Clone)]
pub struct ScanError {
    pub line: usize,
    pub msg: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokKind {
    Name,
    Str,
    Number,
    Op,
}

#[derive(Debug, Clone)]
pub struct Tok {
    pub kind: TokKind,
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
struct LogicalLine {
    indent: usize,
    line: usize,
    tokens: Vec<Tok>,
}

#[derive(Debug, Clone)]
pub struct ImportEvent {
    pub top: String,
    pub optional: bool,
}

struct Lexer {
    chars: Vec<char>,
    i: usize,
    line: usize,
}

impl Lexer {
    fn new(src: &str) -> Lexer {
        Lexer {
            chars: src.chars().collect(),
            i: 0,
            line: 1,
        }
    }

    fn peek(&self, off: usize) -> Option<char> {
        let j = self.i + off;
        if j < self.chars.len() {
            Some(self.chars[j])
        } else {
            None
        }
    }

    fn advance(&mut self) -> Option<char> {
        if self.i >= self.chars.len() {
            return None;
        }
        let c = self.chars[self.i];
        self.i += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }
}

fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn is_ident_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

fn prefix_at(lex: &Lexer) -> Option<(usize, char)> {
    // returns (prefix_len, quote) when a string literal starts at lex.i
    let c0 = lex.peek(0)?;
    if c0 == '"' || c0 == '\'' {
        return Some((0, c0));
    }
    if !is_ident_start(c0) {
        return None;
    }
    let c1 = lex.peek(1);
    if let Some(q) = c1 {
        if q == '"' || q == '\'' {
            if matches!(c0, 'r' | 'R' | 'u' | 'U' | 'b' | 'B' | 'f' | 'F') {
                return Some((1, q));
            }
            return None;
        }
    }
    if let Some(c2) = lex.peek(2) {
        if c2 == '"' || c2 == '\'' {
            let pair: String = [c0, c1.unwrap()].iter().collect();
            let lower = pair.to_ascii_lowercase();
            if matches!(lower.as_str(), "br" | "rb" | "fr" | "rf") {
                return Some((2, c2));
            }
        }
    }
    None
}

fn scan_string(lex: &mut Lexer, prefix_len: usize, quote: char) -> Result<(), ScanError> {
    let start_line = lex.line;
    let mut prefix = String::new();
    for _ in 0..prefix_len {
        if let Some(c) = lex.advance() {
            prefix.push(c);
        }
    }
    let is_f = prefix.contains('f') || prefix.contains('F');
    let triple =
        lex.peek(0) == Some(quote) && lex.peek(1) == Some(quote) && lex.peek(2) == Some(quote);
    if triple {
        lex.advance();
        lex.advance();
        lex.advance();
    } else {
        lex.advance();
    }
    loop {
        let c = match lex.peek(0) {
            Some(c) => c,
            None => {
                return Err(ScanError {
                    line: start_line,
                    msg: if triple {
                        format!(
                            "unterminated triple-quoted string literal (detected at line {})",
                            start_line
                        )
                    } else {
                        format!(
                            "unterminated string literal (detected at line {})",
                            start_line
                        )
                    },
                })
            }
        };
        if triple {
            if c == quote && lex.peek(1) == Some(quote) && lex.peek(2) == Some(quote) {
                lex.advance();
                lex.advance();
                lex.advance();
                return Ok(());
            }
        } else {
            if c == quote {
                lex.advance();
                return Ok(());
            }
            if c == '\n' {
                return Err(ScanError {
                    line: start_line,
                    msg: format!(
                        "unterminated string literal (detected at line {})",
                        start_line
                    ),
                });
            }
        }
        if c == '\\' {
            lex.advance();
            if lex.peek(0).is_some() {
                lex.advance();
            }
            continue;
        }
        if is_f && c == '{' {
            if lex.peek(1) == Some('{') {
                lex.advance();
                lex.advance();
                continue;
            }
            lex.advance();
            scan_fexpr(lex, triple, start_line)?;
            continue;
        }
        if is_f && c == '}' {
            if lex.peek(1) == Some('}') {
                lex.advance();
                lex.advance();
                continue;
            }
            lex.advance();
            continue;
        }
        lex.advance();
    }
}

fn scan_fexpr(lex: &mut Lexer, triple: bool, start_line: usize) -> Result<(), ScanError> {
    let mut depth: Vec<char> = Vec::new();
    loop {
        let c = match lex.peek(0) {
            Some(c) => c,
            None => {
                return Err(ScanError {
                    line: start_line,
                    msg: format!(
                        "unterminated string literal (detected at line {})",
                        start_line
                    ),
                })
            }
        };
        if c == '\n' && !triple {
            return Err(ScanError {
                line: start_line,
                msg: format!(
                    "unterminated string literal (detected at line {})",
                    start_line
                ),
            });
        }
        if c == '#' && triple && depth.is_empty() {
            // PEP 701 comment inside a multi-line f-string expression
            while let Some(ch) = lex.peek(0) {
                if ch == '\n' {
                    break;
                }
                lex.advance();
            }
            continue;
        }
        if let Some((plen, q)) = prefix_at(lex) {
            scan_string(lex, plen, q)?;
            continue;
        }
        match c {
            '(' | '[' | '{' => {
                depth.push(c);
                lex.advance();
            }
            ')' | ']' | '}' => {
                if depth.is_empty() {
                    if c == '}' {
                        lex.advance();
                        return Ok(());
                    }
                    return Err(ScanError {
                        line: lex.line,
                        msg: format!("unmatched '{}'", c),
                    });
                }
                depth.pop();
                lex.advance();
            }
            _ => {
                lex.advance();
            }
        }
    }
}

fn tokenize(src: &str) -> Result<Vec<LogicalLine>, ScanError> {
    let mut lex = Lexer::new(src);
    let mut lines: Vec<LogicalLine> = Vec::new();
    let mut indents: Vec<usize> = vec![0];
    loop {
        // measure indentation
        let mut indent = 0usize;
        while let Some(c) = lex.peek(0) {
            if c == ' ' {
                indent += 1;
                lex.advance();
            } else if c == '\t' {
                indent = (indent / 8 + 1) * 8;
                lex.advance();
            } else if c == '\x0c' {
                indent = 0;
                lex.advance();
            } else {
                break;
            }
        }
        match lex.peek(0) {
            None => break,
            Some('\n') => {
                lex.advance();
                continue;
            }
            Some('\r') => {
                lex.advance();
                continue;
            }
            Some('#') => {
                while let Some(c) = lex.peek(0) {
                    if c == '\n' {
                        break;
                    }
                    lex.advance();
                }
                if lex.peek(0) == Some('\n') {
                    lex.advance();
                }
                continue;
            }
            _ => {}
        }
        let cur = *indents.last().unwrap();
        if indent > cur {
            indents.push(indent);
        } else if indent < cur {
            while indent < *indents.last().unwrap() {
                indents.pop();
            }
            if indent != *indents.last().unwrap() {
                return Err(ScanError {
                    line: lex.line,
                    msg: "unindent does not match any outer indentation level".to_string(),
                });
            }
        }
        let start_line = lex.line;
        let mut toks: Vec<Tok> = Vec::new();
        let mut brackets: Vec<(char, usize)> = Vec::new();
        loop {
            while let Some(c) = lex.peek(0) {
                if c == ' ' || c == '\t' || c == '\x0c' {
                    lex.advance();
                } else {
                    break;
                }
            }
            let c = match lex.peek(0) {
                Some(c) => c,
                None => {
                    if let Some((b, l)) = brackets.last() {
                        // A stray ':' inside the unclosed bracket (`def f(:`) is a syntax
                        // error before the tokenizer reaches EOF, as in CPython.
                        if toks.iter().any(|t| t.kind == TokKind::Op && t.text == ":") {
                            return Err(ScanError {
                                line: start_line,
                                msg: "invalid syntax".to_string(),
                            });
                        }
                        return Err(ScanError {
                            line: *l,
                            msg: format!("'{}' was never closed", b),
                        });
                    }
                    break;
                }
            };
            if c == '\n' {
                lex.advance();
                if brackets.is_empty() {
                    break;
                }
                continue;
            }
            if c == '\\' {
                if lex.peek(1) == Some('\n') {
                    lex.advance();
                    lex.advance();
                    continue;
                }
                return Err(ScanError {
                    line: lex.line,
                    msg: "unexpected character after line continuation character".to_string(),
                });
            }
            if c == '#' {
                while let Some(ch) = lex.peek(0) {
                    if ch == '\n' {
                        break;
                    }
                    lex.advance();
                }
                continue;
            }
            if c == '"' || c == '\'' {
                let line = lex.line;
                scan_string(&mut lex, 0, c)?;
                toks.push(Tok {
                    kind: TokKind::Str,
                    text: String::new(),
                    line,
                });
                continue;
            }
            if is_ident_start(c) {
                if let Some((plen, q)) = prefix_at(&lex) {
                    let line = lex.line;
                    scan_string(&mut lex, plen, q)?;
                    toks.push(Tok {
                        kind: TokKind::Str,
                        text: String::new(),
                        line,
                    });
                    continue;
                }
                let start = lex.i;
                let line = lex.line;
                while let Some(ch) = lex.peek(0) {
                    if is_ident_char(ch) {
                        lex.advance();
                    } else {
                        break;
                    }
                }
                let text: String = lex.chars[start..lex.i].iter().collect();
                toks.push(Tok {
                    kind: TokKind::Name,
                    text,
                    line,
                });
                continue;
            }
            if c.is_ascii_digit()
                || (c == '.' && lex.peek(1).map(|n| n.is_ascii_digit()).unwrap_or(false))
            {
                let line = lex.line;
                while let Some(ch) = lex.peek(0) {
                    if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' {
                        lex.advance();
                    } else {
                        break;
                    }
                }
                toks.push(Tok {
                    kind: TokKind::Number,
                    text: String::new(),
                    line,
                });
                continue;
            }
            let line = lex.line;
            match c {
                '(' | '[' | '{' => {
                    brackets.push((c, line));
                    lex.advance();
                    toks.push(Tok {
                        kind: TokKind::Op,
                        text: c.to_string(),
                        line,
                    });
                }
                ')' | ']' | '}' => {
                    let expected = match c {
                        ')' => '(',
                        ']' => '[',
                        _ => '{',
                    };
                    match brackets.pop() {
                        Some((b, _)) if b == expected => {
                            lex.advance();
                            toks.push(Tok {
                                kind: TokKind::Op,
                                text: c.to_string(),
                                line,
                            });
                        }
                        _ => {
                            return Err(ScanError {
                                line,
                                msg: format!("unmatched '{}'", c),
                            })
                        }
                    }
                }
                _ => {
                    lex.advance();
                    toks.push(Tok {
                        kind: TokKind::Op,
                        text: c.to_string(),
                        line,
                    });
                }
            }
        }
        if !toks.is_empty() {
            lines.push(LogicalLine {
                indent,
                line: start_line,
                tokens: toks,
            });
        }
    }
    Ok(lines)
}

fn is_name(tok: &Tok, word: &str) -> bool {
    tok.kind == TokKind::Name && tok.text == word
}

fn is_op(tok: &Tok, op: &str) -> bool {
    tok.kind == TokKind::Op && tok.text == op
}

/// Index of the first top-level ':' (bracket depth 0) in the tokens, if any.
fn top_colon(tokens: &[Tok]) -> Option<usize> {
    let mut depth = 0i32;
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.kind == TokKind::Op {
            match tok.text.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                ":" if depth == 0 => return Some(idx),
                _ => {}
            }
        }
    }
    None
}

fn first_keyword(tokens: &[Tok]) -> Option<&str> {
    let mut idx = 0;
    if let Some(t) = tokens.first() {
        if is_name(t, "async") {
            idx = 1;
        } else {
            return Some(t.text.as_str());
        }
    }
    tokens
        .get(idx)
        .filter(|t| t.kind == TokKind::Name)
        .map(|t| t.text.as_str())
}

fn is_compound(tokens: &[Tok]) -> bool {
    let kw = match first_keyword(tokens) {
        Some(k) => k,
        None => return false,
    };
    if !matches!(
        kw,
        "if" | "elif"
            | "else"
            | "for"
            | "while"
            | "with"
            | "def"
            | "class"
            | "match"
            | "case"
            | "try"
            | "except"
            | "finally"
    ) {
        return false;
    }
    top_colon(tokens).is_some()
}

fn except_catches(tokens: &[Tok]) -> bool {
    // tokens start with Name "except"
    let colon = match top_colon(tokens) {
        Some(c) => c,
        None => return false,
    };
    if colon == 1 {
        return true; // bare except:
    }
    let mut expect_element = true;
    for tok in &tokens[1..colon] {
        if tok.kind == TokKind::Op {
            match tok.text.as_str() {
                "(" | "[" | "{" | ")" | "]" | "}" => {
                    continue;
                }
                "," => {
                    expect_element = true;
                    continue;
                }
                "." => {
                    expect_element = false;
                    continue;
                }
                _ => {
                    expect_element = false;
                    continue;
                }
            }
        }
        if tok.kind == TokKind::Name {
            if tok.text == "as" {
                break;
            }
            if expect_element
                && matches!(
                    tok.text.as_str(),
                    "ImportError" | "ModuleNotFoundError" | "Exception" | "BaseException"
                )
            {
                return true;
            }
            expect_element = false;
        } else {
            expect_element = false;
        }
    }
    false
}

fn record_import_segment(segment: &[Tok], optional: bool, out: &mut Vec<ImportEvent>) {
    let first = match segment.first() {
        Some(t) => t,
        None => return,
    };
    if is_name(first, "import") {
        // import a.b as c, d
        let mut idx = 1;
        while idx < segment.len() {
            if segment[idx].kind != TokKind::Name {
                // e.g. stray comma; advance to next comma
                while idx < segment.len() && !is_op(&segment[idx], ",") {
                    idx += 1;
                }
                idx += 1;
                continue;
            }
            out.push(ImportEvent {
                top: segment[idx].text.clone(),
                optional,
            });
            idx += 1;
            // dotted continuation
            while idx + 1 < segment.len()
                && is_op(&segment[idx], ".")
                && segment[idx + 1].kind == TokKind::Name
            {
                idx += 2;
            }
            if idx < segment.len() && is_name(&segment[idx], "as") {
                idx += 2;
            }
            if idx < segment.len() && is_op(&segment[idx], ",") {
                idx += 1;
                continue;
            }
            if idx < segment.len() && segment[idx].kind == TokKind::Name {
                // missing comma: keep going to be forgiving
                continue;
            }
            break;
        }
    } else if is_name(first, "from") {
        let mut idx = 1;
        let mut dots = 0;
        while idx < segment.len() && is_op(&segment[idx], ".") {
            dots += 1;
            idx += 1;
        }
        if dots > 0 || idx >= segment.len() || segment[idx].kind != TokKind::Name {
            return;
        }
        let top = segment[idx].text.clone();
        out.push(ImportEvent { top, optional });
    }
}

fn scan_statement_tokens(tokens: &[Tok], optional: bool, out: &mut Vec<ImportEvent>) {
    if tokens.is_empty() {
        return;
    }
    // Split a simple-statement list on top-level ';'
    let mut depth = 0i32;
    let mut start = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.kind == TokKind::Op {
            match tok.text.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                ";" if depth == 0 => {
                    record_import_segment(&tokens[start..idx], optional, out);
                    start = idx + 1;
                }
                _ => {}
            }
        }
    }
    record_import_segment(&tokens[start..], optional, out);
}

fn walk_block(
    lines: &[LogicalLine],
    i: &mut usize,
    base: usize,
    optional: bool,
    out: &mut Vec<ImportEvent>,
) -> Result<(), ScanError> {
    while *i < lines.len() {
        let line = &lines[*i];
        if line.indent < base {
            break;
        }
        if line.indent > base {
            *i += 1;
            continue;
        }
        let tokens = &line.tokens;
        let kw = first_keyword(tokens);
        if kw == Some("try") && is_compound(tokens) {
            let colon = top_colon(tokens).unwrap();
            let has_inline_body = colon + 1 < tokens.len();
            *i += 1;
            let body_start = *i;
            let mut body_end = body_start;
            while body_end < lines.len() && lines[body_end].indent > base {
                body_end += 1;
            }
            if body_start == body_end && !has_inline_body {
                return Err(ScanError {
                    line: line.line,
                    msg: format!(
                        "expected an indented block after 'try' statement on line {}",
                        line.line
                    ),
                });
            }
            // collect except / else / finally clauses at the same indent
            let mut handlers: Vec<(usize, usize, usize, bool)> = Vec::new();
            let mut others: Vec<(usize, usize, usize)> = Vec::new();
            let mut k = body_end;
            while k < lines.len() && lines[k].indent == base {
                let t = &lines[k].tokens;
                let clause_kw = first_keyword(t);
                if clause_kw == Some("except") && is_compound(t) {
                    let catches = except_catches(t);
                    let bstart = k + 1;
                    let mut bend = bstart;
                    while bend < lines.len() && lines[bend].indent > base {
                        bend += 1;
                    }
                    let hdr_colon = top_colon(t).unwrap();
                    if bstart == bend && hdr_colon + 1 >= t.len() {
                        return Err(ScanError {
                            line: lines[k].line,
                            msg: format!(
                                "expected an indented block after 'except' statement on line {}",
                                lines[k].line
                            ),
                        });
                    }
                    handlers.push((k, bstart, bend, catches));
                    k = bend;
                } else if (clause_kw == Some("else") || clause_kw == Some("finally"))
                    && is_compound(t)
                {
                    let bstart = k + 1;
                    let mut bend = bstart;
                    while bend < lines.len() && lines[bend].indent > base {
                        bend += 1;
                    }
                    let hdr_colon = top_colon(t).unwrap();
                    if bstart == bend && hdr_colon + 1 >= t.len() {
                        return Err(ScanError {
                            line: lines[k].line,
                            msg: format!(
                                "expected an indented block after '{}' statement on line {}",
                                clause_kw.unwrap(),
                                lines[k].line
                            ),
                        });
                    }
                    others.push((k, bstart, bend));
                    k = bend;
                } else {
                    break;
                }
            }
            if handlers.is_empty() && others.is_empty() {
                let err_line = if k < lines.len() {
                    lines[k].line
                } else if body_end > body_start {
                    lines[body_end - 1].line
                } else {
                    line.line
                };
                return Err(ScanError {
                    line: err_line,
                    msg: "expected 'except' or 'finally' block".to_string(),
                });
            }
            let try_optional = handlers.iter().any(|h| h.3);
            if body_end > body_start {
                let bin = lines[body_start].indent;
                let mut bi = body_start;
                walk_block(lines, &mut bi, bin, optional || try_optional, out)?;
            }
            if has_inline_body {
                scan_statement_tokens(&tokens[colon + 1..], optional || try_optional, out);
            }
            for (hdr, bstart, bend, _) in &handlers {
                // Like v0.1.0's ast visitor, handler bodies are visited while the try is
                // still marked optional.
                let handler_optional = optional || try_optional;
                if *bend > *bstart {
                    let hin = lines[*bstart].indent;
                    let mut hi = *bstart;
                    walk_block(lines, &mut hi, hin, handler_optional, out)?;
                } else {
                    let t = &lines[*hdr].tokens;
                    let colon = top_colon(t).unwrap();
                    scan_statement_tokens(&t[colon + 1..], handler_optional, out);
                }
            }
            for (hdr, bstart, bend) in &others {
                if *bend > *bstart {
                    let hin = lines[*bstart].indent;
                    let mut hi = *bstart;
                    walk_block(lines, &mut hi, hin, optional, out)?;
                } else {
                    let t = &lines[*hdr].tokens;
                    let colon = top_colon(t).unwrap();
                    scan_statement_tokens(&t[colon + 1..], optional, out);
                }
            }
            *i = k;
            continue;
        }
        if is_compound(tokens) {
            let colon = top_colon(tokens).unwrap();
            // compound header keyword check (other than else/elif/except/finally handled above)
            if colon + 1 < tokens.len() {
                scan_statement_tokens(&tokens[colon + 1..], optional, out);
            }
            *i += 1;
            if *i < lines.len() && lines[*i].indent > base {
                let bin = lines[*i].indent;
                let mut bi = *i;
                walk_block(lines, &mut bi, bin, optional, out)?;
                *i = bi;
            } else {
                // a compound statement must have an indented suite unless it had an inline body
                if colon + 1 >= tokens.len() {
                    return Err(ScanError {
                        line: line.line,
                        msg: format!(
                            "expected an indented block after '{}' statement on line {}",
                            kw.unwrap_or("compound"),
                            line.line
                        ),
                    });
                }
            }
            continue;
        }
        scan_statement_tokens(tokens, optional, out);
        *i += 1;
    }
    Ok(())
}

/// Scan Python source text and return every recorded import in source order.
pub fn scan_source(src: &str) -> Result<Vec<ImportEvent>, ScanError> {
    let lines = tokenize(src)?;
    let mut events = Vec::new();
    let mut idx = 0usize;
    walk_block(&lines, &mut idx, 0, false, &mut events)?;
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tops(src: &str) -> Vec<(String, bool)> {
        scan_source(src)
            .unwrap()
            .into_iter()
            .map(|e| (e.top, e.optional))
            .collect()
    }

    #[test]
    fn records_imports_and_optional_try() {
        let src = "import os\nfrom __future__ import annotations\nimport requests\nfrom yaml import safe_load\nfrom . import cli\nfrom .cli import x\nimport a.b.c\ntry:\n    import ujson\nexcept ImportError:\n    import json\ntry:\n    import httpx\nexcept Exception as exc:\n    httpx = None\n";
        let events = tops(src);
        let plain: Vec<&str> = events
            .iter()
            .filter(|e| !e.1)
            .map(|e| e.0.as_str())
            .collect();
        let opt: Vec<&str> = events
            .iter()
            .filter(|e| e.1)
            .map(|e| e.0.as_str())
            .collect();
        assert_eq!(plain, vec!["os", "__future__", "requests", "yaml", "a"]);
        assert_eq!(opt, vec!["ujson", "json", "httpx"]);
    }

    #[test]
    fn bare_except_is_optional() {
        let events = tops("try:\n    import optional_pkg\nexcept:\n    optional_pkg = None\n");
        assert_eq!(events, vec![("optional_pkg".to_string(), true)]);
    }

    #[test]
    fn syntax_errors_are_reported() {
        let err = scan_source("def oops(:\n").unwrap_err();
        assert_eq!(err.line, 1);
        let err = scan_source("x = 'unterminated\n").unwrap_err();
        assert!(err.msg.contains("unterminated string literal"));
        let err = scan_source("try:\nimport x\n").unwrap_err();
        assert!(
            err.msg.contains("expected an indented block"),
            "{}",
            err.msg
        );
        let err = scan_source("try:\n    import x\n").unwrap_err();
        assert!(
            err.msg.contains("expected 'except' or 'finally' block"),
            "{}",
            err.msg
        );
    }

    #[test]
    fn strings_and_comments_do_not_produce_imports() {
        let src = "s = \"import fake\"\n# import commented\nf = f\"{x} import y\"\n'''\nimport fake2\n'''\nimport real\n";
        let events = tops(src);
        assert_eq!(events, vec![("real".to_string(), false)]);
    }

    #[test]
    fn nested_try_and_multiline_import() {
        let src = "try:\n    from pkg.sub import (\n        a,\n        b,\n    )\nexcept (ImportError, ValueError):\n    pass\nimport os; import sys\n";
        let events = tops(src);
        assert_eq!(events[0], ("pkg".to_string(), true));
        assert_eq!(events[1], ("os".to_string(), false));
        assert_eq!(events[2], ("sys".to_string(), false));
    }

    #[test]
    fn fstring_with_nested_quotes_and_braces() {
        let src = "d = {'key': 1}\ns = f\"{d[\"key\"]} {d['key']:>4}\"\nimport after\n";
        let events = tops(src);
        assert_eq!(events, vec![("after".to_string(), false)]);
    }
}
