import shutil
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]


@pytest.fixture
def clean_project(tmp_path):
    """A writable copy of examples/clean_project (zero findings baseline)."""
    dest = tmp_path / "project"
    shutil.copytree(ROOT / "examples" / "clean_project", dest)
    return dest


@pytest.fixture
def make_project(tmp_path):
    counter = {"n": 0}

    def factory(files: dict[str, str]) -> Path:
        counter["n"] += 1
        root = tmp_path / f"proj{counter['n']}"
        root.mkdir()
        for rel, content in files.items():
            path = root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
        return root

    return factory
