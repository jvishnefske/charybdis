//! The typing of the core (`check/types.rs`) and the move analysis
//! (`check/moves.rs`), branch by branch: every way an expression can be
//! ill-typed gives its exact finding (rule, `line:col`, message), and the
//! generic forms the checker accepts round-trip through the Rust printer and
//! build with rustc.
//!
//! Sources use the fixed prelude of `rust_reject.rs` (lines 1-2): [`prog`]
//! puts its items on line 3, [`in_main`] opens `cxx_main` on line 3 and puts
//! its body on line 4. Trees the Rust importer never builds (the C++
//! importer or a hand-built tree can) are made by parsing a valid program
//! and replacing one `let` initialiser with a node at an explicit `Pos`.

use charybdis_cxx::check::{self, Env};
use charybdis_cxx::core::*;
use charybdis_cxx::{rust_parse, rust_print, Finding, RUST_RUNTIME};
use std::path::PathBuf;
use std::process::Command;

const FILE: &str = "types.rs";
const PRELUDE: &str = "#![allow(arithmetic_overflow, unconditional_panic)]\nmod cb;\n";
const MAIN: &str = "fn main() { std::process::exit(cxx_main()); }\n";

fn prog(items: &str) -> String {
    format!("{PRELUDE}{items}\n{MAIN}")
}

/// `cxx_main` on line 3, `body` from line 4.
fn in_main(body: &str) -> String {
    prog(&format!("fn cxx_main() -> i32 {{\n{body}\n    0\n}}"))
}

/// `items` from line 3, then `cxx_main` with `body`.
fn items_main(items: &str, body: &str) -> String {
    prog(&format!(
        "{items}\nfn cxx_main() -> i32 {{\n{body}\n    0\n}}"
    ))
}

fn show(fs: &[Finding]) -> String {
    fs.iter()
        .map(|f| format!("  {}:{}: [{}] {}\n", f.loc.1, f.loc.2, f.rule, f.message))
        .collect()
}

#[track_caller]
fn assert_has(fs: &[Finding], rule: &str, line: u32, col: u32, msg: &str) {
    assert!(
        fs.iter()
            .any(|f| f.rule == rule && f.loc == (FILE.to_string(), line, col) && f.message == msg),
        "expected [{rule}] at {line}:{col}: {msg}\ngot:\n{}",
        show(fs)
    );
}

/// `src` is rejected with exactly this finding among its findings.
#[track_caller]
fn rejects(src: &str, rule: &str, line: u32, col: u32, msg: &str) {
    match rust_parse::parse(src, FILE) {
        Ok(_) => panic!("accepted; expected [{rule}] at {line}:{col}\n{src}"),
        Err(fs) => assert_has(&fs, rule, line, col, msg),
    }
}

#[track_caller]
fn parse_ok(src: &str) -> Program {
    rust_parse::parse(src, FILE).unwrap_or_else(|fs| panic!("rejected:\n{}{src}", show(&fs)))
}

/// The checker's findings on `src` with the initialiser of the `idx`-th
/// statement (a `let`) of function `func` replaced by `with`.
fn patched(src: &str, func: &str, idx: usize, with: Expr) -> Vec<Finding> {
    let mut p = parse_ok(src);
    let f = p.fns.iter_mut().find(|f| f.name == func).expect("function");
    let StmtKind::Let { init, .. } = &mut f.body.stmts[idx].kind else {
        panic!("statement {idx} of `{func}` is not a let");
    };
    *init = with;
    check::check(&p, FILE)
}

fn at(k: ExprKind, line: u32, col: u32) -> Expr {
    Expr::at(k, Pos::new(line, col))
}

fn var(n: &str, line: u32, col: u32) -> Expr {
    at(ExprKind::Var(n.into()), line, col)
}

fn i32lit(v: i128, line: u32, col: u32) -> Expr {
    at(
        ExprKind::Int {
            value: v,
            ty: Int::I32,
        },
        line,
        col,
    )
}

// ---- Rejections from Rust source ------------------------------------------

#[test]
fn unary_operators_need_their_operand_types() {
    rejects(
        &in_main("    let x: u32 = 1u32;\n    let y: u32 = -x;"),
        "R-CORE-TYPE",
        5,
        18,
        "expected a signed integer, found u32",
    );
    // `!` on something that is not a bool is the bitwise complement.
    rejects(
        &in_main("    let s: String = String::from(\"a\");\n    let y: String = !s;"),
        "R-CORE-TYPE",
        5,
        21,
        "expected an integer, found String",
    );
}

