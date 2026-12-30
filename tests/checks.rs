//! Check-engine integration tests (ported from tests/test_checks.py, test_lite_fallback.py,
//! test_tomlio.py and test_imports.py).

mod common;

use common::*;
use pyproject_doctor::checks::{run_checks, CheckResult, Finding};
use pyproject_doctor::imports::{
    discover_local_modules, import_candidates, iter_python_files, scan_imports,
};
use pyproject_doctor::project::load_project;
use pyproject_doctor::toml;
use std::fs;

fn check(path: &str) -> CheckResult {
    let project = load_project(path).unwrap();
    run_checks(project, &[], "medium")
}

fn check_opts(path: &str, extra_disable: &[String], fail_on: &str) -> CheckResult {
    let project = load_project(path).unwrap();
    run_checks(project, extra_disable, fail_on)
}

fn rule_ids(result: &CheckResult) -> Vec<String> {
    result.findings.iter().map(|f| f.rule.to_string()).collect()
}

fn has(result: &CheckResult, rule: &str) -> bool {
    result.findings.iter().any(|f| f.rule == rule)
}

fn by_rule<'a>(result: &'a CheckResult, rule: &str) -> Vec<&'a Finding> {
    result.findings.iter().filter(|f| f.rule == rule).collect()
}

fn clean_or_panic(dir: &TempDir) -> String {
    clean_project(dir)
}

const CLEAN_PYPROJECT: &str = "pyproject.toml";

#[test]
fn test_clean_project_has_no_findings() {
    let dir = TempDir::new("clean");
    let clean = clean_or_panic(&dir);
    let result = check(&clean);
    assert!(result.findings.is_empty(), "{:?}", result.findings);
    assert_eq!(result.status, "PASS");
    assert_eq!(result.stat_int("python_files"), 3);
    assert_eq!(result.stat_int("dependencies"), 1);
    assert_eq!(result.stat_int("uv_lock_packages"), 6);
    assert_eq!(result.stat_str("toml_parser"), Some("toml-lite"));
    assert!(result.warnings.is_empty());
    let clean_low = check_opts(&clean, &[], "low");
    assert_eq!(clean_low.status, "PASS");
}

// ---------------------------------------------------------------- PDC1xx metadata
#[test]
fn test_missing_pyproject() {
    let dir = TempDir::new("nopyproject");
    let root = make_project(&dir, 1, &[("README.md", "# x\n")]);
    let result = check(&root);
    let ids = rule_ids(&result);
    assert!(ids.contains(&"PDC101".to_string()));
    assert_eq!(result.status, "FAIL");
    for hygiene in ["PDC501", "PDC503", "PDC504", "PDC505"] {
        assert!(has(&result, hygiene), "{hygiene}");
    }
}

#[test]
fn test_invalid_pyproject_toml() {
    let dir = TempDir::new("invalidtoml");
    let clean = clean_or_panic(&dir);
    write_text(&pjoin(&clean, CLEAN_PYPROJECT), "[project\nname = 'x'\n");
    let result = check(&clean);
    let finding = by_rule(&result, "PDC102")[0];
    assert_eq!(finding.severity, "high");
    assert_eq!(finding.line, Some(1));
    assert!(finding.message.contains("not valid TOML"));
    assert!(result
        .findings
        .iter()
        .all(|f| f.rule.starts_with("PDC1") || f.rule.starts_with("PDC5")));
    assert!(!has(&result, "PDC101"));
}

#[test]
fn test_missing_project_table() {
    let dir = TempDir::new("noproject");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    let text = read_text(&path);
    let head = text.split("[project]").next().unwrap().to_string();
    write_text(&path, &format!("{head}[tool.ruff]\nline-length = 100\n"));
    let result = check(&clean);
    assert!(has(&result, "PDC103"));
    assert_eq!(by_rule(&result, "PDC103")[0].severity, "high");
}

#[test]
fn test_poetry_metadata_is_medium() {
    let dir = TempDir::new("poetry");
    let clean = clean_or_panic(&dir);
    write_text(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "[tool.poetry]\nname = \"clean-app\"\nversion = \"0.1.0\"\n",
    );
    let result = check(&clean);
    assert!(has(&result, "PDC104"));
    assert_eq!(by_rule(&result, "PDC104")[0].severity, "medium");
    assert!(!has(&result, "PDC103"));
}

#[test]
fn test_missing_name_version_description() {
    let dir = TempDir::new("noname");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(&path, "name = \"clean-app\"\n", "");
    replace_in(&path, "version = \"0.4.0\"\n", "");
    replace_in(
        &path,
        "description = \"A tiny reference project that pyproject-doctor reports as clean.\"\n",
        "",
    );
    let result = check(&clean);
    assert!(has(&result, "PDC105"));
    assert!(has(&result, "PDC106"));
    assert!(has(&result, "PDC107"));
}

#[test]
fn test_dynamic_version_is_allowed() {
    let dir = TempDir::new("dynamic");
    let clean = clean_or_panic(&dir);
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "version = \"0.4.0\"",
        "dynamic = [\"version\"]",
    );
    let result = check(&clean);
    assert!(!has(&result, "PDC106"));
}

#[test]
fn test_missing_readme_field_and_short_badgeless_readme() {
    let dir = TempDir::new("readme");
    let clean = clean_or_panic(&dir);
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "readme = \"README.md\"\n",
        "",
    );
    assert!(has(&check(&clean), "PDC108"));
    write_text(&pjoin(&clean, "README.md"), "# clean-app\n\nToo short.\n");
    let result = check(&clean);
    assert!(has(&result, "PDC108"));
    assert!(has(&result, "PDC110"));
    assert!(has(&result, "PDC111"));
}

