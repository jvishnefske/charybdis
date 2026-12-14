//! The statement and expression reader of the Rust importer
//! (`src/rust/parse_body.rs`), branch by branch: every form outside R is
//! rejected with the exact finding (rule and `line:col`), and every form
//! inside R reads to the expected core tree, whose canonical printout is a
//! fixed point and builds with rustc.
//!
//! Sources use the layout of `tests/rust_reject.rs`: the fixed prelude is
//! lines 1-2, [`prog`] puts its items on line 3, and [`in_main`] opens
//! `fn cxx_main() -> i32 {` on line 3 with its body from line 4.

use charybdis_cxx::check;
use charybdis_cxx::core::*;
use charybdis_cxx::{rust_parse, rust_print, Finding, RUST_RUNTIME};
use std::path::PathBuf;
use std::process::Command;

const FILE: &str = "body.rs";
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

/// `items` on line 3, then a `cxx_main` with `body` after them.
fn with(items: &str, body: &str) -> String {
    prog(&format!(
        "{items}\nfn cxx_main() -> i32 {{\n{body}\n    0\n}}"
    ))
}

fn show(fs: &[Finding]) -> String {
    fs.iter()
        .map(|f| format!("  {}:{}: [{}] {}\n", f.loc.1, f.loc.2, f.rule, f.message))
        .collect()
}

fn numbered(src: &str) -> String {
    src.lines()
        .enumerate()
        .map(|(i, l)| format!("{:>3} | {l}\n", i + 1))
        .collect()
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
            fs.iter()
                .any(|f| f.rule == rule && f.loc == (FILE.to_string(), line, col)),
            "expected [{rule}] at {line}:{col}, got:\n{}{}",
            show(&fs),
            numbered(src)
        ),
    }
}

/// `src` parses and checks; its printout is a fixed point of
/// `print . parse`.
#[track_caller]
fn accepts(src: &str) -> Program {
    let p = match rust_parse::parse(src, FILE) {
        Ok(p) => p,
        Err(fs) => panic!("rejected:\n{}{}", show(&fs), numbered(src)),
    };
    assert_eq!(check::check(&p, FILE), vec![]);
    let text = rust_print::print(&p);
    let again = rust_parse::parse(&text, FILE)
        .unwrap_or_else(|fs| panic!("printout rejected:\n{}{}", show(&fs), numbered(&text)));
    assert_eq!(again, p, "print does not invert parse:\n{text}");
    assert_eq!(
        rust_print::print(&again),
        text,
        "print is not a fixed point"
    );
    p
}

/// `lenient` and `canonical` read to one tree, and the printout of that
/// tree is `canonical`'s.
#[track_caller]
fn same_tree(lenient: &str, canonical: &str) {
    let a = accepts(lenient);
    let b = accepts(canonical);
    assert_eq!(a, b, "\n{lenient}\n---\n{canonical}");
}

/// The statements of `cxx_main` (the core's `main`).
fn main_body(p: &Program) -> &[Stmt] {
    &p.fns
        .iter()
        .find(|f| f.name == "main")
        .expect("main")
        .body
        .stmts
}

/// The initialiser of the `let` named `name` in `cxx_main`.
fn init_of<'a>(p: &'a Program, name: &str) -> &'a Expr {
    main_body(p)
        .iter()
        .find_map(|s| match &s.kind {
            StmtKind::Let { name: n, init, .. } if n == name => Some(init),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no `let {name}`"))
}

/// Builds `src` with rustc next to the runtime, runs it and returns its
/// stdout and exit code.
fn build_and_run(name: &str, src: &str) -> (String, Option<i32>) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("rust_cov_body_{name}"));
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(dir.join("main.rs"), src).expect("write main.rs");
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
            "-C",
            "overflow-checks=on",
            "-o",
        ])
        .arg(&exe)
        .arg(dir.join("main.rs"))
        .output()
        .expect("rustc runs (it is in the nix dev shell)");
    assert!(
        out.status.success(),
        "{name}: rustc failed:\n{}\n{src}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&exe).output().expect("program runs");
    (
        String::from_utf8_lossy(&run.stdout).into_owned(),
        run.status.code(),
    )
}

macro_rules! reject {
    ($name:ident, $src:expr, $rule:literal, $line:literal, $col:literal) => {
        #[test]
        fn $name() {
            rejects(&$src, $rule, $line, $col);
        }
    };
}

