//! CLI integration tests (ported from tests/test_cli.py, plus argparse edge cases).

mod common;

use common::*;
use pyproject_doctor::json::{self, JsonValue};
use std::fs;

fn as_int(value: &JsonValue) -> i64 {
    match value {
        JsonValue::Int(i) => *i,
        other => panic!("not an int: {other:?}"),
    }
}

const ROOT_EXAMPLES: &str = "examples";

fn cwd() -> std::path::PathBuf {
    repo_root()
}

#[test]
fn test_version_command_and_flag() {
    let out = run_cli(&["version"], &cwd());
    assert_eq!(code(&out), 0);
    assert_eq!(stdout_text(&out), "pyproject-doctor 0.2.0\n");
    let out = run_cli(&["--version"], &cwd());
    assert_eq!(code(&out), 0);
    assert!(stdout_text(&out).contains("0.2.0"));
}

#[test]
fn test_help_lists_commands() {
    let out = run_cli(&["--help"], &cwd());
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.contains("check"));
    assert!(text.contains("rules"));
    assert!(text.starts_with("usage: pyproject-doctor [-h] [--version] COMMAND ..."));
    for sub in ["check", "rules", "version"] {
        let out = run_cli(&[sub, "--help"], &cwd());
        assert_eq!(code(&out), 0, "{sub}");
        assert!(stdout_text(&out).starts_with(&format!("usage: pyproject-doctor {sub}")));
    }
}

#[test]
fn test_no_arguments_and_unknown_command_are_usage_errors() {
    let out = run_cli(&[], &cwd());
    assert_eq!(code(&out), 2);
    let err = stderr_text(&out);
    assert!(err.starts_with("usage: pyproject-doctor [-h] [--version] COMMAND ...\n"));
    assert!(err.contains("pyproject-doctor: error: the following arguments are required: COMMAND"));
    assert!(stdout_text(&out).is_empty());

    let out = run_cli(&["nope"], &cwd());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out)
        .contains("argument COMMAND: invalid choice: 'nope' (choose from check, rules, version)"));
}

#[test]
fn test_rules_outputs() {
    let out = run_cli(&["rules"], &cwd());
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.contains("48 rules"));
    assert!(text.contains("PDC101"));
    assert!(text.contains("missing-pyproject"));

    let out = run_cli(&["rules", "--format", "json"], &cwd());
    assert_eq!(code(&out), 0);
    let data = json::parse(&stdout_text(&out)).unwrap();
    assert_eq!(data.get("tool").unwrap().as_str(), Some("pyproject-doctor"));
    let rules = data.get("rules").unwrap().as_array().unwrap();
    assert_eq!(rules.len(), 48);
    let mut ids: Vec<&str> = rules
        .iter()
        .map(|r| r.get("id").unwrap().as_str().unwrap())
        .collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 48);
    let rule = rules[0].as_object().unwrap();
    let keys: Vec<&str> = rule.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, vec!["id", "name", "severity", "title", "description"]);

    let out = run_cli(
        &["rules", "--format", "markdown", "--severity", "high"],
        &cwd(),
    );
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.starts_with("# pyproject-doctor rules"));
    assert!(text.contains("| high |"));
    assert!(!text.contains("| medium |"));

    let out = run_cli(&["rules", "--severity", "critical"], &cwd());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("invalid choice: 'critical'"));
}

