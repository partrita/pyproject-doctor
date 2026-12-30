import shutil

from helpers import append_to, by_rule, check, replace_in, rule_ids

CLEAN_PYPROJECT = "pyproject.toml"


def test_clean_project_has_no_findings(clean_project):
    result = check(clean_project)
    assert result.findings == []
    assert result.status == "PASS"
    assert result.stats["python_files"] == 3
    assert result.stats["dependencies"] == 1
    assert result.stats["uv_lock_packages"] == 6
    assert result.stats["toml_parser"] in ("tomllib", "toml-lite")
    assert result.warnings == []
    clean_low = check(clean_project, fail_on="low")
    assert clean_low.status == "PASS"


# ---------------------------------------------------------------- PDC1xx metadata
def test_missing_pyproject(make_project):
    root = make_project({"README.md": "# x\n"})
    result = check(root)
    ids = rule_ids(result)
    assert "PDC101" in ids
    assert result.status == "FAIL"
    # hygiene checks still run
    for hygiene in ("PDC501", "PDC503", "PDC504", "PDC505"):
        assert hygiene in ids


def test_invalid_pyproject_toml(clean_project):
    (clean_project / CLEAN_PYPROJECT).write_text("[project\nname = 'x'\n", encoding="utf-8")
    result = check(clean_project)
    finding = by_rule(result, "PDC102")[0]
    assert finding.severity == "high"
    assert finding.line == 1
    assert "not valid TOML" in finding.message
    # no metadata checks run after a parse error, hygiene still does
    assert all(f.rule.startswith(("PDC1", "PDC5")) for f in result.findings)
    assert "PDC101" not in rule_ids(result)


def test_missing_project_table(clean_project):
    text = (clean_project / CLEAN_PYPROJECT).read_text(encoding="utf-8")
    head = text.split("[project]", 1)[0]
    (clean_project / CLEAN_PYPROJECT).write_text(head + "[tool.ruff]\nline-length = 100\n", encoding="utf-8")
    result = check(clean_project)
    assert "PDC103" in rule_ids(result)
    assert by_rule(result, "PDC103")[0].severity == "high"


def test_poetry_metadata_is_medium(clean_project):
    (clean_project / CLEAN_PYPROJECT).write_text(
        '[tool.poetry]\nname = "clean-app"\nversion = "0.1.0"\n', encoding="utf-8"
    )
    result = check(clean_project)
    assert "PDC104" in rule_ids(result)
    assert by_rule(result, "PDC104")[0].severity == "medium"
    assert "PDC103" not in rule_ids(result)


def test_missing_name_version_description(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'name = "clean-app"\n', "")
    replace_in(clean_project / CLEAN_PYPROJECT, 'version = "0.4.0"\n', "")
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'description = "A tiny reference project that pyproject-doctor reports as clean."\n',
        "",
    )
    ids = rule_ids(check(clean_project))
    assert "PDC105" in ids
    assert "PDC106" in ids
    assert "PDC107" in ids


def test_dynamic_version_is_allowed(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'version = "0.4.0"', 'dynamic = ["version"]')
    ids = rule_ids(check(clean_project))
    assert "PDC106" not in ids


def test_missing_readme_field_and_short_badgeless_readme(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'readme = "README.md"\n', "")
    ids_first = rule_ids(check(clean_project))
    assert "PDC108" in ids_first

    (clean_project / "README.md").write_text("# clean-app\n\nToo short.\n", encoding="utf-8")
    result = check(clean_project)
    ids = rule_ids(result)
    assert "PDC108" in ids
    assert "PDC110" in ids
    assert "PDC111" in ids


def test_readme_path_missing(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'readme = "README.md"', 'readme = "MISSING.md"')
    ids = rule_ids(check(clean_project))
    assert "PDC109" in ids


def test_no_readme_at_all(clean_project):
    (clean_project / "README.md").unlink()
    replace_in(clean_project / CLEAN_PYPROJECT, 'readme = "README.md"\n', "")
    result = check(clean_project)
    findings = by_rule(result, "PDC109")
    assert len(findings) == 1
    assert "no README file" in findings[0].message


