//! The reverse direction (Q3): safe Rust as a person writes it, not only as
//! `print_rust` prints it, read back into the pivot IR by `parse_rust`, and
//! every Rust form outside the slice's image refused with its rule.

use cxx_rust_exp::rust_codec;
use cxx_rust_exp::slice_ir::Program;

/// Parses `src` and checks that the IR is a fixpoint of Rust -> IR -> Rust.
/// (Hand-written Rust leans on auto-deref, so its IR is not the canonical
/// one the C++ side produces; the bijection is on `print_rust`'s image,
/// which `print_rust(ir)` is.)
fn reads_back(name: &str, src: &str) -> Program {
    let ir = rust_codec::parse_rust(src, name).unwrap_or_else(|d| panic!("{name}: {d:?}"));
    let printed = rust_codec::print_rust(&ir);
    let again = rust_codec::parse_rust(&printed, name)
        .unwrap_or_else(|d| panic!("{name}: {d:?}\n{printed}"));
    assert_eq!(ir, again, "{name}: Rust text changes the IR:\n{printed}");
    assert_eq!(printed, rust_codec::print_rust(&again), "{name}");
    ir
}

#[test]
fn hand_written_safe_rust_reads_back() {
    let ir = reads_back(
        "hand",
        r#"
#[derive(Clone)]
struct Bag {
    items: Vec<i64>,
    tags: [u32; 2],
    open: bool,
}

fn total(b: &Bag) -> i64 {
    let mut s: i64 = 0;
    for i in 0..b.items.len() {
        s = s + b.items[i];
    }
    s
}

fn fill(b: &mut Bag, n: usize) {
    let mut i: usize = 0;
    while i < n {
        (*b).items.push(i as i64);
        i = i + 1;
    }
    if b.items.len() > 3 {
        b.items.pop();
    } else if !b.open {
        return;
    } else {
        b.tags[0] = 7u32;
    }
}

fn slice_main() -> i32 {
    let mut b: Bag = Bag { items: Vec::new(), tags: [1, 2], open: true };
    let extra: Vec<i64> = vec![10, 20];
    let empty: Vec<u64> = Vec::<u64>::new();
    fill(&mut b, 5);
    let c: Bag = b.clone();
    println!("{}", total(&c) + extra[1] - -1i64);
    println!("{}", empty.len());
    return 0i32;
}

fn main() {
    std::process::exit(slice_main());
}
"#,
    );
    let names: Vec<&str> = ir.funcs.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(
        names.contains(&"main"),
        "slice_main is the C++ main: {names:?}"
    );
}

#[test]
fn rust_outside_the_slice_image_is_refused_with_its_rule() {
    let cases = [
        ("syntax", "fn f( {}", "E-RS-SYNTAX"),
        ("item", "enum E { A }", "E-RS-ITEM"),
        ("vec_arg", "fn f(v: Vec) {}", "E-RS-TYPE"),
        (
            "array_len",
            "const N: usize = 2;\nfn f(a: [i32; N]) {}",
            "E-RS-ITEM",
        ),
        ("array_len_expr", "fn f(a: [i32; 1 + 1]) {}", "E-RS-TYPE"),
        ("tuple_ty", "fn f(a: (i32, i32)) {}", "E-RS-TYPE"),
        ("tuple_struct", "struct P(i32);", "E-RS-STRUCT"),
        ("unsafe_fn", "unsafe fn f() {}", "E-RS-UNSAFE"),
        ("unsafe_block", "fn f() { unsafe { g(); } }", "E-RS-UNSAFE"),
        (
            "unsafe_expr",
            "fn f() { let x: i32 = unsafe { 1 }; }",
            "E-RS-UNSAFE",
        ),
        ("param_pat", "fn f(_: i32) {}", "E-RS-PARAM"),
        ("receiver", "fn f(&self) {}", "E-RS-METHOD"),
        ("inner_item", "fn f() { fn g() {} }", "E-RS-STMT"),
        ("let_pat", "fn f() { let _: i32 = 1; }", "E-RS-LET"),
        ("let_type", "fn f() { let x = 1; }", "E-RS-LET-TYPE"),
        ("let_uninit", "fn f() { let x: i32; }", "E-RS-UNINIT"),
        ("macro", "fn f() { panic!(\"no\"); }", "E-RS-MACRO"),
        ("macro_expr", "fn f() { if true { todo!() } }", "E-RS-MACRO"),
        ("for_pat", "fn f() { for _ in 0..3 {} }", "E-RS-FOR"),
        (
            "for_iter",
            "fn f(v: Vec<i32>) { for x in v {} }",
            "E-RS-FOR",
        ),
        ("suffix", "fn f() -> u8 { 1u8 }", "E-RS-LIT"),
        ("string", "fn f() { g(\"s\"); }", "E-RS-LIT"),
        ("path", "fn f() -> i32 { i32::MAX }", "E-RS-PATH"),
        ("binop", "fn f(a: i32) -> i32 { a << 1 }", "E-RS-BINOP"),
        ("tuple_field", "fn f(a: P) -> i32 { a.0 }", "E-RS-FIELD"),
        ("call_target", "fn f() { a::b(1); }", "E-RS-CALL"),
        ("vec_new", "fn f() { let v: i32 = Vec::new(); }", "E-RS-VEC"),
        ("method", "fn f(v: Vec<i32>) { v.iter(); }", "E-RS-METHOD"),
        ("closure", "fn f() { let c: i32 = (|| 1)(); }", "E-RS-CALL"),
        ("expr", "fn f() { loop {} }", "E-RS-EXPR"),
    ];
    for (name, src, rule) in cases {
        let d = rust_codec::parse_rust(src, name).expect_err(&format!("{name}: accepted"));
        assert_eq!(d[0].rule, rule, "{name}: {d:?}");
        assert_eq!(d[0].file, name);
        assert!(d[0].line >= 1 && d[0].col >= 1, "{name}: {}", d[0]);
    }
}
