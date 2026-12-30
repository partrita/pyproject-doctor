//! Rule catalog for pyproject-doctor.

pub const SEVERITIES: [&str; 3] = ["high", "medium", "low"];

pub fn severity_rank(severity: &str) -> u8 {
    match severity {
        "low" => 1,
        "medium" => 2,
        "high" => 3,
        _ => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub id: &'static str,
    pub name: &'static str,
    pub severity: &'static str,
    pub title: &'static str,
    pub description: &'static str,
}

pub static RULES: &[Rule] = &[
    Rule {
        id: "PDC101",
        name: "missing-pyproject",
        severity: "high",
        title: "No pyproject.toml",
        description: "The target directory has no pyproject.toml; modern Python packaging and tooling expect one.",
    },
    Rule {
        id: "PDC102",
        name: "invalid-pyproject-toml",
        severity: "high",
        title: "pyproject.toml cannot be parsed",
        description: "The file is not valid TOML, so no metadata check can run.",
    },
    Rule {
        id: "PDC103",
        name: "missing-project-table",
        severity: "high",
        title: "No [project] table",
        description: "PEP 621 metadata lives in [project]; without it build tools cannot read name, version or dependencies.",
    },
    Rule {
        id: "PDC104",
        name: "poetry-metadata",
        severity: "medium",
        title: "Poetry-only metadata",
        description: "Metadata lives in [tool.poetry] instead of the standard PEP 621 [project] table.",
    },
    Rule {
        id: "PDC105",
        name: "missing-name",
        severity: "high",
        title: "Missing project name",
        description: "[project].name is required by PEP 621 and by every build backend.",
    },
    Rule {
        id: "PDC106",
        name: "missing-version",
        severity: "medium",
        title: "Missing version",
        description: "A static [project].version or dynamic = [\"version\"] is required.",
    },
    Rule {
        id: "PDC107",
        name: "missing-description",
        severity: "low",
        title: "Missing description",
        description: "[project].description is shown on PyPI and in package indexes.",
    },
    Rule {
        id: "PDC108",
        name: "missing-readme-field",
        severity: "medium",
        title: "README not wired to [project]",
        description: "A README file exists but [project].readme does not point at it.",
    },
    Rule {
        id: "PDC109",
        name: "readme-file-missing",
        severity: "medium",
        title: "README file missing",
        description: "No README file exists, or the configured readme path does not exist.",
    },
    Rule {
        id: "PDC110",
        name: "readme-too-short",
        severity: "low",
        title: "README is very short",
        description: "The README has less than 200 characters and does not explain the project.",
    },
    Rule {
        id: "PDC111",
        name: "readme-no-badges",
        severity: "low",
        title: "README has no badges",
        description: "No CI/version/Python/license badge was detected in the README.",
    },
    Rule {
        id: "PDC112",
        name: "license-field-missing",
        severity: "medium",
        title: "Missing license field",
        description: "[project].license is not set, which makes the license ambiguous for users and indexers.",
    },
    Rule {
        id: "PDC113",
        name: "license-file-missing",
        severity: "medium",
        title: "No LICENSE file",
        description: "No LICENSE/COPYING file exists in the project root.",
    },
    Rule {
        id: "PDC114",
        name: "license-path-missing",
        severity: "high",
        title: "License file reference is broken",
        description: "license = {file = ...} or license-files points at a file that does not exist.",
    },
    Rule {
        id: "PDC115",
        name: "deprecated-license-table",
        severity: "low",
        title: "Deprecated license table",
        description: "license = {text|file = ...} is deprecated by PEP 639; use an SPDX string plus license-files.",
    },
    Rule {
        id: "PDC116",
        name: "license-classifier-mismatch",
        severity: "medium",
        title: "License classifier mismatch",
        description: "The License :: classifier does not match the SPDX license id in [project].license.",
    },
    Rule {
        id: "PDC117",
        name: "missing-authors",
        severity: "low",
        title: "Missing authors",
        description: "[project].authors is empty or missing.",
    },
    Rule {
        id: "PDC118",
        name: "missing-urls",
        severity: "low",
        title: "Missing project URLs",
        description: "[project.urls] (Homepage, Repository, Issues) is missing.",
    },
    Rule {
        id: "PDC119",
        name: "requires-python-missing",
        severity: "medium",
        title: "Missing requires-python",
        description: "Without requires-python tools cannot pick a compatible Python or resolve dependencies correctly.",
    },
    Rule {
        id: "PDC120",
        name: "requires-python-invalid",
        severity: "high",
        title: "Invalid requires-python specifier",
        description: "requires-python is not a valid PEP 440 version specifier.",
    },
    Rule {
        id: "PDC121",
        name: "requires-python-no-lower-bound",
        severity: "medium",
        title: "requires-python has no lower bound",
        description: "The specifier only excludes versions; it allows everything from Python 0 upwards (add a >= minimum).",
    },
    Rule {
        id: "PDC122",
        name: "missing-build-system",
        severity: "medium",
        title: "Missing [build-system]",
        description: "A [build-system] table with requires and build-backend is needed for reproducible builds.",
    },
    Rule {
        id: "PDC123",
        name: "build-system-incomplete",
        severity: "medium",
        title: "Incomplete [build-system]",
        description: "[build-system] is missing build-backend or a non-empty requires list.",
    },
    Rule {
        id: "PDC124",
        name: "wheel-packages-missing",
        severity: "medium",
        title: "Wheel package path missing",
        description: "[tool.hatch.build.targets.wheel].packages lists a path that does not exist.",
    },
    Rule {
        id: "PDC201",
        name: "python-version-file-missing",
        severity: "low",
        title: "No .python-version file",
        description: "A .python-version pins the interpreter for uv/pyenv/CI tooling.",
    },
    Rule {
        id: "PDC202",
        name: "python-version-file-invalid",
        severity: "medium",
        title: ".python-version is malformed",
        description: "The file does not contain a parseable X.Y or X.Y.Z Python version.",
    },
    Rule {
        id: "PDC203",
        name: "python-version-mismatch",
        severity: "high",
        title: ".python-version conflicts with requires-python",
        description: "The Python version pinned in .python-version is not allowed by [project].requires-python.",
    },
    Rule {
        id: "PDC301",
        name: "invalid-dependency",
        severity: "medium",
        title: "Invalid dependency string",
        description: "A dependency entry is not a valid PEP 508 requirement.",
    },
    Rule {
        id: "PDC302",
        name: "duplicate-dependency",
        severity: "medium",
        title: "Duplicate dependency",
        description: "The same package is listed more than once in one dependency list.",
    },
    Rule {
        id: "PDC303",
        name: "self-dependency",
        severity: "high",
        title: "Project depends on itself",
        description: "The project's own name appears in its dependency list.",
    },
    Rule {
        id: "PDC304",
        name: "unpinned-dependency",
        severity: "low",
        title: "Unpinned core dependency",
        description: "A runtime dependency has no version constraint or URL.",
    },
    Rule {
        id: "PDC305",
        name: "duplicate-dev-groups",
        severity: "medium",
        title: "Duplicate dev dependency groups",
        description: "The same packages appear in both [project.optional-dependencies].dev and [dependency-groups].dev.",
    },
    Rule {
        id: "PDC306",
        name: "missing-dependency-group",
        severity: "medium",
        title: "Undefined dependency group",
        description: "A [dependency-groups] entry includes a group that is not defined.",
    },
    Rule {
        id: "PDC307",
        name: "unused-dependency",
        severity: "low",
        title: "Possibly unused core dependency",
        description: "A runtime dependency is never imported by the project's Python files (heuristic).",
    },
    Rule {
        id: "PDC308",
        name: "undeclared-import",
        severity: "medium",
        title: "Undeclared third-party import",
        description: "Project code imports a third-party module that no dependency list declares.",
    },
    Rule {
        id: "PDC309",
        name: "shadowed-dependency",
        severity: "medium",
        title: "Local module shadows a dependency",
        description: "A local module/package has the import name of a declared dependency, which shadows it at runtime.",
    },
    Rule {
        id: "PDC310",
        name: "dependency-group-cycle",
        severity: "medium",
        title: "Dependency group include cycle",
        description: "[dependency-groups] include-group references form a cycle.",
    },
    Rule {
        id: "PDC401",
        name: "uv-lock-missing",
        severity: "low",
        title: "No uv.lock",
        description: "Dependencies are declared but no uv.lock exists (only needed when the project uses uv).",
    },
    Rule {
        id: "PDC402",
        name: "uv-lock-invalid",
        severity: "high",
        title: "uv.lock cannot be parsed",
        description: "uv.lock is not valid TOML or has no [[package]] entries.",
    },
    Rule {
        id: "PDC403",
        name: "uv-lock-requires-python-drift",
        severity: "medium",
        title: "uv.lock requires-python drift",
        description: "requires-python in uv.lock differs from [project].requires-python; the lock is stale.",
    },
    Rule {
        id: "PDC404",
        name: "uv-lock-project-mismatch",
        severity: "medium",
        title: "uv.lock project version mismatch",
        description: "The project's version in pyproject.toml differs from (or is missing in) uv.lock; run uv lock.",
    },
    Rule {
        id: "PDC405",
        name: "uv-lock-stale-dependencies",
        severity: "medium",
        title: "uv.lock missing direct dependencies",
        description: "Direct dependencies from [project].dependencies are not present in uv.lock; the lock is stale.",
    },
    Rule {
        id: "PDC406",
        name: "uv-lock-missing-uv-project",
        severity: "medium",
        title: "uv.lock missing in a uv project",
        description: "The project uses uv ([tool.uv], docs or CI run uv commands) but no uv.lock lockfile exists.",
    },
    Rule {
        id: "PDC501",
        name: "missing-gitignore",
        severity: "low",
        title: "No .gitignore",
        description: "The repository has no .gitignore, so virtualenvs and caches can be committed.",
    },
    Rule {
        id: "PDC502",
        name: "gitignore-incomplete",
        severity: "low",
        title: ".gitignore misses common patterns",
        description: ".gitignore does not ignore __pycache__/ or .venv/.",
    },
    Rule {
        id: "PDC503",
        name: "missing-tests",
        severity: "low",
        title: "No tests found",
        description: "There is no tests/ directory and no test_*.py file.",
    },
    Rule {
        id: "PDC504",
        name: "missing-changelog",
        severity: "low",
        title: "No CHANGELOG",
        description: "No CHANGELOG.md (or HISTORY) was found in the project root.",
    },
    Rule {
        id: "PDC505",
        name: "missing-ci-config",
        severity: "low",
        title: "No CI configuration",
        description: "No GitHub Actions, GitLab CI or ci/ workflow template was found.",
    },
];

pub fn lookup_rule_by_id(token: &str) -> Option<&'static Rule> {
    let cleaned = crate::pytext::py_strip(token);
    let upper = cleaned.to_uppercase();
    RULES.iter().find(|rule| rule.id == upper)
}