#[test]
fn test_readme_path_missing() {
    let dir = TempDir::new("readmemissing");
    let clean = clean_or_panic(&dir);
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "readme = \"README.md\"",
        "readme = \"MISSING.md\"",
    );
    assert!(has(&check(&clean), "PDC109"));
}

#[test]
fn test_no_readme_at_all() {
    let dir = TempDir::new("noreadme");
    let clean = clean_or_panic(&dir);
    fs::remove_file(pjoin(&clean, "README.md")).unwrap();
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "readme = \"README.md\"\n",
        "",
    );
    let result = check(&clean);
    let findings = by_rule(&result, "PDC109");
    assert_eq!(findings.len(), 1);
    assert!(findings[0].message.contains("no README file"));
}

#[test]
fn test_readme_table_with_text() {
    let dir = TempDir::new("readmetable");
    let clean = clean_or_panic(&dir);
    let long = "long inline readme text ".repeat(15);
    let table = format!(
        "readme = {{ text = \"{long}[![CI](https://x/badge.svg)](x)\", content-type = \"text/markdown\" }}"
    );
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "readme = \"README.md\"",
        &table,
    );
    let result = check(&clean);
    assert!(!has(&result, "PDC108"));
    assert!(!has(&result, "PDC110"));
    assert!(!has(&result, "PDC111"));
}

#[test]
fn test_readme_table_without_file_or_text() {
    let dir = TempDir::new("readmetable2");
    let clean = clean_or_panic(&dir);
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "readme = \"README.md\"",
        "readme = { content-type = \"text/markdown\" }",
    );
    assert!(has(&check(&clean), "PDC108"));
}

#[test]
fn test_readme_with_img_badge_passes() {
    let dir = TempDir::new("imgbadge");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, "README.md");
    let mut text = read_text(&path);
    text = text.replace("![CI]", "![x]").replace(
        "https://github.com/partrita/clean-app/actions/workflows/ci.yml/badge.svg",
        "https://example.com/x.png",
    );
    text = text.replace("![Python 3.10+]", "![y]").replace(
        "https://img.shields.io/badge/python-3.10%2B-3776AB.svg?logo=python&logoColor=white",
        "https://example.com/y.png",
    );
    text = text.replace("![License: MIT]", "![z]").replace(
        "https://img.shields.io/badge/license-MIT-yellow.svg",
        "https://example.com/z.png",
    );
    text.push_str("\n<img src=\"https://img.shields.io/badge/ci-passing-green.svg\" alt=\"ci\">\n");
    write_text(&path, &text);
    assert!(!has(&check(&clean), "PDC111"));
}

#[test]
fn test_missing_license_field_and_file() {
    let dir = TempDir::new("license1");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(&path, "license = \"MIT\"\n", "");
    replace_in(&path, "license-files = [\"LICENSE\"]\n", "");
    fs::remove_file(pjoin(&clean, "LICENSE")).unwrap();
    let result = check(&clean);
    assert!(has(&result, "PDC112"));
    assert!(has(&result, "PDC113"));
}

#[test]
fn test_missing_license_file_only() {
    let dir = TempDir::new("license2");
    let clean = clean_or_panic(&dir);
    fs::remove_file(pjoin(&clean, "LICENSE")).unwrap();
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "license-files = [\"LICENSE\"]\n",
        "",
    );
    let result = check(&clean);
    assert!(has(&result, "PDC113"));
    assert!(!has(&result, "PDC112"));
    assert!(!has(&result, "PDC114"));
}

#[test]
fn test_license_files_entry_missing_file() {
    let dir = TempDir::new("license3");
    let clean = clean_or_panic(&dir);
    fs::remove_file(pjoin(&clean, "LICENSE")).unwrap();
    let result = check(&clean);
    assert!(has(&result, "PDC114"));
    assert!(!has(&result, "PDC113"));
}

#[test]
fn test_deprecated_license_table() {
    let dir = TempDir::new("license4");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(&path, "license = \"MIT\"", "license = { text = \"MIT\" }");
    replace_in(&path, "license-files = [\"LICENSE\"]\n", "");
    let result = check(&clean);
    assert!(has(&result, "PDC115"));
    assert!(!has(&result, "PDC112"));
    assert!(!has(&result, "PDC113"));
}

#[test]
fn test_license_file_reference_broken() {
    let dir = TempDir::new("license5");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(
        &path,
        "license = \"MIT\"",
        "license = { file = \"LICENSE.txt\" }",
    );
    replace_in(&path, "license-files = [\"LICENSE\"]\n", "");
    let result = check(&clean);
    assert!(has(&result, "PDC114"));
    assert!(has(&result, "PDC115"));
    assert_eq!(by_rule(&result, "PDC114")[0].severity, "high");
}

#[test]
fn test_license_files_pattern_without_match() {
    let dir = TempDir::new("license6");
    let clean = clean_or_panic(&dir);
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "license-files = [\"LICENSE\"]",
        "license-files = [\"LICENCE*\"]",
    );
    let result = check(&clean);
    assert!(has(&result, "PDC114"));
    assert!(!has(&result, "PDC113"));
}

