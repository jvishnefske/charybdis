//! The build-and-run harness of law L2 against real toolchains: both
//! compilers with the law's flags, exit codes, aborts (SIGABRT on both
//! sides, output before the abort kept), arguments and timeouts.

use charybdis_cxx::harness::{self, build_cxx, build_rust, compare, run, SIGABRT, SIGKILL};
use std::path::PathBuf;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(20);

/// A fresh directory under the target directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("runtime_harness")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch directory");
    dir
}

const CXX_EXIT: &str = r#"#include "charybdis.hpp"

int main() {
  cb::print("x = ");
  cb::println(std::int32_t{41});
  cb::println(true);
  return 7;
}
"#;

const RUST_EXIT: &str = r#"mod cb;

fn cxx_main() -> i32 {
    cb::print("x = ");
    cb::println(&41);
    cb::println(&true);
    7
}

fn main() {
    std::process::exit(cxx_main());
}
"#;

#[test]
fn both_sides_report_stdout_and_a_nonzero_exit_code() {
    let dir = scratch("exit");
    let c = run(&build_cxx(CXX_EXIT, &dir).unwrap(), &[], LIMIT);
    let r = run(&build_rust(RUST_EXIT, &dir).unwrap(), &[], LIMIT);
    assert_eq!(c.stdout, b"x = 41\ntrue\n");
    assert_eq!(c.code, Some(7));
    assert_eq!(c.signal, None);
    assert!(!c.timed_out);
    assert_eq!(compare(&c, &r), Ok(()), "{c:?}\n{r:?}");
}

const CXX_ABORT: &str = r#"#include "charybdis.hpp"

std::int32_t bump(std::int32_t x) { return cb::add(x, 1); }

int main() {
  cb::println("before");
  cb::println(bump(std::numeric_limits<std::int32_t>::max()));
  cb::println("after");
  return 0;
}
"#;

const RUST_ABORT: &str = r#"mod cb;

fn bump(x: i32) -> i32 {
    x + 1
}

fn cxx_main() -> i32 {
    cb::println("before");
    cb::println(&bump(i32::MAX));
    cb::println("after");
    0
}

fn main() {
    std::process::exit(cxx_main());
}
"#;

#[test]
fn an_overflow_aborts_both_sides_and_keeps_earlier_output() {
    let dir = scratch("abort");
    let c = run(&build_cxx(CXX_ABORT, &dir).unwrap(), &[], LIMIT);
    let r = run(&build_rust(RUST_ABORT, &dir).unwrap(), &[], LIMIT);
    for o in [&c, &r] {
        assert_eq!(o.stdout, b"before\n", "{o:?}");
        assert_eq!(o.signal, Some(SIGABRT), "{o:?}");
        assert_eq!(o.code, None);
        assert!(o.aborted());
    }
    assert_eq!(compare(&c, &r), Ok(()));
    // The Rust side said why on stderr; the law does not look at it.
    assert!(String::from_utf8_lossy(&r.stderr).contains("overflow"));
    assert_ne!(c.stderr, r.stderr);
}

#[test]
fn an_abort_and_an_exit_are_different_outcomes() {
    let dir = scratch("differ");
    let a = run(&build_cxx(CXX_ABORT, &dir).unwrap(), &[], LIMIT);
    let e = run(&build_rust(RUST_EXIT, &dir).unwrap(), &[], LIMIT);
    let msg = compare(&a, &e).unwrap_err();
    assert!(
        msg.contains("signal 6") && msg.contains("exit code 7"),
        "{msg}"
    );
    assert!(msg.contains("stdout differs at line 1"), "{msg}");
}

#[test]
fn arguments_reach_the_program() {
    // `sh` itself stands in for a program here: `run` passes the arguments
    // through its own `sh -c` wrapper unchanged, spaces included.
    let o = run(
        std::path::Path::new("sh"),
        &["-c", "printf '%s|' \"$@\"; exit 3", "sh", "a b", "", "c"],
        LIMIT,
    );
    assert_eq!(o.stdout, b"a b||c|");
    assert_eq!(o.code, Some(3));
}

#[test]
fn a_program_that_runs_too_long_is_killed_and_reported() {
    let start = std::time::Instant::now();
    let o = run(
        std::path::Path::new("sleep"),
        &["30"],
        Duration::from_millis(200),
    );
    assert!(start.elapsed() < Duration::from_secs(10));
    assert!(o.timed_out, "{o:?}");
    assert_eq!(o.signal, Some(SIGKILL));
    assert!(o.status().contains("timed out"));
}

#[test]
fn core_dumps_are_disabled_in_the_child() {
    let o = run(std::path::Path::new("sh"), &["-c", "ulimit -c"], LIMIT);
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "0");
}

#[test]
fn compiler_errors_are_returned_with_the_compiler_output() {
    let dir = scratch("errors");
    let e = build_cxx("int main() { return undeclared; }\n", &dir).unwrap_err();
    assert!(e.contains("undeclared"), "{e}");
    let e = build_rust("fn main() { undeclared(); }\n", &dir).unwrap_err();
    assert!(e.contains("undeclared"), "{e}");
}

#[test]
fn the_rust_build_has_overflow_checks_and_panic_abort() {
    // Without overflow-checks this would print a wrapped value and exit 0.
    let dir = scratch("flags");
    let src = "fn main() { let x: u8 = std::hint::black_box(255); println!(\"{}\", x + 1); }\n";
    let o = run(&build_rust(src, &dir).unwrap(), &[], LIMIT);
    assert_eq!(o.signal, Some(harness::SIGABRT), "{o:?}");
}
