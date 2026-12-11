//! Whole-program C IR for charybdis: type model, syntax tree and C printer.

pub mod ast;
pub mod print;
pub mod types;

pub use ast::*;
pub use types::{parse_type, IntRank, QType, Type};
