//! Local rewrites that need no control-flow changes.
//!
//! | Pass | Rules | Rewrite |
//! |---|---|---|
//! | RW-2 `literals` | R-CHARLIT, R-UNARY-PLUS | `'a'` becomes `97`; `+e` becomes `e` (the promotion stays as an implicit cast) |
//! | RW-3 `promotions` | R-PROMO | the implicit promotion under unary `-` and `~` is spelled out: `~x` becomes `~(int)x` |
//! | RW-4 `initializers` | R-ZEROINIT, R-UNINIT-AGG, R-STRING (array initializers) | omitted fields and elements become explicit zeros; an uninitialized struct local is zero-initialized (reading it before was undefined); `char s[4] = "abc"` becomes `{ 97, 98, 99, 0 }` |
//! | RW-5 `void_casts` | R-VOID-CAST | `(void)e;` becomes `e;`, or disappears when `e` has no effects |
//! | RW-10 `void_ptr_casts` | C++ compatibility | implicit `void *` → `T *` conversions (e.g. `malloc`/`calloc`) become explicit `(T *)e` |

use crate::util::rewrite_stmts;
use charybdis_ir::*;

fn each_expr(p: &mut Program, f: &mut dyn FnMut(&mut Expr)) {
    for g in &mut p.globals {
        if let Some(i) = &mut g.var.init {
            i.walk_mut(&mut |e| f(e));
        }
    }
    for func in &mut p.functions {
        if let Some(b) = &mut func.body {
            b.walk_exprs_mut(&mut |e| f(e));
        }
    }
}

/// RW-2.
pub fn literals(p: &mut Program) {
    each_expr(p, &mut |e| match &mut e.kind {
        ExprKind::CharLit(c) => e.kind = ExprKind::IntLit(u128::from(*c)),
        ExprKind::Unary(UnOp::Plus, x) => {
            let inner = std::mem::replace(&mut **x, Expr::int(0, QType::int(), Loc::default()));
            *e = inner;
        }
        _ => {}
    });
}

/// RW-3.
pub fn promotions(p: &mut Program) {
    let lookup = lookup_of(p);
    each_expr(p, &mut |e| {
        if let ExprKind::Unary(UnOp::Neg | UnOp::BitNot, x) = &mut e.kind {
            let to = lookup.int_info(&x.ty);
            if let ExprKind::Cast {
                kind: CastKind::Integral,
                implicit,
                expr,
            } = &mut x.kind
            {
                if *implicit && lookup.int_info(&expr.ty) != to {
                    *implicit = false;
                }
            }
        }
    });
}

/// A program that only answers type questions (so the real one can be
/// mutated while it is consulted).
fn lookup_of(p: &Program) -> Program {
    Program {
        types: p.types.clone(),
        typedefs: p.typedefs.clone(),
        ..Program::default()
    }
}

/// The explicit zero of type `t`, or `None` when it cannot be spelled in
/// the subset (pointers: there is no null) or would be huge.
fn zero(lookup: &Program, t: &QType, loc: &Loc) -> Option<Expr> {
    let r = lookup.resolve(t);
    let kind = match &r.ty {
        Type::Bool | Type::Char | Type::Int { .. } | Type::Enum(_) => ExprKind::IntLit(0),
        Type::Float | Type::Double => ExprKind::FloatLit("0.0".into()),
        Type::Array(elem, Some(n)) if *n <= 4096 => {
            let z = zero(lookup, elem, loc)?;
            ExprKind::InitList(vec![z; *n as usize])
        }
        Type::Record { union: false, tag } => {
            let fields = lookup.record(tag)?.fields.as_ref()?;
            let mut es = Vec::new();
            for f in fields {
                es.push(zero(lookup, &f.ty, loc)?);
            }
            ExprKind::InitList(es)
        }
        _ => return None,
    };
    // A literal zero is an `int` that converts implicitly; aggregates keep
    // their own type.
    let ty = match kind {
        ExprKind::IntLit(_) => QType::int(),
        ExprKind::FloatLit(_) => QType::new(Type::Double),
        _ => t.unqualified(),
    };
    Some(Expr::new(kind, ty, loc.clone()))
}

