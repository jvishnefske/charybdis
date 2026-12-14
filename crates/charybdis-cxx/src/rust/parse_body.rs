//! Rust statements and expressions to the core, guided by the types of
//! [`Env`] (see the module documentation of `rust_parse`).

use super::{pos, ty, Cx};
use crate::check::{Env, Local, LocalKind};
use crate::core::{
    Arm, BinOp, Block, Builtin, CastKind, Expr, ExprKind, ForEachKind, Int, Len, Method, Param,
    Pat, Pos, Stmt, StmtKind, SumArm, Ty, TypeDef, UnOp,
};
use proc_macro2::Span;
use syn::spanned::Spanned;

/// What the last statement of a block may be.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tail {
    /// A statement block: no value.
    None,
    /// The body of a function or closure without a return type.
    Unit,
    /// The body of a function or closure with a return type: a final
    /// expression is the returned value.
    Return,
}

/// The reader of one function body.
pub(super) struct Body<'c, 'p> {
    cx: &'c mut Cx,
    env: Env<'p>,
    /// Every `let` (and closure parameter) with whether it was declared
    /// `mut`, for the `R-RS-MUT` check.
    decls: Vec<(String, bool, Pos)>,
}

/// The value and type of an integer literal expression (`5`, `-5i8`),
/// with `None` as the type when it has no suffix.
pub(super) fn int_literal(e: &syn::Expr) -> Option<(i128, Option<Int>)> {
    match e {
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Int(i),
            ..
        }) => {
            let v = i.base10_parse::<i128>().ok()?;
            let t = match i.suffix() {
                "" => None,
                s => Some(Int::from_rust(s)?),
            };
            Some((v, t))
        }
        syn::Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Neg(_),
            expr,
            ..
        }) => {
            // `-5` is a literal; `- -5` negates the literal -5.
            let mut inner = &**expr;
            while let syn::Expr::Paren(p) = inner {
                inner = &p.expr;
            }
            match inner {
                syn::Expr::Lit(_) => {
                    let (v, t) = int_literal(inner)?;
                    Some((-v, t))
                }
                _ => None,
            }
        }
        syn::Expr::Paren(p) => int_literal(&p.expr),
        _ => None,
    }
}

fn unsuffixed(e: &syn::Expr) -> bool {
    matches!(int_literal(e), Some((_, None)))
}

fn is_place(e: &Expr) -> bool {
    matches!(
        e.kind,
        ExprKind::Var(_)
            | ExprKind::Field { .. }
            | ExprKind::Index { .. }
            | ExprKind::Deref(_)
            | ExprKind::Unbox(_)
            | ExprKind::SelfRef
    )
}

/// True for the statements that end without a semicolon.
fn block_like(e: &syn::Expr) -> bool {
    matches!(
        e,
        syn::Expr::If(_)
            | syn::Expr::While(_)
            | syn::Expr::Loop(_)
            | syn::Expr::ForLoop(_)
            | syn::Expr::Match(_)
            | syn::Expr::Block(_)
            | syn::Expr::Unsafe(_)
    )
}

/// The single value expression of a block `{ e }`.
fn value_block(b: &syn::Block) -> Option<&syn::Expr> {
    match b.stmts.as_slice() {
        [syn::Stmt::Expr(e, None)] if !block_like(e) || value_if(e) => Some(e),
        _ => None,
    }
}

/// True for `if c { a } else { b }` used as a value.
fn value_if(e: &syn::Expr) -> bool {
    let syn::Expr::If(i) = e else { return false };
    let Some((_, els)) = &i.else_branch else {
        return false;
    };
    value_block(&i.then_branch).is_some()
        && match else_branch(els) {
            Else::Block(b) => value_block(b).is_some(),
            Else::If(_) => value_if(els),
        }
}

/// What follows an `else`.
enum Else<'a> {
    Block(&'a syn::Block),
    If(&'a syn::ExprIf),
}

/// The branch after an `else`: syn parses only `else { .. }` (without a
/// label) and `else if ..` there, so no other expression can occur.
fn else_branch(e: &syn::Expr) -> Else<'_> {
    match e {
        syn::Expr::If(j) => Else::If(j),
        syn::Expr::Block(b) => Else::Block(&b.block),
        _ => unreachable!("syn parses only a block or an `if` after `else`"),
    }
}

fn bin_op(op: &syn::BinOp) -> Option<BinOp> {
    Some(match op {
        syn::BinOp::Add(_) => BinOp::Add,
        syn::BinOp::Sub(_) => BinOp::Sub,
        syn::BinOp::Mul(_) => BinOp::Mul,
        syn::BinOp::Div(_) => BinOp::Div,
        syn::BinOp::Rem(_) => BinOp::Rem,
        syn::BinOp::And(_) => BinOp::And,
        syn::BinOp::Or(_) => BinOp::Or,
        syn::BinOp::BitXor(_) => BinOp::BitXor,
        syn::BinOp::BitAnd(_) => BinOp::BitAnd,
        syn::BinOp::BitOr(_) => BinOp::BitOr,
        syn::BinOp::Shl(_) => BinOp::Shl,
        syn::BinOp::Shr(_) => BinOp::Shr,
        syn::BinOp::Eq(_) => BinOp::Eq,
        syn::BinOp::Lt(_) => BinOp::Lt,
        syn::BinOp::Le(_) => BinOp::Le,
        syn::BinOp::Ne(_) => BinOp::Ne,
        syn::BinOp::Ge(_) => BinOp::Ge,
        syn::BinOp::Gt(_) => BinOp::Gt,
        _ => return None,
    })
}

fn builtin_method(name: &str) -> Option<Method> {
    Some(match name {
        "wrapping_add" => Method::WrappingAdd,
        "wrapping_sub" => Method::WrappingSub,
        "wrapping_mul" => Method::WrappingMul,
        "wrapping_neg" => Method::WrappingNeg,
        "len" => Method::Len,
        "is_empty" => Method::IsEmpty,
        "push" => Method::Push,
        "clear" => Method::Clear,
        "is_some" => Method::IsSome,
        "is_ok" => Method::IsOk,
        "unwrap" => Method::Unwrap,
        "unwrap_or" => Method::UnwrapOr,
        "unwrap_err" => Method::UnwrapErr,
        "push_str" => Method::PushStr,
        "as_str" => Method::AsStr,
        _ => return None,
    })
}

impl<'c, 'p> Body<'c, 'p> {
    pub(super) fn new(cx: &'c mut Cx, env: Env<'p>) -> Self {
        Body {
            cx,
            env,
            decls: Vec::new(),
        }
    }

    /// The `let`s read so far, with whether each was declared `mut`.
    pub(super) fn take_mut_decls(&mut self) -> Vec<(String, bool, Pos)> {
        std::mem::take(&mut self.decls)
    }

    fn rep<T>(&mut self, span: Span, rule: &str, msg: impl Into<String>) -> Option<T> {
        self.cx.rep(span, rule, msg);
        None
    }

    fn ty_of(&self, e: &Expr) -> Option<Ty> {
        self.env.type_of(e).ok()
    }

