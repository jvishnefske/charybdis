//! Fuzz `charybdis_ir::types::parse_type`, which reads every `qualType`
//! string in clang's JSON AST, and `ast::BinOp::parse`, which reads its
//! operator spellings.
//!
//! Oracles: no panic; a type that parses to something modelled prints
//! (`Display`) to text that parses back to the same type (IR-1, the
//! property the proptest in types.rs checks on generated types; here
//! the input is arbitrary text); an operator that parses prints back to
//! its spelling.
#![no_main]
#![forbid(unsafe_code)]

use charybdis_ir::ast::BinOp;
use charybdis_ir::types::{parse_type, Type};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = core::str::from_utf8(data) else {
        return;
    };
    if let Some(op) = BinOp::parse(text) {
        assert_eq!(op.as_str(), text);
    }
    let t = parse_type(text);
    if matches!(t.ty, Type::Unknown(_)) {
        return;
    }
    let printed = t.to_string();
    assert_eq!(parse_type(&printed), t, "{text:?} printed as {printed:?}");
    let _ = t.declare("x");
});
