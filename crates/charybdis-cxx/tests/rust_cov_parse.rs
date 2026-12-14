//! The item and type layer of the Rust importer (`rust_parse.rs`,
//! `rust/parse_ty.rs`) and the corners of the printer (`rust_print.rs`):
//! every rejection with its exact finding, every accepted form with its
//! core tree, and the printed Rust of accepted programs re-parsed to the
//! same tree and built with rustc.
//!
//! Sources follow `rust_reject.rs`: the prelude is lines 1-2 and the items
//! under test start on line 3.

use charybdis_cxx::core::*;
use charybdis_cxx::{rust_parse, rust_print, Finding, RUST_RUNTIME};
use std::path::PathBuf;
use std::process::Command;

const FILE: &str = "cov.rs";
const PRELUDE: &str = "#![allow(arithmetic_overflow, unconditional_panic)]\nmod cb;\n";
const MAIN: &str = "fn main() { std::process::exit(cxx_main()); }\n";

/// The prelude, `items` from line 3, then the fixed `fn main`.
fn prog(items: &str) -> String {
    format!("{PRELUDE}{items}\n{MAIN}")
}

/// `items` from line 3 followed by a trivial `cxx_main`.
fn with_items(items: &str) -> String {
    prog(&format!("{items}\nfn cxx_main() -> i32 {{\n    0\n}}"))
}

fn show(fs: &[Finding]) -> String {
    fs.iter()
        .map(|f| format!("  {}:{}: [{}] {}\n", f.loc.1, f.loc.2, f.rule, f.message))
        .collect()
}

/// `src` is rejected with a finding `rule` at `line:col`.
#[track_caller]
fn rejects(src: &str, rule: &str, line: u32, col: u32) {
    match rust_parse::parse(src, FILE) {
        Ok(_) => panic!("accepted; expected [{rule}] at {line}:{col}\n{src}"),
        Err(fs) => assert!(
            fs.iter()
                .any(|f| f.rule == rule && f.loc == (FILE.to_string(), line, col)),
            "expected [{rule}] at {line}:{col}, got:\n{}{src}",
            show(&fs)
        ),
    }
}

/// `items` (from line 3, with a trivial `cxx_main`) is rejected with
/// `rule` at `line:col`.
#[track_caller]
fn rejects_items(items: &str, rule: &str, line: u32, col: u32) {
    rejects(&with_items(items), rule, line, col);
}

#[track_caller]
fn parse_ok(src: &str) -> Program {
    rust_parse::parse(src, FILE).unwrap_or_else(|fs| panic!("rejected:\n{}{src}", show(&fs)))
}

/// The type of the single parameter of `f` in `fn f(a: <t>) {}`.
#[track_caller]
fn param_ty(t: &str) -> Ty {
    let p = parse_ok(&with_items(&format!("fn f(a: {t}) {{}}")));
    let f = p.fns.iter().find(|f| f.name == "f").expect("f");
    f.params[0].ty.clone()
}

/// The printed Rust of `p` re-parses to `p`, printing is a fixed point,
/// and it builds with rustc and exits with `exit`, printing `stdout`.
#[track_caller]
fn round_trips_and_runs(name: &str, p: &Program, stdout: &str, exit: i32) -> String {
    let printed = rust_print::print(p);
    let back = parse_ok(&printed);
    assert_eq!(&back, p, "re-parse of the printout differs:\n{printed}");
    assert_eq!(rust_print::print(&back), printed);
    let (out, code) = build_and_run(name, &printed);
    assert_eq!(out, stdout, "{name}:\n{printed}");
    assert_eq!(code, exit, "{name}:\n{printed}");
    printed
}

/// Builds `src` with rustc next to the runtime and runs it.
fn build_and_run(name: &str, src: &str) -> (String, i32) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("rust_cov_parse_{name}"));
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
        run.status.code().expect("exits"),
    )
}

// ---------------------------------------------------------------- types

#[test]
fn types_accepted() {
    assert_eq!(param_ty("((i32))"), Ty::Int(Int::I32));
    assert_eq!(
        param_ty("[u8; 3usize]"),
        Ty::Array(Box::new(Ty::Int(Int::U8)), Len::Lit(3))
    );
    assert_eq!(
        param_ty("&mut [bool]"),
        Ty::Slice {
            elem: Box::new(Ty::Bool),
            mutable: true
        }
    );
    assert_eq!(
        param_ty("Result<Option<String>, Box<i64>>"),
        Ty::Result(
            Box::new(Ty::Option(Box::new(Ty::String))),
            Box::new(Ty::Boxed(Box::new(Ty::Int(Int::I64))))
        )
    );
    let p = parse_ok(&with_items("const N: usize = 2;\nfn f(a: [i32; N]) {}"));
    let f = p.fns.iter().find(|f| f.name == "f").expect("f");
    assert_eq!(
        f.params[0].ty,
        Ty::Array(Box::new(Ty::Int(Int::I32)), Len::Const("N".into()))
    );
}

