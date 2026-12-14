//! The walk over a program that applies the rules of docs/bijection.md §6
//! on top of the typing in [`super::types`].

use super::moves;
use super::types::{show, Env, Local, LocalKind, TypeError};
use crate::core::{
    valid_ident, BinOp, Block, Builtin, CastKind, Expr, ExprKind, ForEachKind, Function, Int,
    Method, Pat, Pos, Program, Receiver, Stmt, StmtKind, Ty, TypeDef,
};
use crate::{finding, Finding};
use std::collections::BTreeSet;

/// Checks a whole program.
pub(super) fn check_program(p: &Program, file: &str) -> Vec<Finding> {
    let mut c = Checker {
        p,
        file,
        out: Vec::new(),
        ctor_of: None,
        effects: Effects::of(p),
    };
    c.items();
    c.out
}

struct Checker<'p, 'f> {
    p: &'p Program,
    file: &'f str,
    out: Vec<Finding>,
    /// While checking the body of the constructor `new` of a struct.
    ctor_of: Option<String>,
    /// Which functions can print or mutate, for R-CORE-ORDER.
    effects: Effects,
}

/// What encloses a statement, for `break` and `continue`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Brk {
    Loop,
    Match,
}

/// How an expression's value is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cx {
    /// Consumed by value.
    Value,
    /// A direct argument of a call (a borrow is allowed here).
    Arg,
    /// The value of `return` (a local is moved out implicitly).
    Ret,
    /// The initialiser of a `let` (closures and fresh values with a
    /// destructor are allowed here).
    Init,
    /// Read through an automatic reference: field and index bases, method
    /// receivers, borrow and clone operands.
    Place,
    /// An operand of `==`, `!=`, ...: compared by reference.
    Cmp,
}

impl Cx {
    fn by_value(self) -> bool {
        matches!(self, Cx::Value | Cx::Arg | Cx::Ret | Cx::Init)
    }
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

/// The variable at the root of a place (`self` for `self.x`).
pub(super) fn root(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Var(n) => Some(n),
        ExprKind::SelfRef => Some("self"),
        ExprKind::Field { e, .. }
        | ExprKind::Index { e, .. }
        | ExprKind::Unbox(e)
        | ExprKind::Deref(e)
        | ExprKind::SliceFrom { e, .. }
        | ExprKind::SliceTo { e, .. } => root(e),
        _ => None,
    }
}

/// Calls `f` on `e` and every expression inside it, closure bodies
/// included.
pub(super) fn each_expr<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    f(e);
    match &e.kind {
        ExprKind::Int { .. }
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::Var(_)
        | ExprKind::None_(_)
        | ExprKind::Variant { .. }
        | ExprKind::SelfRef => {}
        ExprKind::Unary { e, .. }
        | ExprKind::Cast { e, .. }
        | ExprKind::Borrow { e, .. }
        | ExprKind::Deref(e)
        | ExprKind::Field { e, .. }
        | ExprKind::Clone(e)
        | ExprKind::Move(e)
        | ExprKind::StringFrom(e)
        | ExprKind::Some_(e)
        | ExprKind::Unbox(e)
        | ExprKind::BoxNew { e, .. }
        | ExprKind::Ok_ { e, .. }
        | ExprKind::Err_(e)
        | ExprKind::SumLit { e, .. } => each_expr(e, f),
        ExprKind::Binary { l, r, .. } => {
            each_expr(l, f);
            each_expr(r, f);
        }
        ExprKind::Index { e, idx: x }
        | ExprKind::SliceFrom { e, start: x, .. }
        | ExprKind::SliceTo { e, end: x, .. } => {
            each_expr(e, f);
            each_expr(x, f);
        }
        ExprKind::Call { args, .. }
        | ExprKind::Builtin { args, .. }
        | ExprKind::AssocCall { args, .. }
        | ExprKind::CallLocal { args, .. } => args.iter().for_each(|a| each_expr(a, f)),
        ExprKind::Method { recv, args, .. } | ExprKind::MethodCall { recv, args, .. } => {
            each_expr(recv, f);
            args.iter().for_each(|a| each_expr(a, f));
        }
        ExprKind::StructLit { fields, .. } => fields.iter().for_each(|(_, v)| each_expr(v, f)),
        ExprKind::ArrayLit { elems, .. } | ExprKind::VecLit { elems, .. } => {
            elems.iter().for_each(|v| each_expr(v, f))
        }
        ExprKind::ArrayRepeat { value, .. } => each_expr(value, f),
        ExprKind::VecRepeat { value, count, .. } => {
            each_expr(value, f);
            each_expr(count, f);
        }
        ExprKind::Cond { c, t, f: g } => {
            each_expr(c, f);
            each_expr(t, f);
            each_expr(g, f);
        }
        ExprKind::Closure { body, .. } => each_block_expr(body, f),
    }
}

/// Calls `f` on every expression of a block, nested blocks included.
pub(super) fn each_block_expr<'a>(b: &'a Block, f: &mut dyn FnMut(&'a Expr)) {
    for s in &b.stmts {
        each_stmt_expr(s, f);
    }
}

fn each_stmt_expr<'a>(s: &'a Stmt, f: &mut dyn FnMut(&'a Expr)) {
    match &s.kind {
        StmtKind::Let { init, .. } => each_expr(init, f),
        StmtKind::Assign { place, value } => {
            each_expr(value, f);
            each_expr(place, f);
        }
        StmtKind::Expr(e) | StmtKind::Return(Some(e)) => each_expr(e, f),
        StmtKind::If { cond, then, els } => {
            each_expr(cond, f);
            each_block_expr(then, f);
            if let Some(b) = els {
                each_block_expr(b, f);
            }
        }
        StmtKind::While { cond, body } => {
            each_expr(cond, f);
            each_block_expr(body, f);
        }
        StmtKind::Loop { body } | StmtKind::Block(body) => each_block_expr(body, f),
        StmtKind::ForRange {
            start, end, body, ..
        } => {
            each_expr(start, f);
            each_expr(end, f);
            each_block_expr(body, f);
        }
        StmtKind::ForEach { iter, body, .. } => {
            each_expr(iter, f);
            each_block_expr(body, f);
        }
        StmtKind::Match {
            scrutinee,
            arms,
            default,
        } => {
            each_expr(scrutinee, f);
            for a in arms {
                each_block_expr(&a.body, f);
            }
            if let Some(b) = default {
                each_block_expr(b, f);
            }
        }
        StmtKind::MatchSum { scrutinee, arms } => {
            each_expr(scrutinee, f);
            for a in arms {
                each_block_expr(&a.body, f);
            }
        }
        StmtKind::Break | StmtKind::Continue | StmtKind::Return(None) => {}
    }
}

/// True when `e` mentions the variable `name` (`self` for `SelfRef`).
pub(super) fn mentions(e: &Expr, name: &str) -> bool {
    let mut hit = false;
    each_expr(e, &mut |x| match &x.kind {
        ExprKind::Var(n) | ExprKind::CallLocal { func: n, .. } if n == name => hit = true,
        ExprKind::SelfRef if name == "self" => hit = true,
        _ => {}
    });
    hit
}

fn block_mentions(b: &Block, name: &str) -> bool {
    let mut hit = false;
    each_block_expr(b, &mut |x| match &x.kind {
        ExprKind::Var(n) | ExprKind::CallLocal { func: n, .. } if n == name => hit = true,
        ExprKind::SelfRef if name == "self" => hit = true,
        _ => {}
    });
    hit
}

fn method_mutates(m: Method) -> bool {
    matches!(
        m,
        Method::Push | Method::PopBack | Method::Clear | Method::PushStr
    )
}

/// The functions and methods of a program that can print or mutate what
/// their caller sees (§6.4): they print, take a `&mut` reference, slice or
/// receiver, or call one that does. Methods are keyed `S::m`; a method
/// call whose receiver type is not resolved here counts as effectful when
/// any method of that name does.
struct Effects {
    keys: BTreeSet<String>,
    methods: BTreeSet<String>,
}

impl Effects {
    fn of(p: &Program) -> Effects {
        let mut all: Vec<(String, &Function)> = p.fns.iter().map(|f| (f.name.clone(), f)).collect();
        for t in &p.types {
            if let TypeDef::Struct { name, methods, .. } = t {
                for m in methods {
                    all.push((format!("{name}::{}", m.name), m));
                }
            }
        }
        let mut e = Effects {
            keys: BTreeSet::new(),
            methods: BTreeSet::new(),
        };
        loop {
            let before = e.keys.len();
            for (k, f) in &all {
                if e.keys.contains(k) {
                    continue;
                }
                let direct = f.receiver == Some(Receiver::Mut)
                    || f.params.iter().any(|q| {
                        matches!(
                            q.ty,
                            Ty::Ref { mutable: true, .. } | Ty::Slice { mutable: true, .. }
                        )
                    });
                let mut hit = direct;
                each_block_expr(&f.body, &mut |x| {
                    if e.is_effect(x) {
                        hit = true;
                    }
                });
                if hit {
                    e.keys.insert(k.clone());
                    if let Some((_, m)) = k.split_once("::") {
                        e.methods.insert(m.to_string());
                    }
                }
            }
            if e.keys.len() == before {
                return e;
            }
        }
    }

