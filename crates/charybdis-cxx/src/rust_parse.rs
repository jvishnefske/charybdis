//! Rust (parsed with `syn`) to the core tree, accepting only R.
//!
//! CONTRACT STUB: owned by the Rust-side work.

use crate::core::Program;
use crate::Finding;

/// Every rule this module can report, with a one-line description.
pub const RULES: &[(&str, &str)] = &[];

/// Parses Rust source; `file` names it in findings.
pub fn parse(src: &str, file: &str) -> Result<Program, Vec<Finding>> {
    let _ = (src, file);
    Err(Vec::new())
}
