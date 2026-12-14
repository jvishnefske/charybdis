//! Each rejection path of the core checker (`check/rules.rs`), driven from
//! Rust source: a small program that breaks one rule, and the finding it
//! must produce, located on a real line.

use charybdis_cxx::rust_parse;

const PRELUDE: &str = "#![allow(arithmetic_overflow, unconditional_panic)]\nmod cb;\n";
const MAIN: &str = "fn main() { std::process::exit(cxx_main()); }\n";
const E: &str = "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(i32)]\n";
const C: &str = "#[derive(Clone, Copy, Debug)]\n";

/// `items`, then a `cxx_main` whose body is `body` followed by `0`.
fn src(items: &str, body: &str) -> String {
    format!("{PRELUDE}{items}\nfn cxx_main() -> i32 {{\n{body}\n    0\n}}\n{MAIN}")
}

/// The program is rejected with `rule` among its findings, at a known line
/// (where the checker can name one) inside the file.
fn finds(items: &str, body: &str, rule: &str) {
    let text = src(items, body);
    let lines = text.lines().count() as u32;
    match rust_parse::parse(&text, "cov.rs") {
        Ok(_) => panic!("accepted, expected {rule}:\n{text}"),
        Err(fs) => {
            let hit = fs.iter().find(|f| f.rule == rule);
            let shown: Vec<String> = fs.iter().map(|f| f.to_string()).collect();
            let f = hit.unwrap_or_else(|| panic!("expected {rule}, got {shown:#?}\n{text}"));
            assert!(f.loc.1 <= lines, "{f}");
        }
    }
}

#[test]
fn type_definitions() {
    finds(
        &format!("{C}struct S {{\n    x: i32,\n    x: i32,\n}}"),
        "",
        "R-CORE-DUPLICATE",
    );
    finds(&format!("{E}enum K {{}}"), "", "R-CORE-TYPE-WF");
    finds(
        &format!("{E}enum K {{\n    A = 0,\n    A = 1,\n}}"),
        "",
        "R-CORE-DUPLICATE",
    );
    finds(
        &format!("{E}enum K {{\n    A = 0,\n    B = 0,\n}}"),
        "",
        "R-CORE-DUPLICATE",
    );
    finds(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(u8)]\nenum K {\n    A = 300,\n}",
        "",
        "R-CORE-LITERAL",
    );
}

#[test]
fn sum_types() {
    let a = format!("{C}struct A {{\n    x: i32,\n}}\n");
    finds(
        &format!("{a}#[derive(Clone, Copy, Debug)]\nenum S {{\n    A(A),\n    A(A),\n}}"),
        "",
        "R-CORE-DUPLICATE",
    );
    finds(
        &format!("{a}#[derive(Clone, Copy, Debug)]\nenum S {{\n    A(A),\n}}\n#[derive(Clone, Copy, Debug)]\nenum T {{\n    A(A),\n}}"),
        "",
        "R-CORE-DUPLICATE",
    );
    finds(
        &format!(
            "{E}enum K {{\n    X = 0,\n}}\n#[derive(Clone, Copy, Debug)]\nenum S {{\n    K(K),\n}}"
        ),
        "",
        "R-CORE-NAME",
    );
    finds(
        &format!("#[derive(Clone, Copy, Debug)]\nenum S {{\n    A(A),\n}}\n{a}"),
        "",
        "R-CORE-TYPE-ORDER",
    );
    finds(
        "struct A {\n    x: i32,\n}\nimpl Drop for A {\n    fn drop(&mut self) {\n        cb::println(\"d\");\n    }\n}\n#[derive(Clone, Debug)]\nenum S {\n    A(A),\n}",
        "",
        "R-CORE-DROP",
    );
}

#[test]
fn function_signatures() {
    finds(
        "fn f(a: i32, a: i32) -> i32 {\n    a\n}",
        "",
        "R-CORE-SHADOW",
    );
    finds(
        "fn f<T: cb::Integer + cb::Integer>(a: T) -> T {\n    a\n}",
        "",
        "R-CORE-GENERIC",
    );
    finds(
        &format!("{C}struct S {{\n    x: i32,\n}}\nfn f<S: Copy>(a: S) -> S {{\n    a\n}}"),
        "",
        "R-CORE-DUPLICATE",
    );
    finds(
        &format!("{C}struct S {{\n    x: i32,\n}}\nimpl S {{\n    fn new(a: i32) -> S {{\n        let y: i32 = a;\n        S {{ x: y }}\n    }}\n}}"),
        "",
        "R-CORE-CTOR",
    );
}

