//! Slices: one function together with everything it needs.
//!
//! A real project is never regular as a whole, but parts of it can be. The
//! slice rooted at a function is the program that remains when everything
//! the function cannot reach is taken away: the functions it calls
//! (directly or not), the globals they name, and the types all of those
//! mention. The rewrite passes and the checker then judge the slice as a
//! small library whose one entry is the root.

use crate::state;
use charybdis_ir::*;
use std::collections::BTreeSet;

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

/// Names of the functions and globals reachable from `roots` through
/// function bodies and global initializers.
pub fn reachable(p: &Program, roots: impl IntoIterator<Item = String>) -> BTreeSet<String> {
    let mut live = BTreeSet::new();
    let mut work: Vec<String> = roots.into_iter().collect();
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
    live
}

/// A type name as a declaration introduces it: typedef, record or enum.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TypeName {
    Typedef(String),
    Record(String),
    Enum(String),
}

fn names_in(t: &QType, out: &mut Vec<TypeName>) {
    match &t.ty {
        Type::Named(n) => out.push(TypeName::Typedef(n.clone())),
        Type::Record { tag, .. } => out.push(TypeName::Record(tag.clone())),
        Type::Enum(tag) => out.push(TypeName::Enum(tag.clone())),
        Type::Pointer(x) | Type::Array(x, _) => names_in(x, out),
        Type::Func { ret, params, .. } => {
            names_in(ret, out);
            params.iter().for_each(|x| names_in(x, out));
        }
        _ => {}
    }
}

/// Removes the type declarations that nothing left in `p` mentions.
fn prune_types(p: &mut Program) {
    // Seed: every type the functions and globals mention, and the enum of
    // every enumeration constant they name (whose own type is `int`).
    let mut work: Vec<TypeName> = Vec::new();
    let mut probe = p.clone();
    probe.types.clear();
    probe.for_each_type_mut(&mut |t| names_in(t, &mut work));
    let mut constant = |e: &Expr| {
        if let ExprKind::Ref {
            name,
            kind: RefKind::EnumConst,
        } = &e.kind
        {
            if let Some(def) = p.enum_of_constant(name) {
                work.push(TypeName::Enum(def.tag.clone()));
            }
        }
    };
    for f in &p.functions {
        if let Some(b) = &f.body {
            b.walk_exprs(&mut constant);
        }
    }
    for g in &p.globals {
        if let Some(i) = &g.var.init {
            i.walk(&mut constant);
        }
    }
    // Closure through the declarations themselves.
    let mut used: BTreeSet<TypeName> = BTreeSet::new();
    while let Some(n) = work.pop() {
        if !used.insert(n.clone()) {
            continue;
        }
        for t in &p.types {
            match (t, &n) {
                (TypeDecl::Typedef(td), TypeName::Typedef(name)) if td.name == *name => {
                    names_in(&td.ty, &mut work);
                }
                (TypeDecl::Record(r), TypeName::Record(tag)) if r.tag == *tag => {
                    for f in r.fields.iter().flatten() {
                        names_in(&f.ty, &mut work);
                    }
                }
                _ => {}
            }
        }
    }
    p.types.retain(|t| match t {
        // A typedef that names a kept record or enum stays even when the
        // slice only says `struct s`: Scylla finds a struct through the
        // typedef that names it (R-TAG-TYPEDEF).
        TypeDecl::Typedef(td) => {
            used.contains(&TypeName::Typedef(td.name.clone()))
                || match &td.ty.ty {
                    Type::Record { tag, .. } => used.contains(&TypeName::Record(tag.clone())),
                    Type::Enum(tag) => used.contains(&TypeName::Enum(tag.clone())),
                    _ => false,
                }
        }
        TypeDecl::Record(r) => used.contains(&TypeName::Record(r.tag.clone())),
        TypeDecl::Enum(e) => used.contains(&TypeName::Enum(e.tag.clone())),
    });
}

