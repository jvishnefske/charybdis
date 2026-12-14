//! S0 programs built directly as core trees, shared by the test files that
//! exercise the C++ side of the bijection: `cxx_print_run` prints, builds
//! and runs each one; the importer's round-trip test checks
//! `import(print(p)) == p` on the same trees.
//!
//! Every tree follows the importer's conventions exactly (literals typed by
//! context, explicit `Borrow` / `Deref` / `Clone`, `None_` holding the
//! option type, `main` ending in `return 0`), and the programs together use
//! every S0 construct of `core.rs`. `stdout` and `exit` are what the program
//! does when built with clang++ and run; `exit` is negative for "killed by
//! that signal" (-6: SIGABRT).

use charybdis_cxx::core::*;

/// A complete program and how it ends.
pub struct Fixture {
    /// A short name, used for file names and failure messages.
    pub name: &'static str,
    /// The core tree.
    pub program: Program,
    /// Exactly the bytes the program writes to stdout.
    pub stdout: &'static str,
    /// The exit code, or minus the signal that kills it.
    pub exit: i32,
}

// ---- Expressions ----------------------------------------------------------

fn x(k: ExprKind) -> Expr {
    Expr::new(k)
}

fn bx(e: Expr) -> Box<Expr> {
    Box::new(e)
}

/// An integer literal of type `ty`.
pub fn int(v: i128, ty: Int) -> Expr {
    x(ExprKind::Int { value: v, ty })
}

/// An `i32` literal.
pub fn i32_(v: i128) -> Expr {
    int(v, Int::I32)
}

/// A `usize` literal.
pub fn usz(v: i128) -> Expr {
    int(v, Int::Usize)
}

/// `true` / `false`.
pub fn bool_(b: bool) -> Expr {
    x(ExprKind::Bool(b))
}

/// A string literal (unescaped content).
pub fn str_(s: &str) -> Expr {
    x(ExprKind::Str(s.into()))
}

/// A variable.
pub fn var(n: &str) -> Expr {
    x(ExprKind::Var(n.into()))
}

/// A unary operator.
pub fn unary(op: UnOp, e: Expr) -> Expr {
    x(ExprKind::Unary { op, e: bx(e) })
}

/// Logical not.
pub fn not(e: Expr) -> Expr {
    unary(UnOp::Not, e)
}

/// A binary operator.
pub fn bin(op: BinOp, l: Expr, r: Expr) -> Expr {
    x(ExprKind::Binary {
        op,
        l: bx(l),
        r: bx(r),
    })
}

/// `l + r`.
pub fn add(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Add, l, r)
}

/// `l - r`.
pub fn sub(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Sub, l, r)
}

/// `l * r`.
pub fn mul(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Mul, l, r)
}

/// `l == r`.
pub fn eq(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Eq, l, r)
}

/// `l < r`.
pub fn lt(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Lt, l, r)
}

/// `l && r`.
pub fn and(l: Expr, r: Expr) -> Expr {
    bin(BinOp::And, l, r)
}

/// `l || r`.
pub fn or(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Or, l, r)
}

/// `e as ty` / `static_cast<ty>(e)`.
pub fn cast(ty: Int, e: Expr) -> Expr {
    x(ExprKind::Cast {
        kind: CastKind::As,
        ty,
        e: bx(e),
    })
}

/// `ty::try_from(e).unwrap()` / `cb::narrow<ty>(e)`.
pub fn checked(ty: Int, e: Expr) -> Expr {
    x(ExprKind::Cast {
        kind: CastKind::Checked,
        ty,
        e: bx(e),
    })
}

/// A call of a function of the program.
pub fn call(f: &str, args: Vec<Expr>) -> Expr {
    x(ExprKind::Call {
        func: f.into(),
        args,
    })
}

/// A built-in method.
pub fn method(recv: Expr, m: Method, args: Vec<Expr>) -> Expr {
    x(ExprKind::Method {
        recv: bx(recv),
        m,
        args,
    })
}

/// `&e`.
pub fn borrow(e: Expr) -> Expr {
    x(ExprKind::Borrow {
        mutable: false,
        e: bx(e),
    })
}

/// `&mut e`.
pub fn borrow_mut(e: Expr) -> Expr {
    x(ExprKind::Borrow {
        mutable: true,
        e: bx(e),
    })
}

/// `*e`.
pub fn deref(e: Expr) -> Expr {
    x(ExprKind::Deref(bx(e)))
}

/// `e.name`.
pub fn field(e: Expr, name: &str) -> Expr {
    x(ExprKind::Field {
        e: bx(e),
        name: name.into(),
    })
}

/// `e[i]`.
pub fn index(e: Expr, i: Expr) -> Expr {
    x(ExprKind::Index {
        e: bx(e),
        idx: bx(i),
    })
}

/// `&s[a..]` / `s.subspan(a)`.
pub fn slice_from(e: Expr, start: Expr, mutable: bool) -> Expr {
    x(ExprKind::SliceFrom {
        e: bx(e),
        start: bx(start),
        mutable,
    })
}

/// `&s[..n]` / `s.first(n)`.
pub fn slice_to(e: Expr, end: Expr, mutable: bool) -> Expr {
    x(ExprKind::SliceTo {
        e: bx(e),
        end: bx(end),
        mutable,
    })
}

/// `e.clone()`.
pub fn clone(e: Expr) -> Expr {
    x(ExprKind::Clone(bx(e)))
}

/// A struct literal, fields in declaration order.
pub fn struct_lit(name: &str, fields: Vec<(&str, Expr)>) -> Expr {
    x(ExprKind::StructLit {
        name: name.into(),
        fields: fields.into_iter().map(|(n, e)| (n.into(), e)).collect(),
    })
}

/// `[a, b, ..]`.
pub fn array_lit(elem: Ty, elems: Vec<Expr>) -> Expr {
    x(ExprKind::ArrayLit { elem, elems })
}

/// `[v; n]`.
pub fn array_repeat(elem: Ty, value: Expr, len: Len) -> Expr {
    x(ExprKind::ArrayRepeat {
        elem,
        value: bx(value),
        len,
    })
}

/// `vec![a, b, ..]`.
pub fn vec_lit(elem: Ty, elems: Vec<Expr>) -> Expr {
    x(ExprKind::VecLit { elem, elems })
}

/// `vec![v; n]`.
pub fn vec_repeat(elem: Ty, value: Expr, count: Expr) -> Expr {
    x(ExprKind::VecRepeat {
        elem,
        value: bx(value),
        count: bx(count),
    })
}

/// `String::from(e)`.
pub fn string_from(e: Expr) -> Expr {
    x(ExprKind::StringFrom(bx(e)))
}

/// `String::from("lit")`.
pub fn sf(s: &str) -> Expr {
    string_from(str_(s))
}

/// `None` of type `Option<inner>`.
pub fn none(inner: Ty) -> Expr {
    x(ExprKind::None_(opt_t(inner)))
}

/// `Some(e)`.
pub fn some(e: Expr) -> Expr {
    x(ExprKind::Some_(bx(e)))
}

/// `E::V`.
pub fn variant(e: &str, v: &str) -> Expr {
    x(ExprKind::Variant {
        enum_name: e.into(),
        variant: v.into(),
    })
}

/// `c ? t : f`.
pub fn cond(c: Expr, t: Expr, f: Expr) -> Expr {
    x(ExprKind::Cond {
        c: bx(c),
        t: bx(t),
        f: bx(f),
    })
}

// ---- Statements -----------------------------------------------------------

fn s(k: StmtKind) -> Stmt {
    Stmt::new(k)
}

fn blk(stmts: Vec<Stmt>) -> Block {
    Block { stmts }
}

/// `let name: ty = init;`.
pub fn let_(name: &str, ty: Ty, init: Expr) -> Stmt {
    s(StmtKind::Let {
        name: name.into(),
        ty,
        init,
    })
}

