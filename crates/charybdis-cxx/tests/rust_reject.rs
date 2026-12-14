//! Negative tests for the Rust importer and the core checker: for every
//! rule id in `rust_parse::RULES` and `check::RULES`, a small program that
//! breaks exactly that rule, with the exact `line:col` of the finding.
//!
//! Sources are built from the fixed prelude (lines 1-2) so line numbers are
//! predictable: [`prog`] puts its items on line 3, [`in_main`] opens
//! `fn cxx_main() -> i32 {` on line 3 and puts its body on line 4. Columns
//! are 1-based (the column of the first character of the offending node).
//!
//! Rules that cannot be reached from Rust source (the importer never builds
//! the offending tree) are tested on a core tree: a valid program is parsed
//! and the offending node is put in by hand with an explicit `Pos`.

use charybdis_cxx::check;
use charybdis_cxx::core::{Expr, ExprKind, Int, Pos, Program, StmtKind, UnOp};
use charybdis_cxx::rust_parse;
use charybdis_cxx::Finding;

const FILE: &str = "reject.rs";
const PRELUDE: &str = "#![allow(arithmetic_overflow, unconditional_panic)]\nmod cb;\n";
const MAIN: &str = "fn main() { std::process::exit(cxx_main()); }\n";

/// The prelude, `items` from line 3, then the fixed `fn main`.
fn prog(items: &str) -> String {
    format!("{PRELUDE}{items}\n{MAIN}")
}

/// A program whose `cxx_main` (line 3) has `body` from line 4, then `0`.
fn in_main(body: &str) -> String {
    prog(&format!("fn cxx_main() -> i32 {{\n{body}\n    0\n}}"))
}

/// `items` from line 3 followed by a trivial `cxx_main`.
fn with_items(items: &str) -> String {
    prog(&format!("{items}\nfn cxx_main() -> i32 {{\n    0\n}}"))
}

fn numbered(src: &str) -> String {
    src.lines()
        .enumerate()
        .map(|(i, l)| format!("{:>3} | {l}\n", i + 1))
        .collect()
}

fn show(fs: &[Finding]) -> String {
    fs.iter()
        .map(|f| format!("  {}:{}: [{}] {}\n", f.loc.1, f.loc.2, f.rule, f.message))
        .collect()
}

fn has(fs: &[Finding], rule: &str, line: u32, col: u32) -> bool {
    fs.iter()
        .any(|f| f.rule == rule && f.loc == (FILE.to_string(), line, col))
}

/// `src` is rejected with a finding `rule` at `line:col`.
#[track_caller]
fn rejects(src: &str, rule: &str, line: u32, col: u32) {
    match rust_parse::parse(src, FILE) {
        Ok(_) => panic!(
            "accepted; expected [{rule}] at {line}:{col}\n{}",
            numbered(src)
        ),
        Err(fs) => assert!(
            has(&fs, rule, line, col),
            "expected [{rule}] at {line}:{col}, got:\n{}{}",
            show(&fs),
            numbered(src)
        ),
    }
}

/// The checker reports `rule` at `line:col` on `p`.
#[track_caller]
fn check_rejects(p: &Program, rule: &str, line: u32, col: u32) {
    let fs = check::check(p, FILE);
    assert!(
        has(&fs, rule, line, col),
        "expected [{rule}] at {line}:{col}, got:\n{}",
        show(&fs)
    );
}

/// Parses a program that must be valid.
#[track_caller]
fn parse_ok(src: &str) -> Program {
    match rust_parse::parse(src, FILE) {
        Ok(p) => p,
        Err(fs) => panic!("rejected:\n{}{}", show(&fs), numbered(src)),
    }
}

/// The statements of the program's `main`.
fn main_stmts(p: &mut Program) -> &mut Vec<charybdis_cxx::core::Stmt> {
    &mut p
        .fns
        .iter_mut()
        .find(|f| f.name == "main")
        .expect("main")
        .body
        .stmts
}

