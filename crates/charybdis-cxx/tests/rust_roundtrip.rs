//! Hand-built core programs covering every S0 construct of
//! docs/bijection.md §4.1–4.3 and the S1 constructs of §4.4, checked three
//! ways: the checker accepts them, `rust_parse(rust_print(p)) == p` and
//! printing is a fixed point (L1c on the Rust side), and the printed Rust
//! builds with rustc (`panic = abort`, overflow checks on) and prints and
//! exits as expected. No printed program contains `unsafe` (L4).

mod rust_common;

use charybdis_cxx::check;
use charybdis_cxx::core::*;
use charybdis_cxx::{rust_parse, rust_print, RUST_RUNTIME};
use rust_common::*;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::Command;

/// How a program is expected to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Exit(i32),
    Abort,
}

struct Case {
    name: &'static str,
    program: Program,
    stdout: &'static str,
    end: End,
}

fn literals_and_operators() -> Case {
    use BinOp::*;
    let body = vec![
        let_("a", Ty::Int(Int::I8), lit(-128, Int::I8)),
        let_("b", Ty::Int(Int::I16), lit(-5, Int::I16)),
        let_("c", Ty::Int(Int::I64), lit(i64::MAX as i128, Int::I64)),
        let_("d", Ty::Int(Int::U8), lit(255, Int::U8)),
        let_("e16", Ty::Int(Int::U16), lit(7, Int::U16)),
        let_("f", Ty::Int(Int::U32), lit(3, Int::U32)),
        let_("g", Ty::Int(Int::U64), lit(u64::MAX as i128, Int::U64)),
        let_("h", usizet(), usz(4)),
        let_("x", i32t(), int(-7)),
        let_("m", i32t(), int(i32::MIN as i128)),
        println(var("a")),
        println(var("c")),
        println(var("g")),
        println(var("m")),
        // (x + 3) * 2 - 10 / 3 % 2
        let_(
            "y",
            i32t(),
            bin(
                Sub,
                bin(Mul, add(var("x"), int(3)), int(2)),
                bin(Rem, bin(Div, int(10), int(3)), int(2)),
            ),
        ),
        println(var("y")),
        let_("z", i32t(), bin(Sub, var("x"), bin(Sub, int(3), int(1)))),
        println(var("z")),
        let_(
            "bits",
            Ty::Int(Int::U8),
            bin(
                BitXor,
                bin(
                    BitOr,
                    bin(BitAnd, var("d"), lit(15, Int::U8)),
                    lit(16, Int::U8),
                ),
                lit(1, Int::U8),
            ),
        ),
        println(var("bits")),
        let_("sh", Ty::Int(Int::U32), bin(Shl, var("f"), lit(2, Int::U8))),
        println(var("sh")),
        let_("sr", Ty::Int(Int::I16), bin(Shr, var("b"), int(1))),
        println(var("sr")),
        let_("neg", i32t(), un(UnOp::Neg, var("x"))),
        let_("nb", Ty::Int(Int::U8), un(UnOp::BitNot, var("d"))),
        let_("nt", Ty::Bool, un(UnOp::Not, bin(Lt, var("x"), int(0)))),
        println(var("neg")),
        println(var("nb")),
        println(var("nt")),
        let_(
            "cmp",
            Ty::Bool,
            bin(Eq, bin(Lt, var("x"), int(0)), bin(Lt, var("y"), int(0))),
        ),
        println(var("cmp")),
        let_(
            "logic",
            Ty::Bool,
            bin(
                Or,
                bin(And, bin(Lt, var("x"), int(0)), bin(Gt, var("y"), int(0))),
                bin(Eq, var("h"), usz(4)),
            ),
        ),
        println(var("logic")),
        let_(
            "w",
            Ty::Int(Int::I64),
            bin(Mul, cast(Int::I64, var("x")), lit(2, Int::I64)),
        ),
        println(var("w")),
        let_("lt", Ty::Bool, bin(Lt, cast(Int::I64, var("x")), var("c"))),
        println(var("lt")),
        let_(
            "shc",
            Ty::Int(Int::U64),
            bin(Shl, cast(Int::U64, var("e16")), int(3)),
        ),
        println(var("shc")),
        let_("nr", Ty::Int(Int::U8), narrow(Int::U8, var("h"))),
        println(var("nr")),
        let_(
            "wr",
            Ty::Int(Int::U8),
            meth(var("d"), Method::WrappingAdd, vec![lit(1, Int::U8)]),
        ),
        println(var("wr")),
        let_(
            "wl",
            i32t(),
            meth(int(5), Method::WrappingMul, vec![var("x")]),
        ),
        println(var("wl")),
        let_("wn", i32t(), meth(int(-5), Method::WrappingNeg, vec![])),
        println(var("wn")),
        let_(
            "wm",
            i32t(),
            meth(var("m"), Method::WrappingSub, vec![int(1)]),
        ),
        println(var("wm")),
        let_("bo", i32t(), cast(Int::I32, tru())),
        println(var("bo")),
        let_("nn", i32t(), un(UnOp::Neg, un(UnOp::Neg, var("x")))),
        println(var("nn")),
        let_("nl", i32t(), un(UnOp::Neg, int(-9))),
        println(var("nl")),
        ret(int(0)),
    ];
    Case {
        name: "literals_and_operators",
        program: prog(vec![], vec![], vec![main_fn(body)]),
        stdout: "-128\n9223372036854775807\n18446744073709551615\n-2147483648\n-9\n-9\n30\n12\n-3\n7\n0\nfalse\ntrue\ntrue\n-14\ntrue\n56\n4\n0\n-35\n5\n2147483647\n1\n-7\n9\n",
        end: End::Exit(0),
    }
}

