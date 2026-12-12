//! RW-8 mutable globals become explicit state (rules R-GLOBAL-MUT,
//! R-GLOBAL-INIT, R-STATIC-LOCAL).
//!
//! Scylla emits every global as a Rust constant, so a global that is written
//! cannot stay a global. This whole-program pass:
//!
//! 1. turns `static` locals into globals named `function__name`;
//! 2. finds the globals that are written, have their address taken, escape
//!    as a mutable pointer, or have no initializer Scylla can synthesize;
//! 3. collects them as fields of one struct `cb_state`;
//! 4. adds a `cb_state *cb_st` parameter to every function that reaches one
//!    of them through the call graph, and passes it at every call;
//! 5. creates the struct, with the globals' initial values, in the single
//!    function at the top of those call chains, which must be the program's
//!    entry point ([`ENTRY_POINTS`]).
//!
//! Globals that are only read stay globals. The pass gives up (and the
//! checker then reports the globals) when the state would have to be shared
//! by several entry points, when the top of the call chains is a function
//! that may run more than once (a library function: its globals outlive
//! each call, a local would not), or when one of the affected functions is
//! used as a function pointer.

use crate::check::root_global;
use crate::util::{ordinary_names, rewrite_stmts};
use charybdis_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Functions that run once per run of the program: `main`, and `_main`,
/// the entry convention of Scylla's unit tests (a `main` that only calls
/// it is supplied when the program is built).
pub const ENTRY_POINTS: [&str; 2] = ["main", "_main"];

/// Name of the state typedef.
pub const STATE_TYPE: &str = "cb_state";
const STATE_TAG: &str = "cb_state_s";
const STATE_PARAM: &str = "cb_st";
const STATE_LOCAL: &str = "cb_state_v";

/// Step 1: `static` locals become globals.
pub fn static_locals(p: &mut Program) {
    let mut taken = ordinary_names(p);
    let mut new_globals = Vec::new();
    for f in &mut p.functions {
        let Some(body) = &mut f.body else { continue };
        // Count declarations per name: a name declared twice (shadowing)
        // cannot be renamed safely by name alone.
        let mut count: BTreeMap<String, u32> = BTreeMap::new();
        for prm in &f.params {
            *count.entry(prm.name.clone()).or_default() += 1;
        }
        body.walk(&mut |s| {
            if let StmtKind::Decl(ds) = &s.kind {
                for d in ds {
                    *count.entry(d.name.clone()).or_default() += 1;
                }
            }
        });
        let mut renames: BTreeMap<String, String> = BTreeMap::new();
        let fname = f.name.clone();
        rewrite_stmts(body, &mut |s| {
            let Stmt { kind, loc } = s;
            let StmtKind::Decl(ds) = kind else {
                return vec![Stmt::new(kind, loc)];
            };
            let mut keep = Vec::new();
            for mut d in ds {
                if d.storage == Storage::Static && count[&d.name] == 1 {
                    let mut name = format!("{fname}__{}", d.name);
                    while !taken.insert(name.clone()) {
                        name.push('_');
                    }
                    renames.insert(d.name.clone(), name.clone());
                    d.name = name;
                    new_globals.push(Global {
                        var: d,
                        defined: true,
                        system: false,
                    });
                } else {
                    keep.push(d);
                }
            }
            if keep.is_empty() {
                vec![]
            } else {
                vec![Stmt::new(StmtKind::Decl(keep), loc)]
            }
        });
        if renames.is_empty() {
            continue;
        }
        body.walk_exprs_mut(&mut |e| {
            if let ExprKind::Ref {
                name,
                kind: kind @ RefKind::Local,
            } = &mut e.kind
            {
                if let Some(n) = renames.get(name) {
                    *name = n.clone();
                    *kind = RefKind::Global;
                }
            }
        });
    }
    p.globals.extend(new_globals);
}

