//! RW-10 loop and exit normalization (rules R-FOR-CONTINUE, R-MAIN-RETURN).
//!
//! Scylla turns `for (init; cond; inc) body` into `init; while cond { body;
//! inc }`, so a `continue` in the body skips the increment and the Rust
//! loops forever (measured: c-testsuite 00105). This pass rewrites such a
//! loop into the `while` form itself, with the increment made explicit
//! before every `continue`:
//!
//! ```c
//! for (i = 0; i < n; i++) {        { i = 0;
//!   if (skip(i)) continue;           while (i < n) {
//!   use(i);                            { if (skip(i)) { i++; continue; }
//! }                                      use(i); }
//!                                      i++; } }
//! ```
//!
//! The loop is left alone (and reported by the checker) when the body
//! declares a name the increment uses, because the copied increment would
//! then refer to the wrong variable.
//!
//! The pass also makes the implicit `return 0` of `main` explicit: Scylla
//! types a `main` that falls off its end as returning unit.

use charybdis_ir::*;
use std::collections::BTreeSet;

/// True when `s` contains a `continue` that belongs to the loop `s` is the
/// body of.
pub fn has_continue(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Continue => true,
        StmtKind::While { .. } | StmtKind::DoWhile { .. } | StmtKind::For { .. } => false,
        _ => {
            let mut found = false;
            s.for_each_child(|c| found |= has_continue(c));
            found
        }
    }
}

/// True when the increment `inc` can be copied in front of every `continue`
/// of `body` without changing which variables it names.
pub fn inc_is_copyable(inc: &Expr, body: &Stmt) -> bool {
    let mut declared = BTreeSet::new();
    body.walk(&mut |s| {
        if let StmtKind::Decl(ds) = &s.kind {
            declared.extend(ds.iter().map(|d| d.name.as_str()));
        }
    });
    let mut ok = true;
    inc.walk(&mut |e| {
        if let ExprKind::Ref { name, .. } = &e.kind {
            ok &= !declared.contains(name.as_str());
        }
    });
    ok
}

fn expand_continue(s: &mut Stmt, inc: &Expr) {
    match &mut s.kind {
        StmtKind::Continue => {
            let loc = s.loc.clone();
            s.kind = StmtKind::Compound(vec![
                Stmt::new(StmtKind::Expr(inc.clone()), loc.clone()),
                Stmt::new(StmtKind::Continue, loc),
            ]);
        }
        StmtKind::While { .. } | StmtKind::DoWhile { .. } | StmtKind::For { .. } => {}
        _ => s.for_each_child_mut(|c| expand_continue(c, inc)),
    }
}

fn rewrite(s: &mut Stmt) {
    // Inner loops first.
    s.for_each_child_mut(rewrite);
    let StmtKind::For {
        inc: Some(inc),
        body,
        ..
    } = &s.kind
    else {
        return;
    };
    if !has_continue(body) || !inc_is_copyable(inc, body) {
        return;
    }
    let loc = s.loc.clone();
    let StmtKind::For {
        init,
        cond,
        inc: Some(inc),
        mut body,
    } = std::mem::replace(&mut s.kind, StmtKind::Null)
    else {
        unreachable!("matched as a `for` with an increment just above");
    };
    expand_continue(&mut body, &inc);
    let cond = cond.unwrap_or_else(|| Expr::int(1, QType::int(), loc.clone()));
    let inner = vec![*body, Stmt::new(StmtKind::Expr(inc), loc.clone())];
    let mut outer: Vec<Stmt> = init.map(|i| *i).into_iter().collect();
    outer.push(Stmt::new(
        StmtKind::While {
            cond,
            body: Box::new(Stmt::new(StmtKind::Compound(inner), loc.clone())),
        },
        loc,
    ));
    s.kind = StmtKind::Compound(outer);
}

/// Rewrites every `for` loop whose body contains `continue`.
pub fn for_continue(p: &mut Program) {
    for f in &mut p.functions {
        if let Some(b) = &mut f.body {
            rewrite(b);
        }
    }
}

