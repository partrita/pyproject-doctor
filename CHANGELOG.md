# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-29

### Added

- `pyproject-doctor check [PATH]` — inspects a project directory and reports findings with rule id, severity, file/line, explanation and a concrete fix hint; exit codes `0` (below threshold), `1` (finding at/above `--fail-on`), `2` (bad option, missing path, unwritable output).
- 48 rules in five groups:
  - **PDC1xx metadata/packaging** — missing/invalid `pyproject.toml`, missing `[project]`, Poetry-only metadata, name/version/description, README wiring (`readme` field, file existence, length, badges), license field/file references/SPDX table deprecation/classifier mismatch, authors, urls, `requires-python` presence/validity/lower bound, `[build-system]` completeness, hatchling wheel package paths.
  - **PDC2xx Python version files** — missing/invalid `.python-version` and `requires-python` membership mismatch (high).
  - **PDC3xx dependencies** — PEP 508 validation, duplicate entries per scope, self-dependency, unpinned core dependencies, duplicate dev groups (`[project.optional-dependencies].dev` vs `[dependency-groups].dev`), missing `include-group` targets, include cycles, heuristic unused core dependencies, undeclared third-party imports (via `ast`, optional `try/except ImportError` imports excluded), local module shadowing a dependency.
  - **PDC4xx `uv.lock`** — missing lockfile (low hint, or medium when uv is configured/documented), invalid lock, `requires-python` drift (formatting-insensitive), project version mismatch / missing project entry (`[tool.uv].package = false` respected), direct dependencies missing from the lock.
  - **PDC5xx hygiene** — `.gitignore` presence/completeness, tests, changelog, CI configuration.
- Dependency-name to import-name mapping for common mismatches (`pyyaml`→`yaml`, `pillow`→`PIL`, `opencv-python*`→`cv2`, `beautifulsoup4`→`bs4`, `scikit-learn`→`sklearn`, `python-dateutil`→`dateutil`, `biopython`→`Bio`, …).
- Bundled `toml-lite` parser for Python 3.10 (stdlib `tomllib` on 3.11+), with unified line/column error reporting; the report header shows the active parser.
- Zero-dependency PEP 440 specifier engine (wildcards, `~=`, `==`/`!=`/`<`/`>` bounds, lower-bound detection) and tolerant PEP 508 requirement parser (extras, markers, direct URLs).
- Report formats: aligned terminal text, GitHub Step Summary-ready Markdown, JSON; `--output FILE` writes the report with a stderr note.
- `--fail-on high|medium|low` (default `medium`), repeatable `--disable RULE` (id or name), and `[tool.pyproject-doctor]` config in the checked pyproject (`disable`, `unused-ignore`, `undeclared-ignore`); unknown keys/rules and type errors surface as warnings.
- `rules [--format text|json|markdown] [--severity high|medium|low]` and `version` / `--version` subcommands.
- Demo: `examples/broken_project` (28 findings: 2 high, 12 medium, 14 low, exit 1), `examples/clean_project` (0 findings even with `--fail-on low`), `examples/run_demo.sh` and committed reports `report.txt`, `report.md`, `report.json`, `clean_report.txt`.
- 236 pytest tests covering toml-lite/tomllib parity, specifiers, requirements, import scanning, rule catalog, every rule's positive and negative case, config, CLI exit codes and committed-example dogfood (including a full run with the `tomllib` path disabled to exercise the Python 3.10 fallback).
- CI workflow template in `ci/ci.yml` (Python 3.10–3.13, ruff, pytest, build, demo diff).

[0.1.0]: https://github.com/partrita/pyproject-doctor/releases/tag/v0.1.0
