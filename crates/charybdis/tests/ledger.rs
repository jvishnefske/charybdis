//! LED-1..LED-3: every corpus program gets exactly as far as its ledger
//! says, and no program is miscompiled by the rewrite passes.
//!
//! The C stages (behaviour preserved, regular) run here with clang. The
//! Rust stages need Scylla and run when `CHARYBDIS_E2E=1` (the e2e dev
//! shell); otherwise the recorded Rust column is carried over.
//! Update a ledger with `CHARYBDIS_UPDATE_LEDGER=1`.

mod common;

use std::path::PathBuf;

fn check(corpus: PathBuf, ledger: &str) {
    let with_scylla = std::env::var("CHARYBDIS_E2E").is_ok_and(|v| v == "1");
    let update = std::env::var("CHARYBDIS_UPDATE_LEDGER").is_ok_and(|v| v == "1");
    let file = common::repo().join("corpus/ledger").join(ledger);
    let work = common::scratch(&format!("ledger-{ledger}"));
    let (report, ok) =
        charybdis::ledger::check(&corpus, &file, &work, with_scylla, update).unwrap();
    let _ = std::fs::remove_dir_all(&work);
    assert!(ok, "{ledger}:\n{report}");
    println!("{ledger}: {report}");
}

#[test]
fn scylla_unit_tests() {
    check(common::repo().join("corpus/scylla-unit"), "scylla-unit.txt");
}

#[test]
fn hand_written_programs() {
    check(common::repo().join("corpus/programs"), "programs.txt");
}

#[test]
fn c_testsuite() {
    // The corpus comes from the flake (input `c-testsuite`); running outside
    // `nix develop` is a setup error, not a reason to skip.
    let dir = std::env::var("C_TESTSUITE")
        .expect("C_TESTSUITE is not set: run the tests inside `nix develop`");
    check(PathBuf::from(dir), "c-testsuite.txt");
}

/// The baseline quoted in docs/product.md, what Scylla does with the
/// unmodified programs (scripts/scylla-alone.sh), has one row per
/// c-testsuite program and a summary line that agrees with its rows.
#[test]
fn scylla_alone_baseline_covers_the_corpus() {
    let dir = std::env::var("C_TESTSUITE")
        .expect("C_TESTSUITE is not set: run the tests inside `nix develop`");
    let file = common::repo().join("corpus/ledger/c-testsuite-scylla-alone.txt");
    let text = std::fs::read_to_string(file).unwrap();
    let rows: Vec<(&str, &str)> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split_once(' ').unwrap())
        .collect();
    let recorded: Vec<&str> = rows.iter().map(|r| r.0).collect();
    let programs: Vec<String> = charybdis::ledger::programs(&PathBuf::from(dir))
        .unwrap()
        .iter()
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(recorded, programs, "rerun scripts/scylla-alone.sh");
    let count = |outcome: &str| rows.iter().filter(|r| r.1 == outcome).count();
    let summary = format!(
        "# {} programs: {} ok, {} scylla-reject, {} rustc-reject, {} wrong, {} no-reference",
        rows.len(),
        count("ok"),
        count("scylla-reject"),
        count("rustc-reject"),
        count("wrong"),
        count("no-reference"),
    );
    assert!(text.lines().any(|l| l == summary), "expected `{summary}`");
}
