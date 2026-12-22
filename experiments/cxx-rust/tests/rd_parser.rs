//! Spike B, the hand-written recursive-descent parser (kept as the checker
//! for already-regular output, docs/cxx-rust-bijection.md Q2): its lexer,
//! the literal and initialiser spellings the slice corpus does not use, and
//! the findings only a syntax-directed parser gives.

use cxx_rust_exp::rd_parser::parse_cxx_rd;
use cxx_rust_exp::roundtrip_pivot;
use cxx_rust_exp::slice_ir::{Expr, Stmt, Ty, UnOp};

fn round_trips(name: &str, src: &str) -> cxx_rust_exp::slice_ir::Program {
    let prog = parse_cxx_rd(src, name).unwrap_or_else(|d| panic!("{name}: {d:?}"));
    let rt = roundtrip_pivot(prog.clone(), name).unwrap_or_else(|d| panic!("{name}: {d:?}"));
    assert!(
        rt.ir1_eq_ir2 && rt.ir2_eq_ir3 && rt.rust1_eq_rust2 && !rt.has_unsafe,
        "{name}: {rt:?}"
    );
    prog
}

/// The first finding, as `line:col rule`.
fn first(name: &str, src: &str) -> String {
    let d = parse_cxx_rd(src, name).expect_err(&format!("{name}: accepted"));
    assert_eq!(d[0].file, name);
    format!("{}:{} {}", d[0].line, d[0].col, d[0].rule)
}

#[test]
fn comments_are_skipped_and_positions_survive_them() {
    let src = "// leading comment\n#include \"slice_rt.hpp\"\n/* a block\n   over lines */ int main() {\n  return 0; // trailing\n}\n";
    round_trips("comments", src);
    let src = "/* one\n two */\n#define N 3\nint main() { return 0; }\n";
    assert_eq!(first("define", src), "3:1 E-CPP-PREPROC");
    // An unterminated block comment ends the file.
    assert!(parse_cxx_rd("int main() { return 0; } /* open", "open").is_ok());
}

#[test]
fn literal_suffixes_and_braced_integers_pick_their_types() {
    let prog = round_trips(
        "literals",
        r#"#include "slice_rt.hpp"

struct Point {
  std::int64_t x;
  std::uint32_t y;
};

int main() {
  const std::int64_t a = 1LL + 2L;
  const std::uint32_t b = 3U;
  const std::uint64_t c = 4ULL + 5UL;
  const std::size_t d = 6UZ + 7UL;
  const std::int64_t e = std::int64_t{-8};
  const std::size_t f = std::size_t{9};
  const Point p = Point{10, 11U};
  slice_rt::println(a + e + p.x);
  slice_rt::println(b + p.y);
  slice_rt::println(c + static_cast<std::uint64_t>(d + f));
  return 0;
}
"#,
    );
    let main = prog.funcs.iter().find(|f| f.name == "main").unwrap();
    let tys: Vec<Ty> = main
        .body
        .iter()
        .filter_map(|s| match s {
            Stmt::Let { ty, .. } => Some(ty.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        tys,
        [
            Ty::I64,
            Ty::U32,
            Ty::U64,
            Ty::USize,
            Ty::I64,
            Ty::USize,
            Ty::Struct("Point".into())
        ]
    );
    // `std::int64_t{-8}` is read as `-(std::int64_t{8})`, the IR clang and
    // the printers give it, so the round trip holds.
    let Stmt::Let { init, .. } = &main.body[4] else {
        panic!("{:?}", main.body[4])
    };
    assert_eq!(
        *init,
        Expr::Unary {
            op: UnOp::Neg,
            expr: Box::new(Expr::IntLit(8, Ty::I64))
        }
    );
}

#[test]
fn findings_only_the_syntax_directed_parser_gives() {
    let rt = "#include \"slice_rt.hpp\"\n";
    let cases = [
        ("addr", "int main() {\n  std::int32_t x = 1;\n  std::int32_t y = &x;\n  return 0;\n}\n", "4:20 E-PTR"),
        ("print", "int main() {\n  slice_rt::print(1);\n  return 0;\n}\n", "3:3 E-CALL"),
        ("string", "int main() {\n  slice_rt::println(\"hi\");\n  return 0;\n}\n", "3:21 E-SYNTAX"),
        ("for_cond", "int main() {\n  for (std::size_t i = 0; j < 3; ++i) {\n  }\n  return 0;\n}\n", "3:3 E-FOR"),
        ("for_inc", "int main() {\n  for (std::size_t i = 0; i < 3; ++j) {\n  }\n  return 0;\n}\n", "3:3 E-FOR"),
        ("array_len", "void f(const std::array<std::int32_t, N>& a) {\n}\nint main() { return 0; }\n", "2:14 E-TYPE"),
        ("brace_var", "int main() {\n  std::int32_t x = 1;\n  std::int32_t y = std::int32_t{x};\n  return 0;\n}\n", "4:20 E-SYNTAX"),
        ("struct_name", "struct 5 {\n};\nint main() { return 0; }\n", "2:8 E-SYNTAX"),
    ];
    for (name, body, want) in cases {
        assert_eq!(first(name, &format!("{rt}{body}")), want, "{name}");
    }
}