#[test]
fn casts_take_integers_and_as_takes_bools_and_enums() {
    rejects(
        &in_main("    let s: String = String::from(\"a\");\n    let y: i32 = s as i32;"),
        "R-CORE-TYPE",
        5,
        18,
        "expected an integer (or bool or enum for `as`), found String",
    );
    // A checked narrowing takes an integer only.
    rejects(
        &in_main("    let b: bool = true;\n    let y: u8 = u8::try_from(b).unwrap();"),
        "R-CORE-TYPE",
        5,
        17,
        "expected an integer (or bool or enum for `as`), found bool",
    );
}

#[test]
fn unknown_function() {
    rejects(
        &in_main("    let y: i32 = g(1);"),
        "R-CORE-NAME",
        4,
        18,
        "unknown function `g`",
    );
}

#[test]
fn print_takes_a_shared_reference_to_a_printable_value() {
    rejects(
        &in_main("    let x: i32 = 1;\n    cb::println(x);"),
        "R-CORE-TYPE",
        5,
        17,
        "expected a reference to an integer, bool or String, or a &str, found i32",
    );
    rejects(
        &in_main("    let mut x: i32 = 1;\n    cb::println(&mut x);"),
        "R-CORE-TYPE",
        5,
        17,
        "print takes a shared reference",
    );
    rejects(
        &in_main(
            "    let o: Option<String> = None;\n    let s: Option<String> = o.clone();\n    cb::println(&s);",
        ),
        "R-CORE-TYPE",
        6,
        17,
        "expected a reference to an integer, bool or String, or a &str, found &Option<String>",
    );
}

#[test]
fn places_need_the_right_shape() {
    rejects(
        &in_main("    let x: i32 = 1;\n    let y: i32 = *x;"),
        "R-CORE-TYPE",
        5,
        18,
        "expected a reference, found i32",
    );
    rejects(
        &in_main("    let x: i32 = 1;\n    let y: i32 = x.f;"),
        "R-CORE-TYPE",
        5,
        18,
        "expected a struct, found i32",
    );
    rejects(
        &in_main("    let r: Vec<i32> = vec![1];\n    let x: i32 = 1;\n    let y: i32 = x[0];"),
        "R-CORE-TYPE",
        6,
        18,
        "expected an array, vector or slice, found i32",
    );
    // Through a reference only an array or vector can be indexed.
    rejects(
        &prog(
            "fn f(r: &Vec<i32>, q: &i32) -> i32 {\n    let a: i32 = r[0];\n    let b: i32 = q[0];\n    a\n}\nfn cxx_main() -> i32 {\n    0\n}",
        ),
        "R-CORE-TYPE",
        5,
        18,
        "expected an array, vector or slice, found &i32",
    );
    // `b.x` on a `Box` that does not hold a struct.
    rejects(
        &in_main("    let b: Box<i32> = Box::new(1);\n    let x: i32 = b.x;"),
        "R-CORE-TYPE",
        5,
        18,
        "expected a struct, found i32",
    );
}

#[test]
fn subslices_are_of_slices_and_keep_mutability() {
    rejects(
        &in_main("    let a: [i32; 3] = [1, 2, 3];\n    let s: &[i32] = &a[1..];"),
        "R-CORE-TYPE",
        5,
        21,
        "expected a slice, found [i32; 3]",
    );
    rejects(
        &prog(
            "fn f(s: &[i32]) {\n    g(&mut s[1..]);\n}\nfn g(s: &mut [i32]) {}\nfn cxx_main() -> i32 {\n    0\n}",
        ),
        "R-CORE-MUT",
        4,
        7,
        "a mutable subslice of a shared slice",
    );
}

#[test]
fn clone_needs_a_clonable_type() {
    rejects(
        &in_main("    let b: Box<i32> = Box::new(1);\n    let c: Box<i32> = b.clone();"),
        "R-CORE-CLONE",
        5,
        23,
        "Box<i32> cannot be cloned on both sides",
    );
    // An unbounded type parameter is neither `Copy` nor `Clone`.
    rejects(
        &prog("fn f<T>(a: T) {\n    let b: T = a.clone();\n}\nfn cxx_main() -> i32 {\n    0\n}"),
        "R-CORE-CLONE",
        4,
        16,
        "T cannot be cloned on both sides",
    );
    // An unknown type is not clonable either (and is reported as unknown).
    rejects(
        &prog("fn f(a: Q) {\n    let b: Q = a.clone();\n}\nfn cxx_main() -> i32 {\n    0\n}"),
        "R-CORE-CLONE",
        4,
        16,
        "Q cannot be cloned on both sides",
    );
}

