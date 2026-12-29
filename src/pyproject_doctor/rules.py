"""Rule catalog for pyproject-doctor."""

from __future__ import annotations

from dataclasses import dataclass

SEVERITIES = ("high", "medium", "low")
SEVERITY_RANK = {"low": 1, "medium": 2, "high": 3}


@dataclass(frozen=True)
class Rule:
    id: str
    name: str
    severity: str
    title: str
    description: str


def _r(rule_id: str, name: str, severity: str, title: str, description: str) -> Rule:
    return Rule(id=rule_id, name=name, severity=severity, title=title, description=description)


RULES: tuple[Rule, ...] = (
    # --- PDC1xx: pyproject.toml metadata & packaging -------------------------
    _r("PDC101", "missing-pyproject", "high", "No pyproject.toml",
       "The target directory has no pyproject.toml; modern Python packaging and tooling expect one."),
    _r("PDC102", "invalid-pyproject-toml", "high", "pyproject.toml cannot be parsed",
       "The file is not valid TOML, so no metadata check can run."),
    _r("PDC103", "missing-project-table", "high", "No [project] table",
       "PEP 621 metadata lives in [project]; without it build tools cannot read name, version or dependencies."),
    _r("PDC104", "poetry-metadata", "medium", "Poetry-only metadata",
       "Metadata lives in [tool.poetry] instead of the standard PEP 621 [project] table."),
    _r("PDC105", "missing-name", "high", "Missing project name",
       "[project].name is required by PEP 621 and by every build backend."),
    _r("PDC106", "missing-version", "medium", "Missing version",
       "A static [project].version or dynamic = [\"version\"] is required."),
    _r("PDC107", "missing-description", "low", "Missing description",
       "[project].description is shown on PyPI and in package indexes."),
    _r("PDC108", "missing-readme-field", "medium", "README not wired to [project]",
       "A README file exists but [project].readme does not point at it."),
    _r("PDC109", "readme-file-missing", "medium", "README file missing",
       "No README file exists, or the configured readme path does not exist."),
    _r("PDC110", "readme-too-short", "low", "README is very short",
       "The README has less than 200 characters and does not explain the project."),
    _r("PDC111", "readme-no-badges", "low", "README has no badges",
       "No CI/version/Python/license badge was detected in the README."),
    _r("PDC112", "license-field-missing", "medium", "Missing license field",
       "[project].license is not set, which makes the license ambiguous for users and indexers."),
    _r("PDC113", "license-file-missing", "medium", "No LICENSE file",
       "No LICENSE/COPYING file exists in the project root."),
    _r("PDC114", "license-path-missing", "high", "License file reference is broken",
       "license = {file = ...} or license-files points at a file that does not exist."),
    _r("PDC115", "deprecated-license-table", "low", "Deprecated license table",
       "license = {text|file = ...} is deprecated by PEP 639; use an SPDX string plus license-files."),
    _r("PDC116", "license-classifier-mismatch", "medium", "License classifier mismatch",
       "The License :: classifier does not match the SPDX license id in [project].license."),
    _r("PDC117", "missing-authors", "low", "Missing authors",
       "[project].authors is empty or missing."),
    _r("PDC118", "missing-urls", "low", "Missing project URLs",
       "[project.urls] (Homepage, Repository, Issues) is missing."),
    _r("PDC119", "requires-python-missing", "medium", "Missing requires-python",
       "Without requires-python tools cannot pick a compatible Python or resolve dependencies correctly."),
    _r("PDC120", "requires-python-invalid", "high", "Invalid requires-python specifier",
       "requires-python is not a valid PEP 440 version specifier."),
    _r("PDC121", "requires-python-no-lower-bound", "medium", "requires-python has no lower bound",
       "The specifier only excludes versions; it allows everything from Python 0 upwards (add a >= minimum)."),
    _r("PDC122", "missing-build-system", "medium", "Missing [build-system]",
       "A [build-system] table with requires and build-backend is needed for reproducible builds."),
    _r("PDC123", "build-system-incomplete", "medium", "Incomplete [build-system]",
       "[build-system] is missing build-backend or a non-empty requires list."),
    _r("PDC124", "wheel-packages-missing", "medium", "Wheel package path missing",
       "[tool.hatch.build.targets.wheel].packages lists a path that does not exist."),
    # --- PDC2xx: Python version files ----------------------------------------
    _r("PDC201", "python-version-file-missing", "low", "No .python-version file",
       "A .python-version pins the interpreter for uv/pyenv/CI tooling."),
    _r("PDC202", "python-version-file-invalid", "medium", ".python-version is malformed",
       "The file does not contain a parseable X.Y or X.Y.Z Python version."),
    _r("PDC203", "python-version-mismatch", "high", ".python-version conflicts with requires-python",
       "The Python version pinned in .python-version is not allowed by [project].requires-python."),
    # --- PDC3xx: dependencies ------------------------------------------------
    _r("PDC301", "invalid-dependency", "medium", "Invalid dependency string",
       "A dependency entry is not a valid PEP 508 requirement."),
    _r("PDC302", "duplicate-dependency", "medium", "Duplicate dependency",
       "The same package is listed more than once in one dependency list."),
    _r("PDC303", "self-dependency", "high", "Project depends on itself",
       "The project's own name appears in its dependency list."),
    _r("PDC304", "unpinned-dependency", "low", "Unpinned core dependency",
       "A runtime dependency has no version constraint or URL."),
    _r("PDC305", "duplicate-dev-groups", "medium", "Duplicate dev dependency groups",
       "The same packages appear in both [project.optional-dependencies].dev and [dependency-groups].dev."),
    _r("PDC306", "missing-dependency-group", "medium", "Undefined dependency group",
       "A [dependency-groups] entry includes a group that is not defined."),
    _r("PDC307", "unused-dependency", "low", "Possibly unused core dependency",
       "A runtime dependency is never imported by the project's Python files (heuristic)."),
    _r("PDC308", "undeclared-import", "medium", "Undeclared third-party import",
       "Project code imports a third-party module that no dependency list declares."),
    _r("PDC309", "shadowed-dependency", "medium", "Local module shadows a dependency",
       "A local module/package has the import name of a declared dependency, which shadows it at runtime."),
    _r("PDC310", "dependency-group-cycle", "medium", "Dependency group include cycle",
       "[dependency-groups] include-group references form a cycle."),
    # --- PDC4xx: uv.lock -----------------------------------------------------
    _r("PDC401", "uv-lock-missing", "low", "No uv.lock",
       "Dependencies are declared but no uv.lock exists (only needed when the project uses uv)."),
    _r("PDC402", "uv-lock-invalid", "high", "uv.lock cannot be parsed",
       "uv.lock is not valid TOML or has no [[package]] entries."),
    _r("PDC403", "uv-lock-requires-python-drift", "medium", "uv.lock requires-python drift",
       "requires-python in uv.lock differs from [project].requires-python; the lock is stale."),
    _r("PDC404", "uv-lock-project-mismatch", "medium", "uv.lock project version mismatch",
       "The project's version in pyproject.toml differs from (or is missing in) uv.lock; run uv lock."),
    _r("PDC405", "uv-lock-stale-dependencies", "medium", "uv.lock missing direct dependencies",
       "Direct dependencies from [project].dependencies are not present in uv.lock; the lock is stale."),
    _r("PDC406", "uv-lock-missing-uv-project", "medium", "uv.lock missing in a uv project",
       "The project uses uv ([tool.uv], docs or CI run uv commands) but no uv.lock lockfile exists."),
    # --- PDC5xx: repository hygiene ------------------------------------------
    _r("PDC501", "missing-gitignore", "low", "No .gitignore",
       "The repository has no .gitignore, so virtualenvs and caches can be committed."),
    _r("PDC502", "gitignore-incomplete", "low", ".gitignore misses common patterns",
       ".gitignore does not ignore __pycache__/ or .venv/."),
    _r("PDC503", "missing-tests", "low", "No tests found",
       "There is no tests/ directory and no test_*.py file."),
    _r("PDC504", "missing-changelog", "low", "No CHANGELOG",
       "No CHANGELOG.md (or HISTORY) was found in the project root."),
    _r("PDC505", "missing-ci-config", "low", "No CI configuration",
       "No GitHub Actions, GitLab CI or ci/ workflow template was found."),
)

RULES_BY_ID: dict[str, Rule] = {rule.id: rule for rule in RULES}
RULES_BY_NAME: dict[str, Rule] = {rule.name: rule for rule in RULES}


def lookup_rule(token: str) -> Rule | None:
    """Resolve a rule id (PDC107) or rule name (missing-description)."""
    cleaned = token.strip()
    if cleaned.upper() in RULES_BY_ID:
        return RULES_BY_ID[cleaned.upper()]
    return RULES_BY_NAME.get(cleaned)
