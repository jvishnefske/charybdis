//! WAITING ON THE PRINTERS AND IMPORTERS. This file is deliberately not a
//! test target yet (cargo only builds `tests/*.rs`): with today's stub
//! printers every case fails. Enable it at integration time with
//!
//!     git mv crates/charybdis-cxx/tests/pending/gen_laws.rs \
//!            crates/charybdis-cxx/tests/gen_laws.rs
//!
//! The property bodies, `gen::law_l1` and `gen::law_l2`, are compiled with
//! the library already; this file only drives them.
//!
//! The laws of docs/bijection.md §2 over generated programs:
//!
//! - `prop_l1` (L1c, runs by default): for every seed, the subset checker
//!   accepts the program, `rust_parse(rust_print(p)) == p` and
//!   `cxx_import(cxx_print(p)) == p`.
//! - `prop_l2` (L2, ignored by default: it needs clang++ and rustc and
//!   builds two programs per case; the ledger script runs it with
//!   `cargo test -p charybdis-cxx --test gen_laws -- --ignored prop_l2`):
//!   the C++ and Rust builds of every program print the same bytes and end
//!   the same way.
//!
//! `CHARYBDIS_PROP_CASES` sets the number of seeds (default 300); a failure
//! names its seed, which `gen::program(seed)` reproduces.

use charybdis_cxx::gen;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Stop collecting after this many failures; the first few say enough.
const MAX_REPORTED: usize = 5;

#[test]
fn prop_l1() {
    let n = gen::prop_cases(300);
    let mut failures = Vec::new();
    for seed in 0..n {
        if let Err(e) = gen::law_l1(seed) {
            failures.push(e);
            if failures.len() >= MAX_REPORTED {
                break;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "L1 fails on {} of the first {n} seeds (or more):\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// Takes the next seed for a worker thread, or `None` once all `n` seeds are
/// claimed or enough failures have been collected to report.
fn claim_seed(next: &AtomicU64, n: u64, failures: &Mutex<Vec<String>>) -> Option<u64> {
    let seed = next.fetch_add(1, Ordering::Relaxed);
    let reported_enough = failures.lock().map_or(true, |f| f.len() >= MAX_REPORTED);
    (seed < n && !reported_enough).then_some(seed)
}

#[test]
#[ignore = "L2 needs clang++ and rustc and builds two programs per case; run by scripts/cxx-ledger.sh"]
fn prop_l2() {
    let n = gen::prop_cases(300);
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("prop_l2");
    let next = AtomicU64::new(0);
    let failures = Mutex::new(Vec::new());
    let ended = Mutex::new((0u64, 0u64)); // (exited, aborted)
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                std::iter::from_fn(|| claim_seed(&next, n, &failures)).for_each(|seed| {
                    let dir = root.join(format!("seed{seed}"));
                    let _ = std::fs::remove_dir_all(&dir);
                    match gen::law_l2(seed, &dir) {
                        Ok(o) => {
                            let mut e = ended.lock().unwrap();
                            if o.aborted() {
                                e.1 += 1;
                            } else {
                                e.0 += 1;
                            }
                            // Passing cases leave nothing behind.
                            let _ = std::fs::remove_dir_all(&dir);
                        }
                        Err(e) => failures.lock().unwrap().push(e),
                    }
                });
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    let (exited, aborted) = ended.into_inner().unwrap();
    eprintln!(
        "prop_l2: {exited} programs exited, {aborted} aborted, {} failed",
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "L2 fails:\n\n{}",
        failures.join("\n\n")
    );
}