#[test]
fn a_struct_that_holds_itself_through_a_vec_is_rejected_and_not_clonable() {
    // The order rule rejects the type; asking whether it is clonable must
    // still terminate.
    let src = prog(
        "#[derive(Clone, Debug)]\nstruct S {\n    v: Vec<S>,\n}\nfn cxx_main() -> i32 {\n    let s: S = S { v: vec![] };\n    let t: S = s.clone();\n    0\n}",
    );
    rejects(
        &src,
        "R-CORE-TYPE-ORDER",
        4,
        8,
        "`S` holds `S` by value, which must be defined before it",
    );
    rejects(
        &src,
        "R-CORE-CLONE",
        9,
        16,
        "S cannot be cloned on both sides",
    );
}

#[test]
fn struct_literals() {
    let src = items_main(
        "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n    y: i32,\n}",
        "    let p: P = P { y: 1, x: 2 };\n    let q: P = P { x: true, y: 2 };\n    let r: Q = Q { x: 1 };",
    );
    rejects(
        &src,
        "R-CORE-TYPE",
        9,
        16,
        "`P` literal must list the fields x, y in declaration order",
    );
    rejects(&src, "R-CORE-TYPE", 10, 23, "expected i32, found bool");
    rejects(&src, "R-CORE-NAME", 11, 16, "unknown struct `Q`");
    // An enum is not a struct.
    rejects(
        &items_main(
            "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(i32)]\nenum E {\n    A = 0,\n}",
            "    let e: E = E {};",
        ),
        "R-CORE-NAME",
        9,
        16,
        "unknown struct `E`",
    );
}

#[test]
fn repeats_need_copy_or_clone_elements_and_a_known_length() {
    rejects(
        &in_main("    let s: String = String::from(\"a\");\n    let a: [String; 2] = [s; 2];"),
        "R-CORE-TYPE",
        5,
        26,
        "`[x; N]` needs a `Copy` element",
    );
    rejects(
        &in_main("    let a: [i32; N] = [0; N];"),
        "R-CORE-NAME",
        4,
        23,
        "unknown array length constant",
    );
    rejects(
        &in_main("    let b: Box<i32> = Box::new(1);\n    let v: Vec<Box<i32>> = vec![b; 2];"),
        "R-CORE-TYPE",
        5,
        28,
        "`vec![x; n]` needs a clonable element",
    );
}

#[test]
fn an_array_length_constant_must_be_a_usize() {
    // `N` has no `usize` value, so `[i32; N]` is not `[i32; 3]`.
    let src = items_main("const N: i32 = 3;", "    let a: [i32; N] = [1, 2, 3];");
    rejects(
        &src,
        "R-CORE-TYPE-WF",
        5,
        5,
        "an array length is a literal or a `usize` constant with a literal value",
    );
    rejects(
        &src,
        "R-CORE-TYPE",
        5,
        23,
        "expected [i32; N], found [i32; 3]",
    );
}

#[test]
fn unknown_enum_variant() {
    rejects(
        &items_main(
            "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(i32)]\nenum E {\n    A = 0,\n}",
            "    let e: E = E::Z;",
        ),
        "R-CORE-NAME",
        9,
        16,
        "`E` has no variant `Z`",
    );
}

#[test]
fn unknown_sum_variant() {
    rejects(
        &items_main(
            "#[derive(Clone, Copy, Debug)]\nstruct A {\n    x: i32,\n}\n#[derive(Clone, Copy, Debug)]\nenum S {\n    A(A),\n}",
            "    let u: S = S::Z(A { x: 1 });",
        ),
        "R-CORE-NAME",
        12,
        16,
        "`S` has no variant `Z`",
    );
}

#[test]
fn conditional_branches_have_one_type() {
    rejects(
        &in_main("    let c: bool = true;\n    let x: i32 = if c { 1 } else { true };"),
        "R-CORE-TYPE",
        5,
        36,
        "branches have types i32 and bool",
    );
    rejects(
        &items_main(
            "fn g() {}",
            "    let c: bool = true;\n    let x: i32 = if c { g() } else { 1 };",
        ),
        "R-CORE-TYPE",
        6,
        38,
        "branches have types () and i32",
    );
}

const P_WITH_METHODS: &str = "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}\nimpl P {\n    fn make() -> P {\n        P { x: 1 }\n    }\n    fn get(&self) -> i32 {\n        self.x\n    }\n}";