/// Every rule id the tests below cover; `every_rule_has_a_test` fails when a
/// rule is added to either table without a test.
const COVERED: &[&str] = &[
    "R-RS-SYNTAX",
    "R-RS-PRELUDE",
    "R-RS-UNSAFE",
    "R-RS-MACRO",
    "R-RS-ITEM",
    "R-RS-FN",
    "R-RS-ATTR",
    "R-RS-DERIVE",
    "R-RS-TYPE",
    "R-RS-GENERIC",
    "R-RS-LITERAL",
    "R-RS-EXPR",
    "R-RS-PATTERN",
    "R-RS-FOR",
    "R-RS-LABEL",
    "R-RS-COMPOUND-ASSIGN",
    "R-RS-LET",
    "R-RS-MUT",
    "R-RS-INFER",
    "R-CORE-TYPE",
    "R-CORE-NAME",
    "R-CORE-CALL",
    "R-CORE-LITERAL",
    "R-CORE-STRING",
    "R-CORE-IDENT",
    "R-CORE-DUPLICATE",
    "R-CORE-SHADOW",
    "R-CORE-MAIN",
    "R-CORE-RETURN",
    "R-CORE-BREAK",
    "R-CORE-MATCH",
    "R-CORE-ALIAS",
    "R-CORE-ORDER",
    "R-CORE-VIEW-FIELD",
    "R-CORE-VIEW-RETURN",
    "R-CORE-VIEW-LOCAL",
    "R-CORE-FOR-MUT",
    "R-CORE-CLONE",
    "R-CORE-MOVE",
    "R-CORE-COPY",
    "R-CORE-UNWRAP",
    "R-CORE-USE-AFTER-MOVE",
    "R-CORE-MUT",
    "R-CORE-ASSIGN-VIEW",
    "R-CORE-BORROW",
    "R-CORE-DEREF",
    "R-CORE-EXPR-STMT",
    "R-CORE-TYPE-WF",
    "R-CORE-TYPE-ORDER",
    "R-CORE-WHILE-TRUE",
    "R-CORE-CONST",
    "R-CORE-SELF",
    "R-CORE-CTOR",
    "R-CORE-GENERIC",
    "R-CORE-CLOSURE",
    "R-CORE-DROP",
];

// ---- The tables ---------------------------------------------------------

#[test]
fn every_rule_has_a_test() {
    let mut seen = std::collections::BTreeSet::new();
    for (table, prefix) in [(rust_parse::RULES, "R-RS-"), (check::RULES, "R-CORE-")] {
        for (id, desc) in table {
            assert!(id.starts_with(prefix), "`{id}` is not prefixed {prefix}");
            assert!(!desc.is_empty(), "`{id}` has no description");
            assert!(seen.insert(*id), "`{id}` is listed twice");
            assert!(COVERED.contains(id), "`{id}` has no negative test");
        }
    }
    for id in COVERED {
        assert!(seen.contains(id), "`{id}` is covered but is not a rule");
    }
}

#[test]
fn valid_program_has_no_findings() {
    let src = prog(
        "fn f(a: i32) -> i32 {\n    a + 1\n}\n\
         fn cxx_main() -> i32 {\n    let x: i32 = f(2);\n    cb::println(&x);\n    0\n}",
    );
    let p = parse_ok(&src);
    assert_eq!(check::check(&p, FILE), vec![]);
}

// ---- R-RS-* -------------------------------------------------------------

#[test]
fn rs_syntax() {
    rejects(&in_main("    let x: i32 = ;"), "R-RS-SYNTAX", 4, 18);
}

#[test]
fn rs_prelude_wrong_allow() {
    let src = format!("#![allow(dead_code)]\nmod cb;\nfn cxx_main() -> i32 {{\n    0\n}}\n{MAIN}");
    rejects(&src, "R-RS-PRELUDE", 1, 1);
}

#[test]
fn rs_prelude_missing_mod() {
    // Nothing to point at: the start of the file is the helpful place.
    let src = format!(
        "#![allow(arithmetic_overflow, unconditional_panic)]\nfn cxx_main() -> i32 {{\n    0\n}}\n{MAIN}"
    );
    rejects(&src, "R-RS-PRELUDE", 1, 1);
}

#[test]
fn rs_prelude_wrong_main() {
    let src =
        format!("{PRELUDE}fn cxx_main() -> i32 {{\n    0\n}}\nfn main() {{\n    cxx_main();\n}}\n");
    rejects(&src, "R-RS-PRELUDE", 6, 4);
}

