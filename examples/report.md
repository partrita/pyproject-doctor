# pyproject-doctor report

- **Tool**: pyproject-doctor 0.2.0
- **Target**: `examples/broken_project`
- **Result**: **FAIL** (fail-on `medium`) · 3 Python file(s) scanned · TOML parser `toml-lite`

## Summary

| Severity | Count |
|---|---:|
| high | 2 |
| medium | 12 |
| low | 14 |
| **total** | **28** |

## Rules triggered

| Rule | Name | Severity | Count | Title |
|---|---|---|---:|---|
| `PDC203` | `python-version-mismatch` | high | 1 | .python-version conflicts with requires-python |
| `PDC303` | `self-dependency` | high | 1 | Project depends on itself |
| `PDC108` | `missing-readme-field` | medium | 1 | README not wired to [project] |
| `PDC113` | `license-file-missing` | medium | 1 | No LICENSE file |
| `PDC124` | `wheel-packages-missing` | medium | 1 | Wheel package path missing |
| `PDC301` | `invalid-dependency` | medium | 1 | Invalid dependency string |
| `PDC302` | `duplicate-dependency` | medium | 1 | Duplicate dependency |
| `PDC305` | `duplicate-dev-groups` | medium | 1 | Duplicate dev dependency groups |
| `PDC306` | `missing-dependency-group` | medium | 1 | Undefined dependency group |
| `PDC308` | `undeclared-import` | medium | 2 | Undeclared third-party import |
| `PDC403` | `uv-lock-requires-python-drift` | medium | 1 | uv.lock requires-python drift |
| `PDC404` | `uv-lock-project-mismatch` | medium | 1 | uv.lock project version mismatch |
| `PDC405` | `uv-lock-stale-dependencies` | medium | 1 | uv.lock missing direct dependencies |
| `PDC110` | `readme-too-short` | low | 1 | README is very short |
| `PDC111` | `readme-no-badges` | low | 1 | README has no badges |
| `PDC115` | `deprecated-license-table` | low | 1 | Deprecated license table |
| `PDC117` | `missing-authors` | low | 1 | Missing authors |
| `PDC118` | `missing-urls` | low | 1 | Missing project URLs |
| `PDC304` | `unpinned-dependency` | low | 2 | Unpinned core dependency |
| `PDC307` | `unused-dependency` | low | 3 | Possibly unused core dependency |
| `PDC502` | `gitignore-incomplete` | low | 1 | .gitignore misses common patterns |
| `PDC503` | `missing-tests` | low | 1 | No tests found |
| `PDC504` | `missing-changelog` | low | 1 | No CHANGELOG |
| `PDC505` | `missing-ci-config` | low | 1 | No CI configuration |

## Findings

### high · `PDC203` python-version-mismatch — `.python-version:1`

.python-version pins Python 3.10, but requires-python ">=3.11" does not allow 3.10

**Fix**: either set .python-version to a version allowed by requires-python (for example 3.11), or relax requires-python so it includes 3.10 (e.g. ">=3.10")

### high · `PDC303` self-dependency — `pyproject.toml:18`

the project depends on itself ('broken-app>=1.0')

**Fix**: remove 'broken-app' from the dependencies - it is the package built from this pyproject.toml

### medium · `PDC108` missing-readme-field — `pyproject.toml:5`

a README file exists (README.md) but [project].readme is not set

**Fix**: add readme = "README.md" under [project]

### medium · `PDC113` license-file-missing — `LICENSE`

no LICENSE/COPYING file found in the project root

**Fix**: add a LICENSE file (for example the MIT license text) to the repository root

### medium · `PDC124` wheel-packages-missing — `pyproject.toml:29`

[tool.hatch.build.targets.wheel].packages entry 'src/missing_pkg' does not exist

**Fix**: fix the path (src layout: "src/<package>") or create the package directory

### medium · `PDC301` invalid-dependency — `pyproject.toml:17`

[project].dependencies: invalid requirement 'flask >= ': invalid specifier clause '>='

**Fix**: rewrite it as a valid PEP 508 requirement, e.g. "package>=1.0"

### medium · `PDC302` duplicate-dependency — `pyproject.toml:12`

package 'requests' is listed 2 times in [project].dependencies: "requests>=2.31", "Requests>=2.31"

**Fix**: keep one entry (merge the constraints) and remove the duplicate 'requests>=2.31'

### medium · `PDC305` duplicate-dev-groups — `pyproject.toml:22`

packages listed in both [project.optional-dependencies].dev and [dependency-groups].dev: pytest

**Fix**: pick one convention: PEP 735 [dependency-groups].dev (used by uv) or the dev extra

### medium · `PDC306` missing-dependency-group — `pyproject.toml:26`