    /// True for a call that can print or mutate.
    fn is_effect(&self, x: &Expr) -> bool {
        match &x.kind {
            ExprKind::Call { func, .. } => self.keys.contains(func),
            ExprKind::AssocCall { ty, func, .. } => self.keys.contains(&format!("{ty}::{func}")),
            ExprKind::MethodCall { method, .. } => self.methods.contains(method),
            // A closure prints or not; it cannot mutate what it captures.
            ExprKind::CallLocal { .. } => true,
            ExprKind::Builtin { f, .. } => *f != Builtin::Abort,
            ExprKind::Method { m, .. } => method_mutates(*m),
            _ => false,
        }
    }

    /// True when `e` contains a call that can print or mutate.
    fn effectful(&self, e: &Expr) -> bool {
        let mut hit = false;
        each_expr(e, &mut |x| {
            if self.is_effect(x) {
                hit = true
            }
        });
        hit
    }
}

/// Any call, abort and mutating method: what may abort or have an effect.
fn is_call(x: &Expr) -> bool {
    match &x.kind {
        ExprKind::Call { .. }
        | ExprKind::MethodCall { .. }
        | ExprKind::AssocCall { .. }
        | ExprKind::CallLocal { .. }
        | ExprKind::Builtin { .. } => true,
        ExprKind::Method { m, .. } => method_mutates(*m),
        _ => false,
    }
}

/// Anything that can abort or have an effect (§6.4).
fn hazardous(e: &Expr) -> bool {
    let mut hit = false;
    each_expr(e, &mut |x| {
        let h = is_call(x)
            || match &x.kind {
                ExprKind::Binary { op, .. } => matches!(
                    op,
                    BinOp::Add
                        | BinOp::Sub
                        | BinOp::Mul
                        | BinOp::Div
                        | BinOp::Rem
                        | BinOp::Shl
                        | BinOp::Shr
                ),
                ExprKind::Unary { op, .. } => *op == crate::core::UnOp::Neg,
                ExprKind::Cast { kind, .. } => *kind == CastKind::Checked,
                ExprKind::Index { .. } | ExprKind::SliceFrom { .. } | ExprKind::SliceTo { .. } => {
                    true
                }
                ExprKind::Method { m, .. } => {
                    matches!(m, Method::Unwrap | Method::UnwrapErr | Method::PopBack)
                }
                _ => false,
            };
        if h {
            hit = true
        }
    });
    hit
}

/// True when a block always ends in `return`, an abort, or a loop that
/// is never left.
pub(super) fn diverges(b: &Block) -> bool {
    b.stmts.iter().any(stmt_diverges)
}

fn stmt_diverges(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Return(_) => true,
        StmtKind::Expr(e) => matches!(
            e.kind,
            ExprKind::Builtin {
                f: Builtin::Abort,
                ..
            }
        ),
        StmtKind::If {
            then,
            els: Some(els),
            ..
        } => diverges(then) && diverges(els),
        StmtKind::Loop { body } => !breaks(body),
        StmtKind::Block(b) => diverges(b),
        StmtKind::Match { arms, default, .. } => {
            arms.iter().all(|a| diverges(&a.body)) && default.as_ref().is_none_or(diverges)
        }
        StmtKind::MatchSum { arms, .. } => arms.iter().all(|a| diverges(&a.body)),
        _ => false,
    }
}

/// True when a `break` in `b` leaves the loop whose body `b` is.
fn breaks(b: &Block) -> bool {
    b.stmts.iter().any(|s| match &s.kind {
        StmtKind::Break => true,
        StmtKind::If { then, els, .. } => breaks(then) || els.as_ref().is_some_and(breaks),
        StmtKind::Block(b) => breaks(b),
        StmtKind::Match { arms, default, .. } => {
            arms.iter().any(|a| breaks(&a.body)) || default.as_ref().is_some_and(breaks)
        }
        StmtKind::MatchSum { arms, .. } => arms.iter().any(|a| breaks(&a.body)),
        _ => false,
    })
}

impl Checker<'_, '_> {
    fn report(&mut self, pos: Pos, rule: &str, msg: impl Into<String>) {
        self.out.push(finding(self.file, pos, rule, msg));
    }

    fn type_err(&mut self, e: TypeError) {
        self.report(e.pos, e.rule, e.msg);
    }

    fn ident(&mut self, name: &str, pos: Pos, what: &str) {
        if !valid_ident(name) {
            self.report(
                pos,
                "R-CORE-IDENT",
                format!("`{name}` is not a valid {what} name of the subset"),
            );
        }
    }

    // ---- Items ----------------------------------------------------------

    fn items(&mut self) {
        let p = self.p;
        let mut names: BTreeSet<&str> = BTreeSet::new();
        let item_names = p
            .consts
            .iter()
            .map(|c| (c.name.as_str(), c.pos))
            .chain(p.types.iter().map(|t| (t.name(), type_pos(t))))
            .chain(p.fns.iter().map(|f| (f.name.as_str(), f.pos)));
        for (n, pos) in item_names {
            if !names.insert(n) {
                self.report(pos, "R-CORE-DUPLICATE", format!("`{n}` is defined twice"));
            }
        }
        for (i, c) in p.consts.iter().enumerate() {
            self.konst(i, c);
        }
        for (i, t) in p.types.iter().enumerate() {
            self.typedef(i, t);
        }
        for f in &p.fns {
            self.function(f, None);
        }
        match p.function("main") {
            None => self.report(Pos::default(), "R-CORE-MAIN", "the program has no `main`"),
            Some(m) => {
                if !m.params.is_empty()
                    || m.ret != Ty::Int(Int::I32)
                    || !m.generics.is_empty()
                    || m.receiver.is_some()
                {
                    self.report(
                        m.pos,
                        "R-CORE-MAIN",
                        "`main` takes no parameters and returns i32",
                    );
                }
            }
        }
    }

    fn konst(&mut self, i: usize, c: &crate::core::Const) {
        self.ident(&c.name, c.pos, "constant");
        if !matches!(c.ty, Ty::Int(_) | Ty::Bool) {
            self.report(c.pos, "R-CORE-CONST", "a constant is an integer or a bool");
            return;
        }
        let earlier: Vec<&str> = self.p.consts[..i].iter().map(|k| k.name.as_str()).collect();
        let mut bad = None;
        each_expr(&c.value, &mut |x| match &x.kind {
            ExprKind::Int { .. }
            | ExprKind::Bool(_)
            | ExprKind::Unary { .. }
            | ExprKind::Binary { .. }
            | ExprKind::Cast { .. } => {}
            ExprKind::Var(n) if earlier.contains(&n.as_str()) => {}
            _ => bad = Some(x.pos),
        });
        if let Some(pos) = bad {
            self.report(
                pos,
                "R-CORE-CONST",
                "a constant's value is built from literals and earlier constants",
            );
            return;
        }
        let env = Env::new(self.p);
        if let Err(e) = env.expect(&c.value, &c.ty) {
            self.type_err(e);
        }
    }