/// True when `main` returns `int` and its body does not end in `return`.
pub fn main_falls_off(f: &Function) -> bool {
    let Some(Stmt {
        kind: StmtKind::Compound(ss),
        ..
    }) = &f.body
    else {
        return false;
    };
    f.name == "main"
        && f.ret.ty != Type::Void
        && !matches!(ss.last().map(|s| &s.kind), Some(StmtKind::Return(_)))
}

/// Appends `return 0;` to a `main` that can fall off its end (C99 5.1.2.2.3
/// gives that the value 0).
pub fn main_return(p: &mut Program) {
    for f in &mut p.functions {
        if !main_falls_off(f) {
            continue;
        }
        let loc = f.loc.clone();
        if let Some(Stmt {
            kind: StmtKind::Compound(ss),
            ..
        }) = &mut f.body
        {
            ss.push(Stmt::new(
                StmtKind::Return(Some(Expr::int(0, QType::int(), loc.clone()))),
                loc,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l() -> Loc {
        Loc::default()
    }
    fn v(n: &str) -> Expr {
        Expr::new(
            ExprKind::Ref {
                name: n.into(),
                kind: RefKind::Local,
            },
            QType::int(),
            l(),
        )
    }
    fn inc(n: &str) -> Expr {
        Expr::new(
            ExprKind::Unary(UnOp::PostInc, Box::new(v(n))),
            QType::int(),
            l(),
        )
    }
    fn st(k: StmtKind) -> Stmt {
        Stmt::new(k, l())
    }
    fn main_with(body: Vec<Stmt>) -> Program {
        let mut p = Program::default();
        p.functions.push(Function {
            name: "main".into(),
            ret: QType::int(),
            params: vec![],
            variadic: false,
            body: Some(st(StmtKind::Compound(body))),
            storage: Storage::None,
            inline: false,
            loc: l(),
            tu: 0,
            system: false,
        });
        p
    }
    fn for_loop(body: Vec<Stmt>) -> Stmt {
        st(StmtKind::For {
            init: None,
            cond: Some(v("c")),
            inc: Some(inc("i")),
            body: Box::new(st(StmtKind::Compound(body))),
        })
    }
    fn skip() -> Stmt {
        st(StmtKind::If {
            cond: v("i"),
            then: Box::new(st(StmtKind::Compound(vec![st(StmtKind::Continue)]))),
            els: None,
        })
    }

    #[test]
    fn continue_in_for_gets_the_increment() {
        let mut p = main_with(vec![for_loop(vec![skip()]), st(StmtKind::Return(None))]);
        for_continue(&mut p);
        let c = print::program(&p)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(c.contains("while (c) {"), "{c}");
        assert!(c.contains("if (i) { { i++; continue; } } } i++; }"), "{c}");
        assert!(!c.contains("for ("), "{c}");
    }

    #[test]
    fn continue_of_an_inner_loop_does_not_count() {
        let inner = st(StmtKind::While {
            cond: v("c"),
            body: Box::new(st(StmtKind::Compound(vec![st(StmtKind::Continue)]))),
        });
        let mut p = main_with(vec![for_loop(vec![inner])]);
        let before = p.clone();
        for_continue(&mut p);
        assert_eq!(p, before);
        assert!(print::program(&p).contains("for ("));
    }

    #[test]
    fn a_body_that_shadows_the_increment_variable_is_left_alone() {
        let shadow = st(StmtKind::Decl(vec![VarDecl {
            name: "i".into(),
            ty: QType::int(),
            init: None,
            storage: Storage::None,
            loc: l(),
        }]));
        let mut p = main_with(vec![for_loop(vec![shadow, skip()])]);
        for_continue(&mut p);
        assert!(print::program(&p).contains("for ("));
    }

    #[test]
    fn main_gets_an_explicit_return() {
        let mut p = main_with(vec![]);
        assert!(main_falls_off(&p.functions[0]));
        main_return(&mut p);
        assert!(print::program(&p).contains("return 0;"));
        assert!(!main_falls_off(&p.functions[0]));
        let before = p.clone();
        main_return(&mut p);
        assert_eq!(p, before);
    }
}
