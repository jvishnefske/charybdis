//! `check-regular`: the C subset Scylla translates faithfully, as code.
//!
//! Every rule is documented in docs/scylla-subset.md with the Scylla source
//! location it is derived from. A program that passes is expected to be
//! accepted by Scylla; rules marked "soundness" there reject programs Scylla
//! accepts but translates with different behaviour.

use crate::enums;
use charybdis_ir::*;
use std::collections::BTreeSet;

/// Header that declares the charybdis runtime (I/O externals implemented
/// once in C and once in Rust).
pub const RT_HEADER: &str = "charybdis_rt.h";

/// libc calls Scylla translates itself (ClangToAst.ml `is_memcpy` ...),
/// each in the shapes R-ALLOC and R-MEMFN describe.
pub const SPECIAL: &[&str] = &["memcpy", "memset", "malloc", "calloc", "free"];

/// Every name Scylla gives a meaning of its own, whatever the program
/// declares under it (ClangToAst.ml `is_known_name`): the calls above, and
/// those charybdis does not accept. `exit` becomes a panic, which is
/// another exit code; the fortified builtins drop their fourth argument.
const SCYLLA_NAMES: &[&str] = &[
    "memcpy",
    "memset",
    "malloc",
    "calloc",
    "free",
    "exit",
    "__builtin___memcpy_chk",
    "__builtin___memset_chk",
];

const ALLOCATORS: &[&str] = &["malloc", "calloc"];

/// `e` without the implicit pointer conversions around it: those to and
/// from `void *` that calling an allocator or a memory function implies.
/// Scylla does not see implicit conversions; an explicit cast it does.
fn through_pointer_casts(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Cast {
            kind: CastKind::PtrBitCast | CastKind::NoOp,
            implicit: true,
            expr,
        } => through_pointer_casts(expr),
        _ => e,
    }
}

/// The type a `sizeof` measures.
fn sizeof_operand(e: &Expr) -> Option<&QType> {
    match &e.strip_implicit().kind {
        ExprKind::SizeofType(t) => Some(t),
        ExprKind::SizeofExpr(x) => Some(&x.ty),
        _ => None,
    }
}

const STDINT: &[&str] = &[
    "size_t", "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t",
    "uint64_t",
];

#[derive(Clone, Copy, PartialEq)]
enum Ctx {
    /// Value discarded: expression statement, `for` increment.
    Stmt,
    /// Direct operand of a binary operator or an array index.
    Operand,
    /// Any other value position.
    Value,
}

struct Checker<'a> {
    p: &'a Program,
    diags: Vec<Diagnostic>,
    /// True while the declaration being checked is where Scylla looks for
    /// an allocation: one variable, in a block, with a statement after it
    /// (ClangToAst.ml, the `Decl [ Var ] :: rest` cases of `translate_stmts`).
    allocation_place: bool,
    user_typedefs: BTreeSet<&'a str>,
    typedefd_tags: BTreeSet<&'a str>,
}

fn is_call_to(e: &Expr, names: &[&str]) -> bool {
    match &e.kind {
        ExprKind::Call(c, _) => match &c.strip_implicit().kind {
            ExprKind::Ref {
                name,
                kind: RefKind::Func,
            } => names.contains(&name.as_str()),
            _ => false,
        },
        _ => false,
    }
}

/// The global variable an lvalue expression ultimately designates, if any.
pub fn root_global(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Ref {
            name,
            kind: RefKind::Global,
        } => Some(name),
        ExprKind::Index(b, _) => root_global(b),
        ExprKind::Member {
            base, arrow: false, ..
        } => root_global(base),
        ExprKind::Cast {
            kind: CastKind::ArrayDecay,
            expr,
            ..
        } => root_global(expr),
        _ => None,
    }
}