/// `place = value;`.
pub fn assign(place: Expr, value: Expr) -> Stmt {
    s(StmtKind::Assign { place, value })
}

/// `e;`.
pub fn expr_s(e: Expr) -> Stmt {
    s(StmtKind::Expr(e))
}

/// `cb::println(arg);` with `arg` as given (a view or a literal string).
pub fn println(arg: Expr) -> Stmt {
    expr_s(x(ExprKind::Builtin {
        f: Builtin::Println,
        args: vec![arg],
    }))
}

/// `cb::println(&arg);`: `arg` an owned value, borrowed.
pub fn println_b(arg: Expr) -> Stmt {
    println(borrow(arg))
}

/// `cb::print(arg);`.
pub fn print(arg: Expr) -> Stmt {
    expr_s(x(ExprKind::Builtin {
        f: Builtin::Print,
        args: vec![arg],
    }))
}

/// `cb::print(&arg);`.
pub fn print_b(arg: Expr) -> Stmt {
    print(borrow(arg))
}

/// `cb::abort();`.
pub fn abort() -> Stmt {
    expr_s(x(ExprKind::Builtin {
        f: Builtin::Abort,
        args: vec![],
    }))
}

/// `if c { then }`.
pub fn if_(c: Expr, then: Vec<Stmt>) -> Stmt {
    s(StmtKind::If {
        cond: c,
        then: blk(then),
        els: None,
    })
}

/// `if c { then } else { els }`.
pub fn if_else(c: Expr, then: Vec<Stmt>, els: Vec<Stmt>) -> Stmt {
    s(StmtKind::If {
        cond: c,
        then: blk(then),
        els: Some(blk(els)),
    })
}

/// `while c { body }`.
pub fn while_(c: Expr, body: Vec<Stmt>) -> Stmt {
    s(StmtKind::While {
        cond: c,
        body: blk(body),
    })
}

/// `loop { body }`.
pub fn loop_(body: Vec<Stmt>) -> Stmt {
    s(StmtKind::Loop { body: blk(body) })
}

/// `for v in start..end { body }`.
pub fn for_range(v: &str, ty: Int, start: Expr, end: Expr, body: Vec<Stmt>) -> Stmt {
    s(StmtKind::ForRange {
        var: v.into(),
        ty,
        start,
        end,
        body: blk(body),
    })
}

/// A `for` over the elements of a container.
pub fn for_each(v: &str, elem: Ty, kind: ForEachKind, iter: Expr, body: Vec<Stmt>) -> Stmt {
    s(StmtKind::ForEach {
        var: v.into(),
        elem,
        kind,
        iter,
        body: blk(body),
    })
}

/// `match scrutinee { arms, _ => default }`.
pub fn match_(scrutinee: Expr, arms: Vec<Arm>, default: Option<Vec<Stmt>>) -> Stmt {
    s(StmtKind::Match {
        scrutinee,
        arms,
        default: default.map(blk),
    })
}

/// An arm with one or more patterns.
pub fn arm(pats: Vec<Pat>, body: Vec<Stmt>) -> Arm {
    Arm {
        pats,
        body: blk(body),
    }
}

/// An integer pattern.
pub fn pint(v: i128) -> Pat {
    Pat::Int(v)
}

/// A variant pattern.
pub fn pvar(e: &str, v: &str) -> Pat {
    Pat::Variant {
        enum_name: e.into(),
        variant: v.into(),
    }
}

/// `break;`.
pub fn brk() -> Stmt {
    s(StmtKind::Break)
}

/// `continue;`.
pub fn cont() -> Stmt {
    s(StmtKind::Continue)
}

/// `return e;`.
pub fn ret(e: Expr) -> Stmt {
    s(StmtKind::Return(Some(e)))
}

/// `return;`.
pub fn ret_unit() -> Stmt {
    s(StmtKind::Return(None))
}

/// `{ stmts }`.
pub fn block(stmts: Vec<Stmt>) -> Stmt {
    s(StmtKind::Block(blk(stmts)))
}

// ---- Types ----------------------------------------------------------------

/// An integer type.
pub fn ti(i: Int) -> Ty {
    Ty::Int(i)
}

/// `Vec<t>`.
pub fn vec_t(t: Ty) -> Ty {
    Ty::Vec(Box::new(t))
}

/// `[t; n]`.
pub fn arr_t(t: Ty, n: Len) -> Ty {
    Ty::Array(Box::new(t), n)
}

/// `&[t]` / `&mut [t]`.
pub fn slice_t(t: Ty, mutable: bool) -> Ty {
    Ty::Slice {
        elem: Box::new(t),
        mutable,
    }
}

/// `&t` / `&mut t`.
pub fn ref_t(t: Ty, mutable: bool) -> Ty {
    Ty::Ref {
        inner: Box::new(t),
        mutable,
    }
}

/// `Option<t>`.
pub fn opt_t(t: Ty) -> Ty {
    Ty::Option(Box::new(t))
}

/// A struct or enum by name.
pub fn named(n: &str) -> Ty {
    Ty::Named(n.into())
}

// ---- Items ----------------------------------------------------------------

/// A parameter.
pub fn param(n: &str, ty: Ty) -> Param {
    Param { name: n.into(), ty }
}

/// A function.
pub fn func(name: &str, params: Vec<Param>, ret: Ty, body: Vec<Stmt>) -> Function {
    Function {
        name: name.into(),
        generics: vec![],
        receiver: None,
        params,
        ret,
        body: blk(body),
        pos: Pos::default(),
    }
}

/// `int main() { body; return 0; }`.
pub fn main_fn(mut body: Vec<Stmt>) -> Function {
    body.push(ret(i32_(0)));
    func("main", vec![], ti(Int::I32), body)
}

/// A struct (S0: no methods, no destructor).
pub fn struct_def(name: &str, fields: Vec<(&str, Ty)>) -> TypeDef {
    TypeDef::Struct {
        name: name.into(),
        fields: fields
            .into_iter()
            .map(|(n, ty)| Field { name: n.into(), ty })
            .collect(),
        methods: vec![],
        drop: None,
        pos: Pos::default(),
    }
}

/// An `enum class`.
pub fn enum_def(name: &str, repr: Int, variants: Vec<(&str, i128)>) -> TypeDef {
    TypeDef::Enum {
        name: name.into(),
        repr,
        variants: variants.into_iter().map(|(n, v)| (n.into(), v)).collect(),
        pos: Pos::default(),
    }
}

/// A named constant.
pub fn const_def(name: &str, ty: Ty, value: Expr) -> Const {
    Const {
        name: name.into(),
        ty,
        value,
        pos: Pos::default(),
    }
}

/// A program.
pub fn program(consts: Vec<Const>, types: Vec<TypeDef>, fns: Vec<Function>) -> Program {
    Program { consts, types, fns }
}

fn fx(name: &'static str, program: Program, stdout: &'static str) -> Fixture {
    Fixture {
        name,
        program,
        stdout,
        exit: 0,
    }
}

// ---- The programs ---------------------------------------------------------

const I8: Int = Int::I8;
const I16: Int = Int::I16;
const I32: Int = Int::I32;
const I64: Int = Int::I64;
const U8: Int = Int::U8;
const U16: Int = Int::U16;
const U32: Int = Int::U32;
const U64: Int = Int::U64;
const USIZE: Int = Int::Usize;

/// Every S0 program, each with what it prints and how it ends.
pub fn s0_programs() -> Vec<Fixture> {
    vec![
        literals(),
        arithmetic(),
        logic(),
        casts(),
        wrapping(),
        functions(),
        spans(),
        strings(),
        vectors(),
        options(),
        structs(),
        arrays_consts(),
        enums(),
        control_flow(),
        match_int(),
        refs_foreach(),
        recursion(),
        abort_after_output(),
    ]
}