    /// A function body.
    pub(super) fn fn_body(&mut self, b: &syn::Block, tail: Tail) -> Block {
        self.block(b, tail).unwrap_or_default()
    }

    fn block(&mut self, b: &syn::Block, tail: Tail) -> Option<Block> {
        self.env.push();
        let n = b.stmts.len();
        let mut stmts = Vec::new();
        let mut ok = true;
        for (i, s) in b.stmts.iter().enumerate() {
            match self.stmt(s, i + 1 == n, tail) {
                Some(st) => stmts.push(st),
                None => ok = false,
            }
        }
        self.env.pop();
        ok.then_some(Block { stmts })
    }

    fn stmt(&mut self, s: &syn::Stmt, last: bool, tail: Tail) -> Option<Stmt> {
        let at = pos(s.span());
        let kind = match s {
            syn::Stmt::Local(l) => self.local(l)?,
            syn::Stmt::Item(i) => {
                return self.rep(i.span(), "R-RS-ITEM", "items inside functions are not in R")
            }
            syn::Stmt::Macro(m) => {
                return self.rep(
                    m.span(),
                    "R-RS-MACRO",
                    "macros other than `vec!` are not in R",
                )
            }
            syn::Stmt::Expr(e, semi) => {
                if last && tail == Tail::Return && semi.is_none() {
                    if let syn::Expr::If(_) = e {
                        if value_if(e) {
                            let v = self.ret_value(e)?;
                            return Some(Stmt {
                                kind: StmtKind::Return(Some(v)),
                                pos: at,
                            });
                        }
                    } else if !block_like(e) && !matches!(e, syn::Expr::Return(_)) {
                        let v = self.ret_value(e)?;
                        return Some(Stmt {
                            kind: StmtKind::Return(Some(v)),
                            pos: at,
                        });
                    }
                }
                self.expr_stmt(e)?
            }
        };
        Some(Stmt { kind, pos: at })
    }

    fn local(&mut self, l: &syn::Local) -> Option<StmtKind> {
        let Some(init) = &l.init else {
            return self.rep(l.span(), "R-RS-LET", "every `let` is initialised");
        };
        if init.diverge.is_some() {
            return self.rep(l.span(), "R-RS-LET", "`let .. else` is not in R");
        }
        let (pi, t) = match &l.pat {
            syn::Pat::Type(pt) => match &*pt.pat {
                syn::Pat::Ident(pi) => (pi, Some(&*pt.ty)),
                other => return self.rep(other.span(), "R-RS-LET", "a `let` binds a name"),
            },
            syn::Pat::Ident(pi) => (pi, None),
            other => return self.rep(other.span(), "R-RS-LET", "a `let` binds a name"),
        };
        if pi.by_ref.is_some() || pi.subpat.is_some() {
            return self.rep(pi.span(), "R-RS-LET", "a `let` binds a name");
        }
        let name = pi.ident.to_string();
        let at = pos(pi.ident.span());
        self.decls.push((name.clone(), pi.mutability.is_some(), at));
        match t {
            None => {
                let syn::Expr::Closure(c) = &*init.expr else {
                    return self.rep(
                        l.span(),
                        "R-RS-LET",
                        "every `let` has a type, except a closure's",
                    );
                };
                let (params, ret, body, cat) = self.closure_parts(c)?;
                let sig = (params.iter().map(|q| q.ty.clone()).collect(), ret.clone());
                let e = Expr::at(ExprKind::Closure { params, ret, body }, cat);
                self.env.bind_local(Local {
                    name: name.clone(),
                    ty: Ty::Closure,
                    kind: LocalKind::Let,
                    closure: Some(sig),
                });
                Some(StmtKind::Let {
                    name,
                    ty: Ty::Closure,
                    init: e,
                })
            }
            Some(t) => {
                let gnames: Vec<String> =
                    self.env.generics.iter().map(|(g, _)| g.clone()).collect();
                let ty = ty::ty(self.cx, t, &gnames)?;
                let e = if ty.is_view() {
                    self.expr(&init.expr, Some(&ty))?
                } else {
                    self.value(&init.expr, Some(&ty))?
                };
                self.env.bind(&name, ty.clone(), LocalKind::Let);
                Some(StmtKind::Let { name, ty, init: e })
            }
        }
    }

