//! Tolerant PEP 508 requirement string parsing (names, extras, specifiers, markers, URLs).

use crate::json::JsonValue;
use crate::pytext::{is_py_space, py_lower, py_repr_str, py_strip, py_type_name};
use crate::specifiers::parse_specifier;
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementError(pub String);

impl std::fmt::Display for RequirementError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub raw: String,
    pub name: String,
    pub key: String,
    pub extras: Vec<String>,
    pub specifier: String,
    pub marker: Option<String>,
    pub url: Option<String>,
}

impl Requirement {
    pub fn has_constraint(&self) -> bool {
        !py_strip(&self.specifier).is_empty() || self.url.is_some()
    }
}

fn re_name() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?").unwrap())
}

fn re_extra() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?$").unwrap())
}

/// PEP 503 normalization: lowercase, runs of `-_.` collapsed to `-`.
pub fn normalize_name(name: &str) -> String {
    let stripped = py_strip(name);
    let mut out = String::with_capacity(stripped.len());
    let mut in_sep = false;
    for ch in stripped.chars() {
        if ch == '-' || ch == '_' || ch == '.' {
            if !in_sep {
                out.push('-');
                in_sep = true;
            }
        } else {
            out.push(ch);
            in_sep = false;
        }
    }
    py_lower(&out)
}

/// Parse `"requests[security]>=2.31,<3; python_version >= '3.10'"`.
///
/// Direct references (`name @ https://...`) are accepted as well.
pub fn parse_requirement_value(raw: &JsonValue) -> Result<Requirement, RequirementError> {
    match raw {
        JsonValue::Str(text) => parse_requirement(text),
        other => Err(RequirementError(format!(
            "requirement must be a string, got {}",
            py_type_name(other)
        ))),
    }
}

