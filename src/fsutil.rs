//! Small filesystem helpers with Python `pathlib` / `os` semantics (POSIX strings).

use crate::pytext::{decode_utf8_sig, universal_newlines};
pub use crate::pytext::{join_display, normalise_path};
use regex::Regex;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadErr {
    NotFound,
    Permission,
    IsDir,
    Decode,
    Other,
}

impl ReadErr {
    pub fn class_name(self) -> &'static str {
        match self {
            ReadErr::NotFound => "FileNotFoundError",
            ReadErr::Permission => "PermissionError",
            ReadErr::IsDir => "IsADirectoryError",
            ReadErr::Decode => "UnicodeDecodeError",
            ReadErr::Other => "OSError",
        }
    }
}

pub fn exists(path: &str) -> bool {
    fs::metadata(path).is_ok()
}

pub fn is_file(path: &str) -> bool {
    fs::metadata(path).map(|m| m.is_file()).unwrap_or(false)
}

pub fn is_dir(path: &str) -> bool {
    fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
}

fn classify_io(err: &std::io::Error) -> ReadErr {
    match err.kind() {
        std::io::ErrorKind::NotFound => ReadErr::NotFound,
        std::io::ErrorKind::PermissionDenied => ReadErr::Permission,
        std::io::ErrorKind::IsADirectory => ReadErr::IsDir,
        _ => match err.raw_os_error() {
            Some(2) => ReadErr::NotFound,
            Some(13) => ReadErr::Permission,
            Some(21) => ReadErr::IsDir,
            _ => ReadErr::Other,
        },
    }
}

/// `Path.read_text(encoding="utf-8-sig")`: strips a UTF-8 BOM and translates newlines.
pub fn read_text_sig(path: &str) -> Result<String, ReadErr> {
    let bytes = fs::read(path).map_err(|e| classify_io(&e))?;
    let text = decode_utf8_sig(&bytes).map_err(|_| ReadErr::Decode)?;
    Ok(universal_newlines(&text))
}

/// `Path.read_text(encoding="utf-8-sig", errors="ignore")`.
pub fn read_text_sig_ignore(path: &str) -> Result<String, ReadErr> {
    let bytes = fs::read(path).map_err(|e| classify_io(&e))?;
    let data = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let text = String::from_utf8_lossy(data).into_owned();
    Ok(universal_newlines(&text))
}

/// `Path.read_text(encoding="utf-8-sig", errors="replace")`.
pub fn read_text_sig_replace(path: &str) -> Result<String, ReadErr> {
    let bytes = fs::read(path).map_err(|e| classify_io(&e))?;
    let data = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let text = String::from_utf8_lossy(data).into_owned();
    Ok(universal_newlines(&text))
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_file: bool,
    pub is_dir: bool,
}

/// `list(Path(dir).iterdir())` (order as the filesystem returns it).
pub fn iterdir(dir: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return out,
    };
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let path = join_display(dir, &name);
        let meta = fs::metadata(&path);
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let is_file = meta.as_ref().map(|m| m.is_file()).unwrap_or(false);
        out.push(Entry {
            name,
            path,
            is_file,
            is_dir,
        });
    }
    out
}

fn path_parts(path: &str) -> Vec<&str> {
    path.split('/').filter(|p| !p.is_empty()).collect()
}

/// `path.relative_to(base).as_posix()` when `path` is inside `base`.
pub fn relative_posix(base: &str, path: &str) -> Option<String> {
    let b = normalise_path(base);
    let p = normalise_path(path);
    if b == "." {
        if p.starts_with('/') {
            return None;
        }
        return Some(p);
    }
    let bp = path_parts(&b);
    let pp = path_parts(&p);
    if b.starts_with('/') != p.starts_with('/') {
        return None;
    }
    if pp.len() < bp.len() {
        return None;
    }
    if pp[..bp.len()] != bp[..] {
        return None;
    }
    let rest = &pp[bp.len()..];
    if rest.is_empty() {
        Some(".".to_string())
    } else {
        Some(rest.join("/"))
    }
}

pub fn name_of(path: &str) -> String {
    match path.rfind('/') {
        Some(idx) => path[idx + 1..].to_string(),
        None => path.to_string(),
    }
}

pub fn parent_of(path: &str) -> String {
    let normal = normalise_path(path);
    match normal.rfind('/') {
        Some(0) => "/".to_string(),
        Some(idx) => normal[..idx].to_string(),
        None => ".".to_string(),
    }
}

pub fn suffix_of(path: &str) -> String {
    let normal = normalise_path(path);
    let name = name_of(&normal);
    match name.rfind('.') {
        Some(idx) if idx > 0 && idx + 1 < name.len() => name[idx..].to_string(),
        _ => String::new(),
    }
}

pub fn stem_of(path: &str) -> String {
    let normal = normalise_path(path);
    let name = name_of(&normal);
    match name.rfind('.') {
        Some(idx) if idx > 0 => name[..idx].to_string(),
        _ => name,
    }
}

/// Compare paths like Python `PurePosixPath` ordering (tuple of parts).
pub fn cmp_parts(a: &str, b: &str) -> std::cmp::Ordering {
    let na = normalise_path(a);
    let nb = normalise_path(b);
    let pa = path_parts(&na);
    let pb = path_parts(&nb);
    pa.cmp(&pb)
}

