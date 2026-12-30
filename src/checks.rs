//! All pyproject-doctor checks and the engine that runs them.

use crate::fsutil;
use crate::imports::{discover_local_modules, import_candidates, scan_imports, STDLIB_MODULES};
use crate::json::JsonValue;
use crate::project::{find_line, Project, TomlParseError};
use crate::pytext::{char_len, py_lower, py_repr_value, py_strip, py_type_name};
use crate::requirements::{normalize_name, parse_requirement, Requirement};
use crate::rules::{lookup_rule, rule_by_id, severity_rank, Rule};
use crate::specifiers::{normalize_specifier_text, parse_specifier, SpecifierSet};
use regex::{Regex, RegexBuilder};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub static SPDX_CLASSIFIER_HINTS: &[(&str, &str)] = &[
    ("MIT", "MIT License"),
    ("Apache-2.0", "Apache Software License"),
    ("BSD-2-Clause", "BSD License"),
    ("BSD-3-Clause", "BSD License"),
    ("GPL-2.0-only", "GNU General Public License v2"),
    ("GPL-2.0-or-later", "GNU General Public License v2"),
    ("GPL-3.0-only", "GNU General Public License v3"),
    ("GPL-3.0-or-later", "GNU General Public License v3"),
    ("LGPL-2.1-only", "GNU Lesser General Public License v2"),
    ("LGPL-3.0-only", "GNU Lesser General Public License v3"),
    ("AGPL-3.0-only", "GNU Affero General Public License v3"),
    ("MPL-2.0", "Mozilla Public License 2.0"),
    ("ISC", "ISC License"),
    ("Unlicense", "The Unlicense"),
];

fn re_badge() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        RegexBuilder::new(
            r"!\[[^\]]*\]\([^)]*(?:shields\.io|badge|badgen|actions/workflows|codecov|coveralls|travis)|<img[^>]+(?:shields\.io|badge|actions/workflows)",
        )
        .case_insensitive(true)
        .build()
        .unwrap()
    })
}

fn re_suggest_python() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:>=|~=|==|>)\s*(\d+\.\d+(?:\.\d+)?)").unwrap())
}

fn re_py_version_pin() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d+\.\d+(?:\.\d+)?$").unwrap())
}

fn re_uv_use() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\buv (?:sync|lock|run|add)\b|astral-sh/setup-uv|uv\.lock").unwrap()
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: &'static str,
    pub name: &'static str,
    pub severity: &'static str,
    pub title: &'static str,
    pub message: String,
    pub path: String,
    pub line: Option<usize>,
    pub hint: String,
}

#[derive(Debug, Clone)]
pub struct CheckResult {
    pub findings: Vec<Finding>,
    pub stats: Vec<(String, JsonValue)>,
    pub warnings: Vec<String>,
    pub disabled: Vec<String>,
    pub fail_on: String,
    pub status: String,
}

impl CheckResult {
    pub fn count_by_severity(&self) -> (i64, i64, i64) {
        let mut high = 0i64;
        let mut medium = 0i64;
        let mut low = 0i64;
        for finding in &self.findings {
            match finding.severity {
                "high" => high += 1,
                "medium" => medium += 1,
                _ => low += 1,
            }
        }
        (high, medium, low)
    }

    pub fn stat_int(&self, key: &str) -> i64 {
        self.stats
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| match v {
                JsonValue::Int(i) => Some(*i),
                _ => None,
            })
            .unwrap_or(0)
    }

    pub fn stat_str(&self, key: &str) -> Option<&str> {
        self.stats
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, Default)]
struct Deps {
    core: Vec<Requirement>,
    extras: Vec<(String, Vec<Requirement>)>,
    groups: Vec<(String, Vec<Requirement>)>,
    includes: Vec<(String, Vec<String>)>,
}

impl Deps {
    fn all_reqs(&self) -> Vec<&Requirement> {
        let mut out: Vec<&Requirement> = Vec::new();
        for req in &self.core {
            out.push(req);
        }
        for (_, items) in &self.extras {
            for req in items {
                out.push(req);
            }
        }
        for (_, items) in &self.groups {
            for req in items {
                out.push(req);
            }
        }
        out
    }

    fn has_any(&self) -> bool {
        !self.core.is_empty()
            || self.extras.iter().any(|(_, items)| !items.is_empty())
            || self.groups.iter().any(|(_, items)| !items.is_empty())
    }

    fn extras_get(&self, name: &str) -> Option<&Vec<Requirement>> {
        self.extras.iter().find(|(g, _)| g == name).map(|(_, r)| r)
    }

    fn groups_get(&self, name: &str) -> Option<&Vec<Requirement>> {
        self.groups.iter().find(|(g, _)| g == name).map(|(_, r)| r)
    }
}

pub fn finding_sort_key(finding: &Finding) -> (i32, &'static str, &str, usize, &str) {
    (
        -(severity_rank(finding.severity) as i32),
        finding.rule,
        finding.path.as_str(),
        finding.line.unwrap_or(0),
        finding.message.as_str(),
    )
}

fn find_group_cycle(graph: &[(String, Vec<String>)]) -> Option<Vec<String>> {
    fn dfs(
        node: &str,
        graph: &[(String, Vec<String>)],
        state: &mut BTreeMap<String, u8>,
        stack: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        state.insert(node.to_string(), 1);
        stack.push(node.to_string());
        if let Some((_, neighbors)) = graph.iter().find(|(k, _)| k == node) {
            for nxt in neighbors {
                if !graph.iter().any(|(k, _)| k == nxt) {
                    continue;
                }
                let st = state.get(nxt).copied().unwrap_or(0);
                if st == 1 {
                    let pos = stack.iter().position(|s| s == nxt).unwrap_or(0);
                    let mut cycle: Vec<String> = stack[pos..].to_vec();
                    cycle.push(nxt.clone());
                    return Some(cycle);
                }
                if st == 0 {
                    if let Some(cycle) = dfs(nxt, graph, state, stack) {
                        return Some(cycle);
                    }
                }
            }
        }
        stack.pop();
        state.insert(node.to_string(), 2);
        None
    }
    let mut state: BTreeMap<String, u8> = BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();
    for (node, _) in graph {
        if state.get(node).copied().unwrap_or(0) == 0 {
            if let Some(cycle) = dfs(node, graph, &mut state, &mut stack) {
                return Some(cycle);
            }
        }
    }
    None
}

fn jget<'a>(value: &'a JsonValue, key: &str) -> Option<&'a JsonValue> {
    value.get(key)
}

fn is_dict(value: Option<&JsonValue>) -> bool {
    matches!(value, Some(JsonValue::Object(_)))
}

fn as_list(value: Option<&JsonValue>) -> Option<&Vec<JsonValue>> {
    match value {
        Some(JsonValue::Array(items)) => Some(items),
        _ => None,
    }
}

