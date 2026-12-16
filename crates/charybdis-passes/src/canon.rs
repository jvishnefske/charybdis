//! RW-1 type canonicalization (rules R-TAG-TYPEDEF, R-ENUM-ARITH,
//! R-ENUM-VALUE).
//!
//! - Every struct gets a typedef that precedes its definition, and every
//!   reference by tag becomes a reference by that name.
//! - An enum that is only ever used as itself keeps its definition, followed
//!   by its typedef.
//! - An enum that is used as a number (or has negative constants) is lowered:
//!   its type becomes a typedef of the integer type clang gives it and its
//!   constants become integer literals. This is what the C compiler does
//!   with it anyway, so behaviour is unchanged.

use crate::enums;
use crate::util::ordinary_names;
use charybdis_ir::*;
use std::collections::{BTreeMap, BTreeSet};

fn map_type(t: &mut QType, f: &dyn Fn(&Type) -> Option<Type>) {
    if let Some(n) = f(&t.ty) {
        t.ty = n;
        return;
    }
    match &mut t.ty {
        Type::Pointer(p) | Type::Array(p, _) => map_type(p, f),
        Type::Func { ret, params, .. } => {
            map_type(ret, f);
            params.iter_mut().for_each(|p| map_type(p, f));
        }
        _ => {}
    }
}

