//! Fuzz the C++ subset <-> safe Rust spikes (experiments/cxx-rust): the
//! hand-written C++ parser and the pivot-IR round trip on what it accepts,
//! the Rust reader, and the importer of clang's JSON AST (whose input is
//! whatever clang prints for whatever code it is given).
//!
//! Oracle: no panic anywhere along the way.
#![no_main]
#![forbid(unsafe_code)]

use cxx_rust_exp::{clang_spike, rd_parser, roundtrip_pivot, rust_codec};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&selector, text)) = data.split_first() else {
        return;
    };
    let Ok(text) = core::str::from_utf8(text) else {
        return;
    };
    match selector % 3 {
        0 => {
            if let Ok(prog) = rd_parser::parse_cxx_rd(text, "t.cpp") {
                let _ = roundtrip_pivot(prog, "t");
            }
        }
        1 => {
            if let Ok(prog) = rust_codec::parse_rust(text, "t.rs") {
                let _ = rust_codec::print_rust(&prog);
            }
        }
        _ => {
            if let Ok(prog) = clang_spike::import_clang_json(text, "t.cpp") {
                let _ = roundtrip_pivot(prog, "t");
            }
        }
    }
});