#[test]
fn rs_unsafe() {
    rejects(
        &in_main("    unsafe {\n        cb::abort();\n    }"),
        "R-RS-UNSAFE",
        4,
        5,
    );
}

#[test]
fn rs_macro() {
    rejects(&in_main("    println!(\"x\");"), "R-RS-MACRO", 4, 5);
}

#[test]
fn rs_item_use() {
    rejects(&with_items("use std::fmt;"), "R-RS-ITEM", 3, 1);
}

#[test]
fn rs_item_visibility() {
    rejects(&with_items("pub fn f() {}"), "R-RS-ITEM", 3, 1);
}

#[test]
fn rs_fn() {
    rejects(
        &with_items("const fn f() -> i32 {\n    1\n}"),
        "R-RS-FN",
        3,
        1,
    );
}

#[test]
fn rs_attr() {
    rejects(&with_items("#[inline]\nfn f() {}"), "R-RS-ATTR", 3, 1);
}

#[test]
fn rs_derive() {
    rejects(
        &with_items("struct P {\n    x: i32,\n}"),
        "R-RS-DERIVE",
        3,
        8,
    );
}

#[test]
fn rs_type() {
    rejects(&with_items("fn f(a: f64) {}"), "R-RS-TYPE", 3, 9);
}

#[test]
fn rs_generic() {
    rejects(&with_items("fn f<T: Clone>(a: T) {}"), "R-RS-GENERIC", 3, 9);
}

#[test]
fn rs_literal() {
    rejects(&in_main("    let x: i32 = 1.5;"), "R-RS-LITERAL", 4, 18);
}

#[test]
fn rs_expr() {
    rejects(&in_main("    let x: i32 = { 1 };"), "R-RS-EXPR", 4, 18);
}

#[test]
fn rs_pattern() {
    rejects(
        &in_main("    let x: i32 = 1;\n    match x {\n        _ => {}\n        1 => {}\n    }"),
        "R-RS-PATTERN",
        6,
        9,
    );
}

#[test]
fn rs_for() {
    rejects(&in_main("    for i in 0..=3 {}"), "R-RS-FOR", 4, 14);
}

#[test]
fn rs_label() {
    rejects(
        &in_main("    'a: loop {\n        break 'a;\n    }"),
        "R-RS-LABEL",
        4,
        5,
    );
}

#[test]
fn rs_compound_assign() {
    rejects(
        &in_main("    let mut x: i32 = 1;\n    x += 1;"),
        "R-RS-COMPOUND-ASSIGN",
        5,
        7,
    );
}

#[test]
fn rs_let() {
    rejects(&in_main("    let x = 1;"), "R-RS-LET", 4, 5);
}

#[test]
fn rs_mut_local() {
    rejects(
        &in_main("    let x: i32 = 1;\n    x = 2;"),
        "R-RS-MUT",
        4,
        9,
    );
}

#[test]
fn rs_mut_param() {
    // The finding belongs at the parameter, like a local's is at its name.
    rejects(
        &with_items("fn f(a: i32) {\n    a = 1;\n}"),
        "R-RS-MUT",
        3,
        6,
    );
}

#[test]
fn rs_infer() {
    rejects(&in_main("    cb::println(&None);"), "R-RS-INFER", 4, 18);
}

// ---- R-CORE-* from Rust source -------------------------------------------

#[test]
fn core_type() {
    rejects(&in_main("    let x: bool = 1;"), "R-CORE-TYPE", 4, 19);
}

#[test]
fn core_name() {
    rejects(&in_main("    cb::println(&y);"), "R-CORE-NAME", 4, 18);
}

#[test]
fn core_call() {
    let src = prog(
        "fn f(a: i32) -> i32 {\n    a\n}\n\
         fn cxx_main() -> i32 {\n    let x: i32 = f(1, 2);\n    x\n}",
    );
    rejects(&src, "R-CORE-CALL", 7, 18);
}

#[test]
fn core_literal_out_of_range() {
    rejects(&in_main("    let x: u8 = 300;"), "R-CORE-LITERAL", 4, 17);
}

