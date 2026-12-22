//! Spike A (the decided front end, docs/cxx-rust-bijection.md Q2): clang's
//! JSON AST with `-include-pch`. Every slice program must import, agree with
//! the hand-written spike and round-trip through the pivot IR; every
//! construct outside the subset must be refused with its rule at the line
//! and column clang reports. The tests run `clang++` (the dev shell and the
//! flake's checks provide it) against one precompiled `slice_rt.hpp`.

use cxx_rust_exp::slice_ir::{Diag, Program};
use cxx_rust_exp::{clang_spike, rd_parser, roundtrip_pivot, rust_codec};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus")
}

fn corpus(sub: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(corpus_dir().join(sub))
        .expect("corpus dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "cpp"))
        .collect();
    v.sort();
    v
}

fn scratch(tag: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("cxx-rust-clang-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("scratch dir");
    d
}

/// `slice_rt.hpp` precompiled once for the whole test binary.
fn pch() -> &'static Path {
    static PCH: OnceLock<PathBuf> = OnceLock::new();
    PCH.get_or_init(|| {
        let out = scratch("pch").join("slice_rt.hpp.pch");
        clang_spike::build_pch(&corpus_dir().join("slice_rt.hpp"), &out)
            .unwrap_or_else(|e| panic!("build_pch: {e}"));
        out
    })
}

/// Imports `src` (written as `<name>.cpp`) through clang with the PCH.
fn clang(name: &str, src: &str) -> Result<Program, Vec<Diag>> {
    let file = scratch(name).join(format!("{name}.cpp"));
    std::fs::write(&file, src).expect("write source");
    clang_spike::parse_cxx_clang(&file, &corpus_dir(), Some(pch())).map(|(p, bytes)| {
        assert!(bytes > 0, "{name}: empty JSON");
        p
    })
}

fn rules(diags: &[Diag]) -> Vec<&str> {
    diags.iter().map(|d| d.rule.as_str()).collect()
}

/// The program imports, round-trips with no `unsafe`, and the hand-written
/// spike reads the same source into the same IR.
fn accepted_by_both(name: &str, src: &str) {
    let ir = clang(name, src).unwrap_or_else(|d| panic!("{name}: clang refused: {d:?}"));
    let rd = rd_parser::parse_cxx_rd(src, name).unwrap_or_else(|d| panic!("{name}: rd: {d:?}"));
    assert_eq!(ir, rd, "{name}: the two spikes disagree");
    let rt = roundtrip_pivot(ir, name).unwrap_or_else(|d| panic!("{name}: {d:?}"));
    assert!(
        rt.ir1_eq_ir2 && rt.ir2_eq_ir3 && rt.rust1_eq_rust2 && !rt.has_unsafe,
        "{name}: round trip {rt:?}"
    );
}

/// clang refuses with `rule` first, located at `line:col` of the file.
fn refused(name: &str, src: &str, rule: &str, line: u32, col: u32) {
    let diags = clang(name, src).expect_err(&format!("{name}: accepted"));
    let d = &diags[0];
    assert_eq!(d.rule, rule, "{name}: {diags:?}");
    assert_eq!((d.line, d.col), (line, col), "{name}: {d}");
    assert!(d.file.ends_with(&format!("{name}.cpp")), "{name}: {d}");
}

#[test]
fn every_slice_program_imports_agrees_with_the_rd_spike_and_round_trips() {
    let files = corpus("slice");
    assert_eq!(files.len(), 12);
    for f in files {
        let name = f.display().to_string();
        let (ir, bytes) = clang_spike::parse_cxx_clang(&f, &corpus_dir(), Some(pch()))
            .unwrap_or_else(|d| panic!("{name}: {d:?}"));
        assert!(bytes > 0);
        let src = std::fs::read_to_string(&f).expect("read");
        let rd = rd_parser::parse_cxx_rd(&src, &name).unwrap_or_else(|d| panic!("{name}: {d:?}"));
        assert_eq!(ir, rd, "{name}: the two spikes disagree");
        let rt = roundtrip_pivot(ir, &name).unwrap_or_else(|d| panic!("{name}: {d:?}"));
        assert!(rt.ir1_eq_ir2, "{name}: IR1 != IR2");
        assert!(rt.ir2_eq_ir3, "{name}: IR2 != IR3");
        assert!(rt.rust1_eq_rust2, "{name}: Rust text not stable");
        assert!(!rt.has_unsafe, "{name}: emitted unsafe");
    }
}

/// Without the PCH the standard headers are dumped too (the doc's 4.4 s,
/// 826 MB case); only the target file's declarations are imported, so the
/// result is the same.
#[test]
fn the_pch_changes_the_cost_not_the_result() {
    let f = corpus_dir().join("slice/11_gcd_lcm.cpp");
    let (with, small) = clang_spike::parse_cxx_clang(&f, &corpus_dir(), Some(pch())).unwrap();
    let (without, big) = clang_spike::parse_cxx_clang(&f, &corpus_dir(), None).unwrap();
    assert_eq!(with, without);
    assert!(big > 10 * small, "JSON with PCH {small} B, without {big} B");
}

/// 9 of the 10 out-of-subset programs are refused with a located finding.
/// `auto` is the one clang's JSON erases (the deduced type replaces the
/// sugar), which is why the decision adds a source-token check for it.
#[test]
fn out_of_subset_programs_are_refused_except_auto() {
    let files = corpus("errors");
    assert_eq!(files.len(), 10);
    let mut refused = Vec::new();
    for f in &files {
        let name = f.display().to_string();
        match clang_spike::parse_cxx_clang(f, &corpus_dir(), Some(pch())) {
            Ok(_) => assert!(name.ends_with("03_auto_var.cpp"), "{name}: accepted"),
            Err(diags) => {
                let first = format!("{}", diags[0]);
                assert!(first.starts_with(&format!("{name}:")), "unlocated: {first}");
                refused.push(diags[0].rule.clone());
            }
        }
    }
    assert_eq!(
        refused,
        [
            "E-PTR",
            "E-TYPE",
            "E-UNINIT",
            "E-REF-LOCAL",
            "E-REF-RETURN",
            "E-CLASS",
            "E-CONTROL",
            "E-EXC",
            "E-TYPE"
        ]
    );
}

#[test]
fn clang_failures_are_located_findings() {
    let missing = scratch("missing").join("nope.cpp");
    let d = clang_spike::parse_cxx_clang(&missing, &corpus_dir(), Some(pch())).unwrap_err();
    assert_eq!(rules(&d), ["E-CLANG"]);
    assert!(d[0].message.contains("error"), "{}", d[0]);

    let d = clang("syntax", "int main() { return 0 }\n").unwrap_err();
    assert_eq!(rules(&d), ["E-CLANG"]);
    assert!(d[0].message.contains("expected ';'"), "{}", d[0]);

    let bad = scratch("badpch").join("bad.hpp");
    std::fs::write(&bad, "#error not a header\n").unwrap();
    let e = clang_spike::build_pch(&bad, &bad.with_extension("pch")).unwrap_err();
    assert!(e.contains("not a header"), "{e}");
}

#[test]
fn malformed_json_is_a_finding_not_a_panic() {
    let d = clang_spike::import_clang_json("{", "x.cpp").unwrap_err();
    assert_eq!(rules(&d), ["E-CLANG-JSON"]);
    // A dump with no declarations is an empty program.
    let p = clang_spike::import_clang_json(r#"{"kind":"TranslationUnitDecl"}"#, "x.cpp").unwrap();
    assert!(p.structs.is_empty() && p.funcs.is_empty());
}

/// Constructs the slice corpus does not exercise: every operator, the other
/// integer types, casts, bool literals, nested places, copies of
/// non-`Copy` values and references passed on.
#[test]
fn the_rest_of_the_subset_imports_like_the_rd_spike() {
    accepted_by_both(
        "ops",
        r#"#include "slice_rt.hpp"

bool ops(std::int64_t a, std::int64_t b) {
  const bool t = true;
  const bool f = false;
  const std::int64_t q = a / b + a % b - (-a) * b;
  return !f && (q != 0 || q <= a || q >= b || a > b) && t;
}

int main() {
  const std::uint32_t u = 7;
  const std::uint64_t w = static_cast<std::uint64_t>(u) + 1;
  slice_rt::println(w);
  slice_rt::println(ops(9, 4));
  return 0;
}
"#,
    );
    accepted_by_both(
        "places",
        r#"#include "slice_rt.hpp"

struct Cell {
  std::vector<std::int32_t> xs;
  std::int32_t n;
};

void bump(std::int32_t& x) {
  x = x + 1;
}

void bump_twice(std::int32_t& x) {
  bump(x);
  bump(x);
}

void fill(Cell& c) {
  c.xs.push_back(c.n);
  c.xs[0] = c.xs[0] * 2;
  bump_twice(c.n);
}

int main() {
  Cell c = Cell{.xs = std::vector<std::int32_t>{}, .n = 20};
  fill(c);
  const std::vector<std::int32_t> copy = c.xs;
  const Cell d = c;
  slice_rt::println(copy[0] + d.n);
  return 0;
}
"#,
    );
}

/// Spellings the hand-written spike has no grammar for but clang resolves
/// to the same subset: forward declarations and `static_assert` (ignored),
/// east `const`, unbraced `if` bodies, `operator=` on a vector reference,
/// a bare `return;`, nested template arguments and a temporary bound to a
/// `const&` parameter.
#[test]
fn spellings_only_the_typed_front_end_reads_still_round_trip() {
    let ir = clang("spellings", SPELLINGS).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(rd_parser::parse_cxx_rd(SPELLINGS, "spellings").is_err());
    let rt = roundtrip_pivot(ir, "spellings").unwrap_or_else(|d| panic!("{d:?}"));
    assert!(
        rt.ir1_eq_ir2 && rt.ir2_eq_ir3 && rt.rust1_eq_rust2 && !rt.has_unsafe,
        "{rt:?}"
    );
    // The printed C++ is the regular spelling, which the RD spike reads.
    let back = rd_parser::parse_cxx_rd(&rt.cxx_code, "spellings_rt").unwrap();
    assert_eq!(rust_codec::print_rust(&back), rt.rust_code);
}

const SPELLINGS: &str = r#"#include "slice_rt.hpp"
struct Fwd;
static_assert(true, "decls clang ignores");

std::int32_t pick(std::int32_t const& x, bool b) {
  if (b) return x;
  return 0;
}

void assign(std::vector<std::int32_t>& a, const std::vector<std::int32_t>& b) {
  a = b;
}

void nothing() {
  return;
}

std::int32_t first(const std::vector<std::array<std::int32_t, 2>>& rows) {
  return rows[0][1];
}

int main() {
  std::vector<std::int32_t> a = std::vector<std::int32_t>{};
  assign(a, std::vector<std::int32_t>{3, 4});
  nothing();
  const std::vector<std::array<std::int32_t, 2>> rows = std::vector<std::array<std::int32_t, 2>>{std::array<std::int32_t, 2>{5, 6}};
  slice_rt::println(pick(a[1], true) + first(rows));
  return 0;
}
"#;

/// `T{-8}` is `-(T{8})` to clang; the hand-written spike reads it the same
/// way, so both agree and the round trip holds.
#[test]
fn a_braced_negative_literal_is_a_negation_in_both_spikes() {
    accepted_by_both(
        "braced_negative",
        "#include \"slice_rt.hpp\"\nint main() {\n  const std::int64_t e = std::int64_t{-8};\n  slice_rt::println(e);\n  return 0;\n}\n",
    );
}

/// Each construct outside the subset is refused by clang with its rule,
/// located where clang puts the offending node, and by the hand-written
/// spike with the rule in the last column (`E-SYNTAX` where its grammar has
/// no production at all). `-` marks the one construct only the typed front
/// end refuses: `==` on two vectors, which the syntax-only spike cannot tell
/// from `==` on integers (both are equal in Rust too, so its output is
/// still correct).
#[test]
fn constructs_outside_the_subset_are_refused_where_they_are() {
    let cases: &[(&str, &str, &str, u32, u32, &str)] = &[
        (
            "autotype",
            "auto f() -> std::int32_t { return 1; }\nint main() { return 0; }\n",
            "E-AUTO",
            2,
            6,
            "E-AUTO",
        ),
        (
            "binop",
            "int main() {\n  std::int32_t x = 1;\n  x = x << 2;\n  return 0;\n}\n",
            "E-BINOP",
            4,
            7,
            "E-SYNTAX",
        ),
        (
            "compound",
            "int main() {\n  std::int32_t x = 1;\n  x += 2;\n  return 0;\n}\n",
            "E-STMT",
            4,
            3,
            "E-SYNTAX",
        ),
        (
            "cond",
            "int main() {\n  const std::int32_t x = true ? 1 : 2;\n  return 0;\n}\n",
            "E-EXPR",
            3,
            26,
            "E-SYNTAX",
        ),
        (
            "cstylecast",
            "int main() {\n  const std::int64_t x = (std::int64_t)1;\n  return 0;\n}\n",
            "E-CAST",
            3,
            26,
            "E-SYNTAX",
        ),
        (
            "ctor",
            "struct S {\n  std::int32_t x;\n  S() : x(0) {}\n};\nint main() { return 0; }\n",
            "E-METHOD",
            4,
            3,
            "E-SYNTAX",
        ),
        (
            "ctor2",
            "void f() {\n  const std::vector<std::int32_t> v = std::vector<std::int32_t>(3, 1);\n}\nint main() { return 0; }\n",
            "E-CTOR",
            3,
            39,
            "E-SYNTAX",
        ),
        (
            "dowhile",
            "int main() {\n  std::int32_t i = 0;\n  do { i = i + 1; } while (i < 3);\n  return 0;\n}\n",
            "E-CONTROL",
            4,
            3,
            "E-SYNTAX",
        ),
        (
            "forcond",
            "int main() {\n  std::int32_t s = 0;\n  for (std::int32_t i = 0; i != 3; ++i) { s = s + i; }\n  return 0;\n}\n",
            "E-FOR",
            4,
            33,
            "E-SYNTAX",
        ),
        (
            "forinit",
            "int main() {\n  std::int32_t s = 0;\n  std::int32_t i = 0;\n  for (i = 0; i < 3; ++i) { s = s + i; }\n  return 0;\n}\n",
            "E-FOR",
            5,
            12,
            "E-SYNTAX",
        ),
        (
            "forshape",
            "int main() {\n  for (;;) { break; }\n  return 0;\n}\n",
            "E-STMT",
            3,
            3,
            "E-SYNTAX",
        ),
        (
            "global",
            "std::int32_t g = 1;\nint main() { return 0; }\n",
            "E-GLOBAL",
            2,
            14,
            "E-SYNTAX",
        ),
        (
            "initlist",
            "void f() {\n  const bool b = {true};\n}\nint main() { return 0; }\n",
            "E-INIT",
            3,
            18,
            "E-SYNTAX",
        ),
        (
            "localstruct",
            "int main() {\n  struct L { std::int32_t x; };\n  return 0;\n}\n",
            "E-DECL",
            3,
            10,
            "E-SYNTAX",
        ),
        (
            "method",
            "struct S {\n  std::int32_t x;\n  std::int32_t get() const { return x; }\n};\nint main() { return 0; }\n",
            "E-METHOD",
            4,
            16,
            "E-SYNTAX",
        ),
        (
            "method2",
            "void f(std::vector<std::int32_t>& v) {\n  v.clear();\n}\nint main() { return 0; }\n",
            "E-METHOD",
            3,
            3,
            "E-METHOD",
        ),
        (
            "namespace",
            "namespace n { }\nint main() { return 0; }\n",
            "E-NAMESPACE",
            2,
            11,
            "E-NAMESPACE",
        ),
        (
            "new",
            "int main() {\n  delete new std::int32_t(1);\n  return 0;\n}\n",
            "E-STMT",
            3,
            3,
            "E-PTR",
        ),
        (
            "nullptr",
            "void f(std::vector<std::int32_t>& v) {\n  v.push_back(nullptr == nullptr);\n}\nint main() { return 0; }\n",
            "E-PTR",
            3,
            15,
            "E-PTR",
        ),
        (
            "opeq",
            "bool f(const std::vector<std::int32_t>& a, const std::vector<std::int32_t>& b) {\n  return a == b;\n}\nint main() { return 0; }\n",
            "E-OP",
            3,
            10,
            "-",
        ),
        (
            "placeop",
            "void f(std::vector<std::int32_t>& a, const std::vector<std::int32_t>& b) {\n  (a = b) = b;\n}\nint main() { return 0; }\n",
            "E-PLACE",
            3,
            3,
            "E-SYNTAX",
        ),
        (
            "preinc",
            "int main() {\n  std::int32_t x = 1;\n  ++x;\n  return 0;\n}\n",
            "E-STMT",
            4,
            3,
            "E-SYNTAX",
        ),
        (
            "reffield",
            "struct S {\n  std::int32_t& r;\n};\nint main() { return 0; }\n",
            "E-REF-FIELD",
            3,
            17,
            "E-REF-FIELD",
        ),
        (
            "switch",
            "int main() {\n  std::int32_t x = 1;\n  switch (x) { default: break; }\n  return 0;\n}\n",
            "E-STMT",
            4,
            3,
            "E-SYNTAX",
        ),
        (
            "template",
            "template <typename T> T id(T x) { return x; }\nint main() { return 0; }\n",
            "E-TEMPLATE",
            2,
            25,
            "E-TEMPLATE",
        ),
        (
            "throw",
            "void f() {\n  throw 1;\n}\nint main() { return 0; }\n",
            "E-EXC",
            3,
            3,
            "E-EXC",
        ),
        (
            "try",
            "int main() {\n  try { } catch (...) { }\n  return 0;\n}\n",
            "E-EXC",
            3,
            3,
            "E-EXC",
        ),
        (
            "unop",
            "int main() {\n  std::int32_t x = 1;\n  x = ~x;\n  return 0;\n}\n",
            "E-UNOP",
            4,
            7,
            "E-SYNTAX",
        ),
        (
            "unsupported_type",
            "void f(unsigned long x) {\n}\nint main() { return 0; }\n",
            "E-TYPE",
            2,
            22,
            "E-TYPE",
        ),
        (
            "using",
            "using namespace std;\nint main() { return 0; }\n",
            "E-NAMESPACE",
            2,
            17,
            "E-NAMESPACE",
        ),
        (
            "weird_type",
            "void f(const std::pair<std::int32_t, bool>& s) {\n}\nint main() { return 0; }\n",
            "E-TYPE",
            2,
            45,
            "E-TYPE",
        ),
    ];
    for (name, body, rule, line, col, rd_rule) in cases {
        let src = format!("#include \"slice_rt.hpp\"\n{body}");
        refused(name, &src, rule, *line, *col);
        match rd_parser::parse_cxx_rd(&src, name) {
            Ok(_) => assert_eq!(*rd_rule, "-", "{name}: the rd spike accepted it"),
            Err(d) => {
                assert_eq!(d[0].rule, *rd_rule, "{name}: {d:?}");
                assert!(d[0].line >= 2, "{name}: {}", d[0]);
            }
        }
    }
}