fn control_flow() -> Case {
    use BinOp::*;
    let classify = func(
        "classify",
        vec![("n", i32t())],
        i32t(),
        vec![if_(
            bin(Lt, var("n"), int(0)),
            vec![ret(int(-1))],
            Some(vec![if_(
                bin(Eq, var("n"), int(0)),
                vec![ret(int(0))],
                Some(vec![ret(int(1))]),
            )]),
        )],
    );
    let grade = func(
        "grade",
        vec![("n", i32t())],
        i32t(),
        vec![s(StmtKind::Match {
            scrutinee: var("n"),
            arms: vec![
                Arm {
                    pats: vec![Pat::Int(1), Pat::Int(2)],
                    body: blk(vec![ret(int(10))]),
                },
                Arm {
                    pats: vec![Pat::Int(-3)],
                    body: blk(vec![ret(int(20))]),
                },
            ],
            default: Some(blk(vec![ret(int(30))])),
        })],
    );
    let pick = func(
        "pick",
        vec![("c", Ty::Bool), ("a", i32t()), ("b2", i32t())],
        i32t(),
        vec![ret(cond(
            var("c"),
            var("a"),
            cond(bin(Gt, var("a"), int(0)), var("b2"), int(0)),
        ))],
    );
    let body = vec![
        let_("i", i32t(), int(0)),
        let_("total", i32t(), int(0)),
        while_(
            bin(Lt, var("i"), int(10)),
            vec![
                assign(var("i"), add(var("i"), int(1))),
                if_(
                    bin(Eq, bin(Rem, var("i"), int(2)), int(0)),
                    vec![s(StmtKind::Continue)],
                    None,
                ),
                assign(var("total"), add(var("total"), var("i"))),
            ],
        ),
        println(var("total")),
        loop_(vec![
            if_(
                bin(Gt, var("total"), int(30)),
                vec![s(StmtKind::Break)],
                None,
            ),
            assign(var("total"), add(var("total"), int(4))),
        ]),
        println(var("total")),
        for_range("k", Int::I32, int(0), int(3), vec![println(var("k"))]),
        let_("n", usizet(), usz(2)),
        for_range("j", Int::Usize, usz(0), var("n"), vec![println(var("j"))]),
        println(call("classify", vec![int(-5)])),
        println(call("grade", vec![int(2)])),
        println(call("grade", vec![int(-3)])),
        println(call("grade", vec![int(7)])),
        println(call("pick", vec![fls(), int(3), int(9)])),
        s(StmtKind::Block(blk(vec![
            let_("inner", i32t(), int(1)),
            println(var("inner")),
        ]))),
        let_(
            "v",
            i32t(),
            add(cond(bin(Gt, var("total"), int(0)), int(1), int(2)), int(1)),
        ),
        println(var("v")),
        if_(
            bin(Gt, var("v"), int(100)),
            vec![s(StmtKind::Return(Some(int(1))))],
            None,
        ),
        ret(int(0)),
    ];
    Case {
        name: "control_flow",
        program: prog(vec![], vec![], vec![classify, grade, pick, main_fn(body)]),
        stdout: "25\n33\n0\n1\n2\n0\n1\n-1\n10\n20\n30\n9\n1\n2\n",
        end: End::Exit(0),
    }
}

