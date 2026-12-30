# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-30

### Changed

- **Rewritten in pure Rust** — the CLI is now a single statically linked binary (x86_64 Linux musl, 2,237,816 B / 2.24 MB,
  stripped, static-pie) with only the pure-Rust `regex =1.13.2` crate (6 packages in `Cargo.lock`); no Python runtime, no
  C compiler, no libc needed. The v0.1.0 Python implementation remains in git history at tag `v0.1.0`.
- CLI parity preserved 1:1: `check`, `rules`, `version`, `--version`, `--help`, verbatim argparse help/usage texts,
  argparse error messages, stderr notes and exit codes (`0` below threshold · `1` finding at/above `--fail-on` · `2` error).
  Verified by a **136-case Python-v0.1.0-vs-Rust-v0.2.0 parity harness: 136/136 byte-identical** (stdout, stderr, exit
  code and `--output` files after normalising the version string and the `tomllib` → `toml-lite` parser label; 0
  mismatches) covering the argparse surface, all examples, 17 synthetic projects exercising all 48 rules, real-world
  Python source scanning (the v0.1.0 package itself), TOML errors, import-scan warnings and `uv.lock` edge cases.
- In-crate components replacing the Python standard library: TOML parser (`src/toml.rs`, reported as `toml-lite`; error
  messages and line numbers follow `tomllib` for the common failure modes), PEP 440 specifier engine (`src/specifiers.rs`),
  PEP 508 requirement parser (`src/requirements.rs`), Python import scanner (`src/pyscan.rs`: tokenizer with f-string,
  triple-quoted string, bracket and indentation handling; `try/except ImportError` optional-import tracking; syntax-error
  warnings), distribution→import mapping (`src/imports.rs`), POSIX path/glob helpers (`src/fsutil.rs`), CPython-compatible
  JSON serializer (`src/json.rs`) and `str`/`Path` semantics (`src/pytext.rs`). The embedded stdlib module list is
  Python 3.12's (`sys.stdlib_module_names` + builtins + `__future__`, 301 names).
- Deliberate differences: long options must be spelled out in full (argparse's unambiguous-prefix abbreviation is reported
  as `unrecognized arguments`); the bundled TOML parser is reported as `toml-lite` (Python 3.11+ printed `tomllib`);
  syntax-error warnings follow CPython wording where practical (`invalid syntax`, `unterminated string literal`, …).
- Performance: **4.0×–6.5× faster** than v0.1.0 on a 2,000-module / 4.0 MB project with a 3,000-package `uv.lock` and on a
  ~150-finding project, and ~50–61× faster on `rules`/`version` startup (warm median of 3 runs, parity-checked on every
  case).
- Python packaging removed (`pyproject.toml`, `src/pyproject_doctor/`, pytest suite, `dist/`); the pytest suite was ported
  to Rust unit + integration tests under `src/` and `tests/` (**126 tests**: 57 unit, 52 check-engine, 14 CLI, 3 example
  dogfood). `examples/run_demo.sh` fallback switched from `python3 -m` to `target/release`/`cargo run`; example reports
  regenerated with the v0.2.0 binary (version line `0.2.0`, parser label `toml-lite`). `ci/ci.yml` is now a Rust CI
  workflow; README updated with Rust install, benchmark table and parity notes.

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
[0.2.0]: https://github.com/partrita/pyproject-doctor/releases/tag/v0.2.0