// ---- Statements -----------------------------------------------------------

reject!(item_in_body, in_main("    fn g() {}"), "R-RS-ITEM", 4, 5);
reject!(
    let_without_init,
    in_main("    let x: i32;"),
    "R-RS-LET",
    4,
    5
);
reject!(
    let_else,
    in_main("    let x: i32 = 1 else {\n        return 0;\n    };"),
    "R-RS-LET",
    4,
    5
);
reject!(
    let_typed_tuple_pattern,
    in_main("    let (a, b): (i32, i32) = (1, 2);"),
    "R-RS-LET",
    4,
    9
);
reject!(
    let_untyped_tuple_pattern,
    in_main("    let (a, b) = (1, 2);"),
    "R-RS-LET",
    4,
    9
);
reject!(
    let_by_ref,
    in_main("    let ref x: i32 = 1;"),
    "R-RS-LET",
    4,
    9
);
reject!(
    let_subpattern,
    in_main("    let x @ 1: i32 = 1;"),
    "R-RS-LET",
    4,
    9
);
reject!(
    labelled_while,
    in_main("    'a: while false {}"),
    "R-RS-LABEL",
    4,
    5
);
reject!(labelled_block, in_main("    'a: {}"), "R-RS-LABEL", 4, 5);
reject!(
    unsafe_block_statement,
    in_main("    unsafe {}"),
    "R-RS-UNSAFE",
    4,
    5
);
reject!(
    break_with_value,
    in_main("    loop {\n        break 1;\n    }"),
    "R-RS-LABEL",
    5,
    9
);
reject!(
    labelled_continue,
    in_main("    loop {\n        continue 'a;\n    }"),
    "R-RS-LABEL",
    5,
    9
);
reject!(
    for_mut_binding,
    in_main("    for mut i in 0..3 {}"),
    "R-RS-FOR",
    4,
    9
);
reject!(
    labelled_for,
    in_main("    'a: for i in 0..3 {}"),
    "R-RS-LABEL",
    4,
    5
);
reject!(
    for_over_bool_range,
    in_main("    for i in true..false {}"),
    "R-RS-FOR",
    4,
    14
);
reject!(
    copied_without_iter,
    in_main("    let mut v: Vec<i32> = Vec::new();\n    for x in v.iter_mut().copied() {}"),
    "R-RS-FOR",
    5,
    14
);
reject!(
    for_into_iter,
    in_main("    let v: Vec<i32> = Vec::new();\n    for x in v.into_iter() {}"),
    "R-RS-FOR",
    5,
    14
);
reject!(
    for_iter_of_integer,
    in_main("    let n: i32 = 1;\n    for x in n.iter() {}"),
    "R-RS-FOR",
    5,
    14
);
reject!(
    for_over_container_itself,
    in_main("    let v: Vec<i32> = Vec::new();\n    for x in v {}"),
    "R-RS-FOR",
    5,
    14
);

// ---- match ------------------------------------------------------------------

/// Two payload structs and the sum `S` of them (lines 3-15).
const SUM: &str = "#[derive(Clone, Copy, Debug)]\nstruct A {\n    x: i32,\n}\n\
                   #[derive(Clone, Copy, Debug)]\nstruct B {\n    x: i32,\n}\n\
                   #[derive(Clone, Copy, Debug)]\nenum S {\n    A(A),\n    B(B),\n}";
/// A second sum over `A` (4 lines).
const SUM2: &str = "#[derive(Clone, Copy, Debug)]\nenum T {\n    A(A),\n}";

