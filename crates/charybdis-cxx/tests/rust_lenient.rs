//! The lenient Rust spellings of docs/bijection.md §5.3 map to the same
//! core tree as the canonical ones, and the canonical text is what the
//! printer writes, byte for byte.

use charybdis_cxx::{rust_parse, rust_print};

fn wrap(items: &str) -> String {
    format!(
        "#![allow(arithmetic_overflow, unconditional_panic)]\nmod cb;\n{items}\nfn main() {{ std::process::exit(cxx_main()); }}\n"
    )
}

fn same_tree(lenient: &str, canonical: &str) {
    let a = rust_parse::parse(&wrap(lenient), "lenient.rs")
        .unwrap_or_else(|f| panic!("lenient form rejected: {f:#?}\n{lenient}"));
    let b = rust_parse::parse(&wrap(canonical), "canonical.rs")
        .unwrap_or_else(|f| panic!("canonical form rejected: {f:#?}\n{canonical}"));
    assert_eq!(a, b, "\n{lenient}\n---\n{canonical}");
    assert_eq!(rust_print::print(&a), rust_print::print(&b));
}

#[test]
fn final_return_is_the_tail() {
    same_tree(
        "fn cxx_main() -> i32 { let x: i32 = 1; return x; }",
        "fn cxx_main() -> i32 { let x: i32 = 1; x }",
    );
}

#[test]
fn field_init_shorthand() {
    same_tree(
        "#[derive(Clone, Copy, Debug)] struct P { x: i32 }
         fn cxx_main() -> i32 { let x: i32 = 1; let p: P = P { x }; p.x }",
        "#[derive(Clone, Copy, Debug)] struct P { x: i32 }
         fn cxx_main() -> i32 { let x: i32 = 1; let p: P = P { x: x }; p.x }",
    );
}

#[test]
fn while_true_is_loop() {
    same_tree(
        "fn cxx_main() -> i32 { while true { break; } 0 }",
        "fn cxx_main() -> i32 { loop { break; } 0 }",
    );
}

#[test]
fn needless_let_mut() {
    same_tree(
        "fn f(mut a: i32) -> i32 { let mut x: i32 = a; x } fn cxx_main() -> i32 { f(1) }",
        "fn f(a: i32) -> i32 { let x: i32 = a; x } fn cxx_main() -> i32 { f(1) }",
    );
}

#[test]
fn limits_are_literals() {
    same_tree(
        "fn cxx_main() -> i32 { let a: i32 = i32::MAX; let b: u8 = u8::MAX; let c: u16 = u16::MIN; let d: i64 = i64::MIN; 0 }",
        "fn cxx_main() -> i32 { let a: i32 = 2147483647; let b: u8 = 255u8; let c: u16 = 0u16; let d: i64 = -9223372036854775808i64; 0 }",
    );
}

#[test]
fn unsuffixed_literals_take_the_expected_type() {
    same_tree(
        "fn f(x: u8) -> u8 { x + 1 } fn cxx_main() -> i32 { let y: u64 = 7; let z: u8 = f(2); let w: bool = 3 < y; 0 }",
        "fn f(x: u8) -> u8 { x + 1u8 } fn cxx_main() -> i32 { let y: u64 = 7u64; let z: u8 = f(2u8); let w: bool = 3u64 < y; 0 }",
    );
}

#[test]
fn empty_vec_macro() {
    same_tree(
        "fn cxx_main() -> i32 { let v: Vec<u8> = vec![]; 0 }",
        "fn cxx_main() -> i32 { let v: Vec<u8> = Vec::new(); 0 }",
    );
}

#[test]
fn else_block_holding_if_is_else_if() {
    same_tree(
        "fn cxx_main() -> i32 { let x: i32 = 1; if x == 0 { return 1; } else { if x == 1 { return 2; } } 0 }",
        "fn cxx_main() -> i32 { let x: i32 = 1; if x == 0 { return 1; } else if x == 1 { return 2; } 0 }",
    );
}

#[test]
fn unit_call_without_semicolon() {
    same_tree(
        "fn g() { cb::print(\"x\") } fn cxx_main() -> i32 { g(); 0 }",
        "fn g() { cb::print(\"x\"); } fn cxx_main() -> i32 { g(); 0 }",
    );
}

#[test]
fn canonical_text_is_printed_exactly() {
    let canonical = "\
// Generated from regular C++ (docs/bijection.md).
// The subset defines overflow and division by zero as a panic at run
// time; these two lints would reject such programs when the operands are
// constants, so they are allowed here and nowhere else.
#![allow(arithmetic_overflow, unconditional_panic)]

mod cb;

const N: usize = 4usize;
#[derive(Clone, Debug)]
struct Bag {
    items: Vec<i64>,
    tag: [u8; N],
}
fn total(b: &Bag) -> i64 {
    let mut t: i64 = 0i64;
    for x in b.items.iter().copied() {
        t = t + x;
    }
    t
}
fn cxx_main() -> i32 {
    let mut b: Bag = Bag {
        items: Vec::new(),
        tag: [0u8; N],
    };
    b.items.push(-5i64);
    b.items.push(i64::MIN);
    let n: i32 = if total(&b) < 0i64 { 1 } else { 2 };
    cb::println(&n);
    match n {
        1 | -2 => {
            cb::print(\"one\\n\");
        }
        _ => {}
    }
    0
}
fn main() {
    std::process::exit(cxx_main());
}
";
    let p = rust_parse::parse(canonical, "canonical.rs").unwrap_or_else(|f| panic!("{f:#?}"));
    assert_eq!(rust_print::print(&p), canonical);
}
