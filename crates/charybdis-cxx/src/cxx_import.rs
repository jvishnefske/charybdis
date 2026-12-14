//! C++ to the core tree: clang's JSON AST (with the runtime header
//! precompiled, so the dump holds only the program), and the subset
//! checker's findings.
//!
//! CONTRACT STUB: owned by the C++-side work.

use crate::core::Program;
use crate::Finding;
use std::path::Path;

/// Every rule this module can report, with a one-line description.
pub const RULES: &[(&str, &str)] = &[];

/// Imports a C++ file of the subset.
pub fn import(path: &Path) -> Result<Program, Vec<Finding>> {
    let _ = path;
    Err(Vec::new())
}

/// Imports C++ source text (written to a temporary file named `name`).
pub fn import_source(src: &str, name: &str) -> Result<Program, Vec<Finding>> {
    let _ = (src, name);
    Err(Vec::new())
}