#[test]
fn methods_and_associated_functions_are_not_interchangeable() {
    rejects(
        &items_main(
            P_WITH_METHODS,
            "    let p: P = P::make();\n    let c: P = p.make();",
        ),
        "R-CORE-CALL",
        17,
        16,
        "`P::make` is an associated function",
    );
    rejects(
        &items_main(
            P_WITH_METHODS,
            "    let p: P = P::make();\n    let d: P = P::nothing();",
        ),
        "R-CORE-NAME",
        17,
        16,
        "`P` has no function `nothing`",
    );
    rejects(
        &items_main(
            P_WITH_METHODS,
            "    let p: P = P::make();\n    let e: i32 = P::get(&p);",
        ),
        "R-CORE-CALL",
        17,
        18,
        "`P::get` is a method",
    );
}

#[test]
fn operators_need_their_operand_types() {
    let src = in_main(
        "    let x: i32 = true + false;\n    let y: bool = true & false;\n    let z: i32 = 1 << true;\n    let w: i32 = true << 1;\n    let u: bool = 1 && 2;",
    );
    rejects(
        &src,
        "R-CORE-TYPE",
        4,
        18,
        "expected an integer, found bool",
    );
    rejects(
        &src,
        "R-CORE-TYPE",
        5,
        19,
        "expected an integer, found bool",
    );
    rejects(
        &src,
        "R-CORE-TYPE",
        6,
        23,
        "expected an integer, found bool",
    );
    rejects(
        &src,
        "R-CORE-TYPE",
        7,
        18,
        "expected an integer, found bool",
    );
    rejects(&src, "R-CORE-TYPE", 8, 19, "expected bool, found i32");
}

#[test]
fn operand_type_messages_spell_the_types() {
    rejects(
        &in_main("    let x: i32 = \"a\" + 1;"),
        "R-CORE-TYPE",
        4,
        18,
        "operands of `+` have types &str and i32",
    );
    rejects(
        &in_main("    let f = |x: i32| -> i32 { x };\n    let y: i32 = f + 1;"),
        "R-CORE-TYPE",
        5,
        18,
        "operands of `+` have types a closure and i32",
    );
    rejects(
        &in_main("    let v: Vec<i32> = vec![1];\n    let y: i32 = v + 1;"),
        "R-CORE-TYPE",
        5,
        18,
        "operands of `+` have types Vec<i32> and i32",
    );
}

#[test]
fn equality_is_for_integers_bools_enums_and_strings() {
    rejects(
        &items_main(
            "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}",
            "    let p: P = P { x: 1 };\n    let q: P = P { x: 1 };\n    let b: bool = p == q;",
        ),
        "R-CORE-TYPE",
        10,
        19,
        "expected an integer, bool, enum, &str or String, found P",
    );
    rejects(
        &in_main("    let z: Option<i32> = Some(1);\n    let w: bool = z == z;"),
        "R-CORE-TYPE",
        5,
        19,
        "expected an integer, bool, enum, &str or String, found Option<i32>",
    );
    // A `Copy` type parameter has no `==`; a `cb::Integer` one does.
    rejects(
        &prog(
            "fn f<T: Copy>(a: T, b: T) -> bool {\n    a == b\n}\nfn cxx_main() -> i32 {\n    0\n}",
        ),
        "R-CORE-TYPE",
        4,
        5,
        "expected an integer, bool, enum, &str or String, found T",
    );
    parse_ok(&prog(
        "fn f<T: cb::Integer>(a: T, b: T) -> bool {\n    a == b\n}\nfn cxx_main() -> i32 {\n    0\n}",
    ));
}

#[test]
fn generic_arguments_must_unify() {
    // `T` is bound to `i32` by `Ok` and cannot also be `u8`.
    rejects(
        &prog(
            "fn k<T: Copy>(x: Result<T, T>) {}\nfn cxx_main() -> i32 {\n    let r: Result<i32, u8> = Ok(1);\n    k(r);\n    0\n}",
        ),
        "R-CORE-TYPE",
        6,
        7,
        "expected Result<T, T>, found Result<i32, u8>",
    );
    // A type parameter is never a reference.
    rejects(
        &items_main(
            "fn r<T: Copy>(a: T, b: T) -> i32 {\n    1\n}",
            "    let y: i32 = 1;\n    let z: i32 = r(&y, &y);",
        ),
        "R-CORE-TYPE",
        8,
        20,
        "expected T, found &i32",
    );
    // Once inferred, `T` is substituted in the later parameters.
    rejects(
        &items_main(
            "fn m<T: cb::Integer>(a: T, b: T) -> T {\n    a\n}",
            "    let x: i32 = m(1, 2u8);",
        ),
        "R-CORE-TYPE",
        7,
        23,
        "expected i32, found u8",
    );
    rejects(
        &items_main(
            "fn n<T: cb::Integer>(a: i32) -> i32 {\n    a\n}",
            "    let k: i32 = n(1);",
        ),
        "R-CORE-GENERIC",
        7,
        18,
        "type parameter `T` of `n` is not inferred from the arguments",
    );
}

