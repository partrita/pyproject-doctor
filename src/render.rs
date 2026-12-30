//! Render check results and the rule catalog as text, Markdown or JSON.

use crate::checks::{CheckResult, Finding};
use crate::json::{dump_pretty, JsonValue};
use crate::pytext::pad_right;
use crate::rules::RULES;
use crate::VERSION;

fn count_rules(findings: &[Finding]) -> Vec<(&'static crate::rules::Rule, i64)> {
    let mut ordered: Vec<(&'static crate::rules::Rule, i64)> = Vec::new();
    let mut seen: Vec<&'static str> = Vec::new();
    for finding in findings {
        if seen.contains(&finding.rule) {
            continue;
        }
        seen.push(finding.rule);
        let count = findings.iter().filter(|f| f.rule == finding.rule).count() as i64;
        ordered.push((crate::rules::rule_by_id(finding.rule), count));
    }
    ordered
}

fn location(finding: &Finding) -> String {
    match finding.line {
        Some(line) if line != 0 => format!("{}:{}", finding.path, line),
        _ => finding.path.clone(),
    }
}

fn stat_str(result: &CheckResult, key: &str) -> String {
    match result.stats.iter().find(|(k, _)| k == key) {
        Some((_, JsonValue::Str(s))) => s.clone(),
        Some((_, other)) => crate::pytext::py_str_value(other),
        None => "?".to_string(),
    }
}

fn stat_int(result: &CheckResult, key: &str) -> i64 {
    result
        .stats
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| match v {
            JsonValue::Int(i) => Some(*i),
            _ => None,
        })
        .unwrap_or(0)
}

pub fn result_to_dict(result: &CheckResult, target: &str) -> JsonValue {
    let (high, medium, low) = result.count_by_severity();
    let stats = JsonValue::Object(result.stats.clone());
    let findings: Vec<JsonValue> = result
        .findings
        .iter()
        .map(|finding| {
            JsonValue::Object(vec![
                ("rule".to_string(), JsonValue::Str(finding.rule.to_string())),
                ("name".to_string(), JsonValue::Str(finding.name.to_string())),
                (
                    "severity".to_string(),
                    JsonValue::Str(finding.severity.to_string()),
                ),
                (
                    "title".to_string(),
                    JsonValue::Str(finding.title.to_string()),
                ),
                (
                    "message".to_string(),
                    JsonValue::Str(finding.message.clone()),
                ),
                ("path".to_string(), JsonValue::Str(finding.path.clone())),
                (
                    "line".to_string(),
                    match finding.line {
                        Some(line) => JsonValue::Int(line as i64),
                        None => JsonValue::Null,
                    },
                ),
                ("hint".to_string(), JsonValue::Str(finding.hint.clone())),
            ])
        })
        .collect();
    JsonValue::Object(vec![
        (
            "tool".to_string(),
            JsonValue::Str("pyproject-doctor".to_string()),
        ),
        ("version".to_string(), JsonValue::Str(VERSION.to_string())),
        ("target".to_string(), JsonValue::Str(target.to_string())),
        (
            "summary".to_string(),
            JsonValue::Object(vec![
                (
                    "total".to_string(),
                    JsonValue::Int(result.findings.len() as i64),
                ),
                ("high".to_string(), JsonValue::Int(high)),
                ("medium".to_string(), JsonValue::Int(medium)),
                ("low".to_string(), JsonValue::Int(low)),
                (
                    "fail_on".to_string(),
                    JsonValue::Str(result.fail_on.clone()),
                ),
                ("status".to_string(), JsonValue::Str(result.status.clone())),
            ]),
        ),
        (
            "rules".to_string(),
            JsonValue::Object(vec![
                ("total".to_string(), JsonValue::Int(RULES.len() as i64)),
                (
                    "disabled".to_string(),
                    JsonValue::Array(
                        result
                            .disabled
                            .iter()
                            .map(|d| JsonValue::Str(d.clone()))
                            .collect(),
                    ),
                ),
            ]),
        ),
        ("stats".to_string(), stats),
        ("findings".to_string(), JsonValue::Array(findings)),
        (
            "warnings".to_string(),
            JsonValue::Array(
                result
                    .warnings
                    .iter()
                    .map(|w| JsonValue::Str(w.clone()))
                    .collect(),
            ),
        ),
    ])
}

