//! Programs the corpus ledger found φ getting wrong, each pinned end to
//! end: C++ in, Rust out, built, run, and compared with the C++ build.

use charybdis_cxx::{cxx_import, harness, rust_parse, rust_print};
use std::time::Duration;

/// Imports `src`, checks the Rust round trip, builds both sides and
/// compares how they end.
fn same_behaviour(name: &str, src: &str, expect_stdout: &str) {
    let core = cxx_import::import_source(src, &format!("{name}.cpp")).unwrap();
    let rust = rust_print::print(&core);
    assert_eq!(rust_parse::parse(&rust, "x.rs").unwrap(), core, "{rust}");
    let dir = std::env::temp_dir().join(format!("phi-regr-{name}-{}", std::process::id()));
    let c = harness::build_cxx(src, &dir.join("c")).unwrap();
    let r = harness::build_rust(&rust, &dir.join("r")).unwrap_or_else(|e| panic!("{e}\n{rust}"));
    let (oc, or) = (
        harness::run(&c, &[], Duration::from_secs(10)),
        harness::run(&r, &[], Duration::from_secs(10)),
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&oc.stdout), expect_stdout);
    harness::compare(&oc, &or).unwrap();
}

/// rustc types an unsuffixed literal from the target of `as`, so
/// `-5 as u32` negates a `u32` and does not compile; the literal keeps its
/// suffix (`-5i32 as u32`). Found by `rewrite/rw_narrowing`.
#[test]
fn a_negative_literal_cast_keeps_its_type() {
    same_behaviour(
        "neg_cast",
        "#include \"charybdis.hpp\"\n\nint main() {\n  const std::uint32_t u = static_cast<std::uint32_t>(-5);\n  \
         const std::uint8_t b = static_cast<std::uint8_t>(300);\n  cb::println(u);\n  cb::println(b);\n  return 0;\n}\n",
        "4294967291\n44\n",
    );
}
