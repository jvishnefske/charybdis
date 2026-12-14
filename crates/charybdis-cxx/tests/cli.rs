//! `charybdis cxx ...`: every command on a program in the subset, one
//! outside it, and the usage errors.

use charybdis_cxx::cli::run;
use std::path::PathBuf;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn args(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("charybdis-cxx-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn in_subset() -> String {
    repo()
        .join("corpus/cxx/external/gcd_lcm.cpp")
        .display()
        .to_string()
}

#[test]
fn check_accepts_the_subset_and_reports_the_rest() {
    let (code, out, _) = run(&args(&["check", &in_subset()]));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("in the subset"));
    let reject = repo().join("corpus/cxx/reject/control_goto.cpp");
    let (code, out, _) = run(&args(&["check", reject.to_str().unwrap()]));
    assert_eq!(code, 1);
    assert!(
        out.contains("[R-CXX-CONTROL]") && out.contains("not in the subset"),
        "{out}"
    );
}

#[test]
fn to_rust_then_to_cxx_is_the_canonical_cxx() {
    let d = scratch("phi-psi");
    let rs = d.join("p.rs");
    let cpp = d.join("p.cpp");
    let (code, out, err) = run(&args(&[
        "to-rust",
        &in_subset(),
        "-o",
        rs.to_str().unwrap(),
    ]));
    assert_eq!(code, 0, "{out}{err}");
    let rust = std::fs::read_to_string(&rs).unwrap();
    assert!(rust.contains("mod cb;") && rust.contains("fn cxx_main() -> i32"));
    // Without -o the Rust goes to stdout, the same text.
    let (_, printed, _) = run(&args(&["to-rust", &in_subset()]));
    assert_eq!(printed, rust);
    let (code, out, err) = run(&args(&[
        "to-cxx",
        rs.to_str().unwrap(),
        "-o",
        cpp.to_str().unwrap(),
    ]));
    assert_eq!(code, 0, "{out}{err}");
    let back = std::fs::read_to_string(&cpp).unwrap();
    assert!(back.starts_with("#include \"charybdis.hpp\""));
    // The C++ printed from the Rust is a fixed point of the C++ side.
    let (code, out, _) = run(&args(&["roundtrip", cpp.to_str().unwrap()]));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("L1a psi(phi(s)): ok") && out.contains("L1b phi(psi(r)): ok"));
    let (code, out, _) = run(&args(&["roundtrip", rs.to_str().unwrap()]));
    assert_eq!(code, 0, "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn rust_outside_r_is_reported_by_every_command() {
    let d = scratch("bad-rs");
    let rs = d.join("bad.rs");
    std::fs::write(&rs, "fn main() { unsafe {} }\n").unwrap();
    for cmd in ["check", "to-cxx", "roundtrip"] {
        let (code, out, _) = run(&args(&[cmd, rs.to_str().unwrap()]));
        assert_eq!(code, 1, "{cmd}: {out}");
        assert!(out.contains("[R-RS-"), "{cmd}: {out}");
    }
    let (code, _, err) = run(&args(&["check", d.join("missing.rs").to_str().unwrap()]));
    assert_eq!(code, 1, "{err}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn cxx_outside_s_is_reported_by_to_rust_and_roundtrip() {
    let reject = repo().join("corpus/cxx/reject/control_goto.cpp");
    for cmd in ["to-rust", "roundtrip"] {
        let (code, out, _) = run(&args(&[cmd, reject.to_str().unwrap()]));
        assert_eq!(code, 1, "{cmd}");
        assert!(out.contains("[R-CXX-CONTROL]"), "{cmd}: {out}");
    }
}

#[test]
fn files_of_the_wrong_language_are_usage_errors() {
    let (code, _, err) = run(&args(&["to-rust", "x.rs"]));
    assert_eq!(code, 2);
    assert!(err.contains("to-rust reads a .cpp file"));
    let (code, _, err) = run(&args(&["to-cxx", "x.cpp"]));
    assert_eq!(code, 2);
    assert!(err.contains("to-cxx reads a .rs file"));
    let (code, out, _) = run(&args(&["check", "x.txt"]));
    assert_eq!(code, 1);
    assert!(out.contains("expected a .cpp"), "{out}");
    let (code, _, err) = run(&args(&["to-rust", "x.txt"]));
    assert_eq!(code, 2, "{err}");
}

#[test]
fn usage_and_missing_options() {
    for a in [&[][..], &["frobnicate"][..], &["check"][..]] {
        let (code, _, err) = run(&args(a));
        assert_eq!(code, 2);
        assert!(err.contains("Usage: charybdis cxx"), "{err}");
    }
    let (code, _, err) = run(&args(&["regularize", "x.cpp"]));
    assert_eq!(code, 2);
    assert!(err.contains("-o"));
    let (code, _, err) = run(&args(&["runtime"]));
    assert_eq!(code, 2);
    assert!(err.contains("-o"));
}

#[test]
fn runtime_writes_both_halves() {
    let d = scratch("runtime");
    let (code, out, _) = run(&args(&["runtime", "-o", d.to_str().unwrap()]));
    assert_eq!(code, 0);
    assert!(out.contains("charybdis.hpp"));
    assert_eq!(
        std::fs::read_to_string(d.join("charybdis.hpp")).unwrap(),
        charybdis_cxx::CXX_RUNTIME
    );
    assert_eq!(
        std::fs::read_to_string(d.join("cb.rs")).unwrap(),
        charybdis_cxx::RUST_RUNTIME
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn regularize_reports_edits_and_what_it_could_not_rewrite() {
    let d = scratch("regularize");
    let ok = repo().join("corpus/cxx/rewrite/rw_cstyle_cast.cpp");
    let (code, out, err) = run(&args(&[
        "regularize",
        ok.to_str().unwrap(),
        "-o",
        d.join("a").to_str().unwrap(),
    ]));
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("wrote ") && out.contains("edits per pass: "),
        "{out}"
    );
    let rewritten = d.join("a/rw_cstyle_cast.cpp");
    let (code, out, _) = run(&args(&["check", rewritten.to_str().unwrap()]));
    assert_eq!(code, 0, "{out}");
    let (code, _, err) = run(&args(&[
        "regularize",
        "/nonexistent/x.cpp",
        "-o",
        d.join("b").to_str().unwrap(),
    ]));
    assert_eq!(code, 2, "{err}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn first_difference_names_the_line() {
    use charybdis_cxx::cli::first_difference;
    assert_eq!(first_difference("a\nb\n", "a\nc\n"), "line 2: `b` vs `c`");
    assert_eq!(
        first_difference("a\n", "a\nb\n"),
        "lengths differ: 1 vs 2 lines"
    );
}