fn scan_writes(e: &Expr, out: &mut BTreeSet<String>, p: &Program) {
    let mut add = |x: &Expr| {
        if let Some(g) = root_global(x) {
            out.insert(g.to_string());
        }
    };
    match &e.kind {
        ExprKind::Assign { lhs, .. } => add(lhs),
        ExprKind::Unary(op, x) if op.is_incdec() || *op == UnOp::AddrOf => add(x),
        ExprKind::Index(b, i) => {
            // Reading `global[i]` does not make the global mutable.
            if let ExprKind::Cast {
                kind: CastKind::ArrayDecay,
                expr,
                ..
            } = &b.kind
            {
                scan_writes(expr, out, p);
                return scan_writes(i, out, p);
            }
        }
        ExprKind::Cast {
            kind: CastKind::ArrayDecay,
            expr,
            ..
        } => {
            let konst = matches!(&p.resolve(&e.ty).ty, Type::Pointer(t) if t.konst);
            if !konst {
                add(expr);
            }
        }
        _ => {}
    }
    e.for_each_child(|c| scan_writes(c, out, p));
}

/// Step 2: the project globals that cannot stay Rust constants.
pub fn mutable_globals(p: &Program) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for f in p.defined_functions() {
        let body = f.body.as_ref().unwrap();
        body.walk(&mut |s| s.for_each_expr(|e| scan_writes(e, &mut out, p)));
    }
    for g in p.globals.iter().filter(|g| !g.system && g.defined) {
        if g.var.init.is_none() {
            let r = p.resolve(&g.var.ty);
            let int_like = |t: &QType| p.int_info(t).is_some();
            let ok = g.var.storage == Storage::Static
                && (int_like(&r) || matches!(&r.ty, Type::Array(e, Some(_)) if int_like(e)));
            if !ok {
                out.insert(g.var.name.clone());
            }
        }
    }
    out.retain(|n| p.global(n).is_some_and(|g| !g.system && g.defined));
    out
}

fn callee_name(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Call(c, _) => match &c.strip_implicit().kind {
            ExprKind::Ref {
                name,
                kind: RefKind::Func,
            } => Some(name),
            _ => None,
        },
        _ => None,
    }
}

