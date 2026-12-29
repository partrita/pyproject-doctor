"""Command line entry point for clean-app."""

from __future__ import annotations

import sys

import requests


def fetch_status(url: str, timeout: float = 10.0) -> int:
    response = requests.get(url, timeout=timeout)
    return int(response.status_code)


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    if not args:
        print("usage: clean-app URL", file=sys.stderr)
        return 2
    print(fetch_status(args[0]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
