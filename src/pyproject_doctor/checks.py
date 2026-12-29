"""All pyproject-doctor checks and the engine that runs them."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path

from . import tomlio
from .imports import (
    STDLIB_MODULES,
    discover_local_modules,
    import_candidates,
    iter_python_files,
    scan_imports,
)
from .project import Project, find_line
from .requirements import Requirement, RequirementError, normalize_name, parse_requirement
from .rules import RULES_BY_ID, SEVERITY_RANK, lookup_rule
from .specifiers import (
    SpecifierError,
    SpecifierSet,
    normalize_specifier_text,
    parse_specifier,
)
from .tomlio import TomlParseError

SPDX_CLASSIFIER_HINTS: dict[str, str] = {
    "MIT": "MIT License",
    "Apache-2.0": "Apache Software License",
    "BSD-2-Clause": "BSD License",
    "BSD-3-Clause": "BSD License",
    "GPL-2.0-only": "GNU General Public License v2",
    "GPL-2.0-or-later": "GNU General Public License v2",
    "GPL-3.0-only": "GNU General Public License v3",
    "GPL-3.0-or-later": "GNU General Public License v3",
    "LGPL-2.1-only": "GNU Lesser General Public License v2",
    "LGPL-3.0-only": "GNU Lesser General Public License v3",
    "AGPL-3.0-only": "GNU Affero General Public License v3",
    "MPL-2.0": "Mozilla Public License 2.0",
    "ISC": "ISC License",
    "Unlicense": "The Unlicense",
}

_BADGE_RE = re.compile(
    r"!\[[^\]]*\]\([^)]*(?:shields\.io|badge|badgen|actions/workflows|codecov|coveralls|travis)"
    r"|<img[^>]+(?:shields\.io|badge|actions/workflows)",
    re.IGNORECASE,
)


@dataclass(frozen=True)
class Finding:
    rule: str
    name: str
    severity: str
    title: str
    message: str
    path: str
    line: int | None = None
    hint: str = ""


@dataclass
class CheckResult:
    findings: list[Finding]
    stats: dict[str, object] = field(default_factory=dict)
    warnings: list[str] = field(default_factory=list)
    disabled: list[str] = field(default_factory=list)
    fail_on: str = "medium"
    status: str = "PASS"

    def count_by_severity(self) -> dict[str, int]:
        counts = {"high": 0, "medium": 0, "low": 0}
        for finding in self.findings:
            counts[finding.severity] += 1
        return counts


@dataclass
class _Deps:
    core: list[Requirement] = field(default_factory=list)
    extras: dict[str, list[Requirement]] = field(default_factory=dict)
    groups: dict[str, list[Requirement]] = field(default_factory=dict)
    includes: dict[str, list[str]] = field(default_factory=dict)

    @property
    def all_reqs(self) -> list[Requirement]:
        result = list(self.core)
        for items in self.extras.values():
            result.extend(items)
        for items in self.groups.values():
            result.extend(items)
        return result

    @property
    def has_any(self) -> bool:
        return bool(self.core or any(self.extras.values()) or any(self.groups.values()))


def finding_sort_key(finding: Finding) -> tuple:
    return (-SEVERITY_RANK[finding.severity], finding.rule, finding.path, finding.line or 0, finding.message)


def _find_group_cycle(graph: dict[str, list[str]]) -> list[str] | None:
    state: dict[str, int] = {}
    stack: list[str] = []

    def dfs(node: str) -> list[str] | None:
        state[node] = 1
        stack.append(node)
        for nxt in graph.get(node, []):
            if nxt not in graph:
                continue
            if state.get(nxt) == 1:
                return stack[stack.index(nxt) :] + [nxt]
            if state.get(nxt, 0) == 0:
                cycle = dfs(nxt)
                if cycle:
                    return cycle
        stack.pop()
        state[node] = 2
        return None

    for node in graph:
        if state.get(node, 0) == 0:
            cycle = dfs(node)
            if cycle:
                return cycle
    return None


class _Doctor:
    def __init__(self, project: Project, extra_disable: tuple[str, ...] = ()):
        self.p = project
        self.py: dict = project.pyproject if isinstance(project.pyproject, dict) else {}
        self.text = project.pyproject_text
        self.target = project.target
        self.findings: list[Finding] = []
        self.warnings: list[str] = list(project.config.warnings)
        self.disabled: set[str] = set()
        self.stats: dict[str, object] = {}
        self.requires_python_spec: SpecifierSet | None = None
        self.requires_python_raw: str | None = None
        self.project_name: str | None = None
        self.deps = _Deps()
        for token in (*project.config.disable, *extra_disable):
            rule = lookup_rule(token)
            if rule is None:
                self.warnings.append(f"disable: unknown rule '{token}'")
            else:
                self.disabled.add(rule.id)

    # ------------------------------------------------------------------ utils
    def add(self, rule_id: str, message: str, path: str = "pyproject.toml", line: int | None = None, hint: str = "") -> None:
        if rule_id in self.disabled:
            return
        rule = RULES_BY_ID[rule_id]
        self.findings.append(
            Finding(
                rule=rule.id,
                name=rule.name,
                severity=rule.severity,
                title=rule.title,
                message=message,
                path=path,
                line=line,
                hint=hint,
            )
        )

    def _safe_read(self, path: Path) -> str | None:
        try:
            return path.read_text(encoding="utf-8-sig")
        except (OSError, UnicodeDecodeError):
            return None

    def _path_or_glob_exists(self, pattern: str) -> bool:
        try:
            if (self.target / pattern).exists():
                return True
            return any(self.target.glob(pattern))
        except (ValueError, OSError):
            return False

    def _root_file_starting(self, prefixes: tuple[str, ...]) -> Path | None:
        for entry in sorted(self.target.iterdir()):
            if entry.is_file() and entry.name.lower().startswith(prefixes):
                return entry
        return None

    def _project(self) -> dict:
        project = self.py.get("project")
        return project if isinstance(project, dict) else {}

    # ------------------------------------------------------------------ engine
    def run(self, fail_on: str) -> CheckResult:
        self._check_repo_hygiene()
        if not self.p.has_pyproject:
            self.add(
                "PDC101",
                "no pyproject.toml found in the target directory",
                "pyproject.toml",
                hint=(
                    "add a pyproject.toml such as:\n"
                    '[build-system]\nrequires = ["hatchling>=1.25"]\nbuild-backend = "hatchling.build"\n\n'
                    '[project]\nname = "my-package"\nversion = "0.1.0"\nrequires-python = ">=3.10"'
                ),
            )
            return self._finish(fail_on)
        if self.p.parse_error is not None:
            error = self.p.parse_error
            self.add(
                "PDC102",
                f"pyproject.toml is not valid TOML: {error.message}",
                "pyproject.toml",
                line=error.line,
                hint="fix the TOML syntax error at the reported line; `python -m tomllib pyproject.toml` (3.11+) shows the same message",
            )
            return self._finish(fail_on)

        has_project = self._check_project_metadata()
        self._check_build_system()
        self._check_python_version_file()
        if has_project:
            self._collect_dependencies()
            self._check_dependency_rules()
            self._check_import_rules()
            self._check_uv_lock()
        return self._finish(fail_on)

    def _finish(self, fail_on: str) -> CheckResult:
        findings = sorted(self.findings, key=finding_sort_key)
        threshold = SEVERITY_RANK[fail_on]
        status = "FAIL" if any(SEVERITY_RANK[f.severity] >= threshold for f in findings) else "PASS"
        stats = dict(self.stats)
        stats.setdefault("python_files", 0)
        stats.setdefault("imports", 0)
        stats.setdefault("dependencies", 0)
        stats.setdefault("optional_dependencies", 0)
        stats.setdefault("dependency_groups", 0)
        stats.setdefault("uv_lock_packages", 0)
        stats["toml_parser"] = self.p.toml_parser
        return CheckResult(
            findings=findings,
            stats=stats,
            warnings=list(self.warnings),
            disabled=sorted(self.disabled),
            fail_on=fail_on,
            status=status,
        )

    # ------------------------------------------------------------------ metadata
    def _check_project_metadata(self) -> bool:
        py = self.py
        project = self._project()
        if not project:
            tool = py.get("tool") if isinstance(py.get("tool"), dict) else {}
            if isinstance(tool.get("poetry"), dict):
                self.add(
                    "PDC104",
                    "metadata is declared under [tool.poetry] instead of [project]",
                    line=find_line(self.text, r"^\s*\[tool\.poetry"),
                    hint="move name/version/dependencies to the standard [project] table (PEP 621); Poetry >= 2 reads it natively",
                )
            else:
                self.add(
                    "PDC103",
                    "no [project] table found in pyproject.toml",
                    line=find_line(self.text, r"^\s*\[project\]"),
                    hint='add a [project] table with name, version, description, readme, license, requires-python and dependencies',
                )
            return False

        name = project.get("name")
        if not isinstance(name, str) or not name.strip():
            self.add("PDC105", "[project].name is missing or empty", hint='add name = "my-package" under [project]')
        else:
            self.project_name = name.strip()

        version = project.get("version")
        dynamic = project.get("dynamic") if isinstance(project.get("dynamic"), list) else []
        if (not isinstance(version, str) or not version.strip()) and "version" not in dynamic:
            self.add(
                "PDC106",
                "neither [project].version nor dynamic = [\"version\"] is set",
                hint='add version = "0.1.0" under [project], or list "version" in dynamic',
            )

        description = project.get("description")
        if not isinstance(description, str) or not description.strip():
            self.add("PDC107", "[project].description is missing", hint='add description = "One line about what the project does"')

        self._check_readme(project)
        self._check_license(project)

        authors = project.get("authors")
        if not isinstance(authors, list) or not any(
            isinstance(a, dict) and (a.get("name") or a.get("email")) for a in authors
        ):
            self.add(
                "PDC117",
                "[project].authors is missing or empty",
                hint='add authors = [{ name = "Your Name", email = "you@example.com" }]',
            )

        urls = project.get("urls")
        if not isinstance(urls, dict) or not any(isinstance(k, str) and isinstance(v, str) for k, v in urls.items()):
            self.add(
                "PDC118",
                "[project.urls] is missing",
                hint='add [project.urls] with Homepage / Repository / Issues links',
            )

        self._check_requires_python(project)
        return True

    def _check_readme(self, project: dict) -> None:
        readme_value = project.get("readme")
        readme_path: Path | None = None
        readme_text: str | None = None
        field_line = find_line(self.text, r"^\s*readme\s*=")

        if isinstance(readme_value, str) and readme_value.strip():
            candidate = self.target / readme_value
            if candidate.is_file():
                readme_path = candidate
            else:
                self.add(
                    "PDC109",
                    f"[project].readme points to '{readme_value}', but that file does not exist",
                    line=field_line,
                    hint="create the file or fix the readme path",
                )
        elif isinstance(readme_value, dict):
            file_ref = readme_value.get("file")
            text_ref = readme_value.get("text")
            if isinstance(file_ref, str) and file_ref.strip():
                candidate = self.target / file_ref
                if candidate.is_file():
                    readme_path = candidate
                else:
                    self.add(
                        "PDC109",
                        f"[project].readme.file points to '{file_ref}', but that file does not exist",
                        line=field_line,
                        hint="create the file or fix the readme path",
                    )
            elif isinstance(text_ref, str):
                readme_text = text_ref
            else:
                self.add(
                    "PDC108",
                    "[project].readme table has neither 'file' nor 'text'",
                    line=field_line,
                    hint='use readme = "README.md" instead of an incomplete table',
                )
        elif readme_value not in (None, ""):
            self.add("PDC108", "[project].readme has an unexpected value", line=field_line, hint='set readme = "README.md"')

        if readme_value in (None, ""):
            existing = self._root_file_starting(("readme",))
            if existing is not None:
                readme_path = existing
                self.add(
                    "PDC108",
                    f"a README file exists ({existing.name}) but [project].readme is not set",
                    line=find_line(self.text, r"^\s*\[project\]"),
                    hint=f'add readme = "{existing.name}" under [project]',
                )
            else:
                self.add(
                    "PDC109",
                    "no README file (README.md / README.rst) found in the project root",
                    path="README.md",
                    hint='add README.md and set readme = "README.md" under [project]',
                )

        if readme_path is not None and readme_text is None:
            readme_text = self._safe_read(readme_path)
        if readme_text is None:
            return
        rel = readme_path.relative_to(self.target).as_posix() if readme_path is not None else "pyproject.toml"
        stripped = readme_text.strip()
        if len(stripped) < 200:
            self.add(
                "PDC110",
                f"{rel} has only {len(stripped)} character(s) - too short to explain the project",
                path=rel,
                line=1,
                hint="add a one-line pitch, install instructions and a usage example",
            )
        if not _BADGE_RE.search(readme_text):
            self.add(
                "PDC111",
                f"{rel} contains no badges (CI / version / Python / license)",
                path=rel,
                line=1,
                hint="add shields.io or GitHub Actions badges at the top of the README",
            )

    def _check_license(self, project: dict) -> None:
        license_value = project.get("license")
        license_files_value = project.get("license-files")
        root_license = self._root_file_starting(("license", "licence", "copying"))
        license_line = find_line(self.text, r"^\s*license\s*=")
        project_line = find_line(self.text, r"^\s*\[project\]")

        referenced_file_ok = False
        if license_value in (None, ""):
            self.add(
                "PDC112",
                "[project].license is not set",
                line=project_line,
                hint='add an SPDX license string such as license = "MIT" under [project], plus license-files = ["LICENSE"]',
            )
        elif isinstance(license_value, dict):
            file_ref = license_value.get("file")
            self.add(
                "PDC115",
                "license = { ... } table is deprecated by PEP 639",
                line=license_line,
                hint='use an SPDX string instead: license = "MIT" and license-files = ["LICENSE"]',
            )
            if isinstance(file_ref, str) and file_ref.strip():
                if (self.target / file_ref).is_file():
                    referenced_file_ok = True
                else:
                    self.add(
                        "PDC114",
                        f"license file '{file_ref}' referenced by [project].license does not exist",
                        line=license_line,
                        hint=f"create {file_ref} or fix the license file path",
                    )
            elif "text" not in license_value:
                self.add(
                    "PDC112",
                    "[project].license table has neither 'file' nor 'text'",
                    line=license_line,
                    hint='replace it with license = "MIT"',
                )
        elif isinstance(license_value, str):
            spdx = license_value.strip()
            classifiers = project.get("classifiers") if isinstance(project.get("classifiers"), list) else []
            license_classifiers = [c for c in classifiers if isinstance(c, str) and c.startswith("License ::")]
            expected = SPDX_CLASSIFIER_HINTS.get(spdx)
            if license_classifiers and expected and not any(expected.lower() in c.lower() for c in license_classifiers):
                self.add(
                    "PDC116",
                    f"license = \"{spdx}\" does not match classifiers: {', '.join(license_classifiers)}",
                    line=license_line,
                    hint=f'align the classifier with "License :: OSI Approved :: {expected}" or update [project].license',
                )
        else:
            self.add("PDC112", "[project].license has an unexpected type", line=license_line, hint='set license = "MIT"')

        has_license_files_field = False
        if isinstance(license_files_value, list) and license_files_value:
            has_license_files_field = True
            for pattern in license_files_value:
                if isinstance(pattern, str) and pattern.strip():
                    if not self._path_or_glob_exists(pattern):
                        self.add(
                            "PDC114",
                            f"license-files pattern '{pattern}' matches no file",
                            line=find_line(self.text, r"^\s*license-files\s*="),
                            hint="fix the pattern or add the license file it points to",
                        )

        if root_license is None and not has_license_files_field and not referenced_file_ok:
            self.add(
                "PDC113",
                "no LICENSE/COPYING file found in the project root",
                path="LICENSE",
                hint="add a LICENSE file (for example the MIT license text) to the repository root",
            )

    def _check_requires_python(self, project: dict) -> None:
        raw = project.get("requires-python")
        line = find_line(self.text, r"^\s*requires-python\s*=")
        if raw is None:
            self.add(
                "PDC119",
                "[project].requires-python is not set",
                line=find_line(self.text, r"^\s*\[project\]"),
                hint='add requires-python = ">=3.10" under [project] (match the Python versions you test in CI)',
            )
            return
        if not isinstance(raw, str) or not raw.strip():
            self.add(
                "PDC120",
                f"[project].requires-python must be a non-empty string, got {raw!r}",
                line=line,
                hint='use a PEP 440 specifier such as ">=3.10"',
            )
            return
        try:
            spec = parse_specifier(raw)
        except SpecifierError as exc:
            self.add(
                "PDC120",
                f"[project].requires-python \"{raw}\" is not a valid specifier: {exc}",
                line=line,
                hint='use comma-separated PEP 440 clauses, e.g. ">=3.10,<3.14"',
            )
            return
        self.requires_python_spec = spec
        self.requires_python_raw = raw
        if not spec.has_lower_bound:
            self.add(
                "PDC121",
                f"[project].requires-python \"{raw}\" has no lower bound (it allows every older Python too)",
                line=line,
                hint='add a minimum, e.g. requires-python = ">=3.10,<3.14"',
            )

    def _check_build_system(self) -> None:
        build_system = self.py.get("build-system")
        line = find_line(self.text, r"^\s*\[build-system\]")
        if not isinstance(build_system, dict):
            self.add(
                "PDC122",
                "no [build-system] table found",
                line=line,
                hint='add:\n[build-system]\nrequires = ["hatchling>=1.25"]\nbuild-backend = "hatchling.build"',
            )
            return
        problems: list[str] = []
        requires = build_system.get("requires")
        backend = build_system.get("build-backend")
        if not isinstance(backend, str) or not backend.strip():
            problems.append("build-backend is missing")
        if not isinstance(requires, list) or not [r for r in requires if isinstance(r, str) and r.strip()]:
            problems.append("requires is empty")
        if problems:
            self.add(
                "PDC123",
                "[build-system] " + "; ".join(problems),
                line=line,
                hint='set build-backend = "hatchling.build" and requires = ["hatchling>=1.25"]',
            )

        tool = self.py.get("tool") if isinstance(self.py.get("tool"), dict) else {}
        hatch = tool.get("hatch") if isinstance(tool.get("hatch"), dict) else {}
        build = hatch.get("build") if isinstance(hatch.get("build"), dict) else {}
        targets = build.get("targets") if isinstance(build.get("targets"), dict) else {}
        wheel = targets.get("wheel") if isinstance(targets.get("wheel"), dict) else {}
        packages = wheel.get("packages")
        if isinstance(packages, list):
            for entry in packages:
                if not isinstance(entry, str) or not entry.strip():
                    continue
                if not self._path_or_glob_exists(entry):
                    self.add(
                        "PDC124",
                        f"[tool.hatch.build.targets.wheel].packages entry '{entry}' does not exist",
                        line=find_line(self.text, re.escape(entry)),
                        hint='fix the path (src layout: "src/<package>") or create the package directory',
                    )

    # ------------------------------------------------------------------ python version
    def _suggest_python(self) -> str:
        if self.requires_python_raw:
            match = re.search(r"(?:>=|~=|==|>)\s*(\d+\.\d+(?:\.\d+)?)", self.requires_python_raw)
            if match:
                return match.group(1)
        return "3.12"

    def _check_python_version_file(self) -> None:
        pv_path = self.target / ".python-version"
        if not pv_path.is_file():
            self.add(
                "PDC201",
                "no .python-version file found",
                path=".python-version",
                hint="echo 3.12 > .python-version (keep it within requires-python)",
            )
            return
        content = self._safe_read(pv_path)
        if content is None:
            self.add("PDC202", ".python-version cannot be read as text", path=".python-version", line=1, hint="write a single version such as 3.12")
            return
        pin: str | None = None
        pin_line: int | None = None
        for number, raw_line in enumerate(content.splitlines(), start=1):
            line = raw_line.strip()
            if not line or line.startswith("#"):
                continue
            pin = line
            pin_line = number
            break
        if pin is None:
            self.add("PDC202", ".python-version is empty", path=".python-version", line=1, hint="write a single version such as 3.12")
            return
        if not re.match(r"^\d+\.\d+(?:\.\d+)?$", pin):
            self.add(
                "PDC202",
                f".python-version contains '{pin}', which is not a plain version",
                path=".python-version",
                line=pin_line,
                hint="write a single X.Y or X.Y.Z version such as 3.12 (no aliases or environment names)",
            )
            return
        if self.requires_python_spec is None or self.requires_python_raw is None:
            return
        candidate = pin if pin.count(".") == 2 else pin + ".0"
        try:
            allowed = self.requires_python_spec.contains(candidate)
        except SpecifierError:
            allowed = True
        if not allowed:
            suggestion = self._suggest_python()
            self.add(
                "PDC203",
                f".python-version pins Python {pin}, but requires-python \"{self.requires_python_raw}\" does not allow {pin}",
                path=".python-version",
                line=pin_line,
                hint=(
                    f'either set .python-version to a version allowed by requires-python '
                    f'(for example {suggestion}), or relax requires-python so it includes {pin} '
                    f'(e.g. ">=3.{pin.split(".")[1]}")'
                ),
            )

    # ------------------------------------------------------------------ dependencies
    def _parse_req_list(self, items: object, scope: str) -> list[Requirement]:
        result: list[Requirement] = []
        if items is None:
            return result
        if not isinstance(items, list):
            self.add(
                "PDC301",
                f"{scope} must be a list of requirement strings",
                line=find_line(self.text, rf"^\s*{re.escape(scope.rsplit('.', 1)[-1].strip('[]'))}\s*="),
                hint='use a TOML array such as ["requests>=2.31"]',
            )
            return result
        for item in items:
            if isinstance(item, str):
                try:
                    result.append(parse_requirement(item))
                except RequirementError as exc:
                    line = find_line(self.text, re.escape(item.strip())) if item.strip() else None
                    self.add(
                        "PDC301",
                        f"{scope}: {exc}",
                        line=line,
                        hint='rewrite it as a valid PEP 508 requirement, e.g. "package>=1.0"',
                    )
            else:
                self.add(
                    "PDC301",
                    f"{scope} contains a non-string entry ({type(item).__name__})",
                    hint='use strings such as "requests>=2.31"',
                )
        return result

    def _collect_dependencies(self) -> None:
        project = self._project()
        deps = _Deps()
        deps.core = self._parse_req_list(project.get("dependencies"), "[project].dependencies")

        extras_raw = project.get("optional-dependencies")
        if extras_raw is not None:
            if not isinstance(extras_raw, dict):
                self.add(
                    "PDC301",
                    "[project].optional-dependencies must be a table of requirement lists",
                    line=find_line(self.text, r"^\s*\[project\.optional-dependencies\]"),
                    hint='declare extras like [project.optional-dependencies] with dev = ["pytest>=8"]',
                )
            else:
                for group, items in extras_raw.items():
                    deps.extras[str(group)] = self._parse_req_list(items, f"[project.optional-dependencies].{group}")

        groups_raw = self.py.get("dependency-groups")
        if groups_raw is not None:
            if not isinstance(groups_raw, dict):
                self.add(
                    "PDC301",
                    "[dependency-groups] must be a table of requirement lists",
                    line=find_line(self.text, r"^\s*\[dependency-groups\]"),
                    hint='declare [dependency-groups] groups with lists of requirement strings',
                )
            else:
                for group, items in groups_raw.items():
                    includes: list[str] = []
                    reqs: list[Requirement] = []
                    if not isinstance(items, list):
                        self.add(
                            "PDC301",
                            f"[dependency-groups].{group} must be a list",
                            hint="use a list of requirement strings or { include-group = \"other\" } entries",
                        )
                    else:
                        for item in items:
                            if isinstance(item, dict) and isinstance(item.get("include-group"), str):
                                includes.append(item["include-group"])
                            elif isinstance(item, str):
                                try:
                                    reqs.append(parse_requirement(item))
                                except RequirementError as exc:
                                    line = find_line(self.text, re.escape(item.strip())) if item.strip() else None
                                    self.add(
                                        "PDC301",
                                        f"[dependency-groups].{group}: {exc}",
                                        line=line,
                                        hint='rewrite it as a valid PEP 508 requirement, e.g. "pytest>=8.0"',
                                    )
                            else:
                                self.add(
                                    "PDC301",
                                    f"[dependency-groups].{group} contains an unsupported entry ({type(item).__name__})",
                                    hint='use requirement strings or { include-group = "name" }',
                                )
                    deps.groups[str(group)] = reqs
                    if includes:
                        deps.includes[str(group)] = includes
        self.deps = deps
        self.stats["dependencies"] = len({r.key for r in deps.core})
        self.stats["optional_dependencies"] = sum(len(v) for v in deps.extras.values())
        self.stats["dependency_groups"] = len(deps.groups)

    def _check_duplicates(self, reqs: list[Requirement], scope: str) -> None:
        counts: dict[str, int] = {}
        for req in reqs:
            counts[req.key] = counts.get(req.key, 0) + 1
        reported: set[str] = set()
        for req in reqs:
            if counts[req.key] < 2 or req.key in reported:
                continue
            reported.add(req.key)
            line = find_line(self.text, rf'["\']{re.escape(req.name)}')
            raws = []
            for item in reqs:
                if item.key == req.key and item.raw not in raws:
                    raws.append(item.raw)
            listed = ", ".join(f'"{raw}"' for raw in raws)
            self.add(
                "PDC302",
                f"package '{req.name}' is listed {counts[req.key]} times in {scope}: {listed}",
                line=line,
                hint=f"keep one entry (merge the constraints) and remove the duplicate '{req.raw}'",
            )

    def _check_dependency_rules(self) -> None:
        deps = self.deps
        pkey = normalize_name(self.project_name) if self.project_name else None

        self._check_duplicates(deps.core, "[project].dependencies")
        for group, reqs in deps.extras.items():
            self._check_duplicates(reqs, f"[project.optional-dependencies].{group}")
        for group, reqs in deps.groups.items():
            self._check_duplicates(reqs, f"[dependency-groups].{group}")

        if pkey:
            self_reported: set[str] = set()
            for scope_reqs in [deps.core, *deps.extras.values(), *deps.groups.values()]:
                for req in scope_reqs:
                    if req.key == pkey and req.key not in self_reported:
                        self_reported.add(pkey)
                        line = find_line(self.text, re.escape(req.raw)) or find_line(
                            self.text, rf'["\']{re.escape(req.name)}'
                        )
                        self.add(
                            "PDC303",
                            f"the project depends on itself ('{req.raw}')",
                            line=line,
                            hint=f"remove '{req.name}' from the dependencies - it is the package built from this pyproject.toml",
                        )

        seen_core: set[str] = set()
        for req in deps.core:
            if req.key in seen_core:
                continue
            seen_core.add(req.key)
            if not req.has_constraint:
                line = find_line(self.text, rf'["\']{re.escape(req.name)}["\']')
                self.add(
                    "PDC304",
                    f"runtime dependency '{req.name}' has no version constraint",
                    line=line,
                    hint=f'add a compatible range, e.g. "{req.name}>=1.0" (or "{req.name}>=1.0,<2")',
                )

        # PDC305 duplicate dev groups
        dev_extra = deps.extras.get("dev")
        dev_group = deps.groups.get("dev")
        if dev_extra and dev_group:
            extra_keys = {r.key: r for r in dev_extra}
            group_keys = {r.key: r for r in dev_group}
            overlap = sorted(set(extra_keys) & set(group_keys))
            if overlap:
                names = ", ".join(group_keys[k].name for k in overlap)
                self.add(
                    "PDC305",
                    f"packages listed in both [project.optional-dependencies].dev and [dependency-groups].dev: {names}",
                    line=find_line(self.text, r"^\s*dev\s*="),
                    hint="pick one convention: PEP 735 [dependency-groups].dev (used by uv) or the dev extra",
                )

        # PDC306 missing include-group
        defined_groups = set(deps.groups)
        for group, refs in deps.includes.items():
            for ref in refs:
                if ref not in defined_groups:
                    line = find_line(self.text, re.escape(f'include-group = "{ref}"'))
                    if line is None:
                        line = find_line(self.text, re.escape(f"include-group = '{ref}'"))
                    self.add(
                        "PDC306",
                        f"[dependency-groups].{group} includes undefined group '{ref}'",
                        line=line,
                        hint=f"define {ref} = [...] under [dependency-groups] or fix the include-group name",
                    )

        # PDC310 include cycle
        cycle = _find_group_cycle(deps.includes)
        if cycle:
            self.add(
                "PDC310",
                "dependency-group include cycle: " + " -> ".join(cycle),
                line=find_line(self.text, r"^\s*\[dependency-groups\]"),
                hint="remove one of the include-group references so the chain is acyclic",
            )

    def _check_import_rules(self) -> None:
        deps = self.deps
        usage = scan_imports(self.target)
        self.stats["python_files"] = usage.files_scanned
        self.stats["imports"] = len(usage.all_modules())
        self.warnings.extend(usage.warnings)

        local = discover_local_modules(self.target)
        declared_keys = {req.key for req in deps.all_reqs}
        declared_imports: set[str] = set()
        for key in declared_keys:
            declared_imports.update(import_candidates(key))
        modules_lower = {module.lower() for module in usage.all_modules()}
        ignored_unused = {normalize_name(token) for token in self.p.config.unused_ignore}
        ignored_undeclared = {token.strip().lower() for token in self.p.config.undeclared_ignore if token.strip()}
        pkey = normalize_name(self.project_name) if self.project_name else None

        if usage.files_scanned > 0:
            reported: set[str] = set()
            for req in deps.core:
                if req.key in reported:
                    continue
                reported.add(req.key)
                if req.key in ignored_unused:
                    continue
                if pkey and req.key == pkey:
                    continue  # self-dependency is reported by PDC303
                candidates = import_candidates(req.key)
                if any(candidate in modules_lower for candidate in candidates):
                    continue
                import_name = candidates[0] if len(candidates) == 1 else "/".join(candidates)
                line = find_line(self.text, rf'["\']{re.escape(req.name)}')
                self.add(
                    "PDC307",
                    f"'{req.name}' is declared in [project].dependencies but no import of "
                    f"'{import_name}' was found in {usage.files_scanned} Python file(s)",
                    line=line,
                    hint=(
                        "remove it from [project].dependencies if unused, or keep it (CLI/plugin-only dependency) "
                        f'and add "{req.key}" to [tool.pyproject-doctor].unused-ignore'
                    ),
                )

        stdlib_lower = {module.lower() for module in STDLIB_MODULES}
        for module in sorted(usage.imports):
            lower = module.lower()
            if lower in stdlib_lower or lower in local or lower in declared_imports or lower in ignored_undeclared:
                continue
            files = usage.imports[module]
            shown = ", ".join(files[:3]) + (" ..." if len(files) > 3 else "")
            self.add(
                "PDC308",
                f"module '{module}' is imported ({shown}) but no dependency declares it",
                path=files[0],
                hint=(
                    f'add the package that provides "{module}" to [project].dependencies (or the appropriate '
                    f'optional group), or remove the import; silence with '
                    f'[tool.pyproject-doctor].undeclared-ignore = ["{module}"]'
                ),
            )

        for key in sorted(declared_keys):
            if key == pkey:
                continue
            for candidate in import_candidates(key):
                if candidate in local:
                    self.add(
                        "PDC309",
                        f"local module/package '{candidate}' shadows dependency '{key}'",
                        hint="rename the local module/package, or remove the conflicting dependency",
                    )
                    break

    # ------------------------------------------------------------------ uv.lock
    def _uv_in_use(self) -> bool:
        tool = self.py.get("tool")
        if isinstance(tool, dict) and "uv" in tool:
            return True
        candidates: list[Path] = []
        for entry in self.target.iterdir():
            if entry.is_file() and entry.name.lower().startswith("readme"):
                candidates.append(entry)
        for pattern in (
            "ci/*.yml",
            "ci/*.yaml",
            ".github/workflows/*.yml",
            ".github/workflows/*.yaml",
            "Makefile",
            "justfile",
        ):
            candidates.extend(self.target.glob(pattern))
        regex = re.compile(r"\buv (?:sync|lock|run|add)\b|astral-sh/setup-uv|uv\.lock")
        for path in candidates:
            try:
                text = path.read_text(encoding="utf-8-sig", errors="ignore")
            except OSError:
                continue
            if regex.search(text):
                return True
        return False

    def _check_uv_lock(self) -> None:
        deps = self.deps
        lock_path = self.target / "uv.lock"
        if not lock_path.is_file():
            uv_hint = self._uv_in_use()
            if not deps.has_any and not uv_hint:
                return
            if uv_hint:
                self.add(
                    "PDC406",
                    "uv.lock is missing although the project uses uv ([tool.uv] or uv commands in docs/CI)",
                    path="uv.lock",
                    hint="run `uv lock` and commit uv.lock",
                )
            else:
                self.add(
                    "PDC401",
                    "no uv.lock found (dependencies are declared)",
                    path="uv.lock",
                    hint="if you use uv: run `uv lock` and commit uv.lock; otherwise ignore or disable PDC401",
                )
            return
        try:
            lock_text = lock_path.read_text(encoding="utf-8-sig")
            lock = tomlio.loads(lock_text)
        except (OSError, UnicodeDecodeError) as exc:
            self.add(
                "PDC402",
                f"uv.lock cannot be read: {exc.__class__.__name__}",
                path="uv.lock",
                hint="regenerate the lockfile with `uv lock`",
            )
            return
        except TomlParseError as exc:
            self.add(
                "PDC402",
                f"uv.lock is not valid TOML: {exc.message}",
                path="uv.lock",
                line=exc.line,
                hint="regenerate the lockfile with `uv lock`",
            )
            return
        raw_packages = lock.get("package") if isinstance(lock.get("package"), list) else []
        packages = [p for p in raw_packages if isinstance(p, dict) and isinstance(p.get("name"), str)]
        self.stats["uv_lock_packages"] = len(packages)
        if not packages:
            self.add(
                "PDC402",
                "uv.lock contains no [[package]] entries",
                path="uv.lock",
                hint="regenerate the lockfile with `uv lock`",
            )
            return

        project = self._project()
        raw = project.get("requires-python")
        lock_rp = lock.get("requires-python")
        if isinstance(raw, str) and raw.strip() and isinstance(lock_rp, str) and lock_rp.strip():
            if normalize_specifier_text(raw) != normalize_specifier_text(lock_rp):
                self.add(
                    "PDC403",
                    f"uv.lock requires-python \"{lock_rp}\" differs from [project].requires-python \"{raw}\"",
                    path="uv.lock",
                    line=find_line(lock_text, r"^\s*requires-python\s*="),
                    hint="run `uv lock` to refresh the lockfile",
                )

        tool = self.py.get("tool") if isinstance(self.py.get("tool"), dict) else {}
        tool_uv = tool.get("uv") if isinstance(tool.get("uv"), dict) else {}
        uv_package_disabled = tool_uv.get("package") is False
        project_name = project.get("name")
        project_version = project.get("version")
        if isinstance(project_name, str) and project_name.strip() and not uv_package_disabled:
            pkey = normalize_name(project_name)
            entry = next((p for p in packages if normalize_name(p["name"]) == pkey), None)
            if isinstance(project_version, str) and project_version.strip():
                if entry is None:
                    self.add(
                        "PDC404",
                        f"project '{project_name}' is not recorded in uv.lock (pyproject version {project_version})",
                        path="uv.lock",
                        hint="run `uv lock` to refresh the lockfile",
                    )
                elif isinstance(entry.get("version"), str) and entry["version"] != project_version:
                    self.add(
                        "PDC404",
                        f"pyproject version {project_version} differs from uv.lock version {entry['version']} "
                        f"for '{project_name}'",
                        path="uv.lock",
                        line=find_line(lock_text, rf'name\s*=\s*["\']{re.escape(project_name)}'),
                        hint="run `uv lock` to refresh the lockfile",
                    )

        lock_names = {normalize_name(p["name"]) for p in packages}
        missing: list[str] = []
        seen: set[str] = set()
        for req in deps.core:
            if req.key in seen:
                continue
            seen.add(req.key)
            if req.key not in lock_names:
                missing.append(req.name)
        if missing:
            self.add(
                "PDC405",
                f"direct dependencies missing from uv.lock: {', '.join(missing)}",
                path="uv.lock",
                hint="run `uv lock` (or `uv add`) so the lockfile matches [project].dependencies",
            )

    # ------------------------------------------------------------------ hygiene
    def _check_repo_hygiene(self) -> None:
        gitignore = self.target / ".gitignore"
        if not gitignore.is_file():
            self.add(
                "PDC501",
                "no .gitignore found",
                path=".gitignore",
                hint="add a .gitignore with at least __pycache__/, *.py[cod], .venv/, dist/",
            )
        else:
            text = self._safe_read(gitignore) or ""
            missing: list[str] = []
            if "__pycache__" not in text:
                missing.append("__pycache__/")
            if ".venv" not in text and "venv/" not in text and "venv" not in text.split():
                missing.append(".venv/")
            if missing:
                self.add(
                    "PDC502",
                    f".gitignore is missing common patterns: {', '.join(missing)}",
                    path=".gitignore",
                    hint=f"add {', '.join(missing)} to .gitignore",
                )

        tests_dir = self.target / "tests"
        has_tests = tests_dir.is_dir() and any(tests_dir.rglob("test*.py"))
        if not has_tests:
            has_tests = any(
                path.name.startswith("test_") or path.name.endswith("_test.py")
                for path in iter_python_files(self.target)
            )
        if not has_tests:
            self.add(
                "PDC503",
                "no tests/ directory or test_*.py files found",
                path="tests",
                hint="add a tests/ directory with pytest tests (e.g. tests/test_cli.py)",
            )

        has_changelog = any(
            entry.is_file() and entry.name.lower().startswith(("changelog", "history"))
            for entry in self.target.iterdir()
        )
        if not has_changelog:
            self.add(
                "PDC504",
                "no CHANGELOG file found in the project root",
                path="CHANGELOG.md",
                hint="add CHANGELOG.md following Keep a Changelog",
            )

        has_ci = any(
            (self.target / name).is_file()
            for name in (".gitlab-ci.yml", ".circleci/config.yml", "azure-pipelines.yml", "Jenkinsfile")
        )
        if not has_ci:
            for pattern in (".github/workflows/*.yml", ".github/workflows/*.yaml", "ci/*.yml", "ci/*.yaml"):
                if any(self.target.glob(pattern)):
                    has_ci = True
                    break
        if not has_ci:
            self.add(
                "PDC505",
                "no CI configuration found (.github/workflows, ci/, .gitlab-ci.yml)",
                path="ci/ci.yml",
                hint="add .github/workflows/ci.yml or keep a template in ci/ci.yml",
            )


def run_checks(project: Project, *, extra_disable: tuple[str, ...] = (), fail_on: str = "medium") -> CheckResult:
    """Run every enabled rule against ``project``. ``fail_on`` is one of high/medium/low."""
    return _Doctor(project, extra_disable).run(fail_on)
