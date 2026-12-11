//! Links imported translation units into one whole-program IR.
//!
//! Resolution rules (design.md FE-3..FE-6):
//! - a definition that several units see at the same source position (a
//!   header) is one entity;
//! - `static` functions and globals whose name is also defined elsewhere are
//!   renamed `name__<unit stem>` and every reference in that unit follows;
//! - two different external definitions of one name are reported;
//! - type declarations are kept once, in first-seen order.

use crate::import::Tu;
use charybdis_ir::*;
use std::collections::{BTreeMap, BTreeSet};

fn stem(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    base.split('.')
        .next()
        .unwrap_or(base)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn loc_key(l: &Loc) -> (String, u32, u32) {
    (l.file.to_string(), l.line, l.col)
}

fn rename_refs(e: &mut Expr, map: &BTreeMap<String, String>) {
    e.walk_mut(&mut |x| {
        if let ExprKind::Ref {
            name,
            kind: RefKind::Func | RefKind::Global,
        } = &mut x.kind
        {
            if let Some(n) = map.get(name) {
                *name = n.clone();
            }
        }
    });
}

fn referenced(e: &Expr, out: &mut BTreeSet<String>) {
    e.walk(&mut |x| {
        if let ExprKind::Ref {
            name,
            kind: RefKind::Func | RefKind::Global,
        } = &x.kind
        {
            out.insert(name.clone());
        }
    });
}

/// Links `tus` (in the given, deterministic order) into a program.
pub fn link(name: &str, mut tus: Vec<Tu>) -> (Program, Vec<Diagnostic>) {
    let mut diags = Vec::new();
    let mut p = Program {
        name: name.to_string(),
        tus: tus.iter().map(|t| t.path.clone()).collect(),
        ..Program::default()
    };

    // Which names are defined at more than one distinct source position?
    let mut def_sites: BTreeMap<String, BTreeSet<(String, u32, u32)>> = BTreeMap::new();
    for tu in &tus {
        for f in tu.functions.iter().filter(|f| f.body.is_some()) {
            def_sites
                .entry(f.name.clone())
                .or_default()
                .insert(loc_key(&f.loc));
        }
        for g in tu.globals.iter().filter(|g| !g.system && g.defined) {
            def_sites
                .entry(g.var.name.clone())
                .or_default()
                .insert(loc_key(&g.var.loc));
        }
    }
    let clashing = |n: &str| def_sites.get(n).is_some_and(|s| s.len() > 1);

    // Per-unit renames of clashing statics.
    for tu in &mut tus {
        let st = stem(&tu.path);
        let mut map = BTreeMap::new();
        for f in tu.functions.iter().filter(|f| f.body.is_some()) {
            if f.storage == Storage::Static && clashing(&f.name) {
                map.insert(f.name.clone(), format!("{}__{st}", f.name));
            }
        }
        for g in tu.globals.iter().filter(|g| !g.system && g.defined) {
            if g.var.storage == Storage::Static && clashing(&g.var.name) {
                map.insert(g.var.name.clone(), format!("{}__{st}", g.var.name));
            }
        }
        if map.is_empty() {
            continue;
        }
        for f in &mut tu.functions {
            if f.storage == Storage::Static {
                if let Some(n) = map.get(&f.name) {
                    f.name = n.clone();
                }
            }
            if let Some(b) = &mut f.body {
                b.walk_mut(&mut |s| s.for_each_expr_mut(|e| rename_refs(e, &map)));
            }
        }
        for g in &mut tu.globals {
            if g.var.storage == Storage::Static {
                if let Some(n) = map.get(&g.var.name) {
                    g.var.name = n.clone();
                }
            }
            if let Some(i) = &mut g.var.init {
                rename_refs(i, &map);
            }
        }
    }

    // Types and typedef table.
    let mut seen_fwd = BTreeSet::new();
    let mut seen_def: BTreeMap<String, TypeDecl> = BTreeMap::new();
    for tu in &tus {
        for (n, t) in &tu.typedefs {
            p.typedefs.entry(n.clone()).or_insert_with(|| t.clone());
        }
        for t in &tu.types {
            let (key, l) = match t {
                TypeDecl::Record(r) if r.fields.is_none() => {
                    if seen_fwd.insert(r.tag.clone())
                        && !seen_def.contains_key(&format!("r:{}", r.tag))
                    {
                        p.types.push(t.clone());
                    }
                    continue;
                }
                TypeDecl::Record(r) => (format!("r:{}", r.tag), &r.loc),
                TypeDecl::Enum(e) => (format!("e:{}", e.tag), &e.loc),
                TypeDecl::Typedef(td) => (format!("t:{}", td.name), &td.loc),
            };
            match seen_def.get(&key) {
                None => {
                    seen_def.insert(key, t.clone());
                    p.types.push(t.clone());
                }
                Some(prev) => {
                    if !same_type_decl(prev, t) {
                        diags.push(Diagnostic::new(
                            "R-ODR",
                            l,
                            format!(
                                "conflicting definitions of `{}` in different translation units",
                                &key[2..]
                            ),
                        ));
                    }
                }
            }
        }
    }

    // Functions.
    let mut fn_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut decls: BTreeMap<String, Function> = BTreeMap::new();
    for tu in &mut tus {
        for f in std::mem::take(&mut tu.functions) {
            if f.body.is_none() {
                decls.entry(f.name.clone()).or_insert(f);
                continue;
            }
            match fn_index.get(&f.name) {
                None => {
                    fn_index.insert(f.name.clone(), p.functions.len());
                    p.functions.push(f);
                }
                Some(&i) => {
                    if loc_key(&p.functions[i].loc) != loc_key(&f.loc) {
                        diags.push(Diagnostic::new(
                            "R-DUPDEF",
                            &f.loc,
                            format!("`{}` is also defined at {}", f.name, p.functions[i].loc),
                        ));
                    }
                }
            }
        }
    }

    // Globals: one entry per name; a definition beats a declaration and an
    // initialized definition beats a tentative one.
    let mut g_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut sys_globals: BTreeMap<String, Global> = BTreeMap::new();
    for tu in &mut tus {
        for g in std::mem::take(&mut tu.globals) {
            if g.system {
                sys_globals.entry(g.var.name.clone()).or_insert(g);
                continue;
            }
            match g_index.get(&g.var.name) {
                None => {
                    g_index.insert(g.var.name.clone(), p.globals.len());
                    p.globals.push(g);
                }
                Some(&i) => {
                    let old = &mut p.globals[i];
                    if old.var.init.is_some()
                        && g.var.init.is_some()
                        && loc_key(&old.var.loc) != loc_key(&g.var.loc)
                    {
                        diags.push(Diagnostic::new(
                            "R-DUPDEF",
                            &g.var.loc,
                            format!("`{}` is also defined at {}", g.var.name, old.var.loc),
                        ));
                    } else if (g.defined && !old.defined)
                        || (g.var.init.is_some() && old.var.init.is_none())
                    {
                        *old = g;
                    }
                }
            }
        }
    }
    for g in &mut p.globals {
        // After linking, a defined global no longer needs `extern`.
        if g.defined && g.var.storage == Storage::Extern {
            g.var.storage = Storage::None;
        }
        if !g.defined {
            g.var.storage = Storage::Extern;
        }
    }

    // Declarations of everything the program references but does not define.
    let mut refs = BTreeSet::new();
    for f in &p.functions {
        if let Some(b) = &f.body {
            b.walk_exprs(&mut |e| {
                if let ExprKind::Ref {
                    name,
                    kind: RefKind::Func | RefKind::Global,
                } = &e.kind
                {
                    refs.insert(name.clone());
                }
            });
        }
    }
    for g in &p.globals {
        if let Some(i) = &g.var.init {
            referenced(i, &mut refs);
        }
    }
    for n in &refs {
        if !fn_index.contains_key(n) {
            if let Some(d) = decls.remove(n) {
                p.functions.push(d);
            }
        }
        if !g_index.contains_key(n) {
            if let Some(g) = sys_globals.remove(n) {
                p.globals.push(g);
            }
        }
    }
    (p, diags)
}

fn same_type_decl(a: &TypeDecl, b: &TypeDecl) -> bool {
    match (a, b) {
        (TypeDecl::Record(x), TypeDecl::Record(y)) => {
            x.union == y.union
                && match (&x.fields, &y.fields) {
                    (Some(f), Some(g)) => {
                        f.len() == g.len()
                            && f.iter()
                                .zip(g)
                                .all(|(a, b)| a.name == b.name && a.ty == b.ty && a.bits == b.bits)
                    }
                    _ => true,
                }
        }
        (TypeDecl::Enum(x), TypeDecl::Enum(y)) => x.constants == y.constants,
        (TypeDecl::Typedef(x), TypeDecl::Typedef(y)) => x.ty == y.ty,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(file: &str, line: u32) -> Loc {
        Loc::new(file, line, 1)
    }

    fn call(name: &str) -> Stmt {
        let f = Expr::new(
            ExprKind::Ref {
                name: name.into(),
                kind: RefKind::Func,
            },
            QType::int(),
            Loc::default(),
        );
        Stmt::new(
            StmtKind::Compound(vec![Stmt::new(
                StmtKind::Expr(Expr::new(
                    ExprKind::Call(Box::new(f), vec![]),
                    QType::int(),
                    Loc::default(),
                )),
                Loc::default(),
            )]),
            Loc::default(),
        )
    }

    fn func(name: &str, storage: Storage, loc: Loc, tu: usize, body: Option<Stmt>) -> Function {
        Function {
            name: name.into(),
            ret: QType::int(),
            params: vec![],
            variadic: false,
            body,
            storage,
            inline: false,
            loc,
            tu,
            system: false,
        }
    }

    fn tu(path: &str, functions: Vec<Function>) -> Tu {
        Tu {
            path: path.into(),
            functions,
            ..Tu::default()
        }
    }

    #[test]
    fn clashing_statics_are_renamed_with_their_references() {
        let a = tu(
            "/p/a.c",
            vec![
                func(
                    "helper",
                    Storage::Static,
                    l("/p/a.c", 1),
                    0,
                    Some(call("puts")),
                ),
                func("fa", Storage::None, l("/p/a.c", 2), 0, Some(call("helper"))),
            ],
        );
        let b = tu(
            "/p/b.c",
            vec![
                func(
                    "helper",
                    Storage::Static,
                    l("/p/b.c", 1),
                    1,
                    Some(call("puts")),
                ),
                func("fb", Storage::None, l("/p/b.c", 2), 1, Some(call("helper"))),
            ],
        );
        let (p, d) = link("p", vec![a, b]);
        assert!(d.is_empty());
        let names: Vec<&str> = p.functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["helper__a", "fa", "helper__b", "fb"]);
        let c = print::stmt(p.function("fb").unwrap().body.as_ref().unwrap(), 0);
        assert!(c.contains("helper__b()"), "{c}");
    }

    #[test]
    fn header_definitions_seen_by_two_units_are_one_entity() {
        let mk = |t| {
            func(
                "inl",
                Storage::Static,
                l("/p/h.h", 3),
                t,
                Some(call("puts")),
            )
        };
        let (p, d) = link(
            "p",
            vec![tu("/p/a.c", vec![mk(0)]), tu("/p/b.c", vec![mk(1)])],
        );
        assert!(d.is_empty());
        assert_eq!(p.functions.len(), 1);
        assert_eq!(p.functions[0].name, "inl");
    }

    #[test]
    fn duplicate_external_definitions_are_reported() {
        let a = tu(
            "/p/a.c",
            vec![func("f", Storage::None, l("/p/a.c", 1), 0, Some(call("g")))],
        );
        let b = tu(
            "/p/b.c",
            vec![func("f", Storage::None, l("/p/b.c", 1), 1, Some(call("g")))],
        );
        let (_, d) = link("p", vec![a, b]);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].rule, "R-DUPDEF");
    }

    #[test]
    fn referenced_declarations_are_kept_and_unreferenced_dropped() {
        let mut ext = func("puts", Storage::None, l("/usr/stdio.h", 1), 0, None);
        ext.system = true;
        let unused = func("unused", Storage::None, l("/usr/stdio.h", 2), 0, None);
        let a = tu(
            "/p/a.c",
            vec![
                ext,
                unused,
                func("main", Storage::None, l("/p/a.c", 1), 0, Some(call("puts"))),
            ],
        );
        let (p, _) = link("p", vec![a]);
        assert!(p.function("puts").is_some_and(|f| f.system));
        assert!(p.function("unused").is_none());
    }

    #[test]
    fn types_are_deduplicated_and_conflicts_reported() {
        let rec = |ty: QType| {
            TypeDecl::Record(Record {
                tag: "s".into(),
                union: false,
                fields: Some(vec![Field {
                    name: "x".into(),
                    ty,
                    bits: None,
                    loc: Loc::default(),
                }]),
                loc: Loc::default(),
            })
        };
        let mut a = tu("/p/a.c", vec![]);
        a.types = vec![rec(QType::int())];
        let mut b = tu("/p/b.c", vec![]);
        b.types = vec![rec(QType::int())];
        let mut c = tu("/p/c.c", vec![]);
        c.types = vec![rec(QType::named("long_t"))];
        let (p, d) = link("p", vec![a, b, c]);
        assert_eq!(p.types.len(), 1);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].rule, "R-ODR");
    }

    #[test]
    fn tentative_and_extern_globals_merge_into_the_definition() {
        let g = |init: Option<u128>, storage, defined, tu| Global {
            var: VarDecl {
                name: "x".into(),
                ty: QType::int(),
                init: init.map(|v| Expr::int(v, QType::int(), Loc::default())),
                storage,
                loc: l("/p/h.h", 1),
            },
            defined,
            tu,
            system: false,
        };
        let mut a = tu("/p/a.c", vec![]);
        a.globals = vec![g(None, Storage::Extern, false, 0)];
        let mut b = tu("/p/b.c", vec![]);
        b.globals = vec![g(Some(3), Storage::None, true, 1)];
        let (p, d) = link("p", vec![a, b]);
        assert!(d.is_empty());
        assert_eq!(p.globals.len(), 1);
        assert!(p.globals[0].defined && p.globals[0].var.init.is_some());
        assert_eq!(p.globals[0].var.storage, Storage::None);
    }
}