impl Checker<'_> {
    fn err(&mut self, rule: &str, loc: &Loc, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(rule, loc, msg));
    }

    /// True when Scylla types `e` as a boolean: it does not convert the
    /// condition of `?:` (ClangToAst.ml L1255), unlike `if` and loops.
    fn boolish(&self, e: &Expr) -> bool {
        let s = e.strip_implicit();
        match &s.kind {
            ExprKind::Binary(op, ..) => {
                op.is_comparison() || matches!(op, BinOp::LAnd | BinOp::LOr)
            }
            ExprKind::Unary(UnOp::Not, _) => true,
            _ => self.p.resolve(&s.ty).ty == Type::Bool,
        }
    }

    fn is_ptr(&self, t: &QType) -> bool {
        matches!(self.p.resolve(t).ty, Type::Pointer(_) | Type::Array(..))
    }

    fn ty(&mut self, t: &QType, loc: &Loc, void_ok: bool) {
        match &t.ty {
            Type::Void => {
                if !void_ok {
                    self.err("R-TYPE", loc, "`void` is only a return type or pointee");
                }
            }
            Type::Bool | Type::Char | Type::Float | Type::Double => {}
            Type::Int { signed, rank } => match (signed, rank) {
                (true, IntRank::Char) => self.err(
                    "R-TYPE",
                    loc,
                    "`signed char` is not translated (use `char` or `int8_t`)",
                ),
                (_, IntRank::Int128) => self.err("R-TYPE", loc, "`__int128` is not translated"),
                _ => {}
            },
            Type::LongDouble => self.err("R-TYPE", loc, "`long double` is not translated"),
            Type::Named(n) => {
                if !self.user_typedefs.contains(n.as_str()) && !STDINT.contains(&n.as_str()) {
                    self.err(
                        "R-TYPE",
                        loc,
                        format!(
                            "type `{n}` is neither a project typedef nor a fixed-width integer"
                        ),
                    );
                }
            }
            Type::Record { union: true, tag } => {
                self.err("R-UNION", loc, format!("union `{tag}` is not translated"))
            }
            Type::Record { tag, .. } | Type::Enum(tag) => {
                if !self.typedefd_tags.contains(tag.as_str()) {
                    self.err(
                        "R-TAG-TYPEDEF",
                        loc,
                        format!("`{tag}` is used by tag but has no typedef naming it"),
                    );
                }
            }
            Type::Pointer(inner) => self.ty(inner, loc, true),
            Type::Array(elem, n) => {
                if n.is_none() {
                    self.err("R-ARRAY-UNSIZED", loc, "array without a constant size");
                }
                self.ty(elem, loc, false);
            }
            Type::Func {
                ret,
                params,
                variadic,
            } => {
                if *variadic {
                    self.err("R-VARIADIC", loc, "variadic function type");
                }
                self.ty(ret, loc, true);
                for prm in params {
                    self.ty(prm, loc, false);
                }
            }
            Type::Unknown(s) => self.err("R-TYPE", loc, format!("unsupported type `{s}`")),
        }
    }

    fn written(&mut self, lhs: &Expr) {
        if let Some(g) = root_global(lhs) {
            self.err(
                "R-GLOBAL-MUT",
                &lhs.loc,
                format!("global `{g}` is modified; Scylla emits globals as constants"),
            );
        }
        if !lvalue_shape_ok(lhs) {
            self.err(
                "R-ASSIGN-LVALUE",
                &lhs.loc,
                "assignment target is not a shape Scylla's mutability inference handles \
                 (`x`, `*p`, `a[i]`, `x.f`, `p->f`, `a[i].f`)",
            );
        }
        if lhs.has_side_effects() {
            self.err(
                "R-LVALUE-EFFECT",
                &lhs.loc,
                "the modified lvalue has side effects and would be evaluated twice",
            );
        }
    }

    fn sizeof_ok(&mut self, t: &QType, loc: &Loc) {
        // Scylla computes the size from an integer width only
        // (`bytes_of_width` fails on anything else, floating point included).
        if self.p.int_info(t).is_none() {
            self.err("R-SIZEOF", loc, "`sizeof` of a non-integer type");
        }
    }

    fn call(&mut self, e: &Expr, callee: &Expr, args: &[Expr], ctx: Ctx) {
        let c = callee.strip_implicit();
        let ExprKind::Ref {
            name,
            kind: RefKind::Func,
        } = &c.kind
        else {
            self.err("R-FNPTR-CALL", &e.loc, "call through a function pointer");
            self.expr(callee, Ctx::Value);
            args.iter().for_each(|a| self.expr(a, Ctx::Value));
            return;
        };
        // By name alone, as Scylla does: a project function called `free` is
        // still `free` to it (and is reported where it is defined).
        if SPECIAL.contains(&name.as_str()) {
            return self.memory_call(e, name, args, ctx);
        }
        match self.p.function(name) {
            Some(f) if f.body.is_some() => {}
            Some(f) if f.loc.file.ends_with(RT_HEADER) => {}
            Some(f) if f.variadic => self.err(
                "R-VARIADIC",
                &e.loc,
                format!("call to variadic function `{name}`"),
            ),
            _ => self.err(
                "R-EXTERN-FN",
                &e.loc,
                format!("`{name}` has no definition in the project and no Rust counterpart"),
            ),
        }
        for a in args {
            self.expr(a, Ctx::Value);
        }
    }

    /// The element type of a buffer argument as it is spelled, without
    /// qualifiers. Scylla compares these by name: `size_t` is not
    /// `uint64_t` to it, so typedefs are not expanded here either.
    fn element(&self, e: &Expr) -> Option<QType> {
        match self.p.resolve(&through_pointer_casts(e).ty).ty {
            Type::Pointer(t) | Type::Array(t, _) => Some(t.unqualified()),
            _ => None,
        }
    }

    /// True when `t`, after typedefs, is an integer type proper.
    fn integer(&self, t: &QType) -> bool {
        matches!(self.p.resolve(t).ty, Type::Int { .. })
    }

    /// True when `size` is `sizeof` of exactly the element type and `count`
    /// is an integer; `count` is then checked as an ordinary expression. A
    /// floating count would be truncated before the multiplication by
    /// Scylla and after it by C.
    fn counted(&mut self, count: &Expr, size: &Expr, elem: &Option<QType>) -> bool {
        let measured = sizeof_operand(size).map(QType::unqualified);
        if elem.is_none() || measured != *elem || !self.integer(&count.strip_implicit().ty) {
            return false;
        }
        self.expr(count, Ctx::Value);
        true
    }

    /// R-ALLOC, R-MEMFN, R-MEMSET: a call to one of the functions Scylla
    /// translates itself, anywhere but in the initializer of a declaration
    /// (see [`Checker::allocation`]). Only what was measured against Scylla
    /// is accepted: `memcpy(d, s, n * sizeof(T))`, `memset(d, 0, n *
    /// sizeof(T))` and `free(p)`, as statements, on integer elements.
    fn memory_call(&mut self, e: &Expr, name: &str, args: &[Expr], ctx: Ctx) {
        if ALLOCATORS.contains(&name) {
            self.err(
                "R-ALLOC",
                &e.loc,
                format!("`{name}` is only the initializer of a pointer declaration"),
            );
            args.iter().for_each(|a| self.expr(a, Ctx::Value));
            return;
        }
        if !matches!(ctx, Ctx::Stmt) {
            self.err(
                "R-MEMFN",
                &e.loc,
                format!("the value of `{name}` is used; Scylla translates the call as a statement"),
            );
        }
        let wanted = if name == "free" { 1 } else { 3 };
        if args.len() != wanted {
            self.err(
                "R-MEMFN",
                &e.loc,
                format!("`{name}` takes {wanted} argument(s)"),
            );
            args.iter().for_each(|a| self.expr(a, Ctx::Value));
            return;
        }
        // The implicit conversion of a buffer to `void *` is part of the
        // call; an explicit cast is a cast like any other.
        let buffers = if name == "memcpy" { 2 } else { 1 };
        for a in &args[..buffers] {
            self.expr(through_pointer_casts(a), Ctx::Value);
        }
        if name == "free" {
            return;
        }
        let elem = self.element(&args[0]);
        if !elem.as_ref().is_some_and(|t| self.integer(t)) {
            self.err(
                "R-MEMFN",
                &e.loc,
                format!("`{name}` on a buffer whose elements are not integers"),
            );
        }
        if name == "memcpy" && self.element(&args[1]) != elem {
            self.err(
                "R-MEMFN",
                &e.loc,
                "`memcpy` between buffers of different element types",
            );
        }
        if name == "memset" {
            // Scylla sets each element to the value; C sets each byte.
            // They agree for 0, which is all that is accepted.
            if !matches!(args[1].strip_implicit().kind, ExprKind::IntLit(0)) {
                self.err(
                    "R-MEMSET",
                    &e.loc,
                    "`memset` with a value other than the literal 0 \
                     (Scylla sets each element, C each byte)",
                );
            }
            self.expr(&args[1], Ctx::Value);
        }
        let counted = match &args[2].strip_implicit().kind {
            ExprKind::Binary(BinOp::Mul, count, size) => self.counted(count, size, &elem),
            _ => false,
        };
        if !counted {
            self.err(
                "R-MEMFN",
                &e.loc,
                "the length is not `count * sizeof(T)` for the element type `T` and an integer count",
            );
        }
    }

    /// R-ALLOC: `T *x = malloc(n * sizeof(T))`, `malloc(sizeof(T))` and
    /// `T *x = calloc(n, sizeof(T))` for an integer type `T`, optionally
    /// with one cast to `T *`, where Scylla looks for it: the declaration
    /// of one variable, of a type written as a pointer, that is not the
    /// last statement of its block (`allocation_place`). Returns false when
    /// `init` is not such a call at all; an allocator buried deeper is then
    /// found by [`Checker::memory_call`].
    fn allocation(&mut self, d: &VarDecl, init: &Expr) -> bool {
        let mut call = init.strip_implicit();
        let mut cast_ok = true;
        if let ExprKind::Cast {
            implicit: false,
            kind: CastKind::PtrBitCast | CastKind::NoOp,
            expr,
        } = &call.kind
        {
            cast_ok = call.ty.unqualified() == d.ty.unqualified();
            call = expr.strip_implicit();
        }
        let ExprKind::Call(_, args) = &call.kind else {
            return false;
        };
        if !is_call_to(call, ALLOCATORS) {
            return false;
        }
        let calloc = is_call_to(call, &["calloc"]);
        let elem = match &d.ty.ty {
            Type::Pointer(t) => Some(t.unqualified()),
            _ => None,
        };
        let integer = elem.as_ref().is_some_and(|t| self.integer(t));
        let sized = |size: &Expr| sizeof_operand(size).map(QType::unqualified) == elem;
        let shape = match (calloc, args.as_slice()) {
            (true, [count, size]) => self.counted(count, size, &elem),
            (false, [size]) if sized(size) => true,
            (false, [size]) => match &size.strip_implicit().kind {
                ExprKind::Binary(BinOp::Mul, a, b) if sized(b) => self.counted(a, b, &elem),
                ExprKind::Binary(BinOp::Mul, a, b) if sized(a) => self.counted(b, a, &elem),
                _ => false,
            },
            _ => false,
        };
        if !(integer && shape && cast_ok && self.allocation_place) {
            self.err(
                "R-ALLOC",
                &init.loc,
                format!(
                    "allocation of `{}` is not `T *x = malloc(n * sizeof(T));` or \
                     `calloc(n, sizeof(T))` for an integer type `T`, alone in a declaration \
                     that other statements follow",
                    d.name
                ),
            );
        }
        true
    }

    fn unary(&mut self, e: &Expr, op: UnOp, x: &Expr, ctx: Ctx) {
        match op {
            UnOp::Plus => self.err("R-UNARY-PLUS", &e.loc, "unary `+`"),
            UnOp::Neg | UnOp::BitNot => {
                if let ExprKind::Cast {
                    kind: CastKind::Integral,
                    implicit: true,
                    expr: inner,
                } = &x.kind
                {
                    if self.p.int_info(&inner.ty) != self.p.int_info(&x.ty) {
                        self.err(
                            "R-PROMO",
                            &e.loc,
                            "operand is promoted implicitly; Scylla applies the operator at the narrow type",
                        );
                    }
                }
            }
            UnOp::AddrOf => {
                if let Some(g) = root_global(x) {
                    self.err(
                        "R-GLOBAL-MUT",
                        &e.loc,
                        format!("address of global `{g}` is taken"),
                    );
                }
            }
            UnOp::Not | UnOp::Deref => {}
            UnOp::PreInc | UnOp::PreDec | UnOp::PostInc | UnOp::PostDec => {
                if ctx == Ctx::Value {
                    self.err(
                        "R-INCDEC-VALUE",
                        &e.loc,
                        "`++`/`--` used as a value outside a binary operator",
                    );
                }
                let dec = matches!(op, UnOp::PreDec | UnOp::PostDec);
                if self.p.int_info(&x.ty).is_none() && (dec || !self.is_ptr(&x.ty)) {
                    self.err("R-INCDEC-TYPE", &e.loc, "`++`/`--` on a non-integer");
                }
                self.written(x);
            }
        }
        self.expr(x, Ctx::Value);
    }

    fn cast(&mut self, e: &Expr, kind: CastKind, inner: &Expr, implicit: bool) {
        match kind {
            CastKind::Integral
            | CastKind::IntToBool
            | CastKind::IntToFloat
            | CastKind::FloatToInt
            | CastKind::Float
            | CastKind::NoOp => {}
            CastKind::ArrayDecay => {
                // Reading `x.f[i]` never gets here (see the `Index` case).
                if matches!(inner.strip_implicit().kind, ExprKind::Member { .. }) {
                    self.err(
                        "R-FIELD-ARRAY",
                        &e.loc,
                        "array field used as a pointer (Scylla emits it without a borrow)",
                    );
                }
                if let Some(g) = root_global(inner) {
                    let konst = matches!(&self.p.resolve(&e.ty).ty, Type::Pointer(t) if t.konst);
                    if !konst {
                        self.err(
                            "R-GLOBAL-MUT",
                            &e.loc,
                            format!("global array `{g}` escapes as a mutable pointer"),
                        );
                    }
                }
            }
            CastKind::NullToPtr | CastKind::PtrToBool => self.err(
                "R-NULL",
                &e.loc,
                "null pointers are not modelled (Scylla erases null tests)",
            ),
            CastKind::PtrBitCast => {
                let pointee = |t: &QType| match self.p.resolve(t).ty {
                    Type::Pointer(inner) => Some(self.p.resolve(&inner).ty),
                    _ => None,
                };
                if pointee(&e.ty) != pointee(&inner.ty) {
                    self.err("R-PTRCAST", &e.loc, "cast between different pointer types");
                }
            }
            CastKind::PtrToInt | CastKind::IntToPtr => {
                self.err("R-PTRCAST", &e.loc, "cast between pointer and integer")
            }
            CastKind::ToVoid => self.err("R-VOID-CAST", &e.loc, "cast to `void`"),
            CastKind::Other => self.err("R-CAST", &e.loc, "unsupported conversion"),
        }
        if !implicit {
            self.ty(&e.ty, &e.loc, true);
        }
        self.expr(inner, Ctx::Value);
    }

    fn expr(&mut self, e: &Expr, ctx: Ctx) {
        match &e.kind {
            ExprKind::IntLit(_) | ExprKind::FloatLit(_) => {}
            ExprKind::CharLit(_) => self.err("R-CHARLIT", &e.loc, "character literal"),
            ExprKind::StrLit(_) => self.err("R-STRING", &e.loc, "string literal"),
            ExprKind::Ref { name, kind } => match kind {
                RefKind::Func => self.err(
                    "R-FNPTR",
                    &e.loc,
                    format!("function `{name}` used as a value"),
                ),
                RefKind::Global if self.p.global(name).is_none_or(|g| g.system || !g.defined) => {
                    self.err(
                        "R-EXTERN-GLOBAL",
                        &e.loc,
                        format!("global `{name}` is not defined in the project"),
                    )
                }
                _ => {}
            },
            ExprKind::Unary(op, x) => self.unary(e, *op, x, ctx),
            ExprKind::Binary(op, a, b) => {
                let (pa, pb) = (self.is_ptr(&a.ty), self.is_ptr(&b.ty));
                if pa || pb {
                    match op {
                        BinOp::Add if pa && !pb => {}
                        BinOp::Comma | BinOp::LAnd | BinOp::LOr => {}
                        o if o.is_comparison() => self.err(
                            "R-PTR-CMP",
                            &e.loc,
                            "pointer comparison (Rust slices compare by content, and null tests are erased)",
                        ),
                        _ => self.err(
                            "R-PTR-ARITH",
                            &e.loc,
                            "pointer arithmetic other than `pointer + integer`",
                        ),
                    }
                }
                self.expr(a, Ctx::Operand);
                self.expr(b, Ctx::Operand);
            }
            ExprKind::Assign { op, lhs, rhs } => {
                // Scylla returns the assigned value only for a plain `=` that
                // is an operand of a binary operator (ClangToAst.ml L1097, L1128).
                if ctx == Ctx::Value || (op.is_some() && ctx != Ctx::Stmt) {
                    self.err("R-ASSIGN-VALUE", &e.loc, "assignment used as a value");
                }
                self.written(lhs);
                if let Some(o) = op {
                    if self.is_ptr(&lhs.ty) && *o != BinOp::Add {
                        self.err("R-PTR-ARITH", &e.loc, "pointer arithmetic other than `+=`");
                    }
                }
                self.expr(lhs, Ctx::Value);
                // `a = b = c;` is translated as a chain.
                let chain = op.is_none()
                    && matches!(rhs.strip_implicit().kind, ExprKind::Assign { op: None, .. });
                let rctx = if chain && ctx == Ctx::Stmt {
                    Ctx::Stmt
                } else {
                    Ctx::Value
                };
                self.expr(rhs, rctx);
            }
            ExprKind::Cond(c, t, f) => {
                if !self.boolish(c) {
                    self.err(
                        "R-COND-BOOL",
                        &c.loc,
                        "condition of `?:` must be a comparison or logical expression",
                    );
                }
                self.expr(c, Ctx::Value);
                self.expr(t, Ctx::Value);
                self.expr(f, Ctx::Value);
            }
            ExprKind::Call(callee, args) => self.call(e, callee, args, ctx),
            ExprKind::Cast {
                kind,
                expr,
                implicit,
            } => self.cast(e, *kind, expr, *implicit),
            ExprKind::Index(b, i) => {
                // Reading `global[i]` is fine: skip the decay check.
                match &b.kind {
                    ExprKind::Cast {
                        kind: CastKind::ArrayDecay,
                        expr,
                        ..
                    } => self.expr(expr, Ctx::Value),
                    _ => self.expr(b, Ctx::Value),
                }
                self.expr(i, Ctx::Operand);
            }
            ExprKind::Member { base, .. } => self.expr(base, Ctx::Value),
            ExprKind::SizeofType(t) => self.sizeof_ok(t, &e.loc),
            ExprKind::SizeofExpr(x) => self.sizeof_ok(&x.ty, &e.loc),
            ExprKind::InitList(es) => es.iter().for_each(|x| self.init(x)),
            ExprKind::UnionInit(_, x) => {
                self.err("R-UNION", &e.loc, "union initializer");
                self.init(x);
            }
            ExprKind::CompoundLit(init) => {
                if matches!(self.p.resolve(&e.ty).ty, Type::Array(..)) {
                    self.err("R-COMPOUND-LIT", &e.loc, "array compound literal");
                }
                self.ty(&e.ty, &e.loc, false);
                self.init(init);
            }
            ExprKind::ZeroInit => self.err(
                "R-ZEROINIT",
                &e.loc,
                "partial initializer: every field and element must be spelled out",
            ),
            ExprKind::Unsupported(k) => self.err(
                "R-UNSUPPORTED",
                &e.loc,
                format!("unsupported expression: {k}"),
            ),
        }
    }

    /// R-CALL-OPERAND: a call that passes a pointer to mutable data must sit
    /// where KaRaMeL's mutability inference looks at it: as a statement, a
    /// whole initializer or assigned value, or an operand of a comparison.
    /// Elsewhere (measured: operand of `+`) the argument is borrowed
    /// immutably and rustc rejects the call.
    fn nested_calls(&mut self, e: &Expr, allowed: bool) {
        if !allowed && mut_ptr_call(self.p, e) {
            self.err(
                "R-CALL-OPERAND",
                &e.loc,
                "call with a pointer-to-mutable argument inside a larger expression",
            );
        }
        match &e.kind {
            ExprKind::Cast {
                implicit: true,
                expr,
                ..
            } => self.nested_calls(expr, allowed),
            ExprKind::Assign { lhs, rhs, .. } => {
                self.nested_calls(lhs, false);
                self.nested_calls(rhs, allowed);
            }
            ExprKind::Binary(op, a, b) if op.is_comparison() => {
                self.nested_calls(a, true);
                self.nested_calls(b, true);
            }
            _ => e.for_each_child(|c| self.nested_calls(c, false)),
        }
    }

    /// An initializer: like a value, but a bare function name is allowed
    /// (Scylla's `int (*f)() = g;` case in `translate_vardecl`).
    fn init(&mut self, e: &Expr) {
        match &e.strip_implicit().kind {
            ExprKind::Ref {
                kind: RefKind::Func,
                ..
            } => {}
            _ => self.expr(e, Ctx::Value),
        }
    }

    fn case_value(&mut self, v: &Expr) {
        match &v.strip_implicit().kind {
            ExprKind::IntLit(_)
            | ExprKind::Ref {
                kind: RefKind::EnumConst,
                ..
            } => {}
            _ => self.err(
                "R-CASE-CONST",
                &v.loc,
                "case label must be a non-negative integer literal or an enum constant",
            ),
        }
    }

    fn switch(&mut self, s: &Stmt, cond: &Expr, body: &Stmt) {
        self.expr(cond, Ctx::Value);
        let StmtKind::Compound(items) = &body.kind else {
            return self.err("R-SWITCH-SHAPE", &s.loc, "switch body is not a block");
        };
        let mut groups: Vec<Vec<&Stmt>> = Vec::new();
        let mut has_default = false;
        let mut labels = BTreeSet::new();
        for it in items {
            let mut cur = it;
            let mut is_label = false;
            loop {
                match &cur.kind {
                    StmtKind::Case { value, body } => {
                        self.case_value(value);
                        if let ExprKind::Ref { name, .. } = &value.strip_implicit().kind {
                            labels.insert(name.clone());
                        }
                        cur = body;
                    }
                    StmtKind::Default(body) => {
                        has_default = true;
                        cur = body;
                    }
                    _ => break,
                }
                is_label = true;
            }
            if is_label {
                groups.push(vec![cur]);
            } else if let Some(g) = groups.last_mut() {
                g.push(cur);
            } else {
                self.err(
                    "R-SWITCH-SHAPE",
                    &it.loc,
                    "statement before the first case label",
                );
            }
        }
        for g in &groups {
            if !regular_seq(g, true) {
                self.err(
                    "R-SWITCH-FALLTHROUGH",
                    &g[0].loc,
                    "case group must end in `break` or `return` on every path, with no other `break`",
                );
            }
            for st in g {
                self.stmt(st);
            }
        }
        if !has_default {
            // Scylla's `match` panics on an unmatched value; C does nothing.
            let c = cond.strip_implicit();
            let def = match &c.kind {
                ExprKind::Ref {
                    name,
                    kind: RefKind::EnumConst,
                } => self.p.enum_of_constant(name),
                _ => self.p.enum_tag(&c.ty).and_then(|t| self.p.enum_def(&t)),
            };
            let exhaustive =
                def.is_some_and(|d| d.constants.iter().all(|(n, _)| labels.contains(n)));
            if !exhaustive {
                self.err(
                    "R-SWITCH-DEFAULT",
                    &s.loc,
                    "switch without `default` (the Rust `match` would panic on other values)",
                );
            }
        }
    }

    fn decl(&mut self, d: &VarDecl) {
        match d.storage {
            Storage::Static => self.err(
                "R-STATIC-LOCAL",
                &d.loc,
                format!(
                    "`static` local `{}` (Scylla would make it an ordinary local)",
                    d.name
                ),
            ),
            Storage::Extern => {
                self.err("R-UNSUPPORTED", &d.loc, "block-scope `extern` declaration")
            }
            Storage::None => {}
        }
        self.ty(&d.ty, &d.loc, false);
        match &d.init {
            Some(i) if self.allocation(d, i) => {}
            Some(i) => self.init(i),
            None => {
                // A struct, or an array (of arrays) of structs.
                let mut t = self.p.resolve(&d.ty);
                while let Type::Array(elem, _) = &t.ty {
                    t = self.p.resolve(elem);
                }
                if matches!(t.ty, Type::Record { .. }) {
                    self.err(
                        "R-UNINIT-AGG",
                        &d.loc,
                        format!("struct `{}` has no initializer", d.name),
                    );
                }
            }
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        let top = matches!(s.kind, StmtKind::Expr(_) | StmtKind::Decl(_));
        s.for_each_expr(|e| self.nested_calls(e, top));
        match &s.kind {
            StmtKind::Compound(ss) => {
                let one_variable =
                    |s: &Stmt| matches!(&s.kind, StmtKind::Decl(ds) if ds.len() == 1);
                for (i, c) in ss.iter().enumerate() {
                    // Scylla reads `T x...; memset(x, ...)` as one array
                    // initialization: the declared initializer is dropped
                    // and the value fills elements, not bytes
                    // (ClangToAst.ml `translate_vardecl_with_memset`).
                    if i > 0
                        && one_variable(&ss[i - 1])
                        && matches!(&c.kind, StmtKind::Expr(e) if is_call_to(e, &["memset"]))
                    {
                        self.err(
                            "R-MEMSET",
                            &c.loc,
                            "`memset` directly after a declaration (Scylla takes the pair as \
                             the variable's initialization and drops its initializer)",
                        );
                    }
                    self.allocation_place = one_variable(c) && i + 1 < ss.len();
                    self.stmt(c);
                    self.allocation_place = false;
                }
            }
            StmtKind::Decl(ds) => {
                // Read once: the flag is for this declaration, not for
                // anything nested in its initializer.
                let place = std::mem::take(&mut self.allocation_place);
                for d in ds {
                    self.allocation_place = place;
                    self.decl(d);
                    self.allocation_place = false;
                }
            }
            StmtKind::Expr(e) => self.expr(e, Ctx::Stmt),
            StmtKind::If { cond, then, els } => {
                self.expr(cond, Ctx::Value);
                self.stmt(then);
                if let Some(e) = els {
                    self.stmt(e);
                }
            }
            StmtKind::While { cond, body } | StmtKind::DoWhile { body, cond } => {
                self.expr(cond, Ctx::Value);
                self.stmt(body);
            }
            StmtKind::For {
                init,
                cond,
                inc,
                body,
            } => {
                if let Some(i) = init {
                    self.stmt(i);
                }
                if let Some(c) = cond {
                    self.expr(c, Ctx::Value);
                }
                if let Some(i) = inc {
                    self.expr(i, Ctx::Stmt);
                    if crate::loops::has_continue(body) {
                        self.err(
                            "R-FOR-CONTINUE",
                            &s.loc,
                            "`continue` in a `for` loop with an increment (Scylla's loop would skip the increment)",
                        );
                    }
                }
                self.stmt(body);
            }
            StmtKind::Switch { cond, body } => self.switch(s, cond, body),
            StmtKind::Case { body, .. } | StmtKind::Default(body) => {
                self.err(
                    "R-SWITCH-SHAPE",
                    &s.loc,
                    "case label that is not directly inside a switch block",
                );
                self.stmt(body);
            }
            StmtKind::Break | StmtKind::Continue | StmtKind::Null | StmtKind::Return(None) => {}
            StmtKind::Return(Some(e)) => self.expr(e, Ctx::Value),
            StmtKind::Goto(l) => self.err("R-GOTO", &s.loc, format!("`goto {l}`")),
            StmtKind::Label(l, body) => {
                self.err("R-GOTO", &s.loc, format!("label `{l}`"));
                self.stmt(body);
            }
            StmtKind::Unsupported(k) => self.err(
                "R-UNSUPPORTED",
                &s.loc,
                format!("unsupported statement: {k}"),
            ),
        }
    }

    fn type_decls(&mut self) {
        let irregular = enums::irregular_uses(self.p);
        for t in &self.p.types {
            match t {
                TypeDecl::Typedef(td) => match &td.ty.ty {
                    Type::Record { union: false, .. } | Type::Enum(_) => {}
                    Type::Array(..) | Type::Func { .. } => self.err(
                        "R-TYPEDEF",
                        &td.loc,
                        format!("typedef `{}` of an array or function type", td.name),
                    ),
                    _ => self.ty(&td.ty, &td.loc, false),
                },
                TypeDecl::Record(r) => {
                    if r.union {
                        self.err("R-UNION", &r.loc, format!("union `{}`", r.tag));
                    }
                    for f in r.fields.iter().flatten() {
                        if f.bits.is_some() {
                            self.err("R-BITFIELD", &f.loc, format!("bit-field `{}`", f.name));
                        }
                        if f.name.is_empty() {
                            self.err("R-ANON-FIELD", &f.loc, "anonymous or nested member");
                        }
                        self.ty(&f.ty, &f.loc, false);
                    }
                }
                TypeDecl::Enum(e) => {
                    if !self.typedefd_tags.contains(e.tag.as_str()) {
                        self.err(
                            "R-TAG-TYPEDEF",
                            &e.loc,
                            format!("enum `{}` has no typedef naming it", e.tag),
                        );
                    }
                    if e.constants.iter().any(|(_, v)| *v < 0) {
                        self.err(
                            "R-ENUM-VALUE",
                            &e.loc,
                            format!("enum `{}` has a negative or non-literal constant", e.tag),
                        );
                    }
                    for l in irregular.get(&e.tag).into_iter().flatten() {
                        self.err(
                            "R-ENUM-ARITH",
                            l,
                            format!("enum `{}` is used as a number", e.tag),
                        );
                    }
                }
            }
        }
    }

    fn globals(&mut self) {
        for g in self.p.globals.iter().filter(|g| !g.system && g.defined) {
            let v = &g.var;
            self.ty(&v.ty, &v.loc, false);
            match &v.init {
                Some(i) => self.init(i),
                None => {
                    let r = self.p.resolve(&v.ty);
                    let int_like = |t: &QType| self.p.int_info(t).is_some();
                    let ok = v.storage == Storage::Static
                        && (int_like(&r)
                            || matches!(&r.ty, Type::Array(e, Some(_)) if int_like(e)));
                    if !ok {
                        self.err(
                            "R-GLOBAL-INIT",
                            &v.loc,
                            format!("global `{}` needs an initializer", v.name),
                        );
                    }
                }
            }
        }
    }
}

