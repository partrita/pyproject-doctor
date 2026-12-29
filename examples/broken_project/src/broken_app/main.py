"""Entry point for the broken demo application."""

import httpx
import requests
import yaml

from broken_app import helpers


def fetch_status(url: str) -> int:
    response = requests.get(url, timeout=10)
    return response.status_code


def load_config(path: str) -> dict:
    with open(path, encoding="utf-8") as handle:
        return yaml.safe_load(handle)


def build_url(base: str, name: str) -> str:
    return base.rstrip("/") + "/" + helpers.slugify(name)


def probe(url: str) -> bool:
    return httpx.head(url, timeout=5).status_code < 400