#[test]
fn test_license_classifier_mismatch() {
    let dir = TempDir::new("license7");
    let clean = clean_or_panic(&dir);
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "license = \"MIT\"",
        "license = \"Apache-2.0\"",
    );
    let result = check(&clean);
    let finding = by_rule(&result, "PDC116")[0];
    assert!(finding.message.contains("Apache-2.0"));
    assert!(finding.message.contains("MIT License"));
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "License :: OSI Approved :: MIT License",
        "License :: OSI Approved :: Apache Software License",
    );
    assert!(!has(&check(&clean), "PDC116"));
}

#[test]
fn test_missing_authors_and_urls() {
    let dir = TempDir::new("authors");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(
        &path,
        "authors = [{ name = \"Taeyoon Kim\", email = \"partrita@users.noreply.github.com\" }]\n",
        "",
    );
    replace_in(
        &path,
        "[project.urls]\nHomepage = \"https://github.com/partrita/clean-app\"\nRepository = \"https://github.com/partrita/clean-app\"\nIssues = \"https://github.com/partrita/clean-app/issues\"\n",
        "",
    );
    let result = check(&clean);
    assert!(has(&result, "PDC117"));
    assert!(has(&result, "PDC118"));
}

#[test]
fn test_requires_python_missing_invalid_and_no_lower_bound() {
    let dir = TempDir::new("requirespython");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(&path, "requires-python = \">=3.10\"\n", "");
    assert!(has(&check(&clean), "PDC119"));

    replace_in(
        &path,
        "readme = \"README.md\"\n",
        "readme = \"README.md\"\nrequires-python = \">=abc\"\n",
    );
    assert!(has(&check(&clean), "PDC120"));

    replace_in(
        &path,
        "requires-python = \">=abc\"",
        "requires-python = \"<3.13\"",
    );
    let result = check(&clean);
    assert!(!has(&result, "PDC120"));
    assert!(has(&result, "PDC121"));
}

#[test]
fn test_build_system_missing_and_incomplete() {
    let dir = TempDir::new("buildsys");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    let text = read_text(&path);
    let text = text.replace(
        "[build-system]\nrequires = [\"hatchling>=1.25\"]\nbuild-backend = \"hatchling.build\"\n\n",
        "",
    );
    write_text(&path, &text);
    assert!(has(&check(&clean), "PDC122"));

    write_text(&path, &format!("[build-system]\nrequires = []\n\n{text}"));
    let result = check(&clean);
    assert!(has(&result, "PDC123"));
    assert!(by_rule(&result, "PDC123")[0]
        .message
        .contains("build-backend is missing"));
}

#[test]
fn test_wheel_packages_missing_and_glob() {
    let dir = TempDir::new("wheel");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(
        &path,
        "packages = [\"src/clean_app\"]",
        "packages = [\"src/clean_ap\"]",
    );
    assert!(has(&check(&clean), "PDC124"));
    replace_in(
        &path,
        "packages = [\"src/clean_ap\"]",
        "packages = [\"src/clean_*\"]",
    );
    assert!(!has(&check(&clean), "PDC124"));
}

// ---------------------------------------------------------------- PDC2xx python version
#[test]
fn test_python_version_file_missing_invalid_and_comments() {
    let dir = TempDir::new("pyversion");
    let clean = clean_or_panic(&dir);
    let pv = pjoin(&clean, ".python-version");
    fs::remove_file(&pv).unwrap();
    let result = check(&clean);
    assert!(has(&result, "PDC201"));
    assert_eq!(by_rule(&result, "PDC201")[0].severity, "low");

    write_text(&pv, "system\n");
    assert!(has(&check(&clean), "PDC202"));
    write_text(&pv, "# comment only\n\n");
    assert!(has(&check(&clean), "PDC202"));

    write_text(&pv, "# pinned for CI\n3.12.4\n");
    assert!(rule_ids(&check(&clean)).is_empty());
}

#[test]
fn test_python_version_mismatch() {
    let dir = TempDir::new("pyversion2");
    let clean = clean_or_panic(&dir);
    write_text(&pjoin(&clean, ".python-version"), "3.9\n");
    let result = check(&clean);
    let finding = by_rule(&result, "PDC203")[0];
    assert_eq!(finding.severity, "high");
    assert_eq!(finding.path, ".python-version");
    assert_eq!(finding.line, Some(1));
    assert!(finding.message.contains("3.9"));
    assert!(finding.message.contains(">=3.10"));
    assert!(finding.hint.contains("3.10"));

    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "requires-python = \">=3.10\"",
        "requires-python = \">=3.10,<3.12\"",
    );
    write_text(&pjoin(&clean, ".python-version"), "3.12\n");
    assert!(has(&check(&clean), "PDC203"));
}

// ---------------------------------------------------------------- PDC3xx dependencies
#[test]
fn test_invalid_dependency_entries() {
    let dir = TempDir::new("baddep");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(
        &path,
        "dependencies = [\"requests>=2.31,<3\"]",
        "dependencies = [\"requests>=2.31,<3\", \"flask >= \"]",
    );
    let result = check(&clean);
    let finding = by_rule(&result, "PDC301")[0];
    assert!(finding.message.contains("flask"));
    assert!(finding.line.is_some());

    replace_in(
        &path,
        "dependencies = [\"requests>=2.31,<3\", \"flask >= \"]",
        "dependencies = [123]",
    );
    assert!(has(&check(&clean), "PDC301"));
    replace_in(&path, "dependencies = [123]", "dependencies = \"requests\"");
    assert!(has(&check(&clean), "PDC301"));
}