def test_readme_table_with_text(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'readme = "README.md"',
        'readme = { text = "' + ("long inline readme text " * 15) + '[![CI](https://x/badge.svg)](x)", content-type = "text/markdown" }',
    )
    ids = rule_ids(check(clean_project))
    assert "PDC108" not in ids
    assert "PDC110" not in ids
    assert "PDC111" not in ids


def test_readme_table_without_file_or_text(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'readme = "README.md"', "readme = { content-type = \"text/markdown\" }")
    ids = rule_ids(check(clean_project))
    assert "PDC108" in ids


def test_readme_with_img_badge_passes(clean_project):
    readme = clean_project / "README.md"
    text = readme.read_text(encoding="utf-8")
    text = text.replace("![CI]", "![x]").replace("https://github.com/partrita/clean-app/actions/workflows/ci.yml/badge.svg", "https://example.com/x.png")
    text = text.replace("![Python 3.10+]", "![y]").replace("https://img.shields.io/badge/python-3.10%2B-3776AB.svg?logo=python&logoColor=white", "https://example.com/y.png")
    text = text.replace("![License: MIT]", "![z]").replace("https://img.shields.io/badge/license-MIT-yellow.svg", "https://example.com/z.png")
    text += '\n<img src="https://img.shields.io/badge/ci-passing-green.svg" alt="ci">\n'
    readme.write_text(text, encoding="utf-8")
    assert "PDC111" not in rule_ids(check(clean_project))


def test_missing_license_field_and_file(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'license = "MIT"\n', "")
    replace_in(clean_project / CLEAN_PYPROJECT, 'license-files = ["LICENSE"]\n', "")
    (clean_project / "LICENSE").unlink()
    ids = rule_ids(check(clean_project))
    assert "PDC112" in ids
    assert "PDC113" in ids


def test_missing_license_file_only(clean_project):
    (clean_project / "LICENSE").unlink()
    replace_in(clean_project / CLEAN_PYPROJECT, 'license-files = ["LICENSE"]\n', "")
    result = check(clean_project)
    ids = rule_ids(result)
    assert "PDC113" in ids
    assert "PDC112" not in ids
    assert "PDC114" not in ids


def test_license_files_entry_missing_file(clean_project):
    (clean_project / "LICENSE").unlink()
    result = check(clean_project)
    ids = rule_ids(result)
    assert "PDC114" in ids
    assert "PDC113" not in ids


def test_deprecated_license_table(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'license = "MIT"', 'license = { text = "MIT" }')
    replace_in(clean_project / CLEAN_PYPROJECT, 'license-files = ["LICENSE"]\n', "")
    result = check(clean_project)
    ids = rule_ids(result)
    assert "PDC115" in ids
    assert "PDC112" not in ids
    # LICENSE file still exists in clean project -> no PDC113
    assert "PDC113" not in ids


def test_license_file_reference_broken(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'license = "MIT"', 'license = { file = "LICENSE.txt" }')
    replace_in(clean_project / CLEAN_PYPROJECT, 'license-files = ["LICENSE"]\n', "")
    result = check(clean_project)
    ids = rule_ids(result)
    assert "PDC114" in ids
    assert "PDC115" in ids
    finding = by_rule(result, "PDC114")[0]
    assert finding.severity == "high"


def test_license_files_pattern_without_match(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'license-files = ["LICENSE"]', 'license-files = ["LICENCE*"]')
    result = check(clean_project)
    ids = rule_ids(result)
    assert "PDC114" in ids
    assert "PDC113" not in ids


def test_license_classifier_mismatch(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'license = "MIT"', 'license = "Apache-2.0"')
    result = check(clean_project)
    finding = by_rule(result, "PDC116")[0]
    assert "Apache-2.0" in finding.message
    assert "MIT License" in finding.message


def test_license_classifier_match_after_update(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'license = "MIT"', 'license = "Apache-2.0"')
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        "License :: OSI Approved :: MIT License",
        "License :: OSI Approved :: Apache Software License",
    )
    assert "PDC116" not in rule_ids(check(clean_project))


def test_missing_authors_and_urls(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'authors = [{ name = "Taeyoon Kim", email = "partrita@users.noreply.github.com" }]\n',
        "",
    )
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        '[project.urls]\nHomepage = "https://github.com/partrita/clean-app"\nRepository = "https://github.com/partrita/clean-app"\nIssues = "https://github.com/partrita/clean-app/issues"\n',
        "",
    )
    ids = rule_ids(check(clean_project))
    assert "PDC117" in ids
    assert "PDC118" in ids


