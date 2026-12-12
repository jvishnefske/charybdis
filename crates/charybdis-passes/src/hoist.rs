//! RW-7 side-effect hoisting (rules R-INCDEC-VALUE, R-ASSIGN-VALUE,
//! R-LVALUE-EFFECT).
//!
//! An expression that uses `++`, `--` or an assignment as a value, or that
//! modifies an lvalue with side effects, is split into statements that run
//! in the order clang evaluates them (left to right), with temporaries for
//! the values that are needed later:
//!
//! ```c
//! x = a[i++] + f(j);      int cb_t1 = i; i++; x = a[cb_t1] + f(j);
//! if ((c = next()) != 0)  c = next(); if (c != 0)
//! a[k()] += 1;            int cb_t1 = k(); a[cb_t1] += 1;
//! ```
//!
//! Only statements that break one of the rules are touched. An operand that
//! was evaluated before a hoisted effect is saved in a temporary unless the
//! effect provably cannot change it. Short-circuit operators and `?:` whose
//! later operands have effects become `if` statements. Loop conditions with
//! effects move into the loop body behind `if (!cond) break;`.
//!
//! Left alone (and then reported by the checker): a `do` loop or `for`
//! increment with effects whose body contains `continue`.

use crate::check::{effects_irregular, init_irregular, mut_ptr_call};
use crate::loops::has_continue;
use crate::util::{assign, decl, local, rewrite_stmts, value_type, Fresh};
use charybdis_ir::*;
use std::collections::BTreeSet;

/// True when flattening `e` moves something out of it: an assignment, a
/// `++`/`--`, or a call with a pointer-to-mutable argument (R-CALL-OPERAND).
fn dirty(p: &Program, e: &Expr) -> bool {
    let mut d = false;
    e.walk(&mut |x| match &x.kind {
        ExprKind::Assign { .. } => d = true,
        ExprKind::Unary(op, _) if op.is_incdec() => d = true,
        ExprKind::Call(..) if mut_ptr_call(p, x) => d = true,
        _ => {}
    });
    d
}

fn int_lit(v: u128, loc: &Loc) -> Expr {
    Expr::int(v, QType::int(), loc.clone())
}

fn not(e: Expr) -> Expr {
    let loc = e.loc.clone();
    Expr::new(ExprKind::Unary(UnOp::Not, Box::new(e)), QType::int(), loc)
}

fn expr_stmt(e: Expr) -> Stmt {
    let loc = e.loc.clone();
    Stmt::new(StmtKind::Expr(e), loc)
}

fn block(ss: Vec<Stmt>, loc: &Loc) -> Box<Stmt> {
    Box::new(Stmt::new(StmtKind::Compound(ss), loc.clone()))
}

/// What a list of hoisted statements may change.
struct Writes {
    names: BTreeSet<String>,
    /// Calls or writes through pointers: anything in memory may change.
    wild: bool,
}

fn root_name(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Ref { name, .. } => Some(name),
        ExprKind::Index(b, _) => match &b.kind {
            ExprKind::Cast {
                kind: CastKind::ArrayDecay,
                expr,
                ..
            } => root_name(expr),
            _ => None,
        },
        ExprKind::Member {
            base, arrow: false, ..
        } => root_name(base),
        _ => None,
    }
}

fn writes_of(stmts: &[Stmt]) -> Writes {
    let mut w = Writes {
        names: BTreeSet::new(),
        wild: false,
    };
    for s in stmts {
        s.walk_exprs(&mut |e| match &e.kind {
            ExprKind::Call(..) => w.wild = true,
            ExprKind::Assign { lhs: x, .. } | ExprKind::Unary(_, x)
                if matches!(e.kind, ExprKind::Assign { .. })
                    || matches!(&e.kind, ExprKind::Unary(op, _) if op.is_incdec()) =>
            {
                match root_name(x) {
                    Some(n) => {
                        w.names.insert(n.to_string());
                    }
                    None => w.wild = true,
                }
            }
            _ => {}
        });
    }
    w
}

struct Hoist<'a> {
    p: &'a Program,
    fresh: Fresh,
    /// Locals whose address is taken: a call may change them.
    exposed: BTreeSet<String>,
}

