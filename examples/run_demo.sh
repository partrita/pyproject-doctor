#!/usr/bin/env bash
# Regenerate the committed example reports from examples/broken_project and examples/clean_project.
# Used by CI to dogfood the CLI: after running, `git diff --exit-code -- examples/` must be clean.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ -n "${PYPROJECT_DOCTOR_BIN:-}" ]; then
  BIN="$PYPROJECT_DOCTOR_BIN"
elif command -v pyproject-doctor >/dev/null 2>&1; then
  BIN="pyproject-doctor"
elif [ -x target/release/pyproject-doctor ]; then
  BIN="target/release/pyproject-doctor"
else
  BIN="cargo run --quiet --release --"
fi

run_broken() {
  # shellcheck disable=SC2086
  set +e
  $BIN check examples/broken_project "$@"
  status=$?
  set -e
  if [ "$status" -ne 1 ]; then
    echo "expected exit 1 for examples/broken_project, got $status" >&2
    exit 1
  fi
}

run_broken --format text --output examples/report.txt
run_broken --format markdown --output examples/report.md
run_broken --format json --output examples/report.json

# shellcheck disable=SC2086
$BIN check examples/clean_project --fail-on low --format text --output examples/clean_report.txt

echo "examples regenerated: report.txt report.md report.json clean_report.txt"