/// Literals of every integer type (negative values, each signed MIN, the
/// maxima), `bool`, strings with every escape, `print` without newline.
fn literals() -> Fixture {
    let vars: [(&str, Int, i128); 14] = [
        ("a", I8, -5),
        ("b", I8, I8.min()),
        ("c", I8, 127),
        ("d", I16, -300),
        ("e", I16, I16.min()),
        ("f", I32, -70000),
        ("g", I32, I32.min()),
        ("h", I64, -5_000_000_000),
        ("i", I64, I64.min()),
        ("j", U8, 255),
        ("k", U16, 65535),
        ("l", U32, 4_000_000_000),
        ("m", U64, U64.max()),
        ("n", USIZE, 12),
    ];
    let mut body: Vec<Stmt> = vars
        .iter()
        .map(|(n, t, v)| let_(n, ti(*t), int(*v, *t)))
        .collect();
    body.extend(vars.iter().map(|(n, _, _)| println_b(var(n))));
    body.extend([
        println_b(i32_(42)),
        println_b(bool_(true)),
        println_b(bool_(false)),
        println(str_("hi\tthere \"q\" back\\slash")),
        print_b(int(7, I64)),
        println(str_("")),
        println_b(int(0, U16)),
        println_b(int(1, U64)),
    ]);
    fx(
        "literals",
        program(vec![], vec![], vec![main_fn(body)]),
        "-5\n-128\n127\n-300\n-32768\n-70000\n-2147483648\n-5000000000\n\
         -9223372036854775808\n255\n65535\n4000000000\n18446744073709551615\n12\n\
         42\ntrue\nfalse\nhi\tthere \"q\" back\\slash\n7\n0\n1\n",
    )
}

/// Every arithmetic and bitwise helper, `Neg`, `BitNot`, `Not`, on several
/// widths, negative division and remainder, nested helpers.
fn arithmetic() -> Fixture {
    let body = vec![
        let_("x", ti(I32), i32_(17)),
        let_("y", ti(I32), i32_(-5)),
        println_b(add(var("x"), var("y"))),
        println_b(sub(var("x"), var("y"))),
        println_b(mul(var("x"), var("y"))),
        println_b(bin(BinOp::Div, var("x"), var("y"))),
        println_b(bin(BinOp::Rem, var("x"), var("y"))),
        println_b(bin(BinOp::Div, var("y"), i32_(2))),
        println_b(bin(BinOp::Rem, var("y"), i32_(2))),
        println_b(bin(BinOp::BitAnd, var("x"), i32_(12))),
        println_b(bin(BinOp::BitOr, var("x"), i32_(12))),
        println_b(bin(BinOp::BitXor, var("x"), i32_(5))),
        println_b(bin(BinOp::Shl, var("x"), int(3, U32))),
        println_b(bin(BinOp::Shr, var("y"), int(1, U32))),
        println_b(unary(UnOp::Neg, var("x"))),
        println_b(unary(UnOp::BitNot, var("x"))),
        println_b(add(mul(var("x"), i32_(2)), sub(var("y"), i32_(1)))),
        let_("u", ti(U8), int(200, U8)),
        println_b(unary(UnOp::BitNot, var("u"))),
        println_b(add(var("u"), int(55, U8))),
        println_b(bin(BinOp::Shr, var("u"), i32_(4))),
        let_("w", ti(U64), int(1, U64)),
        println_b(bin(BinOp::Shl, var("w"), int(40, U32))),
        let_("big", ti(I64), int(3_000_000_000, I64)),
        println_b(mul(var("big"), int(3, I64))),
        let_("t", Ty::Bool, bool_(true)),
        println_b(not(var("t"))),
        let_("sz", ti(USIZE), usz(10)),
        println_b(bin(BinOp::Rem, var("sz"), usz(4))),
        let_("h", ti(I16), int(-300, I16)),
        println_b(bin(BinOp::Div, var("h"), int(7, I16))),
        println_b(unary(UnOp::Neg, var("h"))),
        let_("q", ti(U16), int(40000, U16)),
        println_b(sub(var("q"), int(1, U16))),
        let_("r", ti(U32), int(7, U32)),
        println_b(bin(BinOp::BitXor, var("r"), int(2, U32))),
        let_("v", ti(I8), int(-100, I8)),
        println_b(sub(var("v"), int(28, I8))),
    ];
    fx(
        "arithmetic",
        program(vec![], vec![], vec![main_fn(body)]),
        "12\n22\n-85\n-3\n2\n-2\n-1\n0\n29\n20\n136\n-3\n-17\n-18\n28\n\
         55\n255\n12\n1099511627776\n9000000000\nfalse\n2\n-42\n300\n39999\n5\n-128\n",
    )
}

/// Comparisons, `&&`, `||`, `!` and `?:` nested so that the printer must
/// parenthesise: `!(a && b)`, `(a || b) && c`, `a == (x < y)`, a `?:` as an
/// operand of a comparison and of a helper, a chained `?:`.
fn logic() -> Fixture {
    let (a, b, c) = (|| var("a"), || var("b"), || var("c"));
    let (xv, y, z) = (|| var("x"), || var("y"), || var("z"));
    let body = vec![
        let_("a", Ty::Bool, bool_(true)),
        let_("b", Ty::Bool, bool_(false)),
        let_("c", Ty::Bool, bool_(true)),
        let_("x", ti(I32), i32_(1)),
        let_("y", ti(I32), i32_(2)),
        let_("z", ti(I32), i32_(3)),
        println_b(not(and(a(), b()))),
        println_b(and(or(a(), b()), c())),
        println_b(or(a(), and(b(), c()))),
        println_b(eq(a(), lt(xv(), y()))),
        println_b(eq(lt(xv(), y()), lt(y(), z()))),
        println_b(eq(cond(a(), xv(), y()), i32_(1))),
        println_b(add(cond(b(), xv(), y()), z())),
        println_b(cond(or(a(), b()), xv(), cond(b(), y(), z()))),
        println_b(bin(BinOp::Ne, xv(), y())),
        println_b(bin(BinOp::Le, y(), y())),
        println_b(bin(BinOp::Gt, xv(), z())),
        println_b(bin(BinOp::Ge, z(), xv())),
        println_b(or(not(a()), b())),
        println_b(not(eq(xv(), y()))),
        println_b(and(lt(xv(), y()), bin(BinOp::Ne, y(), z()))),
        println_b(bin(BinOp::Ne, eq(xv(), i32_(1)), b())),
        println_b(lt(i32_(-4), xv())),
        println_b(cond(lt(xv(), y()), bool_(false), c())),
    ];
    fx(
        "logic",
        program(vec![], vec![], vec![main_fn(body)]),
        "true\ntrue\ntrue\ntrue\ntrue\ntrue\n5\n1\ntrue\ntrue\nfalse\ntrue\nfalse\n\
         true\ntrue\ntrue\ntrue\nfalse\n",
    )
}

/// `static_cast` (truncation, sign change, from `bool`) and `cb::narrow`.
fn casts() -> Fixture {
    let body = vec![
        let_("n", ti(I32), i32_(-1)),
        println_b(cast(U8, var("n"))),
        let_("big", ti(U64), int(4_294_967_301, U64)),
        println_b(cast(U32, var("big"))),
        let_("t", Ty::Bool, bool_(true)),
        println_b(cast(I32, var("t"))),
        let_("m", ti(I32), i32_(200)),
        println_b(checked(U8, var("m"))),
        let_("s", ti(USIZE), usz(7)),
        println_b(cast(I64, var("s"))),
        println_b(checked(I16, cast(I64, var("n")))),
        let_("c", ti(I8), int(I8.min(), I8)),
        println_b(cast(I32, var("c"))),
        println_b(cast(U16, var("c"))),
        println_b(checked(USIZE, var("m"))),
    ];
    fx(
        "casts",
        program(vec![], vec![], vec![main_fn(body)]),
        "255\n5\n1\n200\n7\n-1\n-128\n65408\n200\n",
    )
}