reject!(
    match_guard,
    in_main("    let x: i32 = 1;\n    match x {\n        1 if true => {}\n        _ => {}\n    }"),
    "R-RS-PATTERN",
    6,
    14
);
reject!(
    match_arm_without_block,
    in_main(
        "    let x: i32 = 1;\n    match x {\n        1 => cb::abort(),\n        _ => {}\n    }"
    ),
    "R-RS-PATTERN",
    6,
    14
);
reject!(
    sum_match_by_value,
    with(SUM, "    let s: S = S::A(A { x: 1 });\n    match s {\n        S::A(x) => {}\n        S::B(y) => {}\n    }"),
    "R-RS-PATTERN",
    18,
    11
);
reject!(
    sum_match_by_mut_ref,
    with(SUM, "    let mut s: S = S::A(A { x: 1 });\n    match &mut s {\n        S::A(x) => {}\n        S::B(y) => {}\n    }"),
    "R-RS-PATTERN",
    18,
    11
);
reject!(
    sum_arm_by_ref,
    with(SUM, "    let s: S = S::A(A { x: 1 });\n    match &s {\n        S::A(ref x) => {}\n        S::B(y) => {}\n    }"),
    "R-RS-PATTERN",
    19,
    9
);
reject!(
    sum_arm_two_fields,
    with(SUM, "    let s: S = S::A(A { x: 1 });\n    match &s {\n        S::A(x, z) => {}\n        S::B(y) => {}\n    }"),
    "R-RS-PATTERN",
    19,
    9
);
reject!(
    sum_arm_one_segment,
    with(SUM, "    let s: S = S::A(A { x: 1 });\n    match &s {\n        A(x) => {}\n        S::B(y) => {}\n    }"),
    "R-RS-PATTERN",
    19,
    9
);
reject!(
    sum_arm_of_another_sum,
    with(
        &format!("{SUM}\n{SUM2}"),
        "    let s: S = S::A(A { x: 1 });\n    match &s {\n        T::A(x) => {}\n        S::B(y) => {}\n    }"
    ),
    "R-RS-PATTERN",
    23,
    9
);
reject!(
    sum_arm_on_an_integer,
    in_main("    let n: i32 = 1;\n    match &n {\n        S::A(x) => {}\n    }"),
    "R-RS-PATTERN",
    6,
    9
);
reject!(
    sum_arm_on_a_reference_to_an_integer,
    with(
        &format!("{SUM}\nfn f(r: &i32) {{\n    match &r {{\n        S::A(x) => {{}}\n    }}\n}}"),
        ""
    ),
    "R-RS-PATTERN",
    18,
    9
);
reject!(
    sum_arm_body_outside_r,
    with(SUM, "    let s: S = S::A(A { x: 1 });\n    match &s {\n        S::A(x) => {\n            let y: i32;\n        }\n        S::B(y) => {}\n    }"),
    "R-RS-LET",
    20,
    13
);
reject!(
    default_arm_body_outside_r,
    in_main("    let x: i32 = 1;\n    match x {\n        1 => {}\n        _ => {\n            let y: i32;\n        }\n    }"),
    "R-RS-LET",
    8,
    13
);
reject!(
    arm_body_outside_r,
    in_main("    let x: i32 = 1;\n    match x {\n        1 => {\n            let y: i32;\n        }\n        _ => {}\n    }"),
    "R-RS-LET",
    7,
    13
);
reject!(
    pattern_bad_suffix,
    in_main("    let x: i32 = 1;\n    match x {\n        1u7 => {}\n        _ => {}\n    }"),
    "R-RS-LITERAL",
    6,
    9
);
reject!(
    pattern_suffix_not_the_scrutinee_type,
    in_main("    let x: i32 = 1;\n    match x {\n        1u8 => {}\n        _ => {}\n    }"),
    "R-RS-PATTERN",
    6,
    9
);
reject!(
    pattern_string,
    in_main("    let x: i32 = 1;\n    match x {\n        \"a\" => {}\n        _ => {}\n    }"),
    "R-RS-PATTERN",
    6,
    9
);
reject!(
    pattern_long_path,
    in_main("    let x: i32 = 1;\n    match x {\n        a::E::A => {}\n        _ => {}\n    }"),
    "R-RS-PATTERN",
    6,
    9
);
reject!(
    pattern_binding,
    in_main("    let x: i32 = 1;\n    match x {\n        y => {}\n    }"),
    "R-RS-PATTERN",
    6,
    9
);

#[test]
fn integer_limit_and_suffixed_patterns() {
    same_tree(
        &in_main(
            "    let x: i32 = 1;\n    match x {\n        i32::MAX => {}\n        i32::MIN | 5i32 => {}\n        _ => {}\n    }",
        ),
        &in_main(
            "    let x: i32 = 1;\n    match x {\n        2147483647 => {}\n        -2147483648 | 5 => {}\n        _ => {}\n    }",
        ),
    );
}

// ---- Expressions ------------------------------------------------------------