[dependency-groups].docs includes undefined group 'doc'

**Fix**: define doc = [...] under [dependency-groups] or fix the include-group name

### medium · `PDC308` undeclared-import — `src/broken_app/main.py`

module 'httpx' is imported (src/broken_app/main.py) but no dependency declares it

**Fix**: add the package that provides "httpx" to [project].dependencies (or the appropriate optional group), or remove the import; silence with [tool.pyproject-doctor].undeclared-ignore = ["httpx"]

### medium · `PDC308` undeclared-import — `src/broken_app/main.py`

module 'yaml' is imported (src/broken_app/main.py) but no dependency declares it

**Fix**: add the package that provides "yaml" to [project].dependencies (or the appropriate optional group), or remove the import; silence with [tool.pyproject-doctor].undeclared-ignore = ["yaml"]

### medium · `PDC403` uv-lock-requires-python-drift — `uv.lock:2`

uv.lock requires-python ">=3.9" differs from [project].requires-python ">=3.11"

**Fix**: run `uv lock` to refresh the lockfile

### medium · `PDC404` uv-lock-project-mismatch — `uv.lock:6`

pyproject version 0.2.0 differs from uv.lock version 0.0.9 for 'broken-app'

**Fix**: run `uv lock` to refresh the lockfile

### medium · `PDC405` uv-lock-stale-dependencies — `uv.lock`

direct dependencies missing from uv.lock: pandas, numpy, rich

**Fix**: run `uv lock` (or `uv add`) so the lockfile matches [project].dependencies

### low · `PDC110` readme-too-short — `README.md:1`

README.md has only 73 character(s) - too short to explain the project

**Fix**: add a one-line pitch, install instructions and a usage example

### low · `PDC111` readme-no-badges — `README.md:1`

README.md contains no badges (CI / version / Python / license)

**Fix**: add shields.io or GitHub Actions badges at the top of the README

### low · `PDC115` deprecated-license-table — `pyproject.toml:10`

license = { ... } table is deprecated by PEP 639

**Fix**: use an SPDX string instead: license = "MIT" and license-files = ["LICENSE"]

### low · `PDC117` missing-authors — `pyproject.toml`

[project].authors is missing or empty

**Fix**: add authors = [{ name = "Your Name", email = "you@example.com" }]

### low · `PDC118` missing-urls — `pyproject.toml`

[project.urls] is missing

**Fix**: add [project.urls] with Homepage / Repository / Issues links

### low · `PDC304` unpinned-dependency — `pyproject.toml:14`

runtime dependency 'pandas' has no version constraint

**Fix**: add a compatible range, e.g. "pandas>=1.0" (or "pandas>=1.0,<2")

### low · `PDC304` unpinned-dependency — `pyproject.toml:16`

runtime dependency 'rich' has no version constraint

**Fix**: add a compatible range, e.g. "rich>=1.0" (or "rich>=1.0,<2")

### low · `PDC307` unused-dependency — `pyproject.toml:14`

'pandas' is declared in [project].dependencies but no import of 'pandas' was found in 3 Python file(s)

**Fix**: remove it from [project].dependencies if unused, or keep it (CLI/plugin-only dependency) and add "pandas" to [tool.pyproject-doctor].unused-ignore

### low · `PDC307` unused-dependency — `pyproject.toml:15`

'numpy' is declared in [project].dependencies but no import of 'numpy' was found in 3 Python file(s)

**Fix**: remove it from [project].dependencies if unused, or keep it (CLI/plugin-only dependency) and add "numpy" to [tool.pyproject-doctor].unused-ignore

### low · `PDC307` unused-dependency — `pyproject.toml:16`

'rich' is declared in [project].dependencies but no import of 'rich' was found in 3 Python file(s)

**Fix**: remove it from [project].dependencies if unused, or keep it (CLI/plugin-only dependency) and add "rich" to [tool.pyproject-doctor].unused-ignore

### low · `PDC502` gitignore-incomplete — `.gitignore`

.gitignore is missing common patterns: __pycache__/, .venv/

**Fix**: add __pycache__/, .venv/ to .gitignore

### low · `PDC503` missing-tests — `tests`

no tests/ directory or test_*.py files found

**Fix**: add a tests/ directory with pytest tests (e.g. tests/test_cli.py)

### low · `PDC504` missing-changelog — `CHANGELOG.md`

no CHANGELOG file found in the project root

**Fix**: add CHANGELOG.md following Keep a Changelog

### low · `PDC505` missing-ci-config — `ci/ci.yml`

no CI configuration found (.github/workflows, ci/, .gitlab-ci.yml)

**Fix**: add .github/workflows/ci.yml or keep a template in ci/ci.yml
