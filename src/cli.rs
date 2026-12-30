//! Command-line interface: `pyproject-doctor check|rules|version`.
//!
//! Argparse-compatible behaviour: same options, verbatim help texts, error messages and
//! exit codes as v0.1.0. Long options must be spelled out in full (argparse's
//! unambiguous-prefix abbreviation is not supported).

use crate::checks::run_checks;
use crate::helptext::{
    CHECK_HELP, CHECK_USAGE, RULES_HELP, RULES_USAGE, TOP_HELP, TOP_USAGE, VERSION_HELP,
};
use crate::project::load_project;
use crate::pytext::os_error_message;
use crate::render::{
    filter_rules, render_json, render_markdown, render_rules_json, render_rules_markdown,
    render_rules_text, render_text,
};
use crate::{TOOL_NAME, VERSION};
use std::io::Write;

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAIL: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

fn stdout_write(text: &str) {
    let mut out = std::io::stdout();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

fn stderr_write(text: &str) {
    let mut err = std::io::stderr();
    let _ = err.write_all(text.as_bytes());
    let _ = err.flush();
}

fn top_error(message: &str) -> i32 {
    stderr_write(&format!("{TOP_USAGE}{TOOL_NAME}: error: {message}\n"));
    EXIT_USAGE
}

fn sub_error(usage: &str, prog: &str, message: &str) -> i32 {
    stderr_write(&format!("{usage}{prog}: error: {message}\n"));
    EXIT_USAGE
}

fn is_negative_number(tok: &str) -> bool {
    let Some(body) = tok.strip_prefix('-') else {
        return false;
    };
    if !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if let Some((int_part, frac)) = body.split_once('.') {
        return int_part.bytes().all(|b| b.is_ascii_digit())
            && !frac.is_empty()
            && frac.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn is_option_like(tok: &str) -> bool {
    tok.starts_with('-') && tok != "-" && !is_negative_number(tok)
}

fn take_value(
    args: &[String],
    i: &mut usize,
    inline: Option<String>,
    display: &str,
) -> Result<String, String> {
    if let Some(v) = inline {
        return Ok(v);
    }
    if *i + 1 >= args.len() {
        return Err(format!("argument {display}: expected one argument"));
    }
    let next = &args[*i + 1];
    if is_option_like(next) {
        return Err(format!("argument {display}: expected one argument"));
    }
    *i += 1;
    Ok(next.clone())
}

fn check_choice(value: &str, display: &str, choices: &str, allowed: &[&str]) -> Result<(), String> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(format!(
            "argument {display}: invalid choice: '{value}' (choose from {choices})"
        ))
    }
}

struct CheckArgs {
    path: String,
    fmt: String,
    fail_on: String,
    output: Option<String>,
    disable: Vec<String>,
}

struct RulesArgs {
    fmt: String,
    severity: Option<String>,
}

fn parse_check(sub: &[String], extras: &mut Vec<String>) -> Result<Option<CheckArgs>, i32> {
    let prog = format!("{TOOL_NAME} check");
    let mut path: Option<String> = None;
    let mut fmt = "text".to_string();
    let mut fail_on = "medium".to_string();
    let mut output: Option<String> = None;
    let mut disable: Vec<String> = Vec::new();
    let mut after_ddash = false;
    let mut i = 0usize;
    while i < sub.len() {
        let tok = &sub[i];
        if !after_ddash {
            if tok == "--" {
                after_ddash = true;
                i += 1;
                continue;
            }
            if tok == "-h" || tok == "--help" {
                stdout_write(CHECK_HELP);
                return Ok(None);
            }
            let (name, inline) = if tok.starts_with("--") {
                match tok.split_once('=') {
                    Some((n, v)) => (n.to_string(), Some(v.to_string())),
                    None => (tok.clone(), None),
                }
            } else if tok == "-o" {
                ("-o".to_string(), None)
            } else if let Some(rest) = tok.strip_prefix("-o") {
                ("-o".to_string(), Some(rest.to_string()))
            } else {
                (tok.clone(), None)
            };
            match name.as_str() {
                "--format" => {
                    let value = match take_value(sub, &mut i, inline, "--format") {
                        Ok(v) => v,
                        Err(msg) => return Err(sub_error(CHECK_USAGE, &prog, &msg)),
                    };
                    if let Err(msg) = check_choice(
                        &value,
                        "--format",
                        "text, json, markdown",
                        &["text", "json", "markdown"],
                    ) {
                        return Err(sub_error(CHECK_USAGE, &prog, &msg));
                    }
                    fmt = value;
                    i += 1;
                    continue;
                }
                "--fail-on" => {
                    let value = match take_value(sub, &mut i, inline, "--fail-on") {
                        Ok(v) => v,
                        Err(msg) => return Err(sub_error(CHECK_USAGE, &prog, &msg)),
                    };
                    if let Err(msg) = check_choice(
                        &value,
                        "--fail-on",
                        "high, medium, low",
                        &["high", "medium", "low"],
                    ) {
                        return Err(sub_error(CHECK_USAGE, &prog, &msg));
                    }
                    fail_on = value;
                    i += 1;
                    continue;
                }
                "--output" | "-o" => {
                    let value = match take_value(sub, &mut i, inline, "-o/--output") {
                        Ok(v) => v,
                        Err(msg) => return Err(sub_error(CHECK_USAGE, &prog, &msg)),
                    };
                    output = Some(value);
                    i += 1;
                    continue;
                }
                "--disable" => {
                    let value = match take_value(sub, &mut i, inline, "--disable") {
                        Ok(v) => v,
                        Err(msg) => return Err(sub_error(CHECK_USAGE, &prog, &msg)),
                    };
                    disable.push(value);
                    i += 1;
                    continue;
                }
                _ => {}
            }
            if is_option_like(tok) {
                extras.push(tok.clone());
                i += 1;
                continue;
            }
        }
        if path.is_none() {
            path = Some(tok.clone());
        } else {
            extras.push(tok.clone());
        }
        i += 1;
    }
    Ok(Some(CheckArgs {
        path: path.unwrap_or_else(|| ".".to_string()),
        fmt,
        fail_on,
        output,
        disable,
    }))
}

fn parse_rules(sub: &[String], extras: &mut Vec<String>) -> Result<Option<RulesArgs>, i32> {
    let prog = format!("{TOOL_NAME} rules");
    let mut fmt = "text".to_string();
    let mut severity: Option<String> = None;
    let mut after_ddash = false;
    let mut i = 0usize;
    while i < sub.len() {
        let tok = &sub[i];
        if !after_ddash {
            if tok == "--" {
                after_ddash = true;
                i += 1;
                continue;
            }
            if tok == "-h" || tok == "--help" {
                stdout_write(RULES_HELP);
                return Ok(None);
            }
            let (name, inline) = if tok.starts_with("--") {
                match tok.split_once('=') {
                    Some((n, v)) => (n.to_string(), Some(v.to_string())),
                    None => (tok.clone(), None),
                }
            } else {
                (tok.clone(), None)
            };
            match name.as_str() {
                "--format" => {
                    let value = match take_value(sub, &mut i, inline, "--format") {
                        Ok(v) => v,
                        Err(msg) => return Err(sub_error(RULES_USAGE, &prog, &msg)),
                    };
                    if let Err(msg) = check_choice(
                        &value,
                        "--format",
                        "text, json, markdown",
                        &["text", "json", "markdown"],
                    ) {
                        return Err(sub_error(RULES_USAGE, &prog, &msg));
                    }
                    fmt = value;
                    i += 1;
                    continue;
                }
                "--severity" => {
                    let value = match take_value(sub, &mut i, inline, "--severity") {
                        Ok(v) => v,
                        Err(msg) => return Err(sub_error(RULES_USAGE, &prog, &msg)),
                    };
                    if let Err(msg) = check_choice(
                        &value,
                        "--severity",
                        "high, medium, low",
                        &["high", "medium", "low"],
                    ) {
                        return Err(sub_error(RULES_USAGE, &prog, &msg));
                    }
                    severity = Some(value);
                    i += 1;
                    continue;
                }
                _ => {}
            }
            if is_option_like(tok) {
                extras.push(tok.clone());
                i += 1;
                continue;
            }
        }
        extras.push(tok.clone());
        i += 1;
    }
    Ok(Some(RulesArgs { fmt, severity }))
}

fn parse_version(sub: &[String], extras: &mut Vec<String>) -> Result<bool, i32> {
    for tok in sub {
        if tok == "-h" || tok == "--help" {
            stdout_write(VERSION_HELP);
            return Ok(false);
        }
        extras.push(tok.clone());
    }
    Ok(true)
}

fn write_output(text: &str, output: Option<&str>, fmt: &str) -> Option<i32> {
    match output {
        Some(path) => match std::fs::write(path, text.as_bytes()) {
            Ok(_) => {
                stderr_write(&format!("wrote {fmt} report to {path}\n"));
                None
            }
            Err(exc) => {
                stderr_write(&format!(
                    "{TOOL_NAME}: error: cannot write {path}: {}\n",
                    os_error_message(&exc, path)
                ));
                Some(EXIT_USAGE)
            }
        },
        None => {
            stdout_write(text);
            None
        }
    }
}

fn cmd_check(args: CheckArgs) -> i32 {
    let project = match load_project(&args.path) {
        Ok(project) => project,
        Err(message) => {
            stderr_write(&format!("{TOOL_NAME}: error: {message}\n"));
            return EXIT_USAGE;
        }
    };
    let extra_disable: Vec<String> = args
        .disable
        .iter()
        .filter(|t| !t.is_empty())
        .cloned()
        .collect();
    let result = run_checks(project.clone(), &extra_disable, &args.fail_on);
    let rendered = match args.fmt.as_str() {
        "json" => render_json(&result, &project.display),
        "markdown" => render_markdown(&result, &project.display),
        _ => render_text(&result, &project.display),
    };
    if let Some(code) = write_output(&rendered, args.output.as_deref(), &args.fmt) {
        return code;
    }
    if result.status == "FAIL" {
        EXIT_FAIL
    } else {
        EXIT_OK
    }
}

fn cmd_rules(args: RulesArgs) -> i32 {
    let rules = filter_rules(args.severity.as_deref());
    let text = match args.fmt.as_str() {
        "json" => render_rules_json(&rules),
        "markdown" => render_rules_markdown(&rules),
        _ => render_rules_text(&rules),
    };
    stdout_write(&text);
    EXIT_OK
}

pub fn run(args: &[String]) -> i32 {
    let mut idx = 0usize;
    let mut pending: Vec<String> = Vec::new();
    while idx < args.len() {
        let tok = &args[idx];
        if tok == "-h" || tok == "--help" {
            stdout_write(TOP_HELP);
            return EXIT_OK;
        }
        if tok == "--version" {
            stdout_write(&format!("{TOOL_NAME} {VERSION}\n"));
            return EXIT_OK;
        }
        if tok == "--" {
            idx += 1;
            break;
        }
        if is_option_like(tok) {
            pending.push(tok.clone());
            idx += 1;
            continue;
        }
        break;
    }
    if idx >= args.len() {
        return top_error("the following arguments are required: COMMAND");
    }
    let command = args[idx].clone();
    let sub: Vec<String> = args[idx + 1..].to_vec();
    if !matches!(command.as_str(), "check" | "rules" | "version") {
        return top_error(&format!(
            "argument COMMAND: invalid choice: '{command}' (choose from check, rules, version)"
        ));
    }
    let mut extras = pending;
    match command.as_str() {
        "check" => match parse_check(&sub, &mut extras) {
            Err(code) => code,
            Ok(None) => EXIT_OK,
            Ok(Some(parsed)) => {
                if !extras.is_empty() {
                    return top_error(&format!("unrecognized arguments: {}", extras.join(" ")));
                }
                cmd_check(parsed)
            }
        },
        "rules" => match parse_rules(&sub, &mut extras) {
            Err(code) => code,
            Ok(None) => EXIT_OK,
            Ok(Some(parsed)) => {
                if !extras.is_empty() {
                    return top_error(&format!("unrecognized arguments: {}", extras.join(" ")));
                }
                cmd_rules(parsed)
            }
        },
        _ => match parse_version(&sub, &mut extras) {
            Err(code) => code,
            Ok(false) => EXIT_OK,
            Ok(true) => {
                if !extras.is_empty() {
                    return top_error(&format!("unrecognized arguments: {}", extras.join(" ")));
                }
                stdout_write(&format!("{TOOL_NAME} {VERSION}\n"));
                EXIT_OK
            }
        },
    }
}