#[test]
fn test_duplicate_and_self_dependency() {
    let dir = TempDir::new("dupdep");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(
        &path,
        "dependencies = [\"requests>=2.31,<3\"]",
        "dependencies = [\"requests>=2.31,<3\", \"Requests>=2.31\"]",
    );
    let result = check(&clean);
    let finding = by_rule(&result, "PDC302")[0];
    assert!(finding.message.contains("2 times"));
    assert!(finding.message.contains("Requests"));

    replace_in(
        &path,
        "dependencies = [\"requests>=2.31,<3\", \"Requests>=2.31\"]",
        "dependencies = [\"requests>=2.31,<3\", \"clean-app>=0.1\"]",
    );
    let result = check(&clean);
    let finding = by_rule(&result, "PDC303")[0];
    assert_eq!(finding.severity, "high");
    assert!(finding.message.contains("clean-app"));
    assert!(!by_rule(&result, "PDC307")
        .iter()
        .any(|f| f.message.contains("clean-app")));
}

#[test]
fn test_unpinned_and_direct_url_dependency() {
    let dir = TempDir::new("unpinned");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(
        &path,
        "dependencies = [\"requests>=2.31,<3\"]",
        "dependencies = [\"requests>=2.31,<3\", \"rich\"]",
    );
    write_text(&pjoin(&clean, "src/clean_app/rich_use.py"), "import rich\n");
    let result = check(&clean);
    let unpinned = by_rule(&result, "PDC304");
    assert_eq!(unpinned.len(), 1);
    assert!(unpinned[0].message.contains("rich"));
    assert!(by_rule(&result, "PDC307").is_empty());

    replace_in(
        &path,
        "dependencies = [\"requests>=2.31,<3\", \"rich\"]",
        "dependencies = [\"requests>=2.31,<3\", \"pkg @ https://example.com/pkg.whl\"]",
    );
    let result = check(&clean);
    assert!(!by_rule(&result, "PDC304")
        .iter()
        .any(|f| f.message.contains("pkg")));
    assert!(has(&result, "PDC405"));
}

#[test]
fn test_duplicate_dev_groups_and_include_groups() {
    let dir = TempDir::new("devgroups");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    append_to(
        &path,
        "\n[dependency-groups]\ndev = [\"pytest>=8.0\", \"mypy>=1.10\"]\n",
    );
    let result = check(&clean);
    let finding = by_rule(&result, "PDC305")[0];
    assert!(finding.message.contains("pytest"));
    assert_eq!(finding.severity, "medium");

    // missing include-group
    let dir2 = TempDir::new("incgroup");
    let clean2 = clean_project(&dir2);
    let path2 = pjoin(&clean2, CLEAN_PYPROJECT);
    append_to(
        &path2,
        "\n[dependency-groups]\ndocs = [{ include-group = \"doc\" }]\n",
    );
    let result = check(&clean2);
    assert!(by_rule(&result, "PDC306")[0].message.contains("doc"));

    // cycle
    append_to(
        &path2,
        "a = [{ include-group = \"b\" }]\nb = [{ include-group = \"a\" }]\n",
    );
    let text = read_text(&path2);
    let text = text.replace(
        "[dependency-groups]\ndocs = [{ include-group = \"doc\" }]\na = [{ include-group = \"b\" }]\nb = [{ include-group = \"a\" }]\n",
        "[dependency-groups]\na = [{ include-group = \"b\" }]\nb = [{ include-group = \"a\" }]\n",
    );
    write_text(&path2, &text);
    let result = check(&clean2);
    assert!(by_rule(&result, "PDC310")[0]
        .message
        .contains("a -> b -> a"));

    // valid include-group
    let dir3 = TempDir::new("validinc");
    let clean3 = clean_project(&dir3);
    append_to(
        &pjoin(&clean3, CLEAN_PYPROJECT),
        "\n[dependency-groups]\nlint = [\"ruff>=0.5\"]\nci = [{ include-group = \"lint\" }]\n",
    );
    let result = check(&clean3);
    assert!(!has(&result, "PDC306"));
    assert!(!has(&result, "PDC310"));
}

#[test]
fn test_unused_and_undeclared_imports() {
    let dir = TempDir::new("imports");
    let clean = clean_or_panic(&dir);
    let path = pjoin(&clean, CLEAN_PYPROJECT);
    replace_in(
        &path,
        "dependencies = [\"requests>=2.31,<3\"]",
        "dependencies = [\"requests>=2.31,<3\", \"pandas>=2.0\"]",
    );
    let result = check(&clean);
    let unused = by_rule(&result, "PDC307");
    assert_eq!(unused.len(), 1);
    assert!(unused[0].message.contains("pandas"));
    assert_eq!(unused[0].severity, "low");

    // unused-ignore config
    append_to(
        &path,
        "\n[tool.pyproject-doctor]\nunused-ignore = [\"pandas\"]\n",
    );
    assert!(by_rule(&check(&clean), "PDC307").is_empty());
}

#[test]
fn test_unused_dependency_mapping_counts_as_used() {
    let dir = TempDir::new("yamlmap");
    let clean = clean_or_panic(&dir);
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "dependencies = [\"requests>=2.31,<3\"]",
        "dependencies = [\"requests>=2.31,<3\", \"pyyaml>=6.0\"]",
    );
    write_text(&pjoin(&clean, "src/clean_app/cfg.py"), "import yaml\n");
    let result = check(&clean);
    assert!(!by_rule(&result, "PDC307")
        .iter()
        .any(|f| f.message.contains("pyyaml")));
}