fn regular(s: &Stmt, terminal: bool) -> bool {
    match &s.kind {
        StmtKind::Return(_) | StmtKind::Continue => true,
        StmtKind::Expr(e) if is_call_to(e, &["exit"]) => true,
        StmtKind::Break => terminal,
        StmtKind::If { then, els, .. } => {
            regular(then, terminal)
                && match els {
                    Some(e) => regular(e, terminal),
                    None => !terminal,
                }
        }
        StmtKind::Compound(ss) => regular_seq(&ss.iter().collect::<Vec<_>>(), terminal),
        _ => !terminal,
    }
}

/// Mirrors Scylla's `FrontendHelpers.assert_branch_is_regular`, applied to
/// every nesting level (Scylla itself skips the first statement of nested
/// blocks; see docs/scylla-subset.md, R-SWITCH-FALLTHROUGH).
fn regular_seq(ss: &[&Stmt], terminal: bool) -> bool {
    match ss.split_last() {
        None => !terminal,
        Some((last, init)) => init.iter().all(|s| regular(s, false)) && regular(last, terminal),
    }
}

/// A variable, possibly decayed from an array to a pointer.
fn atom(e: &Expr) -> bool {
    match &e.strip_implicit().kind {
        ExprKind::Ref { kind, .. } => *kind != RefKind::Func,
        _ => false,
    }
}

