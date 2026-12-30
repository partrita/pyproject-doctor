//! Import scanning and dependency-name <-> import-name mapping.

use crate::fsutil;
use crate::pyscan::scan_source;
use crate::pytext::{py_lower, universal_newlines};
use crate::requirements::normalize_name;
pub use crate::stdlib_data::STDLIB_MODULES;
use std::collections::BTreeSet;

/// Distribution name (PEP 503 normalized) -> top-level import name(s) that differ from the
/// distribution name.
pub static DIST_TO_IMPORT: &[(&str, &[&str])] = &[
    ("pyyaml", &["yaml"]),
    ("pillow", &["PIL"]),
    ("pillow-simd", &["PIL"]),
    ("opencv-python", &["cv2"]),
    ("opencv-python-headless", &["cv2"]),
    ("opencv-contrib-python", &["cv2"]),
    ("beautifulsoup4", &["bs4"]),
    ("scikit-learn", &["sklearn"]),
    ("scikit-image", &["skimage"]),
    ("python-dateutil", &["dateutil"]),
    ("python-dotenv", &["dotenv"]),
    ("python-slugify", &["slugify"]),
    ("python-magic", &["magic"]),
    ("python-jose", &["jose"]),
    ("python-json-logger", &["pythonjsonlogger"]),
    ("python-multipart", &["multipart"]),
    ("python-pptx", &["pptx"]),
    ("python-docx", &["docx"]),
    ("python-telegram-bot", &["telegram"]),
    ("attrs", &["attr", "attrs"]),
    ("pyjwt", &["jwt"]),
    ("pyzmq", &["zmq"]),
    ("pycryptodome", &["Crypto"]),
    ("pycryptodomex", &["Cryptodome"]),
    ("pyopenssl", &["OpenSSL"]),
    ("pysocks", &["socks"]),
    ("pyusb", &["usb"]),
    ("paho-mqtt", &["paho"]),
    ("pymupdf", &["fitz", "pymupdf"]),
    ("pypdf2", &["PyPDF2"]),
    ("protobuf", &["google"]),
    ("grpcio", &["grpc"]),
    ("google-api-python-client", &["googleapiclient"]),
    ("google-genai", &["google"]),
    ("google-generativeai", &["google"]),
    ("google-cloud-storage", &["google"]),
    ("google-cloud-bigquery", &["google"]),
    ("google-auth", &["google"]),
    ("google-auth-oauthlib", &["google_auth_oauthlib"]),
    ("azure-core", &["azure"]),
    ("azure-storage-blob", &["azure"]),
    ("azure-identity", &["azure"]),
    ("biopython", &["Bio"]),
    ("scikit-bio", &["skbio"]),
    ("sentence-transformers", &["sentence_transformers"]),
    ("huggingface-hub", &["huggingface_hub"]),
    ("antlr4-python3-runtime", &["antlr4"]),
    ("backports-tarfile", &["backports"]),
    ("discord-py", &["discord"]),
    ("importlib-metadata", &["importlib_metadata"]),
    ("msgpack-python", &["msgpack"]),
    ("typing-extensions", &["typing_extensions"]),
    ("typing-inspection", &["typing_inspection"]),
    ("pywin32", &["win32com", "win32api", "pythoncom"]),
    ("websocket-client", &["websocket"]),
    ("jaraco-classes", &["jaraco"]),
    ("jaraco-context", &["jaraco"]),
    ("jaraco-functools", &["jaraco"]),
    ("packageurl-python", &["packageurl"]),
    ("ruamel-yaml", &["ruamel"]),
    ("setuptools-scm", &["setuptools_scm"]),
    ("colorama", &["colorama"]),
    ("deprecated", &["deprecated"]),
    ("google-crc32c", &["google_crc32c"]),
    ("opentelemetry-api", &["opentelemetry"]),
    ("opentelemetry-sdk", &["opentelemetry"]),
    ("opentelemetry-exporter-otlp", &["opentelemetry"]),
    ("prometheus-client", &["prometheus_client"]),
    ("sentry-sdk", &["sentry_sdk"]),
    ("scipy", &["scipy"]),
    ("matplotlib", &["matplotlib"]),
    ("numpy", &["numpy"]),
    ("pandas", &["pandas"]),
    ("networkx", &["networkx"]),
    ("sqlalchemy", &["sqlalchemy"]),
    ("pydantic", &["pydantic"]),
    ("rich", &["rich"]),
    ("click", &["click"]),
    ("typer", &["typer"]),
    ("fastapi", &["fastapi"]),
    ("uvicorn", &["uvicorn"]),
    ("flask", &["flask"]),
    ("django", &["django"]),
    ("requests", &["requests"]),
    ("httpx", &["httpx"]),
    ("aiohttp", &["aiohttp"]),
    ("tqdm", &["tqdm"]),
];

/// Lower-cased top-level import names a distribution is likely to provide.
pub fn import_candidates(dist_name: &str) -> Vec<String> {
    let key = normalize_name(dist_name);
    let mut candidates: Vec<String> = Vec::new();
    if let Some((_, mapped)) = DIST_TO_IMPORT.iter().find(|(k, _)| *k == key) {
        for m in mapped.iter() {
            candidates.push(py_lower(m));
        }
    }
    candidates.push(key.replace('-', "_"));
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut ordered: Vec<String> = Vec::new();
    for candidate in candidates {
        if seen.insert(candidate.clone()) {
            ordered.push(candidate);
        }
    }
    ordered
}

