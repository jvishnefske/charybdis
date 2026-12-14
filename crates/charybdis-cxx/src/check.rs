//! The rules of the subset stated on the core tree (docs/bijection.md §6):
//! typing, aliasing at calls, evaluation order, views, control flow. Both
//! importers run them, so S and R obey the same rules by construction.
//!
//! CONTRACT STUB: owned by the Rust-side work; replaced by the real checker.

use crate::core::Program;
use crate::Finding;

/// Every rule this module can report, with a one-line description.
pub const RULES: &[(&str, &str)] = &[];

/// Checks a program; `file` names it in the findings.
pub fn check(p: &Program, file: &str) -> Vec<Finding> {
    let _ = (p, file);
    Vec::new()
}