#[test]
fn test_check_clean_and_broken() {
    let out = run_cli(
        &[
            "check",
            &format!("{ROOT_EXAMPLES}/clean_project"),
            "--fail-on",
            "low",
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.contains("0 finding(s)"));
    assert!(text.contains("PASS"));
    assert!(text.contains("No findings"));
    assert!(text.contains("TOML parser: toml-lite"));

    let out = run_cli(
        &["check", &format!("{ROOT_EXAMPLES}/broken_project")],
        &cwd(),
    );
    assert_eq!(code(&out), 1);
    let text = stdout_text(&out);
    assert!(text.contains("finding(s)"));
    assert!(text.contains("FAIL"));
    assert!(text.contains("PDC203"));
}

#[test]
fn test_check_json_format() {
    let out = run_cli(
        &[
            "check",
            &format!("{ROOT_EXAMPLES}/broken_project"),
            "--format",
            "json",
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 1);
    let data = json::parse(&stdout_text(&out)).unwrap();
    assert_eq!(data.get("tool").unwrap().as_str(), Some("pyproject-doctor"));
    assert_eq!(
        data.get("target").unwrap().as_str(),
        Some("examples/broken_project")
    );
    assert_eq!(
        data.get("summary").unwrap().get("status").unwrap().as_str(),
        Some("FAIL")
    );
    assert_eq!(
        data.get("summary")
            .unwrap()
            .get("fail_on")
            .unwrap()
            .as_str(),
        Some("medium")
    );
    assert_eq!(as_int(data.get("rules").unwrap().get("total").unwrap()), 48);
    let finding = &data.get("findings").unwrap().as_array().unwrap()[0];
    let keys: Vec<&str> = finding
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(
        keys,
        vec!["rule", "name", "severity", "title", "message", "path", "line", "hint"]
    );
    assert_eq!(finding.get("severity").unwrap().as_str(), Some("high"));
    assert_eq!(
        data.get("stats")
            .unwrap()
            .get("toml_parser")
            .unwrap()
            .as_str(),
        Some("toml-lite")
    );
}

#[test]
fn test_check_markdown_format_and_output_file() {
    let out = run_cli(
        &[
            "check",
            &format!("{ROOT_EXAMPLES}/broken_project"),
            "--format",
            "markdown",
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 1);
    let text = stdout_text(&out);
    assert!(text.starts_with("# pyproject-doctor report"));
    assert!(text.contains("## Summary"));
    assert!(text.contains("## Findings"));
    assert!(text.contains("**Fix**:"));

    let dir = TempDir::new("outfile");
    let target = dir.path().join("report.md");
    let target_str = target.to_str().unwrap();
    let out = run_cli(
        &[
            "check",
            &format!("{ROOT_EXAMPLES}/broken_project"),
            "--format",
            "markdown",
            "--output",
            target_str,
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 1);
    assert_eq!(stdout_text(&out), "");
    assert!(stderr_text(&out).contains("wrote markdown report"));
    assert!(fs::read_to_string(&target)
        .unwrap()
        .starts_with("# pyproject-doctor report"));

    let unwritable = dir.path().join("no-such-dir").join("report.txt");
    let out = run_cli(
        &[
            "check",
            &format!("{ROOT_EXAMPLES}/clean_project"),
            "--output",
            unwritable.to_str().unwrap(),
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("cannot write"));
    assert!(stderr_text(&out).contains("No such file or directory"));
}

#[test]
fn test_check_missing_path_and_file_target() {
    let dir = TempDir::new("badpaths");
    let missing = dir.path().join("missing-project");
    let out = run_cli(&["check", missing.to_str().unwrap()], &cwd());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("does not exist"));
    assert!(stdout_text(&out).is_empty());
    assert!(!stderr_text(&out).starts_with("usage:"));

    let file_path = write_file(dir.path(), "file.txt", "x");
    let out = run_cli(&["check", file_path.to_str().unwrap()], &cwd());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("must be a directory"));
}

#[test]
fn test_fail_on_thresholds_and_disable() {
    let dir = TempDir::new("thresholds");
    let clean = clean_project(&dir);
    fs::remove_file(pjoin(&clean, ".python-version")).unwrap();
    let out = run_cli(&["check", &clean], &cwd());
    assert_eq!(code(&out), 0);
    assert!(stdout_text(&out).contains("low"));
    let out = run_cli(&["check", &clean, "--fail-on", "low"], &cwd());
    assert_eq!(code(&out), 1);
    let out = run_cli(&["check", &clean, "--fail-on", "medium"], &cwd());
    assert_eq!(code(&out), 0);
    let out = run_cli(&["check", &clean, "--fail-on", "high"], &cwd());
    assert_eq!(code(&out), 0);

    write_text(&pjoin(&clean, ".python-version"), "3.9\n");
    let out = run_cli(&["check", &clean, "--fail-on", "high"], &cwd());
    assert_eq!(code(&out), 1);

    let out = run_cli(&["check", &clean], &cwd());
    assert_eq!(code(&out), 1);
    let out = run_cli(&["check", &clean, "--disable", "PDC203"], &cwd());
    assert_eq!(code(&out), 0);
    assert!(!stdout_text(&out).contains("PDC203"));
    let out = run_cli(
        &["check", &clean, "--disable", "python-version-mismatch"],
        &cwd(),
    );
    assert_eq!(code(&out), 0);
    // repeatable --disable
    let out = run_cli(
        &[
            "check",
            &clean,
            "--disable",
            "python-version-mismatch",
            "--disable",
            "PDC201",
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 0);
}

#[test]
fn test_invalid_option_values_exit_2() {
    let out = run_cli(
        &[
            "check",
            &format!("{ROOT_EXAMPLES}/clean_project"),
            "--fail-on",
            "critical",
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("argument --fail-on: invalid choice: 'critical'"));
    assert!(stderr_text(&out).starts_with("usage: pyproject-doctor check"));
    let out = run_cli(
        &[
            "check",
            &format!("{ROOT_EXAMPLES}/clean_project"),
            "--format",
            "yaml",
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("argument --format: invalid choice: 'yaml'"));
    let out = run_cli(
        &[
            "check",
            &format!("{ROOT_EXAMPLES}/clean_project"),
            "--bogus",
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).starts_with("usage: pyproject-doctor [-h] [--version] COMMAND ..."));
    assert!(stderr_text(&out).contains("unrecognized arguments: --bogus"));
    let out = run_cli(&["check", "--disable"], &cwd());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("argument --disable: expected one argument"));
    let out = run_cli(&["check", "-o"], &cwd());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("argument -o/--output: expected one argument"));
    let out = run_cli(&["version", "extra"], &cwd());
    assert_eq!(code(&out), 2);
    assert!(stderr_text(&out).contains("unrecognized arguments: extra"));
}

#[test]
fn test_unknown_disable_rule_warns_but_does_not_fail() {
    let dir = TempDir::new("unknowndisable");
    let clean = clean_project(&dir);
    let out = run_cli(&["check", &clean, "--disable", "PDC999"], &cwd());
    assert_eq!(code(&out), 0);
    let text = stdout_text(&out);
    assert!(text.contains("Warnings (1)"));
    assert!(text.contains("PDC999"));
}

#[test]
fn test_default_path_is_current_directory() {
    let dir = TempDir::new("cwdcheck");
    let clean = clean_project(&dir);
    let out = run_cli(&["check"], std::path::Path::new(&clean));
    assert_eq!(code(&out), 0);
    assert!(stdout_text(&out).contains("target: ."));
}

#[test]
fn test_json_warnings_included_and_config_replace() {
    let dir = TempDir::new("jsonwarn");
    let clean = clean_project(&dir);
    append_to(
        &pjoin(&clean, "pyproject.toml"),
        "\n[tool.pyproject-doctor]\ndisable = [\"BAD\"]\n",
    );
    let out = run_cli(&["check", &clean, "--format", "json"], &cwd());
    assert_eq!(code(&out), 0);
    let data = json::parse(&stdout_text(&out)).unwrap();
    let warnings = data.get("warnings").unwrap().as_array().unwrap();
    assert!(warnings.iter().any(|w| w.as_str().unwrap().contains("BAD")));

    let dir2 = TempDir::new("configreplace");
    let clean2 = clean_project(&dir2);
    replace_in(
        &pjoin(&clean2, "pyproject.toml"),
        "requires-python = \">=3.10\"",
        "requires-python = \">=3.10,<3.14\"",
    );
    replace_in(
        &pjoin(&clean2, "uv.lock"),
        "requires-python = \">=3.10\"",
        "requires-python = \">=3.10,<3.14\"",
    );
    let out = run_cli(&["check", &clean2, "--fail-on", "low"], &cwd());
    assert_eq!(code(&out), 0);
}

#[test]
fn test_option_equals_syntax_and_option_order() {
    let out = run_cli(
        &[
            "check",
            "--format=json",
            "--fail-on=low",
            &format!("{ROOT_EXAMPLES}/clean_project"),
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 0);
    let data = json::parse(&stdout_text(&out)).unwrap();
    assert_eq!(
        data.get("summary").unwrap().get("status").unwrap().as_str(),
        Some("PASS")
    );
    // -oFILE short option form
    let dir = TempDir::new("shorto");
    let target = dir.path().join("r.txt");
    let out = run_cli(
        &[
            "check",
            &format!("{ROOT_EXAMPLES}/clean_project"),
            &format!("-o{}", target.to_str().unwrap()),
        ],
        &cwd(),
    );
    assert_eq!(code(&out), 0);
    assert!(stderr_text(&out).contains("wrote text report"));
    assert!(fs::read_to_string(&target).unwrap().contains("No findings"));
}