#[derive(Debug, Clone, Default)]
pub struct ImportUsage {
    pub files_scanned: usize,
    pub imports: Vec<(String, Vec<String>)>,
    pub optional_imports: Vec<(String, Vec<String>)>,
    pub warnings: Vec<String>,
}

impl ImportUsage {
    pub fn all_modules(&self) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = BTreeSet::new();
        for (name, _) in &self.imports {
            out.insert(name.clone());
        }
        for (name, _) in &self.optional_imports {
            out.insert(name.clone());
        }
        out
    }

    pub fn files_for(&self, module: &str) -> Vec<String> {
        if let Some((_, files)) = self.imports.iter().find(|(name, _)| name == module) {
            if !files.is_empty() {
                return files.clone();
            }
        }
        if let Some((_, files)) = self
            .optional_imports
            .iter()
            .find(|(name, _)| name == module)
        {
            if !files.is_empty() {
                return files.clone();
            }
        }
        Vec::new()
    }

    fn record(&mut self, top: &str, rel: &str, optional: bool) {
        if top.is_empty() || top == "__future__" {
            return;
        }
        let bucket = if optional {
            &mut self.optional_imports
        } else {
            &mut self.imports
        };
        if let Some((_, files)) = bucket.iter_mut().find(|(name, _)| name == top) {
            if !files.iter().any(|f| f == rel) {
                files.push(rel.to_string());
            }
        } else {
            bucket.push((top.to_string(), vec![rel.to_string()]));
        }
    }
}

/// All `*.py` files under `target` (recursive), skipping virtualenvs/caches/build dirs.
pub fn iter_python_files(target: &str) -> Vec<String> {
    fsutil::rglob_py(target)
}

/// Parse every Python file under `target` and collect top-level imports.
pub fn scan_imports(target: &str) -> ImportUsage {
    let mut usage = ImportUsage::default();
    for path in iter_python_files(target) {
        let rel = match fsutil::relative_posix(target, &path) {
            Some(r) => r,
            None => continue,
        };
        let source = match fsutil::read_text_sig(&path) {
            Ok(text) => text,
            Err(kind) => {
                usage
                    .warnings
                    .push(format!("{rel}: cannot read ({})", kind.class_name()));
                continue;
            }
        };
        let source = universal_newlines(&source);
        match scan_source(&source) {
            Ok(events) => {
                usage.files_scanned += 1;
                for event in events {
                    usage.record(&event.top, &rel, event.optional);
                }
            }
            Err(err) => {
                usage.warnings.push(format!(
                    "{rel}: syntax error at line {}: {}",
                    err.line, err.msg
                ));
            }
        }
    }
    usage
}

/// Names that belong to the project itself (src layout, top-level packages/modules).
pub fn discover_local_modules(target: &str) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut add = |name: &str| {
        if !name.is_empty() {
            let lower = py_lower(name);
            names.insert(lower.clone());
            if name.contains('-') {
                names.insert(name.replace('-', "_").to_lowercase());
            } else {
                names.insert(lower);
            }
        }
    };
    let src = fsutil::join_display(target, "src");
    if fsutil::is_dir(&src) {
        for entry in fsutil::iterdir(&src) {
            if entry.is_dir {
                let init = fsutil::join_display(&entry.path, "__init__.py");
                if fsutil::exists(&init) || has_py_file(&entry.path) {
                    add(&entry.name);
                }
            } else if fsutil::suffix_of(&entry.path) == ".py" {
                add(&fsutil::stem_of(&entry.path));
            }
        }
    }
    for entry in fsutil::iterdir(target) {
        if entry.is_dir && fsutil::exists(&fsutil::join_display(&entry.path, "__init__.py")) {
            add(&entry.name);
        } else if entry.is_file && fsutil::suffix_of(&entry.path) == ".py" {
            add(&fsutil::stem_of(&entry.path));
        }
    }
    names
}

fn has_py_file(dir: &str) -> bool {
    for rel in fsutil::rglob_all(dir) {
        if fsutil::name_of(&rel).ends_with(".py") {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_candidates_mapping() {
        assert_eq!(import_candidates("pyyaml"), vec!["yaml", "pyyaml"]);
        assert!(import_candidates("pillow").contains(&"pil".to_string()));
        assert!(import_candidates("opencv-python-headless").contains(&"cv2".to_string()));
        assert!(import_candidates("beautifulsoup4").contains(&"bs4".to_string()));
        assert!(import_candidates("scikit-learn").contains(&"sklearn".to_string()));
        assert!(import_candidates("python-dateutil").contains(&"dateutil".to_string()));
        assert!(import_candidates("scikit-bio").contains(&"skbio".to_string()));
        assert_eq!(
            import_candidates("Some_Unknown.Pkg"),
            vec!["some_unknown_pkg"]
        );
        assert_eq!(import_candidates("requests"), vec!["requests"]);
    }

    #[test]
    fn stdlib_set_contains_common_modules() {
        for module in [
            "os",
            "sys",
            "json",
            "pathlib",
            "dataclasses",
            "typing",
            "__future__",
        ] {
            assert!(
                crate::stdlib_data::STDLIB_MODULES.contains(&module),
                "{module}"
            );
        }
    }
}