fn structs_enums_consts() -> Case {
    use BinOp::*;
    let consts = vec![
        konst("N", usizet(), usz(3)),
        konst("LIMIT", Ty::Int(Int::I64), lit(100, Int::I64)),
        konst("FLAG", Ty::Bool, tru()),
        konst(
            "DOUBLE",
            Ty::Int(Int::I64),
            bin(Mul, var("LIMIT"), lit(2, Int::I64)),
        ),
    ];
    let types = vec![
        strukt(
            "P",
            vec![
                ("x", i32t()),
                ("a", Ty::Array(bt(i32t()), Len::Const("N".into()))),
            ],
        ),
        strukt(
            "Bag",
            vec![
                ("name", Ty::String),
                ("items", vect(i32t())),
                ("p", named("P")),
            ],
        ),
        enm(
            "Color",
            Int::I32,
            vec![("Red", 0), ("Green", 1), ("Blue", 5)],
        ),
        enm("Small", Int::U8, vec![("A", 1), ("B", 2)]),
    ];
    let color_code = func(
        "color_code",
        vec![("c", named("Color"))],
        i32t(),
        vec![s(StmtKind::Match {
            scrutinee: var("c"),
            arms: vec![
                Arm {
                    pats: vec![Pat::Variant {
                        enum_name: "Color".into(),
                        variant: "Red".into(),
                    }],
                    body: blk(vec![ret(int(1))]),
                },
                Arm {
                    pats: vec![
                        Pat::Variant {
                            enum_name: "Color".into(),
                            variant: "Green".into(),
                        },
                        Pat::Variant {
                            enum_name: "Color".into(),
                            variant: "Blue".into(),
                        },
                    ],
                    body: blk(vec![ret(int(2))]),
                },
            ],
            default: None,
        })],
    );
    let body = vec![
        let_(
            "p",
            named("P"),
            slit(
                "P",
                vec![
                    ("x", int(1)),
                    ("a", arr(i32t(), vec![int(1), int(2), int(3)])),
                ],
            ),
        ),
        assign(field(var("p"), "x"), add(field(var("p"), "x"), int(10))),
        assign(index(field(var("p"), "a"), usz(1)), int(20)),
        println(field(var("p"), "x")),
        println(index(field(var("p"), "a"), usz(1))),
        let_(
            "rep",
            Ty::Array(bt(i32t()), Len::Const("N".into())),
            e(ExprKind::ArrayRepeat {
                elem: i32t(),
                value: b(int(7)),
                len: Len::Const("N".into()),
            }),
        ),
        println(index(var("rep"), usz(2))),
        let_(
            "rep2",
            Ty::Array(bt(Ty::Int(Int::U8)), Len::Lit(4)),
            e(ExprKind::ArrayRepeat {
                elem: Ty::Int(Int::U8),
                value: b(lit(0, Int::U8)),
                len: Len::Lit(4),
            }),
        ),
        println(meth(var("rep2"), Method::Len, vec![])),
        let_(
            "bag",
            named("Bag"),
            slit(
                "Bag",
                vec![
                    ("name", string_from("bag")),
                    ("items", vecl(i32t(), vec![int(1), int(2)])),
                    ("p", var("p")),
                ],
            ),
        ),
        expr_s(meth(field(var("bag"), "items"), Method::Push, vec![int(3)])),
        println(meth(field(var("bag"), "items"), Method::Len, vec![])),
        println(field(var("bag"), "name")),
        println(field(field(var("bag"), "p"), "x")),
        let_("c", named("Color"), variant("Color", "Blue")),
        println(cast(Int::I32, var("c"))),
        println(call("color_code", vec![var("c")])),
        let_(
            "same",
            Ty::Bool,
            bin(Eq, var("c"), variant("Color", "Blue")),
        ),
        println(var("same")),
        let_("sm", named("Small"), variant("Small", "B")),
        println(cast(Int::I32, var("sm"))),
        s(StmtKind::Match {
            scrutinee: var("c"),
            arms: vec![Arm {
                pats: vec![Pat::Variant {
                    enum_name: "Color".into(),
                    variant: "Red".into(),
                }],
                body: blk(vec![print_str("red\n")]),
            }],
            default: Some(blk(vec![print_str("other\n")])),
        }),
        if_(var("FLAG"), vec![println(var("DOUBLE"))], None),
        let_(
            "big",
            Ty::Bool,
            bin(Lt, cast(Int::I64, field(var("p"), "x")), var("LIMIT")),
        ),
        println(var("big")),
        ret(int(0)),
    ];
    Case {
        name: "structs_enums_consts",
        program: prog(consts, types, vec![color_code, main_fn(body)]),
        stdout: "11\n20\n7\n4\n3\nbag\n11\n5\n2\ntrue\n2\nother\n200\ntrue\n",
        end: End::Exit(0),
    }
}