#[test]
fn core_literal_negated() {
    // `-5` and `-(5)` are literals in the importer; build `-(5)` as a
    // negation by hand.
    let mut p = parse_ok(&in_main(
        "    let y: i32 = 1;\n    let x: i32 = -y;\n    cb::println(&x);",
    ));
    let StmtKind::Let { init, .. } = &mut main_stmts(&mut p)[1].kind else {
        panic!("not a let");
    };
    let ExprKind::Unary { op: UnOp::Neg, e } = &mut init.kind else {
        panic!("not a negation: {init:?}");
    };
    **e = Expr::at(
        ExprKind::Int {
            value: 5,
            ty: Int::I32,
        },
        Pos::new(40, 4),
    );
    init.pos = Pos::new(40, 3);
    check_rejects(&p, "R-CORE-LITERAL", 40, 3);
}

#[test]
fn core_string() {
    rejects(
        &in_main("    cb::print(\"caf\u{e9}\");"),
        "R-CORE-STRING",
        4,
        15,
    );
}

#[test]
fn core_ident() {
    rejects(&in_main("    let int: i32 = 1;"), "R-CORE-IDENT", 4, 5);
}

#[test]
fn core_duplicate() {
    rejects(
        &with_items("fn f() {}\nfn f() {}"),
        "R-CORE-DUPLICATE",
        4,
        4,
    );
}

#[test]
fn core_shadow() {
    rejects(
        &in_main("    let x: i32 = 1;\n    let x: i32 = 2;"),
        "R-CORE-SHADOW",
        5,
        5,
    );
}

#[test]
fn core_main_signature() {
    rejects(
        &prog("fn cxx_main() -> i64 {\n    0\n}"),
        "R-CORE-MAIN",
        3,
        4,
    );
}

#[test]
fn core_main_called() {
    rejects(
        &in_main("    let x: i32 = cxx_main();"),
        "R-CORE-MAIN",
        4,
        18,
    );
}

#[test]
fn core_return_missing() {
    rejects(
        &with_items("fn f(a: i32) -> i32 {\n    if a > 0 {\n        return 1;\n    }\n}"),
        "R-CORE-RETURN",
        3,
        4,
    );
}

#[test]
fn core_return_without_value() {
    rejects(
        &with_items("fn f() -> i32 {\n    return;\n}"),
        "R-CORE-RETURN",
        4,
        5,
    );
}

#[test]
fn core_break_outside_loop() {
    rejects(&in_main("    break;"), "R-CORE-BREAK", 4, 5);
}

#[test]
fn core_break_in_match() {
    rejects(
        &in_main(
            "    let x: i32 = 1;\n    loop {\n        match x {\n            _ => {\n                break;\n            }\n        }\n    }",
        ),
        "R-CORE-BREAK",
        8,
        17,
    );
}

#[test]
fn core_match() {
    rejects(
        &in_main("    let x: i32 = 1;\n    match x {\n        1 => {}\n    }"),
        "R-CORE-MATCH",
        5,
        5,
    );
}

#[test]
fn core_alias() {
    let src = prog(
        "fn g(a: &mut i32, b: &i32) {}\n\
         fn cxx_main() -> i32 {\n    let mut x: i32 = 1;\n    g(&mut x, &x);\n    0\n}",
    );
    rejects(&src, "R-CORE-ALIAS", 6, 15);
}

#[test]
fn core_order() {
    // `h` prints, so calling it has an effect; `a[0]` can abort.
    let src = prog(
        "fn h() -> i32 {\n    cb::print(\"h\");\n    1\n}\n\
         fn cxx_main() -> i32 {\n    let a: [i32; 2] = [1, 2];\n    let y: i32 = h() + a[0];\n    y\n}",
    );
    rejects(&src, "R-CORE-ORDER", 9, 24);
}

#[test]
fn core_view_field() {
    // Core fields carry no position: the struct's name is the location.
    rejects(
        &with_items("#[derive(Clone, Copy, Debug)]\nstruct P {\n    r: &i32,\n}"),
        "R-CORE-VIEW-FIELD",
        4,
        8,
    );
}

#[test]
fn core_view_return() {
    rejects(
        &with_items("fn f(a: &i32) -> &i32 {\n    a\n}"),
        "R-CORE-VIEW-RETURN",
        3,
        4,
    );
}