#[test]
fn type_paths_are_single_names() {
    rejects_items("fn f(a: std::vec::Vec<i32>) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f(a: ::Vec<i32>) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f(a: <i32 as X>::Y) {}", "R-RS-TYPE", 3, 9);
}

#[test]
fn type_arguments_are_types() {
    rejects_items("fn f(a: Vec<'static>) {}", "R-RS-TYPE", 3, 13);
    rejects_items("fn f(a: Box<dyn Fn(i32)>) {}", "R-RS-TYPE", 3, 13);
}

#[test]
fn type_argument_counts() {
    rejects_items("fn f(a: Vec) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f(a: Option<i32, i32>) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f(a: bool<i32>) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f(a: Result<i32>) {}", "R-RS-TYPE", 3, 9);
    // An argument outside R is reported where it is.
    rejects_items("fn f(a: Result<i32, f32>) {}", "R-RS-TYPE", 3, 21);
}

#[test]
fn references_outside_r() {
    rejects_items("fn f(a: &'static i32) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f(a: &mut str) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f(a: &[f64]) {}", "R-RS-TYPE", 3, 11);
}

#[test]
fn array_lengths() {
    rejects_items(
        "fn f(a: [i32; 99999999999999999999]) {}",
        "R-RS-TYPE",
        3,
        15,
    );
    rejects_items("fn f(a: [i32; 3u8]) {}", "R-RS-TYPE", 3, 15);
    rejects_items("fn f(a: [i32; 1 + 2]) {}", "R-RS-TYPE", 3, 15);
    rejects_items("fn f(a: [char; 2]) {}", "R-RS-TYPE", 3, 10);
}

#[test]
fn other_types_outside_r() {
    rejects_items("fn f(a: *const i32) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f(a: ()) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f(a: (i32, i32)) {}", "R-RS-TYPE", 3, 9);
    rejects_items("fn f() -> f64 {\n    0.0\n}", "R-RS-TYPE", 3, 11);
}

// ---------------------------------------------------------------- items

#[test]
fn modules() {
    rejects_items("mod m {}", "R-RS-ITEM", 3, 1);
    rejects_items("mod cb;", "R-RS-ITEM", 3, 1);
}

#[test]
fn prelude_attributes() {
    // Two inner attributes: the first is pointed at.
    let src = format!("#![allow(arithmetic_overflow, unconditional_panic)]\n#![allow(dead_code)]\nmod cb;\nfn cxx_main() -> i32 {{\n    0\n}}\n{MAIN}");
    rejects(&src, "R-RS-PRELUDE", 1, 1);
}

#[test]
fn constants() {
    rejects_items("const C: f64 = 1.0;", "R-RS-TYPE", 3, 10);
    rejects_items("pub const C: i32 = 1;", "R-RS-ITEM", 3, 1);
    rejects_items("#[allow(dead_code)]\nconst C: i32 = 1;", "R-RS-ATTR", 3, 1);
}

#[test]
fn structs() {
    rejects_items(
        "#[derive(Clone, Copy, Debug)]\nstruct S(i32);",
        "R-RS-ITEM",
        4,
        9,
    );
    rejects_items(
        "#[derive(Clone, Copy, Debug)]\nstruct S {\n    pub x: i32,\n}",
        "R-RS-ITEM",
        5,
        5,
    );
    rejects_items(
        "#[derive(Clone, Copy, Debug)]\nstruct S<T> {\n    x: T,\n}",
        "R-RS-GENERIC",
        4,
        9,
    );
    rejects_items(
        "#[derive(Clone, Copy, Debug)]\nstruct S {\n    #[allow(dead_code)]\n    x: i32,\n}",
        "R-RS-ATTR",
        5,
        5,
    );
    rejects_items(
        "#[derive(Clone, Copy, Debug)]\nstruct S {\n    x: f32,\n}",
        "R-RS-TYPE",
        5,
        8,
    );
}

