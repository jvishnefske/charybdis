//! Each rejection path of the C++ importer, driven from C++ source that
//! clang accepts: a small program outside the subset for one reason, and
//! the finding it must produce, on a line of the program.

use charybdis_cxx::cxx_import::import_source;

fn src(items: &str, body: &str) -> String {
    format!("#include \"charybdis.hpp\"\n\n{items}\nint main() {{\n{body}\n  return 0;\n}}\n")
}

/// The program is rejected with `rule` among its findings, located on one
/// of its lines.
fn finds(items: &str, body: &str, rule: &str) {
    let text = src(items, body);
    let lines = text.lines().count() as u32;
    match import_source(&text, "cov.cpp") {
        Ok(_) => panic!("accepted, expected {rule}:\n{text}"),
        Err(fs) => {
            let shown: Vec<String> = fs.iter().map(|f| f.to_string()).collect();
            let f = fs
                .iter()
                .find(|f| f.rule == rule)
                .unwrap_or_else(|| panic!("expected {rule}, got {shown:#?}\n{text}"));
            assert!(f.loc.1 >= 1 && f.loc.1 <= lines, "{f}");
        }
    }
}

fn accepts(items: &str, body: &str) {
    let text = src(items, body);
    if let Err(fs) = import_source(&text, "ok.cpp") {
        let shown: Vec<String> = fs.iter().map(|f| f.to_string()).collect();
        panic!("rejected: {shown:#?}\n{text}");
    }
}

#[test]
fn literals_and_operators() {
    finds(
        "",
        "  const std::int64_t x = 5LL;\n  cb::println(x);",
        "R-CXX-TYPE",
    );
    finds(
        "",
        "  const std::uint32_t x = -5U;\n  cb::println(x);",
        "R-CXX-ARITH",
    );
    finds(
        "",
        "  const std::int32_t a = 1;\n  cb::println(~a);",
        "R-CXX-ARITH",
    );
    finds(
        "",
        "  const std::int32_t a = 1;\n  cb::println(+a);",
        "R-CXX-ARITH",
    );
    finds(
        "",
        "  const std::int32_t a = 1;\n  const std::int64_t b = 2L;\n  cb::println(a < b);",
        "R-CXX-MIXED",
    );
    finds("", "  cb::println(\"caf\\xc3\\xa9\");", "R-CXX-UNSUPPORTED");
    finds(
        "",
        "  const bool b = true;\n  switch (b) {\n    default: {\n      break;\n    }\n  }",
        "R-CXX-IMPLICIT-CONV",
    );
}

#[test]
fn conversions_and_pointers() {
    finds(
        "",
        "  const std::int32_t a = 1;\n  cb::println(static_cast<bool>(a));",
        "R-CXX-CAST",
    );
    finds("", "  cb::println(nullptr == nullptr);", "R-CXX-POINTER");
    finds(
        "void f(std::span<const std::int32_t> s);\nvoid f(std::span<const std::int32_t> s) {\n  cb::println(s.size());\n}\n",
        "  const std::array<std::int64_t, 2> a = std::array<std::int64_t, 2>{1L, 2L};\n  f(std::span<const std::int32_t>{});\n  cb::println(a.size());",
        "R-CXX-UNSUPPORTED",
    );
}

#[test]
fn library_calls_outside_the_model() {
    finds(
        "",
        "  std::vector<std::int32_t> v = std::vector<std::int32_t>{};\n  v.reserve(3UZ);",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "",
        "  std::int32_t a = 1;\n  std::int32_t b = 2;\n  std::swap(a, b);",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "",
        "  const std::optional<std::int32_t> o = std::make_optional(1);\n  cb::println(*o);",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "",
        "  const std::string s = std::string{\"ab\"};\n  cb::println(s[0UZ]);",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "",
        "  std::string s = std::string{\"ab\"};\n  s += \"c\";\n  cb::println(s);",
        "R-CXX-SIDE-EFFECT",
    );
    finds(
        "struct P {\n  std::vector<std::int32_t> v;\n};\n",
        "  P p = P{.v = std::vector<std::int32_t>{1}};\n  const std::vector<std::int32_t> w = std::move(p.v);\n  cb::println(w.size());",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "",
        "  cb::println([&]() -> std::int32_t { return 1; }());",
        "R-CXX-UNSUPPORTED",
    );
    accepts(
        "",
        "  const std::string_view a = \"x\";\n  const std::string_view b = \"y\";\n  cb::println(a != b);",
    );
}

