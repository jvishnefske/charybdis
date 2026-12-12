//! The Scylla input subset as an executable checker, the rewrite passes that
//! regularize ordinary C into it, and the whole-program analyses they use.

pub mod canon;
pub mod check;
pub mod enums;
pub mod hoist;
pub mod io;
pub mod loops;
pub mod pipeline;
pub mod simple;
pub mod slice;
pub mod state;
pub mod switches;
pub mod util;