/// The four wrapping methods, each wrapping around.
fn wrapping() -> Fixture {
    let body = vec![
        let_("a", ti(U8), int(255, U8)),
        println_b(method(var("a"), Method::WrappingAdd, vec![int(1, U8)])),
        let_("b", ti(U16), int(0, U16)),
        println_b(method(var("b"), Method::WrappingSub, vec![int(1, U16)])),
        let_("c", ti(I8), int(100, I8)),
        println_b(method(var("c"), Method::WrappingMul, vec![int(3, I8)])),
        let_("d", ti(U32), int(1, U32)),
        println_b(method(var("d"), Method::WrappingNeg, vec![])),
        let_("e", ti(I32), i32_(I32.min())),
        println_b(method(var("e"), Method::WrappingNeg, vec![])),
        let_("f", ti(I64), int(I64.max(), I64)),
        println_b(method(var("f"), Method::WrappingAdd, vec![int(1, I64)])),
    ];
    fx(
        "wrapping",
        program(vec![], vec![], vec![main_fn(body)]),
        "0\n65535\n44\n4294967295\n-2147483648\n-9223372036854775808\n",
    )
}

/// Parameters by value, `const T&` (integer, struct), `T&` (assigned
/// through `Deref`, and through a field), `string_view`; void functions,
/// `return;`, forward calls, `Deref` in every value position, a reference
/// passed on bare, a borrowed temporary.
fn functions() -> Fixture {
    let point = struct_def("Point", vec![("x", ti(I32)), ("y", ti(I32))]);
    let cref = || ref_t(ti(I32), false);
    let fns = vec![
        main_fn(vec![
            let_("a", ti(I32), i32_(4)),
            println_b(call("add3", vec![var("a"), i32_(5), i32_(-2)])),
            println_b(call("read_ref", vec![borrow(var("a"))])),
            expr_s(call("bump", vec![borrow_mut(var("a"))])),
            println_b(var("a")),
            let_(
                "p",
                named("Point"),
                struct_lit("Point", vec![("x", i32_(1)), ("y", i32_(2))]),
            ),
            expr_s(call("shift", vec![borrow_mut(var("p")), i32_(10)])),
            println_b(field(var("p"), "x")),
            println_b(call("norm1", vec![borrow(var("p"))])),
            expr_s(call("report", vec![str_("value: "), var("a")])),
            expr_s(call("early", vec![i32_(-1)])),
            expr_s(call("early", vec![i32_(3)])),
            println_b(call("pass_on", vec![borrow(var("a"))])),
            println_b(call("by_value_from_ref", vec![borrow(var("a"))])),
            let_("q", named("Point"), var("p")),
            println_b(field(var("q"), "y")),
            println_b(call("read_ref", vec![borrow(add(var("a"), i32_(1)))])),
            println_b(call("read_ref", vec![borrow(i32_(3))])),
            println_b(call("ident_ref", vec![borrow(field(var("q"), "x"))])),
        ]),
        func(
            "add3",
            vec![
                param("a", ti(I32)),
                param("b", ti(I32)),
                param("c", ti(I32)),
            ],
            ti(I32),
            vec![ret(add(add(var("a"), var("b")), var("c")))],
        ),
        func(
            "read_ref",
            vec![param("r", cref())],
            ti(I32),
            vec![
                let_("v", ti(I32), deref(var("r"))),
                ret(mul(var("v"), deref(var("r")))),
            ],
        ),
        func(
            "bump",
            vec![param("r", ref_t(ti(I32), true))],
            Ty::Unit,
            vec![assign(deref(var("r")), add(deref(var("r")), i32_(1)))],
        ),
        func(
            "shift",
            vec![
                param("p", ref_t(named("Point"), true)),
                param("dx", ti(I32)),
            ],
            Ty::Unit,
            vec![assign(
                field(var("p"), "x"),
                add(field(var("p"), "x"), var("dx")),
            )],
        ),
        func(
            "norm1",
            vec![param("p", ref_t(named("Point"), false))],
            ti(I32),
            vec![ret(add(field(var("p"), "x"), field(var("p"), "y")))],
        ),
        func(
            "report",
            vec![param("label", Ty::Str), param("v", ti(I32))],
            Ty::Unit,
            vec![print(var("label")), println_b(var("v"))],
        ),
        func(
            "early",
            vec![param("n", ti(I32))],
            Ty::Unit,
            vec![
                if_(
                    lt(var("n"), i32_(0)),
                    vec![println(str_("negative")), ret_unit()],
                ),
                println_b(var("n")),
            ],
        ),
        func(
            "ident_ref",
            vec![param("r", cref())],
            ti(I32),
            vec![ret(deref(var("r")))],
        ),
        func(
            "pass_on",
            vec![param("r", cref())],
            ti(I32),
            vec![ret(call("read_ref", vec![var("r")]))],
        ),
        func(
            "by_value_from_ref",
            vec![param("r", cref())],
            ti(I32),
            vec![ret(call("add3", vec![deref(var("r")), i32_(0), i32_(0)]))],
        ),
    ];
    fx(
        "functions",
        program(vec![], vec![point], fns),
        "7\n16\n5\n11\n13\nvalue: 5\nnegative\n3\n25\n5\n2\n36\n9\n11\n",
    )
}

/// `std::span<const T>` and `std::span<T>` parameters: `ForEach` Copied and
/// Mut over a span, `subspan` / `first` both ways, indexing and assigning
/// through a span, `size()` of a span, vectors and arrays borrowed into
/// spans.
fn spans() -> Fixture {
    let cs = || slice_t(ti(I32), false);
    let ms = || slice_t(ti(I32), true);
    let fns = vec![
        func(
            "sum",
            vec![param("s", cs())],
            ti(I32),
            vec![
                let_("t", ti(I32), i32_(0)),
                for_each(
                    "x",
                    ti(I32),
                    ForEachKind::Copied,
                    var("s"),
                    vec![assign(var("t"), add(var("t"), var("x")))],
                ),
                ret(var("t")),
            ],
        ),
        func(
            "first_two_sum",
            vec![param("s", cs())],
            ti(I32),
            vec![ret(call("sum", vec![slice_to(var("s"), usz(2), false)]))],
        ),
        func(
            "tail_sum",
            vec![param("s", cs())],
            ti(I32),
            vec![ret(call("sum", vec![slice_from(var("s"), usz(1), false)]))],
        ),
        func(
            "fill",
            vec![param("s", ms()), param("v", ti(I32))],
            Ty::Unit,
            vec![for_each(
                "x",
                ti(I32),
                ForEachKind::Mut,
                var("s"),
                vec![assign(deref(var("x")), var("v"))],
            )],
        ),
        func(
            "fill_head",
            vec![param("s", ms())],
            Ty::Unit,
            vec![expr_s(call(
                "fill",
                vec![slice_to(var("s"), usz(2), true), i32_(9)],
            ))],
        ),
        func(
            "fill_tail",
            vec![param("s", ms())],
            Ty::Unit,
            vec![expr_s(call(
                "fill",
                vec![slice_from(var("s"), usz(3), true), i32_(7)],
            ))],
        ),
        func(
            "set_first",
            vec![param("s", ms())],
            Ty::Unit,
            vec![assign(index(var("s"), usz(0)), i32_(100))],
        ),
        func(
            "count",
            vec![param("s", cs())],
            ti(USIZE),
            vec![ret(method(var("s"), Method::Len, vec![]))],
        ),
        func(
            "at",
            vec![param("s", cs()), param("i", ti(USIZE))],
            ti(I32),
            vec![ret(index(var("s"), var("i")))],
        ),
        main_fn(vec![
            let_(
                "v",
                vec_t(ti(I32)),
                vec_lit(ti(I32), (1..=5).map(i32_).collect()),
            ),
            println_b(call("sum", vec![borrow(var("v"))])),
            println_b(call("first_two_sum", vec![borrow(var("v"))])),
            println_b(call("tail_sum", vec![borrow(var("v"))])),
            let_(
                "arr",
                arr_t(ti(I32), Len::Lit(3)),
                array_lit(ti(I32), vec![i32_(10), i32_(20), i32_(30)]),
            ),
            println_b(call("sum", vec![borrow(var("arr"))])),
            expr_s(call("fill_head", vec![borrow_mut(var("v"))])),
            expr_s(call("fill_tail", vec![borrow_mut(var("v"))])),
            expr_s(call("set_first", vec![borrow_mut(var("v"))])),
            println_b(call("sum", vec![borrow(var("v"))])),
            println_b(call("count", vec![borrow(var("v"))])),
            println_b(call("at", vec![borrow(var("arr")), usz(2)])),
            expr_s(call("fill", vec![borrow_mut(var("arr")), i32_(1)])),
            println_b(call("sum", vec![borrow(var("arr"))])),
        ]),
    ];
    fx(
        "spans",
        program(vec![], vec![], fns),
        "15\n3\n14\n60\n126\n5\n30\n3\n",
    )
}