pub fn parse_requirement(raw: &str) -> Result<Requirement, RequirementError> {
    let text0 = py_strip(raw);
    if text0.is_empty() {
        return Err(RequirementError("empty requirement string".to_string()));
    }
    let mut text: String = text0.to_string();
    let mut marker: Option<String> = None;
    if let Some((head, marker_text)) = text.clone().split_once(';') {
        text = py_strip(head).to_string();
        let marker_value = py_strip(marker_text).to_string();
        if marker_value.is_empty() {
            return Err(RequirementError(format!(
                "invalid requirement {}: empty environment marker",
                py_repr_str(raw)
            )));
        }
        if text.is_empty() {
            return Err(RequirementError(format!(
                "invalid requirement {}: missing package name",
                py_repr_str(raw)
            )));
        }
        marker = Some(marker_value);
    }

    let caps = match re_name().captures(&text) {
        Some(c) => c,
        None => {
            return Err(RequirementError(format!(
                "invalid requirement {}: expected a package name",
                py_repr_str(raw)
            )))
        }
    };
    let whole = caps.get(0).unwrap();
    let name = whole.as_str().to_string();
    let rest: String = text[whole.end()..]
        .trim_start_matches(is_py_space)
        .to_string();
    let mut rest = rest;

    let mut extras: Vec<String> = Vec::new();
    if rest.starts_with('[') {
        let close = match rest.find(']') {
            Some(idx) => idx,
            None => {
                return Err(RequirementError(format!(
                    "invalid requirement {}: unclosed '[' in extras",
                    py_repr_str(raw)
                )))
            }
        };
        let extras_text = py_strip(&rest[1..close]).to_string();
        rest = py_strip(&rest[close + 1..]).to_string();
        if !extras_text.is_empty() {
            let items: Vec<String> = extras_text
                .split(',')
                .map(|i| py_strip(i).to_string())
                .collect();
            if items.is_empty()
                || items
                    .iter()
                    .any(|i| i.is_empty() || !re_extra().is_match(i))
            {
                return Err(RequirementError(format!(
                    "invalid requirement {}: malformed extras",
                    py_repr_str(raw)
                )));
            }
            extras = items;
        }
    }

    let mut url: Option<String> = None;
    let mut specifier = String::new();
    if let Some(stripped) = rest.strip_prefix('@') {
        let value = py_strip(stripped).to_string();
        if value.is_empty() || value.chars().any(is_py_space) {
            return Err(RequirementError(format!(
                "invalid requirement {}: malformed URL",
                py_repr_str(raw)
            )));
        }
        url = Some(value);
    } else if rest.starts_with('(') && rest.ends_with(')') {
        specifier = py_strip(&rest[1..rest.len() - 1]).to_string();
        parse_specifier(&specifier).map_err(|exc| {
            RequirementError(format!("invalid requirement {}: {}", py_repr_str(raw), exc))
        })?;
    } else if !rest.is_empty() {
        let first = rest.chars().next().unwrap();
        if !"=<>!~".contains(first) {
            return Err(RequirementError(format!(
                "invalid requirement {}: expected a version operator after the name (for example 'requests>=2.31')",
                py_repr_str(raw)
            )));
        }
        specifier = rest.clone();
        parse_specifier(&specifier).map_err(|exc| {
            RequirementError(format!("invalid requirement {}: {}", py_repr_str(raw), exc))
        })?;
    }

    Ok(Requirement {
        raw: py_strip(raw).to_string(),
        key: normalize_name(&name),
        name,
        extras,
        specifier,
        marker,
        url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_name() {
        let req = parse_requirement("requests").unwrap();
        assert_eq!(req.name, "requests");
        assert_eq!(req.key, "requests");
        assert!(req.extras.is_empty());
        assert_eq!(req.specifier, "");
        assert!(req.url.is_none());
        assert!(req.marker.is_none());
        assert!(!req.has_constraint());
    }

    #[test]
    fn full_requirement_with_extras_specifier_marker() {
        let req =
            parse_requirement("Requests[security,socks]>=2.31, <3 ; python_version >= '3.10'")
                .unwrap();
        assert_eq!(req.name, "Requests");
        assert_eq!(req.key, "requests");
        assert_eq!(req.extras, vec!["security", "socks"]);
        assert_eq!(req.specifier, ">=2.31, <3");
        assert_eq!(req.marker.as_deref(), Some("python_version >= '3.10'"));
        assert!(req.has_constraint());
    }

    #[test]
    fn name_normalization() {
        assert_eq!(normalize_name("My_Pkg.Extra"), "my-pkg-extra");
        assert_eq!(normalize_name("zope.interface"), "zope-interface");
        assert_eq!(
            parse_requirement("my_pkg.extra==1.0").unwrap().key,
            "my-pkg-extra"
        );
    }

    #[test]
    fn parenthesised_and_url_requirements() {
        assert_eq!(
            parse_requirement("pkg (>=1.0,<2)").unwrap().specifier,
            ">=1.0,<2"
        );
        let req = parse_requirement("pkg @ https://example.com/pkg-1.0-py3-none-any.whl").unwrap();
        assert_eq!(
            req.url.as_deref(),
            Some("https://example.com/pkg-1.0-py3-none-any.whl")
        );
        assert!(req.has_constraint());
        let req = parse_requirement("pkg @ https://example.com/pkg.whl ; sys_platform == 'linux'")
            .unwrap();
        assert_eq!(req.url.as_deref(), Some("https://example.com/pkg.whl"));
        assert_eq!(req.marker.as_deref(), Some("sys_platform == 'linux'"));
    }

    #[test]
    fn whitespace_is_tolerated() {
        let req = parse_requirement("  requests >= 2.31  ").unwrap();
        assert_eq!(req.key, "requests");
        assert_eq!(req.specifier, ">= 2.31");
    }

    #[test]
    fn invalid_requirements() {
        let cases: &[(&str, &str)] = &[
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
        ];
        for (raw, fragment) in cases {
            let err = parse_requirement(raw).expect_err(raw);
            assert!(err.to_string().contains(fragment), "{raw}: {err}");
        }
    }

    #[test]
    fn non_string_requirement() {
        let err = parse_requirement_value(&JsonValue::Int(123)).unwrap_err();
        assert!(err.to_string().contains("must be a string"));
    }

    #[test]
    fn marker_only_is_rejected() {
        assert!(parse_requirement("; python_version >= '3.10'").is_err());
    }
}
