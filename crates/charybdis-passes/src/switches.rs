//! RW-6 switch normalization (rules R-SWITCH-FALLTHROUGH,
//! R-SWITCH-DEFAULT, R-CASE-CONST).
//!
//! A switch is rewritten only when it breaks one of those rules:
//!
//! - **fall-through and early `break`**: each case group is rebuilt so that
//!   every path ends in `break` (or `return`/`continue`) and no other
//!   `break` remains. Code after an `if` that breaks moves into both
//!   branches, and a group that falls through gets a copy of the group it
//!   falls into.
//! - **missing `default`**: `default: break;` is appended, which is what C
//!   does implicitly (Scylla's `match` would panic instead).
//! - **labels Scylla cannot match on** (negative values): the switch becomes
//!   an `if`/`else if` chain over a temporary that holds the scrutinee.
//!
//! Shapes the pass does not understand (labels nested inside other
//! statements, statements before the first label, declarations shared
//! between groups) are left alone for the checker to report.

use crate::util::{decl, local, rewrite_stmts, value_type, Fresh};
use charybdis_ir::*;

/// Upper bound on the statements one rewritten switch may contain;
/// fall-through chains duplicate code, so growth has to be bounded.
const BUDGET: usize = 4000;

struct Group {
    /// `None` is `default`.
    labels: Vec<Option<Expr>>,
    stmts: Vec<Stmt>,
}

fn has_label(s: &Stmt) -> bool {
    let mut found = false;
    s.walk(&mut |x| {
        found |= matches!(
            x.kind,
            StmtKind::Case { .. } | StmtKind::Default(_) | StmtKind::Label(..)
        )
    });
    found
}

/// A `break` that leaves this switch (not one inside a nested loop/switch).
fn has_switch_break(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Break => true,
        StmtKind::If { then, els, .. } => {
            has_switch_break(then) || els.as_deref().is_some_and(has_switch_break)
        }
        StmtKind::Compound(ss) => ss.iter().any(has_switch_break),
        _ => false,
    }
}

fn is_exit(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Expr(Expr {
            kind: ExprKind::Call(c, _),
            ..
        }) => matches!(&c.strip_implicit().kind, ExprKind::Ref { name, .. } if name == "exit"),
        _ => false,
    }
}

fn regular(s: &Stmt, terminal: bool) -> bool {
    match &s.kind {
        StmtKind::Return(_) | StmtKind::Continue => true,
        _ if is_exit(s) => true,
        StmtKind::Break => terminal,
        StmtKind::If { then, els, .. } => {
            regular(then, terminal)
                && match els {
                    Some(e) => regular(e, terminal),
                    None => !terminal,
                }
        }
        StmtKind::Compound(ss) => regular_seq(ss, terminal),
        _ => !terminal,
    }
}

fn regular_seq(ss: &[Stmt], terminal: bool) -> bool {
    match ss.split_last() {
        None => !terminal,
        Some((last, init)) => init.iter().all(|s| regular(s, false)) && regular(last, terminal),
    }
}

fn block_items(s: &Stmt) -> Option<Vec<Stmt>> {
    match &s.kind {
        StmtKind::Compound(ss) => {
            if ss.iter().any(|x| matches!(x.kind, StmtKind::Decl(_))) {
                None
            } else {
                Some(ss.clone())
            }
        }
        _ => Some(vec![s.clone()]),
    }
}

fn block(ss: Vec<Stmt>, loc: &Loc) -> Box<Stmt> {
    Box::new(Stmt::new(StmtKind::Compound(ss), loc.clone()))
}