#[test]
fn test_optional_dependencies_not_flagged_unused() {
    let dir = TempDir::new("optdep");
    let clean = clean_or_panic(&dir);
    write_text(&pjoin(&clean, "src/clean_app/only.py"), "import requests\n");
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "dev = [\"pytest>=8.0\", \"ruff>=0.5\"]",
        "dev = [\"pytest>=8.0\", \"ruff>=0.5\", \"mypy>=1.10\"]",
    );
    let result = check(&clean);
    assert!(!by_rule(&result, "PDC307")
        .iter()
        .any(|f| f.message.contains("mypy")));
    assert!(!by_rule(&result, "PDC308")
        .iter()
        .any(|f| f.message.contains("mypy")));
}

#[test]
fn test_undeclared_imports_and_optional_try() {
    let dir = TempDir::new("undeclared");
    let clean = clean_or_panic(&dir);
    write_text(
        &pjoin(&clean, "src/clean_app/net.py"),
        "import httpx\nimport yaml\nfrom requests import get\n",
    );
    let result = check(&clean);
    let undeclared = by_rule(&result, "PDC308");
    let messages: Vec<&str> = undeclared.iter().map(|f| f.message.as_str()).collect();
    assert!(messages.iter().any(|m| m.contains("httpx")));
    assert!(messages.iter().any(|m| m.contains("yaml")));
    assert!(!messages.iter().any(|m| m.contains("requests")));
    assert_eq!(undeclared[0].severity, "medium");

    // optional try import
    let dir2 = TempDir::new("optimport");
    let clean2 = clean_project(&dir2);
    write_text(
        &pjoin(&clean2, "src/clean_app/opt.py"),
        "try:\n    import ujson\nexcept ImportError:\n    ujson = None\n",
    );
    assert!(!has(&check(&clean2), "PDC308"));

    // undeclared-ignore config
    let dir3 = TempDir::new("undeclaredignore");
    let clean3 = clean_project(&dir3);
    write_text(&pjoin(&clean3, "src/clean_app/net.py"), "import httpx\n");
    append_to(
        &pjoin(&clean3, CLEAN_PYPROJECT),
        "\n[tool.pyproject-doctor]\nundeclared-ignore = [\"httpx\"]\n",
    );
    assert!(!has(&check(&clean3), "PDC308"));
}

#[test]
fn test_shadowed_dependency_and_stdlib_local() {
    let dir = TempDir::new("shadow");
    let clean = clean_or_panic(&dir);
    write_text(
        &pjoin(&clean, "requests.py"),
        "def get(*args, **kwargs):\n    raise RuntimeError('local stub')\n",
    );
    let result = check(&clean);
    let finding = by_rule(&result, "PDC309")[0];
    assert!(finding.message.contains("requests"));

    let dir2 = TempDir::new("stdlib");
    let clean2 = clean_project(&dir2);
    write_text(
        &pjoin(&clean2, "src/clean_app/use.py"),
        "import json\nimport clean_app\nfrom clean_app.cli import main\n",
    );
    assert!(!has(&check(&clean2), "PDC308"));
}

// ---------------------------------------------------------------- PDC4xx uv.lock
#[test]
fn test_uv_lock_missing_variants() {
    let dir = TempDir::new("nolock");
    let clean = clean_or_panic(&dir);
    fs::remove_file(pjoin(&clean, "uv.lock")).unwrap();
    replace_in(
        &pjoin(&clean, "README.md"),
        "a fresh `uv.lock`",
        "a fresh lockfile",
    );
    let result = check(&clean);
    let finding = by_rule(&result, "PDC401")[0];
    assert_eq!(finding.severity, "low");
    assert_eq!(finding.path, "uv.lock");

    // [tool.uv] makes it PDC406 medium
    let dir2 = TempDir::new("nolock2");
    let clean2 = clean_project(&dir2);
    fs::remove_file(pjoin(&clean2, "uv.lock")).unwrap();
    append_to(&pjoin(&clean2, CLEAN_PYPROJECT), "\n[tool.uv]\n");
    let result = check(&clean2);
    let finding = by_rule(&result, "PDC406")[0];
    assert_eq!(finding.severity, "medium");
    assert_eq!(result.status, "FAIL");
    assert!(!has(&result, "PDC401"));

    // README mentions uv sync
    let dir3 = TempDir::new("nolock3");
    let clean3 = clean_project(&dir3);
    fs::remove_file(pjoin(&clean3, "uv.lock")).unwrap();
    append_to(&pjoin(&clean3, "README.md"), "\n```bash\nuv sync\n```\n");
    assert_eq!(by_rule(&check(&clean3), "PDC406")[0].severity, "medium");

    // no deps, no hint
    let dir4 = TempDir::new("nolock4");
    let root = make_project(
        &dir4,
        1,
        &[(
            "pyproject.toml",
            "[build-system]\nrequires = [\"hatchling>=1.25\"]\nbuild-backend = \"hatchling.build\"\n\n[project]\nname = \"nodeps\"\nversion = \"0.1.0\"\n",
        )],
    );
    assert!(!has(&check(&root), "PDC401"));
}