    fn typedef(&mut self, i: usize, t: &TypeDef) {
        let earlier: Vec<&str> = self.p.types[..i].iter().map(|t| t.name()).collect();
        match t {
            TypeDef::Struct {
                name,
                fields,
                methods,
                drop,
                pos,
            } => {
                self.ident(name, *pos, "type");
                let env = Env::new(self.p);
                let mut seen = BTreeSet::new();
                for f in fields {
                    self.ident(&f.name, *pos, "field");
                    if !seen.insert(f.name.as_str()) {
                        self.report(
                            *pos,
                            "R-CORE-DUPLICATE",
                            format!("field `{}` twice", f.name),
                        );
                    }
                    if f.ty.is_view() {
                        self.report(
                            *pos,
                            "R-CORE-VIEW-FIELD",
                            format!("field `{}` of `{name}` is a reference or view", f.name),
                        );
                        continue;
                    }
                    self.wf(&env, &f.ty, *pos, false);
                    if let Some(n) = by_value_named(&f.ty)
                        .into_iter()
                        .find(|n| !earlier.contains(n))
                    {
                        self.report(
                            *pos,
                            "R-CORE-TYPE-ORDER",
                            format!(
                                "`{name}` holds `{n}` by value, which must be defined before it"
                            ),
                        );
                    }
                    // One field may hold a value with a destructor, by
                    // value, in a struct with its own destructor (which
                    // then derives nothing): C++ destroys members in
                    // reverse order and Rust in order, so one is the most
                    // both agree on, and a deriving struct would need the
                    // field to be `Clone` and `Debug`.
                    let droppers = fields.iter().filter(|g| env.has_drop(&g.ty)).count();
                    let allowed = drop.is_some() && droppers == 1 && matches!(f.ty, Ty::Named(_));
                    if env.has_drop(&f.ty) && !allowed {
                        self.report(
                            *pos,
                            "R-CORE-DROP",
                            format!("field `{}` holds a value with a destructor", f.name),
                        );
                    }
                }
                let mut mseen = BTreeSet::new();
                for m in methods {
                    if !mseen.insert(m.name.as_str()) {
                        self.report(
                            m.pos,
                            "R-CORE-DUPLICATE",
                            format!("method `{}` twice", m.name),
                        );
                    }
                    self.function(m, Some(name));
                }
                if let Some(b) = drop {
                    let f = Function {
                        name: "drop".into(),
                        generics: vec![],
                        receiver: Some(Receiver::Mut),
                        params: vec![],
                        ret: Ty::Unit,
                        body: b.clone(),
                        pos: *pos,
                    };
                    self.body(&f, Some(name));
                }
            }
            TypeDef::Enum {
                name,
                repr,
                variants,
                pos,
            } => {
                self.ident(name, *pos, "type");
                if variants.is_empty() {
                    self.report(
                        *pos,
                        "R-CORE-TYPE-WF",
                        format!("enum `{name}` has no variants"),
                    );
                }
                let mut seen = BTreeSet::new();
                let mut vals = BTreeSet::new();
                for (v, d) in variants {
                    self.ident(v, *pos, "variant");
                    if !seen.insert(v.as_str()) {
                        self.report(*pos, "R-CORE-DUPLICATE", format!("variant `{v}` twice"));
                    }
                    if !vals.insert(*d) {
                        self.report(*pos, "R-CORE-DUPLICATE", format!("discriminant {d} twice"));
                    }
                    if !repr.contains(*d) {
                        self.report(
                            *pos,
                            "R-CORE-LITERAL",
                            format!("discriminant {d} is not a value of {}", repr.rust()),
                        );
                    }
                }
            }
            TypeDef::Sum {
                name,
                variants,
                pos,
            } => {
                self.ident(name, *pos, "type");
                if variants.is_empty() {
                    self.report(
                        *pos,
                        "R-CORE-TYPE-WF",
                        format!("sum `{name}` has no variants"),
                    );
                }
                let env = Env::new(self.p);
                let mut seen = BTreeSet::new();
                for v in variants {
                    if !seen.insert(v.as_str()) {
                        self.report(*pos, "R-CORE-DUPLICATE", format!("variant `{v}` twice"));
                    }
                    // A struct is a variant of one sum type at most, so a
                    // `match` on a sum names its type by its variants.
                    let other = self.p.types[..i].iter().find_map(|t| match t {
                        TypeDef::Sum {
                            name: o, variants, ..
                        } if variants.contains(v) => Some(o.clone()),
                        _ => None,
                    });
                    if let Some(o) = other {
                        self.report(
                            *pos,
                            "R-CORE-DUPLICATE",
                            format!("`{v}` is already a variant of `{o}`"),
                        );
                    }
                    if !matches!(self.p.type_def(v), Some(TypeDef::Struct { .. })) {
                        self.report(
                            *pos,
                            "R-CORE-NAME",
                            format!("variant `{v}` of `{name}` is not a struct"),
                        );
                    } else if !earlier.contains(&v.as_str()) {
                        self.report(
                            *pos,
                            "R-CORE-TYPE-ORDER",
                            format!("`{v}` must be defined before `{name}`"),
                        );
                    } else if env.has_drop(&Ty::Named(v.clone())) {
                        self.report(
                            *pos,
                            "R-CORE-DROP",
                            format!("variant `{v}` has a destructor"),
                        );
                    }
                }
            }
        }
    }

    /// Checks that a type is well formed; `view` allows a view or
    /// reference at the top.
    fn wf(&mut self, env: &Env, t: &Ty, pos: Pos, view: bool) {
        let bad = |msg: String| Some(msg);
        let problem = match t {
            Ty::Unit => bad("`()` is only a return type".into()),
            Ty::Closure => bad("a closure type is only the type of a closure local".into()),
            Ty::Bool | Ty::Int(_) | Ty::String => None,
            Ty::Str => (!view).then(|| "a view here".to_string()),
            Ty::Slice { elem: x, .. } | Ty::Ref { inner: x, .. } => {
                if !view {
                    bad("a reference or view inside another type".into())
                } else {
                    self.wf(env, x, pos, false);
                    None
                }
            }
            Ty::Array(x, l) => {
                if env.len_value(l).is_none() {
                    bad(
                        "an array length is a literal or a `usize` constant with a literal value"
                            .into(),
                    )
                } else {
                    self.wf(env, x, pos, false);
                    None
                }
            }
            Ty::Option(x) | Ty::Vec(x) | Ty::Boxed(x) => {
                self.wf(env, x, pos, false);
                None
            }
            Ty::Result(x, e) => {
                self.wf(env, x, pos, false);
                self.wf(env, e, pos, false);
                None
            }
            Ty::Named(n) => self
                .p
                .type_def(n)
                .is_none()
                .then(|| format!("unknown type `{n}`")),
            Ty::Param(n) => env
                .bounds(n)
                .is_none()
                .then(|| format!("unknown type parameter `{n}`")),
        };
        if let Some(msg) = problem {
            let rule = if matches!(t, Ty::Named(_) | Ty::Param(_)) {
                "R-CORE-NAME"
            } else {
                "R-CORE-TYPE-WF"
            };
            self.report(pos, rule, msg);
        }
    }

    // ---- Functions ------------------------------------------------------

    fn function(&mut self, f: &Function, owner: Option<&str>) {
        if !(owner.is_some() && f.name == "new" && f.receiver.is_none()) {
            self.ident(&f.name, f.pos, "function");
        }
        let mut gseen = BTreeSet::new();
        for (g, _) in &f.generics {
            self.ident(g, f.pos, "type parameter");
            if !gseen.insert(g.as_str()) || self.p.type_def(g).is_some() {
                self.report(
                    f.pos,
                    "R-CORE-DUPLICATE",
                    format!("type parameter `{g}` reuses a name"),
                );
            }
        }
        let env = Env::for_function(self.p, f, owner);
        let mut pseen = BTreeSet::new();
        for q in &f.params {
            self.ident(&q.name, f.pos, "parameter");
            if !pseen.insert(q.name.as_str())
                || self.p.consts.iter().any(|c| c.name == q.name)
                || self.p.type_def(&q.name).is_some()
                || self.p.function(&q.name).is_some()
                || gseen.contains(q.name.as_str())
            {
                self.report(
                    f.pos,
                    "R-CORE-SHADOW",
                    format!("parameter `{}` reuses a name", q.name),
                );
            }
            self.wf(&env, &q.ty, f.pos, true);
            if env.has_drop(&q.ty) {
                self.report(
                    f.pos,
                    "R-CORE-DROP",
                    format!(
                        "parameter `{}` holds a value with a destructor by value",
                        q.name
                    ),
                );
            }
        }
        if f.ret.is_view() {
            self.report(
                f.pos,
                "R-CORE-VIEW-RETURN",
                format!("`{}` returns a reference or view", f.name),
            );
        } else if f.ret != Ty::Unit {
            self.wf(&env, &f.ret, f.pos, false);
        }
        if f.name == "new" && owner.is_some() && f.receiver.is_none() {
            self.ctor(f, owner.unwrap_or_default());
        }
        for (_, bounds) in &f.generics {
            let mut b = bounds.clone();
            b.dedup();
            if b.len() != bounds.len() {
                self.report(f.pos, "R-CORE-GENERIC", "a bound is listed twice");
            }
        }
        for (g, _) in &f.generics {
            if !f.params.iter().any(|q| ty_mentions(&q.ty, g)) {
                self.report(
                    f.pos,
                    "R-CORE-GENERIC",
                    format!("type parameter `{g}` does not appear in the parameters"),
                );
            }
        }
        self.body(f, owner);
    }

    fn ctor(&mut self, f: &Function, owner: &str) {
        let ok = f.ret == Ty::Named(owner.to_string())
            && f.generics.is_empty()
            && match f.body.stmts.as_slice() {
                [Stmt {
                    kind: StmtKind::Return(Some(e)),
                    ..
                }] => match &e.kind {
                    ExprKind::StructLit { name, fields } => {
                        name == owner
                            && fields.iter().all(|(_, v)| {
                                let mut only_params = true;
                                // Calls are fine: C++ runs member
                                // initialisers in declaration order, Rust
                                // struct fields in written order, and both
                                // orders are the fields'.
                                each_expr(v, &mut |x| {
                                    if let ExprKind::Var(n) = &x.kind {
                                        if !f.params.iter().any(|q| &q.name == n)
                                            && !self.p.consts.iter().any(|c| &c.name == n)
                                        {
                                            only_params = false
                                        }
                                    }
                                });
                                only_params
                            })
                    }
                    _ => false,
                },
                _ => false,
            };
        if !ok {
            self.report(
                f.pos,
                "R-CORE-CTOR",
                format!(
                    "`{owner}::new` must be `fn new(..) -> {owner} {{ {owner} {{ f: e, .. }} }}` with each `e` built from the parameters"
                ),
            );
        }
    }

