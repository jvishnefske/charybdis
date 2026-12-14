//! L3 on the C++ side: each rule of the importer rejects a sample with a
//! finding at the right place; and the lenient spellings of
//! docs/bijection.md §5.3 import to the tree of their canonical form.

use charybdis_cxx::cxx_import::{import_source, RULES};
use charybdis_cxx::cxx_print::print;

/// A program whose `main` body is `body` (starting on line 4, column 3).
fn in_main(body: &str) -> String {
    format!("#include \"charybdis.hpp\"\n\nint main() {{\n  {body}\n  return 0;\n}}\n")
}

/// Asserts that `src` is rejected with `rule` at `line:col`.
fn rejects(src: &str, rule: &str, line: u32, col: u32) {
    let fs = import_source(src, "t.cpp").expect_err(&format!("accepted:\n{src}"));
    assert!(
        fs.iter()
            .any(|f| f.rule == rule && f.loc.1 == line && f.loc.2 == col),
        "expected t.cpp:{line}:{col}: [{rule}], got:\n{}\nin\n{src}",
        fs.iter()
            .map(|f| f.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    );
    let f = fs.iter().find(|f| f.rule == rule).expect("finding");
    assert!(
        f.to_string()
            .starts_with(&format!("t.cpp:{line}:{col}: [{rule}] ")),
        "{f}"
    );
}

fn samples() -> Vec<(&'static str, String, u32, u32)> {
    let top =
        |s: &str| format!("#include \"charybdis.hpp\"\n\n{s}\nint main() {{\n  return 0;\n}}\n");
    vec![
        ("R-CXX-TYPE", in_main("const int x = 1;"), 4, 3),
        ("R-CXX-POINTER", in_main("const std::int32_t* p = nullptr;"), 4, 3),
        ("R-CXX-C-ARRAY", in_main("const std::int32_t a[2] = {1, 2};"), 4, 3),
        (
            "R-CXX-REF-LOCAL",
            in_main("const std::int32_t x = 1;\n  const std::int32_t& r = x;"),
            5,
            3,
        ),
        (
            "R-CXX-REF-RETURN",
            top("const std::int32_t& f(const std::int32_t& a) {\n  return a;\n}"),
            3,
            1,
        ),
        (
            "R-CXX-REF-FIELD",
            top("struct S {\n  std::string_view s;\n};"),
            4,
            3,
        ),
        ("R-CXX-CLASS", top("class C {\npublic:\n  std::int32_t x;\n};"), 3, 1),
        (
            "R-CXX-CLASS",
            top("struct A {\n  std::int32_t x;\n};\nstruct B : A {\n  std::int32_t y;\n};"),
            6,
            1,
        ),
        ("R-CXX-EXCEPTION", in_main("throw 1;"), 4, 3),
        ("R-CXX-CONTROL", in_main("do {\n  } while (false);"), 4, 3),
        (
            "R-CXX-CONTROL",
            in_main("const std::int32_t x = 1;\n  switch (x) {\n    case 1: {\n      cb::println(1);\n    }\n    default: {\n      break;\n    }\n  }"),
            6,
            5,
        ),
        ("R-CXX-SIDE-EFFECT", in_main("std::int32_t x = 1;\n  x++;"), 5, 3),
        ("R-CXX-AUTO", in_main("const auto x = 1;"), 4, 3),
        ("R-CXX-ALIAS-TYPE", top("using I = std::int32_t;"), 3, 1),
        ("R-CXX-ALIAS-TYPE", top("typedef std::int32_t I;"), 3, 1),
        (
            "R-CXX-OVERLOAD",
            top("void f(std::int32_t a) {\n}\nvoid f(std::int64_t a) {\n}"),
            5,
            1,
        ),
        (
            "R-CXX-OVERLOAD",
            top("void f(std::int32_t a = 1) {\n}"),
            3,
            8,
        ),
        ("R-CXX-GLOBAL", top("std::int32_t g = 0;"), 3, 1),
        (
            "R-CXX-CAST",
            in_main("const std::int32_t x = 1;\n  const std::int64_t y = (std::int64_t)x;"),
            5,
            26,
        ),
        ("R-CXX-UNION", top("union U {\n  std::int32_t a;\n};"), 3, 1),
        (
            "R-CXX-LAMBDA",
            in_main("const auto f = [=](std::int32_t a) -> std::int32_t { return a; };"),
            4,
            18,
        ),
        ("R-CXX-UNINIT", in_main("std::int32_t x;"), 4, 3),
        (
            "R-CXX-IMPLICIT-CONV",
            in_main("const std::int32_t x = 7;\n  const std::int64_t w = x;"),
            5,
            26,
        ),
        (
            "R-CXX-MIXED",
            in_main("const std::int32_t a = 1;\n  const std::uint32_t b = 1U;\n  const bool c = a < b;"),
            6,
            18,
        ),
        (
            "R-CXX-ARITH",
            in_main("const std::int32_t a = 1;\n  const std::int32_t b = a + a;"),
            5,
            26,
        ),
        (
            "R-CXX-INCLUDE",
            "#include \"charybdis.hpp\"\n#include <vector>\n\nint main() {\n  return 0;\n}\n".into(),
            2,
            1,
        ),
        (
            "R-CXX-INCLUDE",
            "int main() {\n  return 0;\n}\n".into(),
            1,
            1,
        ),
        (
            "R-CXX-PREPROCESSOR",
            "#include \"charybdis.hpp\"\n  #define N 3\n\nint main() {\n  return 0;\n}\n".into(),
            2,
            3,
        ),
        ("R-CXX-CLANG", in_main("undeclared(1);"), 4, 3),
        ("R-CXX-UNSUPPORTED", in_main(";"), 4, 3),
    ]
}

#[test]
fn every_rule_rejects_its_sample_at_the_right_place() {
    let s = samples();
    for (rule, _) in RULES {
        assert!(
            s.iter().any(|(r, ..)| r == rule),
            "no reject sample for {rule}"
        );
    }
    std::thread::scope(|sc| {
        for (rule, src, line, col) in &s {
            sc.spawn(move || rejects(src, rule, *line, *col));
        }
    });
}

/// The canonical form of `src`.
fn canon(src: &str) -> String {
    match import_source(src, "t.cpp") {
        Ok(p) => print(&p),
        Err(fs) => panic!(
            "rejected:\n{}\n{src}",
            fs.iter()
                .map(|f| f.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        ),
    }
}

#[test]
fn lenient_spellings_canonicalise() {
    let cases: Vec<(String, String)> = vec![
        // A literal implicitly converted to a type that holds it.
        (
            in_main("const std::uint8_t x = 5;\n  const std::int64_t y = 5;\n  const std::size_t z = 0;\n  cb::println(x);\n  cb::println(y);\n  cb::println(z);"),
            in_main("const std::uint8_t x = std::uint8_t{5};\n  const std::int64_t y = 5L;\n  const std::size_t z = 0UZ;\n  cb::println(x);\n  cb::println(y);\n  cb::println(z);"),
        ),
        // `const` on a local that is never mutated, or its absence.
        (
            in_main("std::int32_t x = 1;\n  cb::println(x);"),
            in_main("const std::int32_t x = 1;\n  cb::println(x);"),
        ),
        // `else { if .. }` is `else if`, and parentheses are free.
        (
            in_main("const bool a = true;\n  if ((a)) {\n    cb::println(1);\n  } else {\n    if (!a) {\n      cb::println(2);\n    }\n  }"),
            in_main("const bool a = true;\n  if (a) {\n    cb::println(1);\n  } else if (!a) {\n    cb::println(2);\n  }"),
        ),
        // `std::numeric_limits<T>::max()` is a literal.
        (
            in_main("const std::int32_t m = std::numeric_limits<std::int32_t>::max();\n  cb::println(m);"),
            in_main("const std::int32_t m = 2147483647;\n  cb::println(m);"),
        ),
        // A comparison literal takes the type of the other operand.
        (
            in_main("const std::uint8_t b = std::uint8_t{3};\n  cb::println(b == 3);"),
            in_main("const std::uint8_t b = std::uint8_t{3};\n  cb::println(b == std::uint8_t{3});"),
        ),
        // A switch arm `case 1: stmts; break;` without braces.
        (
            in_main("const std::int32_t x = 1;\n  switch (x) {\n    case 1:\n      cb::println(1);\n      break;\n    default:\n      break;\n  }"),
            in_main("const std::int32_t x = 1;\n  switch (x) {\n    case 1: {\n      cb::println(1);\n      break;\n    }\n    default: {\n      break;\n    }\n  }"),
        ),
    ];
    for (lenient, want) in &cases {
        assert_eq!(canon(lenient), *want, "from\n{lenient}");
        assert_eq!(canon(want), *want, "canonical form not a fixpoint");
    }
}

#[test]
fn items_may_come_in_any_order() {
    let src = "#include \"charybdis.hpp\"\n\nstd::int32_t g() {\n  return 1;\n}\n\nenum class E : std::int8_t { A = 0 };\n\nconstexpr std::int32_t K = 2;\n\nstruct S {\n  std::int32_t x;\n};\n\nint main() {\n  cb::println(cb::add(g(), K));\n  return 0;\n}\n";
    let want = "#include \"charybdis.hpp\"\n\nconstexpr std::int32_t K = 2;\n\nenum class E : std::int8_t { A = 0 };\n\nstruct S {\n  std::int32_t x;\n};\n\nstd::int32_t g();\n\nstd::int32_t g() {\n  return 1;\n}\n\nint main() {\n  cb::println(cb::add(g(), K));\n  return 0;\n}\n";
    assert_eq!(canon(src), want);
}
