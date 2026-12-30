//! Dogfood tests: the committed example reports must reproduce byte-for-byte
//! (ported from tests/test_examples.py).

mod common;

use common::*;
use pyproject_doctor::json::{self, JsonValue};

fn run_example(args: &[&str]) -> (i32, String) {
    let out = run_cli(args, &repo_root());
    (code(&out), stdout_text(&out))
}

fn as_int(value: &JsonValue) -> i64 {
    match value {
        JsonValue::Int(i) => *i,
        other => panic!("not an int: {other:?}"),
    }
}

#[test]
fn test_committed_reports_match_fresh_runs() {
    let cases: [(&[&str], &str, i32); 4] = [
        (
            &["check", "examples/broken_project", "--format", "text"],
            "report.txt",
            1,
        ),
        (
            &["check", "examples/broken_project", "--format", "markdown"],
            "report.md",
            1,
        ),
        (
            &["check", "examples/broken_project", "--format", "json"],
            "report.json",
            1,
        ),
        (
            &[
                "check",
                "examples/clean_project",
                "--fail-on",
                "low",
                "--format",
                "text",
            ],
            "clean_report.txt",
            0,
        ),
    ];
    for (args, filename, expected_code) in cases {
        let (code, out) = run_example(args);
        assert_eq!(code, expected_code, "{filename}");
        let committed =
            std::fs::read_to_string(repo_root().join("examples").join(filename)).unwrap();
        assert_eq!(
            out, committed,
            "examples/{filename} is stale - run examples/run_demo.sh"
        );
    }
}

#[test]
fn test_broken_example_report_numbers() {
    let (code, out) = run_example(&["check", "examples/broken_project", "--format", "json"]);
    assert_eq!(code, 1);
    let data = json::parse(&out).unwrap();
    let summary = data.get("summary").unwrap();
    assert_eq!(as_int(summary.get("total").unwrap()), 28);
    assert_eq!(as_int(summary.get("high").unwrap()), 2);
    assert_eq!(as_int(summary.get("medium").unwrap()), 12);
    assert_eq!(as_int(summary.get("low").unwrap()), 14);
    assert_eq!(summary.get("status").unwrap().as_str(), Some("FAIL"));
    let stats = data.get("stats").unwrap();
    assert_eq!(as_int(stats.get("python_files").unwrap()), 3);
    assert_eq!(as_int(stats.get("dependencies").unwrap()), 5);
    assert_eq!(as_int(stats.get("uv_lock_packages").unwrap()), 3);
    let findings = data.get("findings").unwrap().as_array().unwrap();
    let rules: Vec<&str> = findings
        .iter()
        .map(|f| f.get("rule").unwrap().as_str().unwrap())
        .collect();
    for rule in [
        "PDC203", "PDC303", "PDC108", "PDC301", "PDC302", "PDC305", "PDC306", "PDC308", "PDC403",
        "PDC404", "PDC405", "PDC307",
    ] {
        assert!(rules.contains(&rule), "{rule}");
    }
    assert_eq!(rules.iter().filter(|r| **r == "PDC308").count(), 2);
    assert_eq!(rules.iter().filter(|r| **r == "PDC307").count(), 3);
    assert_eq!(rules.iter().filter(|r| **r == "PDC304").count(), 2);
    let severities: Vec<&str> = findings
        .iter()
        .map(|f| f.get("severity").unwrap().as_str().unwrap())
        .collect();
    let order = |s: &str| match s {
        "high" => 0,
        "medium" => 1,
        _ => 2,
    };
    let mut sorted = severities.clone();
    sorted.sort_by_key(|s| order(s));
    assert_eq!(severities, sorted);
    assert!(findings
        .iter()
        .all(|f| !f.get("hint").unwrap().as_str().unwrap().is_empty()));
}

#[test]
fn test_clean_example_report_numbers() {
    let (code, out) = run_example(&[
        "check",
        "examples/clean_project",
        "--fail-on",
        "low",
        "--format",
        "json",
    ]);
    assert_eq!(code, 0);
    let data = json::parse(&out).unwrap();
    assert_eq!(
        as_int(data.get("summary").unwrap().get("total").unwrap()),
        0
    );
    assert_eq!(
        data.get("summary").unwrap().get("status").unwrap().as_str(),
        Some("PASS")
    );
    assert!(data.get("findings").unwrap().as_array().unwrap().is_empty());
    assert!(data.get("warnings").unwrap().as_array().unwrap().is_empty());
    let stats = data.get("stats").unwrap();
    assert_eq!(as_int(stats.get("python_files").unwrap()), 3);
    assert_eq!(as_int(stats.get("dependencies").unwrap()), 1);
    assert_eq!(as_int(stats.get("uv_lock_packages").unwrap()), 6);
}
