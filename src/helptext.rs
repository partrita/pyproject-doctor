//! Verbatim argparse help texts and usage lines (from v0.1.0).

pub const TOP_HELP: &str = "usage: pyproject-doctor [-h] [--version] COMMAND ...\n\nDiagnose a Python repository's pyproject.toml, uv.lock, .python-version,\nLICENSE, README and dependencies.\n\npositional arguments:\n  COMMAND\n    check     check a project directory and list findings with concrete fixes\n    rules     list all rules with severity and description\n    version   print the version\n\noptions:\n  -h, --help  show this help message and exit\n  --version   show program's version number and exit\n";

pub const CHECK_HELP: &str = "usage: pyproject-doctor check [-h] [--format {text,json,markdown}]\n                              [--fail-on {high,medium,low}] [-o FILE]\n                              [--disable RULE]\n                              [PATH]\n\npositional arguments:\n  PATH                  project directory (default: .)\n\noptions:\n  -h, --help            show this help message and exit\n  --format {text,json,markdown}\n                        report format (default: text)\n  --fail-on {high,medium,low}\n                        lowest severity that makes the command exit 1\n                        (default: medium)\n  -o FILE, --output FILE\n                        write the report to FILE instead of stdout\n  --disable RULE        disable a rule by id or name (repeatable), e.g.\n                        --disable PDC111\n";

pub const RULES_HELP: &str = "usage: pyproject-doctor rules [-h] [--format {text,json,markdown}]\n                              [--severity {high,medium,low}]\n\noptions:\n  -h, --help            show this help message and exit\n  --format {text,json,markdown}\n  --severity {high,medium,low}\n                        only list rules of this severity\n";

pub const VERSION_HELP: &str = "usage: pyproject-doctor version [-h]\n\noptions:\n  -h, --help  show this help message and exit\n";

pub const TOP_USAGE: &str = "usage: pyproject-doctor [-h] [--version] COMMAND ...\n";

pub const CHECK_USAGE: &str = "usage: pyproject-doctor check [-h] [--format {text,json,markdown}]\n                              [--fail-on {high,medium,low}] [-o FILE]\n                              [--disable RULE]\n                              [PATH]\n";

pub const RULES_USAGE: &str = "usage: pyproject-doctor rules [-h] [--format {text,json,markdown}]\n                              [--severity {high,medium,low}]\n";

#[allow(dead_code)]
pub const VERSION_USAGE: &str = "usage: pyproject-doctor version [-h]\n";
