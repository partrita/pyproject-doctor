"""Import scanning (via :mod:`ast`) and dependency-name <-> import-name mapping."""

from __future__ import annotations

import ast
import sys
from dataclasses import dataclass, field
from pathlib import Path

from .requirements import normalize_name

SKIP_DIRS = frozenset(
    {
        ".git",
        ".hg",
        ".svn",
        ".venv",
        "venv",
        "env",
        ".env",
        "node_modules",
        "__pycache__",
        "build",
        "dist",
        ".tox",
        ".nox",
        ".mypy_cache",
        ".pytest_cache",
        ".ruff_cache",
        ".idea",
        ".vscode",
        "site-packages",
        ".eggs",
        ".cache",
    }
)

STDLIB_MODULES: frozenset[str] = frozenset(
    set(getattr(sys, "stdlib_module_names", ())) | set(sys.builtin_module_names) | {"__future__"}
)

# Distribution name (PEP 503 normalized) -> top-level import name(s) that differ from the distribution name.
DIST_TO_IMPORT: dict[str, tuple[str, ...]] = {
    "pyyaml": ("yaml",),
    "pillow": ("PIL",),
    "pillow-simd": ("PIL",),
    "opencv-python": ("cv2",),
    "opencv-python-headless": ("cv2",),
    "opencv-contrib-python": ("cv2",),
    "beautifulsoup4": ("bs4",),
    "scikit-learn": ("sklearn",),
    "scikit-image": ("skimage",),
    "python-dateutil": ("dateutil",),
    "python-dotenv": ("dotenv",),
    "python-slugify": ("slugify",),
    "python-magic": ("magic",),
    "python-jose": ("jose",),
    "python-json-logger": ("pythonjsonlogger",),
    "python-multipart": ("multipart",),
    "python-pptx": ("pptx",),
    "python-docx": ("docx",),
    "python-telegram-bot": ("telegram",),
    "attrs": ("attr", "attrs"),
    "pyjwt": ("jwt",),
    "pyzmq": ("zmq",),
    "pycryptodome": ("Crypto",),
    "pycryptodomex": ("Cryptodome",),
    "pyopenssl": ("OpenSSL",),
    "pysocks": ("socks",),
    "pyusb": ("usb",),
    "paho-mqtt": ("paho",),
    "pymupdf": ("fitz", "pymupdf"),
    "pypdf2": ("PyPDF2",),
    "protobuf": ("google",),
    "grpcio": ("grpc",),
    "google-api-python-client": ("googleapiclient",),
    "google-genai": ("google",),
    "google-generativeai": ("google",),
    "google-cloud-storage": ("google",),
    "google-cloud-bigquery": ("google",),
    "google-auth": ("google",),
    "google-auth-oauthlib": ("google_auth_oauthlib",),
    "azure-core": ("azure",),
    "azure-storage-blob": ("azure",),
    "azure-identity": ("azure",),
    "biopython": ("Bio",),
    "scikit-bio": ("skbio",),
    "sentence-transformers": ("sentence_transformers",),
    "huggingface-hub": ("huggingface_hub",),
    "antlr4-python3-runtime": ("antlr4",),
    "backports-tarfile": ("backports",),
    "discord-py": ("discord",),
    "importlib-metadata": ("importlib_metadata",),
    "msgpack-python": ("msgpack",),
    "typing-extensions": ("typing_extensions",),
    "typing-inspection": ("typing_inspection",),
    "pywin32": ("win32com", "win32api", "pythoncom"),
    "websocket-client": ("websocket",),
    "jaraco-classes": ("jaraco",),
    "jaraco-context": ("jaraco",),
    "jaraco-functools": ("jaraco",),
    "packageurl-python": ("packageurl",),
    "ruamel-yaml": ("ruamel",),
    "setuptools-scm": ("setuptools_scm",),
    "colorama": ("colorama",),
    "deprecated": ("deprecated",),
    "google-crc32c": ("google_crc32c",),
    "opentelemetry-api": ("opentelemetry",),
    "opentelemetry-sdk": ("opentelemetry",),
    "opentelemetry-exporter-otlp": ("opentelemetry",),
    "prometheus-client": ("prometheus_client",),
    "sentry-sdk": ("sentry_sdk",),
    "scipy": ("scipy",),
    "matplotlib": ("matplotlib",),
    "numpy": ("numpy",),
    "pandas": ("pandas",),
    "networkx": ("networkx",),
    "sqlalchemy": ("sqlalchemy",),
    "pydantic": ("pydantic",),
    "rich": ("rich",),
    "click": ("click",),
    "typer": ("typer",),
    "fastapi": ("fastapi",),
    "uvicorn": ("uvicorn",),
    "flask": ("flask",),
    "django": ("django",),
    "requests": ("requests",),    "httpx": ("httpx",),
    "aiohttp": ("aiohttp",),
    "tqdm": ("tqdm",),
}