/// `std::string_view` locals and parameters, `std::string{..}` from a
/// literal and from a view, `append` of a literal and of a borrowed string,
/// `std::string_view(s)`, `size`, `empty`, `clear`, clones of strings and
/// of `const std::string&` parameters, returning a local and a by-value
/// parameter (implicit moves), `print` of a string.
fn strings() -> Fixture {
    let cstr = || ref_t(Ty::String, false);
    let fns = vec![
        func(
            "greet",
            vec![param("name", Ty::Str)],
            Ty::String,
            vec![
                let_("s", Ty::String, sf("hello, ")),
                expr_s(method(var("s"), Method::PushStr, vec![var("name")])),
                ret(var("s")),
            ],
        ),
        func(
            "shout",
            vec![param("s", cstr())],
            Ty::String,
            vec![
                let_("t", Ty::String, clone(deref(var("s")))),
                expr_s(method(var("t"), Method::PushStr, vec![str_("!")])),
                ret(var("t")),
            ],
        ),
        func(
            "copy_of",
            vec![param("s", cstr())],
            Ty::String,
            vec![ret(clone(deref(var("s"))))],
        ),
        func(
            "view_len",
            vec![param("v", Ty::Str)],
            ti(USIZE),
            vec![ret(method(var("v"), Method::Len, vec![]))],
        ),
        func(
            "own",
            vec![param("v", Ty::Str)],
            Ty::String,
            vec![ret(string_from(var("v")))],
        ),
        func(
            "pass_through",
            vec![param("s", Ty::String)],
            Ty::String,
            vec![ret(var("s"))],
        ),
        main_fn(vec![
            let_("lit", Ty::Str, str_("abc")),
            println(var("lit")),
            let_("g", Ty::String, call("greet", vec![str_("world")])),
            println_b(var("g")),
            let_("x", Ty::String, call("shout", vec![borrow(var("g"))])),
            println_b(var("x")),
            println_b(method(var("x"), Method::Len, vec![])),
            let_("y", Ty::String, clone(var("x"))),
            expr_s(method(var("y"), Method::PushStr, vec![borrow(var("g"))])),
            println_b(var("y")),
            println(method(var("y"), Method::AsStr, vec![])),
            println_b(call(
                "view_len",
                vec![method(var("g"), Method::AsStr, vec![])],
            )),
            println_b(call("view_len", vec![var("lit")])),
            let_("o", Ty::String, call("own", vec![var("lit")])),
            println_b(var("o")),
            println_b(method(var("o"), Method::IsEmpty, vec![])),
            expr_s(method(var("o"), Method::Clear, vec![])),
            println_b(method(var("o"), Method::IsEmpty, vec![])),
            println_b(method(var("lit"), Method::Len, vec![])),
            let_("z", Ty::String, call("copy_of", vec![borrow(var("x"))])),
            println_b(var("z")),
            let_("p", Ty::String, call("pass_through", vec![clone(var("z"))])),
            print(str_("no newline")),
            println(str_("")),
            print_b(var("p")),
            println(str_("")),
        ]),
    ];
    fx(
        "strings",
        program(vec![], vec![], fns),
        "abc\nhello, world\nhello, world!\n13\nhello, world!hello, world\n\
         hello, world!hello, world\n12\n3\nabc\nfalse\ntrue\n3\nhello, world!\n\
         no newline\nhello, world!\n",
    )
}

/// Vectors: empty and non-empty literals, repeat (of an integer and of a
/// cloned string), `push_back` (including of its own size), `pop_back`,
/// `size`, `empty`, `clear`, indexing and assigning by index, vectors of
/// strings and of vectors, clones of a vector and of an indexed element.
fn vectors() -> Fixture {
    let iv = || vec_t(ti(I32));
    let body = vec![
        let_("v", iv(), vec_lit(ti(I32), vec![])),
        expr_s(method(var("v"), Method::Push, vec![i32_(3)])),
        expr_s(method(var("v"), Method::Push, vec![i32_(4)])),
        expr_s(method(var("v"), Method::Push, vec![i32_(5)])),
        println_b(method(var("v"), Method::Len, vec![])),
        expr_s(method(var("v"), Method::PopBack, vec![])),
        println_b(method(var("v"), Method::Len, vec![])),
        println_b(index(var("v"), usz(1))),
        assign(index(var("v"), usz(0)), i32_(30)),
        println_b(index(var("v"), usz(0))),
        let_("r", iv(), vec_repeat(ti(I32), i32_(7), usz(3))),
        println_b(method(var("r"), Method::Len, vec![])),
        println_b(index(var("r"), usz(2))),
        let_(
            "names",
            vec_t(Ty::String),
            vec_lit(Ty::String, vec![sf("ann"), sf("bob")]),
        ),
        let_("s", Ty::String, sf("cy")),
        expr_s(method(var("names"), Method::Push, vec![clone(var("s"))])),
        let_(
            "copies",
            vec_t(Ty::String),
            vec_repeat(Ty::String, clone(var("s")), usz(2)),
        ),
        println_b(method(var("copies"), Method::Len, vec![])),
        println_b(index(var("copies"), usz(1))),
        for_each(
            "n",
            Ty::String,
            ForEachKind::Ref,
            var("names"),
            vec![println(var("n"))],
        ),
        let_("w", iv(), clone(var("v"))),
        expr_s(method(var("w"), Method::Clear, vec![])),
        println_b(method(var("w"), Method::IsEmpty, vec![])),
        println_b(method(var("v"), Method::IsEmpty, vec![])),
        let_(
            "vs",
            vec_t(Ty::String),
            vec_lit(
                Ty::String,
                vec![clone(var("s")), clone(index(var("names"), usz(0)))],
            ),
        ),
        println_b(index(var("vs"), usz(1))),
        let_(
            "nested",
            vec_t(iv()),
            vec_lit(iv(), vec![clone(var("v")), vec_lit(ti(I32), vec![i32_(1)])]),
        ),
        println_b(method(index(var("nested"), usz(1)), Method::Len, vec![])),
        println_b(index(index(var("nested"), usz(0)), usz(1))),
        expr_s(method(
            var("v"),
            Method::Push,
            vec![cast(I32, method(var("v"), Method::Len, vec![]))],
        )),
        println_b(index(var("v"), usz(2))),
    ];
    fx(
        "vectors",
        program(vec![], vec![], vec![main_fn(body)]),
        "3\n2\n4\n30\n3\n7\n2\ncy\nann\nbob\ncy\ntrue\nfalse\nann\n1\n4\n2\n",
    )
}

