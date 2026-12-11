//! The regularization pipeline: every rewrite pass in order, then the
//! whole-program clean-up, then the checker as the judge.

use crate::{canon, check, hoist, io, loops, simple, state, switches};
use charybdis_ir::*;
use std::collections::BTreeSet;

/// Headers that only declare types; they stay included whatever happens to
/// the functions.
const TYPE_HEADERS: &[&str] = &["stdint.h", "stddef.h", "stdbool.h", "inttypes.h"];

/// What `regularize` did.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// True when the output calls the charybdis runtime.
    pub uses_runtime: bool,
    /// Globals that moved into the `cb_state` struct.
    pub state_globals: Vec<String>,
    /// Functions and globals removed because nothing reaches them.
    pub removed: Vec<String>,
    /// Findings the passes could not remove; empty means the program is
    /// now in the Scylla subset.
    pub remaining: Vec<Diagnostic>,
}

fn refs_in(e: &Expr, out: &mut Vec<String>) {
    e.walk(&mut |x| {
        if let ExprKind::Ref {
            name,
            kind: RefKind::Func | RefKind::Global,
        } = &x.kind
        {
            out.push(name.clone());
        }
    });
}

/// WP-1 dead symbol elimination and internalization.
///
/// With a `main`, the program is closed: whatever `main` cannot reach is
/// removed and everything else becomes `static`. Without one, every
/// external function is an entry point and only unreachable `static`
/// symbols are removed. System headers whose functions are no longer
/// called are dropped from the include list.
pub fn dce(p: &mut Program) -> Vec<String> {
    let closed = p.function("main").is_some_and(|f| f.body.is_some());
    let mut live: BTreeSet<String> = BTreeSet::new();
    let mut work: Vec<String> = Vec::new();
    for f in p.defined_functions() {
        if (closed && f.name == "main") || (!closed && f.storage != Storage::Static) {
            work.push(f.name.clone());
        }
    }
    if !closed {
        work.extend(
            p.globals
                .iter()
                .filter(|g| g.var.storage != Storage::Static)
                .map(|g| g.var.name.clone()),
        );
    }
    while let Some(n) = work.pop() {
        if !live.insert(n.clone()) {
            continue;
        }
        if let Some(b) = p.function(&n).and_then(|f| f.body.as_ref()) {
            b.walk(&mut |s| s.for_each_expr(|e| refs_in(e, &mut work)));
        }
        if let Some(i) = p.global(&n).and_then(|g| g.var.init.as_ref()) {
            refs_in(i, &mut work);
        }
    }
    let mut removed = Vec::new();
    p.functions.retain(|f| {
        let keep = live.contains(&f.name);
        if !keep && f.body.is_some() {
            removed.push(f.name.clone());
        }
        keep
    });
    p.globals.retain(|g| {
        let keep = live.contains(&g.var.name);
        if !keep && !g.system {
            removed.push(g.var.name.clone());
        }
        keep
    });
    if closed {
        for f in &mut p.functions {
            if f.body.is_some() && f.name != "main" {
                f.storage = Storage::Static;
            }
        }
        for g in &mut p.globals {
            if g.defined && !g.system {
                g.var.storage = Storage::Static;
            }
        }
    }
    let externals = p
        .functions
        .iter()
        .any(|f| f.system && f.body.is_none() && !f.loc.file.ends_with(check::RT_HEADER))
        || p.globals.iter().any(|g| g.system);
    if !externals {
        p.includes.retain(|i| TYPE_HEADERS.contains(&i.as_str()));
    }
    removed.sort();
    removed
}

/// Runs every pass on a linked program and checks the result.
pub fn regularize(p: &mut Program) -> Report {
    state::static_locals(p);
    canon::run(p);
    simple::literals(p);
    simple::void_casts(p);
    let uses_runtime = io::run(p);
    let state_globals: Vec<String> = state::thread_state(p).into_iter().collect();
    switches::run(p);
    hoist::run(p);
    // After hoisting: an increment with effects has moved into the body.
    loops::for_continue(p);
    loops::main_return(p);
    simple::promotions(p);
    simple::initializers(p);
    let removed = dce(p);
    Report {
        uses_runtime,
        state_globals,
        removed,
        remaining: check::check(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l() -> Loc {
        Loc::default()
    }
    fn func(name: &str, storage: Storage, calls: &[&str]) -> Function {
        let body = calls
            .iter()
            .map(|c| {
                Stmt::new(
                    StmtKind::Expr(Expr::new(
                        ExprKind::Call(
                            Box::new(Expr::new(
                                ExprKind::Ref {
                                    name: c.to_string(),
                                    kind: RefKind::Func,
                                },
                                QType::int(),
                                l(),
                            )),
                            vec![],
                        ),
                        QType::int(),
                        l(),
                    )),
                    l(),
                )
            })
            .collect();
        Function {
            name: name.into(),
            ret: QType::new(Type::Void),
            params: vec![],
            variadic: false,
            body: Some(Stmt::new(StmtKind::Compound(body), l())),
            storage,
            inline: false,
            loc: l(),
            tu: 0,
            system: false,
        }
    }
    fn names(p: &Program) -> Vec<&str> {
        p.functions.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn closed_program_keeps_only_what_main_reaches_and_internalizes_it() {
        let mut p = Program {
            includes: vec!["stdio.h".into(), "stdint.h".into()],
            ..Program::default()
        };
        p.functions.push(func("main", Storage::None, &["used"]));
        p.functions.push(func("used", Storage::None, &[]));
        p.functions
            .push(func("unused_api", Storage::None, &["helper"]));
        p.functions.push(func("helper", Storage::Static, &[]));
        let removed = dce(&mut p);
        assert_eq!(names(&p), ["main", "used"]);
        assert_eq!(removed, ["helper", "unused_api"]);
        assert_eq!(p.function("used").unwrap().storage, Storage::Static);
        assert_eq!(p.function("main").unwrap().storage, Storage::None);
        assert_eq!(p.includes, ["stdint.h"]);
    }

    #[test]
    fn library_keeps_every_external_function() {
        let mut p = Program::default();
        p.functions.push(func("api", Storage::None, &[]));
        p.functions.push(func("dead", Storage::Static, &[]));
        let removed = dce(&mut p);
        assert_eq!(names(&p), ["api"]);
        assert_eq!(removed, ["dead"]);
        assert_eq!(p.function("api").unwrap().storage, Storage::None);
    }

    #[test]
    fn includes_stay_while_a_library_function_is_still_called() {
        let mut p = Program {
            includes: vec!["stdlib.h".into()],
            ..Program::default()
        };
        p.functions.push(func("main", Storage::None, &["abs"]));
        let mut abs = func("abs", Storage::None, &[]);
        abs.body = None;
        abs.system = true;
        p.functions.push(abs);
        dce(&mut p);
        assert_eq!(p.includes, ["stdlib.h"]);
    }
}