fn component_to_regex(pattern: &str) -> Regex {
    let mut re = String::from("^");
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            '[' => {
                // find closing ]
                let mut j = i + 1;
                let mut cls = String::new();
                if j < chars.len() && (chars[j] == '!' || chars[j] == '^') {
                    cls.push('^');
                    j += 1;
                }
                let mut found = false;
                let mut first = true;
                while j < chars.len() {
                    if chars[j] == ']' && !first {
                        found = true;
                        break;
                    }
                    first = false;
                    if chars[j] == '\\' || chars[j] == '[' {
                        cls.push('\\');
                    }
                    cls.push(chars[j]);
                    j += 1;
                }
                if found {
                    re.push('[');
                    re.push_str(&cls);
                    re.push(']');
                    i = j;
                } else {
                    re.push_str("\\[");
                }
            }
            other => {
                if "\\.^$+{}()|".contains(other) {
                    re.push('\\');
                }
                re.push(other);
            }
        }
        i += 1;
    }
    re.push('$');
    Regex::new(&re).unwrap_or_else(|_| Regex::new("^$").unwrap())
}

/// `fnmatch.fnmatchcase(name, pattern)` on POSIX (no case normalisation).
pub fn fnmatchcase(name: &str, pattern: &str) -> bool {
    component_to_regex(pattern).is_match(name)
}

fn has_wildcard(component: &str) -> bool {
    component.contains('*') || component.contains('?') || component.contains('[')
}

/// `Path(base).glob(pattern)`: returns display paths (base-joined), deterministic order.
pub fn glob(base: &str, pattern: &str) -> Vec<String> {
    if pattern.is_empty() || pattern.starts_with('/') {
        return Vec::new();
    }
    let comps: Vec<&str> = pattern
        .split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .collect();
    if comps.is_empty() {
        return Vec::new();
    }
    let mut current: Vec<String> = vec![String::new()]; // relative paths from base
    for (idx, comp) in comps.iter().enumerate() {
        let last = idx + 1 == comps.len();
        let mut next: Vec<String> = Vec::new();
        if *comp == "**" {
            let mut stack: Vec<String> = current.clone();
            let mut all: Vec<String> = Vec::new();
            while let Some(rel) = stack.pop() {
                all.push(rel.clone());
                let dir_path = if rel.is_empty() {
                    base.to_string()
                } else {
                    join_display(base, &rel)
                };
                for entry in iterdir(&dir_path) {
                    if entry.is_dir {
                        let child_rel = if rel.is_empty() {
                            entry.name.clone()
                        } else {
                            format!("{}/{}", rel, entry.name)
                        };
                        stack.push(child_rel);
                    }
                }
            }
            all.sort();
            for rel in all {
                next.push(rel);
            }
            if last {
                // "**" at the end matches files and directories
                let mut out = Vec::new();
                for rel in &next {
                    if rel.is_empty() {
                        out.push(normalise_path(base));
                    } else {
                        out.push(join_display(base, rel));
                    }
                }
                return out;
            }
            current = next;
            continue;
        }
        let wildcard = has_wildcard(comp);
        let comp_re = if wildcard {
            Some(component_to_regex(comp))
        } else {
            None
        };
        for rel in &current {
            if let Some(re) = &comp_re {
                let dir_path = if rel.is_empty() {
                    base.to_string()
                } else {
                    join_display(base, rel)
                };
                for entry in iterdir(&dir_path) {
                    if re.is_match(&entry.name) {
                        let child_rel = if rel.is_empty() {
                            entry.name.clone()
                        } else {
                            format!("{}/{}", rel, entry.name)
                        };
                        next.push(child_rel);
                    }
                }
            } else {
                let child_rel = if rel.is_empty() {
                    comp.to_string()
                } else {
                    format!("{}/{}", rel, comp)
                };
                let child_path = join_display(base, &child_rel);
                if exists(&child_path) {
                    next.push(child_rel);
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    current
        .into_iter()
        .filter(|rel| exists(&join_display(base, rel)))
        .map(|rel| join_display(base, &rel))
        .collect()
}

/// Recursively list every entry under `base` (not following directory symlinks),
/// like `sorted(Path(base).rglob("*"))` (relative display paths, sorted by parts).
pub fn rglob_all(base: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut stack: Vec<String> = vec![String::new()];
    while let Some(rel) = stack.pop() {
        let dir_path = if rel.is_empty() {
            base.to_string()
        } else {
            join_display(base, &rel)
        };
        for entry in iterdir(&dir_path) {
            let child_rel = if rel.is_empty() {
                entry.name.clone()
            } else {
                format!("{}/{}", rel, entry.name)
            };
            out.push(child_rel.clone());
            // Path.rglob does not follow directory symlinks: check symlink_metadata
            let full = join_display(base, &child_rel);
            let is_real_dir = fs::symlink_metadata(&full)
                .map(|m| m.is_dir())
                .unwrap_or(false);
            if is_real_dir {
                stack.push(child_rel);
            }
        }
    }
    out.sort_by(|a, b| cmp_parts(a, b));
    out
}

/// `sorted(Path(base).rglob("*.py"))` returning base-joined display paths.
pub fn rglob_py(base: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for rel in rglob_all(base) {
        let name = name_of(&rel);
        if !name.ends_with(".py") {
            continue;
        }
        let rel_parts: Vec<&str> = {
            let parts: Vec<&str> = rel.split('/').collect();
            if parts.len() <= 1 {
                Vec::new()
            } else {
                parts[..parts.len() - 1].to_vec()
            }
        };
        if rel_parts
            .iter()
            .any(|p| SKIP_DIRS.contains(p) || p.ends_with(".egg-info"))
        {
            continue;
        }
        let full = join_display(base, &rel);
        if is_file(&full) {
            found.push(full);
        }
    }
    found.sort_by(|a, b| cmp_parts(a, b));
    found
}

pub static SKIP_DIRS: &[&str] = &[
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
];

/// `Path(path).name` for the walker.
pub fn path_is_dir_entry(path: &str) -> bool {
    Path::new(path).is_dir()
}