/// `std::optional`: `std::nullopt` as initialiser, argument, return value
/// and assigned value; `std::make_optional` of an integer and of a cloned
/// string; `has_value`, `value`, `value_or` (with a cloned string
/// argument).
fn options() -> Fixture {
    let ou = || opt_t(ti(USIZE));
    let oi = || opt_t(ti(I32));
    let fns = vec![
        func(
            "find",
            vec![
                param("v", slice_t(ti(I32), false)),
                param("target", ti(I32)),
            ],
            ou(),
            vec![
                for_range(
                    "i",
                    USIZE,
                    usz(0),
                    method(var("v"), Method::Len, vec![]),
                    vec![if_(
                        eq(index(var("v"), var("i")), var("target")),
                        vec![ret(some(var("i")))],
                    )],
                ),
                ret(none(ti(USIZE))),
            ],
        ),
        func(
            "or_default",
            vec![param("o", oi())],
            ti(I32),
            vec![ret(method(var("o"), Method::UnwrapOr, vec![i32_(-1)]))],
        ),
        main_fn(vec![
            let_(
                "v",
                vec_t(ti(I32)),
                vec_lit(ti(I32), vec![i32_(5), i32_(6), i32_(7)]),
            ),
            let_("a", ou(), call("find", vec![borrow(var("v")), i32_(6)])),
            println_b(method(var("a"), Method::IsSome, vec![])),
            println_b(method(var("a"), Method::Unwrap, vec![])),
            let_("b", ou(), call("find", vec![borrow(var("v")), i32_(9)])),
            println_b(method(var("b"), Method::IsSome, vec![])),
            println_b(method(var("b"), Method::UnwrapOr, vec![usz(99)])),
            let_("n", oi(), none(ti(I32))),
            println_b(call("or_default", vec![var("n")])),
            println_b(call("or_default", vec![some(i32_(4))])),
            println_b(call("or_default", vec![none(ti(I32))])),
            assign(var("n"), some(i32_(3))),
            println_b(method(var("n"), Method::Unwrap, vec![])),
            assign(var("n"), none(ti(I32))),
            println_b(method(var("n"), Method::IsSome, vec![])),
            let_("name", Ty::String, sf("x")),
            let_("os", opt_t(Ty::String), some(clone(var("name")))),
            println_b(method(var("os"), Method::IsSome, vec![])),
            let_("dflt", Ty::String, sf("none")),
            let_(
                "got",
                Ty::String,
                method(var("os"), Method::UnwrapOr, vec![clone(var("dflt"))]),
            ),
            println_b(var("got")),
        ]),
    ];
    fx(
        "options",
        program(vec![], vec![], fns),
        "true\n1\nfalse\n99\n-1\n4\n-1\n3\nfalse\ntrue\nx\n",
    )
}

/// Structs: `Copy` structs (nested, with an array field) copied by value,
/// a non-`Copy` struct (string, vector, optional fields) cloned, struct
/// literals, field and index paths in both orders, assignment to fields
/// (of a local, through a `T&` parameter, via an index), a `for` over a
/// field, a cloned field returned.
fn structs() -> Fixture {
    let types = vec![
        struct_def("P", vec![("x", ti(I32)), ("y", ti(I32))]),
        struct_def("Line", vec![("a", named("P")), ("b", named("P"))]),
        struct_def("Grid", vec![("cells", arr_t(ti(I32), Len::Lit(3)))]),
        struct_def(
            "Person",
            vec![
                ("name", Ty::String),
                ("scores", vec_t(ti(I32))),
                ("best", opt_t(ti(I32))),
            ],
        ),
    ];
    let p = |a, b| struct_lit("P", vec![("x", i32_(a)), ("y", i32_(b))]);
    let fns = vec![
        func(
            "person_total",
            vec![param("p", ref_t(named("Person"), false))],
            ti(I32),
            vec![
                let_("t", ti(I32), i32_(0)),
                for_each(
                    "s",
                    ti(I32),
                    ForEachKind::Copied,
                    field(var("p"), "scores"),
                    vec![assign(var("t"), add(var("t"), var("s")))],
                ),
                ret(var("t")),
            ],
        ),
        func(
            "rename",
            vec![
                param("p", ref_t(named("Person"), true)),
                param("n", Ty::Str),
            ],
            Ty::Unit,
            vec![assign(field(var("p"), "name"), string_from(var("n")))],
        ),
        func(
            "name_of",
            vec![param("p", ref_t(named("Person"), false))],
            Ty::String,
            vec![ret(clone(field(var("p"), "name")))],
        ),
        main_fn(vec![
            let_(
                "l",
                named("Line"),
                struct_lit("Line", vec![("a", p(1, 2)), ("b", p(3, 4))]),
            ),
            println_b(field(field(var("l"), "b"), "x")),
            let_("l2", named("Line"), var("l")),
            assign(field(field(var("l2"), "a"), "y"), i32_(20)),
            println_b(field(field(var("l2"), "a"), "y")),
            println_b(field(field(var("l"), "a"), "y")),
            let_(
                "g",
                named("Grid"),
                struct_lit(
                    "Grid",
                    vec![("cells", array_lit(ti(I32), vec![i32_(7), i32_(8), i32_(9)]))],
                ),
            ),
            println_b(index(field(var("g"), "cells"), usz(2))),
            let_(
                "ps",
                arr_t(named("P"), Len::Lit(2)),
                array_lit(named("P"), vec![p(5, 6), field(var("l"), "a")]),
            ),
            println_b(field(index(var("ps"), usz(1)), "y")),
            assign(field(index(var("ps"), usz(0)), "x"), i32_(50)),
            println_b(field(index(var("ps"), usz(0)), "x")),
            let_("who", Ty::String, sf("ann")),
            let_(
                "p",
                named("Person"),
                struct_lit(
                    "Person",
                    vec![
                        ("name", clone(var("who"))),
                        ("scores", vec_lit(ti(I32), vec![i32_(1), i32_(2), i32_(3)])),
                        ("best", some(i32_(3))),
                    ],
                ),
            ),
            println_b(call("person_total", vec![borrow(var("p"))])),
            let_("q", named("Person"), clone(var("p"))),
            expr_s(call("rename", vec![borrow_mut(var("q")), str_("bea")])),
            println_b(field(var("q"), "name")),
            println_b(field(var("p"), "name")),
            println_b(index(field(var("q"), "scores"), usz(0))),
            assign(index(field(var("q"), "scores"), usz(0)), i32_(10)),
            println_b(call("person_total", vec![borrow(var("q"))])),
            println_b(method(field(var("q"), "best"), Method::Unwrap, vec![])),
            let_("nm", Ty::String, call("name_of", vec![borrow(var("q"))])),
            println_b(var("nm")),
            assign(field(var("p"), "best"), none(ti(I32))),
            println_b(method(field(var("p"), "best"), Method::IsSome, vec![])),
        ]),
    ];
    fx(
        "structs",
        program(vec![], types, fns),
        "3\n20\n2\n9\n2\n50\n6\nbea\nann\n1\n15\n3\nbea\nfalse\n",
    )
}

