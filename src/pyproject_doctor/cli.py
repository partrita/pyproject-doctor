"""Command line interface for pyproject-doctor.

Exit codes:
  0  no finding at or above the --fail-on threshold (or rules / version / help)
  1  at least one finding at or above --fail-on
  2  invalid option, missing target path, or unwritable output
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from . import __version__
from .checks import run_checks
from .project import ProjectError, load_project
from .render import (
    filter_rules,
    render_json,
    render_markdown,
    render_rules_json,
    render_rules_markdown,
    render_rules_text,
    render_text,
)
from .rules import SEVERITIES

PROG = "pyproject-doctor"


class _UsageError(Exception):
    pass


class _Parser(argparse.ArgumentParser):
    def error(self, message: str) -> None:  # type: ignore[override]
        self.print_usage(sys.stderr)
        print(f"{self.prog}: error: {message}", file=sys.stderr)
        raise _UsageError(message)


def _build_parser() -> argparse.ArgumentParser:
    parser = _Parser(
        prog=PROG,
        description="Diagnose a Python repository's pyproject.toml, uv.lock, .python-version, LICENSE, README and dependencies.",
    )
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    sub = parser.add_subparsers(dest="command", metavar="COMMAND", required=True, parser_class=_Parser)

    check = sub.add_parser("check", help="check a project directory and list findings with concrete fixes")
    check.add_argument("path", nargs="?", default=".", metavar="PATH", help="project directory (default: .)")
    check.add_argument(
        "--format",
        dest="fmt",
        choices=("text", "json", "markdown"),
        default="text",
        help="report format (default: text)",
    )
    check.add_argument(
        "--fail-on",
        choices=SEVERITIES,
        default="medium",
        help="lowest severity that makes the command exit 1 (default: medium)",
    )
    check.add_argument("-o", "--output", metavar="FILE", help="write the report to FILE instead of stdout")
    check.add_argument(
        "--disable",
        action="append",
        default=[],
        metavar="RULE",
        help="disable a rule by id or name (repeatable), e.g. --disable PDC111",
    )

    rules = sub.add_parser("rules", help="list all rules with severity and description")
    rules.add_argument("--format", dest="fmt", choices=("text", "json", "markdown"), default="text")
    rules.add_argument("--severity", choices=SEVERITIES, default=None, help="only list rules of this severity")

    sub.add_parser("version", help="print the version")
    return parser


def _write_output(text: str, output: str | None, fmt: str) -> int | None:
    """Write or print ``text``. Returns exit code 2 on a write error, else None."""
    if output:
        try:
            Path(output).write_text(text, encoding="utf-8")
        except OSError as exc:
            print(f"{PROG}: error: cannot write {output}: {exc}", file=sys.stderr)
            return 2
        print(f"wrote {fmt} report to {output}", file=sys.stderr)
    else:
        sys.stdout.write(text)
    return None


def _cmd_check(args: argparse.Namespace) -> int:
    try:
        project = load_project(args.path)
    except ProjectError as exc:
        print(f"{PROG}: error: {exc}", file=sys.stderr)
        return 2
    extra_disable = tuple(token for token in args.disable if token)
    result = run_checks(project, extra_disable=extra_disable, fail_on=args.fail_on)
    if args.fmt == "json":
        rendered = render_json(result, project.display)
    elif args.fmt == "markdown":
        rendered = render_markdown(result, project.display)
    else:
        rendered = render_text(result, project.display)
    error = _write_output(rendered, args.output, args.fmt)
    if error is not None:
        return error
    return 1 if result.status == "FAIL" else 0


def _cmd_rules(args: argparse.Namespace) -> int:
    rules = filter_rules(args.severity)
    if args.fmt == "json":
        sys.stdout.write(render_rules_json(rules))
    elif args.fmt == "markdown":
        sys.stdout.write(render_rules_markdown(rules))
    else:
        sys.stdout.write(render_rules_text(rules))
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = _build_parser()
    try:
        args = parser.parse_args(argv)
    except _UsageError:
        return 2
    except SystemExit as exc:  # --help / --version
        code = exc.code
        return code if isinstance(code, int) else 0

    if args.command == "check":
        return _cmd_check(args)
    if args.command == "rules":
        return _cmd_rules(args)
    if args.command == "version":
        sys.stdout.write(f"{PROG} {__version__}\n")
        return 0
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
