//! The statement and type-spelling paths of the C++ importer
//! (src/cxx/stmt.rs, src/cxx/types.rs), each driven from C++ source:
//! every rejection with its rule, place and message; the accepted shapes
//! with their canonical printout and the core tree they import to.

use charybdis_cxx::core::{ForEachKind, Pat, Stmt, StmtKind};
use charybdis_cxx::cxx_import::import_source;
use charybdis_cxx::cxx_print::print;

/// A program whose `main` body is `body` (starting on line 4, column 3).
fn in_main(body: &str) -> String {
    format!("#include \"charybdis.hpp\"\n\nint main() {{\n  {body}\n  return 0;\n}}\n")
}

/// A program with the items `s` (starting on line 3) and an empty `main`.
fn top(s: &str) -> String {
    format!("#include \"charybdis.hpp\"\n\n{s}\nint main() {{\n  return 0;\n}}\n")
}

/// Asserts that `src` is rejected with `rule` at `line:col`, the
/// finding's message containing `msg`.
fn rejects(src: &str, rule: &str, line: u32, col: u32, msg: &str) {
    let fs = import_source(src, "t.cpp").expect_err(&format!("accepted:\n{src}"));
    let at = format!("t.cpp:{line}:{col}: [{rule}] ");
    assert!(
        fs.iter().any(|f| {
            let t = f.to_string();
            f.rule == rule
                && f.loc.1 == line
                && f.loc.2 == col
                && t.starts_with(&at)
                && t.contains(msg)
        }),
        "expected {at}..{msg}.., got:\n{}\nin\n{src}",
        fs.iter()
            .map(|f| f.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    );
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

/// The statements of `main` in `src`.
fn main_body(src: &str) -> Vec<Stmt> {
    let p = import_source(src, "t.cpp").unwrap_or_else(|fs| panic!("rejected: {fs:?}"));
    p.fns
        .into_iter()
        .find(|f| f.name == "main")
        .expect("main")
        .body
        .stmts
}

type Reject = (String, &'static str, u32, u32, &'static str);

fn run_rejects(cases: &[Reject]) {
    std::thread::scope(|sc| {
        for (src, rule, line, col, msg) in cases {
            sc.spawn(move || rejects(src, rule, *line, *col, msg));
        }
    });
}

#[test]
fn statements_outside_the_subset_are_rejected_where_written() {
    let ctl = "R-CXX-CONTROL";
    let uns = "R-CXX-UNSUPPORTED";
    let cases: Vec<Reject> = vec![
        // `if` with an initialiser, a declaration, or `constexpr`.
        (
            in_main("const bool a = true;\n  if (const bool b = a; b) {\n    cb::println(1);\n  }"),
            ctl, 5, 3, "`if` with an initialiser",
        ),
        (
            in_main("if constexpr (true) {\n    cb::println(1);\n  }"),
            ctl, 4, 3, "`constexpr`",
        ),
        (
            in_main("const std::int32_t x = 1;\n  if (const bool b = x == 1) {\n    cb::println(1);\n  }"),
            ctl, 5, 3, "a declaration",
        ),
        (
            in_main("const std::int32_t x = 1;\n  while (const bool b = x == 1) {\n    break;\n  }"),
            ctl, 5, 3, "a declaration in a `while` condition",
        ),
        // A case label nested inside an arm's block.
        (
            in_main("const std::int32_t x = 1;\n  switch (x) {\n    case 1: {\n      cb::println(1);\n      case 2:\n        cb::println(2);\n      break;\n    }\n  }"),
            ctl, 8, 7, "a `case` label outside the arms",
        ),
        // An expression statement that is neither a call nor an assignment.
        (
            in_main("const std::int32_t x = 1;\n  x;"),
            uns, 5, 3, "must be a call or an assignment",
        ),
        // Declarations other than variables in a block.
        (
            in_main("struct L {\n    std::int32_t a;\n  };"),
            uns, 4, 3, "`CXXRecordDecl` in a block",
        ),
        (
            in_main("using I = std::int32_t;"),
            uns, 4, 3, "`TypeAliasDecl` in a block",
        ),
        // Locals with static storage.
        (
            in_main("static const std::int32_t x = 1;\n  cb::println(x);"),
            "R-CXX-GLOBAL", 4, 3, "`x` has static storage",
        ),
        (
            in_main("extern std::int32_t x;\n  cb::println(x);"),
            "R-CXX-GLOBAL", 4, 3, "`x` has static storage",
        ),
        // Regression: `thread_local` was imported as an ordinary local
        // (clang's `tls` attribute is a string, not a boolean).
        (
            in_main("thread_local std::int32_t x = 1;\n  cb::println(x);"),
            "R-CXX-GLOBAL", 4, 3, "`x` has static storage",
        ),
        (
            in_main("const thread_local std::int32_t x = 1;\n  cb::println(x);"),
            "R-CXX-GLOBAL", 4, 3, "`x` has static storage",
        ),
        // Initialisers other than `T x = e;`.
        (
            in_main("const std::int32_t x{1};\n  cb::println(x);"),
            uns, 4, 3, "initialise `x` with `T x = e;`",
        ),
        (
            in_main("const std::int32_t x(1);\n  cb::println(x);"),
            uns, 4, 3, "initialise `x` with `T x = e;`",
        ),
        (
            in_main("const std::string s;\n  cb::println(s);"),
            "R-CXX-UNINIT", 4, 3, "`s` is default-initialised",
        ),
        (
            in_main("std::string s{};\n  cb::println(s);"),
            "R-CXX-UNINIT", 4, 3, "`s` is default-initialised",
        ),
        // Range `for`: initialiser, loop variable, range, assignment.
        (
            in_main("const std::array<std::int32_t, 2> a = std::array<std::int32_t, 2>{1, 2};\n  for (const std::int32_t n = 1; const std::int32_t x : a) {\n    cb::println(x);\n  }"),
            ctl, 5, 3, "a range `for` with an initialiser",
        ),
        (
            in_main("for (const bool b : cb::range(0, 3)) {\n    cb::println(b);\n  }"),
            uns, 4, 8, "has an integer type",
        ),
        (
            in_main("for (const std::int32_t i : cb::range(cb::range(0, 3))) {\n    cb::println(i);\n  }"),
            uns, 4, 31, "cb::range takes two bounds",
        ),
        (
            in_main("for (std::int32_t i : cb::range(0, 3)) {\n    i = 1;\n  }"),
            uns, 4, 8, "loop variable `i` is assigned",
        ),
        (
            in_main("for (std::int32_t i : cb::range(0, 3)) {\n    while (true) {\n      i = 1;\n      break;\n    }\n  }"),
            uns, 4, 8, "loop variable `i` is assigned",
        ),
        (
            in_main("for (std::int32_t i : cb::range(0, 3)) {\n    {\n      i = 1;\n    }\n  }"),
            uns, 4, 8, "loop variable `i` is assigned",
        ),
        (
            top("struct A {\n  std::int32_t x;\n};\nstruct B {\n  std::int32_t y;\n};\nusing S = std::variant<A, B>;\nvoid f(const S& s) {\n  for (std::int32_t i : cb::range(0, 3)) {\n    switch (s.index()) {\n      case 0: {\n        const A& a = std::get<0>(s);\n        i = a.x;\n        break;\n      }\n      case 1: {\n        const B& b = std::get<1>(s);\n        cb::println(b.y);\n        break;\n      }\n    }\n  }\n}"),
            uns, 11, 8, "loop variable `i` is assigned",
        ),
        (
            in_main("const std::string s = std::string{\"ab\"};\n  for (const std::uint8_t c : s) {\n    cb::println(c);\n  }"),
            uns, 5, 31, "goes over an array, a vector or a span",
        ),
        (
            in_main("const std::array<std::int32_t, 2> a = std::array<std::int32_t, 2>{1, 2};\n  for (const std::int64_t x : a) {\n    cb::println(x);\n  }"),
            "R-CXX-IMPLICIT-CONV", 5, 8, "differs from the element type",
        ),
        (
            in_main("const std::vector<std::string> v = std::vector<std::string>{std::string{\"a\"}};\n  for (const std::string s : v) {\n    cb::println(s);\n  }"),
            uns, 5, 8, "copies a non-Copy element",
        ),
        (
            in_main("const std::array<std::int32_t, 2> a = std::array<std::int32_t, 2>{1, 2};\n  for (std::int32_t x : a) {\n    x = 3;\n  }"),
            uns, 5, 8, "loop variable `x` is assigned",
        ),
        // `switch`: initialiser, body, labels, arms, patterns.
        (
            in_main("const std::int32_t x = 1;\n  switch (const std::int32_t y = x; y) {\n    default: {\n      break;\n    }\n  }"),
            ctl, 5, 3, "`switch` with an initialiser",
        ),
        (
            in_main("const std::int32_t x = 1;\n  switch (x)\n    case 1:\n      break;"),
            ctl, 5, 3, "the body of a switch is a block of arms",
        ),
        (
            in_main("const std::int32_t x = 1;\n  switch (x) {\n    case 1 ... 3: {\n      break;\n    }\n  }"),
            uns, 6, 5, "case ranges are not modelled",
        ),
        (
            in_main("const std::int32_t x = 1;\n  switch (x) {\n    cb::println(0);\n    case 1: {\n      break;\n    }\n  }"),
            ctl, 6, 5, "a statement before the first case",
        ),
        (
            in_main("const std::int32_t x = 1;\n  switch (x) {\n    default: {\n      break;\n    }\n    case 1: {\n      break;\n    }\n  }"),
            ctl, 6, 5, "`default` is the last arm of a switch, alone",
        ),
        (
            in_main("const std::int32_t x = 1;\n  switch (x) {\n    case 1:\n    default: {\n      break;\n    }\n  }"),
            ctl, 6, 5, "`default` is the last arm of a switch, alone",
        ),
        (
            in_main("const std::uint8_t x = std::uint8_t{1};\n  switch (x) {\n    case 300: {\n      break;\n    }\n  }"),
            "R-CXX-IMPLICIT-CONV", 6, 10, "case value 300 is not a value of std::uint8_t",
        ),
        (
            top("enum class E : std::int8_t { A = 0, B = 1 };\nconstexpr E K = E::A;\nvoid f(E e) {\n  switch (e) {\n    case K: {\n      break;\n    }\n    default: {\n      break;\n    }\n  }\n}"),
            uns, 7, 10, "a case of an enum switch names an enumerator",
        ),
        (
            top("template <cb::Integer T>\nvoid f(T x) {\n  switch (x) {\n    case sizeof(T): {\n      break;\n    }\n    default: {\n      break;\n    }\n  }\n}"),
            uns, 6, 10, "case value is not a constant",
        ),
    ];
    run_rejects(&cases);
}

#[test]
fn type_spellings_outside_the_subset_are_rejected() {
    let uns = "R-CXX-UNSUPPORTED";
    let cases: Vec<Reject> = vec![
        // Parentheses: a function pointer type.
        (top("void f(void (*g)()) {\n}"), uns, 3, 8, "type `void (*)()` is not modelled"),
        // A character the lexer does not know.
        (
            in_main("const std::array<std::int32_t, 2 + 1> a = {1, 2, 3};\n  cb::println(a[0UZ]);"),
            uns, 4, 3, "type `const std::array<std::int32_t, 2 + 1>` is not modelled",
        ),
        (
            in_main("volatile std::int32_t x = 1;\n  cb::println(x);"),
            uns, 4, 3, "type `volatile std::int32_t` is not modelled",
        ),
        // A template argument that is neither a type nor a number.
        (
            in_main("const std::array<std::int32_t, (3)> a = {1, 2, 3};\n  cb::println(a[0UZ]);"),
            uns, 4, 3, "type `const std::array<std::int32_t, (3)>` is not modelled",
        ),
        // A template argument list not closed after an argument.
        (
            in_main("const std::array<std::int32_t, 3 * 1> a = {1, 2, 3};\n  cb::println(a[0UZ]);"),
            uns, 4, 3, "type `const std::array<std::int32_t, 3 * 1>` is not modelled",
        ),
        // `const` after a declarator.
        (
            in_main("std::int32_t x = 1;\n  std::int32_t* const p = &x;"),
            "R-CXX-POINTER", 5, 3, "pointer type `std::int32_t *const`",
        ),
        (
            in_main("const std::int32_t a[2] = {1, 2};"),
            "R-CXX-C-ARRAY", 4, 3, "C array type `const std::int32_t[2]`",
        ),
        (
            top("void f(const std::string_view& s) {\n}"),
            uns, 3, 8, "reference to a view `const std::string_view &`",
        ),
        // Template argument counts and kinds.
        (
            in_main("const std::vector<std::int32_t, std::allocator<std::int32_t>> v = {1};\n  cb::println(v[0UZ]);"),
            uns, 4, 3, "type `const std::vector<std::int32_t, std::allocator<std::int32_t>>`",
        ),
        (top("void f(std::span<std::int32_t, 3> s) {\n}"), uns, 3, 8, "type `std::span<std::int32_t, 3>`"),
        (
            in_main("const std::optional<const std::int32_t> o = 1;\n  cb::println(o.value());"),
            uns, 4, 3, "`const` or reference element type",
        ),
        (
            in_main("const std::nullptr_t n = nullptr;"),
            "R-CXX-POINTER", 4, 3, "`const std::nullptr_t`",
        ),
        (
            top("struct S {\n  static constexpr std::size_t N = 3;\n};\nvoid f(std::array<std::int32_t, S::N> a) {\n}"),
            uns, 6, 8, "array length in `std::array<std::int32_t, S::N>`",
        ),
        (
            top("void f(std::array<std::int32_t, 3ULL> a) {\n}"),
            uns, 3, 8, "array length `3ULL`",
        ),
        (
            top("void f(std::span<const std::string_view> s) {\n}"),
            uns, 3, 8, "type `std::span<const std::string_view>`",
        ),
    ];
    run_rejects(&cases);
}

#[test]
fn lenient_statements_and_spellings_canonicalise() {
    let sw = |arm1: &str| {
        in_main(&format!("const std::int32_t x = 1;\n  switch (x) {{\n{arm1}    default: {{\n      break;\n    }}\n  }}"))
    };
    let cases: Vec<(String, String)> = vec![
        // A leading `::` and a trailing `const` on a type.
        (
            in_main("const ::std::int32_t x = 1;\n  cb::println(x);"),
            in_main("const std::int32_t x = 1;\n  cb::println(x);"),
        ),
        (
            in_main("std::int32_t const x = 1;\n  cb::println(x);"),
            in_main("const std::int32_t x = 1;\n  cb::println(x);"),
        ),
        // An arm `{ .. } break;`.
        (
            sw("    case 1: {\n      cb::println(1);\n    } break;\n"),
            sw("    case 1: {\n      cb::println(1);\n      break;\n    }\n"),
        ),
        // A range `for` and an `if` whose body is one statement.
        (
            in_main("const std::array<std::int32_t, 2> a = std::array<std::int32_t, 2>{1, 2};\n  for (const std::int32_t x : a) cb::println(x);\n  if (a[0UZ] == 1) cb::println(1);"),
            in_main("const std::array<std::int32_t, 2> a = std::array<std::int32_t, 2>{1, 2};\n  for (const std::int32_t x : a) {\n    cb::println(x);\n  }\n  if (a[0UZ] == 1) {\n    cb::println(1);\n  }"),
        ),
        // `cb::range<T>{a, b}` is `cb::range(a, b)`.
        (
            in_main("for (const std::int32_t i : cb::range<std::int32_t>{0, 3}) {\n    cb::println(i);\n  }"),
            in_main("for (const std::int32_t i : cb::range(0, 3)) {\n    cb::println(i);\n  }"),
        ),
        // The last arm may end without `break`; a `continue` arm ends it.
        (
            in_main("const std::array<std::int32_t, 2> a = std::array<std::int32_t, 2>{1, 2};\n  for (const std::int32_t x : a) {\n    switch (x) {\n      case 1: {\n        continue;\n      }\n      default: {\n        cb::println(x);\n      }\n    }\n  }"),
            in_main("const std::array<std::int32_t, 2> a = std::array<std::int32_t, 2>{1, 2};\n  for (const std::int32_t x : a) {\n    switch (x) {\n      case 1: {\n        continue;\n      }\n      default: {\n        cb::println(x);\n        break;\n      }\n    }\n  }"),
        ),
        // Parentheses around an enumerator; a constant as a case value.
        (
            top("enum class E : std::int8_t { A = 0, B = 1 };\nvoid f(E e) {\n  switch (e) {\n    case (E::A): {\n      break;\n    }\n    default: {\n      break;\n    }\n  }\n}"),
            top("enum class E : std::int8_t { A = 0, B = 1 };\n\nvoid f(E e);\n\nvoid f(E e) {\n  switch (e) {\n    case E::A: {\n      break;\n    }\n    default: {\n      break;\n    }\n  }\n}\n"),
        ),
        (
            top("constexpr std::int32_t K = 2;\nvoid f(std::int32_t e) {\n  switch (e) {\n    case K: {\n      break;\n    }\n    default: {\n      break;\n    }\n  }\n}"),
            top("constexpr std::int32_t K = 2;\n\nvoid f(std::int32_t e);\n\nvoid f(std::int32_t e) {\n  switch (e) {\n    case 2: {\n      break;\n    }\n    default: {\n      break;\n    }\n  }\n}\n"),
        ),
    ];
    std::thread::scope(|sc| {
        for (lenient, want) in &cases {
            sc.spawn(move || {
                assert_eq!(canon(lenient), *want, "from\n{lenient}");
                assert_eq!(canon(want), *want, "canonical form not a fixpoint");
            });
        }
    });
}

#[test]
fn canonical_statements_are_fixpoints() {
    let cases: Vec<String> = vec![
        // An assignment in both branches of an `if` in a loop, not to
        // the loop variable.
        in_main("std::int32_t y = 0;\n  for (const std::int32_t i : cb::range(0, 3)) {\n    if (i == 1) {\n      y = i;\n    } else {\n      y = 2;\n    }\n  }\n  cb::println(y);"),
        // A template loop over a vector of its parameter.
        top("template <typename T> void f(const std::vector<T>& v);\n\ntemplate <typename T> void f(const std::vector<T>& v) {\n  for (const T& x : v) {\n    cb::println(1);\n  }\n}\n"),
        // Several labels on one arm, and a mutable element loop.
        in_main("std::array<std::int32_t, 2> a = std::array<std::int32_t, 2>{1, 2};\n  for (std::int32_t& x : a) {\n    switch (x) {\n      case 1:\n      case 2: {\n        x = 0;\n        break;\n      }\n      default: {\n        break;\n      }\n    }\n  }\n  cb::println(a[0UZ]);"),
    ];
    std::thread::scope(|sc| {
        for src in &cases {
            sc.spawn(move || assert_eq!(canon(src), *src));
        }
    });
}

#[test]
fn statements_import_to_their_core_shape() {
    let srcs = [
        in_main("while (true) {\n    break;\n  }"),
        in_main("std::array<std::int32_t, 2> a = std::array<std::int32_t, 2>{1, 2};\n  for (const std::int32_t x : a) {\n    cb::println(x);\n  }\n  for (const std::int32_t& x : a) {\n    cb::println(x);\n  }\n  for (std::int32_t& x : a) {\n    x = 0;\n  }"),
        in_main("const std::int32_t x = 1;\n  switch (x) {\n    case 1: {\n      cb::println(1);\n    } break;\n    case 2:\n    case 3:\n      cb::println(2);\n      break;\n    default: {\n      break;\n    }\n  }"),
    ];
    let [lp, each, sw] = std::thread::scope(|sc| {
        let hs = srcs.each_ref().map(|s| sc.spawn(move || main_body(s)));
        hs.map(|h| h.join().expect("thread"))
    });

    // `while (true)` is `loop`; `return 0;` follows.
    match &lp[0].kind {
        StmtKind::Loop { body } => assert!(matches!(
            body.stmts[..],
            [Stmt {
                kind: StmtKind::Break,
                ..
            }]
        )),
        k => panic!("{k:?}"),
    }
    assert_eq!((lp[0].pos.line, lp[0].pos.col), (4, 3));

    // The three element loops: copied, shared, mutable.
    let kinds: Vec<ForEachKind> = each
        .iter()
        .filter_map(|s| match &s.kind {
            StmtKind::ForEach { kind, var, .. } => {
                assert_eq!(var, "x");
                Some(*kind)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        kinds,
        [ForEachKind::Copied, ForEachKind::Ref, ForEachKind::Mut]
    );

    // The closing `break` of each arm is dropped; labels become patterns.
    match &sw[1].kind {
        StmtKind::Match { arms, default, .. } => {
            assert_eq!(arms.len(), 2);
            assert_eq!(arms[0].pats, [Pat::Int(1)]);
            assert_eq!(arms[1].pats, [Pat::Int(2), Pat::Int(3)]);
            for a in arms {
                assert!(
                    matches!(
                        a.body.stmts[..],
                        [Stmt {
                            kind: StmtKind::Expr(_),
                            ..
                        }]
                    ),
                    "{:?}",
                    a.body
                );
            }
            assert_eq!(default.as_ref().map(|d| d.stmts.len()), Some(0));
        }
        k => panic!("{k:?}"),
    }
}