fn references_and_views() -> Case {
    let types = vec![strukt("P", vec![("x", i32t()), ("y", i32t())])];
    let fns = vec![
        func(
            "get_x",
            vec![("p", rf(named("P")))],
            i32t(),
            vec![ret(field(var("p"), "x"))],
        ),
        func(
            "set_x",
            vec![("p", rfm(named("P"))), ("v", i32t())],
            Ty::Unit,
            vec![assign(field(var("p"), "x"), var("v"))],
        ),
        func(
            "pass_on",
            vec![("p", rfm(named("P")))],
            Ty::Unit,
            vec![expr_s(call("set_x", vec![var("p"), int(7)]))],
        ),
        func(
            "read_ref",
            vec![("r", rf(i32t()))],
            i32t(),
            vec![ret(add(deref(var("r")), int(1)))],
        ),
        func(
            "write_ref",
            vec![("r", rfm(i32t()))],
            Ty::Unit,
            vec![assign(deref(var("r")), int(42))],
        ),
        func(
            "total",
            vec![("s", slice(i32t()))],
            i32t(),
            vec![
                let_("t", i32t(), int(0)),
                for_each(
                    "x",
                    i32t(),
                    ForEachKind::Ref,
                    var("s"),
                    vec![assign(var("t"), add(var("t"), deref(var("x"))))],
                ),
                ret(var("t")),
            ],
        ),
        func(
            "bump_all",
            vec![("s", slice_mut(i32t()))],
            Ty::Unit,
            vec![for_each(
                "x",
                i32t(),
                ForEachKind::Mut,
                var("s"),
                vec![assign(deref(var("x")), add(deref(var("x")), int(1)))],
            )],
        ),
        func(
            "tail_sum",
            vec![("s", slice(i32t()))],
            i32t(),
            vec![
                let_(
                    "rest",
                    slice(i32t()),
                    e(ExprKind::SliceFrom {
                        e: b(var("s")),
                        start: b(usz(1)),
                        mutable: false,
                    }),
                ),
                ret(call("total", vec![var("rest")])),
            ],
        ),
        func(
            "head_sum",
            vec![("s", slice(i32t()))],
            i32t(),
            vec![ret(call(
                "total",
                vec![e(ExprKind::SliceTo {
                    e: b(var("s")),
                    end: b(usz(2)),
                    mutable: false,
                })],
            ))],
        ),
        func(
            "bump_tail",
            vec![("s", slice_mut(i32t()))],
            Ty::Unit,
            vec![expr_s(call(
                "bump_all",
                vec![e(ExprKind::SliceFrom {
                    e: b(var("s")),
                    start: b(usz(1)),
                    mutable: true,
                })],
            ))],
        ),
        func(
            "name_len",
            vec![("t", Ty::Str)],
            usizet(),
            vec![ret(meth(var("t"), Method::Len, vec![]))],
        ),
        func(
            "word_len",
            vec![("t", Ty::Str)],
            usizet(),
            vec![
                let_("w", Ty::Str, var("t")),
                ret(meth(var("w"), Method::Len, vec![])),
            ],
        ),
    ];
    let body = vec![
        let_(
            "p",
            named("P"),
            slit("P", vec![("x", int(1)), ("y", int(2))]),
        ),
        expr_s(call("set_x", vec![borrow_mut(var("p")), int(5)])),
        println(call("get_x", vec![borrow(var("p"))])),
        expr_s(call("pass_on", vec![borrow_mut(var("p"))])),
        println(field(var("p"), "x")),
        let_("n", i32t(), int(1)),
        expr_s(call("write_ref", vec![borrow_mut(var("n"))])),
        println(call("read_ref", vec![borrow(var("n"))])),
        let_(
            "a",
            Ty::Array(bt(i32t()), Len::Lit(4)),
            arr(i32t(), vec![int(1), int(2), int(3), int(4)]),
        ),
        println(call("total", vec![borrow(var("a"))])),
        expr_s(call("bump_all", vec![borrow_mut(var("a"))])),
        println(call("total", vec![borrow(var("a"))])),
        expr_s(call("bump_tail", vec![borrow_mut(var("a"))])),
        println(call("total", vec![borrow(var("a"))])),
        println(call("tail_sum", vec![borrow(var("a"))])),
        println(call("head_sum", vec![borrow(var("a"))])),
        let_("v", vect(i32t()), vecl(i32t(), vec![int(10), int(20)])),
        println(call("total", vec![borrow(var("v"))])),
        for_each(
            "x",
            i32t(),
            ForEachKind::Copied,
            var("v"),
            vec![println(var("x"))],
        ),
        let_("s", Ty::String, string_from("hello")),
        println(call("name_len", vec![borrow(var("s"))])),
        println(call("name_len", vec![st("hi")])),
        let_("lv", Ty::Str, st("abc")),
        println(call("word_len", vec![var("lv")])),
        for_each(
            "q",
            i32t(),
            ForEachKind::Ref,
            var("a"),
            vec![expr_s(builtin(Builtin::Println, vec![var("q")]))],
        ),
        expr_s(builtin(Builtin::Println, vec![var("lv")])),
        ret(int(0)),
    ];
    let mut all = fns;
    all.push(main_fn(body));
    Case {
        name: "references_and_views",
        program: prog(vec![], types, all),
        stdout: "5\n7\n43\n10\n14\n17\n15\n6\n30\n10\n20\n5\n2\n3\n2\n4\n5\n6\nabc\n",
        end: End::Exit(0),
    }
}