#[test]
fn a_mutable_borrow_is_not_passed_where_a_shared_one_is_expected() {
    rejects(
        &items_main(
            "fn g(a: &i32) {}",
            "    let mut x: i32 = 1;\n    g(&mut x);",
        ),
        "R-CORE-TYPE",
        6,
        7,
        "expected &i32, found a borrow `&mut`",
    );
    rejects(
        &items_main("fn g(s: &[i32]) {}", "    let x: i32 = 1;\n    g(&x);"),
        "R-CORE-TYPE",
        6,
        7,
        "expected &[i32], found &i32",
    );
}

#[test]
fn built_in_methods_check_their_receivers() {
    rejects(
        &in_main("    let mut x: i32 = 1;\n    let a: i32 = x.wrapping_add();"),
        "R-CORE-CALL",
        5,
        18,
        "WrappingAdd takes 1 argument(s), 0 given",
    );
    let src = in_main(
        "    let mut x: i32 = 1;\n    let b: bool = true;\n    let c: bool = b.wrapping_add(true);\n    let d: bool = b.wrapping_neg();\n    let e: usize = x.len();\n    x.push(1);\n    x.clear();\n    let f: bool = x.is_some();\n    let g: bool = x.is_ok();\n    let h: i32 = x.unwrap();\n    let i: i32 = x.unwrap_err();\n    x.push_str(\"a\");\n    let j: &str = x.as_str();",
    );
    let t = "R-CORE-TYPE";
    rejects(&src, t, 6, 19, "expected an integer, found bool");
    rejects(&src, t, 7, 19, "expected an integer, found bool");
    rejects(
        &src,
        t,
        8,
        20,
        "expected an array, vector, slice or string, found i32",
    );
    rejects(&src, t, 9, 5, "expected a Vec, found i32");
    rejects(&src, t, 10, 5, "expected a Vec or String, found i32");
    rejects(&src, t, 11, 19, "expected an Option, found i32");
    rejects(&src, t, 12, 19, "expected a Result, found i32");
    rejects(&src, t, 13, 18, "expected an Option, found i32");
    rejects(&src, t, 14, 18, "expected a Result, found i32");
    rejects(&src, t, 15, 5, "expected a String, found i32");
    rejects(&src, t, 16, 19, "expected a String, found i32");
    rejects(
        &in_main("    let mut x: i32 = 1;\n    x.pop().unwrap();"),
        t,
        5,
        5,
        "expected a Vec, found i32",
    );
}

#[test]
fn results_unwrap_only_copy_types() {
    let src = in_main(
        "    let r: Result<i32, String> = Ok(1);\n    let a: i32 = r.unwrap();\n    let q: Result<String, i32> = Err(1);\n    let b: i32 = q.unwrap_err();",
    );
    rejects(
        &src,
        "R-CORE-UNWRAP",
        5,
        18,
        "`unwrap` of a Result whose error type is not `Copy`",
    );
    rejects(
        &src,
        "R-CORE-UNWRAP",
        7,
        18,
        "`unwrap_err` of a Result whose types are not `Copy`",
    );
}

#[test]
fn push_str_takes_a_shared_str() {
    let src = in_main(
        "    let mut s: String = String::from(\"a\");\n    let x: i32 = 1;\n    s.push_str(&x);\n    let mut t: String = String::from(\"b\");\n    s.push_str(&mut t);",
    );
    rejects(&src, "R-CORE-TYPE", 6, 16, "expected &str, found &i32");
    rejects(&src, "R-CORE-TYPE", 8, 16, "push_str takes a shared borrow");
}

#[test]
fn a_value_moved_and_used_in_one_statement() {
    rejects(
        &prog(
            "fn h(a: String, n: usize) {}\nfn cxx_main() -> i32 {\n    let s: String = String::from(\"a\");\n    h(s, s.len());\n    0\n}",
        ),
        "R-CORE-USE-AFTER-MOVE",
        6,
        7,
        "`s` is moved and used again in the same statement",
    );
}

// ---- Trees only a hand-built (or C++-imported) program has --------------

const LET_X: &str = "    let x: i32 = 1;\n    let y: i32 = 2;";

#[test]
fn builtins_with_the_wrong_arity() {
    let src = in_main(LET_X);
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::Builtin {
                f: Builtin::Abort,
                args: vec![i32lit(1, 50, 9)],
            },
            50,
            3,
        ),
    );
    assert_has(&fs, "R-CORE-CALL", 50, 3, "cb::abort takes no arguments");
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::Builtin {
                f: Builtin::Println,
                args: vec![],
            },
            51,
            3,
        ),
    );
    assert_has(&fs, "R-CORE-CALL", 51, 3, "print takes one argument");
}

