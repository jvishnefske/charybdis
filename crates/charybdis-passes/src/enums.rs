//! Which uses of an enumeration does Scylla translate faithfully?
//!
//! Scylla turns a typedef'd enum into a Rust enum and its constants into
//! variants (ClangToAst.ml, `CEnum`, and `find_var` returning `EEnum`).
//! That only type-checks when a constant or enum-typed value meets the same
//! enum: `==`/`!=` against it, initializing or assigning a variable of that
//! type, passing or returning it, or a `switch` over it with constant labels.
//! Any use as a number (arithmetic, array index, mixing with `int`) is
//! irregular.

use charybdis_ir::*;
use std::collections::BTreeMap;

/// Irregular uses per enum tag: where the enum is used as a number.
pub type Irregular = BTreeMap<String, Vec<Loc>>;

struct Scan<'a> {
    p: &'a Program,
    out: Irregular,
}

impl Scan<'_> {
    /// The enum `e` denotes once implicit conversions are peeled, if any.
    fn enum_of(&self, e: &Expr) -> Option<String> {
        let s = e.strip_implicit();
        match &s.kind {
            ExprKind::Ref {
                name,
                kind: RefKind::EnumConst,
            } => self.p.enum_of_constant(name).map(|d| d.tag.clone()),
            _ => self.p.enum_tag(&s.ty),
        }
    }

    /// Visits `e` in a context that expects enum `want` (or a number).
    fn expr(&mut self, e: &Expr, want: Option<&str>) {
        if let Some(tag) = self.enum_of(e) {
            let s = e.strip_implicit();
            if want != Some(tag.as_str()) {
                self.out.entry(tag).or_default().push(e.loc.clone());
            }
            // Still look inside calls, members and so on.
            return self.children(s);
        }
        self.children(e);
    }

    /// A place that is written or addressed: its own enum type is fine.
    fn place(&mut self, e: &Expr) {
        let tag = self.p.enum_tag(&e.ty);
        self.expr(e, tag.as_deref());
    }

    fn children(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Binary(BinOp::Eq | BinOp::Ne, a, b) => {
                let tag = self.enum_of(a).or_else(|| self.enum_of(b));
                self.expr(a, tag.as_deref());
                self.expr(b, tag.as_deref());
            }
            ExprKind::Assign { op: None, lhs, rhs } => {
                let tag = self.p.enum_tag(&lhs.ty);
                self.place(lhs);
                self.expr(rhs, tag.as_deref());
            }
            ExprKind::Call(callee, args) => {
                self.expr(callee, None);
                let ptys: Vec<QType> = match &self.p.resolve(&callee.ty).ty {
                    Type::Func { params, .. } => params.clone(),
                    Type::Pointer(f) => match &self.p.resolve(f).ty {
                        Type::Func { params, .. } => params.clone(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                for (i, a) in args.iter().enumerate() {
                    let tag = ptys.get(i).and_then(|t| self.p.enum_tag(t));
                    self.expr(a, tag.as_deref());
                }
            }
            ExprKind::Cond(c, t, f) => {
                self.expr(c, None);
                let tag = self.p.enum_tag(&e.ty);
                self.expr(t, tag.as_deref());
                self.expr(f, tag.as_deref());
            }
            ExprKind::Member { base, .. } => self.place(base),
            ExprKind::Unary(UnOp::AddrOf | UnOp::Deref, x) => self.place(x),
            ExprKind::Index(b, i) => {
                self.place(b);
                self.expr(i, None);
            }
            ExprKind::InitList(es) => {
                // Element and field types are checked through each element's
                // own type: an enum-typed element initialized from its enum.
                for x in es {
                    let tag = self.p.enum_tag(&x.ty);
                    self.expr(x, tag.as_deref());
                }
            }
            _ => e.for_each_child(|c| self.expr(c, None)),
        }
    }

    fn stmt(&mut self, s: &Stmt, ret: Option<&str>, sw: Option<&str>) {
        match &s.kind {
            StmtKind::Decl(ds) => {
                for d in ds {
                    if let Some(i) = &d.init {
                        let tag = self.p.enum_tag(&d.ty);
                        self.expr(i, tag.as_deref());
                    }
                }
            }
            StmtKind::Return(Some(e)) => self.expr(e, ret),
            StmtKind::Switch { cond, body } => {
                let tag = self.enum_of(cond);
                self.expr(cond, tag.as_deref());
                return self.stmt(body, ret, tag.as_deref());
            }
            StmtKind::Case { value, body } => {
                self.expr(value, sw);
                return self.stmt(body, ret, sw);
            }
            StmtKind::Compound(_) | StmtKind::Default(_) | StmtKind::Label(..) => {
                // Case labels belong to the nearest enclosing switch.
                let mut kids = Vec::new();
                s.for_each_child(|c| kids.push(c));
                for c in kids {
                    self.stmt(c, ret, sw);
                }
                return;
            }
            _ => s.for_each_expr(|e| self.expr(e, None)),
        }
        let mut kids = Vec::new();
        s.for_each_child(|c| kids.push(c));
        for c in kids {
            self.stmt(c, ret, None);
        }
    }
}

/// Finds every use of an enum as a number.
pub fn irregular_uses(p: &Program) -> Irregular {
    let mut s = Scan {
        p,
        out: Irregular::new(),
    };
    for g in &p.globals {
        if let Some(i) = &g.var.init {
            let tag = p.enum_tag(&g.var.ty);
            s.expr(i, tag.as_deref());
        }
    }
    for f in p.defined_functions() {
        let ret = p.enum_tag(&f.ret);
        s.stmt(f.body.as_ref().unwrap(), ret.as_deref(), None);
    }
    s.out
}