def test_requires_python_missing_invalid_and_no_lower_bound(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'requires-python = ">=3.10"\n', "")
    assert "PDC119" in rule_ids(check(clean_project))

    replace_in(clean_project / CLEAN_PYPROJECT, 'readme = "README.md"\n', 'readme = "README.md"\nrequires-python = ">=abc"\n')
    assert "PDC120" in rule_ids(check(clean_project))

    replace_in(clean_project / CLEAN_PYPROJECT, 'requires-python = ">=abc"', 'requires-python = "<3.13"')
    ids = rule_ids(check(clean_project))
    assert "PDC120" not in ids
    assert "PDC121" in ids


def test_build_system_missing_and_incomplete(clean_project):
    text = (clean_project / CLEAN_PYPROJECT).read_text(encoding="utf-8")
    text = text.replace(
        '[build-system]\nrequires = ["hatchling>=1.25"]\nbuild-backend = "hatchling.build"\n\n', ""
    )
    (clean_project / CLEAN_PYPROJECT).write_text(text, encoding="utf-8")
    assert "PDC122" in rule_ids(check(clean_project))

    (clean_project / CLEAN_PYPROJECT).write_text(
        '[build-system]\nrequires = []\n\n' + text, encoding="utf-8"
    )
    result = check(clean_project)
    assert "PDC123" in rule_ids(result)
    assert "build-backend is missing" in by_rule(result, "PDC123")[0].message


def test_wheel_packages_missing(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'packages = ["src/clean_app"]', 'packages = ["src/clean_ap"]')
    assert "PDC124" in rule_ids(check(clean_project))


def test_wheel_packages_glob_is_accepted(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'packages = ["src/clean_app"]', 'packages = ["src/clean_*"]')
    assert "PDC124" not in rule_ids(check(clean_project))


# ---------------------------------------------------------------- PDC2xx python version
def test_python_version_file_missing(clean_project):
    (clean_project / ".python-version").unlink()
    result = check(clean_project)
    assert "PDC201" in rule_ids(result)
    assert by_rule(result, "PDC201")[0].severity == "low"


def test_python_version_file_invalid(clean_project):
    (clean_project / ".python-version").write_text("system\n", encoding="utf-8")
    result = check(clean_project)
    assert "PDC202" in rule_ids(result)

    (clean_project / ".python-version").write_text("# comment only\n\n", encoding="utf-8")
    assert "PDC202" in rule_ids(check(clean_project))


def test_python_version_file_ignores_comments(clean_project):
    (clean_project / ".python-version").write_text("# pinned for CI\n3.12.4\n", encoding="utf-8")
    assert rule_ids(check(clean_project)) == []


def test_python_version_mismatch(clean_project):
    (clean_project / ".python-version").write_text("3.9\n", encoding="utf-8")
    result = check(clean_project)
    finding = by_rule(result, "PDC203")[0]
    assert finding.severity == "high"
    assert finding.path == ".python-version"
    assert finding.line == 1
    assert "3.9" in finding.message
    assert ">=3.10" in finding.message
    assert "3.10" in finding.hint


def test_python_version_upper_bound_excluded(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'requires-python = ">=3.10"', 'requires-python = ">=3.10,<3.12"')
    (clean_project / ".python-version").write_text("3.12\n", encoding="utf-8")
    assert "PDC203" in rule_ids(check(clean_project))


# ---------------------------------------------------------------- PDC3xx dependencies
def test_invalid_dependency_entries(clean_project):
    replace_in(clean_project / CLEAN_PYPROJECT, 'dependencies = ["requests>=2.31,<3"]', 'dependencies = ["requests>=2.31,<3", "flask >= "]')
    result = check(clean_project)
    finding = by_rule(result, "PDC301")[0]
    assert "flask" in finding.message
    assert finding.line is not None

    replace_in(clean_project / CLEAN_PYPROJECT, 'dependencies = ["requests>=2.31,<3", "flask >= "]', "dependencies = [123]")
    assert "PDC301" in rule_ids(check(clean_project))

    replace_in(clean_project / CLEAN_PYPROJECT, "dependencies = [123]", 'dependencies = "requests"')
    assert "PDC301" in rule_ids(check(clean_project))