#[test]
fn statics_and_macros() {
    rejects_items("static X: i32 = 1;", "R-RS-ITEM", 3, 1);
    // `pub static`: the visibility and the static are both findings.
    rejects_items("pub static X: i32 = 1;", "R-RS-ITEM", 3, 1);
    rejects_items("macro_rules! m {\n    () => {};\n}", "R-RS-MACRO", 3, 1);
}

const S: &str = "#[derive(Clone, Copy, Debug)]\nstruct S {\n    x: i32,\n}\n";

#[test]
fn impls() {
    // The impl's type is a single name of the program.
    rejects_items(&format!("{S}impl [i32] {{}}"), "R-RS-ITEM", 7, 6);
    rejects_items(&format!("{S}impl a::S {{}}"), "R-RS-ITEM", 7, 6);
    rejects_items(
        &format!("{S}impl S {{\n    pub fn f(&self) {{}}\n}}"),
        "R-RS-ITEM",
        8,
        5,
    );
    rejects_items(
        &format!("{S}impl S {{\n    const X: i32 = 1;\n}}"),
        "R-RS-ITEM",
        8,
        5,
    );
    rejects_items(
        &format!("{S}impl S {{\n    fn f(&self) {{}}\n}}\nimpl S {{\n    fn g(&self) {{}}\n}}"),
        "R-RS-ITEM",
        10,
        1,
    );
    rejects_items(
        &format!("{S}impl S {{\n    #[inline]\n    fn f(&self) {{}}\n}}"),
        "R-RS-ATTR",
        8,
        5,
    );
    rejects_items(
        &format!("{S}#[allow(dead_code)]\nimpl S {{}}"),
        "R-RS-ATTR",
        7,
        1,
    );
    rejects_items(&format!("{S}impl<T> S {{}}"), "R-RS-GENERIC", 7, 5);
}

#[test]
fn impl_of_an_enum_points_at_the_impl() {
    let e = "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(u8)]\nenum E {\n    A = 0,\n}\n";
    rejects_items(
        &format!("{e}impl E {{\n    fn f(&self) {{}}\n}}"),
        "R-RS-ITEM",
        8,
        1,
    );
    rejects_items(
        &format!("{e}impl Drop for E {{\n    fn drop(&mut self) {{}}\n}}"),
        "R-RS-ITEM",
        8,
        1,
    );
    // Of a type that does not exist at all.
    rejects_items("impl Nope {}", "R-RS-ITEM", 3, 1);
}

#[test]
fn drop_impls() {
    for bad in [
        "fn drop(&self) {}",
        "fn drop(&mut self, x: i32) {}",
        "fn drop(&mut self) -> i32 {\n        0\n    }",
        "fn release(&mut self) {}",
        "fn drop(self: &mut Self) {}",
    ] {
        rejects_items(
            &format!("struct T {{\n    x: i32,\n}}\nimpl Drop for T {{\n    {bad}\n}}"),
            "R-RS-ITEM",
            6,
            1,
        );
    }
    rejects_items(
        "struct T {\n    x: i32,\n}\nimpl Drop for T {\n    #[inline]\n    fn drop(&mut self) {}\n}",
        "R-RS-ATTR",
        7,
        5,
    );
    rejects_items(&format!("{S}impl Clone for S {{}}"), "R-RS-ITEM", 7, 6);
    rejects_items(
        &format!("{S}impl std::ops::Drop for S {{}}"),
        "R-RS-ITEM",
        7,
        6,
    );
}

#[test]
fn drop_impl_attaches_its_body() {
    let src = with_items(
        "struct T {\n    x: i32,\n}\nimpl Drop for T {\n    fn drop(&mut self) {\n        cb::println(&self.x);\n    }\n}",
    );
    let p = parse_ok(&src);
    let Some(TypeDef::Struct { drop: Some(d), .. }) = p.type_def("T") else {
        panic!("T has a drop: {p:#?}");
    };
    assert_eq!(d.stmts.len(), 1);
}

#[test]
fn enums() {
    rejects_items(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(f32)]\nenum E {\n    A = 0,\n}",
        "R-RS-DERIVE",
        4,
        1,
    );
    rejects_items(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(f32)]\nenum E {\n    A = 0,\n}",
        "R-RS-DERIVE",
        5,
        6,
    );
    rejects_items(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\nenum E {\n    A = 0,\n}",
        "R-RS-DERIVE",
        4,
        6,
    );
    rejects_items(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(u8)]\nenum E {\n    A,\n}",
        "R-RS-ITEM",
        6,
        5,
    );
    rejects_items(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(u8)]\nenum E {\n    A = 1 + 1,\n}",
        "R-RS-ITEM",
        6,
        9,
    );
    rejects_items("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(u8)]\nenum E {\n    #[allow(dead_code)]\n    A = 0,\n}", "R-RS-ATTR", 6, 5);
    rejects_items(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr(u8)]\nenum E<T> {\n    A = 0,\n}",
        "R-RS-GENERIC",
        5,
        7,
    );
}