impl Hoist<'_> {
    fn temp(&mut self, value: Expr, pre: &mut Vec<Stmt>) -> Expr {
        let ty = value_type(self.p, &value.ty);
        let name = self.fresh.name("cb_t");
        let loc = value.loc.clone();
        pre.push(decl(&name, &ty, Some(value), &loc));
        local(&name, &ty, &loc)
    }

    /// True when the hoisted statements described by `w` cannot change the
    /// value of `r`.
    fn immune(&self, r: &Expr, w: &Writes) -> bool {
        let mut ok = true;
        r.walk(&mut |x| match &x.kind {
            ExprKind::Call(..) => ok = false,
            ExprKind::Unary(UnOp::Deref, _) | ExprKind::Index(..) => ok &= !w.wild,
            ExprKind::Member { arrow: true, .. } => ok &= !w.wild,
            ExprKind::Ref { name, kind } => {
                if w.names.contains(name) {
                    ok = false;
                }
                let shared = *kind == RefKind::Global || self.exposed.contains(name);
                if w.wild && shared {
                    ok = false;
                }
            }
            _ => {}
        });
        ok
    }

    /// Flattens `children` left to right. When a later child hoists
    /// statements, earlier values those statements could change are saved.
    fn ordered(&mut self, children: Vec<Expr>, pre: &mut Vec<Stmt>) -> Vec<Expr> {
        let mut done: Vec<Expr> = Vec::new();
        for c in children {
            let mut cp = Vec::new();
            let v = self.value(c, &mut cp);
            if !cp.is_empty() {
                let w = writes_of(&cp);
                for r in done.iter_mut() {
                    if !self.immune(r, &w) {
                        let taken = std::mem::replace(r, int_lit(0, &Loc::default()));
                        *r = self.temp(taken, pre);
                    }
                }
                pre.append(&mut cp);
            }
            done.push(v);
        }
        done
    }

    /// A value with no side effects left in it (calls go to a temporary).
    fn stable(&mut self, e: Expr, pre: &mut Vec<Stmt>) -> Expr {
        let v = self.value(e, pre);
        if v.has_side_effects() {
            self.temp(v, pre)
        } else {
            v
        }
    }

    /// Flattens an lvalue into one that can be evaluated twice.
    fn place(&mut self, e: Expr, pre: &mut Vec<Stmt>) -> Expr {
        if !e.has_side_effects() {
            return e;
        }
        let Expr { kind, ty, loc } = e;
        let kind = match kind {
            ExprKind::Index(a, b) => {
                let a = self.stable(*a, pre);
                let mut bp = Vec::new();
                let b = self.stable(*b, &mut bp);
                let a = if bp.is_empty() || self.immune(&a, &writes_of(&bp)) {
                    a
                } else {
                    self.temp(a, pre)
                };
                pre.append(&mut bp);
                ExprKind::Index(Box::new(a), Box::new(b))
            }
            ExprKind::Member {
                base,
                field,
                arrow: false,
            } => ExprKind::Member {
                base: Box::new(self.place(*base, pre)),
                field,
                arrow: false,
            },
            ExprKind::Member {
                base,
                field,
                arrow: true,
            } => ExprKind::Member {
                base: Box::new(self.stable(*base, pre)),
                field,
                arrow: true,
            },
            ExprKind::Unary(UnOp::Deref, x) => {
                ExprKind::Unary(UnOp::Deref, Box::new(self.stable(*x, pre)))
            }
            ExprKind::Cast {
                kind,
                implicit: true,
                expr,
            } => ExprKind::Cast {
                kind,
                implicit: true,
                expr: Box::new(self.place(*expr, pre)),
            },
            other => other,
        };
        Expr { kind, ty, loc }
    }

    /// Flattens `e` for its value: the result contains no assignment and no
    /// `++`/`--`; everything hoisted goes to `pre` in evaluation order.
    fn value(&mut self, e: Expr, pre: &mut Vec<Stmt>) -> Expr {
        if !dirty(self.p, &e) {
            return e;
        }
        let Expr { kind, ty, loc } = e;
        let kind = match kind {
            ExprKind::Assign { op, lhs, rhs } => {
                let l = self.place(*lhs, pre);
                let r = self.value(*rhs, pre);
                pre.push(expr_stmt(Expr::new(
                    ExprKind::Assign {
                        op,
                        lhs: Box::new(l.clone()),
                        rhs: Box::new(r),
                    },
                    ty,
                    loc,
                )));
                return l;
            }
            ExprKind::Unary(op, x) if op.is_incdec() => {
                let l = self.place(*x, pre);
                let post = matches!(op, UnOp::PostInc | UnOp::PostDec);
                let result = if post {
                    self.temp(l.clone(), pre)
                } else {
                    l.clone()
                };
                pre.push(expr_stmt(Expr::new(
                    ExprKind::Unary(op, Box::new(l)),
                    ty,
                    loc,
                )));
                return result;
            }
            ExprKind::Binary(op @ (BinOp::LAnd | BinOp::LOr), a, b) if dirty(self.p, &b) => {
                let a = self.value(*a, pre);
                let name = self.fresh.name("cb_t");
                let t = local(&name, &QType::int(), &loc);
                let and = op == BinOp::LAnd;
                pre.push(decl(
                    &name,
                    &QType::int(),
                    Some(int_lit(u128::from(!and), &loc)),
                    &loc,
                ));
                let mut inner = Vec::new();
                let b = self.value(*b, &mut inner);
                let truth = Expr::new(
                    ExprKind::Binary(BinOp::Ne, Box::new(b), Box::new(int_lit(0, &loc))),
                    QType::int(),
                    loc.clone(),
                );
                inner.push(assign(t.clone(), truth));
                pre.push(Stmt::new(
                    StmtKind::If {
                        cond: if and { a } else { not(a) },
                        then: block(inner, &loc),
                        els: None,
                    },
                    loc,
                ));
                return t;
            }
            ExprKind::Binary(BinOp::Comma, a, b) => {
                if let Some(x) = self.effect(*a, pre) {
                    pre.push(expr_stmt(x));
                }
                return self.value(*b, pre);
            }
            ExprKind::Cond(c, t, f) if dirty(self.p, &t) || dirty(self.p, &f) => {
                let c = self.value(*c, pre);
                let tty = value_type(self.p, &ty);
                let name = self.fresh.name("cb_t");
                let tmp = local(&name, &tty, &loc);
                pre.push(decl(&name, &tty, None, &loc));
                let arm = |s: &mut Self, e: Expr| {
                    let mut ss = Vec::new();
                    let v = s.value(e, &mut ss);
                    ss.push(assign(tmp.clone(), v));
                    block(ss, &loc)
                };
                let then = arm(self, *t);
                let els = arm(self, *f);
                pre.push(Stmt::new(
                    StmtKind::If {
                        cond: c,
                        then,
                        els: Some(els),
                    },
                    loc.clone(),
                ));
                return tmp;
            }
            ExprKind::Cond(c, t, f) => ExprKind::Cond(Box::new(self.value(*c, pre)), t, f),
            ExprKind::Binary(op @ (BinOp::LAnd | BinOp::LOr), a, b) => {
                ExprKind::Binary(op, Box::new(self.value(*a, pre)), b)
            }
            ExprKind::Binary(op, a, b) => {
                let mut v = self.ordered(vec![*a, *b], pre);
                let b = v.pop().unwrap();
                let a = v.pop().unwrap();
                ExprKind::Binary(op, Box::new(a), Box::new(b))
            }
            ExprKind::Index(a, b) => {
                let mut v = self.ordered(vec![*a, *b], pre);
                let b = v.pop().unwrap();
                let a = v.pop().unwrap();
                ExprKind::Index(Box::new(a), Box::new(b))
            }
            ExprKind::Call(callee, args) => {
                let mut all = vec![*callee];
                all.extend(args);
                let mut v = self.ordered(all, pre);
                let args = v.split_off(1);
                let call = Expr {
                    kind: ExprKind::Call(Box::new(v.pop().unwrap()), args),
                    ty,
                    loc,
                };
                // R-CALL-OPERAND: such a call must stand alone.
                return if mut_ptr_call(self.p, &call) && call.ty.ty != Type::Void {
                    self.temp(call, pre)
                } else {
                    call
                };
            }
            ExprKind::InitList(es) => ExprKind::InitList(self.ordered(es, pre)),
            ExprKind::Unary(UnOp::AddrOf, x) => {
                ExprKind::Unary(UnOp::AddrOf, Box::new(self.place(*x, pre)))
            }
            ExprKind::Unary(op, x) => ExprKind::Unary(op, Box::new(self.value(*x, pre))),
            ExprKind::Cast {
                kind,
                implicit,
                expr,
            } => ExprKind::Cast {
                kind,
                implicit,
                expr: Box::new(self.value(*expr, pre)),
            },
            ExprKind::Member { base, field, arrow } => ExprKind::Member {
                base: Box::new(self.value(*base, pre)),
                field,
                arrow,
            },
            ExprKind::CompoundLit(x) => ExprKind::CompoundLit(Box::new(self.value(*x, pre))),
            ExprKind::UnionInit(f, x) => ExprKind::UnionInit(f, Box::new(self.value(*x, pre))),
            // `sizeof` does not evaluate its operand; leaves have nothing to do.
            other => other,
        };
        Expr { kind, ty, loc }
    }

    /// Flattens an expression whose value is discarded. Returns what is
    /// left to run as an expression statement, if anything.
    fn effect(&mut self, e: Expr, pre: &mut Vec<Stmt>) -> Option<Expr> {
        let Expr { kind, ty, loc } = e;
        match kind {
            ExprKind::Assign { op, lhs, rhs } => {
                let l = self.place(*lhs, pre);
                let r = self.value(*rhs, pre);
                Some(Expr::new(
                    ExprKind::Assign {
                        op,
                        lhs: Box::new(l),
                        rhs: Box::new(r),
                    },
                    ty,
                    loc,
                ))
            }
            ExprKind::Unary(op, x) if op.is_incdec() => {
                let l = self.place(*x, pre);
                Some(Expr::new(ExprKind::Unary(op, Box::new(l)), ty, loc))
            }
            ExprKind::Binary(BinOp::Comma, a, b) => {
                if let Some(x) = self.effect(*a, pre) {
                    pre.push(expr_stmt(x));
                }
                self.effect(*b, pre)
            }
            ExprKind::Cond(c, t, f) if dirty(self.p, &t) || dirty(self.p, &f) => {
                let c = self.value(*c, pre);
                let arm = |s: &mut Self, e: Expr| {
                    let mut ss = Vec::new();
                    if let Some(x) = s.effect(e, &mut ss) {
                        ss.push(expr_stmt(x));
                    }
                    block(ss, &loc)
                };
                let then = arm(self, *t);
                let els = arm(self, *f);
                pre.push(Stmt::new(
                    StmtKind::If {
                        cond: c,
                        then,
                        els: Some(els),
                    },
                    loc.clone(),
                ));
                None
            }
            // A call statement stays a call statement.
            ExprKind::Call(callee, args) => {
                let mut all = vec![*callee];
                all.extend(args);
                let mut v = self.ordered(all, pre);
                let args = v.split_off(1);
                Some(Expr::new(
                    ExprKind::Call(Box::new(v.pop().unwrap()), args),
                    ty,
                    loc,
                ))
            }
            kind => {
                let v = self.value(Expr { kind, ty, loc }, pre);
                v.has_side_effects().then_some(v)
            }
        }
    }

    fn irregular(&self, e: &Expr, stmt: bool) -> bool {
        effects_irregular(self.p, e, stmt)
    }

    fn decls(&mut self, ds: Vec<VarDecl>, loc: &Loc) -> Vec<Stmt> {
        let mut out = Vec::new();
        for mut d in ds {
            if let Some(init) = d.init.take() {
                d.init = Some(self.value(init, &mut out));
            }
            out.push(Stmt::new(StmtKind::Decl(vec![d]), loc.clone()));
        }
        out
    }

    fn stmt(&mut self, s: Stmt) -> Vec<Stmt> {
        let Stmt { kind, loc } = s;
        let mut pre = Vec::new();
        let kind = match kind {
            StmtKind::Expr(e) if self.irregular(&e, true) => {
                if let Some(x) = self.effect(e, &mut pre) {
                    pre.push(expr_stmt(x));
                }
                return pre;
            }
            StmtKind::Decl(ds)
                if ds
                    .iter()
                    .any(|d| d.init.as_ref().is_some_and(|i| init_irregular(self.p, i))) =>
            {
                return self.decls(ds, &loc);
            }
            StmtKind::Return(Some(e)) if self.irregular(&e, false) => {
                StmtKind::Return(Some(self.value(e, &mut pre)))
            }
            StmtKind::If { cond, then, els } if self.irregular(&cond, false) => StmtKind::If {
                cond: self.value(cond, &mut pre),
                then,
                els,
            },
            StmtKind::Switch { cond, body } if self.irregular(&cond, false) => StmtKind::Switch {
                cond: self.value(cond, &mut pre),
                body,
            },
            StmtKind::While { cond, body } if self.irregular(&cond, false) => {
                let c = self.value(cond, &mut pre);
                pre.push(guard(c, &loc));
                pre.push(*body);
                return vec![Stmt::new(
                    StmtKind::While {
                        cond: int_lit(1, &loc),
                        body: block(pre, &loc),
                    },
                    loc,
                )];
            }
            StmtKind::DoWhile { body, cond }
                if self.irregular(&cond, false) && !has_continue(&body) =>
            {
                let mut ss = vec![*body];
                let c = self.value(cond, &mut ss);
                ss.push(guard(c, &loc));
                return vec![Stmt::new(
                    StmtKind::While {
                        cond: int_lit(1, &loc),
                        body: block(ss, &loc),
                    },
                    loc,
                )];
            }
            StmtKind::For {
                init,
                cond,
                inc,
                body,
            } => return self.for_loop(init, cond, inc, body, loc),
            other => other,
        };
        pre.push(Stmt::new(kind, loc));
        pre
    }

    fn for_loop(
        &mut self,
        init: Option<Box<Stmt>>,
        cond: Option<Expr>,
        inc: Option<Expr>,
        body: Box<Stmt>,
        loc: Loc,
    ) -> Vec<Stmt> {
        let init_bad = match init.as_deref().map(|s| &s.kind) {
            Some(StmtKind::Expr(e)) => self.irregular(e, true),
            Some(StmtKind::Decl(ds)) => ds
                .iter()
                .any(|d| d.init.as_ref().is_some_and(|i| init_irregular(self.p, i))),
            _ => false,
        };
        let cond_bad = cond.as_ref().is_some_and(|c| self.irregular(c, false));
        let inc_bad = inc.as_ref().is_some_and(|i| self.irregular(i, true)) && !has_continue(&body);
        if !init_bad && !cond_bad && !inc_bad {
            return vec![Stmt::new(
                StmtKind::For {
                    init,
                    cond,
                    inc,
                    body,
                },
                loc,
            )];
        }
        let mut outer = Vec::new();
        let mut init = init;
        if init_bad {
            outer = self.stmt(*init.take().unwrap());
        }
        let mut inner = Vec::new();
        let mut cond = cond;
        if cond_bad {
            let c = self.value(cond.take().unwrap(), &mut inner);
            inner.push(guard(c, &loc));
        }
        inner.push(*body);
        let mut inc = inc;
        if inc_bad {
            if let Some(x) = self.effect(inc.take().unwrap(), &mut inner) {
                inner.push(expr_stmt(x));
            }
        }
        outer.push(Stmt::new(
            StmtKind::For {
                init,
                cond,
                inc,
                body: block(inner, &loc),
            },
            loc.clone(),
        ));
        // One block, so that names declared by the init keep their scope.
        vec![Stmt::new(StmtKind::Compound(outer), loc)]
    }
}