fn vec_string_option() -> Case {
    use BinOp::*;
    let make = func(
        "make",
        vec![],
        vect(i32t()),
        vec![
            let_("v", vect(i32t()), vecl(i32t(), vec![])),
            expr_s(meth(var("v"), Method::Push, vec![int(1)])),
            expr_s(meth(var("v"), Method::Push, vec![int(2)])),
            ret(var("v")),
        ],
    );
    let longest = func(
        "longest",
        vec![("a", rf(Ty::String)), ("b", rf(Ty::String))],
        usizet(),
        vec![ret(cond(
            bin(
                Gt,
                meth(var("a"), Method::Len, vec![]),
                meth(var("b"), Method::Len, vec![]),
            ),
            meth(var("a"), Method::Len, vec![]),
            meth(var("b"), Method::Len, vec![]),
        ))],
    );
    let copy_of = func(
        "copy_of",
        vec![("s", rf(Ty::String))],
        Ty::String,
        vec![ret(clone(deref(var("s"))))],
    );
    let body = vec![
        let_("v", vect(i32t()), call("make", vec![])),
        println(meth(var("v"), Method::Len, vec![])),
        expr_s(meth(var("v"), Method::PopBack, vec![])),
        println(index(var("v"), usz(0))),
        println(meth(var("v"), Method::IsEmpty, vec![])),
        expr_s(meth(var("v"), Method::Clear, vec![])),
        println(meth(var("v"), Method::IsEmpty, vec![])),
        let_(
            "r",
            vect(Ty::Int(Int::U8)),
            e(ExprKind::VecRepeat {
                elem: Ty::Int(Int::U8),
                value: b(lit(9, Int::U8)),
                count: b(usz(3)),
            }),
        ),
        println(meth(var("r"), Method::Len, vec![])),
        println(index(var("r"), usz(2))),
        let_("w", vect(i32t()), mv(var("v"))),
        println(meth(var("w"), Method::Len, vec![])),
        let_("s", Ty::String, string_from("ab")),
        expr_s(meth(var("s"), Method::PushStr, vec![st("cd")])),
        let_("t", Ty::String, clone(var("s"))),
        expr_s(meth(var("s"), Method::PushStr, vec![borrow(var("t"))])),
        println(var("s")),
        expr_s(builtin(
            Builtin::Print,
            vec![meth(var("s"), Method::AsStr, vec![])],
        )),
        print_str("\n"),
        println(call("longest", vec![borrow(var("s")), borrow(var("t"))])),
        let_("o", Ty::Option(bt(i32t())), none(i32t())),
        println(meth(var("o"), Method::IsSome, vec![])),
        println(meth(var("o"), Method::UnwrapOr, vec![int(3)])),
        let_("o2", Ty::Option(bt(i32t())), some(int(4))),
        println(meth(var("o2"), Method::Unwrap, vec![])),
        let_("eq", Ty::Bool, bin(Eq, var("s"), var("t"))),
        println(var("eq")),
        let_("sv", Ty::Bool, bin(Eq, st("x"), st("x"))),
        println(var("sv")),
        let_(
            "nested",
            vect(vect(i32t())),
            vecl(vect(i32t()), vec![clone(var("w")), vecl(i32t(), vec![])]),
        ),
        println(meth(var("nested"), Method::Len, vec![])),
        let_("cp", Ty::String, call("copy_of", vec![borrow(var("t"))])),
        println(var("cp")),
        ret(int(0)),
    ];
    Case {
        name: "vec_string_option",
        program: prog(vec![], vec![], vec![make, longest, copy_of, main_fn(body)]),
        stdout:
            "2\n1\nfalse\ntrue\n3\n9\n0\nabcdabcd\nabcdabcd\n8\nfalse\n3\n4\nfalse\ntrue\n2\nabcd\n",
        end: End::Exit(0),
    }
}

fn divergence() -> Case {
    use BinOp::*;
    let must_positive = func(
        "must_positive",
        vec![("x", i32t())],
        i32t(),
        vec![
            if_(bin(Gt, var("x"), int(0)), vec![ret(var("x"))], None),
            expr_s(builtin(Builtin::Abort, vec![])),
        ],
    );
    let forever = func(
        "forever",
        vec![("x", i32t())],
        i32t(),
        vec![loop_(vec![if_(
            bin(Gt, var("x"), int(0)),
            vec![ret(var("x"))],
            None,
        )])],
    );
    let body = vec![
        println(call("must_positive", vec![int(3)])),
        println(call("forever", vec![int(2)])),
        ret(int(3)),
    ];
    Case {
        name: "divergence",
        program: prog(vec![], vec![], vec![must_positive, forever, main_fn(body)]),
        stdout: "3\n2\n",
        end: End::Exit(3),
    }
}

fn overflow_aborts() -> Case {
    let body = vec![
        let_("x", Ty::Int(Int::U8), lit(250, Int::U8)),
        println(var("x")),
        let_("y", Ty::Int(Int::U8), add(var("x"), lit(10, Int::U8))),
        println(var("y")),
        ret(int(0)),
    ];
    Case {
        name: "overflow_aborts",
        program: prog(vec![], vec![], vec![main_fn(body)]),
        stdout: "250\n",
        end: End::Abort,
    }
}

fn out_of_bounds_aborts() -> Case {
    let body = vec![
        let_("a", vect(i32t()), vecl(i32t(), vec![int(1)])),
        let_("i", usizet(), usz(3)),
        print_str("before\n"),
        println(index(var("a"), var("i"))),
        ret(int(0)),
    ];
    Case {
        name: "out_of_bounds_aborts",
        program: prog(vec![], vec![], vec![main_fn(body)]),
        stdout: "before\n",
        end: End::Abort,
    }
}

// ---- S1 -----------------------------------------------------------------

fn with_methods(t: TypeDef, ms: Vec<Function>, drop: Option<Block>) -> TypeDef {
    match t {
        TypeDef::Struct {
            name, fields, pos, ..
        } => TypeDef::Struct {
            name,
            fields,
            methods: ms,
            drop,
            pos,
        },
        t => t,
    }
}

fn method(
    name: &str,
    recv: Option<Receiver>,
    params: Vec<(&str, Ty)>,
    ret: Ty,
    body: Vec<Stmt>,
) -> Function {
    let mut f = func(name, params, ret, body);
    f.receiver = recv;
    f
}

fn self_ref() -> Expr {
    e(ExprKind::SelfRef)
}