    fn body(&mut self, f: &Function, owner: Option<&str>) {
        let mut env = Env::for_function(self.p, f, owner);
        let prev = self.ctor_of.take();
        if f.name == "new" && f.receiver.is_none() {
            self.ctor_of = owner.map(str::to_string);
        }
        let mut brk = Vec::new();
        self.block(&mut env, &f.body, &mut brk);
        self.ctor_of = prev;
        if f.ret != Ty::Unit && !diverges(&f.body) {
            self.report(
                f.pos,
                "R-CORE-RETURN",
                format!(
                    "`{}` can reach the end of its body without returning",
                    f.name
                ),
            );
        }
        for (pos, msg) in moves::check(&f.body) {
            self.report(pos, "R-CORE-USE-AFTER-MOVE", msg);
        }
    }

    fn block(&mut self, env: &mut Env, b: &Block, brk: &mut Vec<Brk>) {
        env.push();
        for s in &b.stmts {
            self.stmt(env, s, brk);
        }
        env.pop();
    }

    fn bind_check(&mut self, env: &Env, name: &str, pos: Pos) {
        self.ident(name, pos, "variable");
        if env.name_taken(name) || env.bounds(name).is_some() {
            self.report(
                pos,
                "R-CORE-SHADOW",
                format!("`{name}` is already a name in scope"),
            );
        }
    }

    /// Types an expression and applies the expression rules; false when
    /// it is ill-typed (the error is reported).
    fn expr_top(&mut self, env: &Env, e: &Expr, want: Option<&Ty>, cx: Cx) -> Option<Ty> {
        match env.infer(e, want) {
            Ok(t) => {
                if let Some(w) = want {
                    if !env.same(&t, w) {
                        self.report(
                            e.pos,
                            "R-CORE-TYPE",
                            format!("expected {}, found {}", show(w), show(&t)),
                        );
                        return None;
                    }
                }
                self.walk(env, e, cx);
                Some(t)
            }
            Err(er) => {
                self.type_err(er);
                None
            }
        }
    }