def test_duplicate_dependency(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'dependencies = ["requests>=2.31,<3"]',
        'dependencies = ["requests>=2.31,<3", "Requests>=2.31"]',
    )
    result = check(clean_project)
    finding = by_rule(result, "PDC302")[0]
    assert "2 times" in finding.message
    assert "Requests" in finding.message


def test_self_dependency(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'dependencies = ["requests>=2.31,<3"]',
        'dependencies = ["requests>=2.31,<3", "clean-app>=0.1"]',
    )
    result = check(clean_project)
    finding = by_rule(result, "PDC303")[0]
    assert finding.severity == "high"
    assert "clean-app" in finding.message
    # self dependency is not double-reported as unused
    assert not any("clean-app" in f.message for f in by_rule(result, "PDC307"))


def test_unpinned_dependency(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'dependencies = ["requests>=2.31,<3"]',
        'dependencies = ["requests>=2.31,<3", "rich"]',
    )
    (clean_project / "src" / "clean_app" / "rich_use.py").write_text("import rich\n", encoding="utf-8")
    result = check(clean_project)
    unpinned = by_rule(result, "PDC304")
    assert len(unpinned) == 1
    assert "rich" in unpinned[0].message
    assert not by_rule(result, "PDC307")


def test_direct_url_dependency_is_not_unpinned(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'dependencies = ["requests>=2.31,<3"]',
        'dependencies = ["requests>=2.31,<3", "pkg @ https://example.com/pkg.whl"]',
    )
    result = check(clean_project)
    assert not any("pkg" in f.message for f in by_rule(result, "PDC304"))
    # undeclared/lock checks: pkg is not in uv.lock
    assert "PDC405" in rule_ids(result)


def test_duplicate_dev_groups(clean_project):
    append_to(
        clean_project / CLEAN_PYPROJECT,
        '\n[dependency-groups]\ndev = ["pytest>=8.0", "mypy>=1.10"]\n',
    )
    result = check(clean_project)
    finding = by_rule(result, "PDC305")[0]
    assert "pytest" in finding.message
    assert finding.severity == "medium"


def test_missing_dependency_group_and_cycle(clean_project):
    append_to(
        clean_project / CLEAN_PYPROJECT,
        '\n[dependency-groups]\ndocs = [{ include-group = "doc" }]\n',
    )
    result = check(clean_project)
    finding = by_rule(result, "PDC306")[0]
    assert "doc" in finding.message

    append_to(
        clean_project / CLEAN_PYPROJECT,
        'a = [{ include-group = "b" }]\nb = [{ include-group = "a" }]\n',
    )
    # replace the file's dependency-groups section with a cyclic pair
    text = (clean_project / CLEAN_PYPROJECT).read_text(encoding="utf-8")
    text = text.replace(
        '[dependency-groups]\ndocs = [{ include-group = "doc" }]\na = [{ include-group = "b" }]\nb = [{ include-group = "a" }]\n',
        '[dependency-groups]\na = [{ include-group = "b" }]\nb = [{ include-group = "a" }]\n',
    )
    (clean_project / CLEAN_PYPROJECT).write_text(text, encoding="utf-8")
    result = check(clean_project)
    finding = by_rule(result, "PDC310")[0]
    assert "a -> b -> a" in finding.message


def test_valid_include_group(clean_project):
    append_to(
        clean_project / CLEAN_PYPROJECT,
        '\n[dependency-groups]\nlint = ["ruff>=0.5"]\nci = [{ include-group = "lint" }]\n',
    )
    ids = rule_ids(check(clean_project))
    assert "PDC306" not in ids
    assert "PDC310" not in ids


def test_unused_core_dependency(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'dependencies = ["requests>=2.31,<3"]',
        'dependencies = ["requests>=2.31,<3", "pandas>=2.0"]',
    )
    result = check(clean_project)
    unused = by_rule(result, "PDC307")
    assert len(unused) == 1
    assert "pandas" in unused[0].message
    assert unused[0].severity == "low"