    fn expr_stmt(&mut self, e: &syn::Expr) -> Option<StmtKind> {
        match e {
            syn::Expr::Assign(a) => {
                let place = self.expr(&a.left, None)?;
                let t = self.ty_of(&place);
                let value = self.value(&a.right, t.as_ref())?;
                Some(StmtKind::Assign { place, value })
            }
            syn::Expr::Binary(b) if bin_op(&b.op).is_none() => self.rep(
                b.op.span(),
                "R-RS-COMPOUND-ASSIGN",
                "compound assignment is not in R: write `x = x op y`",
            ),
            syn::Expr::If(i) => self.if_stmt(i),
            syn::Expr::While(w) => {
                if let Some(l) = &w.label {
                    return self.rep(l.span(), "R-RS-LABEL", "labels are not in R");
                }
                let is_true = matches!(&*w.cond, syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Bool(b), .. }) if b.value);
                if is_true {
                    let body = self.block(&w.body, Tail::None)?;
                    return Some(StmtKind::Loop { body });
                }
                let cond = self.value(&w.cond, Some(&Ty::Bool))?;
                let body = self.block(&w.body, Tail::None)?;
                Some(StmtKind::While { cond, body })
            }
            syn::Expr::Loop(l) => {
                if let Some(lb) = &l.label {
                    return self.rep(lb.span(), "R-RS-LABEL", "labels are not in R");
                }
                let body = self.block(&l.body, Tail::None)?;
                Some(StmtKind::Loop { body })
            }
            syn::Expr::ForLoop(f) => self.for_loop(f),
            syn::Expr::Match(m) => self.match_stmt(m),
            syn::Expr::Block(b) => {
                if let Some(l) = &b.label {
                    return self.rep(l.span(), "R-RS-LABEL", "labels are not in R");
                }
                Some(StmtKind::Block(self.block(&b.block, Tail::None)?))
            }
            syn::Expr::Break(b) => {
                if b.label.is_some() || b.expr.is_some() {
                    return self.rep(
                        b.span(),
                        "R-RS-LABEL",
                        "`break` has no label and no value in R",
                    );
                }
                Some(StmtKind::Break)
            }
            syn::Expr::Continue(c) => {
                if c.label.is_some() {
                    return self.rep(c.span(), "R-RS-LABEL", "labels are not in R");
                }
                Some(StmtKind::Continue)
            }
            syn::Expr::Return(r) => match &r.expr {
                None => Some(StmtKind::Return(None)),
                Some(e) => Some(StmtKind::Return(Some(self.ret_value(e)?))),
            },
            _ => Some(StmtKind::Expr(self.expr(e, None)?)),
        }
    }

    /// The value of `return e` or a tail `e`: a local returned as a whole
    /// stays a plain variable (C++ `return v;` moves it implicitly).
    fn ret_value(&mut self, e: &syn::Expr) -> Option<Expr> {
        let ret = self.env.ret.clone();
        let x = self.expr(e, Some(&ret))?;
        if let ExprKind::Var(n) = &x.kind {
            if self
                .env
                .lookup(n)
                .is_some_and(|l| matches!(l.kind, LocalKind::Let | LocalKind::Param))
            {
                return Some(x);
            }
        }
        Some(self.auto_move(x))
    }

    fn if_stmt(&mut self, i: &syn::ExprIf) -> Option<StmtKind> {
        let cond = self.value(&i.cond, Some(&Ty::Bool))?;
        let then = self.block(&i.then_branch, Tail::None)?;
        let els = match &i.else_branch {
            None => None,
            Some((_, e)) => match else_branch(e) {
                Else::Block(b) => Some(self.block(b, Tail::None)?),
                Else::If(j) => {
                    let at = pos(j.span());
                    let k = self.if_stmt(j)?;
                    Some(Block {
                        stmts: vec![Stmt { kind: k, pos: at }],
                    })
                }
            },
        };
        Some(StmtKind::If { cond, then, els })
    }

    fn loop_var(&mut self, p: &syn::Pat) -> Option<(String, Pos)> {
        match p {
            syn::Pat::Ident(pi)
                if pi.by_ref.is_none() && pi.mutability.is_none() && pi.subpat.is_none() =>
            {
                Some((pi.ident.to_string(), pos(pi.ident.span())))
            }
            other => self.rep(
                other.span(),
                "R-RS-FOR",
                "a `for` loop binds a name (not `mut`)",
            ),
        }
    }

    fn for_loop(&mut self, f: &syn::ExprForLoop) -> Option<StmtKind> {
        if let Some(l) = &f.label {
            return self.rep(l.span(), "R-RS-LABEL", "labels are not in R");
        }
        let (var, _) = self.loop_var(&f.pat)?;
        match &*f.expr {
            syn::Expr::Range(r) => {
                let (Some(a), Some(b), syn::RangeLimits::HalfOpen(_)) =
                    (&r.start, &r.end, &r.limits)
                else {
                    return self.rep(r.span(), "R-RS-FOR", "a range loop is `for i in a..b`");
                };
                let (start, end) = self.pair(a, b, None)?;
                let t = match self.ty_of(&start) {
                    Some(Ty::Int(i)) => i,
                    _ => match self.ty_of(&end) {
                        Some(Ty::Int(i)) => i,
                        _ => {
                            return self.rep(
                                r.span(),
                                "R-RS-FOR",
                                "the bounds of a range loop are integers",
                            )
                        }
                    },
                };
                self.env.push();
                self.env.bind(&var, Ty::Int(t), LocalKind::LoopVar);
                let body = self.block(&f.body, Tail::None);
                self.env.pop();
                Some(StmtKind::ForRange {
                    var,
                    ty: t,
                    start,
                    end,
                    body: body?,
                })
            }
            syn::Expr::MethodCall(m) if m.args.is_empty() && m.turbofish.is_none() => {
                let (kind, container) = match m.method.to_string().as_str() {
                    "iter" => (ForEachKind::Ref, &*m.receiver),
                    "iter_mut" => (ForEachKind::Mut, &*m.receiver),
                    "copied" => match &*m.receiver {
                        syn::Expr::MethodCall(i) if i.method == "iter" && i.args.is_empty() && i.turbofish.is_none() => {
                            (ForEachKind::Copied, &*i.receiver)
                        }
                        other => return self.rep(other.span(), "R-RS-FOR", "`.copied()` follows `.iter()`"),
                    },
                    _ => return self.rep(f.expr.span(), "R-RS-FOR", "a `for` loop iterates `a..b`, `c.iter()`, `c.iter_mut()` or `c.iter().copied()`"),
                };
                let iter = self.receiver(container)?;
                let Some(elem) = self.ty_of(&iter).and_then(|t| self.env.elem_of(&t)) else {
                    return self.rep(
                        container.span(),
                        "R-RS-FOR",
                        "a `for` loop goes over an array, vector or slice",
                    );
                };
                let vt = match kind {
                    ForEachKind::Copied => elem.clone(),
                    k => Ty::Ref {
                        inner: Box::new(elem.clone()),
                        mutable: k == ForEachKind::Mut,
                    },
                };
                self.env.push();
                self.env.bind(&var, vt, LocalKind::LoopVar);
                let body = self.block(&f.body, Tail::None);
                self.env.pop();
                Some(StmtKind::ForEach {
                    var,
                    elem,
                    kind,
                    iter,
                    body: body?,
                })
            }
            other => self.rep(
                other.span(),
                "R-RS-FOR",
                "a `for` loop iterates `a..b`, `c.iter()`, `c.iter_mut()` or `c.iter().copied()`",
            ),
        }
    }

    fn arm_block(&mut self, a: &syn::Arm) -> Option<Block> {
        if let Some((_, g)) = &a.guard {
            return self.rep(g.span(), "R-RS-PATTERN", "match guards are not in R");
        }
        match &*a.body {
            syn::Expr::Block(b) if b.label.is_none() => self.block(&b.block, Tail::None),
            other => self.rep(
                other.span(),
                "R-RS-PATTERN",
                "a match arm's body is a block",
            ),
        }
    }

    fn match_stmt(&mut self, m: &syn::ExprMatch) -> Option<StmtKind> {
        let sum_arms: Vec<(&syn::Arm, &syn::PatTupleStruct)> = m
            .arms
            .iter()
            .filter_map(|a| match &a.pat {
                syn::Pat::TupleStruct(ts) => Some((a, ts)),
                _ => None,
            })
            .collect();
        if !m.arms.is_empty() && sum_arms.len() == m.arms.len() {
            let syn::Expr::Reference(r) = &*m.expr else {
                return self.rep(
                    m.expr.span(),
                    "R-RS-PATTERN",
                    "a match on a sum type is `match &s { .. }`",
                );
            };
            if r.mutability.is_some() {
                return self.rep(
                    r.span(),
                    "R-RS-PATTERN",
                    "a match on a sum type is `match &s { .. }`",
                );
            }
            let scrutinee = self.expr(&r.expr, None)?;
            let sum = match self.ty_of(&scrutinee) {
                Some(Ty::Named(n)) => Some(n),
                Some(Ty::Ref { inner, .. }) => match *inner {
                    Ty::Named(n) => Some(n),
                    _ => None,
                },
                _ => None,
            };
            let mut arms = Vec::new();
            let mut ok = true;
            for (a, ts) in sum_arms {
                let segs: Vec<String> = ts
                    .path
                    .segments
                    .iter()
                    .map(|s| s.ident.to_string())
                    .collect();
                let binding = match ts.elems.iter().collect::<Vec<_>>().as_slice() {
                    [syn::Pat::Ident(pi)]
                        if pi.by_ref.is_none()
                            && pi.mutability.is_none()
                            && pi.subpat.is_none() =>
                    {
                        pi.ident.to_string()
                    }
                    _ => {
                        self.cx
                            .rep(ts.span(), "R-RS-PATTERN", "a sum arm is `S::V(name)`");
                        ok = false;
                        continue;
                    }
                };
                let [s, v] = segs.as_slice() else {
                    self.cx
                        .rep(ts.path.span(), "R-RS-PATTERN", "a sum arm is `S::V(name)`");
                    ok = false;
                    continue;
                };
                if sum.as_deref() != Some(s.as_str()) {
                    self.cx.rep(
                        ts.path.span(),
                        "R-RS-PATTERN",
                        format!("`{s}` is not the type of the scrutinee"),
                    );
                    ok = false;
                    continue;
                }
                self.env.push();
                self.env.bind(
                    &binding,
                    Ty::Ref {
                        inner: Box::new(Ty::Named(v.clone())),
                        mutable: false,
                    },
                    LocalKind::Binding,
                );
                let body = self.arm_block(a);
                self.env.pop();
                match body {
                    Some(body) => arms.push(SumArm {
                        variant: v.clone(),
                        binding,
                        body,
                    }),
                    None => ok = false,
                }
            }
            return ok.then_some(StmtKind::MatchSum { scrutinee, arms });
        }
        let scrutinee = self.expr(&m.expr, None)?;
        let st = self.ty_of(&scrutinee);
        let mut arms = Vec::new();
        let mut default = None;
        let n = m.arms.len();
        let mut ok = true;
        for (i, a) in m.arms.iter().enumerate() {
            if let syn::Pat::Wild(_) = a.pat {
                if i + 1 != n {
                    self.cx
                        .rep(a.pat.span(), "R-RS-PATTERN", "`_` is the last arm");
                    ok = false;
                }
                match self.arm_block(a) {
                    Some(b) => default = Some(b),
                    None => ok = false,
                }
                continue;
            }
            let cases: Vec<&syn::Pat> = match &a.pat {
                syn::Pat::Or(o) => o.cases.iter().collect(),
                p => vec![p],
            };
            let mut pats = Vec::new();
            for c in cases {
                match self.pattern(c, st.as_ref()) {
                    Some(p) => pats.push(p),
                    None => ok = false,
                }
            }
            match self.arm_block(a) {
                Some(body) => arms.push(Arm { pats, body }),
                None => ok = false,
            }
        }
        ok.then_some(StmtKind::Match {
            scrutinee,
            arms,
            default,
        })
    }

    fn pattern(&mut self, p: &syn::Pat, scrutinee: Option<&Ty>) -> Option<Pat> {
        match p {
            syn::Pat::Lit(l) => match &l.lit {
                syn::Lit::Int(i) => {
                    let v = i.base10_parse::<i128>().ok()?;
                    if !matches!(i.suffix(), "") && Int::from_rust(i.suffix()).is_none() {
                        return self.rep(i.span(), "R-RS-LITERAL", "a bad integer suffix");
                    }
                    if let (Some(s), Some(Ty::Int(t))) = (Int::from_rust(i.suffix()), scrutinee) {
                        if s != *t {
                            return self.rep(
                                i.span(),
                                "R-RS-PATTERN",
                                "the pattern's suffix is not the scrutinee's type",
                            );
                        }
                    }
                    Some(Pat::Int(v))
                }
                _ => self.rep(
                    l.span(),
                    "R-RS-PATTERN",
                    "patterns are integer literals and enum variants",
                ),
            },
            syn::Pat::Path(pp) if pp.qself.is_none() => {
                let segs: Vec<String> = pp
                    .path
                    .segments
                    .iter()
                    .map(|s| s.ident.to_string())
                    .collect();
                match segs.as_slice() {
                    [t, m] if Int::from_rust(t).is_some() && (m == "MAX" || m == "MIN") => {
                        let i = Int::from_rust(t)?;
                        Some(Pat::Int(if m == "MAX" { i.max() } else { i.min() }))
                    }
                    [e, v] => Some(Pat::Variant {
                        enum_name: e.clone(),
                        variant: v.clone(),
                    }),
                    _ => self.rep(pp.span(), "R-RS-PATTERN", "an enum pattern is `E::A`"),
                }
            }
            other => self.rep(
                other.span(),
                "R-RS-PATTERN",
                "patterns are integer literals and enum variants",
            ),
        }
    }

    // ---- Expressions ----------------------------------------------------

    /// An expression used by value: a non-`Copy` place is moved.
    pub(super) fn value(&mut self, e: &syn::Expr, want: Option<&Ty>) -> Option<Expr> {
        let x = self.expr(e, want)?;
        Some(self.auto_move(x))
    }

    fn auto_move(&self, x: Expr) -> Expr {
        if is_place(&x) {
            if let Some(t) = self.ty_of(&x) {
                if !t.is_view() && t != Ty::Closure && !self.env.is_copy(&t) {
                    let at = x.pos;
                    return Expr::at(ExprKind::Move(Box::new(x)), at);
                }
            }
        }
        x
    }

    /// An argument for a parameter of type `t`: references and views are
    /// written (`&x`, `&mut x`, or a reference passed on); values are used
    /// by value.
    fn arg(&mut self, e: &syn::Expr, t: Option<&Ty>) -> Option<Expr> {
        match t {
            Some(t) if t.is_view() => self.expr(e, Some(t)),
            _ => self.value(e, t),
        }
    }

    fn args(
        &mut self,
        args: &syn::punctuated::Punctuated<syn::Expr, syn::Token![,]>,
        params: &[Ty],
    ) -> Option<Vec<Expr>> {
        let mut out = Vec::new();
        let mut ok = true;
        for (i, a) in args.iter().enumerate() {
            match self.arg(a, params.get(i)) {
                Some(x) => out.push(x),
                None => ok = false,
            }
        }
        ok.then_some(out)
    }

    /// The receiver of a method or base of a field or index: a `Box` is
    /// dereferenced, as Rust does automatically.
    fn receiver(&mut self, e: &syn::Expr) -> Option<Expr> {
        if unsuffixed(e) {
            return self.rep(
                e.span(),
                "R-RS-LITERAL",
                "an unsuffixed literal has no methods: write `5i32`",
            );
        }
        let x = self.expr(e, None)?;
        Some(self.unbox(x))
    }

    fn unbox(&self, x: Expr) -> Expr {
        if let Some(Ty::Boxed(_)) = self.ty_of(&x) {
            let at = x.pos;
            return Expr::at(ExprKind::Unbox(Box::new(x)), at);
        }
        x
    }

    /// Two operands that must have the same type: an unsuffixed literal
    /// takes the other's type.
    fn pair(&mut self, a: &syn::Expr, b: &syn::Expr, want: Option<&Ty>) -> Option<(Expr, Expr)> {
        if unsuffixed(a) && !unsuffixed(b) {
            let r = self.expr(b, want)?;
            let t = self.ty_of(&r);
            let l = self.expr(a, t.as_ref().or(want))?;
            Some((l, r))
        } else {
            let l = self.expr(a, want)?;
            let t = self.ty_of(&l);
            let r = self.expr(b, t.as_ref().or(want))?;
            Some((l, r))
        }
    }

    /// An expression where a value of type `want` is expected.
    pub(super) fn expr(&mut self, e: &syn::Expr, want: Option<&Ty>) -> Option<Expr> {
        let at = pos(e.span());
        let mk = |k| Some(Expr::at(k, at));
        match e {
            syn::Expr::Paren(p) => {
                let mut x = self.expr(&p.expr, want)?;
                x.pos = at;
                Some(x)
            }
            syn::Expr::Lit(l) => self.lit(&l.lit, want, at),
            syn::Expr::Unary(u) => match &u.op {
                syn::UnOp::Neg(_) => {
                    if let Some((v, t)) = int_literal(e) {
                        let t = t.or(match want {
                            Some(Ty::Int(i)) => Some(*i),
                            _ => None,
                        });
                        return mk(ExprKind::Int {
                            value: v,
                            ty: t.unwrap_or(Int::I32),
                        });
                    }
                    let x = self.expr(&u.expr, want)?;
                    mk(ExprKind::Unary {
                        op: UnOp::Neg,
                        e: Box::new(x),
                    })
                }
                syn::UnOp::Not(_) => {
                    let x = self.expr(&u.expr, want)?;
                    let op = if self.ty_of(&x) == Some(Ty::Bool) {
                        UnOp::Not
                    } else {
                        UnOp::BitNot
                    };
                    mk(ExprKind::Unary { op, e: Box::new(x) })
                }
                syn::UnOp::Deref(_) => {
                    let x = self.expr(&u.expr, None)?;
                    match self.ty_of(&x) {
                        Some(Ty::Boxed(_)) => mk(ExprKind::Unbox(Box::new(x))),
                        _ => mk(ExprKind::Deref(Box::new(x))),
                    }
                }
                // `syn::UnOp` is `#[non_exhaustive]`: syn 2 has no other
                // operator today, but a later one must be rejected.
                other => self.rep(other.span(), "R-RS-EXPR", "this operator is not in R"),
            },
            syn::Expr::Binary(b) => {
                let Some(op) = bin_op(&b.op) else {
                    return self.rep(
                        b.op.span(),
                        "R-RS-COMPOUND-ASSIGN",
                        "compound assignment is not in R: write `x = x op y`",
                    );
                };
                let (l, r) = match op {
                    BinOp::Shl | BinOp::Shr => {
                        let l = self.expr(&b.left, want)?;
                        let r = self.expr(&b.right, None)?;
                        (l, r)
                    }
                    BinOp::And | BinOp::Or => {
                        let l = self.expr(&b.left, Some(&Ty::Bool))?;
                        let r = self.expr(&b.right, Some(&Ty::Bool))?;
                        (l, r)
                    }
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        self.pair(&b.left, &b.right, None)?
                    }
                    _ => self.pair(&b.left, &b.right, want)?,
                };
                mk(ExprKind::Binary {
                    op,
                    l: Box::new(l),
                    r: Box::new(r),
                })
            }
            syn::Expr::Cast(c) => {
                let t = match &*c.ty {
                    syn::Type::Path(p) => p
                        .path
                        .get_ident()
                        .and_then(|i| Int::from_rust(&i.to_string())),
                    _ => None,
                };
                let Some(t) = t else {
                    return self.rep(c.ty.span(), "R-RS-TYPE", "`as` converts to an integer type");
                };
                let x = self.expr(&c.expr, None)?;
                mk(ExprKind::Cast {
                    kind: CastKind::As,
                    ty: t,
                    e: Box::new(x),
                })
            }
            syn::Expr::Path(p) => self.path(p, want, at),
            syn::Expr::Call(c) => self.call(c, want, at),
            syn::Expr::MethodCall(m) => self.method_call(m, want, at),
            syn::Expr::Field(f) => {
                let syn::Member::Named(name) = &f.member else {
                    return self.rep(f.member.span(), "R-RS-EXPR", "tuple fields are not in R");
                };
                let base = self.receiver(&f.base)?;
                mk(ExprKind::Field {
                    e: Box::new(base),
                    name: name.to_string(),
                })
            }
            syn::Expr::Index(i) => {
                if let syn::Expr::Range(_) = &*i.index {
                    return self.rep(
                        i.span(),
                        "R-RS-EXPR",
                        "a subslice is `&s[a..]` or `&s[..n]`",
                    );
                }
                let base = self.receiver(&i.expr)?;
                let idx = self.value(&i.index, Some(&Ty::Int(Int::Usize)))?;
                mk(ExprKind::Index {
                    e: Box::new(base),
                    idx: Box::new(idx),
                })
            }
            syn::Expr::Reference(r) => {
                let mutable = r.mutability.is_some();
                if let syn::Expr::Index(ix) = &*r.expr {
                    if let syn::Expr::Range(rg) = &*ix.index {
                        if !matches!(rg.limits, syn::RangeLimits::HalfOpen(_)) {
                            return self.rep(
                                rg.span(),
                                "R-RS-EXPR",
                                "a subslice is `&s[a..]` or `&s[..n]`",
                            );
                        }
                        let base = self.receiver(&ix.expr)?;
                        let usize_t = Ty::Int(Int::Usize);
                        return match (&rg.start, &rg.end) {
                            (Some(a), None) => {
                                let start = self.value(a, Some(&usize_t))?;
                                mk(ExprKind::SliceFrom {
                                    e: Box::new(base),
                                    start: Box::new(start),
                                    mutable,
                                })
                            }
                            (None, Some(b)) => {
                                let end = self.value(b, Some(&usize_t))?;
                                mk(ExprKind::SliceTo {
                                    e: Box::new(base),
                                    end: Box::new(end),
                                    mutable,
                                })
                            }
                            _ => self.rep(
                                rg.span(),
                                "R-RS-EXPR",
                                "a subslice is `&s[a..]` or `&s[..n]`",
                            ),
                        };
                    }
                }
                let inner = match want {
                    Some(Ty::Ref { inner, .. }) => Some(&**inner),
                    _ => None,
                };
                let x = self.expr(&r.expr, inner)?;
                mk(ExprKind::Borrow {
                    mutable,
                    e: Box::new(x),
                })
            }
            syn::Expr::Struct(s) => self.struct_lit(s, at),
            syn::Expr::Array(a) => {
                let mut elem = match want {
                    Some(Ty::Array(t, _)) => Some((**t).clone()),
                    _ => None,
                };
                let mut elems = Vec::new();
                for x in &a.elems {
                    let v = self.value(x, elem.as_ref())?;
                    if elem.is_none() {
                        elem = self.ty_of(&v);
                    }
                    elems.push(v);
                }
                let Some(elem) = elem else {
                    return self.rep(
                        a.span(),
                        "R-RS-INFER",
                        "the element type of this array is not known",
                    );
                };
                mk(ExprKind::ArrayLit { elem, elems })
            }
            syn::Expr::Repeat(r) => {
                let len = match &*r.len {
                    syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Int(i),
                        ..
                    }) if matches!(i.suffix(), "" | "usize") => {
                        Len::Lit(i.base10_parse::<u64>().ok()?)
                    }
                    syn::Expr::Path(p) if p.qself.is_none() && p.path.get_ident().is_some() => {
                        Len::Const(
                            p.path
                                .get_ident()
                                .map(|i| i.to_string())
                                .unwrap_or_default(),
                        )
                    }
                    other => {
                        return self.rep(
                            other.span(),
                            "R-RS-EXPR",
                            "a repeat length is a literal or a constant",
                        )
                    }
                };
                let want_elem = match want {
                    Some(Ty::Array(t, _)) => Some((**t).clone()),
                    _ => None,
                };
                let value = self.value(&r.expr, want_elem.as_ref())?;
                let Some(elem) = want_elem.or_else(|| self.ty_of(&value)) else {
                    return self.rep(
                        r.span(),
                        "R-RS-INFER",
                        "the element type of this array is not known",
                    );
                };
                mk(ExprKind::ArrayRepeat {
                    elem,
                    value: Box::new(value),
                    len,
                })
            }
            syn::Expr::Macro(m) => self.vec_macro(&m.mac, want, at),
            syn::Expr::If(i) => self.cond(i, want, at),
            syn::Expr::Closure(c) => self.closure(c),
            syn::Expr::Unsafe(u) => self.rep(u.span(), "R-RS-UNSAFE", "`unsafe` is not in R"),
            syn::Expr::Assign(a) => {
                self.rep(a.span(), "R-RS-EXPR", "assignment is a statement in R")
            }
            other => self.rep(other.span(), "R-RS-EXPR", "this expression is not in R"),
        }
    }

    fn lit(&mut self, l: &syn::Lit, want: Option<&Ty>, at: Pos) -> Option<Expr> {
        let mk = |k| Some(Expr::at(k, at));
        match l {
            syn::Lit::Int(i) => {
                let Ok(v) = i.base10_parse::<i128>() else {
                    return self.rep(
                        i.span(),
                        "R-RS-LITERAL",
                        "an integer literal too large for R",
                    );
                };
                let t = match i.suffix() {
                    "" => match want {
                        Some(Ty::Int(t)) => *t,
                        _ => Int::I32,
                    },
                    s => match Int::from_rust(s) {
                        Some(t) => t,
                        None => {
                            return self.rep(
                                i.span(),
                                "R-RS-LITERAL",
                                format!("the suffix `{s}` is not an integer type of R"),
                            )
                        }
                    },
                };
                mk(ExprKind::Int { value: v, ty: t })
            }
            syn::Lit::Bool(b) => mk(ExprKind::Bool(b.value)),
            syn::Lit::Str(s) => {
                if s.token().to_string().starts_with('r') {
                    return self.rep(s.span(), "R-RS-LITERAL", "raw strings are not in R");
                }
                if !s.suffix().is_empty() {
                    return self.rep(s.span(), "R-RS-LITERAL", "a literal suffix is not in R");
                }
                mk(ExprKind::Str(s.value()))
            }
            syn::Lit::Float(_) => self.rep(l.span(), "R-RS-LITERAL", "floating point is not in R"),
            other => self.rep(
                other.span(),
                "R-RS-LITERAL",
                "characters and byte strings are not in R",
            ),
        }
    }

    fn path(&mut self, p: &syn::ExprPath, want: Option<&Ty>, at: Pos) -> Option<Expr> {
        let mk = |k| Some(Expr::at(k, at));
        if p.qself.is_some()
            || p.path.leading_colon.is_some()
            || p.path.segments.iter().any(|s| !s.arguments.is_none())
        {
            return self.rep(p.span(), "R-RS-EXPR", "this path is not in R");
        }
        let segs: Vec<String> = p
            .path
            .segments
            .iter()
            .map(|s| s.ident.to_string())
            .collect();
        match segs.as_slice() {
            [n] if n == "None" => match want {
                Some(t @ Ty::Option(_)) => mk(ExprKind::None_(t.clone())),
                _ => self.rep(
                    p.span(),
                    "R-RS-INFER",
                    "`None` where no Option type is expected",
                ),
            },
            [n] if n == "self" => mk(ExprKind::SelfRef),
            [n] => mk(ExprKind::Var(n.clone())),
            [t, m] if Int::from_rust(t).is_some() && (m == "MAX" || m == "MIN") => {
                let i = Int::from_rust(t)?;
                mk(ExprKind::Int {
                    value: if m == "MAX" { i.max() } else { i.min() },
                    ty: i,
                })
            }
            [e, v] if matches!(self.env.p.type_def(e), Some(TypeDef::Enum { .. })) => {
                mk(ExprKind::Variant {
                    enum_name: e.clone(),
                    variant: v.clone(),
                })
            }
            _ => self.rep(p.span(), "R-RS-EXPR", "this path is not in R"),
        }
    }

    fn call(&mut self, c: &syn::ExprCall, want: Option<&Ty>, at: Pos) -> Option<Expr> {
        let mk = |k| Some(Expr::at(k, at));
        let syn::Expr::Path(fp) = &*c.func else {
            return self.rep(c.func.span(), "R-RS-EXPR", "a call names a function");
        };
        if fp.qself.is_some()
            || fp.path.leading_colon.is_some()
            || fp.path.segments.iter().any(|s| !s.arguments.is_none())
        {
            return self.rep(
                fp.span(),
                "R-RS-EXPR",
                "explicit type arguments are not in R",
            );
        }
        let segs: Vec<String> = fp
            .path
            .segments
            .iter()
            .map(|s| s.ident.to_string())
            .collect();
        let one = |me: &mut Self| -> Option<&syn::Expr> {
            if c.args.len() == 1 {
                c.args.first()
            } else {
                me.rep(c.span(), "R-RS-EXPR", "this call takes one argument")
            }
        };
        match segs
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice()
        {
            ["Some"] => {
                let a = one(self)?;
                let inner = match want {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                let x = self.value(a, inner.as_ref())?;
                mk(ExprKind::Some_(Box::new(x)))
            }
            ["Ok"] => {
                let a = one(self)?;
                let Some(w @ Ty::Result(t, _)) = want else {
                    return self.rep(
                        c.span(),
                        "R-RS-INFER",
                        "`Ok(e)` where no Result type is expected",
                    );
                };
                let x = self.value(a, Some(t))?;
                mk(ExprKind::Ok_ {
                    ty: w.clone(),
                    e: Box::new(x),
                })
            }
            ["Err"] => {
                let a = one(self)?;
                let Some(Ty::Result(_, er)) = want else {
                    return self.rep(
                        c.span(),
                        "R-RS-INFER",
                        "`Err(e)` where no Result type is expected",
                    );
                };
                let x = self.value(a, Some(er))?;
                mk(ExprKind::Err_(Box::new(x)))
            }
            [f] => {
                if let Some(Local {
                    closure: Some((params, _)),
                    ..
                }) = self.env.lookup(f).cloned()
                {
                    let args = self.args(&c.args, &params)?;
                    return mk(ExprKind::CallLocal {
                        func: f.to_string(),
                        args,
                    });
                }
                let name = if *f == "cxx_main" { "main" } else { f };
                let params: Vec<Ty> = self
                    .env
                    .p
                    .function(name)
                    .map(|g| g.params.iter().map(|q| q.ty.clone()).collect())
                    .unwrap_or_default();
                let args = self.args(&c.args, &params)?;
                mk(ExprKind::Call {
                    func: name.to_string(),
                    args,
                })
            }
            ["cb", b @ ("print" | "println")] => {
                let a = one(self)?;
                let x = self.expr(a, None)?;
                mk(ExprKind::Builtin {
                    f: if *b == "print" {
                        Builtin::Print
                    } else {
                        Builtin::Println
                    },
                    args: vec![x],
                })
            }
            ["cb", "abort"] => {
                if !c.args.is_empty() {
                    return self.rep(c.span(), "R-RS-EXPR", "`cb::abort()` takes no arguments");
                }
                mk(ExprKind::Builtin {
                    f: Builtin::Abort,
                    args: vec![],
                })
            }
            ["String", "from"] => {
                let a = one(self)?;
                let x = self.expr(a, Some(&Ty::Str))?;
                mk(ExprKind::StringFrom(Box::new(x)))
            }
            ["Box", "new"] => {
                let a = one(self)?;
                let inner = match want {
                    Some(Ty::Boxed(t)) => Some((**t).clone()),
                    _ => None,
                };
                let x = self.value(a, inner.as_ref())?;
                let Some(t) = inner.or_else(|| self.ty_of(&x)) else {
                    return self.rep(c.span(), "R-RS-INFER", "the type in this Box is not known");
                };
                mk(ExprKind::BoxNew {
                    ty: t,
                    e: Box::new(x),
                })
            }
            ["Vec", "new"] => {
                if !c.args.is_empty() {
                    return self.rep(c.span(), "R-RS-EXPR", "`Vec::new()` takes no arguments");
                }
                let Some(Ty::Vec(t)) = want else {
                    return self.rep(
                        c.span(),
                        "R-RS-INFER",
                        "`Vec::new()` where no Vec type is expected",
                    );
                };
                mk(ExprKind::VecLit {
                    elem: (**t).clone(),
                    elems: vec![],
                })
            }
            [t, "try_from"] if Int::from_rust(t).is_some() => self.rep(
                c.span(),
                "R-RS-EXPR",
                "a checked conversion is `T::try_from(e).unwrap()`",
            ),
            [s, v] => match self.env.p.type_def(s) {
                Some(TypeDef::Sum { .. }) => {
                    let a = one(self)?;
                    let x = self.value(a, Some(&Ty::Named(v.to_string())))?;
                    mk(ExprKind::SumLit {
                        sum: s.to_string(),
                        variant: v.to_string(),
                        e: Box::new(x),
                    })
                }
                Some(TypeDef::Struct { .. }) => {
                    let params: Vec<Ty> = self
                        .env
                        .method(s, v)
                        .map(|g| g.params.iter().map(|q| q.ty.clone()).collect())
                        .unwrap_or_default();
                    let args = self.args(&c.args, &params)?;
                    mk(ExprKind::AssocCall {
                        ty: s.to_string(),
                        func: v.to_string(),
                        args,
                    })
                }
                _ => self.rep(fp.span(), "R-RS-EXPR", "this function is not in R"),
            },
            _ => self.rep(fp.span(), "R-RS-EXPR", "this function is not in R"),
        }
    }

    fn method_call(&mut self, m: &syn::ExprMethodCall, want: Option<&Ty>, at: Pos) -> Option<Expr> {
        let mk = |k| Some(Expr::at(k, at));
        if m.turbofish.is_some() {
            return self.rep(
                m.span(),
                "R-RS-EXPR",
                "explicit type arguments are not in R",
            );
        }
        let name = m.method.to_string();
        if name == "unwrap" && m.args.is_empty() {
            // `T::try_from(e).unwrap()` and `v.pop().unwrap()`.
            if let syn::Expr::Call(c) = &*m.receiver {
                if let syn::Expr::Path(fp) = &*c.func {
                    let segs: Vec<String> = fp
                        .path
                        .segments
                        .iter()
                        .map(|s| s.ident.to_string())
                        .collect();
                    if let [t, f] = segs.as_slice() {
                        if let (Some(i), "try_from", 1) =
                            (Int::from_rust(t), f.as_str(), c.args.len())
                        {
                            let x = self.expr(&c.args[0], None)?;
                            return mk(ExprKind::Cast {
                                kind: CastKind::Checked,
                                ty: i,
                                e: Box::new(x),
                            });
                        }
                    }
                }
            }
            if let syn::Expr::MethodCall(p) = &*m.receiver {
                if p.method == "pop" && p.args.is_empty() && p.turbofish.is_none() {
                    let recv = self.receiver(&p.receiver)?;
                    return mk(ExprKind::Method {
                        recv: Box::new(recv),
                        m: Method::PopBack,
                        args: vec![],
                    });
                }
            }
        }
        match name.as_str() {
            "pop" => {
                return self.rep(
                    m.span(),
                    "R-RS-EXPR",
                    "`pop` is written `v.pop().unwrap();`",
                )
            }
            "iter" | "iter_mut" | "copied" => {
                return self.rep(
                    m.span(),
                    "R-RS-FOR",
                    "iterators appear only as the iterator of a `for` loop",
                )
            }
            _ => {}
        }
        if unsuffixed(&m.receiver) {
            return self.rep(
                m.receiver.span(),
                "R-RS-LITERAL",
                "an unsuffixed literal has no methods: write `5i32`",
            );
        }
        let recv0 = self.expr(&m.receiver, None)?;
        let rt = self.ty_of(&recv0);
        // A method of the program?
        let owner = rt.as_ref().and_then(|t| match t {
            Ty::Boxed(inner) => self.env.struct_of(inner),
            t => self.env.struct_of(t),
        });
        if let Some(s) = owner {
            if let Some(f) = self.env.method(&s, &name) {
                let params: Vec<Ty> = f.params.iter().map(|q| q.ty.clone()).collect();
                let recv = self.unbox(recv0);
                let args = self.args(&m.args, &params)?;
                return mk(ExprKind::MethodCall {
                    recv: Box::new(recv),
                    method: name,
                    args,
                });
            }
        }
        if name == "clone" {
            if !m.args.is_empty() {
                return self.rep(m.span(), "R-RS-EXPR", "`clone` takes no arguments");
            }
            // Through a reference the core writes `Clone(Deref(r))`.
            let recv = match self.ty_of(&recv0) {
                Some(Ty::Ref { .. }) => {
                    let at = recv0.pos;
                    Expr::at(ExprKind::Deref(Box::new(recv0)), at)
                }
                _ => recv0,
            };
            return mk(ExprKind::Clone(Box::new(recv)));
        }
        let Some(meth) = builtin_method(&name) else {
            return self.rep(
                m.method.span(),
                "R-RS-EXPR",
                format!("the method `{name}` is not in R"),
            );
        };
        let recv = self.unbox(recv0);
        let rt = self.ty_of(&recv);
        let base = match &rt {
            Some(Ty::Ref { inner, .. }) => Some((**inner).clone()),
            t => t.clone(),
        };
        let arg_want: Option<Ty> = match meth {
            Method::WrappingAdd | Method::WrappingSub | Method::WrappingMul => rt.clone(),
            Method::Push => match &base {
                Some(Ty::Vec(t)) => Some((**t).clone()),
                _ => None,
            },
            Method::UnwrapOr => match &base {
                Some(Ty::Option(t)) => Some((**t).clone()),
                _ => None,
            },
            Method::PushStr => Some(Ty::Str),
            _ => None,
        };
        let mut args = Vec::new();
        for a in &m.args {
            let x = if meth == Method::PushStr {
                self.expr(a, arg_want.as_ref())?
            } else {
                self.value(a, arg_want.as_ref())?
            };
            args.push(x);
        }
        let _ = want;
        mk(ExprKind::Method {
            recv: Box::new(recv),
            m: meth,
            args,
        })
    }

    fn struct_lit(&mut self, s: &syn::ExprStruct, at: Pos) -> Option<Expr> {
        if s.qself.is_some() || s.rest.is_some() || s.dot2_token.is_some() {
            return self.rep(s.span(), "R-RS-EXPR", "struct update syntax is not in R");
        }
        let Some(name) = s.path.get_ident().map(|i| i.to_string()) else {
            return self.rep(
                s.path.span(),
                "R-RS-EXPR",
                "a struct literal names a struct of the program",
            );
        };
        let decl = self.env.struct_fields(&name).unwrap_or(&[]);
        let mut fields = Vec::new();
        for fv in &s.fields {
            let syn::Member::Named(id) = &fv.member else {
                return self.rep(fv.span(), "R-RS-EXPR", "fields are named");
            };
            let fname = id.to_string();
            let t = decl.iter().find(|f| f.name == fname).map(|f| f.ty.clone());
            let v = self.value(&fv.expr, t.as_ref())?;
            fields.push((fname, v));
        }
        Some(Expr::at(ExprKind::StructLit { name, fields }, at))
    }

    fn vec_macro(&mut self, mac: &syn::Macro, want: Option<&Ty>, at: Pos) -> Option<Expr> {
        if !mac.path.is_ident("vec") {
            return self.rep(
                mac.span(),
                "R-RS-MACRO",
                "macros other than `vec!` are not in R",
            );
        }
        let mut elem = match want {
            Some(Ty::Vec(t)) => Some((**t).clone()),
            _ => None,
        };
        if let Ok(rep) = mac.parse_body_with(|input: syn::parse::ParseStream| {
            let v: syn::Expr = input.parse()?;
            input.parse::<syn::Token![;]>()?;
            let n: syn::Expr = input.parse()?;
            if !input.is_empty() {
                return Err(input.error("trailing tokens"));
            }
            Ok((v, n))
        }) {
            let value = self.value(&rep.0, elem.as_ref())?;
            let count = self.value(&rep.1, Some(&Ty::Int(Int::Usize)))?;
            let Some(elem) = elem.or_else(|| self.ty_of(&value)) else {
                return self.rep(
                    mac.span(),
                    "R-RS-INFER",
                    "the element type of this vector is not known",
                );
            };
            return Some(Expr::at(
                ExprKind::VecRepeat {
                    elem,
                    value: Box::new(value),
                    count: Box::new(count),
                },
                at,
            ));
        }
        let Ok(list) = mac.parse_body_with(
            syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated,
        ) else {
            return self.rep(mac.span(), "R-RS-EXPR", "`vec![a, b]` or `vec![x; n]`");
        };
        let mut elems = Vec::new();
        for x in &list {
            let v = self.value(x, elem.as_ref())?;
            if elem.is_none() {
                elem = self.ty_of(&v);
            }
            elems.push(v);
        }
        let Some(elem) = elem else {
            return self.rep(
                mac.span(),
                "R-RS-INFER",
                "the element type of this vector is not known",
            );
        };
        Some(Expr::at(ExprKind::VecLit { elem, elems }, at))
    }

    fn cond(&mut self, i: &syn::ExprIf, want: Option<&Ty>, at: Pos) -> Option<Expr> {
        let Some((_, els)) = &i.else_branch else {
            return self.rep(
                i.span(),
                "R-RS-EXPR",
                "an `if` used as a value has an `else`",
            );
        };
        let Some(te) = value_block(&i.then_branch) else {
            return self.rep(
                i.then_branch.span(),
                "R-RS-EXPR",
                "a branch of an `if` value is `{ e }`",
            );
        };
        let c = self.value(&i.cond, Some(&Ty::Bool))?;
        let t = self.value(te, want)?;
        let tt = self.ty_of(&t);
        let w = want.cloned().or(tt);
        let f = match else_branch(els) {
            Else::If(j) => self.cond(j, w.as_ref(), pos(j.span()))?,
            Else::Block(b) => {
                let Some(fe) = value_block(b) else {
                    return self.rep(
                        b.span(),
                        "R-RS-EXPR",
                        "a branch of an `if` value is `{ e }`",
                    );
                };
                self.value(fe, w.as_ref())?
            }
        };
        Some(Expr::at(
            ExprKind::Cond {
                c: Box::new(c),
                t: Box::new(t),
                f: Box::new(f),
            },
            at,
        ))
    }

    fn closure(&mut self, c: &syn::ExprClosure) -> Option<Expr> {
        let (params, ret, body, at) = self.closure_parts(c)?;
        Some(Expr::at(ExprKind::Closure { params, ret, body }, at))
    }

    /// The parameters, return type, body and position of a closure.
    fn closure_parts(&mut self, c: &syn::ExprClosure) -> Option<(Vec<Param>, Ty, Block, Pos)> {
        let at = pos(c.span());
        if c.lifetimes.is_some()
            || c.constness.is_some()
            || c.movability.is_some()
            || c.asyncness.is_some()
            || c.capture.is_some()
        {
            return self.rep(
                c.span(),
                "R-RS-EXPR",
                "a closure of R is `|x: T| -> R { .. }`",
            );
        }
        let gnames: Vec<String> = self.env.generics.iter().map(|(g, _)| g.clone()).collect();
        let mut params = Vec::new();
        for p in &c.inputs {
            let syn::Pat::Type(pt) = p else {
                return self.rep(p.span(), "R-RS-EXPR", "closure parameters have types");
            };
            let syn::Pat::Ident(pi) = &*pt.pat else {
                return self.rep(pt.pat.span(), "R-RS-EXPR", "a closure parameter is a name");
            };
            let t = ty::ty(self.cx, &pt.ty, &gnames)?;
            self.decls.push((
                pi.ident.to_string(),
                pi.mutability.is_some(),
                pos(pi.ident.span()),
            ));
            params.push(Param {
                name: pi.ident.to_string(),
                ty: t,
            });
        }
        let ret = match &c.output {
            syn::ReturnType::Default => Ty::Unit,
            syn::ReturnType::Type(_, t) => ty::ty(self.cx, t, &gnames)?,
        };
        let syn::Expr::Block(b) = &*c.body else {
            return self.rep(c.body.span(), "R-RS-EXPR", "a closure's body is a block");
        };
        let saved = std::mem::replace(&mut self.env.ret, ret.clone());
        self.env.push();
        for q in &params {
            self.env.bind(&q.name, q.ty.clone(), LocalKind::Param);
        }
        let tail = if ret == Ty::Unit {
            Tail::Unit
        } else {
            Tail::Return
        };
        let body = self.block(&b.block, tail);
        self.env.pop();
        self.env.ret = saved;
        Some((params, ret, body?, at))
    }
}