def import_candidates(dist_name: str) -> list[str]:
    """Lower-cased top-level import names a distribution is likely to provide."""
    key = normalize_name(dist_name)
    candidates: list[str] = []
    for mapped in DIST_TO_IMPORT.get(key, ()):  # pragma: no branch - small table
        candidates.append(mapped.lower())
    candidates.append(key.replace("-", "_"))
    seen: set[str] = set()
    ordered: list[str] = []
    for candidate in candidates:
        if candidate not in seen:
            seen.add(candidate)
            ordered.append(candidate)
    return ordered


@dataclass
class ImportUsage:
    files_scanned: int = 0
    imports: dict[str, list[str]] = field(default_factory=dict)
    optional_imports: dict[str, list[str]] = field(default_factory=dict)
    warnings: list[str] = field(default_factory=list)

    def all_modules(self) -> set[str]:
        return set(self.imports) | set(self.optional_imports)

    def files_for(self, module: str) -> list[str]:
        return self.imports.get(module) or self.optional_imports.get(module) or []


def _is_optional_try(node: ast.Try) -> bool:
    """True when the try block guards imports with try/except ImportError (optional dependency pattern)."""
    for handler in node.handlers:
        if handler.type is None:
            return True
        names: list[str] = []
        if isinstance(handler.type, ast.Name):
            names.append(handler.type.id)
        elif isinstance(handler.type, ast.Tuple):
            names.extend(elt.id for elt in handler.type.elts if isinstance(elt, ast.Name))
        if any(name in ("ImportError", "ModuleNotFoundError", "Exception", "BaseException") for name in names):
            return True
    return False


class _ImportVisitor(ast.NodeVisitor):
    def __init__(self, rel_path: str, usage: ImportUsage):
        self.rel_path = rel_path
        self.usage = usage
        self.optional_depth = 0

    def _record(self, top: str) -> None:
        if not top or top == "__future__":
            return
        bucket = self.usage.optional_imports if self.optional_depth > 0 else self.usage.imports
        files = bucket.setdefault(top, [])
        if self.rel_path not in files:
            files.append(self.rel_path)

    def visit_Import(self, node: ast.Import) -> None:
        for alias in node.names:
            self._record(alias.name.split(".")[0])

    def visit_ImportFrom(self, node: ast.ImportFrom) -> None:
        if node.level and node.level > 0:
            return  # relative import: local by definition
        if node.module:
            self._record(node.module.split(".")[0])

    def visit_Try(self, node: ast.Try) -> None:
        if _is_optional_try(node):
            self.optional_depth += 1
            for stmt in node.body:
                self.visit(stmt)
            for handler in node.handlers:
                for stmt in handler.body:
                    self.visit(stmt)
            self.optional_depth -= 1
            for stmt in node.orelse:
                self.visit(stmt)
            for stmt in node.finalbody:
                self.visit(stmt)
        else:
            self.generic_visit(node)


def iter_python_files(target: Path) -> list[Path]:
    """All ``*.py`` files under ``target`` (recursive), skipping virtualenvs/caches/build dirs."""
    found: list[Path] = []
    for path in sorted(target.rglob("*.py")):
        try:
            rel_parts = path.relative_to(target).parts[:-1]
        except ValueError:
            continue
        if any(part in SKIP_DIRS or part.endswith(".egg-info") for part in rel_parts):
            continue
        if path.is_file():
            found.append(path)
    return found


def scan_imports(target: Path) -> ImportUsage:
    """Parse every Python file under ``target`` and collect top-level imports."""
    usage = ImportUsage()
    for path in iter_python_files(target):
        rel = path.relative_to(target).as_posix()
        try:
            source = path.read_text(encoding="utf-8-sig")
        except (OSError, UnicodeDecodeError) as exc:
            usage.warnings.append(f"{rel}: cannot read ({exc.__class__.__name__})")
            continue
        try:
            tree = ast.parse(source, filename=rel)
        except SyntaxError as exc:
            usage.warnings.append(f"{rel}: syntax error at line {exc.lineno}: {exc.msg}")
            continue
        usage.files_scanned += 1
        _ImportVisitor(rel, usage).visit(tree)
    return usage


def discover_local_modules(target: Path) -> set[str]:
    """Names that belong to the project itself (src layout, top-level packages/modules)."""
    names: set[str] = set()

    def add(name: str) -> None:
        if name:
            names.add(name.lower())
            names.add(name.replace("-", "_").lower())

    src = target / "src"
    if src.is_dir():
        for entry in src.iterdir():
            if entry.is_dir():
                if (entry / "__init__.py").exists() or any(entry.rglob("*.py")):
                    add(entry.name)
            elif entry.suffix == ".py":
                add(entry.stem)
    for entry in target.iterdir():
        if entry.is_dir() and (entry / "__init__.py").exists():
            add(entry.name)
        elif entry.is_file() and entry.suffix == ".py":
            add(entry.stem)
    return names