reject!(
    argument_outside_r,
    with("fn f(a: i32) {}", "    f(1.5);"),
    "R-RS-LITERAL",
    5,
    7
);
reject!(
    index_of_unsuffixed_literal,
    in_main("    let x: i32 = 5[0];"),
    "R-RS-LITERAL",
    4,
    18
);
reject!(
    compound_assign_in_an_argument,
    with("fn f(a: i32) {}", "    let mut x: i32 = 1;\n    f(x += 1);"),
    "R-RS-COMPOUND-ASSIGN",
    6,
    9
);
reject!(
    cast_to_a_reference,
    in_main("    let x: i32 = 1;\n    let y: i32 = x as &i32;"),
    "R-RS-TYPE",
    5,
    23
);
reject!(
    cast_to_a_float,
    in_main("    let x: i32 = 1;\n    let y: i32 = x as f64;"),
    "R-RS-TYPE",
    5,
    23
);
reject!(
    tuple_field,
    with(
        "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}",
        "    let p: P = P { x: 1 };\n    let y: i32 = p.0;"
    ),
    "R-RS-EXPR",
    9,
    20
);
reject!(
    index_by_range,
    in_main("    let a: [i32; 2] = [1, 2];\n    let y: i32 = a[0..1];"),
    "R-RS-EXPR",
    5,
    18
);
reject!(
    subslice_inclusive,
    with(
        "fn f(s: &[i32]) {}",
        "    let a: [i32; 2] = [1, 2];\n    f(&a[0..=1]);"
    ),
    "R-RS-EXPR",
    6,
    10
);
reject!(
    subslice_full,
    with(
        "fn f(s: &[i32]) {}",
        "    let a: [i32; 2] = [1, 2];\n    f(&a[..]);"
    ),
    "R-RS-EXPR",
    6,
    10
);
reject!(
    subslice_both_bounds,
    with(
        "fn f(s: &[i32]) {}",
        "    let a: [i32; 2] = [1, 2];\n    f(&a[0..1]);"
    ),
    "R-RS-EXPR",
    6,
    10
);
reject!(
    empty_array_of_unknown_type,
    in_main("    let v: Vec<i32> = [];"),
    "R-RS-INFER",
    4,
    23
);
reject!(
    repeat_length_expression,
    in_main("    let a: [i32; 2] = [0; 1 + 1];"),
    "R-RS-EXPR",
    4,
    27
);
reject!(
    repeat_of_unknown_type,
    in_main("    let x: i32 = [y; 3][0];"),
    "R-RS-INFER",
    4,
    18
);
reject!(
    closure_as_argument,
    with("fn f(a: i32) {}", "    f(|x: i32| -> i32 { x });"),
    "R-CORE-TYPE",
    5,
    7
);
reject!(
    unsafe_expression,
    in_main("    let x: i32 = unsafe { 1 };"),
    "R-RS-UNSAFE",
    4,
    18
);
reject!(
    assignment_as_argument,
    with("fn f(a: i32) {}", "    let mut x: i32 = 1;\n    f(x = 2);"),
    "R-RS-EXPR",
    6,
    7
);
reject!(
    literal_too_large,
    in_main("    let x: u64 = 999999999999999999999999999999999999999999;"),
    "R-RS-LITERAL",
    4,
    18
);
reject!(
    bad_suffix,
    in_main("    let x: i32 = 5u7;"),
    "R-RS-LITERAL",
    4,
    18
);
reject!(
    raw_string,
    in_main("    cb::println(&r\"a\");"),
    "R-RS-LITERAL",
    4,
    18
);
reject!(
    suffixed_string,
    in_main("    cb::println(&\"a\"x);"),
    "R-RS-LITERAL",
    4,
    18
);
reject!(
    char_literal,
    in_main("    cb::println(&'a');"),
    "R-RS-LITERAL",
    4,
    18
);
reject!(
    path_with_type_arguments,
    in_main("    let x: i32 = y::<i32>;"),
    "R-RS-EXPR",
    4,
    18
);
reject!(
    path_of_no_enum,
    in_main("    let x: i32 = Foo::bar;"),
    "R-RS-EXPR",
    4,
    18
);
reject!(
    call_of_an_expression,
    with("fn f(a: i32) {}", "    (f)(1);"),
    "R-RS-EXPR",
    5,
    5
);
reject!(
    call_with_turbofish,
    with("fn f(a: i32) {}", "    f::<i32>(1);"),
    "R-RS-EXPR",
    5,
    5
);
reject!(
    some_with_two_arguments,
    in_main("    let x: Option<i32> = Some(1, 2);"),
    "R-RS-EXPR",
    4,
    26
);
reject!(
    ok_without_expected_type,
    in_main("    let b: bool = Ok(1).is_ok();"),
    "R-RS-INFER",
    4,
    19
);
reject!(
    err_without_expected_type,
    in_main("    let b: bool = Err(1).is_ok();"),
    "R-RS-INFER",
    4,
    19
);
reject!(
    abort_with_argument,
    in_main("    cb::abort(1);"),
    "R-RS-EXPR",
    4,
    5
);
reject!(
    box_of_unknown_type,
    in_main("    let x: i32 = *Box::new(y);"),
    "R-RS-INFER",
    4,
    19
);
reject!(
    vec_new_with_argument,
    in_main("    let v: Vec<i32> = Vec::new(1);"),
    "R-RS-EXPR",
    4,
    23
);
reject!(
    vec_new_without_expected_type,
    in_main("    let n: usize = Vec::new().len();"),
    "R-RS-INFER",
    4,
    20
);
reject!(
    try_from_without_unwrap,
    in_main("    let x: i32 = 1;\n    let y: u8 = u8::try_from(x);"),
    "R-RS-EXPR",
    5,
    17
);
reject!(
    associated_call_of_no_type,
    in_main("    let x: i32 = Foo::bar(1);"),
    "R-RS-EXPR",
    4,
    18
);
reject!(
    call_of_a_long_path,
    in_main("    let x: i32 = a::b::c(1);"),
    "R-RS-EXPR",
    4,
    18
);
reject!(
    method_with_turbofish,
    in_main("    let x: i32 = 1;\n    let y: i32 = x.foo::<i32>();"),
    "R-RS-EXPR",
    5,
    18
);
reject!(
    unwrap_of_another_call,
    in_main("    let x: i32 = Foo::bar(1).unwrap();"),
    "R-RS-EXPR",
    4,
    18
);
reject!(
    unwrap_of_another_method,
    in_main("    let v: Vec<i32> = Vec::new();\n    let n: usize = v.len().unwrap();"),
    "R-CORE-TYPE",
    5,
    20
);
reject!(
    pop_as_a_value,
    in_main("    let mut v: Vec<i32> = Vec::new();\n    v.pop();"),
    "R-RS-EXPR",
    5,
    5
);
reject!(
    iterator_outside_for,
    in_main("    let v: Vec<i32> = Vec::new();\n    v.iter();"),
    "R-RS-FOR",
    5,
    5
);
reject!(
    method_of_unsuffixed_literal,
    in_main("    let n: i32 = 5.wrapping_add(1);"),
    "R-RS-LITERAL",
    4,
    18
);
reject!(
    clone_with_argument,
    in_main("    let x: i32 = 1;\n    let y: i32 = x.clone(1);"),
    "R-RS-EXPR",
    5,
    18
);
reject!(
    unknown_method,
    in_main("    let x: i32 = 1;\n    let y: i32 = x.foo();"),
    "R-RS-EXPR",
    5,
    20
);
reject!(
    push_on_an_integer,
    in_main("    let mut x: i32 = 1;\n    x.push(1);"),
    "R-CORE-TYPE",
    5,
    5
);
reject!(
    struct_update,
    with(
        "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}",
        "    let p: P = P { x: 1 };\n    let q: P = P { ..p };"
    ),
    "R-RS-EXPR",
    9,
    16
);
reject!(
    struct_literal_of_a_path,
    in_main("    let q: i32 = a::P { x: 1 };"),
    "R-RS-EXPR",
    4,
    18
);
reject!(
    struct_literal_numbered_field,
    with(
        "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}",
        "    let p: P = P { 0: 1 };"
    ),
    "R-RS-EXPR",
    8,
    20
);
reject!(
    macro_in_expression,
    in_main("    let x: i32 = foo!();"),
    "R-RS-MACRO",
    4,
    18
);
reject!(
    vec_repeat_trailing_tokens,
    in_main("    let v: Vec<i32> = vec![1; 2 3];"),
    "R-RS-EXPR",
    4,
    23
);
reject!(
    vec_repeat_of_unknown_type,
    in_main("    let n: usize = vec![y; 3].len();"),
    "R-RS-INFER",
    4,
    20
);
reject!(
    empty_vec_without_expected_type,
    in_main("    let n: usize = vec![].len();"),
    "R-RS-INFER",
    4,
    20
);
reject!(
    if_value_without_else,
    in_main("    let x: i32 = if true { 1 };"),
    "R-RS-EXPR",
    4,
    18
);
reject!(
    if_value_then_not_a_value,
    in_main("    let x: i32 = if true {\n        let a: i32 = 1;\n        a\n    } else {\n        2\n    };"),
    "R-RS-EXPR",
    4,
    26
);
reject!(
    if_value_else_not_a_value,
    in_main("    let x: i32 = if true {\n        1\n    } else {\n        let a: i32 = 1;\n        a\n    };"),
    "R-RS-EXPR",
    6,
    12
);
reject!(
    move_closure,
    in_main("    let f = move |x: i32| -> i32 { x };"),
    "R-RS-EXPR",
    4,
    13
);
reject!(
    closure_parameter_without_type,
    in_main("    let f = |x| -> i32 { x };"),
    "R-RS-EXPR",
    4,
    14
);
reject!(
    closure_parameter_pattern,
    in_main("    let f = |_: i32| -> i32 { 1 };"),
    "R-RS-EXPR",
    4,
    14
);
reject!(
    closure_body_not_a_block,
    in_main("    let f = |x: i32| x;"),
    "R-RS-EXPR",
    4,
    22
);