pub fn render_json(result: &CheckResult, target: &str) -> String {
    format!("{}\n", dump_pretty(&result_to_dict(result, target)))
}

pub fn render_text(result: &CheckResult, target: &str) -> String {
    let (high, medium, low) = result.count_by_severity();
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("pyproject-doctor {VERSION} · target: {target}"));
    lines.push(format!(
        "TOML parser: {} · {} rules ({} disabled) · {} Python file(s) scanned · {} core dependency(ies) · {} uv.lock package(s)",
        stat_str(result, "toml_parser"),
        RULES.len(),
        result.disabled.len(),
        stat_int(result, "python_files"),
        stat_int(result, "dependencies"),
        stat_int(result, "uv_lock_packages"),
    ));
    lines.push(String::new());
    lines.push(format!(
        "Summary: {} finding(s) — {} high, {} medium, {} low · fail-on: {} → {}",
        result.findings.len(),
        high,
        medium,
        low,
        result.fail_on,
        result.status
    ));
    lines.push(String::new());

    let rule_rows = count_rules(&result.findings);
    if !rule_rows.is_empty() {
        let width_id = rule_rows.iter().map(|(r, _)| r.id.len()).max().unwrap_or(0);
        let width_name = rule_rows
            .iter()
            .map(|(r, _)| r.name.len())
            .max()
            .unwrap_or(0);
        for (rule, count) in &rule_rows {
            lines.push(format!(
                "  {}  {}  {}  x{} {}",
                pad_right(rule.id, width_id),
                pad_right(rule.name, width_name),
                pad_right(rule.severity, 6),
                pad_right(&count.to_string(), 3),
                rule.title
            ));
        }
        lines.push(String::new());
        lines.push("Findings".to_string());
        lines.push(String::new());
        for finding in &result.findings {
            lines.push(format!(
                "[{}] {} {} — {}",
                finding.severity,
                finding.rule,
                finding.name,
                location(finding)
            ));
            lines.push(format!("  {}", finding.message));
            if !finding.hint.is_empty() {
                for (index, hint_line) in crate::pytext::py_splitlines(&finding.hint)
                    .into_iter()
                    .enumerate()
                {
                    if index == 0 {
                        lines.push(format!("  fix: {hint_line}"));
                    } else {
                        lines.push(format!("       {hint_line}"));
                    }
                }
            }
            lines.push(String::new());
        }
    } else {
        lines.push("No findings. This project looks healthy.".to_string());
        lines.push(String::new());
    }

    if !result.warnings.is_empty() {
        lines.push(format!("Warnings ({})", result.warnings.len()));
        for warning in &result.warnings {
            lines.push(format!("  - {warning}"));
        }
        lines.push(String::new());
    }
    let joined = lines.join("\n");
    format!("{}\n", joined.trim_end_matches('\n'))
}

pub fn render_markdown(result: &CheckResult, target: &str) -> String {
    let (high, medium, low) = result.count_by_severity();
    let mut lines: Vec<String> = Vec::new();
    lines.push("# pyproject-doctor report".to_string());
    lines.push(String::new());
    lines.push(format!("- **Tool**: pyproject-doctor {VERSION}"));
    lines.push(format!("- **Target**: `{target}`"));
    lines.push(format!(
        "- **Result**: **{}** (fail-on `{}`) · {} Python file(s) scanned · TOML parser `{}`",
        result.status,
        result.fail_on,
        stat_int(result, "python_files"),
        stat_str(result, "toml_parser"),
    ));
    lines.push(String::new());
    lines.push("## Summary".to_string());
    lines.push(String::new());
    lines.push("| Severity | Count |".to_string());
    lines.push("|---|---:|".to_string());
    lines.push(format!("| high | {high} |"));
    lines.push(format!("| medium | {medium} |"));
    lines.push(format!("| low | {low} |"));
    lines.push(format!("| **total** | **{}** |", result.findings.len()));
    lines.push(String::new());

    let rule_rows = count_rules(&result.findings);
    if !rule_rows.is_empty() {
        lines.push("## Rules triggered".to_string());
        lines.push(String::new());
        lines.push("| Rule | Name | Severity | Count | Title |".to_string());
        lines.push("|---|---|---|---:|---|".to_string());
        for (rule, count) in &rule_rows {
            lines.push(format!(
                "| `{}` | `{}` | {} | {} | {} |",
                rule.id, rule.name, rule.severity, count, rule.title
            ));
        }
        lines.push(String::new());
        lines.push("## Findings".to_string());
        lines.push(String::new());
        for finding in &result.findings {
            lines.push(format!(
                "### {} · `{}` {} — `{}`",
                finding.severity,
                finding.rule,
                finding.name,
                location(finding)
            ));
            lines.push(String::new());
            lines.push(finding.message.clone());
            lines.push(String::new());
            if !finding.hint.is_empty() {
                let hint = finding.hint.replace('\n', " ");
                lines.push(format!("**Fix**: {hint}"));
                lines.push(String::new());
            }
        }
    } else {
        lines.push("## Findings".to_string());
        lines.push(String::new());
        lines.push("No findings. This project looks healthy.".to_string());
        lines.push(String::new());
    }

    if !result.warnings.is_empty() {
        lines.push(format!("## Warnings ({})", result.warnings.len()));
        lines.push(String::new());
        for warning in &result.warnings {
            lines.push(format!("- {warning}"));
        }
        lines.push(String::new());
    }
    let joined = lines.join("\n");
    format!("{}\n", joined.trim_end_matches('\n'))
}

