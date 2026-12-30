//! Minimal PEP 440 version and version-specifier handling without `packaging`.
//!
//! Covers what pyproject-doctor needs: validating `requires-python` and other dependency
//! specifiers, checking whether a Python version (from `.python-version`) satisfies a
//! specifier, and checking whether a specifier has a lower bound at all.

use crate::pytext::{py_lower, py_repr_str, py_strip};
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecifierError(pub String);

impl std::fmt::Display for SpecifierError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn re_suffix() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:[-_.]?(?:a|b|c|rc|alpha|beta|pre|preview|post|rev|r)[-_.]?\d*)*(?:[-_.]?dev[-_.]?\d*)?$",
        )
        .unwrap()
    })
}

fn re_pre() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)(?:a|b|c|rc|alpha|beta|pre|preview|dev)\d*$").unwrap())
}

fn re_clause() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(===|~=|==|!=|<=|>=|<|>)\s*(\S+)$").unwrap())
}

fn re_version_head() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^v?(\d+(?:\.\d+)*)(.*)$").unwrap())
}

fn re_wildcard_prefix() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d+(?:\.\d+)*$").unwrap())
}

fn re_ws() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub release: Vec<i64>,
    pub is_prerelease: bool,
    pub raw: String,
}

/// Parse a version like `3.10`, `3.12.1`, `3.13.0rc1`.
pub fn parse_version(text: &str) -> Result<Version, SpecifierError> {
    let t = py_strip(text);
    if t.is_empty() {
        return Err(SpecifierError("empty version".to_string()));
    }
    let caps = match re_version_head().captures(t) {
        Some(c) => c,
        None => {
            return Err(SpecifierError(format!(
                "invalid version {}",
                py_repr_str(text)
            )))
        }
    };
    let release_text = caps.get(1).map(|m| m.as_str()).unwrap_or("");
    let mut release = Vec::new();
    for part in release_text.split('.') {
        match part.parse::<i64>() {
            Ok(v) => release.push(v),
            Err(_) => release.push(i64::MAX),
        }
    }
    let suffix = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    if !suffix.is_empty() && !re_suffix().is_match(suffix) {
        return Err(SpecifierError(format!(
            "invalid version {}",
            py_repr_str(text)
        )));
    }
    let is_pre = re_pre().is_match(suffix) && !py_lower(suffix).contains("post");
    Ok(Version {
        release,
        is_prerelease: is_pre,
        raw: t.to_string(),
    })
}

fn pad(a: &[i64], b: &[i64]) -> (Vec<i64>, Vec<i64>) {
    let width = a.len().max(b.len());
    let mut la = a.to_vec();
    let mut lb = b.to_vec();
    la.resize(width, 0);
    lb.resize(width, 0);
    (la, lb)
}