def test_unused_dependency_mapping_counts_as_used(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'dependencies = ["requests>=2.31,<3"]',
        'dependencies = ["requests>=2.31,<3", "pyyaml>=6.0"]',
    )
    with (clean_project / "src" / "clean_app" / "cfg.py").open("w", encoding="utf-8") as fh:
        fh.write("import yaml\n")
    result = check(clean_project)
    assert not any("pyyaml" in f.message for f in by_rule(result, "PDC307"))


def test_unused_ignore_config(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'dependencies = ["requests>=2.31,<3"]',
        'dependencies = ["requests>=2.31,<3", "pandas>=2.0"]',
    )
    append_to(clean_project / CLEAN_PYPROJECT, '\n[tool.pyproject-doctor]\nunused-ignore = ["pandas"]\n')
    assert not by_rule(check(clean_project), "PDC307")


def test_optional_dependencies_not_flagged_unused(clean_project):
    with (clean_project / "src" / "clean_app" / "only.py").open("w", encoding="utf-8") as fh:
        fh.write("import requests\n")
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'dev = ["pytest>=8.0", "ruff>=0.5"]',
        'dev = ["pytest>=8.0", "ruff>=0.5", "mypy>=1.10"]',
    )
    result = check(clean_project)
    assert not any("mypy" in f.message for f in by_rule(result, "PDC307"))
    # but mypy is not imported either, and not undeclared because it is declared
    assert not any("mypy" in f.message for f in by_rule(result, "PDC308"))


def test_undeclared_import(clean_project):
    (clean_project / "src" / "clean_app" / "net.py").write_text(
        "import httpx\nimport yaml\nfrom requests import get\n", encoding="utf-8"
    )
    result = check(clean_project)
    undeclared = by_rule(result, "PDC308")
    messages = [f.message for f in undeclared]
    assert any("httpx" in m for m in messages)
    assert any("yaml" in m for m in messages)
    assert not any("requests" in m for m in messages)
    assert undeclared[0].severity == "medium"


def test_optional_try_import_is_not_undeclared(clean_project):
    (clean_project / "src" / "clean_app" / "opt.py").write_text(
        "try:\n    import ujson\nexcept ImportError:\n    ujson = None\n", encoding="utf-8"
    )
    assert "PDC308" not in rule_ids(check(clean_project))


def test_undeclared_ignore_config(clean_project):
    (clean_project / "src" / "clean_app" / "net.py").write_text("import httpx\n", encoding="utf-8")
    append_to(clean_project / CLEAN_PYPROJECT, '\n[tool.pyproject-doctor]\nundeclared-ignore = ["httpx"]\n')
    assert "PDC308" not in rule_ids(check(clean_project))


def test_shadowed_dependency(clean_project):
    (clean_project / "requests.py").write_text("def get(*args, **kwargs):\n    raise RuntimeError('local stub')\n", encoding="utf-8")
    result = check(clean_project)
    finding = by_rule(result, "PDC309")[0]
    assert "requests" in finding.message


def test_stdlib_and_local_imports_never_undeclared(clean_project):
    (clean_project / "src" / "clean_app" / "use.py").write_text(
        "import json\nimport clean_app\nfrom clean_app.cli import main\n", encoding="utf-8"
    )
    assert "PDC308" not in rule_ids(check(clean_project))


# ---------------------------------------------------------------- PDC4xx uv.lock
def test_uv_lock_missing_low_without_uv_hint(clean_project):
    (clean_project / "uv.lock").unlink()
    replace_in(clean_project / "README.md", "a fresh `uv.lock`", "a fresh lockfile")
    result = check(clean_project)
    finding = by_rule(result, "PDC401")[0]
    assert finding.severity == "low"
    assert finding.path == "uv.lock"


def test_uv_lock_missing_medium_with_tool_uv(clean_project):
    (clean_project / "uv.lock").unlink()
    append_to(clean_project / CLEAN_PYPROJECT, "\n[tool.uv]\n")
    result = check(clean_project)
    finding = by_rule(result, "PDC406")[0]
    assert finding.severity == "medium"
    assert result.status == "FAIL"
    assert "PDC401" not in rule_ids(result)