// ---- Accepted forms ---------------------------------------------------------

#[test]
fn negated_parenthesised_literal_is_a_literal() {
    same_tree(
        &in_main("    let x: i32 = -(5);\n    let y: i8 = -((7i8));"),
        &in_main("    let x: i32 = -5;\n    let y: i8 = -7i8;"),
    );
    let p = accepts(&in_main("    let x: i32 = -(5);"));
    assert_eq!(
        init_of(&p, "x").kind,
        ExprKind::Int {
            value: -5,
            ty: Int::I32
        }
    );
}

#[test]
fn comparisons_le_ne_ge() {
    let p = accepts(&in_main(
        "    let x: i32 = 1;\n    let b: bool = x <= 1 && x != 2 && x >= 0;",
    ));
    let ops: Vec<BinOp> = {
        fn walk(e: &Expr, out: &mut Vec<BinOp>) {
            if let ExprKind::Binary { op, l, r } = &e.kind {
                walk(l, out);
                out.push(*op);
                walk(r, out);
            }
        }
        let mut v = Vec::new();
        walk(init_of(&p, "b"), &mut v);
        v
    };
    assert_eq!(
        ops,
        vec![BinOp::Le, BinOp::And, BinOp::Ne, BinOp::And, BinOp::Ge]
    );
}