/// Steps 3 to 5. Returns the names of the globals that moved into the
/// state struct (empty when the pass did not apply).
pub fn thread_state(p: &mut Program) -> BTreeSet<String> {
    let none = BTreeSet::new();
    let mutable = mutable_globals(p);
    if mutable.is_empty() {
        return none;
    }
    let taken = ordinary_names(p);
    if [STATE_TYPE, STATE_PARAM, STATE_LOCAL]
        .iter()
        .any(|n| taken.contains(*n))
    {
        return none;
    }
    // Call graph, direct users of the state, and functions used as values.
    let mut callers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut need: BTreeSet<String> = BTreeSet::new();
    let mut as_value: BTreeSet<String> = BTreeSet::new();
    for f in p.defined_functions() {
        let body = f.body.as_ref().unwrap();
        let mut calls = 0usize;
        let mut refs = 0usize;
        body.walk_exprs(&mut |e| {
            if let Some(c) = callee_name(e) {
                callers
                    .entry(c.to_string())
                    .or_default()
                    .insert(f.name.clone());
                calls += 1;
            }
            match &e.kind {
                ExprKind::Ref {
                    name,
                    kind: RefKind::Global,
                } if mutable.contains(name) => {
                    need.insert(f.name.clone());
                }
                ExprKind::Ref {
                    kind: RefKind::Func,
                    ..
                } => refs += 1,
                _ => {}
            }
        });
        if refs != calls {
            // Some function name here is not a direct callee; find which.
            let mut called = BTreeMap::<String, usize>::new();
            let mut named = BTreeMap::<String, usize>::new();
            body.walk_exprs(&mut |e| {
                if let Some(c) = callee_name(e) {
                    *called.entry(c.to_string()).or_default() += 1;
                }
                if let ExprKind::Ref {
                    name,
                    kind: RefKind::Func,
                } = &e.kind
                {
                    *named.entry(name.clone()).or_default() += 1;
                }
            });
            for (n, k) in named {
                if called.get(&n).copied().unwrap_or(0) != k {
                    as_value.insert(n);
                }
            }
        }
    }
    for g in &p.globals {
        if let Some(i) = &g.var.init {
            i.walk(&mut |e| {
                if let ExprKind::Ref {
                    name,
                    kind: RefKind::Func,
                } = &e.kind
                {
                    as_value.insert(name.clone());
                }
            });
        }
    }
    let mut work: Vec<String> = need.iter().cloned().collect();
    while let Some(f) = work.pop() {
        for c in callers.get(&f).into_iter().flatten() {
            if need.insert(c.clone()) {
                work.push(c.clone());
            }
        }
    }
    let roots: Vec<String> = need
        .iter()
        .filter(|f| callers.get(*f).is_none_or(|c| c.is_empty()))
        .cloned()
        .collect();
    if roots.len() != 1 || need.iter().any(|f| as_value.contains(f)) {
        return none;
    }
    let root = roots[0].clone();
    // The state becomes a local of the root, created afresh each time the
    // root runs. That is the lifetime of a global only if the root runs
    // once per run of the program. Any other function may be called again,
    // and its globals must still hold what the last call left in them.
    // `_main` is that entry only by convention, for a program that has no
    // `main` (declared or defined) to call it twice.
    let runs_once = root == "main" || (root == "_main" && p.function("main").is_none());
    if !runs_once {
        return none;
    }

    // Arrays do not go into the struct: Scylla cannot write to an array
    // that is a struct field (KaRaMeL marks the field mutable, not the
    // struct). Each becomes a local array of the root and travels as its
    // own pointer parameter, which Scylla turns into a `&mut [T]` slice.
    // That needs every use to be a decayed one (`a[i]`, `f(a)`) and the
    // name to be free in every function that receives it.
    let mut unfit: BTreeSet<String> = BTreeSet::new();
    for f in p.defined_functions().filter(|f| need.contains(&f.name)) {
        let body = f.body.as_ref().unwrap();
        unfit.extend(f.params.iter().map(|x| x.name.clone()));
        body.walk(&mut |s| {
            if let StmtKind::Decl(ds) = &s.kind {
                unfit.extend(ds.iter().map(|d| d.name.clone()));
            }
        });
        let mut uses: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        body.walk_exprs(&mut |e| match &e.kind {
            ExprKind::Ref {
                name,
                kind: RefKind::Global,
            } => uses.entry(name).or_default().0 += 1,
            ExprKind::Cast {
                kind: CastKind::ArrayDecay,
                expr,
                ..
            } => {
                if let ExprKind::Ref {
                    name,
                    kind: RefKind::Global,
                } = &expr.kind
                {
                    uses.entry(name).or_default().1 += 1;
                }
            }
            _ => {}
        });
        unfit.extend(
            uses.into_iter()
                .filter(|(_, (all, decayed))| all != decayed)
                .map(|(n, _)| n.to_string()),
        );
    }
    let arrays: Vec<(String, QType)> = p
        .globals
        .iter()
        .filter(|g| mutable.contains(&g.var.name) && !unfit.contains(&g.var.name))
        .filter_map(|g| match p.resolve(&g.var.ty).ty {
            Type::Array(elem, Some(_)) => Some((g.var.name.clone(), elem.ptr_to())),
            _ => None,
        })
        .collect();
    let is_array = |n: &str| arrays.iter().any(|(a, _)| a == n);
    let has_struct = mutable.iter().any(|n| !is_array(n));

    // The struct, in declaration order of the globals.
    let state_ty = QType::named(STATE_TYPE);
    let rec_ty = QType::new(Type::Record {
        union: false,
        tag: STATE_TAG.into(),
    });
    let mut fields = Vec::new();
    let mut inits = Vec::new();
    let mut array_decls: Vec<VarDecl> = Vec::new();
    let mut kept = Vec::new();
    for g in std::mem::take(&mut p.globals) {
        if !mutable.contains(&g.var.name) {
            kept.push(g);
            continue;
        }
        let mut v = g.var;
        // Globals start out zeroed; locals and fields do not.
        let init = v
            .init
            .take()
            .unwrap_or_else(|| Expr::new(ExprKind::ZeroInit, v.ty.clone(), v.loc.clone()));
        if is_array(&v.name) {
            v.init = Some(init);
            v.storage = Storage::None;
            array_decls.push(v);
            continue;
        }
        inits.push(init);
        fields.push(Field {
            name: v.name,
            ty: v.ty,
            bits: None,
            loc: v.loc,
        });
    }
    p.globals = kept;
    if has_struct {
        let loc0 = fields[0].loc.clone();
        p.types.push(TypeDecl::Typedef(Typedef {
            name: STATE_TYPE.into(),
            ty: rec_ty.clone(),
            loc: loc0.clone(),
        }));
        p.types.push(TypeDecl::Record(Record {
            tag: STATE_TAG.into(),
            union: false,
            fields: Some(fields),
            loc: loc0,
        }));
        p.typedefs.insert(STATE_TYPE.into(), rec_ty);
    }

    let ptr_ty = state_ty.clone().ptr_to();
    for f in &mut p.functions {
        if !need.contains(&f.name) || f.body.is_none() {
            continue;
        }
        let is_root = f.name == root;
        let floc = f.loc.clone();
        // The same spelling everywhere: `cb_st` is a parameter, or in the
        // root a local pointer to the struct. (Passing `&cb_state_v`
        // directly makes Scylla borrow it immutably inside expressions.)
        let handle = |loc: &Loc| {
            Expr::new(
                ExprKind::Ref {
                    name: STATE_PARAM.into(),
                    kind: if is_root {
                        RefKind::Local
                    } else {
                        RefKind::Param
                    },
                },
                ptr_ty.clone(),
                loc.clone(),
            )
        };
        let var_kind = if is_root {
            RefKind::Local
        } else {
            RefKind::Param
        };
        let body = f.body.as_mut().unwrap();
        body.walk_exprs_mut(&mut |e| {
            let loc = e.loc.clone();
            match &mut e.kind {
                // Every use is under an array-to-pointer decay (checked
                // above), so the same spelling works for the root's local
                // array and for the pointer parameter elsewhere.
                ExprKind::Ref {
                    name,
                    kind: kind @ RefKind::Global,
                } if is_array(name) => *kind = var_kind,
                ExprKind::Ref {
                    name,
                    kind: RefKind::Global,
                } if mutable.contains(name) => {
                    let field = name.clone();
                    e.kind = ExprKind::Member {
                        base: Box::new(handle(&loc)),
                        field,
                        arrow: true,
                    };
                }
                ExprKind::Call(c, args) => {
                    if let ExprKind::Ref {
                        name,
                        kind: RefKind::Func,
                    } = &c.strip_implicit().kind
                    {
                        if need.contains(name) {
                            for (i, (a, ty)) in arrays.iter().enumerate() {
                                let r = Expr::new(
                                    ExprKind::Ref {
                                        name: a.clone(),
                                        kind: var_kind,
                                    },
                                    ty.clone(),
                                    loc.clone(),
                                );
                                let decayed = Expr::new(
                                    ExprKind::Cast {
                                        kind: CastKind::ArrayDecay,
                                        implicit: true,
                                        expr: Box::new(r),
                                    },
                                    ty.clone(),
                                    loc.clone(),
                                );
                                args.insert(i, decayed);
                            }
                            if has_struct {
                                args.insert(0, handle(&loc));
                            }
                        }
                    }
                }
                _ => {}
            }
        });
        if !is_root {
            for (i, (a, ty)) in arrays.iter().enumerate() {
                f.params.insert(
                    i,
                    Param {
                        name: a.clone(),
                        ty: ty.clone(),
                    },
                );
            }
        } else if let StmtKind::Compound(ss) = &mut body.kind {
            for (i, d) in std::mem::take(&mut array_decls).into_iter().enumerate() {
                let loc = d.loc.clone();
                ss.insert(i, Stmt::new(StmtKind::Decl(vec![d]), loc));
            }
        }
        if !has_struct {
            continue;
        }
        if is_root {
            let init = Expr::new(
                ExprKind::InitList(std::mem::take(&mut inits)),
                state_ty.clone(),
                floc.clone(),
            );
            let d = Stmt::new(
                StmtKind::Decl(vec![VarDecl {
                    name: STATE_LOCAL.into(),
                    ty: state_ty.clone(),
                    init: Some(init),
                    storage: Storage::None,
                    loc: floc.clone(),
                }]),
                floc.clone(),
            );
            let target = Expr::new(
                ExprKind::Ref {
                    name: STATE_LOCAL.into(),
                    kind: RefKind::Local,
                },
                state_ty.clone(),
                floc.clone(),
            );
            let addr = Expr::new(
                ExprKind::Unary(UnOp::AddrOf, Box::new(target)),
                ptr_ty.clone(),
                floc.clone(),
            );
            let h = Stmt::new(
                StmtKind::Decl(vec![VarDecl {
                    name: STATE_PARAM.into(),
                    ty: ptr_ty.clone(),
                    init: Some(addr),
                    storage: Storage::None,
                    loc: floc.clone(),
                }]),
                floc,
            );
            if let StmtKind::Compound(ss) = &mut body.kind {
                ss.insert(0, h);
                ss.insert(0, d);
            }
        } else {
            f.params.insert(
                0,
                Param {
                    name: STATE_PARAM.into(),
                    ty: ptr_ty.clone(),
                },
            );
        }
    }
    mutable
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l() -> Loc {
        Loc::default()
    }
    fn gref(n: &str) -> Expr {
        Expr::new(
            ExprKind::Ref {
                name: n.into(),
                kind: RefKind::Global,
            },
            QType::int(),
            l(),
        )
    }
    fn call(n: &str) -> Expr {
        Expr::new(
            ExprKind::Call(
                Box::new(Expr::new(
                    ExprKind::Ref {
                        name: n.into(),
                        kind: RefKind::Func,
                    },
                    QType::int(),
                    l(),
                )),
                vec![],
            ),
            QType::int(),
            l(),
        )
    }
    fn func(name: &str, body: Vec<Stmt>) -> Function {
        Function {
            name: name.into(),
            ret: QType::int(),
            params: vec![],
            variadic: false,
            body: Some(Stmt::new(StmtKind::Compound(body), l())),
            storage: Storage::None,
            inline: false,
            loc: l(),
            system: false,
        }
    }
    fn global(name: &str, init: Option<u128>) -> Global {
        Global {
            var: VarDecl {
                name: name.into(),
                ty: QType::int(),
                init: init.map(|v| Expr::int(v, QType::int(), l())),
                storage: Storage::Static,
                loc: l(),
            },
            defined: true,
            system: false,
        }
    }
    fn es(e: Expr) -> Stmt {
        Stmt::new(StmtKind::Expr(e), l())
    }
    fn inc(n: &str) -> Stmt {
        es(Expr::new(
            ExprKind::Unary(UnOp::PostInc, Box::new(gref(n))),
            QType::int(),
            l(),
        ))
    }
    fn ret(e: Expr) -> Stmt {
        Stmt::new(StmtKind::Return(Some(e)), l())
    }

    fn sample() -> Program {
        let mut p = Program::default();
        p.globals.push(global("counter", Some(5)));
        p.globals.push(global("limit", Some(9)));
        p.functions.push(func("bump", vec![inc("counter")]));
        p.functions.push(func("pure", vec![ret(gref("limit"))]));
        p.functions.push(func(
            "main",
            vec![es(call("bump")), es(call("pure")), ret(gref("counter"))],
        ));
        p
    }

    #[test]
    fn written_globals_move_into_state_threaded_from_the_root() {
        let mut p = sample();
        let moved = thread_state(&mut p);
        assert_eq!(moved.into_iter().collect::<Vec<_>>(), ["counter"]);
        let c = print::program(&p);
        assert!(c.contains("typedef struct cb_state_s cb_state;"), "{c}");
        assert!(c.contains("struct cb_state_s {\n  int counter;\n};"), "{c}");
        assert!(
            c.contains("int bump(cb_state *cb_st)\n{\n  cb_st->counter++;"),
            "{c}"
        );
        assert!(c.contains("int pure(void)"), "{c}");
        assert!(
            c.contains("cb_state cb_state_v = { 5 };\n  cb_state *cb_st = &cb_state_v;\n  bump(cb_st);\n  pure();\n  return cb_st->counter;"),
            "{c}"
        );
        assert!(c.contains("static int limit = 9;"), "{c}");
        assert!(!c.contains("static int counter"), "{c}");
    }

    #[test]
    fn a_function_that_can_be_called_again_keeps_its_globals() {
        // A library: `bump` is the only function that needs the state, but
        // nothing says it runs once. As a local of `bump` the counter would
        // start again at 5 on every call.
        let mut p = Program::default();
        p.globals.push(global("counter", Some(5)));
        p.functions
            .push(func("bump", vec![inc("counter"), ret(gref("counter"))]));
        let before = p.clone();
        assert!(thread_state(&mut p).is_empty());
        assert_eq!(p, before);

        // The same function as the program's entry: the state is its local.
        for entry in ENTRY_POINTS {
            let mut p = before.clone();
            p.functions[0].name = entry.to_string();
            assert_eq!(thread_state(&mut p).len(), 1, "{entry}");
        }
    }

    #[test]
    fn underscore_main_is_an_entry_only_without_a_main() {
        // `_main` cut out of a program whose `main` calls it twice: the
        // declaration of `main` that the slice keeps says it is no entry.
        let mut p = Program::default();
        p.globals.push(global("counter", Some(5)));
        p.functions
            .push(func("_main", vec![inc("counter"), ret(gref("counter"))]));
        let mut main = func("main", vec![]);
        main.body = None;
        p.functions.push(main);
        let before = p.clone();
        assert!(thread_state(&mut p).is_empty());
        assert_eq!(p, before);
    }

    #[test]
    fn two_entry_points_sharing_state_are_left_alone() {
        let mut p = sample();
        p.functions.push(func("other_entry", vec![inc("counter")]));
        let before = p.clone();
        assert!(thread_state(&mut p).is_empty());
        assert_eq!(p, before);
    }

    #[test]
    fn a_state_function_used_as_a_pointer_blocks_the_pass() {
        let mut p = sample();
        p.globals.push(Global {
            var: VarDecl {
                name: "fp".into(),
                ty: QType::int(),
                init: Some(Expr::new(
                    ExprKind::Ref {
                        name: "bump".into(),
                        kind: RefKind::Func,
                    },
                    QType::int(),
                    l(),
                )),
                storage: Storage::Static,
                loc: l(),
            },
            defined: true,
            system: false,
        });
        assert!(thread_state(&mut p).is_empty());
    }

    #[test]
    fn static_locals_become_named_globals() {
        let mut p = Program::default();
        let d = Stmt::new(
            StmtKind::Decl(vec![VarDecl {
                name: "n".into(),
                ty: QType::int(),
                init: None,
                storage: Storage::Static,
                loc: l(),
            }]),
            l(),
        );
        let n = Expr::new(
            ExprKind::Ref {
                name: "n".into(),
                kind: RefKind::Local,
            },
            QType::int(),
            l(),
        );
        p.functions.push(func("next", vec![d, ret(n)]));
        static_locals(&mut p);
        let c = print::program(&p);
        assert!(c.contains("static int next__n;"), "{c}");
        assert!(c.contains("int next(void)\n{\n  return next__n;\n}"), "{c}");
        assert_eq!(mutable_globals(&p).len(), 0);
    }

    #[test]
    fn uninitialized_external_global_counts_as_mutable() {
        let mut p = Program::default();
        let mut g = global("g", None);
        g.var.storage = Storage::None;
        p.globals.push(g);
        p.functions.push(func("main", vec![ret(gref("g"))]));
        assert_eq!(mutable_globals(&p).into_iter().collect::<Vec<_>>(), ["g"]);
    }
}