def test_uv_lock_missing_medium_when_readme_mentions_uv(clean_project):
    (clean_project / "uv.lock").unlink()
    append_to(clean_project / "README.md", "\n```bash\nuv sync\n```\n")
    finding = by_rule(check(clean_project), "PDC406")[0]
    assert finding.severity == "medium"


def test_uv_lock_missing_not_flagged_without_deps_or_hint(make_project):
    root = make_project(
        {
            "pyproject.toml": '[build-system]\nrequires = ["hatchling>=1.25"]\nbuild-backend = "hatchling.build"\n\n[project]\nname = "nodeps"\nversion = "0.1.0"\n',
        }
    )
    assert "PDC401" not in rule_ids(check(root))


def test_uv_lock_invalid_toml(clean_project):
    (clean_project / "uv.lock").write_text("version = 1\n[[package\n", encoding="utf-8")
    result = check(clean_project)
    finding = by_rule(result, "PDC402")[0]
    assert finding.severity == "high"
    assert finding.path == "uv.lock"


def test_uv_lock_without_packages(clean_project):
    (clean_project / "uv.lock").write_text('version = 1\nrequires-python = ">=3.10"\n', encoding="utf-8")
    result = check(clean_project)
    assert "PDC402" in rule_ids(result)


def test_uv_lock_requires_python_drift(clean_project):
    replace_in(clean_project / "uv.lock", 'requires-python = ">=3.10"', 'requires-python = ">=3.9"')
    result = check(clean_project)
    finding = by_rule(result, "PDC403")[0]
    assert ">=3.9" in finding.message
    assert ">=3.10" in finding.message


def test_uv_lock_requires_python_equivalent_formatting_is_ok(clean_project):
    replace_in(clean_project / "uv.lock", 'requires-python = ">=3.10"', 'requires-python = ">= 3.10"')
    assert "PDC403" not in rule_ids(check(clean_project))


def test_uv_lock_project_version_mismatch(clean_project):
    replace_in(clean_project / "uv.lock", 'version = "0.4.0"', 'version = "0.3.0"')
    result = check(clean_project)
    finding = by_rule(result, "PDC404")[0]
    assert "0.4.0" in finding.message
    assert "0.3.0" in finding.message
    assert finding.line is not None


def test_uv_lock_project_missing(clean_project):
    text = (clean_project / "uv.lock").read_text(encoding="utf-8")
    text = text.replace(
        '[[package]]\nname = "clean-app"\nversion = "0.4.0"\nsource = { editable = "." }\ndependencies = [\n    { name = "requests" },\n]\n\n[package.metadata]\nrequires-dist = [{ name = "requests", specifier = ">=2.31,<3" }]\n\n[package.metadata.requires-dev]\ndev = [\n    { name = "pytest", specifier = ">=8.0" },\n    { name = "ruff", specifier = ">=0.5" },\n]\n\n',
        "",
    )
    (clean_project / "uv.lock").write_text(text, encoding="utf-8")
    result = check(clean_project)
    finding = by_rule(result, "PDC404")[0]
    assert "not recorded" in finding.message


def test_uv_lock_project_check_skipped_when_package_false(clean_project):
    replace_in(clean_project / "uv.lock", 'version = "0.4.0"\nsource = { editable = "." }', 'version = "0.0.1"\nsource = { editable = "." }')
    append_to(clean_project / CLEAN_PYPROJECT, "\n[tool.uv]\npackage = false\n")
    assert "PDC404" not in rule_ids(check(clean_project))


def test_uv_lock_missing_direct_dependencies(clean_project):
    replace_in(
        clean_project / CLEAN_PYPROJECT,
        'dependencies = ["requests>=2.31,<3"]',
        'dependencies = ["requests>=2.31,<3", "httpx>=0.27"]',
    )
    (clean_project / "src" / "clean_app" / "net.py").write_text("import httpx\n", encoding="utf-8")
    result = check(clean_project)
    finding = by_rule(result, "PDC405")[0]
    assert "httpx" in finding.message


# ---------------------------------------------------------------- PDC5xx hygiene
def test_missing_gitignore(clean_project):
    (clean_project / ".gitignore").unlink()
    result = check(clean_project)
    assert "PDC501" in rule_ids(result)


