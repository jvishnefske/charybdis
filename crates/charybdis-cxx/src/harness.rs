//! Builds and runs C++ and Rust programs for the behavioural law (L2).
//!
//! CONTRACT STUB: owned by the generator work.

/// How a program ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Everything written to stdout.
    pub stdout: Vec<u8>,
    /// The exit code, or `None` when killed by a signal.
    pub code: Option<i32>,
    /// The signal that killed it, if any.
    pub signal: Option<i32>,
}