#[test]
fn core_view_local_reference() {
    rejects(
        &in_main("    let x: i32 = 1;\n    let r: &i32 = &x;"),
        "R-CORE-VIEW-LOCAL",
        5,
        5,
    );
}

#[test]
fn core_view_local_borrowed_slice() {
    rejects(
        &in_main("    let a: [i32; 2] = [1, 2];\n    let s: &[i32] = &a;"),
        "R-CORE-VIEW-LOCAL",
        5,
        21,
    );
}

#[test]
fn core_for_mut() {
    rejects(
        &in_main("    let mut v: Vec<i32> = vec![1];\n    for x in v.iter() {\n        v.push(1);\n    }"),
        "R-CORE-FOR-MUT",
        5,
        5,
    );
}

#[test]
fn core_clone() {
    rejects(
        &in_main("    let x: i32 = 1;\n    let y: i32 = x.clone();"),
        "R-CORE-CLONE",
        5,
        18,
    );
}

#[test]
fn core_move() {
    rejects(
        &in_main("    let v: Vec<String> = vec![String::from(\"a\")];\n    let s: String = v[0];"),
        "R-CORE-MOVE",
        5,
        21,
    );
}

#[test]
fn core_copy() {
    // The importer turns every non-`Copy` place used by value into a move;
    // take the move out by hand.
    let mut p = parse_ok(&in_main(
        "    let s: String = String::from(\"a\");\n    let t: String = s;\n    cb::println(&t);",
    ));
    let StmtKind::Let { init, .. } = &mut main_stmts(&mut p)[1].kind else {
        panic!("not a let");
    };
    let ExprKind::Move(x) = &init.kind else {
        panic!("not a move: {init:?}");
    };
    let mut x = (**x).clone();
    x.pos = Pos::new(41, 9);
    *init = x;
    check_rejects(&p, "R-CORE-COPY", 41, 9);
}

#[test]
fn core_unwrap() {
    rejects(
        &in_main("    let o: Option<String> = None;\n    let s: String = o.unwrap();"),
        "R-CORE-UNWRAP",
        5,
        21,
    );
}

#[test]
fn core_use_after_move() {
    rejects(
        &in_main(
            "    let s: String = String::from(\"a\");\n    let t: String = s;\n    let u: String = s;",
        ),
        "R-CORE-USE-AFTER-MOVE",
        6,
        21,
    );
}

#[test]
fn core_mut_loop_variable() {
    rejects(
        &in_main("    for i in 0..3 {\n        i = 5;\n    }"),
        "R-CORE-MUT",
        5,
        9,
    );
}

#[test]
fn core_mut_constant() {
    rejects(
        &prog("const N: i32 = 1;\nfn cxx_main() -> i32 {\n    N = 2;\n    0\n}"),
        "R-CORE-MUT",
        5,
        5,
    );
}

#[test]
fn core_assign_view() {
    rejects(
        &with_items("fn g(mut s: &[i32], t: &[i32]) {\n    s = t;\n}"),
        "R-CORE-ASSIGN-VIEW",
        4,
        5,
    );
}

#[test]
fn core_borrow() {
    rejects(
        &in_main("    let x: i32 = 1;\n    let r: &i32 = &x;"),
        "R-CORE-BORROW",
        5,
        19,
    );
}

#[test]
fn core_deref() {
    rejects(
        &with_items(
            "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}\nfn f(r: &P) -> i32 {\n    (*r).x\n}",
        ),
        "R-CORE-DEREF",
        8,
        5,
    );
}

#[test]
fn core_expr_stmt() {
    rejects(
        &in_main("    let x: i32 = 1;\n    x + 1;"),
        "R-CORE-EXPR-STMT",
        5,
        5,
    );
}

#[test]
fn core_type_wf() {
    rejects(
        &in_main("    let v: Vec<&i32> = Vec::new();"),
        "R-CORE-TYPE-WF",
        4,
        5,
    );
}

#[test]
fn core_type_order() {
    rejects(
        &with_items(
            "#[derive(Clone, Copy, Debug)]\nstruct A {\n    b: B,\n}\n\
             #[derive(Clone, Copy, Debug)]\nstruct B {\n    x: i32,\n}",
        ),
        "R-CORE-TYPE-ORDER",
        4,
        8,
    );
}