    fn stmt(&mut self, env: &mut Env, s: &Stmt, brk: &mut Vec<Brk>) {
        let pos = s.pos;
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                self.bind_check(env, name, pos);
                let mut closure = None;
                if *ty == Ty::Closure {
                    if let ExprKind::Closure { params, ret, body } = &init.kind {
                        self.closure(env, params, ret, body, init.pos);
                        closure =
                            Some((params.iter().map(|q| q.ty.clone()).collect(), ret.clone()));
                    } else {
                        self.report(
                            pos,
                            "R-CORE-CLOSURE",
                            "a closure-typed local holds a closure",
                        );
                    }
                } else {
                    if matches!(init.kind, ExprKind::Closure { .. }) {
                        self.report(
                            pos,
                            "R-CORE-CLOSURE",
                            "a closure is bound with `let f = ..` and no type",
                        );
                    }
                    if ty.is_view() {
                        self.view_local(env, ty, init, pos);
                    } else {
                        self.wf(env, ty, pos, false);
                    }
                    self.expr_top(env, init, Some(ty), Cx::Init);
                }
                env.bind_local(Local {
                    name: name.clone(),
                    ty: ty.clone(),
                    kind: LocalKind::Let,
                    closure,
                });
            }
            StmtKind::Assign { place, value } => self.assign(env, place, value, pos),
            StmtKind::Expr(e) => {
                let ok = matches!(
                    e.kind,
                    ExprKind::Call { .. }
                        | ExprKind::Builtin { .. }
                        | ExprKind::Method { .. }
                        | ExprKind::MethodCall { .. }
                        | ExprKind::AssocCall { .. }
                        | ExprKind::CallLocal { .. }
                );
                if !ok {
                    self.report(
                        e.pos,
                        "R-CORE-EXPR-STMT",
                        "an expression statement is a call",
                    );
                }
                if let Some(t) = self.expr_top(env, e, None, Cx::Place) {
                    let _ = t;
                }
            }
            StmtKind::If { cond, then, els } => {
                self.expr_top(env, cond, Some(&Ty::Bool), Cx::Value);
                self.block(env, then, brk);
                if let Some(b) = els {
                    self.block(env, b, brk);
                }
            }
            StmtKind::While { cond, body } => {
                if matches!(cond.kind, ExprKind::Bool(true)) {
                    self.report(pos, "R-CORE-WHILE-TRUE", "`while true` is a `loop`");
                }
                self.expr_top(env, cond, Some(&Ty::Bool), Cx::Value);
                brk.push(Brk::Loop);
                self.block(env, body, brk);
                brk.pop();
            }
            StmtKind::Loop { body } => {
                brk.push(Brk::Loop);
                self.block(env, body, brk);
                brk.pop();
            }
            StmtKind::ForRange {
                var,
                ty,
                start,
                end,
                body,
            } => {
                self.expr_top(env, start, Some(&Ty::Int(*ty)), Cx::Value);
                self.expr_top(env, end, Some(&Ty::Int(*ty)), Cx::Value);
                self.bind_check(env, var, pos);
                env.push();
                env.bind(var, Ty::Int(*ty), LocalKind::LoopVar);
                brk.push(Brk::Loop);
                self.block(env, body, brk);
                brk.pop();
                env.pop();
            }
            StmtKind::ForEach { .. } => self.for_each(env, s, brk),
            StmtKind::Match {
                scrutinee,
                arms,
                default,
            } => {
                self.matc(env, scrutinee, arms, default.as_ref(), pos);
                brk.push(Brk::Match);
                for a in arms {
                    self.block(env, &a.body, brk);
                }
                if let Some(b) = default {
                    self.block(env, b, brk);
                }
                brk.pop();
            }
            StmtKind::MatchSum { scrutinee, arms } => {
                let t = self.expr_top(env, scrutinee, None, Cx::Place);
                let sum = match &t {
                    Some(Ty::Named(n)) => Some(n.clone()),
                    Some(Ty::Ref { inner, .. }) => match &**inner {
                        Ty::Named(n) => Some(n.clone()),
                        _ => None,
                    },
                    _ => None,
                };
                let variants = match sum.as_deref().and_then(|n| self.p.type_def(n)) {
                    Some(TypeDef::Sum { variants, .. }) => variants.clone(),
                    _ => {
                        if t.is_some() {
                            self.report(
                                scrutinee.pos,
                                "R-CORE-TYPE",
                                "a match on a sum type needs a sum value",
                            );
                        }
                        return;
                    }
                };
                let mut seen = BTreeSet::new();
                for a in arms {
                    if !variants.contains(&a.variant) {
                        self.report(
                            pos,
                            "R-CORE-MATCH",
                            format!("`{}` is not a variant", a.variant),
                        );
                    }
                    if !seen.insert(a.variant.clone()) {
                        self.report(
                            pos,
                            "R-CORE-MATCH",
                            format!("variant `{}` matched twice", a.variant),
                        );
                    }
                }
                if let Some(v) = variants.iter().find(|v| !seen.contains(*v)) {
                    self.report(pos, "R-CORE-MATCH", format!("variant `{v}` is not matched"));
                }
                brk.push(Brk::Match);
                for a in arms {
                    self.bind_check(env, &a.binding, pos);
                    env.push();
                    env.bind(
                        &a.binding,
                        Ty::Ref {
                            inner: Box::new(Ty::Named(a.variant.clone())),
                            mutable: false,
                        },
                        LocalKind::Binding,
                    );
                    self.block(env, &a.body, brk);
                    env.pop();
                }
                brk.pop();
            }
            StmtKind::Break => match brk.last() {
                Some(Brk::Loop) => {}
                Some(Brk::Match) => self.report(
                    pos,
                    "R-CORE-BREAK",
                    "`break` inside a `match` (C++ would leave the `switch`)",
                ),
                None => self.report(pos, "R-CORE-BREAK", "`break` outside a loop"),
            },
            StmtKind::Continue => {
                if !brk.contains(&Brk::Loop) {
                    self.report(pos, "R-CORE-BREAK", "`continue` outside a loop");
                }
            }
            StmtKind::Return(e) => {
                let ret = env.ret.clone();
                match (e, &ret) {
                    (None, Ty::Unit) => {}
                    (None, _) => self.report(pos, "R-CORE-RETURN", "`return` without a value"),
                    (Some(e), Ty::Unit) => self.report(
                        e.pos,
                        "R-CORE-RETURN",
                        "`return` with a value in a function without a return type",
                    ),
                    (Some(e), t) => {
                        if self.expr_top(env, e, Some(t), Cx::Ret).is_some() {
                            self.drop_return(env, e);
                        }
                    }
                }
            }
            StmtKind::Block(b) => self.block(env, b, brk),
        }
    }

    fn drop_return(&mut self, env: &Env, e: &Expr) {
        if let Ok(t) = env.type_of(e) {
            if env.has_drop(&t) && is_place(e) {
                self.report(
                    e.pos,
                    "R-CORE-DROP",
                    "a value with a destructor is returned only as a new value",
                );
            }
        }
    }

    fn view_local(&mut self, env: &Env, ty: &Ty, init: &Expr, pos: Pos) {
        let shared_view = |t: &Ty| matches!(t, Ty::Str | Ty::Slice { mutable: false, .. });
        if !shared_view(ty) {
            self.report(
                pos,
                "R-CORE-VIEW-LOCAL",
                format!("a local of type {} (only &str and &[T] locals)", show(ty)),
            );
            return;
        }
        if let Ty::Slice { elem, .. } = ty {
            self.wf(env, elem, pos, false);
        }
        let source = match &init.kind {
            ExprKind::Str(_) => true,
            ExprKind::Var(n) => env.lookup(n).is_some_and(|l| shared_view(&l.ty)),
            ExprKind::SliceFrom {
                e, mutable: false, ..
            }
            | ExprKind::SliceTo {
                e, mutable: false, ..
            } => match &e.kind {
                ExprKind::Var(n) => env.lookup(n).is_some_and(|l| shared_view(&l.ty)),
                _ => false,
            },
            _ => false,
        };
        if !source {
            self.report(
                init.pos,
                "R-CORE-VIEW-LOCAL",
                "a view local is initialised from a literal or a shared view, never by borrowing",
            );
        }
    }

    fn assign(&mut self, env: &Env, place: &Expr, value: &Expr, pos: Pos) {
        if !is_place(place) {
            self.report(
                place.pos,
                "R-CORE-TYPE",
                "the left side of `=` is not a place",
            );
            return;
        }
        let t = match env.type_of(place) {
            Ok(t) => t,
            Err(e) => return self.type_err(e),
        };
        if t.is_view() || t == Ty::Closure {
            self.report(
                pos,
                "R-CORE-ASSIGN-VIEW",
                "a reference or view is never assigned as a whole",
            );
            return;
        }
        match &place.kind {
            ExprKind::Deref(r) => {
                // `*r = e` through a `&mut` reference.
                match env.type_of(r) {
                    Ok(Ty::Ref { mutable: true, .. }) => {}
                    _ => self.report(pos, "R-CORE-MUT", "assignment through a shared reference"),
                }
                self.walk(env, r, Cx::Place);
            }
            _ => {
                self.mutable_place(env, place);
                self.place_operands(env, place);
            }
        }
        if env.has_drop(&t) {
            self.report(
                pos,
                "R-CORE-DROP",
                "a value with a destructor is never assigned",
            );
        }
        self.expr_top(env, value, Some(&t), Cx::Value);
    }

    /// Walks the index expressions inside a place.
    fn place_operands(&mut self, env: &Env, e: &Expr) {
        match &e.kind {
            ExprKind::Field { e: b, .. } | ExprKind::Unbox(b) => self.place_operands(env, b),
            ExprKind::Index { e: b, idx } => {
                self.place_operands(env, b);
                self.walk(env, idx, Cx::Value);
            }
            ExprKind::Deref(b) => self.walk(env, b, Cx::Place),
            _ => {}
        }
    }

    /// Reports when `e` is not a place that may be mutated.
    fn mutable_place(&mut self, env: &Env, e: &Expr) {
        if let Err(msg) = mutable(env, e) {
            self.report(e.pos, "R-CORE-MUT", msg);
        }
    }

    fn for_each(&mut self, env: &mut Env, s: &Stmt, brk: &mut Vec<Brk>) {
        let StmtKind::ForEach {
            var,
            elem,
            kind,
            iter,
            body,
        } = &s.kind
        else {
            return;
        };
        let (kind, pos) = (*kind, s.pos);
        if let Some(t) = self.expr_top(env, iter, None, Cx::Place) {
            match env.elem_of(&t) {
                Some(el) if env.same(&el, elem) => {}
                Some(el) => self.report(
                    iter.pos,
                    "R-CORE-TYPE",
                    format!(
                        "the loop element is {}, the container holds {}",
                        show(elem),
                        show(&el)
                    ),
                ),
                None => self.report(
                    iter.pos,
                    "R-CORE-TYPE",
                    format!("a `for` loop over {}", show(&t)),
                ),
            }
            let mut_subslice = matches!(
                iter.kind,
                ExprKind::SliceFrom { mutable: true, .. } | ExprKind::SliceTo { mutable: true, .. }
            );
            if kind == ForEachKind::Mut && !mut_subslice {
                if !is_place(iter) {
                    self.report(iter.pos, "R-CORE-MUT", "`iter_mut()` of a temporary");
                } else {
                    self.mutable_place(env, iter);
                }
            }
            if kind == ForEachKind::Copied && !env.is_copy(elem) {
                self.report(
                    iter.pos,
                    "R-CORE-TYPE",
                    "`.copied()` needs a `Copy` element",
                );
            }
        }
        if let Some(r) = root(iter) {
            let bad = if kind == ForEachKind::Mut {
                block_mentions(body, r).then_some("mentions")
            } else {
                let mutable_view = env.lookup(r).is_some_and(|l| {
                    matches!(
                        l.ty,
                        Ty::Ref { mutable: true, .. } | Ty::Slice { mutable: true, .. }
                    )
                });
                block_mutates(self.p, body, r, mutable_view).then_some("mutates")
            };
            if let Some(what) = bad {
                self.report(
                    pos,
                    "R-CORE-FOR-MUT",
                    format!("the loop body {what} `{r}`, the container it iterates"),
                );
            }
        }
        self.bind_check(env, var, pos);
        env.push();
        let ty = match kind {
            ForEachKind::Copied => elem.clone(),
            k => Ty::Ref {
                inner: Box::new(elem.clone()),
                mutable: k == ForEachKind::Mut,
            },
        };
        env.bind(var, ty, LocalKind::LoopVar);
        brk.push(Brk::Loop);
        self.block(env, body, brk);
        brk.pop();
        env.pop();
    }

    fn matc(
        &mut self,
        env: &Env,
        scrutinee: &Expr,
        arms: &[crate::core::Arm],
        default: Option<&Block>,
        pos: Pos,
    ) {
        let Some(t) = self.expr_top(env, scrutinee, None, Cx::Value) else {
            return;
        };
        let mut seen_int = BTreeSet::new();
        let mut seen_var = BTreeSet::new();
        match &t {
            Ty::Int(i) => {
                for a in arms {
                    if a.pats.is_empty() {
                        self.report(pos, "R-CORE-MATCH", "an arm without patterns");
                    }
                    for p in &a.pats {
                        match p {
                            Pat::Int(v) => {
                                if !i.contains(*v) {
                                    self.report(
                                        pos,
                                        "R-CORE-LITERAL",
                                        format!("pattern {v} is not a value of {}", i.rust()),
                                    );
                                }
                                if !seen_int.insert(*v) {
                                    self.report(pos, "R-CORE-MATCH", format!("pattern {v} twice"));
                                }
                            }
                            Pat::Variant { .. } => self.report(
                                pos,
                                "R-CORE-MATCH",
                                "an enum pattern in a match on an integer",
                            ),
                        }
                    }
                }
                if default.is_none() {
                    self.report(pos, "R-CORE-MATCH", "a match on an integer needs a `_` arm");
                }
            }
            Ty::Named(n) => {
                let Some(TypeDef::Enum { variants, .. }) = self.p.type_def(n) else {
                    self.report(scrutinee.pos, "R-CORE-TYPE", "a match on a struct");
                    return;
                };
                for a in arms {
                    if a.pats.is_empty() {
                        self.report(pos, "R-CORE-MATCH", "an arm without patterns");
                    }
                    for p in &a.pats {
                        match p {
                            Pat::Variant { enum_name, variant } => {
                                if enum_name != n || !variants.iter().any(|(v, _)| v == variant) {
                                    self.report(
                                        pos,
                                        "R-CORE-MATCH",
                                        format!(
                                            "`{enum_name}::{variant}` is not a variant of `{n}`"
                                        ),
                                    );
                                }
                                if !seen_var.insert(variant.clone()) {
                                    self.report(pos, "R-CORE-MATCH", format!("`{variant}` twice"));
                                }
                            }
                            Pat::Int(_) => self.report(
                                pos,
                                "R-CORE-MATCH",
                                "an integer pattern in a match on an enum",
                            ),
                        }
                    }
                }
                if default.is_none() {
                    if let Some((v, _)) = variants.iter().find(|(v, _)| !seen_var.contains(v)) {
                        self.report(
                            pos,
                            "R-CORE-MATCH",
                            format!("`{n}::{v}` is not matched and there is no `_` arm"),
                        );
                    }
                }
            }
            t => self.report(
                scrutinee.pos,
                "R-CORE-TYPE",
                format!("a match on {} (integers and enums only)", show(t)),
            ),
        }
    }

    fn closure(
        &mut self,
        env: &Env,
        params: &[crate::core::Param],
        ret: &Ty,
        body: &Block,
        pos: Pos,
    ) {
        let mut inner = env.clone();
        inner.ret = ret.clone();
        inner.push();
        for q in params {
            self.bind_check(&inner, &q.name, pos);
            self.wf(&inner, &q.ty, pos, true);
            inner.bind(&q.name, q.ty.clone(), LocalKind::Param);
        }
        if ret.is_view() {
            self.report(
                pos,
                "R-CORE-VIEW-RETURN",
                "a closure returns a reference or view",
            );
        } else if *ret != Ty::Unit {
            self.wf(&inner, ret, pos, false);
        }
        let mut brk = Vec::new();
        self.block(&mut inner, body, &mut brk);
        if *ret != Ty::Unit && !diverges(body) {
            self.report(
                pos,
                "R-CORE-RETURN",
                "the closure can reach the end of its body without returning",
            );
        }
        // Captures are shared references: nothing captured is mutated or
        // moved, inside or (while the closure lives) outside.
        let mut locals: BTreeSet<String> = params.iter().map(|q| q.name.clone()).collect();
        collect_lets(body, &mut locals);
        let mut captured = BTreeSet::new();
        each_block_expr(body, &mut |x| {
            if let ExprKind::Var(n) | ExprKind::CallLocal { func: n, .. } = &x.kind {
                if !locals.contains(n) && env.lookup(n).is_some() {
                    captured.insert(n.clone());
                }
            }
            if let ExprKind::SelfRef = x.kind {
                captured.insert("self".to_string());
            }
        });
        for c in &captured {
            if block_mutates(self.p, body, c, true) {
                self.report(
                    pos,
                    "R-CORE-CLOSURE",
                    format!("the closure mutates or moves `{c}`, which it captures by reference"),
                );
            }
        }
        for (p, msg) in moves::check(body) {
            self.report(p, "R-CORE-USE-AFTER-MOVE", msg);
        }
    }

    // ---- Expressions ----------------------------------------------------

    /// Applies the expression rules to a well-typed expression.
    fn walk(&mut self, env: &Env, e: &Expr, cx: Cx) {
        let pos = e.pos;
        let ty = env.type_of(e).ok();
        if let ExprKind::Borrow { .. } = e.kind {
            if cx != Cx::Arg {
                self.report(
                    pos,
                    "R-CORE-BORROW",
                    "a borrow is only an argument of a call",
                );
            }
        }
        if let ExprKind::Closure { .. } = e.kind {
            if cx != Cx::Init {
                self.report(
                    pos,
                    "R-CORE-CLOSURE",
                    "a closure is only the initialiser of a `let`",
                );
            }
            return;
        }
        if let Some(t) = &ty {
            if is_place(e) && cx.by_value() && !env.is_copy(t) && !t.is_view() {
                let implicit_move = cx == Cx::Ret
                    && matches!(&e.kind, ExprKind::Var(n)
                        if env.lookup(n).is_some_and(|l| matches!(l.kind, LocalKind::Let | LocalKind::Param)));
                if *t == Ty::Closure {
                    self.report(pos, "R-CORE-CLOSURE", "a closure is only called");
                } else if !implicit_move {
                    self.report(
                        pos,
                        "R-CORE-COPY",
                        format!(
                            "a {} place used by value needs `.clone()` or a move",
                            show(t)
                        ),
                    );
                }
            }
            if !is_place(e)
                && env.has_drop(t)
                && !matches!(cx, Cx::Init | Cx::Ret)
                && !matches!(e.kind, ExprKind::Move(_) | ExprKind::Clone(_))
            {
                self.report(
                    pos,
                    "R-CORE-DROP",
                    "a value with a destructor is never a temporary",
                );
            }
        }
        if let ExprKind::Deref(_) = e.kind {
            if !(cx.by_value() || cx == Cx::Cmp) {
                self.report(
                    pos,
                    "R-CORE-DEREF",
                    "write `r.f`, `r.m()`, `r.clone()`: both languages dereference here",
                );
            }
        }
        match &e.kind {
            ExprKind::Int { .. }
            | ExprKind::Bool(_)
            | ExprKind::Str(_)
            | ExprKind::Variant { .. }
            | ExprKind::SelfRef
            | ExprKind::Closure { .. } => {}
            ExprKind::Var(n) => {
                if env.lookup(n).is_none() && env.const_ty(n).is_none() {
                    self.report(pos, "R-CORE-NAME", format!("unknown name `{n}`"));
                }
            }
            ExprKind::Unary { e: x, .. } | ExprKind::Cast { e: x, .. } => {
                self.walk(env, x, Cx::Value)
            }
            ExprKind::Binary { op, l, r } => {
                let c = match op {
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        Cx::Cmp
                    }
                    _ => Cx::Value,
                };
                self.walk(env, l, c);
                self.walk(env, r, c);
                if !matches!(op, BinOp::And | BinOp::Or) {
                    self.order(env, &[l, r], true);
                }
            }
            ExprKind::Call { func, args } => {
                if func == "main" {
                    self.report(pos, "R-CORE-MAIN", "`main` is never called");
                }
                self.args(env, args);
                // A `&mut` reference passed to a shared-reference parameter
                // is reborrowed shared, which other arguments may read.
                let shared = shared_params(env.p.function(func).map(|f| &f.params[..]));
                self.alias_with(env, &args.iter().collect::<Vec<_>>(), &shared);
                self.order(env, &args.iter().collect::<Vec<_>>(), false);
            }
            ExprKind::AssocCall { ty, func, args } => {
                self.args(env, args);
                let shared = shared_params(env.method(ty, func).map(|f| &f.params[..]));
                self.alias_with(env, &args.iter().collect::<Vec<_>>(), &shared);
                self.order(env, &args.iter().collect::<Vec<_>>(), false);
            }
            ExprKind::CallLocal { args, .. } => {
                self.args(env, args);
                self.alias(env, &args.iter().collect::<Vec<_>>());
                self.order(env, &args.iter().collect::<Vec<_>>(), false);
            }
            ExprKind::Builtin { args, .. } => {
                self.args(env, args);
                self.order(env, &args.iter().collect::<Vec<_>>(), true);
            }
            ExprKind::Method { recv, m, args } => {
                let rc = match m {
                    Method::WrappingAdd
                    | Method::WrappingSub
                    | Method::WrappingMul
                    | Method::WrappingNeg => Cx::Value,
                    _ => Cx::Place,
                };
                self.walk(env, recv, rc);
                for a in args {
                    let c = if *m == Method::PushStr {
                        Cx::Arg
                    } else {
                        Cx::Value
                    };
                    self.walk(env, a, c);
                }
                if method_mutates(*m) {
                    self.mutable_place(env, recv);
                    self.two_phase(env, recv, args);
                }
                if *m == Method::PopBack && cx != Cx::Place {
                    // Only the statement form `v.pop().unwrap();` exists.
                    self.report(pos, "R-CORE-EXPR-STMT", "`pop` is a statement, not a value");
                }
                let mut ops: Vec<&Expr> = vec![recv];
                ops.extend(args.iter());
                self.order(env, &ops, !method_mutates(*m));
            }
            ExprKind::MethodCall { recv, method, args } => {
                self.walk(env, recv, Cx::Place);
                self.args(env, args);
                let f = env
                    .type_of(recv)
                    .ok()
                    .and_then(|t| env.struct_of(&t))
                    .and_then(|s| env.method(&s, method));
                let is_mut = f.is_some_and(|f| f.receiver == Some(Receiver::Mut));
                if !is_place(recv) {
                    self.report(recv.pos, "R-CORE-TYPE", "a method is called on a place");
                }
                let mut ops: Vec<&Expr> = vec![recv];
                ops.extend(args.iter());
                let shared = shared_params(f.map(|f| &f.params[..]));
                if is_mut {
                    self.mutable_place(env, recv);
                    self.two_phase(env, recv, args);
                    self.alias_with(env, &ops[1..], &shared);
                } else {
                    // The receiver is borrowed shared before the arguments
                    // run, as by a shared-reference parameter.
                    let mut shared = shared;
                    shared.insert(0, true);
                    self.alias_with(env, &ops, &shared);
                }
                self.order(env, &ops, false);
            }
            ExprKind::Borrow { mutable, e: x } => {
                if *mutable {
                    if is_place(x) {
                        self.mutable_place(env, x);
                    } else {
                        self.report(pos, "R-CORE-BORROW", "`&mut` of a temporary");
                    }
                }
                self.walk(env, x, Cx::Place);
            }
            ExprKind::Deref(x) => self.walk(env, x, Cx::Place),
            ExprKind::Field { e: x, .. } => self.walk(env, x, Cx::Place),
            ExprKind::Unbox(x) => self.walk(env, x, Cx::Place),
            ExprKind::Index { e: x, idx } => {
                self.walk(env, x, Cx::Place);
                self.walk(env, idx, Cx::Value);
            }
            ExprKind::SliceFrom {
                e: x,
                start: n,
                mutable,
            }
            | ExprKind::SliceTo {
                e: x,
                end: n,
                mutable,
            } => {
                if !matches!(x.kind, ExprKind::Var(_)) {
                    self.report(
                        x.pos,
                        "R-CORE-TYPE",
                        "a subslice is taken of a slice variable",
                    );
                }
                if *mutable {
                    self.mutable_place(env, x);
                }
                self.walk(env, x, Cx::Place);
                self.walk(env, n, Cx::Value);
            }
            ExprKind::Clone(x) => {
                if !is_place(x) {
                    self.report(pos, "R-CORE-CLONE", "`.clone()` of a temporary");
                }
                match &x.kind {
                    // `r.clone()` through a reference is `Clone(Deref(r))`.
                    ExprKind::Deref(r) => self.walk(env, r, Cx::Place),
                    _ => self.walk(env, x, Cx::Place),
                }
            }
            ExprKind::Move(x) => {
                if let Err(msg) = movable(env, x) {
                    self.report(pos, "R-CORE-MOVE", msg);
                }
                if let Some(t) = &ty {
                    if env.has_drop(t) {
                        self.report(
                            pos,
                            "R-CORE-DROP",
                            "a value with a destructor is never moved",
                        );
                    }
                }
                self.place_operands(env, x);
            }
            ExprKind::StructLit { name, fields } => {
                if self.ctor_of.as_deref() != Some(name)
                    && env
                        .method(name, "new")
                        .is_some_and(|f| f.receiver.is_none())
                {
                    self.report(
                        pos,
                        "R-CORE-CTOR",
                        format!("`{name}` has a constructor: write `{name}::new(..)`"),
                    );
                }
                // A field initialiser constructs the field in place in C++
                // and moves into it in Rust: a fresh value with a
                // destructor is fine there, as in a `let`.
                for (_, v) in fields {
                    self.walk(env, v, Cx::Init);
                }
                self.order(
                    env,
                    &fields.iter().map(|(_, v)| v).collect::<Vec<_>>(),
                    true,
                );
            }
            ExprKind::ArrayLit { elem, elems } | ExprKind::VecLit { elem, elems } => {
                self.wf(env, elem, pos, false);
                for v in elems {
                    self.walk(env, v, Cx::Value);
                }
                self.order(env, &elems.iter().collect::<Vec<_>>(), true);
            }
            ExprKind::ArrayRepeat { elem, value, .. } => {
                self.wf(env, elem, pos, false);
                self.walk(env, value, Cx::Value);
            }
            ExprKind::VecRepeat { elem, value, count } => {
                self.wf(env, elem, pos, false);
                self.walk(env, value, Cx::Value);
                self.walk(env, count, Cx::Value);
                self.order(env, &[value, count], true);
            }
            ExprKind::None_(t) => self.wf(env, t, pos, false),
            ExprKind::StringFrom(x)
            | ExprKind::Some_(x)
            | ExprKind::Err_(x)
            | ExprKind::SumLit { e: x, .. } => self.walk(env, x, Cx::Value),
            ExprKind::BoxNew { ty: t, e: x } | ExprKind::Ok_ { ty: t, e: x } => {
                self.wf(env, t, pos, false);
                self.walk(env, x, Cx::Value);
            }
            ExprKind::Cond { c, t, f } => {
                self.walk(env, c, Cx::Value);
                // The branches of a borrowed conditional are values: the
                // borrow takes the temporary the conditional makes.
                let b = if cx.by_value() || cx == Cx::Place {
                    Cx::Value
                } else {
                    cx
                };
                self.walk(env, t, b);
                self.walk(env, f, b);
            }
        }
    }

    fn args(&mut self, env: &Env, args: &[Expr]) {
        for a in args {
            self.walk(env, a, Cx::Arg);
        }
    }

    /// §6.3: an argument borrowed mutably has a root no other argument
    /// mentions.
    fn alias(&mut self, env: &Env, args: &[&Expr]) {
        self.alias_with(env, args, &[]);
    }

    /// [`Self::alias`], where `shared[i]` says argument `i` is bound to a
    /// shared reference (a place of `&mut` type passed there is a shared
    /// reborrow, not a mutable borrow). Besides the arguments borrowed
    /// mutably themselves, an argument whose nested call mutates a
    /// variable ([`Self::mut_roots`]) conflicts with every other argument
    /// that mentions it: Rust rejects the borrow (`k(&x, h(&mut x))`), or
    /// reads before the call where C++ may read after (`k(x, h(&mut x))`).
    fn alias_with(&mut self, env: &Env, args: &[&Expr], shared: &[bool]) {
        for (i, a) in args.iter().enumerate() {
            let shared_i = shared.get(i).copied().unwrap_or(false);
            let r = match &a.kind {
                ExprKind::Borrow { mutable: true, e }
                | ExprKind::SliceFrom {
                    e, mutable: true, ..
                }
                | ExprKind::SliceTo {
                    e, mutable: true, ..
                } => root(e),
                _ if !shared_i && is_place(a) => match env.type_of(a) {
                    Ok(Ty::Ref { mutable: true, .. } | Ty::Slice { mutable: true, .. }) => root(a),
                    _ => None,
                },
                _ => None,
            };
            if let Some(r) = r {
                for (j, b) in args.iter().enumerate() {
                    if i != j && mentions(b, r) {
                        self.report(
                            b.pos,
                            "R-CORE-ALIAS",
                            format!("`{r}` is borrowed mutably by another argument of this call"),
                        );
                    }
                }
            }
            for r in self.mut_roots(env, a) {
                if args
                    .iter()
                    .enumerate()
                    .any(|(j, b)| i != j && mentions(b, r))
                {
                    self.report(
                        a.pos,
                        "R-CORE-ALIAS",
                        format!(
                            "this argument mutates `{r}`, which another argument of this call uses"
                        ),
                    );
                }
            }
        }
    }

    /// The variables a call inside `e` may mutate: the root of a `&mut`
    /// borrow or subslice passed to it, the receiver of a mutating method
    /// or of a `&mut self` method, and a `&mut` reference or slice passed
    /// on to a parameter that is not a shared reference. Each root once.
    fn mut_roots<'e>(&self, env: &Env, e: &'e Expr) -> BTreeSet<&'e str> {
        let mut out = BTreeSet::new();
        each_expr(e, &mut |x| {
            let (args, params): (&[Expr], Option<Vec<&Ty>>) = match &x.kind {
                ExprKind::Call { func, args } => (
                    args,
                    env.p
                        .function(func)
                        .map(|f| f.params.iter().map(|q| &q.ty).collect()),
                ),
                ExprKind::AssocCall { ty, func, args } => (
                    args,
                    env.method(ty, func)
                        .map(|f| f.params.iter().map(|q| &q.ty).collect()),
                ),
                ExprKind::CallLocal { func, args } => (
                    args,
                    env.lookup(func)
                        .and_then(|l| l.closure.as_ref())
                        .map(|(ps, _)| ps.iter().collect()),
                ),
                ExprKind::MethodCall { recv, method, args } => {
                    let f = env
                        .type_of(recv)
                        .ok()
                        .and_then(|t| env.struct_of(&t))
                        .and_then(|s| env.method(&s, method));
                    if f.is_none_or(|f| f.receiver == Some(Receiver::Mut)) {
                        out.extend(root(recv));
                    }
                    (args, f.map(|f| f.params.iter().map(|q| &q.ty).collect()))
                }
                ExprKind::Method { recv, m, args } => {
                    if method_mutates(*m) {
                        out.extend(root(recv));
                    }
                    (args, None)
                }
                _ => return,
            };
            for (k, a) in args.iter().enumerate() {
                match &a.kind {
                    ExprKind::Borrow { mutable: true, e }
                    | ExprKind::SliceFrom {
                        e, mutable: true, ..
                    }
                    | ExprKind::SliceTo {
                        e, mutable: true, ..
                    } => out.extend(root(e)),
                    ExprKind::Var(n)
                        if env.lookup(n).is_some_and(|l| {
                            matches!(
                                l.ty,
                                Ty::Ref { mutable: true, .. } | Ty::Slice { mutable: true, .. }
                            )
                        }) =>
                    {
                        let to_shared = params
                            .as_ref()
                            .and_then(|p| p.get(k))
                            .is_some_and(|t| shared_ty(t));
                        if !to_shared {
                            out.insert(n.as_str());
                        }
                    }
                    _ => {}
                }
            }
        });
        out
    }

    /// A call that mutates its receiver may read the receiver in its
    /// arguments (two-phase borrows), not borrow or mutate it.
    fn two_phase(&mut self, env: &Env, recv: &Expr, args: &[Expr]) {
        let Some(r) = root(recv) else { return };
        for a in args {
            let mut bad = None;
            each_expr(a, &mut |x| {
                let hit = match &x.kind {
                    ExprKind::Borrow { e, .. }
                    | ExprKind::SliceFrom { e, .. }
                    | ExprKind::SliceTo { e, .. }
                    | ExprKind::Move(e) => root(e) == Some(r),
                    ExprKind::Method { recv, m, .. } => {
                        (method_mutates(*m) || *m == Method::AsStr) && root(recv) == Some(r)
                    }
                    ExprKind::MethodCall { recv, .. } => root(recv) == Some(r),
                    _ => false,
                };
                if hit {
                    bad = Some(x.pos);
                }
            });
            if bad.is_none() && self.mut_roots(env, a).contains(r) {
                // `v.push(h(v))`, a `&mut` reference passed on.
                bad = Some(a.pos);
            }
            if let Some(p) = bad {
                self.report(
                    p,
                    "R-CORE-ALIAS",
                    format!("an argument borrows `{r}`, which the call mutates"),
                );
            }
        }
    }

    /// §6.4: if one operand has an effect, no other can abort or have one;
    /// with `reads`, no other may mention a variable that one mutates
    /// (`x + h(&mut x)`: Rust reads `x` first, C++ in either order). The
    /// operands of a call leave `reads` to [`Self::alias_with`], those of
    /// a mutating method to [`Self::two_phase`].
    fn order(&mut self, env: &Env, ops: &[&Expr], reads: bool) {
        if ops.len() < 2 {
            return;
        }
        let eff: Vec<bool> = ops.iter().map(|o| self.effects.effectful(o)).collect();
        if !eff.iter().any(|b| *b) {
            return;
        }
        for (j, o) in ops.iter().enumerate() {
            let other_effect = eff.iter().enumerate().any(|(i, b)| *b && i != j);
            if other_effect && hazardous(o) {
                self.report(
                    o.pos,
                    "R-CORE-ORDER",
                    "this operand can abort or have an effect, and another operand calls a function: \
                     their order differs between Rust and C++ (bind one with `let` first)",
                );
                return;
            }
        }
        if !reads {
            return;
        }
        for (i, o) in ops.iter().enumerate() {
            for r in self.mut_roots(env, o) {
                if let Some((_, b)) = ops
                    .iter()
                    .enumerate()
                    .find(|(j, b)| *j != i && mentions(b, r))
                {
                    self.report(
                        b.pos,
                        "R-CORE-ORDER",
                        format!(
                            "this operand uses `{r}`, which another operand mutates: their order \
                             differs between Rust and C++ (bind one with `let` first)"
                        ),
                    );
                    return;
                }
            }
        }
    }
}

