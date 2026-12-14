//! A small builder language for core trees, shared by the Rust-side tests.

#![allow(dead_code)] // Reason: each test file uses a different subset of the builders.

use charybdis_cxx::core::*;

pub fn e(k: ExprKind) -> Expr {
    Expr::new(k)
}
pub fn s(k: StmtKind) -> Stmt {
    Stmt::new(k)
}
pub fn b(x: Expr) -> Box<Expr> {
    Box::new(x)
}
pub fn bt(t: Ty) -> Box<Ty> {
    Box::new(t)
}
pub fn int(v: i128) -> Expr {
    e(ExprKind::Int {
        value: v,
        ty: Int::I32,
    })
}
pub fn lit(v: i128, ty: Int) -> Expr {
    e(ExprKind::Int { value: v, ty })
}
pub fn usz(v: i128) -> Expr {
    lit(v, Int::Usize)
}
pub fn tru() -> Expr {
    e(ExprKind::Bool(true))
}
pub fn fls() -> Expr {
    e(ExprKind::Bool(false))
}
pub fn st(text: &str) -> Expr {
    e(ExprKind::Str(text.into()))
}
pub fn var(n: &str) -> Expr {
    e(ExprKind::Var(n.into()))
}
pub fn bin(op: BinOp, l: Expr, r: Expr) -> Expr {
    e(ExprKind::Binary {
        op,
        l: b(l),
        r: b(r),
    })
}
pub fn add(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Add, l, r)
}
pub fn un(op: UnOp, x: Expr) -> Expr {
    e(ExprKind::Unary { op, e: b(x) })
}
pub fn cast(t: Int, x: Expr) -> Expr {
    e(ExprKind::Cast {
        kind: CastKind::As,
        ty: t,
        e: b(x),
    })
}
pub fn narrow(t: Int, x: Expr) -> Expr {
    e(ExprKind::Cast {
        kind: CastKind::Checked,
        ty: t,
        e: b(x),
    })
}
pub fn call(f: &str, args: Vec<Expr>) -> Expr {
    e(ExprKind::Call {
        func: f.into(),
        args,
    })
}
pub fn builtin(f: Builtin, args: Vec<Expr>) -> Expr {
    e(ExprKind::Builtin { f, args })
}
/// `cb::println(&x)`.
pub fn println(x: Expr) -> Stmt {
    expr_s(builtin(Builtin::Println, vec![borrow(x)]))
}
/// `cb::print("..")`.
pub fn print_str(t: &str) -> Stmt {
    expr_s(builtin(Builtin::Print, vec![st(t)]))
}
pub fn meth(recv: Expr, m: Method, args: Vec<Expr>) -> Expr {
    e(ExprKind::Method {
        recv: b(recv),
        m,
        args,
    })
}
pub fn borrow(x: Expr) -> Expr {
    e(ExprKind::Borrow {
        mutable: false,
        e: b(x),
    })
}
pub fn borrow_mut(x: Expr) -> Expr {
    e(ExprKind::Borrow {
        mutable: true,
        e: b(x),
    })
}
pub fn deref(x: Expr) -> Expr {
    e(ExprKind::Deref(b(x)))
}
pub fn field(x: Expr, n: &str) -> Expr {
    e(ExprKind::Field {
        e: b(x),
        name: n.into(),
    })
}
pub fn index(x: Expr, i: Expr) -> Expr {
    e(ExprKind::Index { e: b(x), idx: b(i) })
}
pub fn clone(x: Expr) -> Expr {
    e(ExprKind::Clone(b(x)))
}
pub fn mv(x: Expr) -> Expr {
    e(ExprKind::Move(b(x)))
}
pub fn some(x: Expr) -> Expr {
    e(ExprKind::Some_(b(x)))
}
pub fn none(t: Ty) -> Expr {
    e(ExprKind::None_(Ty::Option(bt(t))))
}
pub fn variant(en: &str, v: &str) -> Expr {
    e(ExprKind::Variant {
        enum_name: en.into(),
        variant: v.into(),
    })
}
pub fn cond(c: Expr, t: Expr, f: Expr) -> Expr {
    e(ExprKind::Cond {
        c: b(c),
        t: b(t),
        f: b(f),
    })
}
pub fn slit(name: &str, fields: Vec<(&str, Expr)>) -> Expr {
    e(ExprKind::StructLit {
        name: name.into(),
        fields: fields.into_iter().map(|(n, v)| (n.into(), v)).collect(),
    })
}
pub fn arr(elem: Ty, elems: Vec<Expr>) -> Expr {
    e(ExprKind::ArrayLit { elem, elems })
}
pub fn vecl(elem: Ty, elems: Vec<Expr>) -> Expr {
    e(ExprKind::VecLit { elem, elems })
}
pub fn string_from(t: &str) -> Expr {
    e(ExprKind::StringFrom(b(st(t))))
}

