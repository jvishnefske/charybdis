//! `exp_runner` (what `run-all.sh` calls), tested in-process through
//! `runner::run`: each subcommand's output line and exit code, usage errors
//! and failures as located findings. The clang subcommands run `clang++`.

use cxx_rust_exp::runner::{run, Outcome};
use std::path::PathBuf;

fn corpus(rel: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("corpus")
        .join(rel)
        .display()
        .to_string()
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cxx-rust-runner-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("scratch dir");
    d
}

fn exp(args: &[&str]) -> Outcome {
    run(&args.iter().map(ToString::to_string).collect::<Vec<_>>())
}

const ROUND_TRIP: &str = "ir1_eq_ir2=1 ir2_eq_ir3=1 r1_eq_r2=1 unsafe=0\n";

#[test]
fn usage_errors_exit_2() {
    for args in [
        &[][..],
        &["spike-rd"][..],
        &["frobnicate", "x"][..],
        &["build-pch", "only-header"][..],
        &["spike-clang", "file-without-include-dir"][..],
    ] {
        let out = exp(args);
        assert_eq!(out.code, 2, "{args:?}: {out:?}");
        assert!(out.stdout.is_empty(), "{args:?}: {out:?}");
        assert!(
            out.stderr.starts_with("usage: exp_runner")
                || out.stderr.starts_with("unknown subcommand: frobnicate"),
            "{args:?}: {out:?}"
        );
    }
}

#[test]
fn spike_rd_reports_the_round_trip_and_writes_both_texts() {
    let d = scratch("rd");
    let rs = d.join("out.rs").display().to_string();
    let cxx = d.join("out.cpp").display().to_string();
    let file = corpus("slice/11_gcd_lcm.cpp");
    let out = exp(&["spike-rd", &file, "--out-rs", &rs, "--out-cxx", &cxx]);
    assert_eq!(out.code, 0, "{out:?}");
    assert!(out.stdout.starts_with("ok parse_us="), "{out:?}");
    assert!(
        out.stdout.ends_with(&format!("json_bytes=0 {ROUND_TRIP}")),
        "{out:?}"
    );
    let rust = std::fs::read_to_string(&rs).unwrap();
    assert!(
        rust.contains("fn main()") && !rust.contains("unsafe"),
        "{rust}"
    );
    let cpp = std::fs::read_to_string(&cxx).unwrap();
    assert!(cpp.contains("int main()"), "{cpp}");

    // An output that cannot be written is reported and fails the run.
    let out = exp(&["spike-rd", &file, "--out-rs", "/nonexistent/dir/out.rs"]);
    assert_eq!(out.code, 1, "{out:?}");
    assert!(
        out.stderr.starts_with("/nonexistent/dir/out.rs: "),
        "{out:?}"
    );
}

#[test]
fn spike_rd_failures_are_located_findings() {
    let missing = corpus("slice/no_such_file.cpp");
    let out = exp(&["spike-rd", &missing]);
    assert_eq!(out.code, 1);
    assert!(
        out.stderr.starts_with(&format!("{missing}:1:1: [E-IO] ")),
        "{out:?}"
    );

    let file = corpus("errors/09_exception.cpp");
    let out = exp(&["spike-rd", &file]);
    assert_eq!(out.code, 1);
    assert!(out.stdout.is_empty());
    assert!(out.stderr.starts_with(&format!("{file}:")), "{out:?}");
    assert!(out.stderr.contains("[E-EXC]"), "{out:?}");
}

#[test]
fn spike_clang_with_a_pch_built_by_the_runner() {
    let d = scratch("clang");
    let pch = d.join("slice_rt.pch").display().to_string();
    let out = exp(&["build-pch", &corpus("slice_rt.hpp"), &pch]);
    assert_eq!(out, Outcome::default());

    let file = corpus("slice/09_stack_eval.cpp");
    let out = exp(&["spike-clang", &file, &corpus(""), "--pch", &pch]);
    assert_eq!(out.code, 0, "{out:?}");
    assert!(out.stdout.starts_with("ok parse_us="), "{out:?}");
    assert!(out.stdout.ends_with(ROUND_TRIP), "{out:?}");
    assert!(!out.stdout.contains("json_bytes=0 "), "{out:?}");

    let file = corpus("errors/07_class_decl.cpp");
    let out = exp(&["spike-clang", &file, &corpus(""), "--pch", &pch]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("[E-CLASS]"), "{out:?}");

    let bad = d.join("bad.hpp");
    std::fs::write(&bad, "#error no\n").unwrap();
    let out = exp(&["build-pch", &bad.display().to_string(), &pch]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("error"), "{out:?}");
}

#[test]
fn q1_probe_prints_the_counts() {
    let out = exp(&["q1-probe", "/nonexistent/x.cpp"]);
    assert_eq!(out.code, 0);
    assert_eq!(
        out.stdout,
        "clang_json=0 ir_import=0 ir_clean=0 unsup=0 unk=0\n"
    );
}
