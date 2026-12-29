from pyproject_doctor.imports import (
    STDLIB_MODULES,
    discover_local_modules,
    import_candidates,
    iter_python_files,
    scan_imports,
)


def test_scan_basic_imports_and_optional_try(clean_project):
    src = clean_project / "src" / "clean_app"
    (src / "extra.py").write_text(
        "import os\n"
        "from __future__ import annotations\n"
        "import requests\n"
        "from yaml import safe_load\n"
        "from . import cli\n"
        "from .cli import fetch_status\n"
        "try:\n"
        "    import ujson\n"
        "except ImportError:\n"
        "    import json\n"
        "try:\n"
        "    import httpx\n"
        "except Exception as exc:\n"
        "    httpx = None\n",
        encoding="utf-8",
    )
    usage = scan_imports(clean_project)
    assert usage.files_scanned == 4
    assert "os" in usage.imports
    assert "requests" in usage.imports
    assert "yaml" in usage.imports
    assert "ujson" in usage.optional_imports
    assert "httpx" in usage.optional_imports
    assert "json" in usage.optional_imports
    # relative imports are not recorded
    assert "cli" not in usage.imports
    assert "__future__" not in usage.all_modules()
    assert "src/clean_app/extra.py" in usage.files_for("yaml")


def test_bare_except_marks_optional():
    tree = "try:\n    import optional_pkg\nexcept:\n    optional_pkg = None\n"
    # write to a temp project via clean_project is not needed; use tmp_path through a lightweight dir
    import tempfile
    from pathlib import Path

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "mod.py").write_text(tree, encoding="utf-8")
        usage = scan_imports(root)
        assert "optional_pkg" in usage.optional_imports
        assert "optional_pkg" not in usage.imports


def test_syntax_error_is_warning_and_scan_continues(clean_project):
    (clean_project / "src" / "clean_app" / "broken.py").write_text("def oops(:\n", encoding="utf-8")
    usage = scan_imports(clean_project)
    assert usage.files_scanned == 3
    assert any("syntax error" in warning and "broken.py" in warning for warning in usage.warnings)


def test_skip_dirs_are_ignored(clean_project):
    venv = clean_project / ".venv" / "lib"
    venv.mkdir(parents=True)
    (venv / "site.py").write_text("import evil_dependency\n", encoding="utf-8")
    build = clean_project / "build"
    build.mkdir()
    (build / "gen.py").write_text("import generated_dependency\n", encoding="utf-8")
    files = [p.relative_to(clean_project).as_posix() for p in iter_python_files(clean_project)]
    assert all(".venv" not in f and "build/" not in f for f in files)
    usage = scan_imports(clean_project)
    assert "evil_dependency" not in usage.all_modules()
    assert "generated_dependency" not in usage.all_modules()


def test_discover_local_modules(clean_project):
    local = discover_local_modules(clean_project)
    assert "clean_app" in local
    (clean_project / "scripts").mkdir()
    (clean_project / "scripts" / "__init__.py").write_text("", encoding="utf-8")
    (clean_project / "tool.py").write_text("", encoding="utf-8")
    local = discover_local_modules(clean_project)
    assert "scripts" in local
    assert "tool" in local


def test_import_candidates_mapping():
    assert import_candidates("pyyaml") == ["yaml", "pyyaml"]
    assert "pil" in import_candidates("pillow")
    assert "cv2" in import_candidates("opencv-python-headless")
    assert "bs4" in import_candidates("beautifulsoup4")
    assert "sklearn" in import_candidates("scikit-learn")
    assert "dateutil" in import_candidates("python-dateutil")
    assert "skbio" in import_candidates("scikit-bio")
    assert import_candidates("Some_Unknown.Pkg") == ["some_unknown_pkg"]
    assert import_candidates("requests") == ["requests"]


def test_stdlib_set_contains_common_modules():
    for module in ("os", "sys", "json", "pathlib", "dataclasses", "typing", "tomllib"):
        if module == "tomllib":
            continue  # only stdlib on 3.11+
        assert module in STDLIB_MODULES
    assert "__future__" in STDLIB_MODULES
