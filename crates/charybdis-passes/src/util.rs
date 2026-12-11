//! Shared machinery for the rewrite passes.

use charybdis_ir::*;
use std::collections::BTreeSet;

/// Replaces every statement by the list `f` returns for it, bottom-up.
///
/// Lists are spliced into the enclosing block; where C allows only one
/// statement (a loop body, a branch, a labelled statement) a longer list is
/// wrapped in a new block. `for` init statements are left to the caller.
pub fn rewrite_stmts(s: &mut Stmt, f: &mut dyn FnMut(Stmt) -> Vec<Stmt>) {
    fn one(slot: &mut Stmt, f: &mut dyn FnMut(Stmt) -> Vec<Stmt>) {
        rewrite_stmts(slot, f);
        let loc = slot.loc.clone();
        let taken = std::mem::replace(slot, Stmt::new(StmtKind::Null, loc.clone()));
        let mut out = f(taken);
        *slot = if out.len() == 1 {
            out.pop().unwrap()
        } else {
            Stmt::new(StmtKind::Compound(out), loc)
        };
    }
    match &mut s.kind {
        StmtKind::Compound(ss) => {
            let old = std::mem::take(ss);
            for mut c in old {
                rewrite_stmts(&mut c, f);
                ss.extend(f(c));
            }
        }
        StmtKind::If { then, els, .. } => {
            one(then, f);
            if let Some(e) = els {
                one(e, f);
            }
        }
        StmtKind::While { body, .. }
        | StmtKind::DoWhile { body, .. }
        | StmtKind::For { body, .. }
        | StmtKind::Switch { body, .. }
        | StmtKind::Case { body, .. }
        | StmtKind::Default(body)
        | StmtKind::Label(_, body) => one(body, f),
        _ => {}
    }
}

/// Every identifier a function mentions: parameters, locals, references.
pub fn names_in(f: &Function) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = f.params.iter().map(|p| p.name.clone()).collect();
    if let Some(b) = &f.body {
        b.walk(&mut |s| {
            if let StmtKind::Decl(ds) = &s.kind {
                out.extend(ds.iter().map(|d| d.name.clone()));
            }
        });
        b.walk_exprs(&mut |e| {
            if let ExprKind::Ref { name, .. } = &e.kind {
                out.insert(name.clone());
            }
        });
    }
    out
}

/// Hands out names that do not clash with anything in a function.
pub struct Fresh {
    used: BTreeSet<String>,
    next: u32,
}

impl Fresh {
    /// Names fresh with respect to `f`.
    pub fn new(f: &Function) -> Self {
        Fresh {
            used: names_in(f),
            next: 0,
        }
    }
    /// A new name starting with `prefix`.
    pub fn name(&mut self, prefix: &str) -> String {
        loop {
            self.next += 1;
            let n = format!("{prefix}{}", self.next);
            if self.used.insert(n.clone()) {
                return n;
            }
        }
    }
}

/// `name` as a local variable reference of type `ty`.
pub fn local(name: &str, ty: &QType, loc: &Loc) -> Expr {
    Expr::new(
        ExprKind::Ref {
            name: name.to_string(),
            kind: RefKind::Local,
        },
        ty.clone(),
        loc.clone(),
    )
}

/// `ty name = init;`
pub fn decl(name: &str, ty: &QType, init: Option<Expr>, loc: &Loc) -> Stmt {
    Stmt::new(
        StmtKind::Decl(vec![VarDecl {
            name: name.to_string(),
            ty: ty.clone(),
            init,
            storage: Storage::None,
            loc: loc.clone(),
        }]),
        loc.clone(),
    )
}

/// `lhs = rhs;`
pub fn assign(lhs: Expr, rhs: Expr) -> Stmt {
    let loc = lhs.loc.clone();
    let ty = lhs.ty.clone();
    Stmt::new(
        StmtKind::Expr(Expr::new(
            ExprKind::Assign {
                op: None,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            },
            ty,
            loc.clone(),
        )),
        loc,
    )
}

/// The type to declare a temporary holding a value of type `t`: arrays
/// decay to pointers and top-level `const` is dropped.
pub fn value_type(p: &Program, t: &QType) -> QType {
    match p.resolve(t).ty {
        Type::Array(elem, _) => (*elem).ptr_to(),
        _ => t.unqualified(),
    }
}

/// The names of every project typedef, function, global and enum constant:
/// the ordinary identifiers a new file-scope name must avoid.
pub fn ordinary_names(p: &Program) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for t in &p.types {
        match t {
            TypeDecl::Typedef(td) => {
                out.insert(td.name.clone());
            }
            TypeDecl::Enum(e) => out.extend(e.constants.iter().map(|(n, _)| n.clone())),
            TypeDecl::Record(_) => {}
        }
    }
    out.extend(p.functions.iter().map(|f| f.name.clone()));
    out.extend(p.globals.iter().map(|g| g.var.name.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn null() -> Stmt {
        Stmt::new(StmtKind::Null, Loc::default())
    }

    #[test]
    fn lists_are_spliced_into_blocks_and_wrapped_elsewhere() {
        let brk = Stmt::new(StmtKind::Break, Loc::default());
        let lp = Stmt::new(
            StmtKind::While {
                cond: Expr::int(1, QType::int(), Loc::default()),
                body: Box::new(brk),
            },
            Loc::default(),
        );
        let mut root = Stmt::new(StmtKind::Compound(vec![null(), lp]), Loc::default());
        // Duplicate every `break` and delete every null statement.
        rewrite_stmts(&mut root, &mut |s| match s.kind {
            StmtKind::Break => vec![s.clone(), s],
            StmtKind::Null => vec![],
            _ => vec![s],
        });
        assert_eq!(
            print::stmt(&root, 0),
            "{\n  while (1) {\n    break;\n    break;\n  }\n}\n"
        );
    }

    #[test]
    fn fresh_names_avoid_existing_identifiers() {
        let f = Function {
            name: "f".into(),
            ret: QType::int(),
            params: vec![Param {
                name: "t1".into(),
                ty: QType::int(),
            }],
            variadic: false,
            body: Some(Stmt::new(
                StmtKind::Compound(vec![decl("t2", &QType::int(), None, &Loc::default())]),
                Loc::default(),
            )),
            storage: Storage::None,
            inline: false,
            loc: Loc::default(),
            tu: 0,
            system: false,
        };
        let mut fr = Fresh::new(&f);
        assert_eq!(fr.name("t"), "t3");
        assert_eq!(fr.name("t"), "t4");
    }
}
