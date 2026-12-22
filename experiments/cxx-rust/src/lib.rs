//! Experimental spikes and probes for the C++ subset <-> safe Rust bijection
//! design decisions (Q1–Q6).

pub mod clang_spike;
pub mod cxx_printer;
mod printer;
pub mod q1_probe;
pub mod rd_parser;
pub mod runner;
pub mod rust_codec;
pub mod slice_ir;

/// Performs a full Q3 pivot-IR round-trip starting from a parsed `Program`:
/// `IR_1 -> rust_print -> R_1 -> parse_rust -> IR_2 -> cxx_print -> C_2 -> parse_cxx_rd -> IR_3 -> rust_print -> R_2`.
pub fn roundtrip_pivot(
    mut ir1: slice_ir::Program,
    name: &str,
) -> Result<RoundTripReport, Vec<slice_ir::Diag>> {
    ir1.normalize();
    let rust1 = rust_codec::print_rust(&ir1);
    let ir2 = rust_codec::parse_rust(&rust1, &format!("{name}.rs"))?;
    let cxx2 = cxx_printer::print_cxx(&ir2);
    let ir3 = rd_parser::parse_cxx_rd(&cxx2, &format!("{name}_rt.cpp"))?;
    let rust2 = rust_codec::print_rust(&ir3);
    Ok(RoundTripReport {
        ir1_eq_ir2: ir1 == ir2,
        ir2_eq_ir3: ir2 == ir3,
        rust1_eq_rust2: rust1 == rust2,
        has_unsafe: rust1.contains("unsafe"),
        rust_code: rust1,
        cxx_code: cxx2,
    })
}

/// Outcome of a full pivot-IR round-trip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundTripReport {
    pub ir1_eq_ir2: bool,
    pub ir2_eq_ir3: bool,
    pub rust1_eq_rust2: bool,
    pub has_unsafe: bool,
    pub rust_code: String,
    pub cxx_code: String,
}