fn string_init(lookup: &Program, var_ty: &QType, init: &mut Expr) {
    let ExprKind::StrLit(bytes) = &init.kind else {
        return;
    };
    let Type::Array(elem, Some(n)) = lookup.resolve(var_ty).ty else {
        return;
    };
    if lookup.int_info(&elem) != Some((8, true)) && lookup.int_info(&elem) != Some((8, false)) {
        return;
    }
    let n = n as usize;
    if bytes.len() > n || n > 4096 {
        return;
    }
    let es = (0..n)
        .map(|i| {
            Expr::int(
                u128::from(bytes.get(i).copied().unwrap_or(0)),
                QType::int(),
                init.loc.clone(),
            )
        })
        .collect();
    init.kind = ExprKind::InitList(es);
}

/// RW-4.
pub fn initializers(p: &mut Program) {
    let lookup = lookup_of(p);
    for g in &mut p.globals {
        if let Some(i) = &mut g.var.init {
            string_init(&lookup, &g.var.ty, i);
        }
    }
    for f in &mut p.functions {
        let Some(b) = &mut f.body else { continue };
        b.walk_mut(&mut |s| {
            if let StmtKind::Decl(ds) = &mut s.kind {
                for d in ds.iter_mut().filter(|d| d.storage == Storage::None) {
                    match &mut d.init {
                        Some(i) => string_init(&lookup, &d.ty, i),
                        None => {
                            if matches!(lookup.resolve(&d.ty).ty, Type::Record { .. }) {
                                d.init = zero(&lookup, &d.ty, &d.loc);
                            }
                        }
                    }
                }
            }
        });
    }
    each_expr(p, &mut |e| {
        if e.kind == ExprKind::ZeroInit {
            if let Some(z) = zero(&lookup, &e.ty, &e.loc) {
                *e = z;
            }
        }
    });
}

/// RW-5.
pub fn void_casts(p: &mut Program) {
    for f in &mut p.functions {
        let Some(b) = &mut f.body else { continue };
        rewrite_stmts(b, &mut |s| match s.kind {
            StmtKind::Expr(Expr {
                kind:
                    ExprKind::Cast {
                        kind: CastKind::ToVoid,
                        expr,
                        ..
                    },
                ..
            }) => {
                if expr.has_side_effects() {
                    vec![Stmt::new(StmtKind::Expr(*expr), s.loc)]
                } else {
                    vec![]
                }
            }
            _ => vec![s],
        });
    }
}