#[test]
fn declarations() {
    finds("enum E { A = 0 };\n", "", "R-CXX-TYPE");
    finds("enum class E : long long { A = 0 };\n", "", "R-CXX-TYPE");
    finds(
        "struct B {\n  std::int32_t x;\n};\nstruct D : B {\n  std::int32_t y;\n};\n",
        "",
        "R-CXX-CLASS",
    );
    finds(
        "struct P {\n  std::int32_t x = 1;\n};\n",
        "",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "struct P {\n  const std::int32_t x;\n};\n",
        "",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "void f(std::int32_t);\nvoid f(std::int32_t) {}\n",
        "",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "constexpr std::int32_t f() {\n  return 1;\n}\n",
        "",
        "R-CXX-UNSUPPORTED",
    );
    finds("void f();\n", "  f();", "R-CXX-UNSUPPORTED");
    finds(
        "template <std::size_t N>\nstd::size_t f() {\n  return N;\n}\n",
        "",
        "R-CXX-UNSUPPORTED",
    );
    // An unbounded type parameter is in the subset: `fn f<T>(a: T) -> T`.
    accepts("template <typename T>\nT f(T a) {\n  return a;\n}\n", "");
}

#[test]
fn methods_and_closures() {
    finds(
        "struct P {\n  std::int32_t x;\n  bool operator==(const P& o) const;\n};\nbool P::operator==(const P& o) const {\n  return this->x == o.x;\n}\n",
        "",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "struct P {\n  std::int32_t x;\n  std::int32_t get() const;\n};\n",
        "",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "struct P {\n  std::int32_t x;\n  P(std::int32_t a) : x(a) {\n    cb::println(a);\n  }\n};\n",
        "  const P p = P(1);\n  cb::println(p.x);",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "struct P {\n  std::int32_t x;\n  std::int32_t y;\n  P(std::int32_t a) : x(a) {}\n};\n",
        "  const P p = P(1);\n  cb::println(p.x);",
        "R-CXX-UNSUPPORTED",
    );
    finds(
        "",
        "  const auto f = [&](std::int32_t x) { return x; };\n  cb::println(f(1));",
        "R-CXX-AUTO",
    );
    finds(
        "",
        "  std::int32_t n = 0;\n  const auto f = [&](std::int32_t x) -> std::int32_t {\n    n = x;\n    return x;\n  };\n  cb::println(f(1));\n  cb::println(n);",
        "R-CXX-LAMBDA",
    );
    finds(
        "",
        "  std::vector<std::int32_t> v = std::vector<std::int32_t>{};\n  const auto f = [&](std::int32_t x) -> std::int32_t {\n    v.push_back(x);\n    return x;\n  };\n  cb::println(f(1));",
        "R-CXX-LAMBDA",
    );
}

#[test]
fn sum_switches() {
    let items = "struct A {\n  std::int32_t x;\n};\nstruct B {\n  std::int32_t y;\n};\nusing S = std::variant<A, B>;\n";
    // An arm that does not bind its alternative first.
    finds(
        items,
        "  const S s = S{A{.x = 1}};\n  switch (s.index()) {\n    case 0: {\n      cb::println(1);\n      break;\n    }\n    case 1: {\n      const B& b = std::get<1>(s);\n      cb::println(b.y);\n      break;\n    }\n  }",
        "R-CXX-UNSUPPORTED",
    );
    // An index that is no alternative.
    finds(
        items,
        "  const S s = S{A{.x = 1}};\n  switch (s.index()) {\n    case 0: {\n      const A& a = std::get<0>(s);\n      cb::println(a.x);\n      break;\n    }\n    case 7: {\n      break;\n    }\n  }",
        "R-CXX-CONTROL",
    );
}