/// Return -1, 0 or 1 comparing release segments (pre-releases sort before releases).
pub fn compare_versions(left: &Version, right: &Version) -> i32 {
    let (la, lb) = pad(&left.release, &right.release);
    if la != lb {
        return if la < lb { -1 } else { 1 };
    }
    if left.is_prerelease != right.is_prerelease {
        return if left.is_prerelease { -1 } else { 1 };
    }
    0
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clause {
    pub op: String,
    pub version: String,
    pub wildcard: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecifierSet {
    pub text: String,
    pub clauses: Vec<Clause>,
}

impl SpecifierSet {
    pub fn contains(&self, version: &str) -> Result<bool, SpecifierError> {
        let parsed = parse_version(version)?;
        for clause in &self.clauses {
            if !clause_matches(clause, &parsed, version)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// True when at least one clause pins a minimum (`>=`, `>`, `~=`, `==`, `===`).
    pub fn has_lower_bound(&self) -> bool {
        self.clauses
            .iter()
            .any(|c| matches!(c.op.as_str(), ">=" | ">" | "~=" | "==" | "==="))
    }
}

fn clause_matches(clause: &Clause, version: &Version, raw: &str) -> Result<bool, SpecifierError> {
    let op = clause.op.as_str();
    if op == "===" {
        return Ok(py_strip(raw) == clause.version);
    }
    if clause.wildcard {
        let prefix_text = &clause.version[..clause.version.len() - 2];
        let prefix: Vec<i64> = prefix_text
            .split('.')
            .map(|p| p.parse::<i64>().unwrap_or(0))
            .collect();
        let matched =
            version.release.len() >= prefix.len() && version.release[..prefix.len()] == prefix[..];
        return Ok(if op == "==" { matched } else { !matched });
    }
    let target = parse_version(&clause.version)?;
    let cmp = compare_versions(version, &target);
    match op {
        "==" => Ok(cmp == 0),
        "!=" => Ok(cmp != 0),
        ">=" => Ok(cmp >= 0),
        "<=" => Ok(cmp <= 0),
        ">" => Ok(cmp > 0),
        "<" => Ok(cmp < 0),
        "~=" => {
            if cmp < 0 {
                return Ok(false);
            }
            let prefix = &target.release[..target.release.len() - 1];
            let mut upper_release: Vec<i64> = prefix[..prefix.len() - 1].to_vec();
            let last = *prefix.last().unwrap_or(&0);
            upper_release.push(last + 1);
            let upper = Version {
                release: upper_release,
                is_prerelease: false,
                raw: String::new(),
            };
            Ok(compare_versions(version, &upper) < 0)
        }
        _ => Err(SpecifierError(format!(
            "unsupported operator {}",
            py_repr_str(op)
        ))),
    }
}

pub fn parse_clause(text: &str) -> Result<Clause, SpecifierError> {
    let clause_text = py_strip(text);
    let caps = match re_clause().captures(clause_text) {
        Some(c) => c,
        None => {
            return Err(SpecifierError(format!(
                "invalid specifier clause {}",
                py_repr_str(text)
            )))
        }
    };
    let op = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
    let version_text = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
    if version_text.ends_with(".*") {
        if op != "==" && op != "!=" {
            return Err(SpecifierError(format!(
                "wildcard is only allowed with '==' or '!=' ({})",
                py_repr_str(text)
            )));
        }
        let prefix_text = &version_text[..version_text.len() - 2];
        if !re_wildcard_prefix().is_match(prefix_text) {
            return Err(SpecifierError(format!(
                "invalid wildcard version {}",
                py_repr_str(&version_text)
            )));
        }
        return Ok(Clause {
            op,
            version: version_text,
            wildcard: true,
        });
    }
    let first = version_text.chars().next();
    match first {
        Some(c) if c.is_ascii_digit() || c.is_numeric() => {}
        _ => {
            return Err(SpecifierError(format!(
                "invalid specifier clause {}",
                py_repr_str(text)
            )))
        }
    }
    parse_version(&version_text)?;
    if op == "~=" && version_text.split('.').count() < 2 {
        return Err(SpecifierError(format!(
            "'~=' needs at least two release segments ({})",
            py_repr_str(text)
        )));
    }
    Ok(Clause {
        op,
        version: version_text,
        wildcard: false,
    })
}

/// Parse a comma-separated PEP 440 specifier set such as `>=3.10,<3.13`.
pub fn parse_specifier(text: &str) -> Result<SpecifierSet, SpecifierError> {
    let stripped = py_strip(text);
    if stripped.is_empty() {
        return Ok(SpecifierSet {
            text: text.to_string(),
            clauses: Vec::new(),
        });
    }
    let mut clauses = Vec::new();
    for part in stripped.split(',') {
        if py_strip(part).is_empty() {
            return Err(SpecifierError(format!(
                "empty clause in specifier {}",
                py_repr_str(text)
            )));
        }
        clauses.push(parse_clause(part)?);
    }
    Ok(SpecifierSet {
        text: text.to_string(),
        clauses,
    })
}

/// Canonical form for comparisons: clauses stripped of spaces and sorted.
pub fn normalize_specifier_text(text: &str) -> String {
    let mut parts: Vec<String> = text
        .split(',')
        .filter(|part| !py_strip(part).is_empty())
        .map(|part| re_ws().replace_all(part, "").into_owned())
        .collect();
    parts.sort();
    parts.join(",")
}

pub fn is_valid_specifier(text: &str) -> bool {
    parse_specifier(text).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_variants() {
        assert_eq!(parse_version("3.10").unwrap().release, vec![3, 10]);
        assert_eq!(parse_version("3.12.1").unwrap().release, vec![3, 12, 1]);
        assert!(parse_version("3.13.0rc1").unwrap().is_prerelease);
        assert!(!parse_version("3.13.0").unwrap().is_prerelease);
        assert!(!parse_version("3.13.0.post1").unwrap().is_prerelease);
        assert_eq!(parse_version("v3.11").unwrap().release, vec![3, 11]);
    }

    #[test]
    fn parse_version_invalid() {
        for bad in ["", "abc", "3.x", "3.10.foo", "3..10"] {
            assert!(parse_version(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn specifier_contains() {
        let cases: &[(&str, &str, bool)] = &[
            (">=3.10", "3.10", true),
            (">=3.10", "3.10.0", true),
            (">=3.10", "3.9.18", false),
            (">=3.10", "3.12.1", true),
            (">=3.10,<3.13", "3.12.9", true),
            (">=3.10,<3.13", "3.13.0", false),
            (">=3.10,<3.13", "3.14.0rc1", false),
            ("<3.13", "3.12.0", true),
            ("<3.13", "3.13.0", false),
            ("<=3.12", "3.12.0", true),
            ("<=3.12", "3.12.1", false),
            (">3.10", "3.10.0", false),
            (">3.10", "3.10.1", true),
            ("==3.11", "3.11.0", true),
            ("==3.11", "3.11.1", false),
            ("==3.11.*", "3.11.4", true),
            ("==3.11.*", "3.12.0", false),
            ("!=3.11.*", "3.11.4", false),
            ("!=3.11.*", "3.12.0", true),
            ("!=3.9", "3.10.0", true),
            ("!=3.9", "3.9.0", false),
            ("~=3.10", "3.10.0", true),
            ("~=3.10", "3.12.5", true),
            ("~=3.10", "4.0.0", false),
            ("~=3.10", "3.9.0", false),
            ("~=3.10.1", "3.10.5", true),
            ("~=3.10.1", "3.11.0", false),
            ("~=3.10.1", "3.10.0", false),
            ("===3.10", "3.10", true),
            ("===3.10", "3.10.0", false),
            (">=3.10, !=3.11.*", "3.11.2", false),
        ];
        for (spec, version, expected) in cases {
            assert_eq!(
                parse_specifier(spec).unwrap().contains(version).unwrap(),
                *expected,
                "{spec} vs {version}"
            );
        }
    }

    #[test]
    fn has_lower_bound() {
        let cases: &[(&str, bool)] = &[
            (">=3.10", true),
            (">=3.10,<3.13", true),
            (">3.9", true),
            ("~=3.10", true),
            ("==3.11", true),
            ("==3.11.*", true),
            ("===3.11", true),
            ("<3.13", false),
            ("!=3.9", false),
            ("<3.13,!=3.10.*", false),
        ];
        for (spec, expected) in cases {
            assert_eq!(
                parse_specifier(spec).unwrap().has_lower_bound(),
                *expected,
                "{spec}"
            );
        }
    }

    #[test]
    fn invalid_specifiers() {
        for bad in [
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
        ] {
            assert!(parse_specifier(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn normalize_text() {
        assert_eq!(normalize_specifier_text(">= 3.10, < 3.13"), "<3.13,>=3.10");
        assert_eq!(normalize_specifier_text("<3.13,>=3.10"), "<3.13,>=3.10");
        assert_ne!(
            normalize_specifier_text(">=3.10"),
            normalize_specifier_text(">=3.11")
        );
    }
}
