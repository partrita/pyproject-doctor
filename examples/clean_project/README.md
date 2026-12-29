# clean-app

[![CI](https://github.com/partrita/clean-app/actions/workflows/ci.yml/badge.svg)](https://github.com/partrita/clean-app/actions/workflows/ci.yml)
[![Python 3.10+](https://img.shields.io/badge/python-3.10%2B-3776AB.svg?logo=python&logoColor=white)](pyproject.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow.svg)](LICENSE)

A tiny reference project that `pyproject-doctor` reports as clean. It is used in the
demo to show what a healthy Python repository looks like: PEP 621 metadata, an SPDX
license plus `license-files`, a matching `.python-version`, a fresh `uv.lock`, a
README with badges, tests, a changelog and a CI workflow.

## Install

```bash
pip install -e ".[dev]"
```

## Quick start

```bash
clean-app https://example.com
```

The command fetches the URL with `requests` and prints the HTTP status code.

## Development

```bash
pytest
ruff check .
```