pub fn lookup_rule(token: &str) -> Option<&'static Rule> {
    let cleaned = crate::pytext::py_strip(token);
    if let Some(rule) = lookup_rule_by_id(cleaned) {
        return Some(rule);
    }
    RULES.iter().find(|rule| rule.name == cleaned)
}

pub fn rule_by_id(rule_id: &str) -> &'static Rule {
    RULES
        .iter()
        .find(|rule| rule.id == rule_id)
        .unwrap_or_else(|| panic!("unknown rule id {rule_id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_ids_and_names_are_unique() {
        let mut ids: Vec<&str> = RULES.iter().map(|r| r.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), RULES.len());
        let mut names: Vec<&str> = RULES.iter().map(|r| r.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), RULES.len());
        assert_eq!(RULES.len(), 48);
    }

    #[test]
    fn rule_id_format_and_severity() {
        for rule in RULES {
            assert!(rule.id.starts_with("PDC"), "{}", rule.id);
            assert_eq!(rule.id.len(), 6);
            assert!(rule.id[3..].chars().all(|c| c.is_ascii_digit()));
            assert!(SEVERITIES.contains(&rule.severity));
            assert!(!rule.title.is_empty());
            assert!(!rule.description.is_empty());
        }
    }

    #[test]
    fn registry_lookups() {
        assert_eq!(rule_by_id("PDC101").name, "missing-pyproject");
        assert_eq!(lookup_rule("pdc107").map(|r| r.id), Some("PDC107"));
        assert_eq!(
            lookup_rule("readme-too-short").map(|r| r.id),
            Some("PDC110")
        );
        assert!(lookup_rule("PDC999").is_none());
        assert!(lookup_rule("no-such-rule").is_none());
        assert!(lookup_rule("").is_none());
    }

    #[test]
    fn all_rule_groups_present() {
        for prefix in ["PDC1", "PDC2", "PDC3", "PDC4", "PDC5"] {
            assert!(RULES.iter().any(|r| r.id.starts_with(prefix)), "{prefix}");
        }
    }
}
