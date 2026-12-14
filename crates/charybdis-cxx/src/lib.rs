//! Regular C++ (SC++) and its image in safe Rust: a bijection between a
//! subset of C++ and a subset of safe Rust, and the tooling around it.
//! The definition is docs/bijection.md; the core syntax tree both sides
//! share is [`core`].
//!
//! - [`cxx_import`]: C++ (clang's JSON AST) to the core, with the subset
//!   checker's findings.
//! - [`cxx_print`]: the core to canonical C++.
//! - [`rust_parse`]: Rust (parsed with `syn`) to the core, accepting only R.
//! - [`rust_print`]: the core to canonical Rust.
//! - [`check`]: the rules of the subset stated on the core (types,
//!   aliasing, evaluation order, control flow), shared by both importers.
//! - [`gen`]: a seeded generator of random S0 programs for the laws.
//! - [`harness`]: builds and runs C++ and Rust programs for the
//!   behavioural law.
//! - [`rewrite`]: drives the clang LibTooling rewriter that moves arbitrary
//!   C++ into the subset.

pub mod check;
pub mod cli;
pub mod core;
pub mod cxx_import;
pub mod cxx_print;
pub mod gen;
pub mod harness;
pub mod ledger;
pub mod rewrite;
pub mod rust_parse;
pub mod rust_print;

/// A located finding, `file:line:col: [RULE] message`.
pub type Finding = charybdis_ir::Diagnostic;

/// Builds a finding.
pub fn finding(file: &str, pos: core::Pos, rule: &str, message: impl Into<String>) -> Finding {
    Finding {
        loc: (file.to_string(), pos.line, pos.col),
        rule: rule.to_string(),
        message: message.into(),
    }
}

/// The C++ runtime header, `charybdis.hpp`.
pub const CXX_RUNTIME: &str = include_str!("../runtime/charybdis.hpp");

/// The Rust runtime module, `cb.rs`.
pub const RUST_RUNTIME: &str = include_str!("../runtime/cb.rs");