#[test]
fn a_method_called_as_a_function() {
    let src = items_main("fn f(a: i32) -> i32 {\n    a\n}", LET_X);
    let mut p = parse_ok(&src);
    p.fns.iter_mut().find(|f| f.name == "f").unwrap().receiver = Some(Receiver::Ref);
    let StmtKind::Let { init, .. } = &mut p
        .fns
        .iter_mut()
        .find(|f| f.name == "main")
        .unwrap()
        .body
        .stmts[1]
        .kind
    else {
        panic!("not a let");
    };
    *init = at(
        ExprKind::Call {
            func: "f".into(),
            args: vec![i32lit(1, 52, 7)],
        },
        52,
        5,
    );
    assert_has(
        &check::check(&p, FILE),
        "R-CORE-CALL",
        52,
        5,
        "`f` is a method",
    );
}

#[test]
fn moves_of_copy_values_and_views() {
    let fs = patched(
        &in_main(LET_X),
        "main",
        1,
        at(ExprKind::Move(Box::new(var("x", 53, 9))), 53, 4),
    );
    assert_has(&fs, "R-CORE-MOVE", 53, 4, "a move of a `Copy` value (i32)");
    let fs = patched(
        &in_main("    let s: &str = \"a\";\n    let t: &str = \"b\";"),
        "main",
        1,
        at(ExprKind::Move(Box::new(var("s", 54, 9))), 54, 4),
    );
    assert_has(&fs, "R-CORE-MOVE", 54, 4, "a move of a `Copy` value (&str)");
}

#[test]
fn a_mutable_reference_is_not_clonable() {
    // The importer writes `r.clone()` as `Clone(Deref(r))`; the reference
    // itself cannot be cloned.
    let src = prog(
        "fn f(r: &mut Vec<i32>) {\n    let w: Vec<i32> = r.clone();\n}\nfn cxx_main() -> i32 {\n    0\n}",
    );
    let fs = patched(
        &src,
        "f",
        0,
        at(ExprKind::Clone(Box::new(var("r", 55, 5))), 55, 5),
    );
    assert_has(
        &fs,
        "R-CORE-CLONE",
        55,
        5,
        "&mut Vec<i32> cannot be cloned on both sides",
    );
}

#[test]
fn malformed_literals() {
    let src = in_main(LET_X);
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::ArrayLit {
                elem: Ty::Int(Int::I32),
                elems: vec![],
            },
            56,
            3,
        ),
    );
    assert_has(&fs, "R-CORE-TYPE", 56, 3, "an array literal is never empty");
    let fs = patched(
        &src,
        "main",
        1,
        at(ExprKind::None_(Ty::Int(Int::I32)), 57, 3),
    );
    assert_has(&fs, "R-CORE-TYPE", 57, 3, "`None` records an Option type");
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::Ok_ {
                ty: Ty::Int(Int::I32),
                e: Box::new(i32lit(1, 58, 6)),
            },
            58,
            3,
        ),
    );
    assert_has(&fs, "R-CORE-TYPE", 58, 3, "`Ok` records a Result type");
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::SumLit {
                sum: "Q".into(),
                variant: "A".into(),
                e: Box::new(i32lit(1, 59, 9)),
            },
            59,
            3,
        ),
    );
    assert_has(&fs, "R-CORE-NAME", 59, 3, "unknown sum type `Q`");
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::Variant {
                enum_name: "Q".into(),
                variant: "A".into(),
            },
            60,
            3,
        ),
    );
    assert_has(&fs, "R-CORE-NAME", 60, 3, "unknown enum `Q`");
}

#[test]
fn calls_of_things_that_are_not_closures_or_methods() {
    let src = in_main(LET_X);
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::CallLocal {
                func: "x".into(),
                args: vec![],
            },
            61,
            3,
        ),
    );
    assert_has(&fs, "R-CORE-NAME", 61, 3, "`x` is not a closure");
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::MethodCall {
                recv: Box::new(var("x", 62, 3)),
                method: "get".into(),
                args: vec![],
            },
            62,
            4,
        ),
    );
    assert_has(&fs, "R-CORE-TYPE", 62, 3, "expected a struct, found i32");
    let src = items_main(
        P_WITH_METHODS,
        "    let p: P = P::make();\n    let y: i32 = 2;",
    );
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::MethodCall {
                recv: Box::new(var("p", 63, 3)),
                method: "nothing".into(),
                args: vec![],
            },
            63,
            4,
        ),
    );
    assert_has(&fs, "R-CORE-NAME", 63, 4, "`P` has no method `nothing`");
}