#[test]
fn sum_types() {
    let a = "#[derive(Clone, Copy, Debug)]\nstruct A {\n    x: i32,\n}\n";
    for (variant, col) in [
        ("B(A)", 5),
        ("A(A, A)", 5),
        ("A { a: A }", 5),
        ("A([i32; 2])", 5),
        ("A(a::A)", 5),
    ] {
        rejects_items(
            &format!("{a}#[derive(Clone, Copy, Debug)]\nenum U {{\n    {variant},\n    C,\n}}"),
            "R-RS-ITEM",
            9,
            col,
        );
    }
    rejects_items(
        &format!(
            "{a}#[derive(Clone, Copy, Debug)]\nenum U {{\n    #[allow(dead_code)]\n    A(A),\n}}"
        ),
        "R-RS-ATTR",
        9,
        5,
    );
}

#[test]
fn derives_and_attributes() {
    rejects_items(
        "#[derive(1)]\nstruct S {\n    x: i32,\n}",
        "R-RS-DERIVE",
        3,
        1,
    );
    rejects_items(
        "#[derive(Clone, Copy, Debug)]\n#[repr(C)]\nstruct S {\n    x: i32,\n}",
        "R-RS-ATTR",
        4,
        1,
    );
    rejects_items(
        "/// A doc comment is an attribute.\n#[derive(Clone, Copy, Debug)]\nstruct S {\n    x: i32,\n}",
        "R-RS-ATTR",
        3,
        1,
    );
    // A struct with a destructor derives nothing.
    rejects_items(
        "#[derive(Debug)]\nstruct T {\n    x: i32,\n}\nimpl Drop for T {\n    fn drop(&mut self) {}\n}",
        "R-RS-DERIVE",
        4,
        8,
    );
}

// ------------------------------------------------------------ signatures

#[test]
fn function_qualifiers() {
    rejects_items("const fn f() {}", "R-RS-FN", 3, 1);
    rejects_items("extern \"C\" fn f() {}", "R-RS-FN", 3, 1);
    rejects_items("async fn f() {}", "R-RS-FN", 3, 1);
    rejects_items("unsafe fn f() {}", "R-RS-UNSAFE", 3, 1);
}

#[test]
fn generic_parameters() {
    rejects_items(
        "fn f<T>(a: T) -> i32\nwhere\n    T: Copy,\n{\n    0\n}",
        "R-RS-GENERIC",
        3,
        5,
    );
    rejects_items("fn f<'a>(a: &'a i32) {}", "R-RS-GENERIC", 3, 6);
    rejects_items("fn f<const N: usize>() {}", "R-RS-GENERIC", 3, 6);
    rejects_items("fn f<T = i32>(a: T) {}", "R-RS-GENERIC", 3, 6);
    rejects_items("fn f<T: ?Sized>(a: &T) {}", "R-RS-GENERIC", 3, 9);
    rejects_items("fn f<T: 'static>(a: T) {}", "R-RS-GENERIC", 3, 9);
    rejects_items("fn f<T: for<'a> Copy>(a: T) {}", "R-RS-GENERIC", 3, 9);
}

#[test]
fn generic_bounds_accepted() {
    let p = parse_ok(&with_items(
        "fn f<T: cb::Integer + Copy, U>(a: T, b: U) -> T {\n    a\n}",
    ));
    let f = p.fns.iter().find(|f| f.name == "f").expect("f");
    assert_eq!(
        f.generics,
        vec![
            ("T".to_string(), vec![Bound::Integer, Bound::Copy]),
            ("U".to_string(), vec![])
        ]
    );
    assert_eq!(f.params[1].ty, Ty::Param("U".into()));
}