pub fn rules_to_dict(rules: &[&'static crate::rules::Rule]) -> JsonValue {
    JsonValue::Object(vec![
        (
            "tool".to_string(),
            JsonValue::Str("pyproject-doctor".to_string()),
        ),
        ("version".to_string(), JsonValue::Str(VERSION.to_string())),
        (
            "rules".to_string(),
            JsonValue::Array(
                rules
                    .iter()
                    .map(|rule| {
                        JsonValue::Object(vec![
                            ("id".to_string(), JsonValue::Str(rule.id.to_string())),
                            ("name".to_string(), JsonValue::Str(rule.name.to_string())),
                            (
                                "severity".to_string(),
                                JsonValue::Str(rule.severity.to_string()),
                            ),
                            ("title".to_string(), JsonValue::Str(rule.title.to_string())),
                            (
                                "description".to_string(),
                                JsonValue::Str(rule.description.to_string()),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

pub fn render_rules_text(rules: &[&'static crate::rules::Rule]) -> String {
    let mut lines = vec![
        format!("pyproject-doctor {VERSION} · {} rules", rules.len()),
        String::new(),
    ];
    let width_id = rules.iter().map(|r| r.id.len()).max().unwrap_or(6);
    let width_name = rules.iter().map(|r| r.name.len()).max().unwrap_or(10);
    for rule in rules {
        lines.push(format!(
            "{}  {}  {}  {}",
            pad_right(rule.id, width_id),
            pad_right(rule.severity, 6),
            pad_right(rule.name, width_name),
            rule.description
        ));
    }
    let joined = lines.join("\n");
    format!("{}\n", joined.trim_end_matches('\n'))
}

pub fn render_rules_markdown(rules: &[&'static crate::rules::Rule]) -> String {
    let mut lines = vec![
        "# pyproject-doctor rules".to_string(),
        String::new(),
        format!("- **Rules**: {}", rules.len()),
        String::new(),
        "| Rule | Name | Severity | Description |".to_string(),
        "|---|---|---|---|".to_string(),
    ];
    for rule in rules {
        lines.push(format!(
            "| `{}` | `{}` | {} | {} |",
            rule.id, rule.name, rule.severity, rule.description
        ));
    }
    let joined = lines.join("\n");
    format!("{}\n", joined.trim_end_matches('\n'))
}

pub fn render_rules_json(rules: &[&'static crate::rules::Rule]) -> String {
    format!("{}\n", dump_pretty(&rules_to_dict(rules)))
}

pub fn filter_rules(severity: Option<&str>) -> Vec<&'static crate::rules::Rule> {
    match severity {
        None => RULES.iter().collect(),
        Some(sev) => RULES.iter().filter(|r| r.severity == sev).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_rules_by_severity() {
        let high = filter_rules(Some("high"));
        assert!(!high.is_empty());
        assert!(high.iter().all(|r| r.severity == "high"));
        assert_eq!(filter_rules(None).len(), 48);
        assert!(filter_rules(Some("critical")).is_empty());
    }
}