/// For each parameter of a callee (none when it is not known), whether it
/// is a shared reference, slice or `&str`.
fn shared_params(params: Option<&[crate::core::Param]>) -> Vec<bool> {
    params
        .unwrap_or_default()
        .iter()
        .map(|q| shared_ty(&q.ty))
        .collect()
}

/// A shared reference, slice or `&str`: what a `&mut` reference passed
/// there is reborrowed as.
fn shared_ty(t: &Ty) -> bool {
    matches!(
        t,
        Ty::Ref { mutable: false, .. } | Ty::Slice { mutable: false, .. } | Ty::Str
    )
}

fn type_pos(t: &TypeDef) -> Pos {
    match t {
        TypeDef::Struct { pos, .. } | TypeDef::Enum { pos, .. } | TypeDef::Sum { pos, .. } => *pos,
    }
}

/// The named types a type holds by value (not through `Box` or `Vec`'s
/// heap allocation... `Vec` is included: C++ needs complete element types
/// for the vector's members the struct's special members use).
fn by_value_named(t: &Ty) -> Vec<&str> {
    match t {
        Ty::Named(n) => vec![n.as_str()],
        Ty::Array(x, _) | Ty::Option(x) | Ty::Vec(x) => by_value_named(x),
        Ty::Result(x, e) => {
            let mut v = by_value_named(x);
            v.extend(by_value_named(e));
            v
        }
        _ => vec![],
    }
}