def test_gitignore_incomplete(clean_project):
    (clean_project / ".gitignore").write_text(".env\n", encoding="utf-8")
    result = check(clean_project)
    finding = by_rule(result, "PDC502")[0]
    assert "__pycache__/" in finding.message
    assert ".venv/" in finding.message


def test_gitignore_venv_alternative(clean_project):
    (clean_project / ".gitignore").write_text("__pycache__/\nvenv/\n", encoding="utf-8")
    assert "PDC502" not in rule_ids(check(clean_project))


def test_missing_tests(clean_project):
    shutil.rmtree(clean_project / "tests")
    result = check(clean_project)
    # removing tests also leaves pytest unused only in dev extras (never flagged)
    assert "PDC503" in rule_ids(result)


def test_test_file_at_root_counts(clean_project):
    shutil.rmtree(clean_project / "tests")
    (clean_project / "test_root.py").write_text("def test_x():\n    assert True\n", encoding="utf-8")
    assert "PDC503" not in rule_ids(check(clean_project))


def test_missing_changelog(clean_project):
    (clean_project / "CHANGELOG.md").unlink()
    assert "PDC504" in rule_ids(check(clean_project))


def test_missing_ci(clean_project):
    shutil.rmtree(clean_project / "ci")
    assert "PDC505" in rule_ids(check(clean_project))


def test_github_workflows_counts_as_ci(clean_project):
    shutil.rmtree(clean_project / "ci")
    wf = clean_project / ".github" / "workflows"
    wf.mkdir(parents=True)
    (wf / "ci.yml").write_text("name: CI\n", encoding="utf-8")
    assert "PDC505" not in rule_ids(check(clean_project))


# ---------------------------------------------------------------- config & warnings
def test_disable_config_and_cli_disable(clean_project):
    (clean_project / ".python-version").unlink()
    (clean_project / "CHANGELOG.md").unlink()
    assert {"PDC201", "PDC504"} <= set(rule_ids(check(clean_project)))
    append_to(clean_project / CLEAN_PYPROJECT, '\n[tool.pyproject-doctor]\ndisable = ["PDC201", "missing-changelog"]\n')
    result = check(clean_project)
    assert "PDC201" not in rule_ids(result)
    assert "PDC504" not in rule_ids(result)
    assert result.disabled == ["PDC201", "PDC504"]

    (clean_project / "CHANGELOG.md").write_text("# c\n", encoding="utf-8")
    result2 = check(clean_project, extra_disable=("PDC201",))
    assert result2.disabled == ["PDC201", "PDC504"]
    assert "PDC201" not in rule_ids(result2)


def test_unknown_disable_rule_produces_warning(clean_project):
    append_to(clean_project / CLEAN_PYPROJECT, '\n[tool.pyproject-doctor]\ndisable = ["PDC999"]\n')
    result = check(clean_project)
    assert any("PDC999" in warning for warning in result.warnings)
    assert result.findings == []


def test_bad_config_types_produce_warnings(clean_project):
    append_to(clean_project / CLEAN_PYPROJECT, '\n[tool.pyproject-doctor]\ndisable = "PDC201"\nweird-key = 1\n')
    result = check(clean_project)
    assert any("must be a list of strings" in warning for warning in result.warnings)
    assert any("unknown key 'weird-key'" in warning for warning in result.warnings)
    assert result.findings == []


def test_config_not_a_table(clean_project):
    append_to(clean_project / CLEAN_PYPROJECT, '\n[tool.pyproject-doctor]\npyproject-doctor = 1\n')
    # [tool.pyproject-doctor] already exists; write a conflicting non-table instead
    text = (clean_project / CLEAN_PYPROJECT).read_text(encoding="utf-8")
    text = text.replace("\n[tool.pyproject-doctor]\npyproject-doctor = 1\n", '\n[tool]\npyproject-doctor = 1\n')
    (clean_project / CLEAN_PYPROJECT).write_text(text, encoding="utf-8")
    result = check(clean_project)
    assert any("not a table" in warning for warning in result.warnings)


def test_import_scan_warnings_surface_in_result(clean_project):
    (clean_project / "src" / "clean_app" / "broken.py").write_text("def broken(:\n", encoding="utf-8")
    result = check(clean_project)
    assert any("syntax error" in warning for warning in result.warnings)