#[test]
fn an_enum_has_no_associated_functions() {
    let src = items_main(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(i32)]\nenum E {\n    A = 0,\n}",
        LET_X,
    );
    let fs = patched(
        &src,
        "main",
        1,
        at(
            ExprKind::AssocCall {
                ty: "E".into(),
                func: "make".into(),
                args: vec![],
            },
            64,
            3,
        ),
    );
    assert_has(&fs, "R-CORE-NAME", 64, 3, "`E` has no function `make`");
}

/// `fn f(b: Box<P>) -> i32 { let v: i32 = b.x; v }` with `b` retyped.
fn unbox_with_param(ty: Ty) -> Vec<Finding> {
    let src = prog(
        "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}\nfn f(b: Box<P>) -> i32 {\n    let v: i32 = b.x;\n    v\n}\nfn cxx_main() -> i32 {\n    0\n}",
    );
    let mut p = parse_ok(&src);
    let f = p.fns.iter_mut().find(|f| f.name == "f").unwrap();
    f.params[0].ty = ty;
    let StmtKind::Let { init, .. } = &mut f.body.stmts[0].kind else {
        panic!("not a let");
    };
    let ExprKind::Field { e, .. } = &mut init.kind else {
        panic!("not a field: {init:?}");
    };
    assert!(matches!(e.kind, ExprKind::Unbox(_)), "{e:?}");
    e.pos = Pos::new(65, 18);
    check::check(&p, FILE)
}

#[test]
fn unbox_through_a_reference_and_of_a_non_box() {
    // The C++ importer writes `r->x` on `const std::unique_ptr<P>& r` as
    // `Unbox(r)` with `r` a reference to a Box.
    let boxed = Ty::Boxed(Box::new(Ty::Named("P".into())));
    let fs = unbox_with_param(Ty::Ref {
        inner: Box::new(boxed),
        mutable: false,
    });
    assert_eq!(fs, vec![], "{}", show(&fs));
    let fs = unbox_with_param(Ty::Named("P".into()));
    assert_has(&fs, "R-CORE-TYPE", 65, 18, "expected a Box, found P");
    let fs = unbox_with_param(Ty::Ref {
        inner: Box::new(Ty::Named("P".into())),
        mutable: false,
    });
    assert_has(&fs, "R-CORE-TYPE", 65, 18, "expected a Box, found &P");
}

// ---- The typing environment's answers --------------------------------------

#[test]
fn clonability_and_copy_through_containers() {
    let src = items_main(
        "#[derive(Clone, Copy, Debug)]\nstruct A {\n    x: i32,\n}\n#[derive(Clone, Debug)]\nstruct B {\n    s: String,\n}\n#[derive(Clone, Debug)]\nenum S {\n    A(A),\n    B(B),\n}\n#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(i32)]\nenum E {\n    X = 0,\n}\nfn g<T: Copy>(a: Option<T>, b: [T; 2], c: Result<T, T>) -> i32 {\n    let a2: Option<T> = a;\n    let b2: [T; 2] = b;\n    let c2: Result<T, T> = c;\n    let a3: Option<T> = a;\n    1\n}",
        "    let s: S = S::B(B { s: String::from(\"a\") });\n    let t: S = s.clone();\n    let v: Vec<E> = vec![E::X];\n    let w: Vec<E> = v.clone();\n    let r: Result<String, i32> = Ok(String::from(\"b\"));\n    let q: Result<String, i32> = r.clone();",
    );
    let p = parse_ok(&src);
    assert_eq!(check::check(&p, FILE), vec![]);
    let env = Env::new(&p);
    let named = |n: &str| Ty::Named(n.into());
    assert!(env.is_clone(&named("S")));
    assert!(!env.is_copy(&named("S")));
    assert!(env.is_clone(&Ty::Vec(Box::new(named("E")))));
    assert!(!env.is_clone(&named("Nope")));
    assert!(!env.is_clone(&Ty::Slice {
        elem: Box::new(Ty::Int(Int::I32)),
        mutable: true
    }));
    assert!(!env.has_drop(&named("S")));
    let r = Ty::Result(Box::new(Ty::String), Box::new(Ty::Int(Int::I32)));
    assert!(env.is_clone(&r) && !env.is_copy(&r));
    roundtrips_and_runs("clonability", &p, "");
}