/// Constants (`usize`, `bool`, `i64`), arrays sized by a constant and by a
/// literal, `cb::array_repeat` with both, array literals, `ForEach` Mut over
/// a local array, assignment by index in a `for` over `0..N`.
fn arrays_consts() -> Fixture {
    let consts = vec![
        const_def("N", ti(USIZE), usz(4)),
        const_def("DEBUG", Ty::Bool, bool_(false)),
        const_def("BIG", ti(I64), int(9_000_000_000, I64)),
    ];
    let body = vec![
        let_(
            "a",
            arr_t(ti(I32), Len::Const("N".into())),
            array_repeat(ti(I32), i32_(0), Len::Const("N".into())),
        ),
        for_range(
            "i",
            USIZE,
            usz(0),
            var("N"),
            vec![assign(
                index(var("a"), var("i")),
                mul(cast(I32, var("i")), i32_(10)),
            )],
        ),
        for_each(
            "x",
            ti(I32),
            ForEachKind::Copied,
            var("a"),
            vec![print_b(var("x")), print(str_(" "))],
        ),
        println(str_("")),
        let_(
            "b",
            arr_t(ti(U8), Len::Lit(3)),
            array_repeat(ti(U8), int(7, U8), Len::Lit(3)),
        ),
        for_each(
            "x",
            ti(U8),
            ForEachKind::Mut,
            var("b"),
            vec![assign(deref(var("x")), add(deref(var("x")), int(1, U8)))],
        ),
        println_b(index(var("b"), usz(2))),
        println_b(method(var("a"), Method::Len, vec![])),
        println_b(method(var("b"), Method::Len, vec![])),
        if_else(
            var("DEBUG"),
            vec![println(str_("debug"))],
            vec![println(str_("release"))],
        ),
        println_b(add(var("BIG"), int(1, I64))),
        let_(
            "c",
            arr_t(ti(I64), Len::Lit(2)),
            array_lit(ti(I64), vec![var("BIG"), int(-1, I64)]),
        ),
        println_b(index(var("c"), usz(1))),
        println_b(eq(var("N"), method(var("a"), Method::Len, vec![]))),
    ];
    fx(
        "arrays_consts",
        program(consts, vec![], vec![main_fn(body)]),
        "0 10 20 30 \n8\n4\n3\nrelease\n9000000001\n-1\ntrue\n",
    )
}

/// `enum class` with `u8`, `i64` (a negative and a wide discriminant) and
/// `i16` (negative) representations; `match` on an enum covering every
/// variant without default; variants as values, compared, cast to
/// integers, passed and returned by value.
fn enums() -> Fixture {
    let types = vec![
        enum_def("Color", U8, vec![("Red", 0), ("Green", 1), ("Blue", 2)]),
        enum_def(
            "Level",
            I64,
            vec![("Low", -1), ("Mid", 0), ("High", 5_000_000_000)],
        ),
        enum_def("Dir", I16, vec![("Up", -2), ("Down", 3)]),
    ];
    let color = || named("Color");
    let fns = vec![
        func(
            "show",
            vec![param("c", color())],
            Ty::Unit,
            vec![match_(
                var("c"),
                vec![
                    arm(vec![pvar("Color", "Red")], vec![println(str_("red"))]),
                    arm(vec![pvar("Color", "Green")], vec![println(str_("green"))]),
                    arm(vec![pvar("Color", "Blue")], vec![println(str_("blue"))]),
                ],
                None,
            )],
        ),
        func(
            "next",
            vec![param("c", color())],
            color(),
            vec![
                let_("r", color(), variant("Color", "Red")),
                match_(
                    var("c"),
                    vec![
                        arm(
                            vec![pvar("Color", "Red")],
                            vec![assign(var("r"), variant("Color", "Green"))],
                        ),
                        arm(
                            vec![pvar("Color", "Green")],
                            vec![assign(var("r"), variant("Color", "Blue"))],
                        ),
                        arm(vec![pvar("Color", "Blue")], vec![]),
                    ],
                    None,
                ),
                ret(var("r")),
            ],
        ),
        main_fn(vec![
            let_("c", color(), variant("Color", "Green")),
            expr_s(call("show", vec![var("c")])),
            expr_s(call("show", vec![call("next", vec![var("c")])])),
            expr_s(call(
                "show",
                vec![call("next", vec![call("next", vec![var("c")])])],
            )),
            println_b(cast(U8, var("c"))),
            println_b(cast(I64, variant("Level", "Low"))),
            println_b(cast(I64, variant("Level", "High"))),
            let_("l", named("Level"), variant("Level", "Mid")),
            println_b(eq(var("l"), variant("Level", "Mid"))),
            println_b(bin(BinOp::Ne, var("c"), variant("Color", "Blue"))),
            let_("d", named("Dir"), variant("Dir", "Up")),
            println_b(cast(I32, var("d"))),
            match_(
                var("l"),
                vec![
                    arm(vec![pvar("Level", "Low")], vec![println(str_("low"))]),
                    arm(vec![pvar("Level", "Mid")], vec![println(str_("mid"))]),
                    arm(vec![pvar("Level", "High")], vec![println(str_("high"))]),
                ],
                None,
            ),
        ]),
    ];
    fx(
        "enums",
        program(vec![], types, fns),
        "green\nblue\nred\n1\n-1\n5000000000\ntrue\ntrue\n-2\nmid\n",
    )
}

/// `if` with and without `else`, an `else if` chain, `while` with
/// `continue`, `loop` with `break`, nested `for` ranges with `continue`, an
/// empty range, a nested block.
fn control_flow() -> Fixture {
    let fns = vec![
        func(
            "classify",
            vec![param("n", ti(I32))],
            Ty::Unit,
            vec![if_else(
                lt(var("n"), i32_(0)),
                vec![println(str_("neg"))],
                vec![if_else(
                    eq(var("n"), i32_(0)),
                    vec![println(str_("zero"))],
                    vec![if_else(
                        lt(var("n"), i32_(10)),
                        vec![println(str_("small"))],
                        vec![println(str_("big"))],
                    )],
                )],
            )],
        ),
        main_fn(vec![
            expr_s(call("classify", vec![i32_(-3)])),
            expr_s(call("classify", vec![i32_(0)])),
            expr_s(call("classify", vec![i32_(5)])),
            expr_s(call("classify", vec![i32_(50)])),
            let_("i", ti(I32), i32_(0)),
            let_("total", ti(I32), i32_(0)),
            while_(
                lt(var("i"), i32_(10)),
                vec![
                    assign(var("i"), add(var("i"), i32_(1))),
                    if_(
                        eq(bin(BinOp::Rem, var("i"), i32_(2)), i32_(0)),
                        vec![cont()],
                    ),
                    assign(var("total"), add(var("total"), var("i"))),
                ],
            ),
            println_b(var("total")),
            let_("k", ti(U32), int(1, U32)),
            loop_(vec![
                assign(var("k"), mul(var("k"), int(3, U32))),
                if_(bin(BinOp::Gt, var("k"), int(100, U32)), vec![brk()]),
            ]),
            println_b(var("k")),
            for_range(
                "j",
                I32,
                i32_(0),
                i32_(3),
                vec![for_range(
                    "m",
                    I32,
                    i32_(0),
                    i32_(3),
                    vec![if_(eq(var("m"), var("j")), vec![cont()]), print_b(var("m"))],
                )],
            ),
            println(str_("")),
            block(vec![
                let_("inner", ti(I32), i32_(7)),
                println_b(var("inner")),
            ]),
            if_(
                bin(BinOp::Gt, var("total"), i32_(20)),
                vec![println(str_("over"))],
            ),
            for_range(
                "e",
                I32,
                i32_(5),
                i32_(2),
                vec![println(str_("never")), println_b(var("e"))],
            ),
            let_("found", Ty::Bool, bool_(false)),
            let_("idx", ti(USIZE), usz(0)),
            while_(
                not(var("found")),
                vec![if_else(
                    eq(var("idx"), usz(3)),
                    vec![assign(var("found"), bool_(true))],
                    vec![assign(var("idx"), add(var("idx"), usz(1)))],
                )],
            ),
            println_b(var("idx")),
        ]),
    ];
    fx(
        "control_flow",
        program(vec![], vec![], fns),
        "neg\nzero\nsmall\nbig\n25\n243\n120201\n7\nover\n3\n",
    )
}