/// `if (!c) { break; }`
fn guard(c: Expr, loc: &Loc) -> Stmt {
    Stmt::new(
        StmtKind::If {
            cond: not(c),
            then: block(vec![Stmt::new(StmtKind::Break, loc.clone())], loc),
            els: None,
        },
        loc.clone(),
    )
}

/// Runs the pass on every function.
pub fn run(p: &mut Program) {
    let lookup = Program {
        types: p.types.clone(),
        typedefs: p.typedefs.clone(),
        globals: p.globals.clone(),
        // Signatures only: which parameters are pointers to mutable data.
        functions: p
            .functions
            .iter()
            .map(|f| Function {
                body: None,
                ..f.clone()
            })
            .collect(),
        ..Program::default()
    };
    for f in &mut p.functions {
        let mut exposed = BTreeSet::new();
        if let Some(b) = &f.body {
            b.walk_exprs(&mut |e| match &e.kind {
                ExprKind::Unary(UnOp::AddrOf, x)
                | ExprKind::Cast {
                    kind: CastKind::ArrayDecay,
                    expr: x,
                    ..
                } => {
                    if let Some(n) = root_name(x) {
                        exposed.insert(n.to_string());
                    }
                }
                _ => {}
            });
        }
        let mut h = Hoist {
            p: &lookup,
            fresh: Fresh::new(f),
            exposed,
        };
        if let Some(b) = &mut f.body {
            rewrite_stmts(b, &mut |s| h.stmt(s));
        }
    }
}
