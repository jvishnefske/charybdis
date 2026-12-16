//! Pure-part tests: the hand-written spike round-trips every slice program
//! through the pivot IR with no `unsafe`, and rejects each out-of-subset
//! program with a located finding.

use cxx_rust_exp::{rd_parser, roundtrip_pivot};
use std::path::PathBuf;

fn corpus(sub: &str) -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("corpus")
        .join(sub);
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("corpus dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "cpp"))
        .collect();
    v.sort();
    v
}

#[test]
fn every_slice_program_round_trips() {
    let files = corpus("slice");
    assert_eq!(files.len(), 12);
    for f in files {
        let name = f.display().to_string();
        let src = std::fs::read_to_string(&f).expect("read");
        let prog = rd_parser::parse_cxx_rd(&src, &name).unwrap_or_else(|d| panic!("{name}: {d:?}"));
        let rt = roundtrip_pivot(prog, &name).unwrap_or_else(|d| panic!("{name}: {d:?}"));
        assert!(rt.ir1_eq_ir2, "{name}: IR1 != IR2");
        assert!(rt.ir2_eq_ir3, "{name}: IR2 != IR3");
        assert!(rt.rust1_eq_rust2, "{name}: Rust text not stable");
        assert!(!rt.has_unsafe, "{name}: emitted unsafe");
    }
}

#[test]
fn every_error_program_is_rejected_with_a_located_finding() {
    let files = corpus("errors");
    assert_eq!(files.len(), 10);
    for f in files {
        let name = f.display().to_string();
        let src = std::fs::read_to_string(&f).expect("read");
        let diags = rd_parser::parse_cxx_rd(&src, &name)
            .expect_err(&format!("{name}: out-of-subset input was accepted"));
        let first = format!("{}", diags[0]);
        assert!(first.contains(&format!("{name}:")), "unlocated: {first}");
    }
}