/// `x`, `x[i]` or `*x` for a variable `x`: one object reached in one step.
fn atom_place(e: &Expr) -> bool {
    match &e.strip_implicit().kind {
        ExprKind::Index(b, _) | ExprKind::Unary(UnOp::Deref, b) => atom(b),
        _ => atom(e),
    }
}

/// The assignment targets KaRaMeL's mutability inference has a case for
/// (karamel/lib/OptimizeMiniRust.ml, `infer_expr`, the `Assign` cases;
/// everything else fails with "TODO: unknown assignment").
pub fn lvalue_shape_ok(lhs: &Expr) -> bool {
    match &lhs.strip_implicit().kind {
        ExprKind::Ref { .. } => true,
        ExprKind::Unary(UnOp::Deref, p) => atom(p),
        ExprKind::Member { base, arrow, .. } => {
            if *arrow {
                atom(base)
            } else {
                atom_place(base)
            }
        }
        // Not `x.f[i]` / `p->f[i]`: KaRaMeL has a case for it, but it marks
        // only the field mutable, not `x` or `p`, and rustc rejects the
        // result (E0594/E0596) unless something else made them mutable.
        ExprKind::Index(b, _) => atom(b),
        _ => false,
    }
}

/// True when `e` breaks one of the side-effect rules (R-INCDEC-VALUE,
/// R-ASSIGN-VALUE, R-LVALUE-EFFECT). `stmt` says whether the value of `e`
/// is discarded (expression statement, `for` increment).
pub fn effects_irregular(p: &Program, e: &Expr, stmt: bool) -> bool {
    let mut c = Checker {
        p,
        diags: Vec::new(),
        allocation_place: false,
        user_typedefs: BTreeSet::new(),
        typedefd_tags: BTreeSet::new(),
    };
    c.expr(e, if stmt { Ctx::Stmt } else { Ctx::Value });
    c.nested_calls(e, stmt);
    c.effect_findings()
}