#[test]
fn core_while_true() {
    // The importer reads `while true` as `loop`; put the `while true` in
    // by hand.
    let mut p = parse_ok(&in_main(
        "    let mut i: i32 = 0;\n    while i < 3 {\n        i = i + 1;\n    }",
    ));
    let s = &mut main_stmts(&mut p)[1];
    let StmtKind::While { cond, .. } = &mut s.kind else {
        panic!("not a while: {s:?}");
    };
    cond.kind = ExprKind::Bool(true);
    s.pos = Pos::new(50, 7);
    check_rejects(&p, "R-CORE-WHILE-TRUE", 50, 7);
}

#[test]
fn core_while_true_is_loop_in_rust() {
    // ... and from Rust source `while true` is accepted as a `loop`.
    let mut p = parse_ok(&in_main("    while true {\n        break;\n    }"));
    assert!(matches!(main_stmts(&mut p)[0].kind, StmtKind::Loop { .. }));
}

#[test]
fn core_const_not_literal() {
    rejects(
        &prog("const N: i32 = f();\nfn f() -> i32 {\n    1\n}\nfn cxx_main() -> i32 {\n    N\n}"),
        "R-CORE-CONST",
        3,
        16,
    );
}

#[test]
fn core_const_type() {
    rejects(&with_items("const S: &str = \"a\";"), "R-CORE-CONST", 3, 7);
}

#[test]
fn core_self() {
    rejects(
        &with_items("fn f() -> i32 {\n    self.x\n}"),
        "R-CORE-SELF",
        4,
        5,
    );
}

#[test]
fn core_ctor() {
    let src = prog(
        "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}\n\
         impl P {\n    fn new(x: i32) -> P {\n        P { x: x }\n    }\n}\n\
         fn cxx_main() -> i32 {\n    let p: P = P { x: 1 };\n    p.x\n}",
    );
    rejects(&src, "R-CORE-CTOR", 13, 16);
}

#[test]
fn core_generic() {
    let src = prog(
        "fn m<T: cb::Integer>(a: T) -> T {\n    a\n}\n\
         fn cxx_main() -> i32 {\n    let b: bool = m(true);\n    0\n}",
    );
    rejects(&src, "R-CORE-GENERIC", 7, 19);
}

#[test]
fn core_closure() {
    rejects(
        &in_main("    let mut k: i32 = 1;\n    let f = |x: i32| -> i32 {\n        k = x;\n        x\n    };"),
        "R-CORE-CLOSURE",
        5,
        13,
    );
}

#[test]
fn core_drop() {
    rejects(
        &with_items(
            "struct D {\n    x: i32,\n}\n\
             impl Drop for D {\n    fn drop(&mut self) {\n        cb::println(&self.x);\n    }\n}\n\
             fn f(d: D) {}",
        ),
        "R-CORE-DROP",
        11,
        4,
    );
}

/// A `&mut` reference passed where a shared reference is expected is a
/// shared reborrow: other arguments may read through it (Rust accepts
/// `f(p.x, p)`), but must not pass it on to a call that may take it
/// `&mut` while the shared reborrow is held (Rust rejects `g(p, h(p))`).
#[test]
fn core_alias_shared_reborrow() {
    let items = "#[derive(Clone, Copy, Debug)]\nstruct S {\n    x: i32,\n}\n\
                 fn g(a: i32, s: &S) -> i32 {\n    a + s.x\n}\n\
                 fn h(s: &mut S) -> i32 {\n    s.x = 1;\n    s.x\n}\n\
                 fn k(s: &S, a: i32) -> i32 {\n    a + s.x\n}\n";
    let ok = prog(&format!(
        "{items}fn f(p: &mut S) -> i32 {{\n    g(p.x, p)\n}}\nfn cxx_main() -> i32 {{\n    0\n}}"
    ));
    parse_ok(&ok);
    let bad = prog(&format!(
        "{items}fn f(p: &mut S) -> i32 {{\n    k(p, h(p))\n}}\nfn cxx_main() -> i32 {{\n    0\n}}"
    ));
    let fs = charybdis_cxx::rust_parse::parse(&bad, "t.rs").unwrap_err();
    assert!(fs.iter().any(|f| f.rule == "R-CORE-ALIAS"), "{}", show(&fs));
}