fn mcall(recv: Expr, m: &str, args: Vec<Expr>) -> Expr {
    e(ExprKind::MethodCall {
        recv: b(recv),
        method: m.into(),
        args,
    })
}

fn acall(t: &str, f: &str, args: Vec<Expr>) -> Expr {
    e(ExprKind::AssocCall {
        ty: t.into(),
        func: f.into(),
        args,
    })
}

fn methods() -> Case {
    let counter = with_methods(
        strukt("Counter", vec![("n", i32t())]),
        vec![
            method(
                "new",
                None,
                vec![("start", i32t())],
                named("Counter"),
                vec![ret(slit("Counter", vec![("n", var("start"))]))],
            ),
            method(
                "get",
                Some(Receiver::Ref),
                vec![],
                i32t(),
                vec![ret(field(self_ref(), "n"))],
            ),
            method(
                "add",
                Some(Receiver::Mut),
                vec![("k", i32t())],
                Ty::Unit,
                vec![assign(
                    field(self_ref(), "n"),
                    add(field(self_ref(), "n"), var("k")),
                )],
            ),
            method(
                "twice",
                Some(Receiver::Ref),
                vec![],
                i32t(),
                vec![ret(bin(
                    BinOp::Mul,
                    mcall(self_ref(), "get", vec![]),
                    int(2),
                ))],
            ),
            method(
                "zero",
                None,
                vec![],
                named("Counter"),
                vec![ret(acall("Counter", "new", vec![int(0)]))],
            ),
        ],
        None,
    );
    let body = vec![
        let_("c", named("Counter"), acall("Counter", "new", vec![int(5)])),
        expr_s(mcall(var("c"), "add", vec![int(3)])),
        println(mcall(var("c"), "get", vec![])),
        println(mcall(var("c"), "twice", vec![])),
        let_("z", named("Counter"), acall("Counter", "zero", vec![])),
        println(mcall(var("z"), "get", vec![])),
        ret(int(0)),
    ];
    Case {
        name: "methods",
        program: prog(vec![], vec![counter], vec![main_fn(body)]),
        stdout: "8\n16\n0\n",
        end: End::Exit(0),
    }
}

fn boxes() -> Case {
    let unbox = |x: Expr| e(ExprKind::Unbox(b(x)));
    let box_new = |t: Ty, x: Expr| e(ExprKind::BoxNew { ty: t, e: b(x) });
    let types = vec![
        strukt("P", vec![("x", i32t())]),
        strukt(
            "Node",
            vec![
                ("val", i32t()),
                ("next", Ty::Option(bt(Ty::Boxed(bt(named("Node")))))),
            ],
        ),
    ];
    let body = vec![
        let_("bx", Ty::Boxed(bt(i32t())), box_new(i32t(), int(5))),
        println(unbox(var("bx"))),
        let_(
            "bp",
            Ty::Boxed(bt(named("P"))),
            box_new(named("P"), slit("P", vec![("x", int(1))])),
        ),
        assign(field(unbox(var("bp")), "x"), int(9)),
        println(field(unbox(var("bp")), "x")),
        let_("pv", named("P"), unbox(var("bp"))),
        println(field(var("pv"), "x")),
        let_(
            "n2",
            named("Node"),
            slit(
                "Node",
                vec![
                    ("val", int(2)),
                    ("next", none(Ty::Boxed(bt(named("Node"))))),
                ],
            ),
        ),
        let_(
            "n1",
            named("Node"),
            slit(
                "Node",
                vec![
                    ("val", int(1)),
                    ("next", some(box_new(named("Node"), mv(var("n2"))))),
                ],
            ),
        ),
        println(field(var("n1"), "val")),
        println(meth(field(var("n1"), "next"), Method::IsSome, vec![])),
        ret(int(0)),
    ];
    Case {
        name: "boxes",
        program: prog(vec![], types, vec![main_fn(body)]),
        stdout: "5\n9\n9\n1\ntrue\n",
        end: End::Exit(0),
    }
}

fn results() -> Case {
    let rt = Ty::Result(bt(i32t()), bt(i32t()));
    let safe_div = func(
        "safe_div",
        vec![("a", i32t()), ("b", i32t())],
        rt.clone(),
        vec![
            if_(
                bin(BinOp::Eq, var("b"), int(0)),
                vec![ret(e(ExprKind::Err_(b(int(-1)))))],
                None,
            ),
            ret(e(ExprKind::Ok_ {
                ty: rt.clone(),
                e: b(bin(BinOp::Div, var("a"), var("b"))),
            })),
        ],
    );
    let body = vec![
        let_("r", rt.clone(), call("safe_div", vec![int(10), int(2)])),
        println(meth(var("r"), Method::IsOk, vec![])),
        println(meth(var("r"), Method::Unwrap, vec![])),
        let_("er", rt.clone(), call("safe_div", vec![int(1), int(0)])),
        println(meth(var("er"), Method::IsOk, vec![])),
        println(meth(var("er"), Method::UnwrapErr, vec![])),
        ret(int(0)),
    ];
    Case {
        name: "results",
        program: prog(vec![], vec![], vec![safe_div, main_fn(body)]),
        stdout: "true\n5\nfalse\n-1\n",
        end: End::Exit(0),
    }
}