/// Rebuilds `stmts` followed by `cont` so that every path is terminal.
fn seq(stmts: &[Stmt], cont: &[Stmt], budget: &mut usize) -> Option<Vec<Stmt>> {
    let Some((s, rest)) = stmts.split_first() else {
        *budget = budget.checked_sub(cont.len())?;
        return Some(cont.to_vec());
    };
    *budget = budget.checked_sub(1)?;
    match &s.kind {
        StmtKind::Break | StmtKind::Return(_) | StmtKind::Continue => Some(vec![s.clone()]),
        _ if is_exit(s) => Some(vec![s.clone()]),
        StmtKind::If { cond, then, els } if has_switch_break(s) => {
            let mut t = block_items(then)?;
            t.extend_from_slice(rest);
            let mut e = match els {
                Some(e) => block_items(e)?,
                None => Vec::new(),
            };
            e.extend_from_slice(rest);
            Some(vec![Stmt::new(
                StmtKind::If {
                    cond: cond.clone(),
                    then: block(seq(&t, cont, budget)?, &then.loc),
                    els: Some(block(seq(&e, cont, budget)?, &s.loc)),
                },
                s.loc.clone(),
            )])
        }
        StmtKind::Compound(_) if has_switch_break(s) => {
            let mut all = block_items(s)?;
            all.extend_from_slice(rest);
            seq(&all, cont, budget)
        }
        _ => {
            let mut v = vec![s.clone()];
            v.extend(seq(rest, cont, budget)?);
            Some(v)
        }
    }
}

/// Removes the `break` that ends each path of a terminal sequence.
fn strip_breaks(mut ss: Vec<Stmt>) -> Vec<Stmt> {
    match ss.pop() {
        None => {}
        Some(last) => match last.kind {
            StmtKind::Break => {}
            StmtKind::If { cond, then, els } => {
                let strip_box = |b: Box<Stmt>| {
                    let loc = b.loc.clone();
                    let items = match b.kind {
                        StmtKind::Compound(v) => v,
                        other => vec![Stmt::new(other, loc.clone())],
                    };
                    block(strip_breaks(items), &loc)
                };
                ss.push(Stmt::new(
                    StmtKind::If {
                        cond,
                        then: strip_box(then),
                        els: els.map(strip_box),
                    },
                    last.loc,
                ));
            }
            StmtKind::Compound(v) => {
                ss.push(Stmt::new(StmtKind::Compound(strip_breaks(v)), last.loc))
            }
            other => ss.push(Stmt::new(other, last.loc)),
        },
    }
    ss
}

fn matchable(v: &Expr) -> bool {
    matches!(
        v.strip_implicit().kind,
        ExprKind::IntLit(_)
            | ExprKind::Ref {
                kind: RefKind::EnumConst,
                ..
            }
    )
}

fn groups_of(items: &[Stmt]) -> Option<Vec<Group>> {
    let mut groups: Vec<Group> = Vec::new();
    for it in items {
        let mut cur = it;
        let mut labels = Vec::new();
        loop {
            match &cur.kind {
                StmtKind::Case { value, body } => {
                    labels.push(Some(value.clone()));
                    cur = body;
                }
                StmtKind::Default(body) => {
                    labels.push(None);
                    cur = body;
                }
                _ => break,
            }
        }
        if has_label(cur) {
            return None;
        }
        if !labels.is_empty() {
            groups.push(Group {
                labels,
                stmts: vec![cur.clone()],
            });
        } else {
            groups.last_mut()?.stmts.push(cur.clone());
        }
    }
    Some(groups)
}

fn exhaustive(p: &Program, cond: &Expr, groups: &[Group]) -> bool {
    let c = cond.strip_implicit();
    let def = match &c.kind {
        ExprKind::Ref {
            name,
            kind: RefKind::EnumConst,
        } => p.enum_of_constant(name),
        _ => p.enum_tag(&c.ty).and_then(|t| p.enum_def(&t)),
    };
    let Some(def) = def else { return false };
    def.constants.iter().all(|(n, _)| {
        groups
            .iter()
            .flat_map(|g| &g.labels)
            .flatten()
            .any(|v| matches!(&v.strip_implicit().kind, ExprKind::Ref { name, .. } if name == n))
    })
}