fn as_str(value: Option<&JsonValue>) -> Option<&str> {
    match value {
        Some(JsonValue::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn is_none_or_empty_str(value: Option<&JsonValue>) -> bool {
    match value {
        None => true,
        Some(JsonValue::Str(s)) => s.is_empty(),
        _ => false,
    }
}

fn re_escape(text: &str) -> String {
    regex::escape(text)
}

struct Doctor {
    target: String,
    text: String,
    py: JsonValue,
    has_pyproject: bool,
    parse_error: Option<TomlParseError>,
    config: crate::project::DoctorConfig,
    toml_parser: &'static str,
    findings: Vec<Finding>,
    warnings: Vec<String>,
    disabled: BTreeSet<String>,
    stats: Vec<(String, JsonValue)>,
    requires_python_spec: Option<SpecifierSet>,
    requires_python_raw: Option<String>,
    project_name: Option<String>,
    deps: Deps,
}

impl Doctor {
    fn new(project: Project, extra_disable: &[String]) -> Doctor {
        let py = match &project.pyproject {
            Some(v @ JsonValue::Object(_)) => v.clone(),
            _ => JsonValue::Object(Vec::new()),
        };
        let mut warnings = project.config.warnings.clone();
        let mut disabled: BTreeSet<String> = BTreeSet::new();
        let tokens: Vec<String> = project
            .config
            .disable
            .iter()
            .cloned()
            .chain(extra_disable.iter().cloned())
            .collect();
        for token in tokens {
            match lookup_rule(&token) {
                None => warnings.push(format!("disable: unknown rule '{token}'")),
                Some(rule) => {
                    disabled.insert(rule.id.to_string());
                }
            }
        }
        Doctor {
            target: project.target,
            text: project.pyproject_text,
            py,
            has_pyproject: project.pyproject_path.is_some(),
            parse_error: project.parse_error,
            config: project.config,
            toml_parser: project.toml_parser,
            findings: Vec::new(),
            warnings,
            disabled,
            stats: Vec::new(),
            requires_python_spec: None,
            requires_python_raw: None,
            project_name: None,
            deps: Deps::default(),
        }
    }

    // ------------------------------------------------------------------ utils
    fn add(
        &mut self,
        rule_id: &str,
        message: impl Into<String>,
        path: &str,
        line: Option<usize>,
        hint: impl Into<String>,
    ) {
        if self.disabled.contains(rule_id) {
            return;
        }
        let rule: &'static Rule = rule_by_id(rule_id);
        self.findings.push(Finding {
            rule: rule.id,
            name: rule.name,
            severity: rule.severity,
            title: rule.title,
            message: message.into(),
            path: path.to_string(),
            line,
            hint: hint.into(),
        });
    }

    fn add_default(
        &mut self,
        rule_id: &str,
        message: impl Into<String>,
        line: Option<usize>,
        hint: impl Into<String>,
    ) {
        self.add(rule_id, message, "pyproject.toml", line, hint);
    }

    fn safe_read(&self, path: &str) -> Option<String> {
        fsutil::read_text_sig(path).ok()
    }

    fn path_or_glob_exists(&self, pattern: &str) -> bool {
        let direct = fsutil::join_display(&self.target, pattern);
        if fsutil::exists(&direct) {
            return true;
        }
        !fsutil::glob(&self.target, pattern).is_empty()
    }

    fn root_file_starting(&self, prefixes: &[&str]) -> Option<String> {
        let mut entries = fsutil::iterdir(&self.target);
        entries.sort_by(|a, b| fsutil::cmp_parts(&a.path, &b.path));
        for entry in entries {
            if entry.is_file {
                let lower = py_lower(&entry.name);
                if prefixes.iter().any(|p| lower.starts_with(p)) {
                    return Some(entry.path);
                }
            }
        }
        None
    }

    fn project_table(&self) -> JsonValue {
        match self.py.get("project") {
            Some(JsonValue::Object(entries)) => JsonValue::Object(entries.clone()),
            _ => JsonValue::Object(Vec::new()),
        }
    }

    fn stat_set(&mut self, key: &str, value: JsonValue) {
        if let Some(entry) = self.stats.iter_mut().find(|(k, _)| k == key) {
            entry.1 = value;
        } else {
            self.stats.push((key.to_string(), value));
        }
    }

    fn stat_setdefault(&mut self, key: &str, value: JsonValue) {
        if !self.stats.iter().any(|(k, _)| k == key) {
            self.stats.push((key.to_string(), value));
        }
    }

    // ------------------------------------------------------------------ engine
    fn run(mut self, fail_on: &str) -> CheckResult {
        self.check_repo_hygiene();
        if !self.has_pyproject {
            self.add_default(
                "PDC101",
                "no pyproject.toml found in the target directory",
                None,
                "add a pyproject.toml such as:\n[build-system]\nrequires = [\"hatchling>=1.25\"]\nbuild-backend = \"hatchling.build\"\n\n[project]\nname = \"my-package\"\nversion = \"0.1.0\"\nrequires-python = \">=3.10\"",
            );
            return self.finish(fail_on);
        }
        if let Some(error) = self.parse_error.clone() {
            self.add_default(
                "PDC102",
                format!("pyproject.toml is not valid TOML: {}", error.message),
                error.line,
                "fix the TOML syntax error at the reported line; `python -m tomllib pyproject.toml` (3.11+) shows the same message",
            );
            return self.finish(fail_on);
        }

        let has_project = self.check_project_metadata();
        self.check_build_system();
        self.check_python_version_file();
        if has_project {
            self.collect_dependencies();
            self.check_dependency_rules();
            self.check_import_rules();
            self.check_uv_lock();
        }
        self.finish(fail_on)
    }

    fn finish(mut self, fail_on: &str) -> CheckResult {
        self.findings
            .sort_by(|a, b| finding_sort_key(a).cmp(&finding_sort_key(b)));
        let threshold = severity_rank(fail_on);
        let status = if self
            .findings
            .iter()
            .any(|f| severity_rank(f.severity) >= threshold)
        {
            "FAIL"
        } else {
            "PASS"
        };
        for key in [
            "python_files",
            "imports",
            "dependencies",
            "optional_dependencies",
            "dependency_groups",
            "uv_lock_packages",
        ] {
            self.stat_setdefault(key, JsonValue::Int(0));
        }
        self.stat_set("toml_parser", JsonValue::Str(self.toml_parser.to_string()));
        CheckResult {
            findings: self.findings,
            stats: self.stats,
            warnings: self.warnings,
            disabled: self.disabled.into_iter().collect(),
            fail_on: fail_on.to_string(),
            status: status.to_string(),
        }
    }

    // ------------------------------------------------------------------ metadata
    fn check_project_metadata(&mut self) -> bool {
        let project = self.project_table();
        if matches!(&project, JsonValue::Object(entries) if entries.is_empty()) {
            let tool = jget(&self.py, "tool");
            let poetry = tool.and_then(|t| jget(t, "poetry"));
            if is_dict(poetry) {
                let line = find_line(&self.text, r"^\s*\[tool\.poetry", 1);
                self.add_default(
                    "PDC104",
                    "metadata is declared under [tool.poetry] instead of [project]",
                    line,
                    "move name/version/dependencies to the standard [project] table (PEP 621); Poetry >= 2 reads it natively",
                );
            } else {
                let line = find_line(&self.text, r"^\s*\[project\]", 1);
                self.add_default(
                    "PDC103",
                    "no [project] table found in pyproject.toml",
                    line,
                    "add a [project] table with name, version, description, readme, license, requires-python and dependencies",
                );
            }
            return false;
        }

        let name = as_str(jget(&project, "name"));
        match name {
            Some(value) if !py_strip(value).is_empty() => {
                self.project_name = Some(py_strip(value).to_string());
            }
            _ => {
                self.add_default(
                    "PDC105",
                    "[project].name is missing or empty",
                    None,
                    "add name = \"my-package\" under [project]",
                );
            }
        }

        let version = as_str(jget(&project, "version"));
        let dynamic: Vec<&str> = as_list(jget(&project, "dynamic"))
            .map(|items| items.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        let has_version = version.map(|v| !py_strip(v).is_empty()).unwrap_or(false);
        if !has_version && !dynamic.contains(&"version") {
            self.add_default(
                "PDC106",
                "neither [project].version nor dynamic = [\"version\"] is set",
                None,
                "add version = \"0.1.0\" under [project], or list \"version\" in dynamic",
            );
        }

        let description = as_str(jget(&project, "description"));
        if !description
            .map(|v| !py_strip(v).is_empty())
            .unwrap_or(false)
        {
            self.add_default(
                "PDC107",
                "[project].description is missing",
                None,
                "add description = \"One line about what the project does\"",
            );
        }

        self.check_readme(&project);
        self.check_license(&project);

        let authors = jget(&project, "authors");
        let authors_ok = match as_list(authors) {
            Some(items) => items.iter().any(|a| {
                matches!(a, JsonValue::Object(_))
                    && (is_truthy(a.get("name")) || is_truthy(a.get("email")))
            }),
            None => false,
        };
        if !authors_ok {
            self.add_default(
                "PDC117",
                "[project].authors is missing or empty",
                None,
                "add authors = [{ name = \"Your Name\", email = \"you@example.com\" }]",
            );
        }

        // Python: any(isinstance(k, str) and isinstance(v, str) for k, v in urls.items())
        let urls = jget(&project, "urls");
        let urls_ok = match urls {
            Some(JsonValue::Object(entries)) => {
                entries.iter().any(|(_, v)| matches!(v, JsonValue::Str(_)))
            }
            _ => false,
        };
        if !urls_ok {
            self.add_default(
                "PDC118",
                "[project.urls] is missing",
                None,
                "add [project.urls] with Homepage / Repository / Issues links",
            );
        }

        self.check_requires_python(&project);
        true
    }

    fn check_readme(&mut self, project: &JsonValue) {
        let readme_value = jget(project, "readme").cloned();
        let mut readme_path: Option<String> = None;
        let mut readme_text: Option<String> = None;
        let field_line = find_line(&self.text, r"^\s*readme\s*=", 1);

        match &readme_value {
            Some(JsonValue::Str(value)) if !py_strip(value).is_empty() => {
                let candidate = fsutil::join_display(&self.target, value);
                if fsutil::is_file(&candidate) {
                    readme_path = Some(candidate);
                } else {
                    self.add_default(
                        "PDC109",
                        format!(
                            "[project].readme points to '{value}', but that file does not exist"
                        ),
                        field_line,
                        "create the file or fix the readme path",
                    );
                }
            }
            Some(JsonValue::Object(_)) => {
                let table = readme_value.as_ref().unwrap();
                let file_ref = as_str(jget(table, "file"));
                let text_ref = as_str(jget(table, "text"));
                if let Some(file_value) = file_ref.filter(|v| !py_strip(v).is_empty()) {
                    let candidate = fsutil::join_display(&self.target, file_value);
                    if fsutil::is_file(&candidate) {
                        readme_path = Some(candidate);
                    } else {
                        self.add_default(
                            "PDC109",
                            format!(
                                "[project].readme.file points to '{file_value}', but that file does not exist"
                            ),
                            field_line,
                            "create the file or fix the readme path",
                        );
                    }
                } else if let Some(text_value) = text_ref {
                    readme_text = Some(text_value.to_string());
                } else {
                    self.add_default(
                        "PDC108",
                        "[project].readme table has neither 'file' nor 'text'",
                        field_line,
                        "use readme = \"README.md\" instead of an incomplete table",
                    );
                }
            }
            value if !is_none_or_empty_str(value.as_ref()) => {
                self.add_default(
                    "PDC108",
                    "[project].readme has an unexpected value",
                    field_line,
                    "set readme = \"README.md\"",
                );
            }
            _ => {}
        }

        if is_none_or_empty_str(readme_value.as_ref()) {
            let existing = self.root_file_starting(&["readme"]);
            if let Some(existing_path) = existing {
                let name = fsutil::name_of(&existing_path);
                readme_path = Some(existing_path);
                let line = find_line(&self.text, r"^\s*\[project\]", 1);
                self.add_default(
                    "PDC108",
                    format!("a README file exists ({name}) but [project].readme is not set"),
                    line,
                    format!("add readme = \"{name}\" under [project]"),
                );
            } else {
                self.add(
                    "PDC109",
                    "no README file (README.md / README.rst) found in the project root",
                    "README.md",
                    None,
                    "add README.md and set readme = \"README.md\" under [project]",
                );
            }
        }

        if readme_text.is_none() {
            if let Some(path) = &readme_path {
                readme_text = self.safe_read(path);
            }
        }
        let readme_text = match readme_text {
            Some(t) => t,
            None => return,
        };
        let rel = match &readme_path {
            Some(path) => {
                fsutil::relative_posix(&self.target, path).unwrap_or_else(|| fsutil::name_of(path))
            }
            None => "pyproject.toml".to_string(),
        };
        let stripped = py_strip(&readme_text);
        let length = char_len(stripped);
        if length < 200 {
            self.add(
                "PDC110",
                format!("{rel} has only {length} character(s) - too short to explain the project"),
                &rel,
                Some(1),
                "add a one-line pitch, install instructions and a usage example",
            );
        }
        if !re_badge().is_match(&readme_text) {
            self.add(
                "PDC111",
                format!("{rel} contains no badges (CI / version / Python / license)"),
                &rel,
                Some(1),
                "add shields.io or GitHub Actions badges at the top of the README",
            );
        }
    }

    fn check_license(&mut self, project: &JsonValue) {
        let license_value = jget(project, "license").cloned();
        let license_files_value = jget(project, "license-files").cloned();
        let root_license = self.root_file_starting(&["license", "licence", "copying"]);
        let license_line = find_line(&self.text, r"^\s*license\s*=", 1);
        let project_line = find_line(&self.text, r"^\s*\[project\]", 1);

        let mut referenced_file_ok = false;
        if is_none_or_empty_str(license_value.as_ref()) {
            self.add_default(
                "PDC112",
                "[project].license is not set",
                project_line,
                "add an SPDX license string such as license = \"MIT\" under [project], plus license-files = [\"LICENSE\"]",
            );
        } else {
            match license_value.as_ref().unwrap() {
                JsonValue::Object(_) => {
                    let table = license_value.as_ref().unwrap();
                    let file_ref = as_str(jget(table, "file")).map(|s| s.to_string());
                    self.add_default(
                        "PDC115",
                        "license = { ... } table is deprecated by PEP 639",
                        license_line,
                        "use an SPDX string instead: license = \"MIT\" and license-files = [\"LICENSE\"]",
                    );
                    if let Some(file_value) =
                        file_ref.as_deref().filter(|v| !py_strip(v).is_empty())
                    {
                        let candidate = fsutil::join_display(&self.target, file_value);
                        if fsutil::is_file(&candidate) {
                            referenced_file_ok = true;
                        } else {
                            self.add_default(
                                "PDC114",
                                format!(
                                    "license file '{file_value}' referenced by [project].license does not exist"
                                ),
                                license_line,
                                format!("create {file_value} or fix the license file path"),
                            );
                        }
                    } else if table.get("text").is_none() {
                        self.add_default(
                            "PDC112",
                            "[project].license table has neither 'file' nor 'text'",
                            license_line,
                            "replace it with license = \"MIT\"",
                        );
                    }
                }
                JsonValue::Str(value) => {
                    let spdx = py_strip(value).to_string();
                    let classifiers: Vec<&str> = as_list(jget(project, "classifiers"))
                        .map(|items| items.iter().filter_map(|v| v.as_str()).collect())
                        .unwrap_or_default();
                    let license_classifiers: Vec<&str> = classifiers
                        .into_iter()
                        .filter(|c| c.starts_with("License ::"))
                        .collect();
                    let expected = SPDX_CLASSIFIER_HINTS
                        .iter()
                        .find(|(k, _)| *k == spdx)
                        .map(|(_, v)| *v);
                    if !license_classifiers.is_empty() {
                        if let Some(expected) = expected {
                            let expected_lower = py_lower(expected);
                            if !license_classifiers
                                .iter()
                                .any(|c| py_lower(c).contains(&expected_lower))
                            {
                                self.add_default(
                                    "PDC116",
                                    format!(
                                        "license = \"{spdx}\" does not match classifiers: {}",
                                        license_classifiers.join(", ")
                                    ),
                                    license_line,
                                    format!(
                                        "align the classifier with \"License :: OSI Approved :: {expected}\" or update [project].license"
                                    ),
                                );
                            }
                        }
                    }
                }
                _ => {
                    self.add_default(
                        "PDC112",
                        "[project].license has an unexpected type",
                        license_line,
                        "set license = \"MIT\"",
                    );
                }
            }
        }

        let mut has_license_files_field = false;
        if let Some(JsonValue::Array(patterns)) = &license_files_value {
            if !patterns.is_empty() {
                has_license_files_field = true;
                for pattern in patterns {
                    if let Some(p) = pattern.as_str() {
                        if !py_strip(p).is_empty() && !self.path_or_glob_exists(p) {
                            let line = find_line(&self.text, r"^\s*license-files\s*=", 1);
                            self.add_default(
                                "PDC114",
                                format!("license-files pattern '{p}' matches no file"),
                                line,
                                "fix the pattern or add the license file it points to",
                            );
                        }
                    }
                }
            }
        }

        if root_license.is_none() && !has_license_files_field && !referenced_file_ok {
            self.add(
                "PDC113",
                "no LICENSE/COPYING file found in the project root",
                "LICENSE",
                None,
                "add a LICENSE file (for example the MIT license text) to the repository root",
            );
        }
    }

    fn check_requires_python(&mut self, project: &JsonValue) {
        let raw_value = jget(project, "requires-python").cloned();
        let line = find_line(&self.text, r"^\s*requires-python\s*=", 1);
        let raw_value = match raw_value {
            None => {
                let project_line = find_line(&self.text, r"^\s*\[project\]", 1);
                self.add_default(
                    "PDC119",
                    "[project].requires-python is not set",
                    project_line,
                    "add requires-python = \">=3.10\" under [project] (match the Python versions you test in CI)",
                );
                return;
            }
            Some(v) => v,
        };
        let raw = match &raw_value {
            JsonValue::Str(s) if !py_strip(s).is_empty() => s.clone(),
            other => {
                self.add_default(
                    "PDC120",
                    format!(
                        "[project].requires-python must be a non-empty string, got {}",
                        py_repr_value(other)
                    ),
                    line,
                    "use a PEP 440 specifier such as \">=3.10\"",
                );
                return;
            }
        };
        let spec = match parse_specifier(&raw) {
            Ok(spec) => spec,
            Err(exc) => {
                self.add_default(
                    "PDC120",
                    format!("[project].requires-python \"{raw}\" is not a valid specifier: {exc}"),
                    line,
                    "use comma-separated PEP 440 clauses, e.g. \">=3.10,<3.14\"",
                );
                return;
            }
        };
        if !spec.has_lower_bound() {
            self.add_default(
                "PDC121",
                format!(
                    "[project].requires-python \"{raw}\" has no lower bound (it allows every older Python too)"
                ),
                line,
                "add a minimum, e.g. requires-python = \">=3.10,<3.14\"",
            );
        }
        self.requires_python_spec = Some(spec);
        self.requires_python_raw = Some(raw);
    }

    fn check_build_system(&mut self) {
        let build_system = jget(&self.py, "build-system").cloned();
        let line = find_line(&self.text, r"^\s*\[build-system\]", 1);
        let build_system = match build_system {
            Some(v @ JsonValue::Object(_)) => v,
            _ => {
                self.add_default(
                    "PDC122",
                    "no [build-system] table found",
                    line,
                    "add:\n[build-system]\nrequires = [\"hatchling>=1.25\"]\nbuild-backend = \"hatchling.build\"",
                );
                return;
            }
        };
        let mut problems: Vec<&str> = Vec::new();
        let requires = jget(&build_system, "requires");
        let backend = jget(&build_system, "build-backend");
        let backend_ok = as_str(backend)
            .map(|s| !py_strip(s).is_empty())
            .unwrap_or(false);
        if !backend_ok {
            problems.push("build-backend is missing");
        }
        let requires_ok = as_list(requires)
            .map(|items| {
                items
                    .iter()
                    .any(|r| r.as_str().map(|s| !py_strip(s).is_empty()).unwrap_or(false))
            })
            .unwrap_or(false);
        if !requires_ok {
            problems.push("requires is empty");
        }
        if !problems.is_empty() {
            self.add_default(
                "PDC123",
                format!("[build-system] {}", problems.join("; ")),
                line,
                "set build-backend = \"hatchling.build\" and requires = [\"hatchling>=1.25\"]",
            );
        }

        let packages: Option<Vec<JsonValue>> = {
            let tool = jget(&self.py, "tool");
            let hatch = tool.and_then(|t| jget(t, "hatch"));
            let build = hatch.and_then(|h| jget(h, "build"));
            let targets = build.and_then(|b| jget(b, "targets"));
            let wheel = targets.and_then(|t| jget(t, "wheel"));
            match wheel.and_then(|w| jget(w, "packages")) {
                Some(JsonValue::Array(entries)) => Some(entries.clone()),
                _ => None,
            }
        };
        if let Some(entries) = packages {
            for entry in &entries {
                let Some(value) = entry.as_str() else {
                    continue;
                };
                if py_strip(value).is_empty() {
                    continue;
                }
                if !self.path_or_glob_exists(value) {
                    let pat = re_escape(value);
                    let line = find_line(&self.text, &pat, 1);
                    self.add_default(
                        "PDC124",
                        format!(
                            "[tool.hatch.build.targets.wheel].packages entry '{value}' does not exist"
                        ),
                        line,
                        "fix the path (src layout: \"src/<package>\") or create the package directory",
                    );
                }
            }
        }
    }

    // ------------------------------------------------------------------ python version
    fn suggest_python(&self) -> String {
        if let Some(raw) = &self.requires_python_raw {
            if let Some(caps) = re_suggest_python().captures(raw) {
                if let Some(m) = caps.get(1) {
                    return m.as_str().to_string();
                }
            }
        }
        "3.12".to_string()
    }

    fn check_python_version_file(&mut self) {
        let pv_path = fsutil::join_display(&self.target, ".python-version");
        if !fsutil::is_file(&pv_path) {
            self.add(
                "PDC201",
                "no .python-version file found",
                ".python-version",
                None,
                "echo 3.12 > .python-version (keep it within requires-python)",
            );
            return;
        }
        let content = match self.safe_read(&pv_path) {
            Some(c) => c,
            None => {
                self.add(
                    "PDC202",
                    ".python-version cannot be read as text",
                    ".python-version",
                    Some(1),
                    "write a single version such as 3.12",
                );
                return;
            }
        };
        let mut pin: Option<String> = None;
        let mut pin_line: Option<usize> = None;
        for (idx, raw_line) in crate::pytext::py_splitlines(&content)
            .into_iter()
            .enumerate()
        {
            let number = idx + 1;
            let line = py_strip(raw_line);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            pin = Some(line.to_string());
            pin_line = Some(number);
            break;
        }
        let pin = match pin {
            Some(p) => p,
            None => {
                self.add(
                    "PDC202",
                    ".python-version is empty",
                    ".python-version",
                    Some(1),
                    "write a single version such as 3.12",
                );
                return;
            }
        };
        if !re_py_version_pin().is_match(&pin) {
            self.add(
                "PDC202",
                format!(".python-version contains '{pin}', which is not a plain version"),
                ".python-version",
                pin_line,
                "write a single X.Y or X.Y.Z version such as 3.12 (no aliases or environment names)",
            );
            return;
        }
        let (Some(spec), Some(raw)) = (
            self.requires_python_spec.clone(),
            self.requires_python_raw.clone(),
        ) else {
            return;
        };
        let candidate = if pin.matches('.').count() == 2 {
            pin.clone()
        } else {
            format!("{pin}.0")
        };
        let allowed = spec.contains(&candidate).unwrap_or(true);
        if !allowed {
            let suggestion = self.suggest_python();
            let minor = pin.split('.').nth(1).unwrap_or("12").to_string();
            self.add(
                "PDC203",
                format!(
                    ".python-version pins Python {pin}, but requires-python \"{raw}\" does not allow {pin}"
                ),
                ".python-version",
                pin_line,
                format!(
                    "either set .python-version to a version allowed by requires-python (for example {suggestion}), or relax requires-python so it includes {pin} (e.g. \">=3.{minor}\")"
                ),
            );
        }
    }

    // ------------------------------------------------------------------ dependencies
    fn parse_req_list(&mut self, items: Option<&JsonValue>, scope: &str) -> Vec<Requirement> {
        let mut result: Vec<Requirement> = Vec::new();
        let items = match items {
            None => return result,
            Some(v) => v,
        };
        let list = match items {
            JsonValue::Array(list) => list,
            _ => {
                let tail = scope.rsplit('.').next().unwrap_or(scope);
                let tail = tail.trim_matches(|c| c == '[' || c == ']');
                let pattern = format!(r"^\s*{}\s*=", re_escape(tail));
                let line = find_line(&self.text, &pattern, 1);
                self.add_default(
                    "PDC301",
                    format!("{scope} must be a list of requirement strings"),
                    line,
                    "use a TOML array such as [\"requests>=2.31\"]",
                );
                return result;
            }
        };
        for item in list {
            match item {
                JsonValue::Str(text) => match parse_requirement(text) {
                    Ok(req) => result.push(req),
                    Err(exc) => {
                        let stripped = py_strip(text);
                        let line = if !stripped.is_empty() {
                            find_line(&self.text, &re_escape(stripped), 1)
                        } else {
                            None
                        };
                        self.add_default(
                            "PDC301",
                            format!("{scope}: {exc}"),
                            line,
                            "rewrite it as a valid PEP 508 requirement, e.g. \"package>=1.0\"",
                        );
                    }
                },
                other => {
                    self.add_default(
                        "PDC301",
                        format!(
                            "{scope} contains a non-string entry ({})",
                            py_type_name(other)
                        ),
                        None,
                        "use strings such as \"requests>=2.31\"",
                    );
                }
            }
        }
        result
    }

    fn collect_dependencies(&mut self) {
        let project = self.project_table();
        let mut deps = Deps {
            core: self.parse_req_list(jget(&project, "dependencies"), "[project].dependencies"),
            ..Default::default()
        };

        let extras_raw = jget(&project, "optional-dependencies").cloned();
        if let Some(extras_raw) = extras_raw {
            match &extras_raw {
                JsonValue::Object(entries) => {
                    for (group, items) in entries {
                        let scope = format!("[project.optional-dependencies].{group}");
                        let reqs = self.parse_req_list(Some(items), &scope);
                        deps.extras.push((group.clone(), reqs));
                    }
                }
                _ => {
                    let line = find_line(&self.text, r"^\s*\[project\.optional-dependencies\]", 1);
                    self.add_default(
                        "PDC301",
                        "[project].optional-dependencies must be a table of requirement lists",
                        line,
                        "declare extras like [project.optional-dependencies] with dev = [\"pytest>=8\"]",
                    );
                }
            }
        }

        let groups_raw = jget(&self.py, "dependency-groups").cloned();
        if let Some(groups_raw) = groups_raw {
            match &groups_raw {
                JsonValue::Object(entries) => {
                    for (group, items) in entries {
                        let mut includes: Vec<String> = Vec::new();
                        let mut reqs: Vec<Requirement> = Vec::new();
                        match items {
                            JsonValue::Array(list) => {
                                for item in list {
                                    match item {
                                        JsonValue::Object(_) => {
                                            let inc = as_str(jget(item, "include-group"));
                                            if let Some(value) = inc {
                                                includes.push(value.to_string());
                                            } else {
                                                let type_name = py_type_name(item);
                                                self.add_default(
                                                    "PDC301",
                                                    format!(
                                                        "[dependency-groups].{group} contains an unsupported entry ({type_name})"
                                                    ),
                                                    None,
                                                    "use requirement strings or { include-group = \"name\" }",
                                                );
                                            }
                                        }
                                        JsonValue::Str(text) => match parse_requirement(text) {
                                            Ok(req) => reqs.push(req),
                                            Err(exc) => {
                                                let stripped = py_strip(text);
                                                let line = if !stripped.is_empty() {
                                                    find_line(&self.text, &re_escape(stripped), 1)
                                                } else {
                                                    None
                                                };
                                                self.add_default(
                                                    "PDC301",
                                                    format!("[dependency-groups].{group}: {exc}"),
                                                    line,
                                                    "rewrite it as a valid PEP 508 requirement, e.g. \"pytest>=8.0\"",
                                                );
                                            }
                                        },
                                        other => {
                                            self.add_default(
                                                "PDC301",
                                                format!(
                                                    "[dependency-groups].{group} contains an unsupported entry ({})",
                                                    py_type_name(other)
                                                ),
                                                None,
                                                "use requirement strings or { include-group = \"name\" }",
                                            );
                                        }
                                    }
                                }
                            }
                            _ => {
                                self.add_default(
                                    "PDC301",
                                    format!("[dependency-groups].{group} must be a list"),
                                    None,
                                    "use a list of requirement strings or { include-group = \"other\" } entries",
                                );
                            }
                        }
                        deps.groups.push((group.clone(), reqs));
                        if !includes.is_empty() {
                            deps.includes.push((group.clone(), includes));
                        }
                    }
                }
                _ => {
                    let line = find_line(&self.text, r"^\s*\[dependency-groups\]", 1);
                    self.add_default(
                        "PDC301",
                        "[dependency-groups] must be a table of requirement lists",
                        line,
                        "declare [dependency-groups] groups with lists of requirement strings",
                    );
                }
            }
        }
        let core_unique: BTreeSet<String> = deps.core.iter().map(|r| r.key.clone()).collect();
        let optional_count: i64 = deps.extras.iter().map(|(_, v)| v.len() as i64).sum();
        let group_count = deps.groups.len() as i64;
        self.deps = deps;
        self.stat_set("dependencies", JsonValue::Int(core_unique.len() as i64));
        self.stat_set("optional_dependencies", JsonValue::Int(optional_count));
        self.stat_set("dependency_groups", JsonValue::Int(group_count));
    }

    fn check_duplicates(&mut self, reqs: &[Requirement], scope: &str) {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for req in reqs {
            *counts.entry(req.key.clone()).or_insert(0) += 1;
        }
        let mut reported: BTreeSet<String> = BTreeSet::new();
        for req in reqs {
            let count = counts.get(&req.key).copied().unwrap_or(0);
            if count < 2 || reported.contains(&req.key) {
                continue;
            }
            reported.insert(req.key.clone());
            let pattern = format!("[\"']{}", re_escape(&req.name));
            let line = find_line(&self.text, &pattern, 1);
            let mut raws: Vec<String> = Vec::new();
            for item in reqs {
                if item.key == req.key && !raws.iter().any(|r| r == &item.raw) {
                    raws.push(item.raw.clone());
                }
            }
            let listed: Vec<String> = raws.iter().map(|raw| format!("\"{raw}\"")).collect();
            self.add_default(
                "PDC302",
                format!(
                    "package '{}' is listed {count} times in {scope}: {}",
                    req.name,
                    listed.join(", ")
                ),
                line,
                format!(
                    "keep one entry (merge the constraints) and remove the duplicate '{}'",
                    req.raw
                ),
            );
        }
    }

    fn check_dependency_rules(&mut self) {
        let pkey = self.project_name.as_ref().map(|n| normalize_name(n));
        let core = self.deps.core.clone();
        let extras = self.deps.extras.clone();
        let groups = self.deps.groups.clone();

        self.check_duplicates(&core, "[project].dependencies");
        for (group, reqs) in &extras {
            let scope = format!("[project.optional-dependencies].{group}");
            self.check_duplicates(reqs, &scope);
        }
        for (group, reqs) in &groups {
            let scope = format!("[dependency-groups].{group}");
            self.check_duplicates(reqs, &scope);
        }

        if let Some(pkey) = &pkey {
            let mut self_reported: BTreeSet<String> = BTreeSet::new();
            let mut scopes: Vec<&Requirement> = Vec::new();
            scopes.extend(core.iter());
            for (_, reqs) in &extras {
                scopes.extend(reqs.iter());
            }
            for (_, reqs) in &groups {
                scopes.extend(reqs.iter());
            }
            for req in scopes {
                if &req.key == pkey && !self_reported.contains(&req.key) {
                    self_reported.insert(pkey.clone());
                    let line = find_line(&self.text, &re_escape(&req.raw), 1).or_else(|| {
                        find_line(&self.text, &format!("[\"']{}", re_escape(&req.name)), 1)
                    });
                    self.add_default(
                        "PDC303",
                        format!("the project depends on itself ('{}')", req.raw),
                        line,
                        format!(
                            "remove '{}' from the dependencies - it is the package built from this pyproject.toml",
                            req.name
                        ),
                    );
                }
            }
        }

        let mut seen_core: BTreeSet<String> = BTreeSet::new();
        for req in &core {
            if seen_core.contains(&req.key) {
                continue;
            }
            seen_core.insert(req.key.clone());
            if !req.has_constraint() {
                let line = find_line(
                    &self.text,
                    &format!("[\"']{}[\"']", re_escape(&req.name)),
                    1,
                );
                self.add_default(
                    "PDC304",
                    format!(
                        "runtime dependency '{}' has no version constraint",
                        req.name
                    ),
                    line,
                    format!(
                        "add a compatible range, e.g. \"{0}>=1.0\" (or \"{0}>=1.0,<2\")",
                        req.name
                    ),
                );
            }
        }

        // PDC305 duplicate dev groups
        let dev_extra = self.deps.extras_get("dev").cloned();
        let dev_group = self.deps.groups_get("dev").cloned();
        if let (Some(dev_extra), Some(dev_group)) = (dev_extra.as_ref(), dev_group.as_ref()) {
            if !dev_extra.is_empty() && !dev_group.is_empty() {
                let mut extra_keys: BTreeMap<String, &Requirement> = BTreeMap::new();
                for r in dev_extra {
                    extra_keys.insert(r.key.clone(), r);
                }
                let mut group_keys: BTreeMap<String, &Requirement> = BTreeMap::new();
                for r in dev_group {
                    group_keys.insert(r.key.clone(), r);
                }
                let overlap: Vec<String> = extra_keys
                    .keys()
                    .filter(|k| group_keys.contains_key(*k))
                    .cloned()
                    .collect();
                if !overlap.is_empty() {
                    let names: Vec<&str> = overlap
                        .iter()
                        .map(|k| group_keys.get(k).unwrap().name.as_str())
                        .collect();
                    let line = find_line(&self.text, r"^\s*dev\s*=", 1);
                    self.add_default(
                        "PDC305",
                        format!(
                            "packages listed in both [project.optional-dependencies].dev and [dependency-groups].dev: {}",
                            names.join(", ")
                        ),
                        line,
                        "pick one convention: PEP 735 [dependency-groups].dev (used by uv) or the dev extra",
                    );
                }
            }
        }

        // PDC306 missing include-group
        let defined_groups: BTreeSet<String> =
            self.deps.groups.iter().map(|(g, _)| g.clone()).collect();
        let includes = self.deps.includes.clone();
        for (group, refs) in &includes {
            for target in refs {
                if !defined_groups.contains(target) {
                    let mut line = find_line(
                        &self.text,
                        &re_escape(&format!("include-group = \"{target}\"")),
                        1,
                    );
                    if line.is_none() {
                        line = find_line(
                            &self.text,
                            &re_escape(&format!("include-group = '{target}'")),
                            1,
                        );
                    }
                    self.add_default(
                        "PDC306",
                        format!("[dependency-groups].{group} includes undefined group '{target}'"),
                        line,
                        format!(
                            "define {target} = [...] under [dependency-groups] or fix the include-group name"
                        ),
                    );
                }
            }
        }

        // PDC310 include cycle
        if let Some(cycle) = find_group_cycle(&self.deps.includes) {
            let line = find_line(&self.text, r"^\s*\[dependency-groups\]", 1);
            self.add_default(
                "PDC310",
                format!("dependency-group include cycle: {}", cycle.join(" -> ")),
                line,
                "remove one of the include-group references so the chain is acyclic",
            );
        }
    }

    fn check_import_rules(&mut self) {
        let usage = scan_imports(&self.target);
        self.stat_set("python_files", JsonValue::Int(usage.files_scanned as i64));
        self.stat_set("imports", JsonValue::Int(usage.all_modules().len() as i64));
        self.warnings.extend(usage.warnings.clone());

        let local = discover_local_modules(&self.target);
        let declared_keys: BTreeSet<String> =
            self.deps.all_reqs().iter().map(|r| r.key.clone()).collect();
        let mut declared_imports: BTreeSet<String> = BTreeSet::new();
        for key in &declared_keys {
            for candidate in import_candidates(key) {
                declared_imports.insert(candidate);
            }
        }
        let modules_lower: BTreeSet<String> =
            usage.all_modules().iter().map(|m| py_lower(m)).collect();
        let ignored_unused: BTreeSet<String> = self
            .config
            .unused_ignore
            .iter()
            .map(|t| normalize_name(t))
            .collect();
        let ignored_undeclared: BTreeSet<String> = self
            .config
            .undeclared_ignore
            .iter()
            .map(|t| py_lower(py_strip(t)))
            .filter(|t| !t.is_empty())
            .collect();
        let pkey = self.project_name.as_ref().map(|n| normalize_name(n));

        let core = self.deps.core.clone();
        if usage.files_scanned > 0 {
            let mut reported: BTreeSet<String> = BTreeSet::new();
            for req in &core {
                if reported.contains(&req.key) {
                    continue;
                }
                reported.insert(req.key.clone());
                if ignored_unused.contains(&req.key) {
                    continue;
                }
                if let Some(pkey) = &pkey {
                    if &req.key == pkey {
                        continue;
                    }
                }
                let candidates = import_candidates(&req.key);
                if candidates.iter().any(|c| modules_lower.contains(c)) {
                    continue;
                }
                let import_name = if candidates.len() == 1 {
                    candidates[0].clone()
                } else {
                    candidates.join("/")
                };
                let line = find_line(&self.text, &format!("[\"']{}", re_escape(&req.name)), 1);
                self.add_default(
                    "PDC307",
                    format!(
                        "'{}' is declared in [project].dependencies but no import of '{}' was found in {} Python file(s)",
                        req.name, import_name, usage.files_scanned
                    ),
                    line,
                    format!(
                        "remove it from [project].dependencies if unused, or keep it (CLI/plugin-only dependency) and add \"{}\" to [tool.pyproject-doctor].unused-ignore",
                        req.key
                    ),
                );
            }
        }

        let stdlib_lower: BTreeSet<String> = STDLIB_MODULES.iter().map(|m| py_lower(m)).collect();
        let mut module_names: Vec<String> = usage.imports.iter().map(|(m, _)| m.clone()).collect();
        module_names.sort();
        for module in module_names {
            let lower = py_lower(&module);
            if stdlib_lower.contains(&lower)
                || local.contains(&lower)
                || declared_imports.contains(&lower)
                || ignored_undeclared.contains(&lower)
            {
                continue;
            }
            let files = usage.files_for(&module);
            let shown = if files.len() > 3 {
                format!("{} ...", files[..3].join(", "))
            } else {
                files.join(", ")
            };
            let path = files.first().cloned().unwrap_or_default();
            self.add(
                "PDC308",
                format!("module '{module}' is imported ({shown}) but no dependency declares it"),
                &path,
                None,
                format!(
                    "add the package that provides \"{module}\" to [project].dependencies (or the appropriate optional group), or remove the import; silence with [tool.pyproject-doctor].undeclared-ignore = [\"{module}\"]"
                ),
            );
        }

        let mut sorted_keys: Vec<String> = declared_keys.into_iter().collect();
        sorted_keys.sort();
        for key in sorted_keys {
            if let Some(pkey) = &pkey {
                if &key == pkey {
                    continue;
                }
            }
            for candidate in import_candidates(&key) {
                if local.contains(&candidate) {
                    self.add_default(
                        "PDC309",
                        format!("local module/package '{candidate}' shadows dependency '{key}'"),
                        None,
                        "rename the local module/package, or remove the conflicting dependency",
                    );
                    break;
                }
            }
        }
    }

    // ------------------------------------------------------------------ uv.lock
    fn uv_in_use(&self) -> bool {
        if let Some(tool) = jget(&self.py, "tool") {
            if matches!(tool, JsonValue::Object(_)) && tool.get("uv").is_some() {
                return true;
            }
        }
        let mut candidates: Vec<String> = Vec::new();
        for entry in fsutil::iterdir(&self.target) {
            if entry.is_file && py_lower(&entry.name).starts_with("readme") {
                candidates.push(entry.path);
            }
        }
        for pattern in [
            "ci/*.yml",
            "ci/*.yaml",
            ".github/workflows/*.yml",
            ".github/workflows/*.yaml",
            "Makefile",
            "justfile",
        ] {
            candidates.extend(fsutil::glob(&self.target, pattern));
        }
        for path in candidates {
            let text = match fsutil::read_text_sig_ignore(&path) {
                Ok(t) => t,
                Err(_) => continue,
            };
            if re_uv_use().is_match(&text) {
                return true;
            }
        }
        false
    }

    fn check_uv_lock(&mut self) {
        let lock_path = fsutil::join_display(&self.target, "uv.lock");
        if !fsutil::is_file(&lock_path) {
            let uv_hint = self.uv_in_use();
            if !self.deps.has_any() && !uv_hint {
                return;
            }
            if uv_hint {
                self.add(
                    "PDC406",
                    "uv.lock is missing although the project uses uv ([tool.uv] or uv commands in docs/CI)",
                    "uv.lock",
                    None,
                    "run `uv lock` and commit uv.lock",
                );
            } else {
                self.add(
                    "PDC401",
                    "no uv.lock found (dependencies are declared)",
                    "uv.lock",
                    None,
                    "if you use uv: run `uv lock` and commit uv.lock; otherwise ignore or disable PDC401",
                );
            }
            return;
        }
        let lock_text = match fsutil::read_text_sig(&lock_path) {
            Ok(t) => t,
            Err(kind) => {
                self.add(
                    "PDC402",
                    format!("uv.lock cannot be read: {}", kind.class_name()),
                    "uv.lock",
                    None,
                    "regenerate the lockfile with `uv lock`",
                );
                return;
            }
        };
        let lock = match crate::toml::loads(&lock_text) {
            Ok(v) => v,
            Err(exc) => {
                let parse_err: TomlParseError = exc.into();
                self.add(
                    "PDC402",
                    format!("uv.lock is not valid TOML: {}", parse_err.message),
                    "uv.lock",
                    parse_err.line,
                    "regenerate the lockfile with `uv lock`",
                );
                return;
            }
        };
        let raw_packages: Vec<JsonValue> = match jget(&lock, "package") {
            Some(JsonValue::Array(items)) => items.clone(),
            _ => Vec::new(),
        };
        let packages: Vec<JsonValue> = raw_packages
            .into_iter()
            .filter(|p| matches!(p, JsonValue::Object(_)) && as_str(jget(p, "name")).is_some())
            .collect();
        self.stat_set("uv_lock_packages", JsonValue::Int(packages.len() as i64));
        if packages.is_empty() {
            self.add(
                "PDC402",
                "uv.lock contains no [[package]] entries",
                "uv.lock",
                None,
                "regenerate the lockfile with `uv lock`",
            );
            return;
        }

        let project = self.project_table();
        let raw = as_str(jget(&project, "requires-python"));
        let lock_rp = as_str(jget(&lock, "requires-python"));
        if let (Some(raw), Some(lock_rp)) = (raw, lock_rp) {
            if !py_strip(raw).is_empty()
                && !py_strip(lock_rp).is_empty()
                && normalize_specifier_text(raw) != normalize_specifier_text(lock_rp)
            {
                let line = find_line(&lock_text, r"^\s*requires-python\s*=", 1);
                self.add(
                    "PDC403",
                    format!(
                        "uv.lock requires-python \"{lock_rp}\" differs from [project].requires-python \"{raw}\""
                    ),
                    "uv.lock",
                    line,
                    "run `uv lock` to refresh the lockfile",
                );
            }
        }

        let tool = jget(&self.py, "tool");
        let tool_uv = tool.and_then(|t| jget(t, "uv"));
        let uv_package_disabled = matches!(
            tool_uv.and_then(|u| jget(u, "package")),
            Some(JsonValue::Bool(false))
        );
        let project_name = as_str(jget(&project, "name")).map(|s| s.to_string());
        let project_version = as_str(jget(&project, "version")).map(|s| s.to_string());
        if let Some(project_name) = project_name.as_deref().filter(|n| !py_strip(n).is_empty()) {
            if !uv_package_disabled {
                let pkey = normalize_name(project_name);
                let entry = packages
                    .iter()
                    .find(|p| normalize_name(as_str(jget(p, "name")).unwrap_or("")) == pkey);
                if let Some(project_version) = project_version
                    .as_deref()
                    .filter(|v| !py_strip(v).is_empty())
                {
                    match entry {
                        None => {
                            self.add(
                                "PDC404",
                                format!(
                                    "project '{project_name}' is not recorded in uv.lock (pyproject version {project_version})"
                                ),
                                "uv.lock",
                                None,
                                "run `uv lock` to refresh the lockfile",
                            );
                        }
                        Some(entry) => {
                            if let Some(entry_version) = as_str(jget(entry, "version")) {
                                if entry_version != project_version {
                                    let pattern =
                                        format!(r#"name\s*=\s*["']{}"#, re_escape(project_name));
                                    let line = find_line(&lock_text, &pattern, 1);
                                    self.add(
                                        "PDC404",
                                        format!(
                                            "pyproject version {project_version} differs from uv.lock version {entry_version} for '{project_name}'"
                                        ),
                                        "uv.lock",
                                        line,
                                        "run `uv lock` to refresh the lockfile",
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        let lock_names: BTreeSet<String> = packages
            .iter()
            .map(|p| normalize_name(as_str(jget(p, "name")).unwrap_or("")))
            .collect();
        let mut missing: Vec<String> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for req in &self.deps.core {
            if seen.contains(&req.key) {
                continue;
            }
            seen.insert(req.key.clone());
            if !lock_names.contains(&req.key) {
                missing.push(req.name.clone());
            }
        }
        if !missing.is_empty() {
            self.add(
                "PDC405",
                format!(
                    "direct dependencies missing from uv.lock: {}",
                    missing.join(", ")
                ),
                "uv.lock",
                None,
                "run `uv lock` (or `uv add`) so the lockfile matches [project].dependencies",
            );
        }
    }

    // ------------------------------------------------------------------ hygiene
    fn check_repo_hygiene(&mut self) {
        let gitignore = fsutil::join_display(&self.target, ".gitignore");
        if !fsutil::is_file(&gitignore) {
            self.add(
                "PDC501",
                "no .gitignore found",
                ".gitignore",
                None,
                "add a .gitignore with at least __pycache__/, *.py[cod], .venv/, dist/",
            );
        } else {
            let text = self.safe_read(&gitignore).unwrap_or_default();
            let mut missing: Vec<&str> = Vec::new();
            if !text.contains("__pycache__") {
                missing.push("__pycache__/");
            }
            if !text.contains(".venv")
                && !text.contains("venv/")
                && !text.split_whitespace().any(|w| w == "venv")
            {
                missing.push(".venv/");
            }
            if !missing.is_empty() {
                self.add(
                    "PDC502",
                    format!(
                        ".gitignore is missing common patterns: {}",
                        missing.join(", ")
                    ),
                    ".gitignore",
                    None,
                    format!("add {} to .gitignore", missing.join(", ")),
                );
            }
        }

        let tests_dir = fsutil::join_display(&self.target, "tests");
        let mut has_tests = fsutil::is_dir(&tests_dir) && tests_dir_has_test_py(&tests_dir);
        if !has_tests {
            has_tests = crate::imports::iter_python_files(&self.target)
                .iter()
                .any(|path| {
                    let name = fsutil::name_of(path);
                    name.starts_with("test_") || name.ends_with("_test.py")
                });
        }
        if !has_tests {
            self.add(
                "PDC503",
                "no tests/ directory or test_*.py files found",
                "tests",
                None,
                "add a tests/ directory with pytest tests (e.g. tests/test_cli.py)",
            );
        }

        let has_changelog = fsutil::iterdir(&self.target).iter().any(|entry| {
            entry.is_file && {
                let lower = py_lower(&entry.name);
                lower.starts_with("changelog") || lower.starts_with("history")
            }
        });
        if !has_changelog {
            self.add(
                "PDC504",
                "no CHANGELOG file found in the project root",
                "CHANGELOG.md",
                None,
                "add CHANGELOG.md following Keep a Changelog",
            );
        }

        let mut has_ci = [
            ".gitlab-ci.yml",
            ".circleci/config.yml",
            "azure-pipelines.yml",
            "Jenkinsfile",
        ]
        .iter()
        .any(|name| fsutil::is_file(&fsutil::join_display(&self.target, name)));
        if !has_ci {
            for pattern in [
                ".github/workflows/*.yml",
                ".github/workflows/*.yaml",
                "ci/*.yml",
                "ci/*.yaml",
            ] {
                if !fsutil::glob(&self.target, pattern).is_empty() {
                    has_ci = true;
                    break;
                }
            }
        }
        if !has_ci {
            self.add(
                "PDC505",
                "no CI configuration found (.github/workflows, ci/, .gitlab-ci.yml)",
                "ci/ci.yml",
                None,
                "add .github/workflows/ci.yml or keep a template in ci/ci.yml",
            );
        }
    }
}

fn is_truthy(value: Option<&JsonValue>) -> bool {
    match value {
        None | Some(JsonValue::Null) => false,
        Some(JsonValue::Bool(b)) => *b,
        Some(JsonValue::Int(i)) => *i != 0,
        Some(JsonValue::Float(f)) => *f != 0.0,
        Some(JsonValue::Str(s)) => !s.is_empty(),
        Some(JsonValue::Array(items)) => !items.is_empty(),
        Some(JsonValue::Object(entries)) => !entries.is_empty(),
        _ => false,
    }
}

fn tests_dir_has_test_py(dir: &str) -> bool {
    for rel in fsutil::rglob_all(dir) {
        let name = fsutil::name_of(&rel);
        if name.starts_with("test") && name.ends_with(".py") {
            return true;
        }
    }
    false
}

/// Run every enabled rule against `project`. `fail_on` is one of high/medium/low.
pub fn run_checks(project: Project, extra_disable: &[String], fail_on: &str) -> CheckResult {
    Doctor::new(project, extra_disable).run(fail_on)
}