/// RW-10: spell out implicit `void *` to typed-pointer conversions (such as
/// `malloc`/`calloc` returns) so the emitted program is valid C++ as well as
/// valid C. Null pointer constants `(void *)0` are left alone for `R-NULL`.
pub fn void_ptr_casts(p: &mut Program) {
    let lookup = lookup_of(p);
    let is_void_ptr = |t: &QType| match lookup.resolve(t).ty {
        Type::Pointer(inner) => lookup.resolve(&inner).ty == Type::Void,
        _ => false,
    };
    let is_typed_ptr = |t: &QType| match lookup.resolve(t).ty {
        Type::Pointer(inner) => lookup.resolve(&inner).ty != Type::Void,
        _ => false,
    };
    each_expr(p, &mut |e| {
        let dst_typed = is_typed_ptr(&e.ty);
        if let ExprKind::Cast {
            kind: CastKind::PtrBitCast,
            implicit,
            expr,
        } = &mut e.kind
        {
            let is_null = matches!(
                expr.strip_implicit().kind,
                ExprKind::Cast {
                    kind: CastKind::NullToPtr,
                    ..
                }
            );
            if *implicit && !is_null && dst_typed && is_void_ptr(&expr.ty) {
                *implicit = false;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l() -> Loc {
        Loc::default()
    }

    fn func(body: Vec<Stmt>) -> Function {
        Function {
            name: "f".into(),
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

    fn body_text(p: &Program) -> String {
        print::stmt(p.functions[0].body.as_ref().unwrap(), 0)
    }

    fn var(n: &str, ty: QType) -> Expr {
        Expr::new(
            ExprKind::Ref {
                name: n.into(),
                kind: RefKind::Local,
            },
            ty,
            l(),
        )
    }

    fn u8t() -> QType {
        QType::new(Type::Int {
            signed: false,
            rank: IntRank::Char,
        })
    }

    #[test]
    fn char_literals_become_numbers_and_unary_plus_disappears() {
        let plus = Expr::new(
            ExprKind::Unary(
                UnOp::Plus,
                Box::new(Expr::new(ExprKind::CharLit(97), QType::int(), l())),
            ),
            QType::int(),
            l(),
        );
        let mut p = Program::default();
        p.functions
            .push(func(vec![Stmt::new(StmtKind::Return(Some(plus)), l())]));
        literals(&mut p);
        assert_eq!(body_text(&p), "{\n  return 97;\n}\n");
    }

    #[test]
    fn narrow_operand_of_bitnot_gets_its_promotion_spelled_out() {
        let promoted = |implicit| {
            Expr::new(
                ExprKind::Cast {
                    kind: CastKind::Integral,
                    implicit,
                    expr: Box::new(var("x", u8t())),
                },
                QType::int(),
                l(),
            )
        };
        let not = Expr::new(
            ExprKind::Unary(UnOp::BitNot, Box::new(promoted(true))),
            QType::int(),
            l(),
        );
        // An `int` operand has nothing to spell out.
        let plain = Expr::new(
            ExprKind::Unary(UnOp::Neg, Box::new(var("y", QType::int()))),
            QType::int(),
            l(),
        );
        let mut p = Program::default();
        p.functions.push(func(vec![
            Stmt::new(StmtKind::Expr(not), l()),
            Stmt::new(StmtKind::Expr(plain), l()),
        ]));
        promotions(&mut p);
        assert_eq!(body_text(&p), "{\n  ~(int)x;\n  -y;\n}\n");
    }

    #[test]
    fn partial_initializers_are_completed_with_typed_zeros() {
        let mut p = Program::default();
        p.types.push(TypeDecl::Record(Record {
            tag: "pt".into(),
            union: false,
            fields: Some(vec![
                Field {
                    name: "x".into(),
                    ty: QType::int(),
                    bits: None,
                    loc: l(),
                },
                Field {
                    name: "v".into(),
                    ty: QType::new(Type::Array(Box::new(QType::new(Type::Double)), Some(2))),
                    bits: None,
                    loc: l(),
                },
            ]),
            loc: l(),
        }));
        let pt = QType::new(Type::Record {
            union: false,
            tag: "pt".into(),
        });
        let zero_init = Expr::new(ExprKind::ZeroInit, pt.clone(), l());
        let d = |name: &str, init| VarDecl {
            name: name.into(),
            ty: pt.clone(),
            init,
            storage: Storage::None,
            loc: l(),
        };
        p.functions.push(func(vec![Stmt::new(
            StmtKind::Decl(vec![d("a", Some(zero_init)), d("b", None)]),
            l(),
        )]));
        initializers(&mut p);
        assert_eq!(
            body_text(&p),
            "{\n  struct pt a = { 0, { 0.0, 0.0 } };\n  struct pt b = { 0, { 0.0, 0.0 } };\n}\n"
        );
    }

    #[test]
    fn pointer_zero_is_left_for_the_checker() {
        let ptr = QType::int().ptr_to();
        let mut p = Program::default();
        p.functions.push(func(vec![Stmt::new(
            StmtKind::Return(Some(Expr::new(ExprKind::ZeroInit, ptr, l()))),
            l(),
        )]));
        initializers(&mut p);
        assert!(body_text(&p).contains("return 0;"));
        let mut still = false;
        p.functions[0]
            .body
            .as_ref()
            .unwrap()
            .walk_exprs(&mut |e| still |= e.kind == ExprKind::ZeroInit);
        assert!(still);
    }

    #[test]
    fn string_initializer_of_a_char_array_becomes_bytes() {
        let arr = QType::new(Type::Array(Box::new(QType::new(Type::Char)), Some(4)));
        let mut p = Program::default();
        p.functions.push(func(vec![Stmt::new(
            StmtKind::Decl(vec![VarDecl {
                name: "s".into(),
                ty: arr.clone(),
                init: Some(Expr::new(ExprKind::StrLit(b"ab".to_vec()), arr, l())),
                storage: Storage::None,
                loc: l(),
            }]),
            l(),
        )]));
        initializers(&mut p);
        assert_eq!(body_text(&p), "{\n  char s[4] = { 97, 98, 0, 0 };\n}\n");
    }

    #[test]
    fn void_casts_keep_effects_and_drop_pure_expressions() {
        let cast = |e: Expr| {
            Stmt::new(
                StmtKind::Expr(Expr::new(
                    ExprKind::Cast {
                        kind: CastKind::ToVoid,
                        implicit: false,
                        expr: Box::new(e),
                    },
                    QType::new(Type::Void),
                    l(),
                )),
                l(),
            )
        };
        let call = Expr::new(
            ExprKind::Call(
                Box::new(Expr::new(
                    ExprKind::Ref {
                        name: "g".into(),
                        kind: RefKind::Func,
                    },
                    QType::int(),
                    l(),
                )),
                vec![],
            ),
            QType::int(),
            l(),
        );
        let mut p = Program::default();
        p.functions
            .push(func(vec![cast(var("x", QType::int())), cast(call)]));
        void_casts(&mut p);
        assert_eq!(body_text(&p), "{\n  g();\n}\n");
    }

    #[test]
    fn implicit_void_ptr_casts_become_explicit() {
        let void_ptr = QType::new(Type::Void).ptr_to();
        let int_ptr = QType::int().ptr_to();
        let from_void = Expr::new(
            ExprKind::Cast {
                kind: CastKind::PtrBitCast,
                implicit: true,
                expr: Box::new(var("vp", void_ptr.clone())),
            },
            int_ptr.clone(),
            l(),
        );
        let null_ptr = Expr::new(
            ExprKind::Cast {
                kind: CastKind::PtrBitCast,
                implicit: true,
                expr: Box::new(Expr::new(
                    ExprKind::Cast {
                        kind: CastKind::NullToPtr,
                        implicit: false,
                        expr: Box::new(Expr::int(0, QType::int(), l())),
                    },
                    void_ptr.clone(),
                    l(),
                )),
            },
            int_ptr.clone(),
            l(),
        );
        let to_void = Expr::new(
            ExprKind::Cast {
                kind: CastKind::PtrBitCast,
                implicit: true,
                expr: Box::new(var("ip", int_ptr.clone())),
            },
            void_ptr,
            l(),
        );
        let non_ptr = Expr::new(
            ExprKind::Cast {
                kind: CastKind::PtrBitCast,
                implicit: true,
                expr: Box::new(var("n", QType::int())),
            },
            QType::int(),
            l(),
        );
        let mut p = Program::default();
        p.functions.push(func(vec![
            Stmt::new(StmtKind::Expr(from_void), l()),
            Stmt::new(StmtKind::Expr(null_ptr), l()),
            Stmt::new(StmtKind::Expr(to_void), l()),
            Stmt::new(StmtKind::Expr(non_ptr), l()),
        ]));
        void_ptr_casts(&mut p);
        assert_eq!(
            body_text(&p),
            "{\n  (int *)vp;\n  (void *)0;\n  ip;\n  n;\n}\n"
        );
    }
}
