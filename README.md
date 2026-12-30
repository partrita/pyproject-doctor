# pyproject-doctor

[![CI](https://github.com/partrita/pyproject-doctor/actions/workflows/ci.yml/badge.svg)](https://github.com/partrita/pyproject-doctor/actions/workflows/ci.yml)
[![GitHub release](https://img.shields.io/github/v/release/partrita/pyproject-doctor?color=blue)](https://github.com/partrita/pyproject-doctor/releases)
[![Rust 1.80+](https://img.shields.io/badge/rust-1.80%2B-orange.svg?logo=rust&logoColor=white)](Cargo.toml)
[![dependencies: none](https://img.shields.io/badge/dependencies-none-brightgreen.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow.svg)](LICENSE)

**Your `pyproject.toml` has five things wrong. Find them in a few milliseconds — with the exact fix line.**

`pyproject-doctor` is a zero-dependency Rust CLI that inspects a Python repository and reports what is broken, stale or missing in its packaging metadata:

- **`pyproject.toml`** — PEP 621 metadata (name, version, description, readme, license, authors, urls, `requires-python`), `[build-system]`, `[tool.hatch…wheel].packages`, invalid PEP 508 dependency strings, duplicate/self/unpinned dependencies, dev-group duplication, `include-group` mistakes and cycles.
- **Dependencies vs. code** — scans every `*.py` and flags **possibly unused** core dependencies, **undeclared** third-party imports (skipping `try/except ImportError` optional-import guards) and local modules that **shadow** a dependency.
- **`uv.lock`** — parse errors, `requires-python` drift, stale project version, direct dependencies missing from the lock, and a missing lockfile in a uv project.
- **`.python-version`** — malformed file, and versions that `requires-python` does not allow.
- **`LICENSE`, `README.md`, `.gitignore`, tests, changelog, CI** — missing pieces and their concrete fixes.

Every finding carries a rule id, severity (`high` / `medium` / `low`), file location, a one-line explanation and a **fix hint with the exact key or command**.

- **Single static binary, zero runtime dependencies** — pure Rust, only the `regex` crate; links statically with musl (2.2 MB stripped), no Python, no libc
- **One command, one exit code** — `0` below threshold · `1` finding at/above `--fail-on` · `2` invalid option / missing path
- **Three report formats** — terminal text, GitHub Step Summary-ready Markdown, JSON
- **Deterministic output** — no timestamps in reports, so a CI dogfood step can assert the committed examples are unchanged
- **4–6.5× faster than the Python v0.1.0** on a 2,000-module project with a 3,000-package `uv.lock` (see the benchmark below)

## Install

Download the static `x86_64-unknown-linux-musl` binary from the [latest release](https://github.com/partrita/pyproject-doctor/releases/latest):

```bash
curl -fsSL -o pyproject-doctor \
  https://github.com/partrita/pyproject-doctor/releases/download/v0.2.0/pyproject-doctor-x86_64-unknown-linux-musl
chmod +x pyproject-doctor
./pyproject-doctor version
```

Or build from source (Rust 1.80+):

```bash
cargo install --git https://github.com/partrita/pyproject-doctor --tag v0.2.0
# or from a clone:
cargo build --release            # target/release/pyproject-doctor
```

The v0.1.0 Python implementation stays available in git history at tag `v0.1.0`.

Try the bundled examples:

```bash
pyproject-doctor check examples/broken_project     # exit 1 — 28 findings (2 high, 12 medium, 14 low)
pyproject-doctor check examples/clean_project      # exit 0 — 0 findings
pyproject-doctor check examples/broken_project --format markdown --output report.md
pyproject-doctor check examples/broken_project --format json
pyproject-doctor check . --fail-on high            # only fail on high findings
pyproject-doctor rules                             # list all 48 rules
pyproject-doctor version
```

## The demo: actual output

[`examples/broken_project`](examples/broken_project) is a deliberately messy project (valid TOML, so every check runs): `.python-version` says 3.10 while `requires-python = ">=3.11"`, it depends on itself, duplicates `requests`, lists `flask >= `, declares `pandas`/`numpy`/`rich` that no file imports, imports `httpx` and `yaml` that nobody declares, ships a stale `uv.lock`, a 73-character README with no badges, a deprecated license table without a LICENSE file, no tests, no changelog and no CI.

```text
$ pyproject-doctor check examples/broken_project
pyproject-doctor 0.2.0 · target: examples/broken_project
TOML parser: toml-lite · 48 rules (0 disabled) · 3 Python file(s) scanned · 5 core dependency(ies) · 3 uv.lock package(s)

Summary: 28 finding(s) — 2 high, 12 medium, 14 low · fail-on: medium → FAIL

  PDC203  python-version-mismatch        high    x1   .python-version conflicts with requires-python
  PDC303  self-dependency                high    x1   Project depends on itself
  PDC108  missing-readme-field           medium  x1   README not wired to [project]
  PDC113  license-file-missing           medium  x1   No LICENSE file
  PDC124  wheel-packages-missing         medium  x1   Wheel package path missing
  PDC301  invalid-dependency             medium  x1   Invalid dependency string
  PDC302  duplicate-dependency           medium  x1   Duplicate dependency
  PDC305  duplicate-dev-groups           medium  x1   Duplicate dev dependency groups
  PDC306  missing-dependency-group       medium  x1   Undefined dependency group
  PDC308  undeclared-import              medium  x2   Undeclared third-party import
  PDC403  uv-lock-requires-python-drift  medium  x1   uv.lock requires-python drift
  PDC404  uv-lock-project-mismatch       medium  x1   uv.lock project version mismatch
  PDC405  uv-lock-stale-dependencies     medium  x1   uv.lock missing direct dependencies
  PDC110  readme-too-short               low     x1   README is very short
  PDC111  readme-no-badges               low     x1   README has no badges
  PDC115  deprecated-license-table       low     x1   Deprecated license table
  PDC117  missing-authors                low     x1   Missing authors
  PDC118  missing-urls                   low     x1   Missing project URLs
  PDC304  unpinned-dependency            low     x2   Unpinned core dependency
  PDC307  unused-dependency              low     x3   Possibly unused core dependency
  PDC502  gitignore-incomplete           low     x1   .gitignore misses common patterns
  PDC503  missing-tests                  low     x1   No tests found
  PDC504  missing-changelog              low     x1   No CHANGELOG
  PDC505  missing-ci-config              low     x1   No CI configuration

Findings

[high] PDC203 python-version-mismatch — .python-version:1
  .python-version pins Python 3.10, but requires-python ">=3.11" does not allow 3.10
  fix: either set .python-version to a version allowed by requires-python (for example 3.11), or relax requires-python so it includes 3.10 (e.g. ">=3.10")

[high] PDC303 self-dependency — pyproject.toml:18
  the project depends on itself ('broken-app>=1.0')
  fix: remove 'broken-app' from the dependencies - it is the package built from this pyproject.toml

[medium] PDC108 missing-readme-field — pyproject.toml:5
  a README file exists (README.md) but [project].readme is not set
  fix: add readme = "README.md" under [project]

[medium] PDC113 license-file-missing — LICENSE
  no LICENSE/COPYING file found in the project root
  fix: add a LICENSE file (for example the MIT license text) to the repository root

[medium] PDC124 wheel-packages-missing — pyproject.toml:29
  [tool.hatch.build.targets.wheel].packages entry 'src/missing_pkg' does not exist
  fix: fix the path (src layout: "src/<package>") or create the package directory

[medium] PDC301 invalid-dependency — pyproject.toml:17
  [project].dependencies: invalid requirement 'flask >= ': invalid specifier clause '>='
  fix: rewrite it as a valid PEP 508 requirement, e.g. "package>=1.0"

[medium] PDC302 duplicate-dependency — pyproject.toml:12
  package 'requests' is listed 2 times in [project].dependencies: "requests>=2.31", "Requests>=2.31"
  fix: keep one entry (merge the constraints) and remove the duplicate 'requests>=2.31'

[medium] PDC305 duplicate-dev-groups — pyproject.toml:22
  packages listed in both [project.optional-dependencies].dev and [dependency-groups].dev: pytest
  fix: pick one convention: PEP 735 [dependency-groups].dev (used by uv) or the dev extra

[medium] PDC306 missing-dependency-group — pyproject.toml:26
  [dependency-groups].docs includes undefined group 'doc'
  fix: define doc = [...] under [dependency-groups] or fix the include-group name

[medium] PDC308 undeclared-import — src/broken_app/main.py
  module 'httpx' is imported (src/broken_app/main.py) but no dependency declares it
  fix: add the package that provides "httpx" to [project].dependencies (or the appropriate optional group), or remove the import; silence with [tool.pyproject-doctor].undeclared-ignore = ["httpx"]

[medium] PDC308 undeclared-import — src/broken_app/main.py
  module 'yaml' is imported (src/broken_app/main.py) but no dependency declares it
  fix: add the package that provides "yaml" to [project].dependencies (or the appropriate optional group), or remove the import; silence with [tool.pyproject-doctor].undeclared-ignore = ["yaml"]

[medium] PDC403 uv-lock-requires-python-drift — uv.lock:2
  uv.lock requires-python ">=3.9" differs from [project].requires-python ">=3.11"
  fix: run `uv lock` to refresh the lockfile

[medium] PDC404 uv-lock-project-mismatch — uv.lock:6
  pyproject version 0.2.0 differs from uv.lock version 0.0.9 for 'broken-app'
  fix: run `uv lock` to refresh the lockfile

[medium] PDC405 uv-lock-stale-dependencies — uv.lock
  direct dependencies missing from uv.lock: pandas, numpy, rich
  fix: run `uv lock` (or `uv add`) so the lockfile matches [project].dependencies
...
```

The complete terminal report is committed verbatim as [`examples/report.txt`](examples/report.txt) (the full 144-line output including every low finding), with the Markdown and JSON versions in [`examples/report.md`](examples/report.md) and [`examples/report.json`](examples/report.json).

The same command on [`examples/clean_project`](examples/clean_project) — PEP 621 metadata, SPDX license + `license-files`, matching `.python-version`, fresh `uv.lock`, badged README, tests, changelog and CI — prints and exits 0 even with `--fail-on low` (committed as [`examples/clean_report.txt`](examples/clean_report.txt)):

```text
$ pyproject-doctor check examples/clean_project --fail-on low
pyproject-doctor 0.2.0 · target: examples/clean_project
TOML parser: toml-lite · 48 rules (0 disabled) · 3 Python file(s) scanned · 1 core dependency(ies) · 6 uv.lock package(s)

Summary: 0 finding(s) — 0 high, 0 medium, 0 low · fail-on: low → PASS

No findings. This project looks healthy.
```

JSON shape (`--format json`, abbreviated):

```json
{
  "tool": "pyproject-doctor",
  "version": "0.2.0",
  "target": "examples/broken_project",
  "summary": {"total": 28, "high": 2, "medium": 12, "low": 14, "fail_on": "medium", "status": "FAIL"},
  "rules": {"total": 48, "disabled": []},
  "stats": {"python_files": 3, "imports": 4, "dependencies": 5, "optional_dependencies": 2,
            "dependency_groups": 2, "uv_lock_packages": 3, "toml_parser": "toml-lite"},
  "findings": [
    {"rule": "PDC203", "name": "python-version-mismatch", "severity": "high",
     "title": ".python-version conflicts with requires-python",
     "message": ".python-version pins Python 3.10, but requires-python \">=3.11\" does not allow 3.10",
     "path": ".python-version", "line": 1,
     "hint": "either set .python-version to a version allowed by requires-python (for example 3.11), or relax requires-python so it includes 3.10 (e.g. \">=3.10\")"}
  ],
  "warnings": []
}
```

## Checks

### Metadata & packaging (PDC1xx)

| Rule | Severity | Catches |
|---|---|---|
| `PDC101` `missing-pyproject` | high | no `pyproject.toml` in the target directory |
| `PDC102` `invalid-pyproject-toml` | high | TOML parse error (reported with line/column) |
| `PDC103` `missing-project-table` | high | no `[project]` table (PEP 621) |
| `PDC104` `poetry-metadata` | medium | metadata only in `[tool.poetry]` |
| `PDC105` `missing-name` | high | `[project].name` missing/empty |
| `PDC106` `missing-version` | medium | no `version` and not listed in `dynamic` |
| `PDC107` `missing-description` | low | `[project].description` missing |
| `PDC108` `missing-readme-field` | medium | README file exists but `[project].readme` is not set |
| `PDC109` `readme-file-missing` | medium | no README file, or the configured readme path does not exist |
| `PDC110` `readme-too-short` | low | README is under 200 characters |
| `PDC111` `readme-no-badges` | low | no shields.io / GitHub Actions / coverage badge in the README |
| `PDC112` `license-field-missing` | medium | `[project].license` not set |
| `PDC113` `license-file-missing` | medium | no `LICENSE`/`COPYING`/`LICENCE` file in the root |
| `PDC114` `license-path-missing` | high | `license = {file = …}` or `license-files` pattern matches no file |
| `PDC115` `deprecated-license-table` | low | `license = {text|file = …}` (PEP 639 prefers an SPDX string) |
| `PDC116` `license-classifier-mismatch` | medium | `License ::` classifier disagrees with the SPDX `license` id |
| `PDC117` `missing-authors` | low | `[project].authors` empty/missing |
| `PDC118` `missing-urls` | low | no `[project.urls]` |
| `PDC119` `requires-python-missing` | medium | no `requires-python` |
| `PDC120` `requires-python-invalid` | high | `requires-python` is not a valid PEP 440 specifier |
| `PDC121` `requires-python-no-lower-bound` | medium | e.g. `<3.13` or `!=3.9` with no `>=` minimum |
| `PDC122` `missing-build-system` | medium | no `[build-system]` |
| `PDC123` `build-system-incomplete` | medium | missing `build-backend` or empty `requires` |
| `PDC124` `wheel-packages-missing` | medium | `[tool.hatch.build.targets.wheel].packages` path does not exist (globs allowed) |

### Python version files (PDC2xx)

| Rule | Severity | Catches |
|---|---|---|
| `PDC201` `python-version-file-missing` | low | no `.python-version` |
| `PDC202` `python-version-file-invalid` | medium | `.python-version` is empty or not `X.Y` / `X.Y.Z` (comments allowed) |
| `PDC203` `python-version-mismatch` | high | `.python-version` pin is not allowed by `[project].requires-python` |

### Dependencies & imports (PDC3xx)

| Rule | Severity | Catches |
|---|---|---|
| `PDC301` `invalid-dependency` | medium | entry is not a valid PEP 508 requirement (`flask >= `, non-string, non-list) |
| `PDC302` `duplicate-dependency` | medium | same package listed twice in one list (core, an extra or a group) |
| `PDC303` `self-dependency` | high | the project's own name appears in its dependencies |
| `PDC304` `unpinned-dependency` | low | core dependency with no version constraint (or URL) |
| `PDC305` `duplicate-dev-groups` | medium | same package in `[project.optional-dependencies].dev` and `[dependency-groups].dev` |
| `PDC306` `missing-dependency-group` | medium | `{ include-group = "x" }` points at an undefined group |
| `PDC307` `unused-dependency` | low | core dependency whose import is never found in scanned Python files |
| `PDC308` `undeclared-import` | medium | third-party import that no dependency list declares |
| `PDC309` `shadowed-dependency` | medium | a local module/package has the import name of a declared dependency |
| `PDC310` `dependency-group-cycle` | medium | `include-group` references form a cycle |

### `uv.lock` (PDC4xx)

| Rule | Severity | Catches |
|---|---|---|
| `PDC401` `uv-lock-missing` | low | dependencies exist but no `uv.lock` (only a hint when uv is not configured) |
| `PDC406` `uv-lock-missing-uv-project` | medium | project uses uv (`[tool.uv]`, `uv sync`/`uv lock`/`uv run`/`uv add` in README or CI, or mentions `uv.lock`) but has no `uv.lock` |
| `PDC402` `uv-lock-invalid` | high | `uv.lock` is not valid TOML or has no `[[package]]` entries |
| `PDC403` `uv-lock-requires-python-drift` | medium | lock `requires-python` differs from `[project].requires-python` (whitespace/order-insensitive) |
| `PDC404` `uv-lock-project-mismatch` | medium | project missing from the lock, or lock version differs from pyproject version (skipped when `[tool.uv].package = false`) |
| `PDC405` `uv-lock-stale-dependencies` | medium | direct dependencies missing from the lock's package list |

### Repository hygiene (PDC5xx)

| Rule | Severity | Catches |
|---|---|---|
| `PDC501` `missing-gitignore` | low | no `.gitignore` |
| `PDC502` `gitignore-incomplete` | low | `.gitignore` misses `__pycache__/` or `.venv/` |
| `PDC503` `missing-tests` | low | no `tests/` directory and no `test_*.py` / `*_test.py` file |
| `PDC504` `missing-changelog` | low | no `CHANGELOG*` / `HISTORY*` file in the root |
| `PDC505` `missing-ci-config` | low | no `.github/workflows/*.yml`, `ci/*.yml`, `.gitlab-ci.yml`, CircleCI, Azure Pipelines or Jenkinsfile |

`pyproject-doctor rules` prints the full catalog; `--format json|markdown` and `--severity high|medium|low` are supported.

## How the checks work

- **TOML parsing** — a bundled dependency-free parser (`src/toml.rs`, reported as `toml-lite`) handles tables, arrays of tables, dotted/quoted keys, multi-line strings and arrays, inline tables, comments, integers/floats/booleans and ISO-8601 date strings, and reports parse errors with the same wording and line numbers as Python's `tomllib` (`src/toml.rs` mirrors the `tomllib` error messages for the common failure modes).
- **PEP 440 specifiers** — a small built-in specifier engine (no `packaging` dependency) validates `requires-python` and every dependency clause, evaluates wildcards (`==3.12.*`), `~=`, exclusive comparisons and checks whether a specifier has any lower bound.
- **PEP 508 requirements** — names, extras, specifiers, markers and direct URLs are parsed; malformed strings are reported with the exact fragment that failed.
- **Import scanning** — every `*.py` under the target is tokenized and its top-level `import` / `from … import` statements collected (`src/pyscan.rs`: relative imports skipped; `.venv`, `build`, `dist`, caches and `*.egg-info` skipped; strings, comments and f-strings are ignored). Imports inside `try` blocks whose `except` catches `ImportError`, `ModuleNotFoundError`, `Exception` or bare `except` are treated as **optional** — they count as "declared" for `PDC308`/`PDC307` but never cause an undeclared-import finding. Common distribution → import-name mismatches are mapped (`pyyaml`→`yaml`, `pillow`→`PIL`, `opencv-python`→`cv2`, `beautifulsoup4`→`bs4`, `scikit-learn`→`sklearn`, `python-dateutil`→`dateutil`, `biopython`→`Bio`, …). The stdlib list is Python 3.12's `sys.stdlib_module_names`.
- **Unused dependencies are a heuristic** — `PDC307` only inspects `[project].dependencies` (never optional extras, where CLI-only tools like `pytest`/`ruff` live) and is `low` severity. CLI-only or plugin dependencies can be silenced with `unused-ignore`.
- **Python version membership** — `.python-version` `3.12` is evaluated as `3.12.0` against `requires-python`; comments and blank lines are ignored; `PDC203` triggers only when the specifier rejects the pin.

## Benchmark: Rust v0.2.0 vs Python v0.1.0

Warm median of 3 runs (Python 3.12 vs the static release binary), byte-identical output on every case (after the two
documented label differences: version `0.2.0` vs `0.1.0` and `toml-lite` vs `tomllib`).
Synthetic projects: `big_project` = 2,209 files (4.0 MB: 2,000 Python modules + 200 test files with imports, classes,
f-strings, `try/except` optional imports), a 3,000-package `uv.lock` and a 100 KB README; `findings_project` = 300 modules
and a pyproject with 120 undeclared dependencies, 60 duplicate pairs and invalid entries (~150 findings).

| Workload | Python v0.1.0 | Rust v0.2.0 | Speed-up |
|---|---:|---:|---:|
| `check big_project` (text) | 1.223 s | 0.188 s | **6.50×** |
| `check big_project --format json` | 1.213 s | 0.194 s | **6.26×** |
| `check big_project --format markdown` | 1.209 s | 0.197 s | **6.14×** |
| `check big_project --fail-on low --format json` | 1.183 s | 0.191 s | **6.20×** |
| `check findings_project --fail-on low` (text) | 0.085 s | 0.021 s | **3.99×** |
| `check findings_project --fail-on low --format json` | 0.087 s | 0.022 s | **4.04×** |
| `check findings_project --fail-on low --format markdown` | 0.086 s | 0.021 s | **4.03×** |
| `check findings_project --fail-on low --format json --output out.json` | 0.087 s | 0.022 s | **4.04×** |
| `rules --format json` | 0.038 s | 0.0008 s | **49.7×** |
| `version` (process startup) | 0.038 s | 0.0006 s | **61.0×** |

## CLI reference

```
pyproject-doctor check [PATH] [--format text|json|markdown] [--fail-on high|medium|low]
                        [--output FILE] [--disable RULE ...]
pyproject-doctor rules [--format text|json|markdown] [--severity high|medium|low]
pyproject-doctor version
pyproject-doctor --version
```

- `PATH` defaults to `.` and must be a directory.
- `--fail-on` (default `medium`) sets the lowest severity that produces exit code `1`: a project with only low findings exits `0` at the default, and exits `1` with `--fail-on low`.
- `--disable` accepts a rule id (`PDC111`) or rule name (`readme-no-badges`) and is repeatable.
- With `--output FILE` the report goes to the file and a one-line `wrote <format> report to <path>` note goes to stderr; stdout stays empty.

| Exit code | Meaning |
|---|---|
| `0` | no finding at or above `--fail-on` (also `rules`, `version`, `--help`) |
| `1` | at least one finding at or above `--fail-on` |
| `2` | invalid option, target path missing / not a directory, or unwritable `--output` |

## Configuration: `[tool.pyproject-doctor]`

Add this table to the project's `pyproject.toml` (the file being checked):

```toml
[tool.pyproject-doctor]
disable = ["PDC111", "readme-no-badges"]   # rule ids or names
unused-ignore = ["pandas"]                 # packages exempt from PDC307
undeclared-ignore = ["yaml"]               # import names exempt from PDC308
```

Unknown keys, unknown rule tokens and wrong types are reported under **Warnings** in the report (and in JSON `warnings`) instead of failing the run. A malformed TOML file itself is reported as `PDC102` (high), with the parse error line.

## Use in CI

```yaml
- name: pyproject-doctor
  run: |
    curl -fsSL -o pyproject-doctor \
      https://github.com/partrita/pyproject-doctor/releases/download/v0.2.0/pyproject-doctor-x86_64-unknown-linux-musl
    chmod +x pyproject-doctor
    ./pyproject-doctor check . --fail-on medium --format markdown --output doctor.md

- name: Publish the report
  if: always()
  run: cat doctor.md >> "$GITHUB_STEP_SUMMARY"
```

The step fails (exit 1) when a finding at or above `--fail-on` exists, and `doctor.md` is ready for the job summary.

This repository keeps its workflow template in [`ci/ci.yml`](ci/ci.yml) (the publishing token had no `workflows` scope). **Copy `ci/ci.yml` to `.github/workflows/ci.yml`** to enable it: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, release build, CLI exit-code smoke tests, a dogfood step that runs `examples/run_demo.sh` and fails if the committed reports are stale, and a static musl build job.

## Development

```bash
cargo build --release          # target/release/pyproject-doctor
cargo test                     # 126 tests
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
bash examples/run_demo.sh      # regenerate examples/report.{txt,md,json} and examples/clean_report.txt
```

## How this project is tested

- **TOML parser**: matches `tomllib` error wording and line numbers on the common failure modes (unterminated strings, unclosed arrays/inline tables, duplicate keys, invalid values, bad headers); parses the example `pyproject.toml` / `uv.lock`, arrays of tables, dotted/quoted keys, multi-line strings and inline tables.
- **PEP 440 / PEP 508**: version ordering, wildcards, `~=`, `!=`, boundaries, no-lower-bound detection, requirement parsing including markers, extras, URLs and invalid strings.
- **Import scanning**: tokenizer-based scanning of `import`/`from` statements, optional `try/except` imports (handler bodies included), syntax-error warnings with line numbers, skipped directories, distribution→import mapping, local module discovery.
- **Rules**: 48 unique ids/names with valid severities and lookup by id or name.
- **Checks**: every rule has a positive test (copied from the clean baseline with one thing broken) and a clean negative test; plus config (`disable`, ignore lists, warnings), grouping cycles, `uv.lock` edge cases (`[tool.uv].package = false`, whitespace-equivalent specifier), and the missing/poisoned `pyproject.toml` paths.
- **CLI**: exit codes (`0`/`1`/`2`), all formats, `--output`, `--fail-on` thresholds, `--disable`, default `.` target, verbatim argparse help texts and error messages.
- **Dogfood**: committed `examples/report.{txt,md,json}` and `clean_report.txt` must match fresh runs byte-for-byte.
- **Parity**: a 136-case Python-v0.1.0-vs-Rust-v0.2.0 CLI harness (argparse surface, help/usage texts, error messages, every example, 17 synthetic projects covering all 48 rules, real-world Python source scanning, TOML/import errors, `--output` files and exit codes) is **136/136 byte-identical** after normalising the version string and the `tomllib` → `toml-lite` parser label.

## Roadmap

- [ ] `--fix` mode that rewrites safe pyproject.toml fixes (readme field, license SPDX string, `license-files`, sorted/deduplicated dependencies)
- [ ] `[tool.pyproject-doctor]` severity overrides and `fail-on` presets
- [ ] Poetry / PDM / pip-tools lockfile awareness (`poetry.lock`, `pdm.lock`)
- [ ] Suggested version constraints from the installed environment (`--suggest-pins`)
- [ ] GitHub Actions annotations output (`--format github`)

## License

MIT © 2026 Taeyoon Kim — see [LICENSE](LICENSE).
