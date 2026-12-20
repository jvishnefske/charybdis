//! The regularization pipeline: every rewrite pass in order, then the
//! whole-program clean-up, then the checker as the judge.

use crate::{canon, check, hoist, io, loops, simple, slice, state, switches};
use charybdis_ir::*;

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

/// The typedef names `t` mentions, at any depth.
fn named_types(t: &QType, out: &mut Vec<String>) {
    match &t.ty {
        Type::Named(n) => out.push(n.clone()),
        Type::Pointer(x) | Type::Array(x, _) => named_types(x, out),
        Type::Func { ret, params, .. } => {
            named_types(ret, out);
            params.iter().for_each(|x| named_types(x, out));
        }
        _ => {}
    }
}

/// WP-1 dead symbol elimination and internalization.
///
/// With a `main`, the program is closed: whatever `main` cannot reach is
/// removed and everything else becomes `static`. Without one, every
/// external function is an entry point and only unreachable `static`
/// symbols are removed. System headers whose functions are no longer
/// called are dropped from the include list.
pub fn dce(p: &mut Program) -> Vec<String> {
    // Closed: `main` is defined and is where every run starts. A program
    // that calls its own `main` (or a slice whose root does) is treated as
    // a library, which removes nothing that could be an entry.
    let calls_main = p.defined_functions().any(|f| {
        let mut found = false;
        if let Some(b) = &f.body {
            b.walk_exprs(&mut |e| {
                found |=
                    matches!(&e.kind, ExprKind::Ref { name, kind: RefKind::Func } if name == "main")
            });
        }
        found
    });
    let closed = !calls_main && p.function("main").is_some_and(|f| f.body.is_some());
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
    let live = slice::reachable(p, work);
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
    // What the program still takes from the C library, apart from the
    // functions Scylla translates itself (`malloc`, `memcpy`, ...).
    let builtin = |f: &Function| check::SPECIAL.contains(&f.name.as_str());
    let externals = p.functions.iter().any(|f| {
        f.system && f.body.is_none() && !f.loc.file.ends_with(check::RT_HEADER) && !builtin(f)
    }) || p.globals.iter().any(|g| g.system);
    if !externals {
        // Scylla reads every declaration of an included header and stops at
        // the first it cannot translate; `<stdlib.h>` alone is enough. So
        // the functions it does translate are declared here, by their own
        // prototypes, and only the headers that declare types stay.
        for f in &mut p.functions {
            if f.system && f.body.is_none() && builtin(f) {
                f.system = false;
                f.storage = Storage::None;
                f.inline = false;
            }
        }
        p.includes.retain(|i| TYPE_HEADERS.contains(&i.as_str()));
        // The standard type names the program still mentions (in those
        // prototypes or anywhere else) need their headers, whichever header
        // the project got them from.
        let mut names: Vec<String> = Vec::new();
        p.clone()
            .for_each_type_mut(&mut |t| named_types(t, &mut names));
        let sized = |n: &String| {
            n.strip_suffix("_t")
                .map(|s| s.trim_start_matches('u'))
                .is_some_and(|s| matches!(s, "int8" | "int16" | "int32" | "int64" | "intptr"))
        };
        let has = |p: &Program, header: &str| p.includes.iter().any(|i| i == header);
        if names.iter().any(|n| n == "size_t" || n == "ptrdiff_t") && !has(p, "stddef.h") {
            p.includes.push("stddef.h".into());
        }
        if names.iter().any(sized) && !has(p, "stdint.h") && !has(p, "inttypes.h") {
            p.includes.push("stdint.h".into());
        }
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
    simple::void_ptr_casts(p);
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
    fn functions_scylla_translates_itself_are_declared_not_included() {
        let mut p = Program {
            includes: vec!["stdlib.h".into(), "string.h".into(), "stdint.h".into()],
            ..Program::default()
        };
        p.functions
            .push(func("main", Storage::None, &["malloc", "free"]));
        for name in ["malloc", "free"] {
            let mut f = func(name, Storage::Extern, &[]);
            f.body = None;
            f.system = true;
            if name == "malloc" {
                f.params.push(Param {
                    name: "n".into(),
                    ty: QType::named("size_t"),
                });
            }
            p.functions.push(f);
        }
        dce(&mut p);
        // No libc header is left for Scylla to trip over; the prototypes are
        // the program's own, and `size_t` has a header.
        assert_eq!(p.includes, ["stdint.h", "stddef.h"]);
        let malloc = p.function("malloc").unwrap();
        assert!(!malloc.system && malloc.storage == Storage::None);
        let c = print::program(&p);
        assert!(
            c.contains("void malloc(size_t n);") && c.contains("void free(void);"),
            "{c}"
        );

        // One other libc function and the headers stay as they were.
        let mut q = Program {
            includes: vec!["stdlib.h".into()],
            ..Program::default()
        };
        q.functions
            .push(func("main", Storage::None, &["malloc", "abs"]));
        for name in ["malloc", "abs"] {
            let mut f = func(name, Storage::None, &[]);
            f.body = None;
            f.system = true;
            q.functions.push(f);
        }
        dce(&mut q);
        assert_eq!(q.includes, ["stdlib.h"]);
        assert!(q.function("malloc").unwrap().system);
    }

    #[test]
    fn a_program_that_names_its_own_main_is_not_closed() {
        // The slice of `wrapper`, which calls `main`: with `main` as the
        // only root the function the slice is about would be removed.
        let mut p = Program::default();
        p.functions.push(func("main", Storage::None, &[]));
        p.functions.push(func("wrapper", Storage::None, &["main"]));
        p.functions.push(func("helper", Storage::Static, &[]));
        let removed = dce(&mut p);
        assert_eq!(names(&p), ["main", "wrapper"]);
        assert_eq!(removed, ["helper"]);
        assert_eq!(p.function("wrapper").unwrap().storage, Storage::None);
    }

    #[test]
    fn standard_type_names_keep_their_headers() {
        // `size_t` came from <stdlib.h>, which goes; the name stays in use.
        let mut p = Program {
            includes: vec!["stdlib.h".into()],
            ..Program::default()
        };
        let mut f = func("twice", Storage::None, &[]);
        f.ret = QType::named("size_t");
        f.params.push(Param {
            name: "n".into(),
            ty: QType::named("uint8_t").ptr_to(),
        });
        p.functions.push(f);
        dce(&mut p);
        assert_eq!(p.includes, ["stddef.h", "stdint.h"]);
        // Already there, or nothing standard mentioned: nothing is added.
        dce(&mut p);
        assert_eq!(p.includes, ["stddef.h", "stdint.h"]);
        let mut q = Program::default();
        q.functions.push(func("f", Storage::None, &[]));
        dce(&mut q);
        assert!(q.includes.is_empty());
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