#[test]
fn generic_parameters_unify_through_every_type_constructor() {
    let src = prog(
        "fn a<T: Copy>(x: &T) -> T {\n    *x\n}\n\
         fn b<T: Copy>(x: &[T]) -> T {\n    x[0]\n}\n\
         fn c<T: Copy>(x: Option<T>) -> T {\n    x.unwrap()\n}\n\
         fn d<T: Copy>(x: Vec<T>) -> usize {\n    x.len()\n}\n\
         fn e<T: Copy>(x: Box<T>) -> T {\n    *x\n}\n\
         fn f<T: Copy>(x: [T; 3]) -> T {\n    x[0]\n}\n\
         fn g<T: Copy>(x: Result<T, i32>) -> T {\n    x.unwrap()\n}\n\
         fn h(s: &[i32]) -> i32 {\n    b(s)\n}\n\
         fn s2<T: Copy>(x: &[T], y: &[T]) -> T {\n    y[0]\n}\n\
         fn r2<T: Copy>(x: &T, y: &T) -> T {\n    *y\n}\n\
         fn ar<T: Copy>(x: [T; 2], y: [T; 2]) -> [T; 2] {\n    y\n}\n\
         fn bx<T: Copy>(x: Box<T>, y: Box<T>) -> T {\n    *y\n}\n\
         fn sl(x: &[u8]) -> u8 {\n    s2(x, x)\n}\n\
         fn cxx_main() -> i32 {\n\
         \x20   let i: i32 = 1;\n\
         \x20   let p: i32 = a(&i);\n\
         \x20   let arr: [i32; 3] = [1, 2, 3];\n\
         \x20   let q: i32 = h(&arr);\n\
         \x20   let o: Option<i32> = Some(1);\n\
         \x20   let r: i32 = c(o);\n\
         \x20   let vv: Vec<i32> = vec![1, 2];\n\
         \x20   let n: usize = d(vv);\n\
         \x20   let bb: Box<i32> = Box::new(1);\n\
         \x20   let t: i32 = e(bb);\n\
         \x20   let u: i32 = f(arr);\n\
         \x20   let rr: Result<i32, i32> = Ok(1);\n\
         \x20   let v: i32 = g(rr);\n\
         \x20   let j64: i64 = 7i64;\n\
         \x20   let j: i64 = r2(&j64, &j64);\n\
         \x20   let a2: [u16; 2] = [1u16, 2u16];\n\
         \x20   let c2: [u16; 2] = ar(a2, a2);\n\
         \x20   let b1: Box<i32> = Box::new(3);\n\
         \x20   let b2: Box<i32> = Box::new(4);\n\
         \x20   let k4: i32 = bx(b1, b2);\n\
         \x20   let e2: [u8; 2] = [5u8, 6u8];\n\
         \x20   let k: u8 = sl(&e2);\n\
         \x20   cb::println(&n);\n\
         \x20   cb::println(&j);\n\
         \x20   cb::println(&c2[1]);\n\
         \x20   cb::println(&k4);\n\
         \x20   cb::println(&k);\n\
         \x20   p + q + r + t + u + v\n\
         }",
    );
    let p = parse_ok(&src);
    assert_eq!(check::check(&p, FILE), vec![]);
    roundtrips_and_runs("generics_unify", &p, "2\n7\n2\n4\n5\n");
}

// ---- Round trip and rustc ----------------------------------------------------

/// `p` prints to Rust that parses back to `p`, and that rustc builds into a
/// program printing `stdout` and exiting with `cxx_main`'s value (checked
/// only for being a clean exit).
fn roundtrips_and_runs(name: &str, p: &Program, stdout: &str) {
    let text = rust_print::print(p);
    let back = rust_parse::parse(&text, FILE).unwrap_or_else(|fs| panic!("{}{text}", show(&fs)));
    assert_eq!(&back, p, "\n{text}");
    assert_eq!(rust_print::print(&back), text);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("rust_cov_types_{name}"));
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(dir.join("main.rs"), &text).expect("write main.rs");
    std::fs::write(dir.join("cb.rs"), RUST_RUNTIME).expect("write cb.rs");
    let exe = dir.join("prog");
    let out = Command::new("rustc")
        .args([
            "--edition",
            "2021",
            "--crate-type",
            "bin",
            "-C",
            "panic=abort",
            "-o",
        ])
        .arg(&exe)
        .arg(dir.join("main.rs"))
        .output()
        .expect("rustc runs (it is in the nix dev shell)");
    assert!(
        out.status.success(),
        "{name}: rustc failed:\n{}\n{text}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe).output().expect("program runs");
    assert!(run.status.code().is_some(), "{name}: killed");
    assert_eq!(String::from_utf8_lossy(&run.stdout), stdout, "{name}");
}