fn ty_mentions(t: &Ty, g: &str) -> bool {
    match t {
        Ty::Param(n) => n == g,
        Ty::Array(x, _)
        | Ty::Option(x)
        | Ty::Vec(x)
        | Ty::Boxed(x)
        | Ty::Slice { elem: x, .. }
        | Ty::Ref { inner: x, .. } => ty_mentions(x, g),
        Ty::Result(x, e) => ty_mentions(x, g) || ty_mentions(e, g),
        _ => false,
    }
}

fn collect_lets(b: &Block, out: &mut BTreeSet<String>) {
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let { name, .. } => {
                out.insert(name.clone());
            }
            StmtKind::ForRange { var, body, .. } | StmtKind::ForEach { var, body, .. } => {
                out.insert(var.clone());
                collect_lets(body, out);
            }
            StmtKind::If { then, els, .. } => {
                collect_lets(then, out);
                if let Some(e) = els {
                    collect_lets(e, out);
                }
            }
            StmtKind::While { body, .. } | StmtKind::Loop { body } | StmtKind::Block(body) => {
                collect_lets(body, out)
            }
            StmtKind::Match { arms, default, .. } => {
                for a in arms {
                    collect_lets(&a.body, out);
                }
                if let Some(d) = default {
                    collect_lets(d, out);
                }
            }
            StmtKind::MatchSum { arms, .. } => {
                for a in arms {
                    out.insert(a.binding.clone());
                    collect_lets(&a.body, out);
                }
            }
            _ => {}
        }
    }
}