#[test]
fn method_through_a_box_unboxes_the_receiver() {
    let src = with(
        "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}\nimpl P {\n    fn get(&self) -> i32 {\n        self.x\n    }\n}",
        "    let b: Box<P> = Box::new(P { x: 3 });\n    let y: i32 = b.get();",
    );
    let p = accepts(&src);
    let ExprKind::MethodCall { recv, method, args } = &init_of(&p, "y").kind else {
        panic!("not a method call: {:?}", init_of(&p, "y"));
    };
    assert_eq!(method, "get");
    assert!(args.is_empty());
    assert!(
        matches!(&recv.kind, ExprKind::Unbox(b) if b.kind == ExprKind::Var("b".into())),
        "{recv:?}"
    );
}

reject!(
    range_loop_over_bool_and_integer,
    in_main("    for i in true..3 {}"),
    "R-CORE-TYPE",
    4,
    14
);
reject!(
    unwrap_of_a_call_through_an_expression,
    with(
        "fn f(a: i32) -> Option<i32> {\n    Some(a)\n}",
        "    let x: i32 = (f)(1).unwrap();"
    ),
    "R-RS-EXPR",
    7,
    18
);
reject!(
    unwrap_or_on_a_result,
    in_main("    let r: Result<i32, i32> = Ok(1);\n    let x: i32 = r.unwrap_or(2);"),
    "R-CORE-TYPE",
    5,
    18
);