#[test]
fn test_uv_lock_invalid_and_empty() {
    let dir = TempDir::new("badlock");
    let clean = clean_or_panic(&dir);
    write_text(&pjoin(&clean, "uv.lock"), "version = 1\n[[package\n");
    let result = check(&clean);
    let finding = by_rule(&result, "PDC402")[0];
    assert_eq!(finding.severity, "high");
    assert_eq!(finding.path, "uv.lock");

    write_text(
        &pjoin(&clean, "uv.lock"),
        "version = 1\nrequires-python = \">=3.10\"\n",
    );
    assert!(has(&check(&clean), "PDC402"));
}

#[test]
fn test_uv_lock_drift_and_version_mismatch() {
    let dir = TempDir::new("lockdrift");
    let clean = clean_or_panic(&dir);
    let lock = pjoin(&clean, "uv.lock");
    replace_in(
        &lock,
        "requires-python = \">=3.10\"",
        "requires-python = \">=3.9\"",
    );
    let result = check(&clean);
    let finding = by_rule(&result, "PDC403")[0];
    assert!(finding.message.contains(">=3.9"));
    assert!(finding.message.contains(">=3.10"));

    replace_in(
        &lock,
        "requires-python = \">=3.9\"",
        "requires-python = \">= 3.10\"",
    );
    assert!(!has(&check(&clean), "PDC403"));

    replace_in(&lock, "version = \"0.4.0\"", "version = \"0.3.0\"");
    let result = check(&clean);
    let finding = by_rule(&result, "PDC404")[0];
    assert!(finding.message.contains("0.4.0"));
    assert!(finding.message.contains("0.3.0"));
    assert!(finding.line.is_some());
}

#[test]
fn test_uv_lock_project_missing_and_package_false() {
    let dir = TempDir::new("lockprojmissing");
    let clean = clean_or_panic(&dir);
    let lock = pjoin(&clean, "uv.lock");
    let text = read_text(&lock).replace(
        "[[package]]\nname = \"clean-app\"\nversion = \"0.4.0\"\nsource = { editable = \".\" }\ndependencies = [\n    { name = \"requests\" },\n]\n\n[package.metadata]\nrequires-dist = [{ name = \"requests\", specifier = \">=2.31,<3\" }]\n\n[package.metadata.requires-dev]\ndev = [\n    { name = \"pytest\", specifier = \">=8.0\" },\n    { name = \"ruff\", specifier = \">=0.5\" },\n]\n\n",
        "",
    );
    write_text(&lock, &text);
    let result = check(&clean);
    assert!(by_rule(&result, "PDC404")[0]
        .message
        .contains("not recorded"));

    let dir2 = TempDir::new("lockpackagefalse");
    let clean2 = clean_project(&dir2);
    replace_in(
        &pjoin(&clean2, "uv.lock"),
        "version = \"0.4.0\"\nsource = { editable = \".\" }",
        "version = \"0.0.1\"\nsource = { editable = \".\" }",
    );
    append_to(
        &pjoin(&clean2, CLEAN_PYPROJECT),
        "\n[tool.uv]\npackage = false\n",
    );
    assert!(!has(&check(&clean2), "PDC404"));
}

#[test]
fn test_uv_lock_missing_direct_dependencies() {
    let dir = TempDir::new("lockstale");
    let clean = clean_or_panic(&dir);
    replace_in(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "dependencies = [\"requests>=2.31,<3\"]",
        "dependencies = [\"requests>=2.31,<3\", \"httpx>=0.27\"]",
    );
    write_text(&pjoin(&clean, "src/clean_app/net.py"), "import httpx\n");
    let result = check(&clean);
    assert!(by_rule(&result, "PDC405")[0].message.contains("httpx"));
}

// ---------------------------------------------------------------- PDC5xx hygiene
#[test]
fn test_hygiene_rules() {
    let dir = TempDir::new("hygiene1");
    let clean = clean_or_panic(&dir);
    fs::remove_file(pjoin(&clean, ".gitignore")).unwrap();
    assert!(has(&check(&clean), "PDC501"));

    let dir2 = TempDir::new("hygiene2");
    let clean2 = clean_project(&dir2);
    write_text(&pjoin(&clean2, ".gitignore"), ".env\n");
    let result = check(&clean2);
    let finding = by_rule(&result, "PDC502")[0];
    assert!(finding.message.contains("__pycache__/"));
    assert!(finding.message.contains(".venv/"));
    write_text(&pjoin(&clean2, ".gitignore"), "__pycache__/\nvenv/\n");
    assert!(!has(&check(&clean2), "PDC502"));
}

#[test]
fn test_tests_changelog_ci_hygiene() {
    let dir = TempDir::new("hygiene3");
    let clean = clean_or_panic(&dir);
    let tests_dir = pjoin(&clean, "tests");
    remove_dir(&tests_dir);
    assert!(has(&check(&clean), "PDC503"));
    write_text(
        &pjoin(&clean, "test_root.py"),
        "def test_x():\n    assert True\n",
    );
    assert!(!has(&check(&clean), "PDC503"));

    let dir2 = TempDir::new("hygiene4");
    let clean2 = clean_project(&dir2);
    fs::remove_file(pjoin(&clean2, "CHANGELOG.md")).unwrap();
    assert!(has(&check(&clean2), "PDC504"));
    remove_dir(&pjoin(&clean2, "ci"));
    assert!(has(&check(&clean2), "PDC505"));
    write_text(&pjoin(&clean2, ".github/workflows/ci.yml"), "name: CI\n");
    assert!(!has(&check(&clean2), "PDC505"));
}

fn remove_dir(path: &str) {
    let _ = fs::remove_dir_all(path);
}