/// The slice of `p` rooted at the function `root`: `None` when `p` does not
/// define it.
///
/// The root becomes an external function, whatever its storage was, so that
/// it is the entry of the slice. What the slice keeps is the original text,
/// with two exceptions that keep it honest about the program it was cut
/// from:
///
/// - a global that the rest of the program changes is declared `extern`
///   without its initializer: inside the slice nothing writes it, but it
///   is not a constant, and its value comes from outside;
/// - when `_main` is cut out of a program that has a `main`, the
///   declaration of `main` stays, because `_main` is the entry point only
///   of a program without one (see `state::thread_state`).
pub fn slice(p: &Program, root: &str) -> Option<Program> {
    p.function(root).filter(|f| f.body.is_some())?;
    let live = reachable(p, [root.to_string()]);
    let mut s = p.clone();
    s.functions.retain(|f| live.contains(&f.name));
    s.globals.retain(|g| live.contains(&g.var.name));
    for f in &mut s.functions {
        if f.name == root {
            f.storage = Storage::None;
        }
    }

    // The part of the program that can run: everything when it is a
    // library, what `main` reaches when it is a program.
    let has_main = p.function("main").is_some_and(|f| f.body.is_some());
    let mut world = p.clone();
    if has_main {
        let runs = reachable(p, ["main".to_string()]);
        world.functions.retain(|f| runs.contains(&f.name));
    }
    let changed_anywhere = state::mutable_globals(&world);
    let changed_inside = state::mutable_globals(&s);
    for g in &mut s.globals {
        let name = &g.var.name;
        if !g.system && changed_anywhere.contains(name) && !changed_inside.contains(name) {
            g.var.init = None;
            g.var.storage = Storage::Extern;
            g.defined = false;
        }
    }
    if root == "_main" && has_main {
        if let Some(main) = p.function("main") {
            s.functions.push(Function {
                body: None,
                ..main.clone()
            });
        }
    }
    prune_types(&mut s);
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l() -> Loc {
        Loc::default()
    }
    fn reference(name: &str, kind: RefKind) -> Expr {
        Expr::new(
            ExprKind::Ref {
                name: name.into(),
                kind,
            },
            QType::int(),
            l(),
        )
    }
    fn call(name: &str) -> Stmt {
        Stmt::new(
            StmtKind::Expr(Expr::new(
                ExprKind::Call(Box::new(reference(name, RefKind::Func)), vec![]),
                QType::int(),
                l(),
            )),
            l(),
        )
    }
    fn local(name: &str, ty: QType) -> Stmt {
        Stmt::new(
            StmtKind::Decl(vec![VarDecl {
                name: name.into(),
                ty,
                init: None,
                storage: Storage::None,
                loc: l(),
            }]),
            l(),
        )
    }
    fn func(name: &str, storage: Storage, body: Option<Vec<Stmt>>) -> Function {
        Function {
            name: name.into(),
            ret: QType::int(),
            params: vec![],
            variadic: false,
            body: body.map(|b| Stmt::new(StmtKind::Compound(b), l())),
            storage,
            inline: false,
            loc: l(),
            system: false,
        }
    }
    fn global(name: &str, init: Option<Expr>) -> Global {
        Global {
            var: VarDecl {
                name: name.into(),
                ty: QType::int(),
                init,
                storage: Storage::None,
                loc: l(),
            },
            defined: true,
            system: false,
        }
    }
    fn record(tag: &str, fields: Vec<(&str, QType)>) -> TypeDecl {
        TypeDecl::Record(Record {
            tag: tag.into(),
            union: false,
            fields: Some(
                fields
                    .into_iter()
                    .map(|(n, ty)| Field {
                        name: n.into(),
                        ty,
                        bits: None,
                        loc: l(),
                    })
                    .collect(),
            ),
            loc: l(),
        })
    }
    fn typedef(name: &str, ty: QType) -> TypeDecl {
        TypeDecl::Typedef(Typedef {
            name: name.into(),
            ty,
            loc: l(),
        })
    }
    fn rec(tag: &str) -> QType {
        QType::new(Type::Record {
            union: false,
            tag: tag.into(),
        })
    }

    fn sample() -> Program {
        // Types: `pair` holds an `inner`; `pair_t` names `pair`; `lonely`
        // and `word` are used by nothing `leaf` reaches; `colour` only
        // through its constant RED.
        let types = vec![
            record("inner", vec![("v", QType::int())]),
            record(
                "pair",
                vec![("a", rec("inner")), ("n", QType::named("len"))],
            ),
            typedef("len", QType::int()),
            typedef("pair_t", rec("pair")),
            record("lonely", vec![("x", QType::int())]),
            typedef("word", QType::int()),
            TypeDecl::Enum(EnumDef {
                tag: "colour".into(),
                constants: vec![("RED".into(), 0), ("BLUE".into(), 1)],
                loc: l(),
            }),
        ];
        let globals = vec![
            global("table", Some(reference("seed", RefKind::Global))),
            global("seed", None),
            global("unused", None),
        ];
        let functions = vec![
            func(
                "main",
                Storage::None,
                Some(vec![call("mid"), call("other")]),
            ),
            func(
                "mid",
                Storage::Static,
                Some(vec![call("leaf"), call("puts")]),
            ),
            func(
                "leaf",
                Storage::Static,
                Some(vec![
                    local("p", rec("pair").ptr_to()),
                    Stmt::new(
                        StmtKind::Return(Some(reference("table", RefKind::Global))),
                        l(),
                    ),
                    Stmt::new(StmtKind::Expr(reference("RED", RefKind::EnumConst)), l()),
                ]),
            ),
            func(
                "other",
                Storage::None,
                Some(vec![local("w", QType::named("word"))]),
            ),
            func("puts", Storage::None, None),
        ];
        Program {
            types,
            globals,
            functions,
            ..Program::default()
        }
    }

    fn names(s: &Program) -> (Vec<&str>, Vec<&str>, Vec<String>) {
        (
            s.functions.iter().map(|f| f.name.as_str()).collect(),
            s.globals.iter().map(|g| g.var.name.as_str()).collect(),
            s.types
                .iter()
                .map(|t| match t {
                    TypeDecl::Record(r) => format!("struct {}", r.tag),
                    TypeDecl::Enum(e) => format!("enum {}", e.tag),
                    TypeDecl::Typedef(t) => format!("typedef {}", t.name),
                })
                .collect(),
        )
    }

    #[test]
    fn a_slice_keeps_what_its_root_reaches_and_nothing_else() {
        let p = sample();
        let s = slice(&p, "mid").unwrap();
        let (functions, globals, types) = names(&s);
        // `puts` is a declaration the slice still calls.
        assert_eq!(functions, ["mid", "leaf", "puts"]);
        // `seed` only through the initializer of `table`.
        assert_eq!(globals, ["table", "seed"]);
        // `inner` and `len` through the fields of `pair`; `pair_t` because
        // it names a kept struct; `colour` through its constant.
        assert_eq!(
            types,
            [
                "struct inner",
                "struct pair",
                "typedef len",
                "typedef pair_t",
                "enum colour"
            ]
        );
        // The root is the entry of the slice; its callees stay as they were.
        assert_eq!(s.function("mid").unwrap().storage, Storage::None);
        assert_eq!(s.function("leaf").unwrap().storage, Storage::Static);
    }

    #[test]
    fn the_slice_of_the_entry_is_the_reachable_program() {
        let p = sample();
        let s = slice(&p, "main").unwrap();
        let (functions, globals, types) = names(&s);
        assert_eq!(functions, ["main", "mid", "leaf", "other", "puts"]);
        assert_eq!(globals, ["table", "seed"]);
        assert!(types.contains(&"typedef word".to_string()));
        assert!(!types.contains(&"struct lonely".to_string()));
    }

    #[test]
    fn a_global_changed_outside_the_slice_is_not_its_constant() {
        let zero = || Some(Expr::int(0, QType::int(), l()));
        let write = |g: &str| {
            Stmt::new(
                StmtKind::Expr(Expr::new(
                    ExprKind::Unary(UnOp::PostInc, Box::new(reference(g, RefKind::Global))),
                    QType::int(),
                    l(),
                )),
                l(),
            )
        };
        let read = |g: &str| Stmt::new(StmtKind::Return(Some(reference(g, RefKind::Global))), l());
        let p = Program {
            globals: vec![global("counter", zero()), global("fixed", zero())],
            functions: vec![
                func("main", Storage::None, Some(vec![call("bump"), call("get")])),
                func("bump", Storage::None, Some(vec![write("counter")])),
                func(
                    "get",
                    Storage::None,
                    Some(vec![read("counter"), read("fixed")]),
                ),
                func("dead", Storage::None, Some(vec![write("fixed")])),
            ],
            ..Program::default()
        };
        // `get` only reads, but `bump` runs too: `counter` comes from
        // outside the slice. Nothing that `main` reaches writes `fixed`.
        let s = slice(&p, "get").unwrap();
        let counter = s.global("counter").unwrap();
        assert!(!counter.defined && counter.var.init.is_none());
        assert_eq!(counter.var.storage, Storage::Extern);
        let fixed = s.global("fixed").unwrap();
        assert!(fixed.defined && fixed.var.init.is_some());
        // The slice that holds the writer keeps the definition (and the
        // checker reports the write).
        assert!(
            slice(&p, "bump")
                .unwrap()
                .global("counter")
                .unwrap()
                .defined
        );
        // In a library every function can run, `dead` included.
        let mut library = p.clone();
        library.functions.retain(|f| f.name != "main");
        assert!(
            !slice(&library, "get")
                .unwrap()
                .global("fixed")
                .unwrap()
                .defined
        );
    }

    #[test]
    fn cutting_out_underscore_main_keeps_the_declaration_of_main() {
        let p = Program {
            functions: vec![
                func(
                    "main",
                    Storage::None,
                    Some(vec![call("_main"), call("_main")]),
                ),
                func("_main", Storage::None, Some(vec![])),
            ],
            ..Program::default()
        };
        let s = slice(&p, "_main").unwrap();
        let (functions, _, _) = names(&s);
        assert_eq!(functions, ["_main", "main"]);
        assert!(s.function("main").unwrap().body.is_none());
        // Without a `main` in the program there is nothing to declare.
        let mut alone = p.clone();
        alone.functions.remove(0);
        assert_eq!(names(&slice(&alone, "_main").unwrap()).0, ["_main"]);
    }

    #[test]
    fn only_defined_functions_have_a_slice() {
        let p = sample();
        assert!(slice(&p, "puts").is_none());
        assert!(slice(&p, "nowhere").is_none());
    }
}