/// Like [`effects_irregular`] for an initializer (where a call may be the
/// whole value).
pub fn init_irregular(p: &Program, e: &Expr) -> bool {
    let mut c = Checker {
        p,
        diags: Vec::new(),
        allocation_place: false,
        user_typedefs: BTreeSet::new(),
        typedefd_tags: BTreeSet::new(),
    };
    c.expr(e, Ctx::Value);
    c.nested_calls(e, true);
    c.effect_findings()
}

/// True when `e` is a call that passes a pointer to mutable data.
pub fn mut_ptr_call(p: &Program, e: &Expr) -> bool {
    let mutable = |t: &QType| matches!(&p.resolve(t).ty, Type::Pointer(t) if !t.konst);
    let ExprKind::Call(callee, args) = &e.kind else {
        return false;
    };
    // The callee's parameter types decide; the argument's own type is the
    // fallback (unknown callee, variadic tail).
    let params = match &callee.strip_implicit().kind {
        ExprKind::Ref {
            name,
            kind: RefKind::Func,
        } => p.function(name).map(|f| &f.params),
        _ => None,
    };
    args.iter()
        .enumerate()
        .any(|(i, a)| match params.and_then(|ps| ps.get(i)) {
            Some(prm) => mutable(&prm.ty),
            None => mutable(&a.ty),
        })
}