// ---------------------------------------------------------------- config & warnings
#[test]
fn test_disable_config_and_cli_disable() {
    let dir = TempDir::new("disable");
    let clean = clean_or_panic(&dir);
    fs::remove_file(pjoin(&clean, ".python-version")).unwrap();
    fs::remove_file(pjoin(&clean, "CHANGELOG.md")).unwrap();
    let ids = rule_ids(&check(&clean));
    assert!(ids.contains(&"PDC201".to_string()));
    assert!(ids.contains(&"PDC504".to_string()));
    append_to(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "\n[tool.pyproject-doctor]\ndisable = [\"PDC201\", \"missing-changelog\"]\n",
    );
    let result = check(&clean);
    assert!(!has(&result, "PDC201"));
    assert!(!has(&result, "PDC504"));
    assert_eq!(result.disabled, vec!["PDC201", "PDC504"]);

    write_text(&pjoin(&clean, "CHANGELOG.md"), "# c\n");
    let result2 = check_opts(&clean, &["PDC201".to_string()], "medium");
    assert_eq!(result2.disabled, vec!["PDC201", "PDC504"]);
    assert!(!has(&result2, "PDC201"));
}

#[test]
fn test_unknown_disable_and_bad_config_produce_warnings() {
    let dir = TempDir::new("warnings");
    let clean = clean_or_panic(&dir);
    append_to(
        &pjoin(&clean, CLEAN_PYPROJECT),
        "\n[tool.pyproject-doctor]\ndisable = [\"PDC999\"]\n",
    );
    let result = check(&clean);
    assert!(result.warnings.iter().any(|w| w.contains("PDC999")));
    assert!(result.findings.is_empty());

    let dir2 = TempDir::new("warnings2");
    let clean2 = clean_project(&dir2);
    append_to(
        &pjoin(&clean2, CLEAN_PYPROJECT),
        "\n[tool.pyproject-doctor]\ndisable = \"PDC201\"\nweird-key = 1\n",
    );
    let result = check(&clean2);
    assert!(result
        .warnings
        .iter()
        .any(|w| w.contains("must be a list of strings")));
    assert!(result
        .warnings
        .iter()
        .any(|w| w.contains("unknown key 'weird-key'")));
    assert!(result.findings.is_empty());

    let dir3 = TempDir::new("warnings3");
    let clean3 = clean_project(&dir3);
    append_to(
        &pjoin(&clean3, CLEAN_PYPROJECT),
        "\n[tool.pyproject-doctor]\npyproject-doctor = 1\n",
    );
    let path = pjoin(&clean3, CLEAN_PYPROJECT);
    let text = read_text(&path).replace(
        "\n[tool.pyproject-doctor]\npyproject-doctor = 1\n",
        "\n[tool]\npyproject-doctor = 1\n",
    );
    write_text(&path, &text);
    let result = check(&clean3);
    assert!(result.warnings.iter().any(|w| w.contains("not a table")));
}

#[test]
fn test_import_scan_warnings_surface_in_result() {
    let dir = TempDir::new("scanwarn");
    let clean = clean_or_panic(&dir);
    write_text(&pjoin(&clean, "src/clean_app/broken.py"), "def broken(:\n");
    let result = check(&clean);
    assert!(result.warnings.iter().any(|w| w.contains("syntax error")));
}

// ---------------------------------------------------------------- imports module
#[test]
fn test_scan_basic_imports_and_optional_try() {
    let dir = TempDir::new("scan");
    let clean = clean_or_panic(&dir);
    write_text(
        &pjoin(&clean, "src/clean_app/extra.py"),
        "import os\nfrom __future__ import annotations\nimport requests\nfrom yaml import safe_load\nfrom . import cli\nfrom .cli import fetch_status\ntry:\n    import ujson\nexcept ImportError:\n    import json\ntry:\n    import httpx\nexcept Exception as exc:\n    httpx = None\n",
    );
    let usage = scan_imports(&clean);
    assert_eq!(usage.files_scanned, 4);
    let plain: Vec<&str> = usage.imports.iter().map(|(m, _)| m.as_str()).collect();
    let opt: Vec<&str> = usage
        .optional_imports
        .iter()
        .map(|(m, _)| m.as_str())
        .collect();
    for module in ["os", "requests", "yaml"] {
        assert!(plain.contains(&module), "{module}");
    }
    for module in ["ujson", "httpx", "json"] {
        assert!(opt.contains(&module), "{module}");
    }
    assert!(!plain.contains(&"cli"));
    assert!(!usage.all_modules().contains("__future__"));
    assert!(usage
        .files_for("yaml")
        .iter()
        .any(|f| f == "src/clean_app/extra.py"));
}