fn rewrite(p: &Program, s: &Stmt, fresh: &mut Fresh) -> Option<Vec<Stmt>> {
    let StmtKind::Switch { cond, body } = &s.kind else {
        return None;
    };
    let StmtKind::Compound(items) = &body.kind else {
        return None;
    };
    let mut groups = groups_of(items)?;
    let irregular = groups.iter().any(|g| !regular_seq(&g.stmts, true));
    let has_default = groups.iter().any(|g| g.labels.contains(&None));
    let needs_default = !has_default && !exhaustive(p, cond, &groups);
    let as_chain = groups
        .iter()
        .flat_map(|g| &g.labels)
        .flatten()
        .any(|v| !matchable(v));
    if !irregular && !needs_default && !as_chain {
        return None;
    }
    let brk = Stmt::new(StmtKind::Break, s.loc.clone());
    if irregular {
        // A declaration at group level is visible in later groups: copying
        // code across groups would change what names mean.
        if groups
            .iter()
            .flat_map(|g| &g.stmts)
            .any(|x| matches!(x.kind, StmtKind::Decl(_)))
        {
            return None;
        }
        let mut budget = BUDGET;
        let mut cont = vec![brk.clone()];
        for g in groups.iter_mut().rev() {
            g.stmts = seq(&g.stmts, &cont, &mut budget)?;
            cont = g.stmts.clone();
        }
    }
    if needs_default {
        groups.push(Group {
            labels: vec![None],
            stmts: vec![brk],
        });
    }
    if !as_chain {
        let mut out = Vec::new();
        for g in groups {
            let mut stmts = g.stmts.into_iter();
            let mut head = stmts.next()?;
            for l in g.labels.into_iter().rev() {
                let loc = head.loc.clone();
                head = Stmt::new(
                    match l {
                        Some(value) => StmtKind::Case {
                            value,
                            body: Box::new(head),
                        },
                        None => StmtKind::Default(Box::new(head)),
                    },
                    loc,
                );
            }
            out.push(head);
            out.extend(stmts);
        }
        return Some(vec![Stmt::new(
            StmtKind::Switch {
                cond: cond.clone(),
                body: block(out, &body.loc),
            },
            s.loc.clone(),
        )]);
    }
    // if / else-if chain over a temporary.
    let ty = value_type(p, &cond.ty);
    let name = fresh.name("cb_sw");
    let v = local(&name, &ty, &cond.loc);
    let mut default_body: Vec<Stmt> = Vec::new();
    let mut arms: Vec<(Expr, Vec<Stmt>)> = Vec::new();
    for g in groups {
        let body = strip_breaks(g.stmts);
        if g.labels.contains(&None) {
            default_body = body;
            continue;
        }
        let mut test: Option<Expr> = None;
        for l in g.labels.into_iter().flatten() {
            let eq = Expr::new(
                ExprKind::Binary(BinOp::Eq, Box::new(v.clone()), Box::new(l)),
                QType::int(),
                s.loc.clone(),
            );
            test = Some(match test {
                None => eq,
                Some(t) => Expr::new(
                    ExprKind::Binary(BinOp::LOr, Box::new(t), Box::new(eq)),
                    QType::int(),
                    s.loc.clone(),
                ),
            });
        }
        arms.push((test?, body));
    }
    let mut chain: Option<Stmt> = if default_body.is_empty() {
        None
    } else {
        Some(*block(default_body, &s.loc))
    };
    for (test, body) in arms.into_iter().rev() {
        chain = Some(Stmt::new(
            StmtKind::If {
                cond: test,
                then: block(body, &s.loc),
                els: chain.map(Box::new),
            },
            s.loc.clone(),
        ));
    }
    let mut out = vec![decl(&name, &ty, Some(cond.clone()), &cond.loc)];
    out.extend(chain);
    Some(vec![Stmt::new(StmtKind::Compound(out), s.loc.clone())])
}

/// Runs the pass on every function.
pub fn run(p: &mut Program) {
    let lookup = Program {
        types: p.types.clone(),
        typedefs: p.typedefs.clone(),
        ..Program::default()
    };
    for f in &mut p.functions {
        let mut fresh = Fresh::new(f);
        let Some(b) = &mut f.body else { continue };
        rewrite_stmts(b, &mut |s| match rewrite(&lookup, &s, &mut fresh) {
            Some(v) => v,
            None => vec![s],
        });
    }
}