#[test]
fn receivers_and_parameters() {
    rejects_items("fn f(&self) {}", "R-RS-FN", 3, 6);
    rejects_items(
        &format!("{S}impl S {{\n    fn f(self) {{}}\n}}"),
        "R-RS-FN",
        8,
        10,
    );
    rejects_items(
        &format!("{S}impl S {{\n    fn f(&'static self) {{}}\n}}"),
        "R-RS-FN",
        8,
        10,
    );
    rejects_items(
        &format!("{S}impl S {{\n    fn f(self: &Self) {{}}\n}}"),
        "R-RS-FN",
        8,
        10,
    );
    rejects_items("fn f(_: i32) {}", "R-RS-FN", 3, 6);
    rejects_items("fn f(ref a: i32) {}", "R-RS-FN", 3, 6);
    rejects_items("fn f(a @ _: i32) {}", "R-RS-FN", 3, 6);
    rejects_items("fn f(#[allow(unused)] a: i32) {}", "R-RS-ATTR", 3, 6);
}

#[test]
fn methods_attach_with_receivers() {
    let src = with_items(&format!(
        "{S}impl S {{\n    fn get(&self) -> i32 {{\n        self.x\n    }}\n    fn set(&mut self, v: i32) {{\n        self.x = v;\n    }}\n}}"
    ));
    let p = parse_ok(&src);
    let Some(TypeDef::Struct { methods, .. }) = p.type_def("S") else {
        panic!("S: {p:#?}");
    };
    let rs: Vec<_> = methods
        .iter()
        .map(|m| (m.name.as_str(), m.receiver))
        .collect();
    assert_eq!(
        rs,
        vec![("get", Some(Receiver::Ref)), ("set", Some(Receiver::Mut))]
    );
}

// --------------------------------------------------------------- printer

#[test]
fn printer_spells_unit_and_closure_types() {
    assert_eq!(rust_print::ty(&Ty::Unit), "()");
    assert_eq!(rust_print::ty(&Ty::Closure), "_");
}

#[test]
fn printer_keeps_the_text_of_a_tree_that_is_not_rust() {
    let mut p = parse_ok(&with_items("fn f() {}"));
    p.fns.iter_mut().find(|f| f.name == "f").expect("f").name = "two words".into();
    let printed = rust_print::print(&p);
    assert!(
        printed.contains("#![allow(arithmetic_overflow, unconditional_panic)]\n\nmod cb;\n"),
        "{printed}"
    );
    assert!(printed.contains("fn two words()"), "{printed}");
}

#[test]
fn printer_corners_round_trip_and_run() {
    let src = prog(
        "#[derive(Clone, Debug)]\nstruct P {\n    v: Vec<i32>,\n}\n\
         #[derive(Clone, Copy, Debug)]\nstruct Q {\n    x: i32,\n}\n\
         fn id<T>(a: T) -> T {\n    a\n}\n\
         fn early(a: i32) {\n    if a > 0 {\n        return;\n    }\n    cb::println(&a);\n}\n\
         fn cxx_main() -> i32 {\n\
             let b: Box<P> = Box::new(P { v: vec![1, 2] });\n\
             let c: P = (*b).clone();\n\
             let n: usize = id(c.v.len());\n\
             cb::println(&n);\n\
             if (Q { x: 1 }).x == 1 {\n        cb::println(\"tab\\there \\\\ \\\"q\\\"\");\n    }\n\
             for i in (Q { x: 2 }).x..3 {\n        cb::println(&i);\n    }\n\
             let w: u32 = -5i32 as u32;\n\
             cb::println(&w);\n\
             let k: i32 = 7i64 as i32;\n\
             early(k);\n\
             early(-1);\n\
             0\n}",
    );
    let p = parse_ok(&src);
    let printed = round_trips_and_runs(
        "corners",
        &p,
        "2\ntab\there \\ \"q\"\n2\n4294967291\n-1\n",
        0,
    );
    for want in [
        "fn id<T>(a: T) -> T",
        "return;",
        "(*b).clone()",
        "if (Q { x: 1 }.x == 1)",
        "for i in (Q { x: 2 }.x)..3",
        "-5i32 as u32",
        "7i64 as i32",
        "\"tab\\there \\\\ \\\"q\\\"\"",
    ] {
        assert!(printed.contains(want), "missing `{want}`:\n{printed}");
    }
}

#[test]
fn printer_parenthesises_a_struct_literal_iterated() {
    let src = prog(
        "#[derive(Clone, Debug)]\nstruct P {\n    v: Vec<i32>,\n}\n\
         fn cxx_main() -> i32 {\n\
             for x in (P { v: vec![4, 5] }).v.iter() {\n        cb::println(x);\n    }\n\
             0\n}",
    );
    let p = parse_ok(&src);
    round_trips_and_runs("iter", &p, "4\n5\n", 0);
}
