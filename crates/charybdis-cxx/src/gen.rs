//! A seeded generator of random S0 programs (docs/bijection.md §2, L1c and
//! L2).
//!
//! CONTRACT STUB: owned by the generator work.

use crate::core::Program;

/// A random program from the S0 grammar, determined by `seed`.
pub fn program(seed: u64) -> Program {
    let _ = seed;
    Program::default()
}