fn sums() -> Case {
    let types = vec![
        strukt("Circle", vec![("r", i32t())]),
        strukt("Square", vec![("s", i32t())]),
        TypeDef::Sum {
            name: "Shape".into(),
            variants: vec!["Circle".into(), "Square".into()],
            pos: Pos::default(),
        },
    ];
    let sum_lit = |v: &str, x: Expr| {
        e(ExprKind::SumLit {
            sum: "Shape".into(),
            variant: v.into(),
            e: b(x),
        })
    };
    let area = func(
        "area",
        vec![("sh", rf(named("Shape")))],
        i32t(),
        vec![s(StmtKind::MatchSum {
            scrutinee: var("sh"),
            arms: vec![
                SumArm {
                    variant: "Circle".into(),
                    binding: "c".into(),
                    body: blk(vec![ret(bin(
                        BinOp::Mul,
                        bin(BinOp::Mul, int(3), field(var("c"), "r")),
                        field(var("c"), "r"),
                    ))]),
                },
                SumArm {
                    variant: "Square".into(),
                    binding: "q".into(),
                    body: blk(vec![ret(bin(
                        BinOp::Mul,
                        field(var("q"), "s"),
                        field(var("q"), "s"),
                    ))]),
                },
            ],
        })],
    );
    let body = vec![
        let_(
            "a",
            named("Shape"),
            sum_lit("Circle", slit("Circle", vec![("r", int(2))])),
        ),
        println(call("area", vec![borrow(var("a"))])),
        let_(
            "sq",
            named("Shape"),
            sum_lit("Square", slit("Square", vec![("s", int(3))])),
        ),
        println(call("area", vec![borrow(var("sq"))])),
        s(StmtKind::MatchSum {
            scrutinee: var("a"),
            arms: vec![
                SumArm {
                    variant: "Square".into(),
                    binding: "q".into(),
                    body: blk(vec![print_str("square\n")]),
                },
                SumArm {
                    variant: "Circle".into(),
                    binding: "c".into(),
                    body: blk(vec![println(field(var("c"), "r"))]),
                },
            ],
        }),
        ret(int(0)),
    ];
    Case {
        name: "sums",
        program: prog(vec![], types, vec![area, main_fn(body)]),
        stdout: "12\n9\n2\n",
        end: End::Exit(0),
    }
}

fn generics() -> Case {
    let t = || Ty::Param("T".into());
    let mut biggest = func(
        "biggest",
        vec![("a", t()), ("b", t())],
        t(),
        vec![ret(cond(
            bin(BinOp::Gt, var("a"), var("b")),
            var("a"),
            var("b"),
        ))],
    );
    biggest.generics = vec![("T".into(), vec![Bound::Integer])];
    let mut add3 = func(
        "add3",
        vec![("a", t()), ("b", t()), ("c", t())],
        t(),
        vec![ret(add(add(var("a"), var("b")), var("c")))],
    );
    add3.generics = vec![("T".into(), vec![Bound::Integer])];
    let mut first = func(
        "first",
        vec![("x", t()), ("y", t())],
        t(),
        vec![if_(fls(), vec![ret(var("y"))], None), ret(var("x"))],
    );
    first.generics = vec![("T".into(), vec![Bound::Copy])];
    let body = vec![
        println(call("biggest", vec![int(3), int(9)])),
        println(call("biggest", vec![lit(5, Int::U8), lit(2, Int::U8)])),
        println(call(
            "add3",
            vec![lit(1, Int::I64), lit(2, Int::I64), lit(3, Int::I64)],
        )),
        println(call("first", vec![int(7), int(8)])),
        ret(int(0)),
    ];
    Case {
        name: "generics",
        program: prog(vec![], vec![], vec![biggest, add3, first, main_fn(body)]),
        stdout: "9\n5\n6\n7\n",
        end: End::Exit(0),
    }
}

fn closures() -> Case {
    let body = vec![
        let_("k", i32t(), int(10)),
        let_(
            "f",
            Ty::Closure,
            e(ExprKind::Closure {
                params: vec![Param {
                    name: "x".into(),
                    ty: i32t(),
                }],
                ret: i32t(),
                body: blk(vec![ret(add(var("x"), var("k")))]),
            }),
        ),
        println(e(ExprKind::CallLocal {
            func: "f".into(),
            args: vec![int(1)],
        })),
        let_(
            "g",
            Ty::Closure,
            e(ExprKind::Closure {
                params: vec![],
                ret: Ty::Unit,
                body: blk(vec![print_str("hi\n")]),
            }),
        ),
        expr_s(e(ExprKind::CallLocal {
            func: "g".into(),
            args: vec![],
        })),
        ret(int(0)),
    ];
    Case {
        name: "closures",
        program: prog(vec![], vec![], vec![main_fn(body)]),
        stdout: "11\nhi\n",
        end: End::Exit(0),
    }
}