#[test]
fn statements() {
    finds("", "    continue;", "R-CORE-BREAK");
    finds("fn f() {\n    return 1;\n}", "", "R-CORE-RETURN");
    finds("fn f(p: &i32) {\n    *p = 1;\n}", "", "R-CORE-MUT");
    finds(
        "",
        "    for x in vec![1].iter_mut() {\n        *x = 2;\n    }",
        "R-CORE-MUT",
    );
    finds(
        "",
        "    let v: Vec<String> = Vec::new();\n    for x in v.iter().copied() {\n        cb::println(&x);\n    }",
        "R-CORE-TYPE",
    );
}

#[test]
fn matches() {
    finds(
        "",
        "    let x: u8 = 1u8;\n    match x {\n        300 => {}\n        _ => {}\n    }",
        "R-CORE-LITERAL",
    );
    let k = format!("{E}enum K {{\n    A = 0,\n    B = 1,\n}}\n{E}enum L {{\n    A = 0,\n}}\n");
    finds(
        &k,
        "    let x: i32 = 1;\n    match x {\n        K::A => {}\n        _ => {}\n    }",
        "R-CORE-MATCH",
    );
    finds(
        &k,
        "    let x: K = K::A;\n    match x {\n        L::A => {}\n        _ => {}\n    }",
        "R-CORE-MATCH",
    );
    finds(&k, "    let x: K = K::A;\n    match x {\n        K::A => {}\n        K::A => {}\n        _ => {}\n    }", "R-CORE-MATCH");
    finds(
        &k,
        "    let x: K = K::A;\n    match x {\n        K::A => {}\n    }",
        "R-CORE-MATCH",
    );
    finds(&k, "    let x: K = K::A;\n    match x {\n        K::A => {}\n        1 => {}\n        _ => {}\n    }", "R-CORE-MATCH");
    finds(
        &format!("{C}struct S {{\n    x: i32,\n}}"),
        "    let s: S = S { x: 1 };\n    match s {\n        _ => {}\n    }",
        "R-CORE-TYPE",
    );
    finds(
        "",
        "    let s: bool = true;\n    match s {\n        _ => {}\n    }",
        "R-CORE-TYPE",
    );
}

#[test]
fn sum_matches() {
    let items = format!(
        "{C}struct A {{\n    x: i32,\n}}\n{C}struct B {{\n    y: i32,\n}}\n#[derive(Clone, Copy, Debug)]\nenum S {{\n    A(A),\n    B(B),\n}}\n"
    );
    let s = "    let s: S = S::A(A { x: 1 });\n";
    finds(&items, &format!("{s}    match &s {{\n        S::A(a) => {{}}\n        S::A(b) => {{}}\n        S::B(c) => {{}}\n    }}"), "R-CORE-MATCH");
    finds(
        &items,
        &format!("{s}    match &s {{\n        S::A(a) => {{}}\n    }}"),
        "R-CORE-MATCH",
    );
}

#[test]
fn closures() {
    finds(
        "",
        "    let f = |x: &i32| -> &i32 { x };",
        "R-CORE-VIEW-RETURN",
    );
    finds(
        "",
        "    let f = |x: i32| -> i32 {\n        if x > 0 {\n            return 1;\n        }\n    };",
        "R-CORE-RETURN",
    );
}

#[test]
fn expressions() {
    finds("", "    let x: i32 = nowhere;", "R-CORE-NAME");
    finds(
        "fn f(a: &mut i32) {\n    *a = 1;\n}",
        "    f(&mut (1 + 2));",
        "R-CORE-BORROW",
    );
    finds(
        "fn f(a: &[i32]) -> usize {\n    a.len()\n}",
        "    let a: [i32; 3] = [1, 2, 3];\n    let n: usize = f(&a[1..]);",
        "R-CORE-TYPE",
    );
    finds("", "    let v: Vec<i32> = vec![1].clone();", "R-CORE-CLONE");
}

#[test]
fn destructors() {
    let d = "struct D {\n    x: i32,\n}\nimpl Drop for D {\n    fn drop(&mut self) {\n        cb::println(\"drop\");\n    }\n}\n";
    finds(
        d,
        "    let a: D = D { x: 1 };\n    let b: D = a;",
        "R-CORE-DROP",
    );
    finds(
        d,
        "    let mut a: D = D { x: 1 };\n    a = D { x: 2 };",
        "R-CORE-DROP",
    );
    finds(
        &format!("{d}fn f(a: D) -> D {{\n    a\n}}"),
        "",
        "R-CORE-DROP",
    );
    finds(
        &format!("{d}#[derive(Clone, Debug)]\nstruct H {{\n    a: D,\n    b: D,\n}}"),
        "",
        "R-CORE-DROP",
    );
}

#[test]
fn main_is_required_and_fixed() {
    let text = format!("{PRELUDE}fn f() {{}}\n{MAIN}");
    let fs = rust_parse::parse(&text, "cov.rs").unwrap_err();
    assert!(
        fs.iter()
            .any(|f| f.rule == "R-CORE-MAIN" || f.rule.starts_with("R-RS-")),
        "{fs:?}"
    );
}