#[test]
fn test_bare_except_and_skip_dirs_and_local_modules() {
    let dir = TempDir::new("scan2");
    let clean = clean_or_panic(&dir);
    write_text(
        &pjoin(&clean, "src/clean_app/bare.py"),
        "try:\n    import optional_pkg\nexcept:\n    optional_pkg = None\n",
    );
    let usage = scan_imports(&clean);
    assert!(usage
        .optional_imports
        .iter()
        .any(|(m, _)| m == "optional_pkg"));
    assert!(!usage.imports.iter().any(|(m, _)| m == "optional_pkg"));

    let dir2 = TempDir::new("scan3");
    let clean2 = clean_project(&dir2);
    write_text(
        &pjoin(&clean2, ".venv/lib/site.py"),
        "import evil_dependency\n",
    );
    write_text(
        &pjoin(&clean2, "build/gen.py"),
        "import generated_dependency\n",
    );
    let files: Vec<String> = iter_python_files(&clean2)
        .iter()
        .map(|p| p.replacen(&clean2, "", 1))
        .collect();
    assert!(files
        .iter()
        .all(|f| !f.contains(".venv") && !f.contains("build/")));
    let usage = scan_imports(&clean2);
    assert!(!usage.all_modules().contains("evil_dependency"));
    assert!(!usage.all_modules().contains("generated_dependency"));

    let local = discover_local_modules(&clean2);
    assert!(local.contains("clean_app"));
    write_text(&pjoin(&clean2, "scripts/__init__.py"), "");
    write_text(&pjoin(&clean2, "tool.py"), "");
    let local = discover_local_modules(&clean2);
    assert!(local.contains("scripts"));
    assert!(local.contains("tool"));
}

#[test]
fn test_syntax_error_is_warning_and_scan_continues() {
    let dir = TempDir::new("scan4");
    let clean = clean_or_panic(&dir);
    write_text(&pjoin(&clean, "src/clean_app/broken.py"), "def oops(:\n");
    let usage = scan_imports(&clean);
    assert_eq!(usage.files_scanned, 3);
    assert!(usage
        .warnings
        .iter()
        .any(|w| w.contains("syntax error") && w.contains("broken.py")));
}

#[test]
fn test_import_candidates_and_stdlib() {
    assert_eq!(import_candidates("pyyaml"), vec!["yaml", "pyyaml"]);
    assert!(import_candidates("pillow").contains(&"pil".to_string()));
    assert!(import_candidates("opencv-python-headless").contains(&"cv2".to_string()));
    assert!(import_candidates("beautifulsoup4").contains(&"bs4".to_string()));
    assert!(import_candidates("scikit-learn").contains(&"sklearn".to_string()));
    assert!(import_candidates("python-dateutil").contains(&"dateutil".to_string()));
    assert!(import_candidates("scikit-bio").contains(&"skbio".to_string()));
    assert_eq!(
        import_candidates("Some_Unknown.Pkg"),
        vec!["some_unknown_pkg"]
    );
    assert_eq!(import_candidates("requests"), vec!["requests"]);
    for module in [
        "os",
        "sys",
        "json",
        "pathlib",
        "dataclasses",
        "typing",
        "__future__",
    ] {
        assert!(pyproject_doctor::imports::STDLIB_MODULES.contains(&module));
    }
}

// ---------------------------------------------------------------- parser / tomllio tests
#[test]
fn test_lite_parser_handles_example_pyproject_and_uv_lock() {
    let root = repo_root();
    let pyproject_text =
        fs::read_to_string(root.join("examples/broken_project/pyproject.toml")).unwrap();
    let lite = toml::loads(&pyproject_text).unwrap();
    assert_eq!(
        lite.get("project").unwrap().get("name").unwrap().as_str(),
        Some("broken-app")
    );
    let deps = lite
        .get("project")
        .unwrap()
        .get("dependencies")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(deps[0].as_str(), Some("requests>=2.31"));
    let groups = lite.get("dependency-groups").unwrap();
    let docs = groups.get("docs").unwrap().as_array().unwrap();
    assert_eq!(docs[0].get("include-group").unwrap().as_str(), Some("doc"));

    let lock_text = fs::read_to_string(root.join("examples/clean_project/uv.lock")).unwrap();
    let lock = toml::loads(&lock_text).unwrap();
    let packages = lock.get("package").unwrap().as_array().unwrap();
    let names: Vec<&str> = packages
        .iter()
        .map(|p| p.get("name").unwrap().as_str().unwrap())
        .collect();
    assert!(names.contains(&"clean-app") && names.contains(&"requests"));
    let pkg2 = &packages[2];
    assert_eq!(
        pkg2.get("metadata")
            .unwrap()
            .get("requires-dev")
            .unwrap()
            .get("dev")
            .unwrap()
            .as_array()
            .unwrap()[0]
            .get("name")
            .unwrap()
            .as_str(),
        Some("pytest")
    );
}

#[test]
fn test_parse_error_line_and_column() {
    let err = toml::loads("[project]\nname = \n").unwrap_err();
    assert_eq!(err.line, Some(2));
    assert!(err.to_string().contains("line 2"));
    let err = toml::loads("a = 1\na = 2\n").unwrap_err();
    let msg = err.to_string().to_lowercase();
    assert!(msg.contains("duplicate key") || msg.contains("cannot overwrite"));
}

#[test]
fn test_project_load_and_error_paths() {
    let dir = TempDir::new("projload");
    let missing = dir.path().join("missing").to_str().unwrap().to_string();
    let err = load_project(&missing).err().unwrap();
    assert!(err.contains("does not exist"));
    let file = write_file(dir.path(), "file.txt", "x");
    let err = load_project(file.to_str().unwrap()).err().unwrap();
    assert!(err.contains("must be a directory"));
    let root = make_project(&dir, 2, &[("pyproject.toml", "[project]\nname = nope\n")]);
    let project = load_project(&root).unwrap();
    assert!(project.parse_error.is_some());
    assert_eq!(project.parse_error.as_ref().unwrap().line, Some(2));
    let result = run_checks(project, &[], "medium");
    assert!(result.findings.iter().any(|f| f.rule == "PDC102"));
    // display path is the normalised posix path
    let project = load_project(&format!("{root}/")).unwrap();
    assert_eq!(project.display, root);
}