fn drops() -> Case {
    let guard = with_methods(
        strukt("Guard", vec![("id", i32t())]),
        vec![],
        Some(blk(vec![
            print_str("drop "),
            println(field(self_ref(), "id")),
        ])),
    );
    let body = vec![
        let_("a", named("Guard"), slit("Guard", vec![("id", int(1))])),
        s(StmtKind::Block(blk(vec![
            let_("g2", named("Guard"), slit("Guard", vec![("id", int(2))])),
            print_str("inner\n"),
        ]))),
        print_str("outer\n"),
        println(field(var("a"), "id")),
        ret(int(0)),
    ];
    Case {
        name: "drops",
        program: prog(vec![], vec![guard], vec![main_fn(body)]),
        stdout: "inner\ndrop 2\nouter\n1\ndrop 1\n",
        end: End::Exit(0),
    }
}

fn moves() -> Case {
    let types = vec![strukt("Holder", vec![("items", vect(i32t()))])];
    let consume = func(
        "consume",
        vec![("v", vect(i32t()))],
        usizet(),
        vec![ret(meth(var("v"), Method::Len, vec![]))],
    );
    let build = func(
        "build",
        vec![("v", vect(i32t()))],
        named("Holder"),
        vec![ret(slit("Holder", vec![("items", mv(var("v")))]))],
    );
    let body = vec![
        let_(
            "v",
            vect(i32t()),
            vecl(i32t(), vec![int(1), int(2), int(3)]),
        ),
        let_("w", vect(i32t()), clone(var("v"))),
        println(call("consume", vec![mv(var("w"))])),
        let_("h", named("Holder"), call("build", vec![mv(var("v"))])),
        println(meth(field(var("h"), "items"), Method::Len, vec![])),
        let_("s0", Ty::String, string_from("x")),
        let_("t", Ty::String, mv(var("s0"))),
        println(var("t")),
        let_("o", Ty::Option(bt(Ty::String)), some(mv(var("t")))),
        println(meth(var("o"), Method::IsSome, vec![])),
        ret(int(0)),
    ];
    Case {
        name: "moves",
        program: prog(vec![], types, vec![consume, build, main_fn(body)]),
        stdout: "3\n3\nx\ntrue\n",
        end: End::Exit(0),
    }
}

fn cases() -> Vec<Case> {
    vec![
        literals_and_operators(),
        control_flow(),
        structs_enums_consts(),
        references_and_views(),
        vec_string_option(),
        divergence(),
        overflow_aborts(),
        out_of_bounds_aborts(),
        methods(),
        boxes(),
        results(),
        sums(),
        generics(),
        closures(),
        drops(),
        moves(),
    ]
}

#[test]
fn every_case_is_accepted_by_the_checker() {
    for c in cases() {
        let f = check::check(&c.program, c.name);
        assert!(f.is_empty(), "{}: {f:#?}", c.name);
    }
}

#[test]
fn parse_inverts_print_and_print_is_a_fixed_point() {
    for c in cases() {
        let printed = rust_print::print(&c.program);
        let back = match rust_parse::parse(&printed, c.name) {
            Ok(p) => p,
            Err(f) => panic!("{}: {f:#?}\n{printed}", c.name),
        };
        assert_eq!(back, c.program, "{}:\n{printed}", c.name);
        assert_eq!(rust_print::print(&back), printed, "{}", c.name);
    }
}

#[test]
fn printed_rust_has_no_unsafe() {
    for c in cases() {
        let printed = rust_print::print(&c.program);
        let tokens: proc_macro2::TokenStream = printed.parse().expect("tokens");
        fn walk(ts: proc_macro2::TokenStream) -> bool {
            ts.into_iter().any(|t| match t {
                proc_macro2::TokenTree::Ident(i) => i == "unsafe",
                proc_macro2::TokenTree::Group(g) => walk(g.stream()),
                _ => false,
            })
        }
        assert!(!walk(tokens), "{}", c.name);
        assert!(!printed.contains("unsafe"), "{}", c.name);
        assert_eq!(printed.matches("#![allow(").count(), 1, "{}", c.name);
        assert!(!printed.contains("#[allow"), "{}", c.name);
    }
}

/// Builds `src` with rustc next to the runtime and runs it.
fn build_and_run(name: &str, src: &str) -> (String, End) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("rust_roundtrip_{name}"));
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
    let end = match (run.status.code(), run.status.signal()) {
        (Some(c), _) => End::Exit(c),
        (None, Some(6)) => End::Abort,
        (None, s) => panic!("{name}: killed by signal {s:?}"),
    };
    (String::from_utf8_lossy(&run.stdout).into_owned(), end)
}

#[test]
fn printed_rust_builds_and_behaves() {
    let cs = cases();
    std::thread::scope(|scope| {
        let handles: Vec<_> = cs
            .iter()
            .map(|c| {
                scope.spawn(move || {
                    let src = rust_print::print(&c.program);
                    let (stdout, end) = build_and_run(c.name, &src);
                    assert_eq!(stdout, c.stdout, "{}: stdout\n{src}", c.name);
                    assert_eq!(end, c.end, "{}: end", c.name);
                })
            })
            .collect();
        for h in handles {
            if let Err(e) = h.join() {
                std::panic::resume_unwind(e);
            }
        }
    });
}