/// Whether the place `e` may be mutated.
fn mutable(env: &Env, e: &Expr) -> Result<(), String> {
    match &e.kind {
        ExprKind::Var(n) => {
            let Some(l) = env.lookup(n) else {
                return Err(format!("`{n}` is a constant"));
            };
            match (&l.ty, l.kind) {
                // Through a `&mut` reference or slice (assigning the view
                // itself is R-CORE-ASSIGN-VIEW, reported separately).
                (Ty::Ref { mutable: true, .. } | Ty::Slice { mutable: true, .. }, _) => Ok(()),
                (t, LocalKind::Let | LocalKind::Param) if !t.is_view() => Ok(()),
                (_, LocalKind::LoopVar) if !matches!(l.ty, Ty::Ref { mutable: true, .. }) => {
                    Err(format!("the loop variable `{n}` is not mutable"))
                }
                (t, _) => Err(format!("`{n}` ({}) is not mutable", show(t))),
            }
        }
        ExprKind::SelfRef => match env.self_ty {
            Some((_, Receiver::Mut)) => Ok(()),
            _ => Err("`self` is a shared reference here".into()),
        },
        ExprKind::Field { e, .. } | ExprKind::Unbox(e) => mutable(env, e),
        ExprKind::Index { e, .. } => match env.type_of(e) {
            Ok(Ty::Slice { mutable: false, .. }) => Err("indexing a shared slice".into()),
            Ok(Ty::Slice { mutable: true, .. }) => Ok(()),
            _ => mutable(env, e),
        },
        ExprKind::Deref(r) => match env.type_of(r) {
            Ok(Ty::Ref { mutable: true, .. }) => Ok(()),
            _ => Err("through a shared reference".into()),
        },
        _ => Err("not a place".into()),
    }
}

/// Whether the place `e` may be moved from.
fn movable(env: &Env, e: &Expr) -> Result<(), String> {
    // C++ moves with `std::move(x)` of a variable; a field, element or
    // dereference is moved only by moving the variable that holds it.
    match &e.kind {
        ExprKind::Var(n) => match env.lookup(n) {
            Some(l) if matches!(l.kind, LocalKind::Let | LocalKind::Param) && !l.ty.is_view() => {
                Ok(())
            }
            _ => Err(format!("`{n}` cannot be moved from")),
        },
        _ => Err("only a variable is moved (clone the part, or move the whole)".into()),
    }
}

/// True when `b` may mutate the variable `r`: assigns through it, borrows
/// it mutably, calls a mutating method on it, moves it, iterates it with
/// `iter_mut`, or (`mutable_view`) passes the `&mut` reference `r` on.
fn block_mutates(p: &Program, b: &Block, r: &str, mutable_view: bool) -> bool {
    let mut hit = false;
    let mut_methods: BTreeSet<&str> = p
        .types
        .iter()
        .filter_map(|t| match t {
            TypeDef::Struct { methods, .. } => Some(methods),
            _ => None,
        })
        .flatten()
        .filter(|m| m.receiver == Some(Receiver::Mut))
        .map(|m| m.name.as_str())
        .collect();
    let arg_is_r = |a: &Expr| matches!(&a.kind, ExprKind::Var(n) if n == r);
    each_block_expr(b, &mut |x| {
        let h = match &x.kind {
            ExprKind::Borrow { mutable: true, e }
            | ExprKind::SliceFrom {
                e, mutable: true, ..
            }
            | ExprKind::SliceTo {
                e, mutable: true, ..
            }
            | ExprKind::Move(e) => root(e) == Some(r),
            ExprKind::Method { recv, m, .. } => method_mutates(*m) && root(recv) == Some(r),
            ExprKind::MethodCall { recv, method, args } => {
                (mut_methods.contains(method.as_str()) && root(recv) == Some(r))
                    || (mutable_view && args.iter().any(arg_is_r))
            }
            ExprKind::Call { args, .. }
            | ExprKind::AssocCall { args, .. }
            | ExprKind::CallLocal { args, .. } => mutable_view && args.iter().any(arg_is_r),
            _ => false,
        };
        if h {
            hit = true;
        }
    });
    hit || stmts_mutate(b, r)
}

fn stmts_mutate(b: &Block, r: &str) -> bool {
    b.stmts.iter().any(|s| match &s.kind {
        StmtKind::Assign { place, .. } => root(place) == Some(r),
        StmtKind::ForEach {
            kind, iter, body, ..
        } => (*kind == ForEachKind::Mut && root(iter) == Some(r)) || stmts_mutate(body, r),
        StmtKind::If { then, els, .. } => {
            stmts_mutate(then, r) || els.as_ref().is_some_and(|e| stmts_mutate(e, r))
        }
        StmtKind::While { body, .. }
        | StmtKind::Loop { body }
        | StmtKind::Block(body)
        | StmtKind::ForRange { body, .. } => stmts_mutate(body, r),
        StmtKind::Match { arms, default, .. } => {
            arms.iter().any(|a| stmts_mutate(&a.body, r))
                || default.as_ref().is_some_and(|d| stmts_mutate(d, r))
        }
        StmtKind::MatchSum { arms, .. } => arms.iter().any(|a| stmts_mutate(&a.body, r)),
        _ => false,
    })
}