#[test]
fn literal_array_indexed_directly() {
    let p = accepts(&in_main("    let x: i32 = [1, 2][1];"));
    let ExprKind::Index { e: base, .. } = &init_of(&p, "x").kind else {
        panic!("{:?}", init_of(&p, "x"));
    };
    assert!(
        matches!(&base.kind, ExprKind::ArrayLit { elem: Ty::Int(Int::I32), elems } if elems.len() == 2),
        "{base:?}"
    );
}

#[test]
fn some_without_expected_type() {
    let p = accepts(&in_main("    let b: bool = Some(1).is_some();"));
    let ExprKind::Method { recv, m, .. } = &init_of(&p, "b").kind else {
        panic!("{:?}", init_of(&p, "b"));
    };
    assert_eq!(*m, Method::IsSome);
    assert!(matches!(&recv.kind, ExprKind::Some_(_)), "{recv:?}");
}

#[test]
fn vec_literal_without_expected_type() {
    let p = accepts(&in_main("    let n: usize = vec![1u8, 2u8].len();"));
    let ExprKind::Method { recv, m, .. } = &init_of(&p, "n").kind else {
        panic!("{:?}", init_of(&p, "n"));
    };
    assert_eq!(*m, Method::Len);
    assert!(
        matches!(&recv.kind, ExprKind::VecLit { elem: Ty::Int(Int::U8), elems } if elems.len() == 2),
        "{recv:?}"
    );
}

#[test]
fn unwrap_of_a_function_call() {
    let p = accepts(&with(
        "fn f(a: i32) -> Option<i32> {\n    Some(a)\n}",
        "    let x: i32 = f(1).unwrap();",
    ));
    let ExprKind::Method { recv, m, .. } = &init_of(&p, "x").kind else {
        panic!("{:?}", init_of(&p, "x"));
    };
    assert_eq!(*m, Method::Unwrap);
    assert!(
        matches!(&recv.kind, ExprKind::Call { func, .. } if func == "f"),
        "{recv:?}"
    );
}

#[test]
fn clone_of_a_struct_without_methods() {
    let p = accepts(&with(
        "#[derive(Clone, Debug)]\nstruct P {\n    s: String,\n}",
        "    let p: P = P { s: String::from(\"a\") };\n    let q: P = p.clone();",
    ));
    assert_eq!(
        init_of(&p, "q").kind,
        ExprKind::Clone(Box::new(Expr::at(
            ExprKind::Var("p".into()),
            Pos::new(9, 16)
        )))
    );
}

/// Every accepted form of this file in one program, built with rustc and
/// run: the printout is real Rust with the expected behaviour.
#[test]
fn accepted_forms_build_and_run() {
    let src = with(
        "#[derive(Clone, Copy, Debug)]\nstruct P {\n    x: i32,\n}\nimpl P {\n    fn get(&self) -> i32 {\n        self.x\n    }\n}\n\
         #[derive(Clone, Debug)]\nstruct Q {\n    s: String,\n}\n\
         fn f(a: i32) -> Option<i32> {\n    Some(a)\n}",
        "    let a: i32 = -(5);\n    let x: i32 = 1;\n    let c: bool = x <= 1 && x != 2 && x >= 0;\n    cb::println(&c);\n    match x {\n        i32::MAX => {}\n        i32::MIN | 5i32 => {}\n        _ => {\n            cb::println(&a);\n        }\n    }\n    let bx: Box<P> = Box::new(P { x: 3 });\n    let y: i32 = bx.get();\n    cb::println(&y);\n\
         \x20   let z: i32 = [1, 2][1];\n    cb::println(&z);\n\
         \x20   let b: bool = Some(1).is_some();\n    cb::println(&b);\n\
         \x20   let n: usize = vec![1u8, 2u8].len();\n    cb::println(&n);\n\
         \x20   let u: i32 = f(4).unwrap();\n    cb::println(&u);\n\
         \x20   let q: Q = Q { s: String::from(\"hi\") };\n    let r: Q = q.clone();\n    cb::println(&r.s);",
    );
    let p = accepts(&src);
    let text = rust_print::print(&p);
    let (out, code) = build_and_run("accepted", &text);
    assert_eq!(out, "true\n-5\n3\n2\ntrue\n2\n4\nhi\n");
    assert_eq!(code, Some(0));
}
