//! Load a target project directory: pyproject.toml, its tool config and small file helpers.

use crate::fsutil;
use crate::json::JsonValue;
use crate::pytext::{join_display, normalise_path, py_splitlines};
use crate::toml::{self, TomlError};
use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TomlParseError {
    pub message: String,
    pub line: Option<usize>,
    pub col: Option<usize>,
}

impl TomlParseError {
    pub fn new(
        message: impl Into<String>,
        line: Option<usize>,
        col: Option<usize>,
    ) -> TomlParseError {
        TomlParseError {
            message: message.into(),
            line,
            col,
        }
    }
}

impl std::fmt::Display for TomlParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)?;
        match (self.line, self.col) {
            (Some(line), Some(col)) => write!(f, " (at line {}, column {})", line, col),
            (Some(line), None) => write!(f, " (at line {})", line),
            _ => Ok(()),
        }
    }
}

impl From<TomlError> for TomlParseError {
    fn from(err: TomlError) -> TomlParseError {
        TomlParseError::new(err.message, err.line, err.col)
    }
}

#[derive(Debug, Clone, Default)]
pub struct DoctorConfig {
    pub disable: Vec<String>,
    pub unused_ignore: Vec<String>,
    pub undeclared_ignore: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub target: String,
    pub display: String,
    pub pyproject_path: Option<String>,
    pub pyproject_text: String,
    pub pyproject: Option<JsonValue>,
    pub parse_error: Option<TomlParseError>,
    pub config: DoctorConfig,
    pub toml_parser: &'static str,
}

impl Project {
    pub fn has_pyproject(&self) -> bool {
        self.pyproject_path.is_some()
    }

    pub fn read_text(&self, relative: &str) -> Option<String> {
        let path = join_display(&self.target, relative);
        fsutil::read_text_sig(&path).ok()
    }
}

/// Return the 1-based line number of the first line (at/after `start`) matching `pattern`.
pub fn find_line(text: &str, pattern: &str, start: usize) -> Option<usize> {
    if text.is_empty() || pattern.is_empty() {
        return None;
    }
    let regex = Regex::new(pattern).ok()?;
    for (idx, line) in py_splitlines(text).into_iter().enumerate() {
        let number = idx + 1;
        if number < start {
            continue;
        }
        if regex.is_match(line) {
            return Some(number);
        }
    }
    None
}

pub fn find_line_from(text: &str, pattern: &str) -> Option<usize> {
    find_line(text, pattern, 1)
}

fn load_config(pyproject: Option<&JsonValue>) -> DoctorConfig {
    let empty = DoctorConfig::default();
    let pyproject = match pyproject {
        Some(JsonValue::Object(_)) => pyproject.unwrap(),
        _ => return empty,
    };
    let tool = match pyproject.get("tool") {
        Some(JsonValue::Object(_)) => pyproject.get("tool").unwrap(),
        _ => return empty,
    };
    let raw = match tool.get("pyproject-doctor") {
        None => return empty,
        Some(v) => v,
    };
    let entries = match raw {
        JsonValue::Object(entries) => entries,
        _ => {
            return DoctorConfig {
                warnings: vec![
                    "[tool.pyproject-doctor] is not a table - config ignored".to_string()
                ],
                ..DoctorConfig::default()
            }
        }
    };
    let mut config = DoctorConfig::default();
    let mut warnings: Vec<String> = Vec::new();
    let known = ["disable", "unused-ignore", "undeclared-ignore"];
    for (key, _) in entries {
        if !known.contains(&key.as_str()) {
            warnings.push(format!(
                "[tool.pyproject-doctor] ignores unknown key '{key}'"
            ));
        }
    }
    for key in known {
        let value = match raw.get(key) {
            None => continue,
            Some(v) => v,
        };
        let list = match value {
            JsonValue::Array(items) => items,
            _ => {
                warnings.push(format!(
                    "[tool.pyproject-doctor].{key} must be a list of strings - ignored"
                ));
                continue;
            }
        };
        if list.iter().any(|item| !matches!(item, JsonValue::Str(_))) {
            warnings.push(format!(
                "[tool.pyproject-doctor].{key} must be a list of strings - ignored"
            ));
            continue;
        }
        let values: Vec<String> = list
            .iter()
            .map(|item| item.as_str().unwrap().to_string())
            .collect();
        match key {
            "disable" => config.disable = values,
            "unused-ignore" => config.unused_ignore = values,
            _ => config.undeclared_ignore = values,
        }
    }
    config.warnings = warnings;
    config
}

/// Inspect `path_arg` (a directory) and read its pyproject.toml if present.
pub fn load_project(path_arg: &str) -> Result<Project, String> {
    let target = normalise_path(path_arg);
    if !fsutil::exists(&target) {
        return Err(format!("target path does not exist: {path_arg}"));
    }
    if !fsutil::is_dir(&target) {
        return Err(format!(
            "target must be a directory, not a file: {path_arg}"
        ));
    }
    let display = target.clone();
    let pyproject_path = join_display(&target, "pyproject.toml");
    let mut text = String::new();
    let mut data: Option<JsonValue> = None;
    let mut parse_error: Option<TomlParseError> = None;
    let has_file = fsutil::is_file(&pyproject_path);
    if has_file {
        match fsutil::read_text_sig(&pyproject_path) {
            Ok(read) => {
                text = read;
                match toml::loads(&text) {
                    Ok(parsed) => {
                        if matches!(parsed, JsonValue::Object(_)) {
                            data = Some(parsed);
                        }
                    }
                    Err(err) => parse_error = Some(TomlParseError::from(err)),
                }
            }
            Err(kind) => {
                parse_error = Some(TomlParseError::new(
                    format!("cannot read pyproject.toml: {}", kind.class_name()),
                    None,
                    None,
                ));
                text = String::new();
            }
        }
    }
    let config = load_config(data.as_ref());
    Ok(Project {
        target,
        display,
        pyproject_path: if has_file { Some(pyproject_path) } else { None },
        pyproject_text: text,
        pyproject: data,
        parse_error,
        config,
        toml_parser: "toml-lite",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_line_matches_lines() {
        let text = "[build-system]\nrequires = []\n\n[project]\nname = \"x\"\n";
        assert_eq!(find_line_from(text, r"^\s*\[project\]"), Some(4));
        assert_eq!(find_line_from(text, r"^\s*requires\s*="), Some(2));
        assert_eq!(find_line_from(text, r"[unclosed"), None);
        assert_eq!(find_line(text, r"version", 5), None);
        assert_eq!(find_line(text, r"name", 5), Some(5));
    }
}