pub fn let_(n: &str, ty: Ty, init: Expr) -> Stmt {
    s(StmtKind::Let {
        name: n.into(),
        ty,
        init,
    })
}
pub fn assign(place: Expr, value: Expr) -> Stmt {
    s(StmtKind::Assign { place, value })
}
pub fn expr_s(x: Expr) -> Stmt {
    s(StmtKind::Expr(x))
}
pub fn ret(x: Expr) -> Stmt {
    s(StmtKind::Return(Some(x)))
}
pub fn blk(stmts: Vec<Stmt>) -> Block {
    Block { stmts }
}
pub fn if_(c: Expr, then: Vec<Stmt>, els: Option<Vec<Stmt>>) -> Stmt {
    s(StmtKind::If {
        cond: c,
        then: blk(then),
        els: els.map(blk),
    })
}
pub fn while_(c: Expr, body: Vec<Stmt>) -> Stmt {
    s(StmtKind::While {
        cond: c,
        body: blk(body),
    })
}
pub fn loop_(body: Vec<Stmt>) -> Stmt {
    s(StmtKind::Loop { body: blk(body) })
}
pub fn for_range(v: &str, ty: Int, a: Expr, z: Expr, body: Vec<Stmt>) -> Stmt {
    s(StmtKind::ForRange {
        var: v.into(),
        ty,
        start: a,
        end: z,
        body: blk(body),
    })
}
pub fn for_each(v: &str, elem: Ty, kind: ForEachKind, iter: Expr, body: Vec<Stmt>) -> Stmt {
    s(StmtKind::ForEach {
        var: v.into(),
        elem,
        kind,
        iter,
        body: blk(body),
    })
}

pub fn i32t() -> Ty {
    Ty::Int(Int::I32)
}
pub fn usizet() -> Ty {
    Ty::Int(Int::Usize)
}
pub fn named(n: &str) -> Ty {
    Ty::Named(n.into())
}
pub fn rf(t: Ty) -> Ty {
    Ty::Ref {
        inner: bt(t),
        mutable: false,
    }
}
pub fn rfm(t: Ty) -> Ty {
    Ty::Ref {
        inner: bt(t),
        mutable: true,
    }
}
pub fn slice(t: Ty) -> Ty {
    Ty::Slice {
        elem: bt(t),
        mutable: false,
    }
}
pub fn slice_mut(t: Ty) -> Ty {
    Ty::Slice {
        elem: bt(t),
        mutable: true,
    }
}
pub fn vect(t: Ty) -> Ty {
    Ty::Vec(bt(t))
}

pub fn func(name: &str, params: Vec<(&str, Ty)>, ret: Ty, body: Vec<Stmt>) -> Function {
    Function {
        name: name.into(),
        generics: vec![],
        receiver: None,
        params: params
            .into_iter()
            .map(|(n, ty)| Param { name: n.into(), ty })
            .collect(),
        ret,
        body: blk(body),
        pos: Pos::default(),
    }
}
/// `fn main() -> i32 { body }`.
pub fn main_fn(body: Vec<Stmt>) -> Function {
    func("main", vec![], i32t(), body)
}
pub fn strukt(name: &str, fields: Vec<(&str, Ty)>) -> TypeDef {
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
pub fn enm(name: &str, repr: Int, variants: Vec<(&str, i128)>) -> TypeDef {
    TypeDef::Enum {
        name: name.into(),
        repr,
        variants: variants.into_iter().map(|(n, d)| (n.into(), d)).collect(),
        pos: Pos::default(),
    }
}
pub fn konst(name: &str, ty: Ty, value: Expr) -> Const {
    Const {
        name: name.into(),
        ty,
        value,
        pos: Pos::default(),
    }
}
pub fn prog(consts: Vec<Const>, types: Vec<TypeDef>, fns: Vec<Function>) -> Program {
    Program { consts, types, fns }
}
