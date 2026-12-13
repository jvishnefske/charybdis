//! Fuzz the front end from clang's JSON AST onwards:
//! `charybdis_frontend::import::import_tu`, then `link::link`, the C
//! printer and the passes (`check`, `regularize`) on what it produced.
//! The JSON comes from whatever clang the user runs, on whatever code.
//!
//! Oracle: no panic anywhere along the way.
#![no_main]
#![forbid(unsafe_code)]

use charybdis_frontend::import::import_tu;
use charybdis_frontend::link::link;
use charybdis_ir::print;
use charybdis_passes::{check::check, pipeline::regularize};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&selector, json)) = data.split_first() else {
        return;
    };
    let Ok(json) = core::str::from_utf8(json) else {
        return;
    };
    // Low bit: whether every file counts as the project's (bodies of
    // functions in headers are imported) or only the main file.
    let all_user = selector & 1 == 1;
    let is_user = move |f: &str| all_user || f == "t.c";
    let Ok(tu) = import_tu(json, "t.c", &is_user) else {
        return;
    };
    let (mut program, _diagnostics) = link("fuzz", vec![tu]);
    let _ = print::program(&program);
    let _ = check(&program);
    let _ = regularize(&mut program);
    let _ = print::program(&program);
});