impl Checker<'_> {
    fn effect_findings(&self) -> bool {
        self.diags.iter().any(|d| {
            matches!(
                d.rule.as_str(),
                "R-INCDEC-VALUE" | "R-ASSIGN-VALUE" | "R-LVALUE-EFFECT" | "R-CALL-OPERAND"
            )
        })
    }
}

/// Checks a linked program against the regular subset. An empty result
/// means the program is regular. Results are sorted and deduplicated.
pub fn check(p: &Program) -> Vec<Diagnostic> {
    let mut c = Checker {
        p,
        diags: Vec::new(),
        allocation_place: false,
        user_typedefs: BTreeSet::new(),
        typedefd_tags: BTreeSet::new(),
    };
    for t in &p.types {
        if let TypeDecl::Typedef(td) = t {
            c.user_typedefs.insert(&td.name);
            if let Type::Record { tag, .. } | Type::Enum(tag) = &td.ty.ty {
                c.typedefd_tags.insert(tag);
            }
        }
    }
    c.type_decls();
    c.globals();
    for f in p.defined_functions() {
        if SCYLLA_NAMES.contains(&f.name.as_str()) {
            c.err(
                "R-EXTERN-FN",
                &f.loc,
                format!(
                    "the project defines `{}`, a name Scylla translates as the C library's",
                    f.name
                ),
            );
        }
        if f.variadic {
            c.err(
                "R-VARIADIC",
                &f.loc,
                format!("variadic function `{}`", f.name),
            );
        }
        c.ty(&f.ret, &f.loc, true);
        for prm in &f.params {
            c.ty(&prm.ty, &f.loc, false);
        }
        c.stmt(f.body.as_ref().unwrap());
        if crate::loops::main_falls_off(f) {
            c.err(
                "R-MAIN-RETURN",
                &f.loc,
                "`main` can fall off its end; Scylla types that as returning nothing",
            );
        }
    }
    c.diags.sort();
    c.diags.dedup();
    c.diags
}
