//! Fuzz `charybdis::ledger::parse`, which reads the differential ledger
//! checked in under corpus/ledger.
//!
//! Oracle: rows that parse, rendered with `ledger::render`, parse back to
//! the same rows.
#![no_main]
#![forbid(unsafe_code)]

use charybdis::ledger::{parse, render};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = core::str::from_utf8(data) else {
        return;
    };
    let Ok(rows) = parse(text) else {
        return;
    };
    let rendered = render("fuzz", &rows);
    assert_eq!(parse(&rendered), Ok(rows), "rendered as {rendered:?}");
});