/// Runs the pass.
pub fn run(p: &mut Program) {
    // Canonical name per tag: the first typedef that names the tag directly,
    // otherwise the tag itself (or `tag_t` when the tag is taken).
    let mut canon: BTreeMap<String, String> = BTreeMap::new();
    for t in &p.types {
        if let TypeDecl::Typedef(td) = t {
            if let Type::Record { union: false, tag } | Type::Enum(tag) = &td.ty.ty {
                canon.entry(tag.clone()).or_insert_with(|| td.name.clone());
            }
        }
    }
    let mut taken = ordinary_names(p);
    for t in &p.types {
        let tag = match t {
            TypeDecl::Record(r) if !r.union => &r.tag,
            TypeDecl::Enum(e) => &e.tag,
            _ => continue,
        };
        if !canon.contains_key(tag) {
            let mut name = tag.clone();
            while !taken.insert(name.clone()) {
                name.push_str("_t");
            }
            canon.insert(tag.clone(), name);
        }
    }

    // Which enums are lowered to integers, and to which type.
    let irregular = enums::irregular_uses(p);
    let mut lowered: BTreeMap<String, QType> = BTreeMap::new();
    let mut constants: BTreeMap<String, i128> = BTreeMap::new();
    for t in &p.types {
        if let TypeDecl::Enum(e) = t {
            let neg = e.constants.iter().any(|(_, v)| *v < 0);
            if neg || irregular.contains_key(&e.tag) {
                lowered.insert(
                    e.tag.clone(),
                    QType::new(Type::Int {
                        signed: neg,
                        rank: IntRank::Int,
                    }),
                );
                constants.extend(e.constants.iter().cloned());
            }
        }
    }

    // Rebuild the declaration list.
    let mut out: Vec<TypeDecl> = Vec::new();
    let mut done: BTreeSet<String> = BTreeSet::new();
    let mut self_types: BTreeMap<String, QType> = BTreeMap::new();
    let mut emitted_typedefs: Vec<(usize, QType)> = Vec::new();
    let mut typedef_for = |out: &mut Vec<TypeDecl>, tag: &str, ty: QType, loc: &Loc| {
        if done.insert(tag.to_string()) {
            let name = canon[tag].clone();
            self_types.insert(name.clone(), ty.clone());
            emitted_typedefs.push((out.len(), ty.clone()));
            out.push(TypeDecl::Typedef(Typedef {
                name,
                ty,
                loc: loc.clone(),
            }));
        }
    };
    for t in std::mem::take(&mut p.types) {
        match t {
            TypeDecl::Record(r) if !r.union => {
                let ty = QType::new(Type::Record {
                    union: false,
                    tag: r.tag.clone(),
                });
                typedef_for(&mut out, &r.tag, ty, &r.loc);
                if r.fields.is_some() {
                    out.push(TypeDecl::Record(r));
                }
            }
            TypeDecl::Enum(e) => match lowered.get(&e.tag) {
                Some(under) => typedef_for(&mut out, &e.tag, under.clone(), &e.loc),
                None => {
                    let ty = QType::new(Type::Enum(e.tag.clone()));
                    let (tag, loc) = (e.tag.clone(), e.loc.clone());
                    out.push(TypeDecl::Enum(e));
                    typedef_for(&mut out, &tag, ty, &loc);
                }
            },
            TypeDecl::Typedef(td) => match &td.ty.ty {
                Type::Record { union: false, tag } if canon.get(tag) == Some(&td.name) => {
                    let ty = td.ty.clone();
                    typedef_for(&mut out, &tag.clone(), ty, &td.loc);
                }
                // The enum's own typedef is emitted right after the enum.
                Type::Enum(tag) if canon.get(tag) == Some(&td.name) => {}
                _ => out.push(TypeDecl::Typedef(td)),
            },
            other => out.push(other),
        }
    }
    p.types = out;

    // References by tag become references by name.
    let by_name = |t: &Type| match t {
        Type::Record { union: false, tag } | Type::Enum(tag) => {
            canon.get(tag).map(|n| Type::Named(n.clone()))
        }
        _ => None,
    };
    p.for_each_type_mut(&mut |t| map_type(t, &by_name));
    // Restore the canonical typedefs that `typedef_for` emitted; `by_name`
    // rewrote their target tag into a self-reference.
    for (idx, ty) in emitted_typedefs {
        if let TypeDecl::Typedef(td) = &mut p.types[idx] {
            td.ty = ty;
        }
    }

    // Keep the resolution table in step.
    let lower = |t: &Type| match t {
        Type::Enum(tag) => lowered.get(tag).map(|u| u.ty.clone()),
        _ => None,
    };
    for ty in p.typedefs.values_mut() {
        map_type(ty, &lower);
    }
    for (name, ty) in self_types {
        p.typedefs.insert(name, ty);
    }

    // Constants of lowered enums become literals.
    let literal = |e: &mut Expr| {
        if let ExprKind::Ref {
            name,
            kind: RefKind::EnumConst,
        } = &e.kind
        {
            if let Some(v) = constants.get(name) {
                let lit = Expr::int(v.unsigned_abs(), QType::int(), e.loc.clone());
                e.kind = if *v < 0 {
                    ExprKind::Unary(UnOp::Neg, Box::new(lit))
                } else {
                    lit.kind
                };
                e.ty = QType::int();
            }
        }
    };
    for g in &mut p.globals {
        if let Some(i) = &mut g.var.init {
            i.walk_mut(&mut |e| literal(e));
        }
    }
    for f in &mut p.functions {
        if let Some(b) = &mut f.body {
            b.walk_exprs_mut(&mut |e| literal(e));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(tag: &str, fields: Vec<(&str, QType)>) -> TypeDecl {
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
                        loc: Loc::default(),
                    })
                    .collect(),
            ),
            loc: Loc::default(),
        })
    }

    fn st(tag: &str) -> QType {
        QType::new(Type::Record {
            union: false,
            tag: tag.into(),
        })
    }

    fn types_text(p: &Program) -> String {
        let mut q = Program {
            types: p.types.clone(),
            ..Program::default()
        };
        q.name = "t".into();
        print::program(&q)
    }

    #[test]
    fn tagged_struct_gets_a_typedef_before_its_definition() {
        let mut p = Program::default();
        p.types
            .push(rec("node", vec![("next", st("node").ptr_to())]));
        run(&mut p);
        let c = types_text(&p);
        assert!(
            c.contains("typedef struct node node;\nstruct node {\n  node *next;\n};\n"),
            "{c}"
        );
        assert_eq!(p.resolve(&QType::named("node")), st("node"));
    }

    #[test]
    fn existing_typedef_is_reused_and_moved_first() {
        let mut p = Program::default();
        p.types.push(rec("pt_s", vec![("x", QType::int())]));
        p.types.push(TypeDecl::Typedef(Typedef {
            name: "pt".into(),
            ty: st("pt_s"),
            loc: Loc::default(),
        }));
        run(&mut p);
        let c = types_text(&p);
        assert!(c.contains("typedef struct pt_s pt;\nstruct pt_s {"), "{c}");
        assert_eq!(c.matches("typedef").count(), 1);
    }

    #[test]
    fn tag_that_clashes_with_an_identifier_is_suffixed() {
        let mut p = Program::default();
        p.types.push(rec("point", vec![("x", QType::int())]));
        p.globals.push(Global {
            var: VarDecl {
                name: "point".into(),
                ty: st("point"),
                init: None,
                storage: Storage::Static,
                loc: Loc::default(),
            },
            defined: true,
            system: false,
        });
        run(&mut p);
        assert_eq!(p.globals[0].var.ty, QType::named("point_t"));
    }

    #[test]
    fn unused_enum_is_kept_and_negative_enum_is_lowered() {
        let mut p = Program::default();
        p.types.push(TypeDecl::Enum(EnumDef {
            tag: "color".into(),
            constants: vec![("RED".into(), 0), ("GREEN".into(), 5)],
            loc: Loc::default(),
        }));
        p.types.push(TypeDecl::Enum(EnumDef {
            tag: "sign".into(),
            constants: vec![("NEG".into(), -1), ("POS".into(), 1)],
            loc: Loc::default(),
        }));
        p.globals.push(Global {
            var: VarDecl {
                name: "g".into(),
                ty: QType::int(),
                init: Some(Expr::new(
                    ExprKind::Ref {
                        name: "NEG".into(),
                        kind: RefKind::EnumConst,
                    },
                    QType::int(),
                    Loc::default(),
                )),
                storage: Storage::Static,
                loc: Loc::default(),
            },
            defined: true,
            system: false,
        });
        run(&mut p);
        let c = types_text(&p);
        assert!(
            c.contains("enum color { RED = 0, GREEN = 5 };\ntypedef enum color color;\n"),
            "{c}"
        );
        assert!(c.contains("typedef int sign;\n"), "{c}");
        assert_eq!(print::var_decl(&p.globals[0].var), "static int g = -1");
        assert!(p.enum_def("sign").is_none());
    }

    #[test]
    fn self_referential_typedef_does_not_panic_or_clobber_canonical_typedefs() {
        // A typedef that names itself (valid C11 when redeclaring a system
        // typedef, or produced from malformed clang JSON) was not emitted by
        // `canon` and must not be mistaken for a canonical tag typedef.
        let mut p = Program::default();
        p.types.push(TypeDecl::Typedef(Typedef {
            name: "T".into(),
            ty: QType::named("T"),
            loc: Loc::default(),
        }));
        p.types.push(rec("T", vec![("x", QType::int())]));
        run(&mut p);
        let c = types_text(&p);
        assert!(c.contains("typedef T T;\n"), "{c}");
        assert!(c.contains("typedef struct T T_t;\nstruct T {\n"), "{c}");

        // Even when a canonical tag typedef shares a name with an unlinked
        // self-referential typedef, only the canonical typedef is restored.
        let mut q = Program::default();
        q.types.push(TypeDecl::Typedef(Typedef {
            name: "S".into(),
            ty: st("s"),
            loc: Loc::default(),
        }));
        q.types.push(TypeDecl::Typedef(Typedef {
            name: "S".into(),
            ty: QType::named("S"),
            loc: Loc::default(),
        }));
        q.types.push(rec("s", vec![("next", st("s").ptr_to())]));
        run(&mut q);
        let c = types_text(&q);
        assert!(
            c.contains("typedef struct s S;\ntypedef S S;\nstruct s {\n  S *next;\n};\n"),
            "{c}"
        );
    }
}
