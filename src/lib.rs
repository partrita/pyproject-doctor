//! pyproject-doctor: diagnose a Python repository's packaging metadata and dependencies.
//!
//! Pure Rust rewrite (v0.2.0) of the v0.1.0 Python CLI; reports, exit codes and
//! findings match the Python implementation (the TOML parser is reported as
//! `toml-lite` instead of `tomllib`).

pub mod checks;
pub mod cli;
pub mod fsutil;
pub mod imports;
pub mod json;
pub mod project;
pub mod pyscan;
pub mod render;
pub mod requirements;
pub mod rules;
pub mod specifiers;
pub mod toml;

mod helptext;
mod printable_table;
pub mod pytext;
mod stdlib_data;

pub const TOOL_NAME: &str = "pyproject-doctor";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