/// `match` on integers: a multi-pattern arm, a negative pattern, `default`
/// (empty and not), an arm ending in `return`, an arm ending in `continue`
/// inside a `for`, a `u8` scrutinee and an `i64::MIN` pattern.
fn match_int() -> Fixture {
    let fns = vec![
        func(
            "kind",
            vec![param("n", ti(I32))],
            ti(I32),
            vec![
                match_(
                    var("n"),
                    vec![
                        arm(vec![pint(0)], vec![ret(i32_(100))]),
                        arm(vec![pint(1), pint(2), pint(3)], vec![println(str_("few"))]),
                        arm(vec![pint(-1)], vec![println(str_("minus one"))]),
                    ],
                    Some(vec![println(str_("many"))]),
                ),
                ret(var("n")),
            ],
        ),
        main_fn(vec![
            println_b(call("kind", vec![i32_(0)])),
            println_b(call("kind", vec![i32_(2)])),
            println_b(call("kind", vec![i32_(-1)])),
            println_b(call("kind", vec![i32_(9)])),
            let_("skipped", ti(I32), i32_(0)),
            for_range(
                "i",
                I32,
                i32_(0),
                i32_(6),
                vec![
                    match_(
                        var("i"),
                        vec![arm(
                            vec![pint(1), pint(4)],
                            vec![assign(var("skipped"), add(var("skipped"), i32_(1))), cont()],
                        )],
                        Some(vec![]),
                    ),
                    print_b(var("i")),
                ],
            ),
            println(str_("")),
            println_b(var("skipped")),
            let_("b", ti(U8), int(200, U8)),
            match_(
                var("b"),
                vec![
                    arm(vec![pint(0)], vec![println(str_("zero"))]),
                    arm(vec![pint(200)], vec![println(str_("two hundred"))]),
                ],
                Some(vec![println(str_("other"))]),
            ),
            let_("big", ti(I64), int(I64.min(), I64)),
            match_(
                var("big"),
                vec![arm(vec![pint(I64.min())], vec![println(str_("min"))])],
                Some(vec![println(str_("not min"))]),
            ),
        ]),
    ];
    fx(
        "match_int",
        program(vec![], vec![], fns),
        "100\nfew\n2\nminus one\n-1\nmany\n9\n0235\n2\ntwo hundred\nmin\n",
    )
}

/// References in loops and parameters: `ForEach` Ref / Mut / Copied over a
/// local vector, `ForEach` Mut over a `std::vector<T>&` parameter, `ForEach`
/// Ref over a `const std::vector<std::string>&` parameter, `Deref` of a
/// loop variable and of reference parameters in conditions, operands,
/// initialisers and by-value arguments, `Clone(Deref(..))` assigned.
fn refs_foreach() -> Fixture {
    let fns = vec![
        func(
            "double_all",
            vec![param("v", ref_t(vec_t(ti(I32)), true))],
            Ty::Unit,
            vec![for_each(
                "x",
                ti(I32),
                ForEachKind::Mut,
                var("v"),
                vec![assign(deref(var("x")), mul(deref(var("x")), i32_(2)))],
            )],
        ),
        func(
            "sum_ref",
            vec![param("v", ref_t(vec_t(ti(I32)), false))],
            ti(I32),
            vec![
                let_("t", ti(I32), i32_(0)),
                for_each(
                    "x",
                    ti(I32),
                    ForEachKind::Ref,
                    var("v"),
                    vec![assign(var("t"), add(var("t"), deref(var("x"))))],
                ),
                ret(var("t")),
            ],
        ),
        func(
            "check",
            vec![param("b", ref_t(Ty::Bool, false))],
            Ty::Unit,
            vec![if_else(
                deref(var("b")),
                vec![println(str_("yes"))],
                vec![println(str_("no"))],
            )],
        ),
        func(
            "longest",
            vec![param("v", ref_t(vec_t(Ty::String), false))],
            Ty::String,
            vec![
                let_("best", Ty::String, sf("")),
                for_each(
                    "s",
                    Ty::String,
                    ForEachKind::Ref,
                    var("v"),
                    vec![if_(
                        bin(
                            BinOp::Gt,
                            method(var("s"), Method::Len, vec![]),
                            method(var("best"), Method::Len, vec![]),
                        ),
                        vec![assign(var("best"), clone(deref(var("s"))))],
                    )],
                ),
                ret(var("best")),
            ],
        ),
        func(
            "twice",
            vec![param("n", ti(I32))],
            ti(I32),
            vec![ret(mul(var("n"), i32_(2)))],
        ),
        func(
            "twice_ref",
            vec![param("r", ref_t(ti(I32), false))],
            ti(I32),
            vec![
                let_("c", ti(I32), deref(var("r"))),
                let_("d", ti(I32), call("twice", vec![deref(var("r"))])),
                ret(add(var("d"), sub(var("c"), deref(var("r"))))),
            ],
        ),
        main_fn(vec![
            let_(
                "v",
                vec_t(ti(I32)),
                vec_lit(ti(I32), vec![i32_(1), i32_(2), i32_(3)]),
            ),
            expr_s(call("double_all", vec![borrow_mut(var("v"))])),
            println_b(call("sum_ref", vec![borrow(var("v"))])),
            for_each(
                "x",
                ti(I32),
                ForEachKind::Ref,
                var("v"),
                vec![println(var("x"))],
            ),
            for_each(
                "x",
                ti(I32),
                ForEachKind::Mut,
                var("v"),
                vec![assign(deref(var("x")), add(deref(var("x")), i32_(1)))],
            ),
            for_each(
                "x",
                ti(I32),
                ForEachKind::Copied,
                var("v"),
                vec![print_b(var("x"))],
            ),
            println(str_("")),
            let_("flag", Ty::Bool, bool_(true)),
            expr_s(call("check", vec![borrow(var("flag"))])),
            expr_s(call("check", vec![borrow(bool_(false))])),
            let_(
                "words",
                vec_t(Ty::String),
                vec_lit(Ty::String, vec![sf("a"), sf("abc"), sf("ab")]),
            ),
            let_("w", Ty::String, call("longest", vec![borrow(var("words"))])),
            println_b(var("w")),
            let_("n", ti(I32), i32_(21)),
            println_b(call("twice_ref", vec![borrow(var("n"))])),
        ]),
    ];
    fx(
        "refs_foreach",
        program(vec![], vec![], fns),
        "12\n2\n4\n6\n357\nyes\nno\nabc\n42\n",
    )
}

/// Recursion on `u64` and `u32`, with early returns.
fn recursion() -> Fixture {
    let fns = vec![
        func(
            "fact",
            vec![param("n", ti(U64))],
            ti(U64),
            vec![
                if_(eq(var("n"), int(0, U64)), vec![ret(int(1, U64))]),
                ret(mul(
                    var("n"),
                    call("fact", vec![sub(var("n"), int(1, U64))]),
                )),
            ],
        ),
        func(
            "fib",
            vec![param("n", ti(U32))],
            ti(U32),
            vec![
                if_(lt(var("n"), int(2, U32)), vec![ret(var("n"))]),
                let_("a", ti(U32), call("fib", vec![sub(var("n"), int(1, U32))])),
                let_("b", ti(U32), call("fib", vec![sub(var("n"), int(2, U32))])),
                ret(add(var("a"), var("b"))),
            ],
        ),
        main_fn(vec![
            println_b(call("fact", vec![int(20, U64)])),
            println_b(call("fib", vec![int(20, U32)])),
        ]),
    ];
    fx(
        "recursion",
        program(vec![], vec![], fns),
        "2432902008176640000\n6765\n",
    )
}

/// `cb::abort()` after some output: the output survives, the process is
/// killed by SIGABRT.
fn abort_after_output() -> Fixture {
    Fixture {
        name: "abort_after_output",
        program: program(
            vec![],
            vec![],
            vec![main_fn(vec![println(str_("before")), abort()])],
        ),
        stdout: "before\n",
        exit: -6,
    }
}
