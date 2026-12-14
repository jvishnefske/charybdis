//! Use after move (docs/bijection.md §6.2, S1): a variable that was moved
//! from is not mentioned again on any path, and within one statement a
//! moved variable is mentioned only by its move (C++ leaves the order of
//! argument initialisation unspecified, so `f(x.len(), std::move(x))` is
//! not sequenced there).
//!
//! The analysis is a forward data flow over the set of moved variables:
//! branches are joined by union, loop bodies are run twice so a move in
//! one iteration meets the uses of the next, and assigning a whole
//! variable makes it usable again.

use super::rules::{each_expr, root};
use crate::core::{Block, Builtin, Expr, ExprKind, Pos, Stmt, StmtKind};
use std::collections::BTreeSet;

type Moved = Option<BTreeSet<String>>;

/// The use-after-move errors of a function or closure body.
pub(super) fn check(body: &Block) -> Vec<(Pos, String)> {
    let mut m = Moves {
        out: Vec::new(),
        loops: Vec::new(),
    };
    m.block(body, Some(BTreeSet::new()));
    let mut seen = BTreeSet::new();
    m.out
        .into_iter()
        .filter(|(p, msg)| seen.insert((p.line, p.col, msg.clone())))
        .collect()
}

struct Moves {
    out: Vec<(Pos, String)>,
    /// For each enclosing loop: the states at its `break`s and `continue`s.
    loops: Vec<(Vec<Moved>, Vec<Moved>)>,
}

fn join(a: Moved, b: Moved) -> Moved {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(mut x), Some(y)) => {
            x.extend(y);
            Some(x)
        }
    }
}

/// The variables an expression mentions, with positions; closure bodies
/// included (a closure captures by reference).
fn mentions(e: &Expr) -> Vec<(String, Pos)> {
    let mut v = Vec::new();
    each_expr(e, &mut |x| match &x.kind {
        ExprKind::Var(n) | ExprKind::CallLocal { func: n, .. } => v.push((n.clone(), x.pos)),
        _ => {}
    });
    v
}

/// The roots of the moves in an expression.
fn moves_in(e: &Expr) -> Vec<String> {
    let mut v = Vec::new();
    each_expr(e, &mut |x| {
        if let ExprKind::Move(p) = &x.kind {
            if let Some(r) = root(p) {
                v.push(r.to_string());
            }
        }
    });
    v
}

impl Moves {
    /// One step: the expressions `es` evaluated together, then `st` with
    /// their moves added.
    fn step(&mut self, es: &[&Expr], st: Moved) -> Moved {
        let mut st = st?;
        let all: Vec<(String, Pos)> = es.iter().flat_map(|e| mentions(e)).collect();
        for (n, p) in &all {
            if st.contains(n) {
                self.out
                    .push((*p, format!("`{n}` is used after it was moved")));
            }
        }
        let moved: Vec<String> = es.iter().flat_map(|e| moves_in(e)).collect();
        for r in &moved {
            let n = all.iter().filter(|(m, _)| m == r).count();
            if n > 1 {
                let p = all
                    .iter()
                    .find(|(m, _)| m == r)
                    .map(|(_, p)| *p)
                    .unwrap_or_default();
                self.out.push((
                    p,
                    format!("`{r}` is moved and used again in the same statement"),
                ));
            }
        }
        st.extend(moved);
        Some(st)
    }

    fn block(&mut self, b: &Block, mut st: Moved) -> Moved {
        for s in &b.stmts {
            st = self.stmt(s, st);
        }
        st
    }

    fn body_loop(&mut self, body: &Block, entry: Moved, cond: Option<&Expr>) -> (Moved, Moved) {
        // Two passes: the second starts from what the first left behind,
        // so moves of one iteration meet the uses of the next.
        let mut start = entry.clone();
        let mut last = (None, None);
        for _ in 0..2 {
            let head = match cond {
                Some(c) => self.step(&[c], start.clone()),
                None => start.clone(),
            };
            self.loops.push((Vec::new(), Vec::new()));
            let end = self.block(body, head.clone());
            let (breaks, conts) = self.loops.pop().unwrap_or_default();
            let end = conts.into_iter().fold(end, join);
            let brk = breaks.into_iter().fold(None, join);
            // Leaving through the condition happens from the head state.
            let exit = if cond.is_some() { join(brk, head) } else { brk };
            start = join(entry.clone(), end.clone());
            last = (end, exit);
        }
        last
    }

    fn stmt(&mut self, s: &Stmt, st: Moved) -> Moved {
        st.as_ref()?;
        match &s.kind {
            StmtKind::Let { name, init, .. } => {
                let mut st = self.step(&[init], st)?;
                st.remove(name);
                Some(st)
            }
            StmtKind::Assign { place, value } => {
                let st = self.step(&[value], st);
                if let ExprKind::Var(n) = &place.kind {
                    let mut st = st?;
                    st.remove(n);
                    Some(st)
                } else {
                    self.step(&[place], st)
                }
            }
            StmtKind::Expr(e) => {
                let st = self.step(&[e], st);
                if let ExprKind::Builtin {
                    f: Builtin::Abort, ..
                } = e.kind
                {
                    return None;
                }
                st
            }
            StmtKind::If { cond, then, els } => {
                let st = self.step(&[cond], st);
                let a = self.block(then, st.clone());
                let b = match els {
                    Some(e) => self.block(e, st),
                    None => st,
                };
                join(a, b)
            }
            StmtKind::While { cond, body } => {
                let (_, exit) = self.body_loop(body, st, Some(cond));
                exit
            }
            StmtKind::Loop { body } => {
                let (_, exit) = self.body_loop(body, st, None);
                exit
            }
            StmtKind::ForRange {
                start, end, body, ..
            } => {
                let st = self.step(&[start, end], st);
                let (end, exit) = self.body_loop(body, st.clone(), None);
                join(join(st, end), exit)
            }
            StmtKind::ForEach { iter, body, .. } => {
                let st = self.step(&[iter], st);
                let (end, exit) = self.body_loop(body, st.clone(), None);
                join(join(st, end), exit)
            }
            StmtKind::Match {
                scrutinee,
                arms,
                default,
            } => {
                let st = self.step(&[scrutinee], st);
                let mut out = None;
                for a in arms {
                    out = join(out, self.block(&a.body, st.clone()));
                }
                match default {
                    Some(d) => join(out, self.block(d, st)),
                    // A match on an enum without `_` covers every variant.
                    None => out,
                }
            }
            StmtKind::MatchSum { scrutinee, arms } => {
                let st = self.step(&[scrutinee], st);
                let mut out = None;
                for a in arms {
                    out = join(out, self.block(&a.body, st.clone()));
                }
                out
            }
            StmtKind::Break => {
                if let Some(l) = self.loops.last_mut() {
                    l.0.push(st);
                }
                None
            }
            StmtKind::Continue => {
                if let Some(l) = self.loops.last_mut() {
                    l.1.push(st);
                }
                None
            }
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    self.step(&[e], st);
                }
                None
            }
            StmtKind::Block(b) => self.block(b, st),
        }
    }
}
