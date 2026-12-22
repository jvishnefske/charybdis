//! Replays every checked-in `cxx_rust_spikes` fuzz seed through the same
//! calls as `fuzz/fuzz_targets/cxx_rust_spikes.rs`, so fuzz regressions are
//! caught by `cargo test` (as `crates/charybdis/tests/fuzz_corpus.rs` does
//! for `import_tu`).

use cxx_rust_exp::{clang_spike, rd_parser, roundtrip_pivot, rust_codec};
use std::path::Path;

/// The fuzz target's body; returns whether the input was accepted.
fn run_seed(data: &[u8]) -> bool {
    let (&selector, text) = data.split_first().expect("non-empty seed");
    let text = core::str::from_utf8(text).expect("utf-8 seed");
    match selector % 3 {
        0 => rd_parser::parse_cxx_rd(text, "t.cpp")
            .map(|p| roundtrip_pivot(p, "t").is_ok())
            .unwrap_or(false),
        1 => rust_codec::parse_rust(text, "t.rs")
            .map(|p| !rust_codec::print_rust(&p).is_empty())
            .unwrap_or(false),
        _ => clang_spike::import_clang_json(text, "t.cpp")
            .map(|p| !p.funcs.is_empty() && roundtrip_pivot(p, "t").is_ok())
            .unwrap_or(false),
    }
}

#[test]
fn cxx_rust_spikes_fuzz_seeds_do_not_panic() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/corpus/cxx_rust_spikes");
    let mut seeds: Vec<_> = std::fs::read_dir(&dir)
        .expect("seed dir")
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("seed-"))
        })
        .collect();
    seeds.sort();
    assert_eq!(seeds.len(), 9, "{seeds:?}");
    let accepted: Vec<bool> = seeds
        .iter()
        .map(|p| run_seed(&std::fs::read(p).expect("read seed")))
        .collect();
    // seed-cpp-4/5 are out-of-subset programs; every other seed is a slice
    // program in one of the three input languages and must be accepted.
    let names: Vec<String> = seeds
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    for (name, ok) in names.iter().zip(&accepted) {
        let expect = !matches!(name.as_str(), "seed-cpp-4" | "seed-cpp-5");
        assert_eq!(*ok, expect, "{name}");
    }
}
