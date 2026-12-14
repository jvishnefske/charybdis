//! Expressions, and the insertion of the nodes C++ leaves implicit
//! (`Borrow`, `Deref`, `Clone`) from the types of the program.

use super::json::{flag, inner, kind, pos, qual, referenced, referenced_qual, s};
use super::types;
use super::walk::{Walker, R};
use crate::core::*;
use serde_json::Value;

/// Wraps a kind with the position of node `v`.
fn at(kind: ExprKind, v: &Value) -> Expr {
    Expr::at(kind, pos(v))
}

fn bx(e: Expr) -> Box<Expr> {
    Box::new(e)
}

/// The arguments of a call node the program wrote (default arguments
/// left out).
fn args_of(v: &[Value]) -> Vec<&Value> {
    v.iter()
        .filter(|a| kind(a) != "CXXDefaultArgExpr")
        .collect()
}

/// The template arguments of the first `<...>` after `head` in `text`,
/// split at top-level commas.
pub fn template_args(text: &str, head: &str) -> Option<Vec<String>> {
    let rest = text.strip_prefix(head)?.trim_start();
    let rest = rest.strip_prefix('<')?;
    let mut depth = 1;
    let mut cur = String::new();
    let mut out = Vec::new();
    for c in rest.chars() {
        match c {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    out.push(cur.trim().to_string());
                    return Some(out);
                }
            }
            ',' if depth == 1 => {
                out.push(cur.trim().to_string());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    None
}

/// The text of a C string literal as clang prints it (`"a\n"`, with the
/// quotes and escapes), unescaped; `None` outside the subset's escapes.
fn unescape(lit: &str) -> Option<String> {
    let body = lit.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut it = body.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            out.push(match it.next()? {
                'n' => '\n',
                't' => '\t',
                '\\' => '\\',
                '"' => '"',
                _ => return None,
            });
        } else if (' '..='~').contains(&c) {
            out.push(c);
        } else {
            return None;
        }
    }
    Some(out)
}

const ARITH: &[(&str, &str)] = &[
    ("+", "add"),
    ("-", "sub"),
    ("*", "mul"),
    ("/", "div"),
    ("%", "rem"),
    ("&", "bit_and"),
    ("|", "bit_or"),
    ("^", "bit_xor"),
    ("<<", "shl"),
    (">>", "shr"),
];

fn cmp_op(op: &str) -> Option<BinOp> {
    Some(match op {
        "==" => BinOp::Eq,
        "!=" => BinOp::Ne,
        "<" => BinOp::Lt,
        "<=" => BinOp::Le,
        ">" => BinOp::Gt,
        ">=" => BinOp::Ge,
        _ => return None,
    })
}

fn helper_op(name: &str) -> Option<BinOp> {
    Some(match name {
        "add" => BinOp::Add,
        "sub" => BinOp::Sub,
        "mul" => BinOp::Mul,
        "div" => BinOp::Div,
        "rem" => BinOp::Rem,
        "bit_and" => BinOp::BitAnd,
        "bit_or" => BinOp::BitOr,
        "bit_xor" => BinOp::BitXor,
        "shl" => BinOp::Shl,
        "shr" => BinOp::Shr,
        _ => return None,
    })
}

fn has_param(t: &Ty) -> bool {
    match t {
        Ty::Param(_) | Ty::Closure => true,
        Ty::Array(e, _)
        | Ty::Slice { elem: e, .. }
        | Ty::Ref { inner: e, .. }
        | Ty::Option(e)
        | Ty::Vec(e)
        | Ty::Boxed(e) => has_param(e),
        Ty::Result(a, b) => has_param(a) || has_param(b),
        _ => false,
    }
}

impl Walker<'_> {
    // ---- node plumbing ---------------------------------------------------

    /// Skips the nodes that carry no meaning of their own: cleanups,
    /// temporaries, parentheses, value-category casts, and a constructor
    /// call with one argument (a copy, a move, or a conversion: what it
    /// means is decided from the core types by `coerce`).
    pub fn skip_cleanups(v: &Value) -> &Value {
        let mut v = v;
        loop {
            v = match kind(v) {
                "ExprWithCleanups"
                | "MaterializeTemporaryExpr"
                | "CXXBindTemporaryExpr"
                | "ParenExpr"
                | "ConstantExpr" => match inner(v).first() {
                    Some(c) => c,
                    None => return v,
                },
                "ImplicitCastExpr"
                    if matches!(
                        s(v, "castKind"),
                        Some(
                            "NoOp"
                                | "LValueToRValue"
                                | "FunctionToPointerDecay"
                                | "ArrayToPointerDecay"
                                | "ConstructorConversion"
                        )
                    ) =>
                {
                    match inner(v).first() {
                        Some(c) => c,
                        None => return v,
                    }
                }
                "ImplicitCastExpr" if s(v, "castKind") == Some("UserDefinedConversion") => {
                    // `operator std::string_view()` of a string: the string.
                    match inner(v).first() {
                        Some(c) if kind(c) == "CXXMemberCallExpr" => match inner(c)
                            .first()
                            .filter(|m| s(m, "name").is_some_and(|n| n.starts_with("operator ")))
                            .and_then(|m| inner(m).first())
                        {
                            Some(b) => b,
                            None => return v,
                        },
                        Some(c) => c,
                        None => return v,
                    }
                }
                "CXXConstructExpr" => {
                    let a = args_of(inner(v));
                    if a.len() == 1 {
                        a[0]
                    } else {
                        return v;
                    }
                }
                _ => return v,
            };
        }
    }

    /// Skips parentheses only.
    pub fn skip_parens(v: &Value) -> &Value {
        let mut v = v;
        while matches!(kind(v), "ParenExpr" | "ConstantExpr") {
            match inner(v).first() {
                Some(c) => v = c,
                None => break,
            }
        }
        v
    }

    /// The operator a `CXXOperatorCallExpr` calls: `operator[]`, ...
    pub fn operator_name(v: &Value) -> Option<&str> {
        let callee = Self::skip_cleanups(inner(v).first()?);
        if kind(callee) == "DeclRefExpr" {
            Some(referenced(callee).1)
        } else {
            None
        }
    }

    // ---- literals --------------------------------------------------------

    /// An integer literal in any of its spellings (`5`, `5UZ`, `-5`,
    /// `std::uint8_t{5}`, `std::numeric_limits<T>::max()`), with the type
    /// it spells; `None` when `v` is not one.
    fn literal(&mut self, v: &Value) -> Option<R<Expr>> {
        let v = Self::skip_parens(v);
        match kind(v) {
            "IntegerLiteral" => {
                let value: i128 = s(v, "value").and_then(|x| x.parse().ok())?;
                let t = match qual(v) {
                    "int" => Int::I32,
                    "long" => Int::I64,
                    "unsigned int" => Int::U32,
                    "unsigned long" => {
                        let text = self.text_at(v);
                        let lit: String = text
                            .chars()
                            .take_while(|c| c.is_ascii_alphanumeric() || *c == '\'')
                            .collect();
                        if lit.to_ascii_lowercase().ends_with('z')
                            || lit.to_ascii_lowercase().ends_with("zu")
                        {
                            Int::Usize
                        } else {
                            Int::U64
                        }
                    }
                    q => {
                        return Some(self.fail_at(
                            v,
                            "R-CXX-TYPE",
                            format!("integer literal of type `{q}`: not a type of the subset"),
                        ))
                    }
                };
                Some(Some(at(ExprKind::Int { value, ty: t }, v)))
            }
            "UnaryOperator" if s(v, "opcode") == Some("-") => {
                let o = inner(v).first()?;
                let lit = self.literal(o)?;
                Some(lit.and_then(|e| match e.kind {
                    ExprKind::Int { value, ty } if ty.signed() && value >= 0 => {
                        let n = -value;
                        // `-2147483648` is `-(2147483648L)`: a long.
                        Some(at(ExprKind::Int { value: n, ty }, v))
                    }
                    _ => self.fail_at(
                        v,
                        "R-CXX-ARITH",
                        "negation of an unsigned or negative literal",
                    ),
                }))
            }
            "CXXFunctionalCastExpr" => {
                let il = inner(v).first().filter(|c| kind(c) == "InitListExpr")?;
                let t = Int::from_cxx(qual(v).trim_start_matches("const "))?;
                let [e] = inner(il) else { return None };
                let mut e = e;
                if kind(e) == "ImplicitCastExpr" && s(e, "castKind") == Some("IntegralCast") {
                    e = inner(e).first()?;
                }
                let lit = self.literal(e)?;
                Some(lit.and_then(|l| match l.kind {
                    ExprKind::Int { value, .. } if t.contains(value) => {
                        Some(at(ExprKind::Int { value, ty: t }, v))
                    }
                    _ => self.fail_at(v, "R-CXX-IMPLICIT-CONV", "literal does not fit its type"),
                }))
            }
            "CallExpr" => {
                let text = self.text_at(v);
                if !text.starts_with("std::numeric_limits") {
                    return None;
                }
                let args = template_args(text, "std::numeric_limits")?;
                let t = Int::from_cxx(args.first()?)?;
                let close = text.find(">::")?;
                let rest = &text[close + 3..];
                let value = if rest.starts_with("min()") {
                    t.min()
                } else if rest.starts_with("max()") {
                    t.max()
                } else {
                    return None;
                };
                Some(Some(at(ExprKind::Int { value, ty: t }, v)))
            }
            _ => None,
        }
    }

    // ---- values ------------------------------------------------------------

    /// An expression used by value where `expected` is the type the context
    /// requires (if known): the literal takes that type, a reference
    /// variable is dereferenced, a non-`Copy` place is cloned, and a
    /// reference or view is borrowed from an owned place.
    pub fn value(&mut self, v: &Value, expected: Option<&Ty>) -> R<Expr> {
        let e = self.raw(v, expected)?;
        self.coerce(e, expected, v, true)
    }

    /// The same, for an operand that C++ and Rust both read in place
    /// (comparisons, conditions, helper operands, indexes): never cloned.
    pub fn operand(&mut self, v: &Value, expected: Option<&Ty>) -> R<Expr> {
        let e = self.raw(v, expected)?;
        self.coerce(e, expected, v, false)
    }

    /// A condition: a `bool` operand.
    pub fn cond(&mut self, v: &Value) -> R<Expr> {
        self.operand(v, Some(&Ty::Bool))
    }

    fn is_place(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Var(_) | ExprKind::Deref(_) | ExprKind::Unbox(_) => true,
            ExprKind::Field { e, .. } | ExprKind::Index { e, .. } => {
                matches!(e.kind, ExprKind::SelfRef) || self.is_place(e)
            }
            _ => false,
        }
    }

    /// `Deref` around a reference variable (or `(*this)`) used whole.
    fn deref_whole(&self, e: Expr) -> Expr {
        let is_ref = match &e.kind {
            ExprKind::Var(n) => matches!(self.var_ty(n), Some(Ty::Ref { .. })),
            ExprKind::SelfRef => true,
            _ => false,
        };
        if is_ref {
            let p = e.pos;
            Expr::at(ExprKind::Deref(bx(e)), p)
        } else {
            e
        }
    }

    pub fn coerce(&mut self, e: Expr, expected: Option<&Ty>, v: &Value, clone: bool) -> R<Expr> {
        let mut e = e;
        if let (Some(Ty::Int(t)), ExprKind::Int { value, ty }) = (expected, &mut e.kind) {
            if ty != t {
                if !t.contains(*value) {
                    return self.fail_at(
                        v,
                        "R-CXX-IMPLICIT-CONV",
                        format!("literal {value} is not a value of {}", t.cxx()),
                    );
                }
                *ty = *t;
            }
        }
        if let Some(x) = expected.filter(|x| x.is_view()) {
            let t = self.ty_of(&e);
            let (want_mut, ok) = match (x, &t) {
                (_, None) => (
                    matches!(
                        x,
                        Ty::Ref { mutable: true, .. } | Ty::Slice { mutable: true, .. }
                    ),
                    true,
                ),
                (Ty::Ref { inner, mutable }, Some(t)) => match t {
                    Ty::Ref {
                        inner: i,
                        mutable: m,
                    } => return self.view_ok(e, Self::same_ty(i, inner) && (*m || !mutable), v),
                    t if t.is_view() => (false, false),
                    t => (*mutable, Self::same_ty(t, inner) || has_param(inner)),
                },
                (Ty::Slice { elem, mutable }, Some(t)) => match t {
                    Ty::Slice {
                        elem: el,
                        mutable: m,
                    } => return self.view_ok(e, Self::same_ty(el, elem) && (*m || !mutable), v),
                    Ty::Ref { inner, mutable: m } => match &**inner {
                        Ty::Vec(el) | Ty::Array(el, _) => {
                            return self.view_ok(e, Self::same_ty(el, elem) && (*m || !mutable), v)
                        }
                        _ => (false, false),
                    },
                    Ty::Vec(el) | Ty::Array(el, _) => (*mutable, Self::same_ty(el, elem)),
                    _ => (false, false),
                },
                (Ty::Str, Some(t)) => match t {
                    Ty::Str => return Some(e),
                    Ty::Ref { inner, .. } if **inner == Ty::String => return Some(e),
                    Ty::String => (false, true),
                    _ => (false, false),
                },
                _ => (false, false),
            };
            if !ok {
                return self.fail_at(
                    v,
                    "R-CXX-IMPLICIT-CONV",
                    format!(
                        "a value of type `{}` where `{}` is expected",
                        t.map(|t| crate::cxx_print::ty(&t)).unwrap_or_default(),
                        crate::cxx_print::ty(x)
                    ),
                );
            }
            let p = e.pos;
            return Some(Expr::at(
                ExprKind::Borrow {
                    mutable: want_mut,
                    e: bx(e),
                },
                p,
            ));
        }
        let mut e = self.deref_whole(e);
        if clone && self.is_place(&e) {
            if let Some(t) = self.ty_of(&e) {
                if !t.is_view() && !self.is_copy(&t) && !has_param(&t) {
                    let p = e.pos;
                    e = Expr::at(ExprKind::Clone(bx(e)), p);
                }
            }
        }
        match expected {
            Some(x) => self.check_ty(e, x, v),
            None => Some(e),
        }
    }

    fn view_ok(&mut self, e: Expr, ok: bool, v: &Value) -> R<Expr> {
        if ok {
            Some(e)
        } else {
            self.fail_at(
                v,
                "R-CXX-IMPLICIT-CONV",
                "a reference or view of another type",
            )
        }
    }

    /// A finding when `e`'s type is known and is not `expected`.
    pub fn check_ty(&mut self, e: Expr, expected: &Ty, v: &Value) -> R<Expr> {
        if has_param(expected) {
            return Some(e);
        }
        if let Some(t) = self.ty_of(&e) {
            if !Self::same_ty(&t, expected) && !has_param(&t) {
                return self.fail_at(
                    v,
                    "R-CXX-IMPLICIT-CONV",
                    format!(
                        "a value of type `{}` where `{}` is expected: the subset converts nothing implicitly",
                        crate::cxx_print::ty(&t),
                        crate::cxx_print::ty(expected)
                    ),
                );
            }
        }
        Some(e)
    }

    /// The left side of an assignment.
    pub fn place(&mut self, v: &Value) -> R<Expr> {
        let e = self.raw(v, None)?;
        let e = self.deref_whole(e);
        if !self.is_place(&e) {
            return self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                "assignment to something that is not a place",
            );
        }
        Some(e)
    }

    /// The operand of a `switch`: an integer promotion of a narrow type
    /// is fine.
    pub fn switch_operand(&mut self, v: &Value) -> R<Expr> {
        let v = Self::skip_parens(v);
        if kind(v) == "ImplicitCastExpr" && s(v, "castKind") == Some("IntegralCast") {
            let o = inner(v).first()?;
            let e = self.operand(o, None)?;
            if let Some(Ty::Int(t)) = self.ty_of(&e) {
                if t.bits() < 32 {
                    return Some(e);
                }
            }
            return self.fail_at(
                v,
                "R-CXX-IMPLICIT-CONV",
                "implicit conversion of a switch operand",
            );
        }
        self.operand(v, None)
    }

    /// One side of a comparison: a literal, or an operand with the integer
    /// promotion of a narrow type stripped.
    fn cmp_side(&mut self, v: &Value) -> R<(Expr, bool)> {
        let v = Self::skip_parens(v);
        if kind(v) == "ImplicitCastExpr"
            && s(v, "castKind") == Some("IntegralCast")
            && !flag(v, "isPartOfExplicitCast")
        {
            let o = inner(v).first()?;
            if let Some(l) = self.literal(o) {
                return Some((l?, true));
            }
            let e = self.operand(o, None)?;
            let narrow = match self.ty_of(&e) {
                Some(Ty::Int(t)) => t.bits() < 32,
                Some(Ty::Bool) => true,
                _ => false,
            };
            if narrow && qual(v).trim_start_matches("const ") == "int" {
                return Some((e, false));
            }
            return self.fail_at(
                v,
                "R-CXX-MIXED",
                "the operands of a comparison have different types",
            );
        }
        if let Some(l) = self.literal(v) {
            return Some((l?, true));
        }
        Some((self.operand(v, None)?, false))
    }

    /// Gives a literal operand the type of the other operand.
    fn unify(&mut self, l: &mut Expr, r: &mut Expr, v: &Value, rule: &str) -> R<()> {
        let (lt, rt) = (self.ty_of(l), self.ty_of(r));
        let l_lit = matches!(l.kind, ExprKind::Int { .. });
        let r_lit = matches!(r.kind, ExprKind::Int { .. });
        let retype = |e: &mut Expr, t: Int| -> bool {
            if let ExprKind::Int { value, ty } = &mut e.kind {
                if t.contains(*value) {
                    *ty = t;
                    return true;
                }
            }
            false
        };
        match (lt, rt) {
            (Some(Ty::Int(a)), Some(Ty::Int(b))) if a != b => {
                let ok = if l_lit && !r_lit {
                    retype(l, b)
                } else if r_lit && !l_lit {
                    retype(r, a)
                } else {
                    false
                };
                if !ok {
                    return self.fail_at(
                        v,
                        rule,
                        format!("operands of types {} and {}", a.cxx(), b.cxx()),
                    );
                }
            }
            (Some(a), Some(b)) if !Self::same_ty(&a, &b) && !has_param(&a) && !has_param(&b) => {
                return self.fail_at(v, rule, "the operands have different types");
            }
            _ => {}
        }
        Some(())
    }

    fn compare(&mut self, op: BinOp, l: &Value, r: &Value, v: &Value) -> R<Expr> {
        let ls = self.cmp_side(l);
        let rs = self.cmp_side(r);
        let ((mut le, _), (mut re, _)) = (ls?, rs?);
        self.unify(&mut le, &mut re, v, "R-CXX-MIXED")?;
        Some(at(
            ExprKind::Binary {
                op,
                l: bx(le),
                r: bx(re),
            },
            v,
        ))
    }

    // ---- the expression walk -------------------------------------------

    /// An expression as written, without the implicit nodes `coerce` adds
    /// for its context.
    pub fn raw(&mut self, v: &Value, expected: Option<&Ty>) -> R<Expr> {
        if let Some(l) = self.literal(v) {
            return l;
        }
        let v = Self::skip_cleanups(v);
        if let Some(l) = self.literal(v) {
            return l;
        }
        let kids = inner(v);
        match kind(v) {
            "CXXBoolLiteralExpr" => Some(at(ExprKind::Bool(flag(v, "value")), v)),
            "StringLiteral" => match s(v, "value").and_then(unescape) {
                Some(t) => Some(at(ExprKind::Str(t), v)),
                None => self.fail_at(
                    v,
                    "R-CXX-UNSUPPORTED",
                    "string literal outside printable ASCII and the escapes \\n \\t \\\\ \\\"",
                ),
            },
            "DeclRefExpr" => self.decl_ref(v, expected),
            "ImplicitCastExpr" => {
                let ck = s(v, "castKind").unwrap_or("");
                if ck == "IntegralCast" {
                    if let Some(l) = kids.first().and_then(|o| self.literal(o)) {
                        let mut l = l?;
                        if let (ExprKind::Int { value, ty }, Some(t)) = (
                            &mut l.kind,
                            Int::from_cxx(qual(v).trim_start_matches("const ")),
                        ) {
                            if expected.is_none() && t.contains(*value) {
                                *ty = t;
                            }
                        }
                        return Some(l);
                    }
                }
                self.fail_at(
                    v,
                    "R-CXX-IMPLICIT-CONV",
                    format!(
                        "implicit conversion ({ck}) to `{}`: the subset converts nothing implicitly",
                        qual(v)
                    ),
                )
            }
            "MemberExpr" => self.member(v),
            "CallExpr" => self.call(v, expected),
            "CXXMemberCallExpr" => self.member_call(v, expected),
            "CXXOperatorCallExpr" => self.operator_call(v),
            "UnaryOperator" => self.unary(v),
            "BinaryOperator" => self.binary(v),
            "CXXRewrittenBinaryOperator" => {
                let sem = kids.first()?;
                if kind(sem) == "UnaryOperator" && s(sem, "opcode") == Some("!") {
                    let c = Self::skip_cleanups(inner(sem).first()?);
                    if kind(c) == "CXXOperatorCallExpr"
                        && Self::operator_name(c) == Some("operator==")
                    {
                        let k = inner(c);
                        return self.compare(BinOp::Ne, k.get(1)?, k.get(2)?, v);
                    }
                }
                self.raw(sem, expected)
            }
            "ConditionalOperator" => {
                let c = self.cond(kids.first()?);
                // Bound to a reference, the conditional is borrowed as a
                // whole (`&(if c { a } else { b })`): its branches are
                // values of the referenced type.
                let expected = match expected {
                    Some(Ty::Ref { inner, .. }) => Some(&**inner),
                    e => e,
                };
                let t = self.value(kids.get(1)?, expected);
                let f = self.value(kids.get(2)?, expected);
                let (c, mut t, mut f) = (c?, t?, f?);
                if expected.is_none() {
                    self.unify(&mut t, &mut f, v, "R-CXX-IMPLICIT-CONV")?;
                }
                Some(at(
                    ExprKind::Cond {
                        c: bx(c),
                        t: bx(t),
                        f: bx(f),
                    },
                    v,
                ))
            }
            "CXXStaticCastExpr" => {
                let q = qual(v).trim_start_matches("const ").to_string();
                let Some(t) = Int::from_cxx(&q) else {
                    return self.fail_at(
                        v,
                        "R-CXX-CAST",
                        format!("static_cast to `{q}`: only conversions to integer types are in the subset"),
                    );
                };
                let mut o = kids.first()?;
                while kind(o) == "ImplicitCastExpr" && flag(o, "isPartOfExplicitCast") {
                    o = inner(o).first()?;
                }
                let e = self.operand(o, None)?;
                match self.ty_of(&e) {
                    Some(Ty::Int(_) | Ty::Bool) => {}
                    Some(Ty::Named(n))
                        if matches!(self.prog.type_def(&n), Some(TypeDef::Enum { .. })) => {}
                    Some(Ty::Param(_)) | None => {}
                    Some(other) => {
                        return self.fail_at(
                            v,
                            "R-CXX-CAST",
                            format!("static_cast from `{}`", crate::cxx_print::ty(&other)),
                        )
                    }
                }
                Some(at(
                    ExprKind::Cast {
                        kind: CastKind::As,
                        ty: t,
                        e: bx(e),
                    },
                    v,
                ))
            }
            "CStyleCastExpr" => self.fail_at(
                v,
                "R-CXX-CAST",
                "C-style casts are not in the subset: use static_cast",
            ),
            "CXXReinterpretCastExpr" | "CXXConstCastExpr" | "CXXDynamicCastExpr" => self.fail_at(
                v,
                "R-CXX-CAST",
                "reinterpret_cast, const_cast and dynamic_cast have no image",
            ),
            "CXXFunctionalCastExpr"
            | "CXXTemporaryObjectExpr"
            | "CXXConstructExpr"
            | "InitListExpr" => self.construct(v, expected),
            "CXXThisExpr" => self.fail_at(
                v,
                "R-CXX-POINTER",
                "`this` is a pointer: write `this->x` or `(*this)`",
            ),
            "CXXNullPtrLiteralExpr" => {
                self.fail_at(v, "R-CXX-POINTER", "nullptr is not in the subset")
            }
            "CXXNewExpr" | "CXXDeleteExpr" => self.fail_at(
                v,
                "R-CXX-POINTER",
                "new and delete are not in the subset (S1 has std::make_unique)",
            ),
            "CXXThrowExpr" => {
                self.fail_at(v, "R-CXX-EXCEPTION", "exceptions are not in the subset")
            }
            "LambdaExpr" => self.fail_at(
                v,
                "R-CXX-LAMBDA",
                "a lambda is in the subset only as the initialiser of a `const auto` local",
            ),
            "CompoundAssignOperator" => self.fail_at(
                v,
                "R-CXX-SIDE-EFFECT",
                "compound assignment is not in the subset: write `x = cb::add(x, y);`",
            ),
            "ArraySubscriptExpr" => {
                self.fail_at(v, "R-CXX-C-ARRAY", "indexing a C array or a pointer")
            }
            k => self.fail_at(v, "R-CXX-UNSUPPORTED", format!("`{k}` is not modelled")),
        }
    }

    fn decl_ref(&mut self, v: &Value, expected: Option<&Ty>) -> R<Expr> {
        let (k, n) = referenced(v);
        match k {
            "VarDecl" | "ParmVarDecl" => {
                if self.var_ty(n).is_some() {
                    return Some(at(ExprKind::Var(n.to_string()), v));
                }
                if self.poisoned.contains(n) {
                    return None;
                }
                if n == "nullopt" {
                    return match expected {
                        Some(t @ Ty::Option(_)) => Some(at(ExprKind::None_(t.clone()), v)),
                        _ => self.fail_at(
                            v,
                            "R-CXX-UNSUPPORTED",
                            "std::nullopt where the optional's type is not known",
                        ),
                    };
                }
                self.fail_at(
                    v,
                    "R-CXX-UNSUPPORTED",
                    format!("`{n}` is not a variable of the program"),
                )
            }
            "EnumConstantDecl" => {
                let en = referenced_qual(v).trim_start_matches("const ").to_string();
                Some(at(
                    ExprKind::Variant {
                        enum_name: en,
                        variant: n.to_string(),
                    },
                    v,
                ))
            }
            _ => self.fail_at(v, "R-CXX-UNSUPPORTED", format!("`{n}` used as a value")),
        }
    }

    /// The object of `b->` for a `std::unique_ptr` (`operator->`), or of
    /// `this->`.
    fn arrow_base(&mut self, base: &Value) -> R<Expr> {
        let b = Self::skip_cleanups(base);
        if kind(b) == "CXXThisExpr" {
            return Some(at(ExprKind::SelfRef, b));
        }
        if kind(b) == "CXXOperatorCallExpr" && Self::operator_name(b) == Some("operator->") {
            let o = self.raw(inner(b).get(1)?, None)?;
            return Some(at(ExprKind::Unbox(bx(o)), b));
        }
        self.fail_at(base, "R-CXX-POINTER", "`->` on a pointer")
    }

    fn member(&mut self, v: &Value) -> R<Expr> {
        let name = s(v, "name").unwrap_or("").to_string();
        let base = inner(v).first()?;
        let e = if flag(v, "isArrow") {
            self.arrow_base(base)?
        } else {
            self.raw(base, None)?
        };
        let t = self.ty_of(&e);
        let ok = t
            .as_ref()
            .and_then(Self::struct_of)
            .and_then(|s| self.fields(s))
            .is_some_and(|fs| fs.iter().any(|f| f.name == name));
        if !ok {
            return self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                format!("member `{name}` is not a field of a struct of the program"),
            );
        }
        Some(at(ExprKind::Field { e: bx(e), name }, v))
    }

    fn unary(&mut self, v: &Value) -> R<Expr> {
        let op = s(v, "opcode").unwrap_or("");
        let o = inner(v).first()?;
        match op {
            "!" => {
                let e = self.cond(o)?;
                Some(at(
                    ExprKind::Unary {
                        op: UnOp::Not,
                        e: bx(e),
                    },
                    v,
                ))
            }
            "-" => self.fail_at(v, "R-CXX-ARITH", "raw `-` on an integer: write cb::neg(x)"),
            "~" => self.fail_at(
                v,
                "R-CXX-ARITH",
                "raw `~` on an integer: write cb::bit_not(x)",
            ),
            "+" => self.fail_at(v, "R-CXX-ARITH", "unary `+` promotes its operand"),
            "++" | "--" => self.fail_at(
                v,
                "R-CXX-SIDE-EFFECT",
                format!("`{op}` is not in the subset: write `x = cb::add(x, 1);`"),
            ),
            "*" if kind(Self::skip_cleanups(o)) == "CXXThisExpr" => Some(at(ExprKind::SelfRef, v)),
            "&" | "*" => self.fail_at(v, "R-CXX-POINTER", "pointers are not in the subset"),
            _ => self.fail_at(v, "R-CXX-UNSUPPORTED", format!("operator `{op}`")),
        }
    }

    fn binary(&mut self, v: &Value) -> R<Expr> {
        let op = s(v, "opcode").unwrap_or("");
        let kids = inner(v);
        let (l, r) = (kids.first()?, kids.get(1)?);
        if let Some(c) = cmp_op(op) {
            return self.compare(c, l, r, v);
        }
        match op {
            "&&" | "||" => {
                let le = self.cond(l);
                let re = self.cond(r);
                Some(at(
                    ExprKind::Binary {
                        op: if op == "&&" { BinOp::And } else { BinOp::Or },
                        l: bx(le?),
                        r: bx(re?),
                    },
                    v,
                ))
            }
            "=" => self.fail_at(v, "R-CXX-SIDE-EFFECT", "an assignment used as a value"),
            "," => self.fail_at(v, "R-CXX-CONTROL", "the comma operator is not in the subset"),
            _ => match ARITH.iter().find(|(t, _)| *t == op) {
                Some((_, h)) => self.fail_at(
                    v,
                    "R-CXX-ARITH",
                    format!("raw `{op}` on integers: write cb::{h}(a, b), which aborts where Rust panics"),
                ),
                None => self.fail_at(v, "R-CXX-UNSUPPORTED", format!("operator `{op}`")),
            },
        }
    }

    fn operator_call(&mut self, v: &Value) -> R<Expr> {
        let name = Self::operator_name(v).unwrap_or("").to_string();
        let kids = inner(v);
        let ops: Vec<&Value> = kids.iter().skip(1).collect();
        match name.as_str() {
            "operator[]" if ops.len() == 2 => {
                let e = self.raw(ops[0], None)?;
                let idx = self.operand(ops[1], Some(&Ty::Int(Int::Usize)))?;
                match self.ty_of(&e).map(Self::unref) {
                    Some(Ty::Array(..) | Ty::Vec(_) | Ty::Slice { .. }) => {}
                    _ => {
                        return self.fail_at(
                            v,
                            "R-CXX-UNSUPPORTED",
                            "indexing something that is not an array, a vector or a span",
                        )
                    }
                }
                Some(at(
                    ExprKind::Index {
                        e: bx(e),
                        idx: bx(idx),
                    },
                    v,
                ))
            }
            "operator*" if ops.len() == 1 => {
                let e = self.raw(ops[0], None)?;
                if !matches!(self.ty_of(&e).map(Self::unref), Some(Ty::Boxed(_))) {
                    return self.fail_at(
                        v,
                        "R-CXX-UNSUPPORTED",
                        "`*` on something that is not a std::unique_ptr",
                    );
                }
                Some(at(ExprKind::Unbox(bx(e)), v))
            }
            "operator()" => self.call_local(v, &ops),
            "operator==" | "operator!=" | "operator<" | "operator<=" | "operator>"
            | "operator>="
                if ops.len() == 2 =>
            {
                let op = cmp_op(&name["operator".len()..])?;
                let l = self.operand(ops[0], None);
                let r = self.operand(ops[1], None);
                let (mut l, mut r) = (l?, r?);
                if !matches!(self.ty_of(&l).map(Self::unref), Some(Ty::String | Ty::Str)) {
                    return self.fail_at(
                        v,
                        "R-CXX-UNSUPPORTED",
                        "comparison of values that are not integers, bools, enums or strings",
                    );
                }
                self.unify(&mut l, &mut r, v, "R-CXX-MIXED")?;
                Some(at(
                    ExprKind::Binary {
                        op,
                        l: bx(l),
                        r: bx(r),
                    },
                    v,
                ))
            }
            "operator=" => self.fail_at(v, "R-CXX-SIDE-EFFECT", "an assignment used as a value"),
            n if n.ends_with('=') && n.len() > "operator=".len() && !n.ends_with("==") => self
                .fail_at(
                    v,
                    "R-CXX-SIDE-EFFECT",
                    format!("`{n}` is a compound assignment"),
                ),
            "operator++" | "operator--" => {
                self.fail_at(v, "R-CXX-SIDE-EFFECT", format!("`{name}`"))
            }
            _ => self.fail_at(v, "R-CXX-UNSUPPORTED", format!("`{name}` is not modelled")),
        }
    }

    /// Arguments to parameters of known types.
    pub fn args_for(
        &mut self,
        args: &[&Value],
        params: &[Ty],
        v: &Value,
        what: &str,
    ) -> R<Vec<Expr>> {
        if args.len() != params.len() {
            return self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                format!("{what}: wrong number of arguments"),
            );
        }
        let mut out = Vec::new();
        let mut ok = true;
        for (a, p) in args.iter().zip(params) {
            let e = if has_param(p) && !p.is_view() {
                self.value(a, None)
            } else {
                self.value(a, Some(p))
            };
            match e {
                Some(e) => out.push(e),
                None => ok = false,
            }
        }
        ok.then_some(out)
    }

    /// An argument a runtime print function takes by `const T&`.
    fn by_ref(&mut self, a: &Value) -> R<Expr> {
        let e = self.raw(a, None)?;
        match self.ty_of(&e) {
            Some(t) if t.is_view() => Some(e),
            _ => {
                let p = e.pos;
                Some(Expr::at(
                    ExprKind::Borrow {
                        mutable: false,
                        e: bx(e),
                    },
                    p,
                ))
            }
        }
    }

    fn call(&mut self, v: &Value, expected: Option<&Ty>) -> R<Expr> {
        let kids = inner(v);
        let mut callee = Self::skip_cleanups(kids.first()?);
        while kind(callee) == "ImplicitCastExpr" {
            callee = inner(callee).first()?;
        }
        let args = args_of(&kids[1..]);
        let text = self.text_at(callee);
        let (rk, name) = match kind(callee) {
            "DeclRefExpr" => referenced(callee),
            "UnresolvedLookupExpr" => ("FunctionDecl", s(callee, "name").unwrap_or("")),
            k => return self.fail_at(v, "R-CXX-UNSUPPORTED", format!("call through `{k}`")),
        };
        let name = name.to_string();
        if text.starts_with("cb::") {
            return self.helper(&name, text, &args, v);
        }
        if text.starts_with("std::") {
            return self.std_call(&name, text, &args, v, expected);
        }
        if rk == "CXXMethodDecl" {
            return self.assoc_call(text, &name, &args, v);
        }
        if rk == "FunctionDecl" {
            if let Some(sig) = self.fns.get(&name).cloned() {
                let a = self.args_for(&args, &sig.params, v, &name)?;
                return Some(at(
                    ExprKind::Call {
                        func: name,
                        args: a,
                    },
                    v,
                ));
            }
        }
        self.fail_at(
            v,
            "R-CXX-UNSUPPORTED",
            format!("call of `{name}`, not a function of the program or the runtime"),
        )
    }

    fn helper(&mut self, name: &str, text: &str, args: &[&Value], v: &Value) -> R<Expr> {
        let n = args.len();
        if let Some(op) = helper_op(name) {
            if n != 2 {
                return self.fail_at(
                    v,
                    "R-CXX-UNSUPPORTED",
                    format!("cb::{name} takes two operands"),
                );
            }
            let l = self.operand(args[0], None);
            let r = self.operand(args[1], None);
            let (mut l, mut r) = (l?, r?);
            if !matches!(op, BinOp::Shl | BinOp::Shr) {
                self.unify(&mut l, &mut r, v, "R-CXX-IMPLICIT-CONV")?;
            }
            return Some(at(
                ExprKind::Binary {
                    op,
                    l: bx(l),
                    r: bx(r),
                },
                v,
            ));
        }
        let wrapping = match name {
            "wrapping_add" => Some(Method::WrappingAdd),
            "wrapping_sub" => Some(Method::WrappingSub),
            "wrapping_mul" => Some(Method::WrappingMul),
            "wrapping_neg" => Some(Method::WrappingNeg),
            _ => None,
        };
        if let Some(m) = wrapping {
            let want = if m == Method::WrappingNeg { 1 } else { 2 };
            if n != want {
                return self.fail_at(
                    v,
                    "R-CXX-UNSUPPORTED",
                    format!("cb::{name}: wrong number of arguments"),
                );
            }
            let mut recv = self.operand(args[0], None)?;
            let mut rest = Vec::new();
            if n == 2 {
                let mut b = self.operand(args[1], None)?;
                self.unify(&mut recv, &mut b, v, "R-CXX-IMPLICIT-CONV")?;
                rest.push(b);
            }
            return Some(at(
                ExprKind::Method {
                    recv: bx(recv),
                    m,
                    args: rest,
                },
                v,
            ));
        }
        match (name, n) {
            ("neg", 1) | ("bit_not", 1) => {
                let e = self.operand(args[0], None)?;
                let op = if name == "neg" {
                    UnOp::Neg
                } else {
                    UnOp::BitNot
                };
                Some(at(ExprKind::Unary { op, e: bx(e) }, v))
            }
            ("print", 1) | ("println", 1) => {
                let a = self.by_ref(args[0])?;
                let f = if name == "print" {
                    Builtin::Print
                } else {
                    Builtin::Println
                };
                Some(at(ExprKind::Builtin { f, args: vec![a] }, v))
            }
            ("abort", 0) => Some(at(
                ExprKind::Builtin {
                    f: Builtin::Abort,
                    args: vec![],
                },
                v,
            )),
            ("narrow", 1) => {
                let t = template_args(text, "cb::narrow")
                    .and_then(|a| a.first().and_then(|t| Int::from_cxx(t)));
                let Some(t) = t else {
                    return self.fail_at(
                        v,
                        "R-CXX-UNSUPPORTED",
                        "cb::narrow<T> names an integer type",
                    );
                };
                let e = self.operand(args[0], None)?;
                Some(at(
                    ExprKind::Cast {
                        kind: CastKind::Checked,
                        ty: t,
                        e: bx(e),
                    },
                    v,
                ))
            }
            ("array_repeat", 1) => {
                let ta = template_args(text, "cb::array_repeat").unwrap_or_default();
                let [t, l] = ta.as_slice() else {
                    return self.fail_at(
                        v,
                        "R-CXX-UNSUPPORTED",
                        "cb::array_repeat<T, N> names its type and length",
                    );
                };
                let (elem, _) = self.ty_spelled(t, v)?;
                let len = match types::len_value(l) {
                    Some(n) => Len::Lit(n),
                    None if self.consts.contains_key(l.as_str()) => Len::Const(l.clone()),
                    None => {
                        return self.fail_at(v, "R-CXX-UNSUPPORTED", format!("array length `{l}`"))
                    }
                };
                let value = self.value(args[0], Some(&elem))?;
                Some(at(
                    ExprKind::ArrayRepeat {
                        elem,
                        value: bx(value),
                        len,
                    },
                    v,
                ))
            }
            _ => self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                format!("`cb::{name}` with {n} arguments"),
            ),
        }
    }

    fn std_call(
        &mut self,
        name: &str,
        text: &str,
        args: &[&Value],
        v: &Value,
        expected: Option<&Ty>,
    ) -> R<Expr> {
        match (name, args.len()) {
            ("move", 1) => {
                let e = self.raw(args[0], None)?;
                if !matches!(e.kind, ExprKind::Var(_)) {
                    return self.fail_at(
                        v,
                        "R-CXX-UNSUPPORTED",
                        "std::move of something that is not a local variable",
                    );
                }
                Some(at(ExprKind::Move(bx(e)), v))
            }
            ("make_optional", 1) => {
                let inner_t = match expected {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                let e = self.value(args[0], inner_t.as_ref())?;
                Some(at(ExprKind::Some_(bx(e)), v))
            }
            ("make_unique", 1) => {
                let t = template_args(text, "std::make_unique").and_then(|a| a.into_iter().next());
                let Some(t) = t else {
                    return self.fail_at(
                        v,
                        "R-CXX-UNSUPPORTED",
                        "std::make_unique<T> names its type",
                    );
                };
                let (t, _) = self.ty_spelled(&t, v)?;
                let e = self.value(args[0], Some(&t))?;
                Some(at(ExprKind::BoxNew { ty: t, e: bx(e) }, v))
            }
            _ => self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                format!("`std::{name}` is not modelled here"),
            ),
        }
    }

    fn member_call(&mut self, v: &Value, expected: Option<&Ty>) -> R<Expr> {
        let kids = inner(v);
        let callee = kids.first()?;
        if kind(callee) != "MemberExpr" {
            return self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                "member call through a pointer to member",
            );
        }
        let name = s(callee, "name").unwrap_or("").to_string();
        let base = inner(callee).first()?;
        let args = args_of(&kids[1..]);
        let recv = if flag(callee, "isArrow") {
            self.arrow_base(base)?
        } else {
            self.raw(base, None)?
        };
        let rt = self.ty_of(&recv).map(Self::unref);
        if name.starts_with("operator ") {
            return Some(recv);
        }
        if let Some(Ty::Named(st)) = &rt {
            return self.method_call(st.clone(), recv, &name, &args, v);
        }
        let _ = expected;
        let one = |w: &mut Self, ty: Option<&Ty>, clone: bool| -> R<Vec<Expr>> {
            match args.as_slice() {
                [a] => {
                    let e = if clone {
                        w.value(a, ty)
                    } else {
                        w.operand(a, ty)
                    };
                    Some(vec![e?])
                }
                _ => w.fail_at(
                    v,
                    "R-CXX-UNSUPPORTED",
                    format!("`{name}` with {} arguments", args.len()),
                ),
            }
        };
        let none = |w: &mut Self| -> R<Vec<Expr>> {
            if args.is_empty() {
                Some(Vec::new())
            } else {
                w.fail_at(v, "R-CXX-UNSUPPORTED", format!("`{name}` with arguments"))
            }
        };
        let usize_t = Ty::Int(Int::Usize);
        let (m, a) = match (name.as_str(), &rt) {
            (
                "size",
                Some(Ty::Vec(_) | Ty::Array(..) | Ty::Slice { .. } | Ty::String | Ty::Str),
            ) => (Method::Len, none(self)?),
            (
                "empty",
                Some(Ty::Vec(_) | Ty::Array(..) | Ty::Slice { .. } | Ty::String | Ty::Str),
            ) => (Method::IsEmpty, none(self)?),
            ("push_back", Some(Ty::Vec(t))) => {
                let t = (**t).clone();
                (Method::Push, one(self, Some(&t), true)?)
            }
            ("pop_back", Some(Ty::Vec(_))) => (Method::PopBack, none(self)?),
            ("clear", Some(Ty::Vec(_) | Ty::String)) => (Method::Clear, none(self)?),
            ("has_value", Some(Ty::Option(_))) => (Method::IsSome, none(self)?),
            ("has_value", Some(Ty::Result(..))) => (Method::IsOk, none(self)?),
            ("value", Some(Ty::Option(_) | Ty::Result(..))) => (Method::Unwrap, none(self)?),
            ("value_or", Some(Ty::Option(t))) => {
                let t = (**t).clone();
                (Method::UnwrapOr, one(self, Some(&t), true)?)
            }
            ("error", Some(Ty::Result(..))) => (Method::UnwrapErr, none(self)?),
            ("append", Some(Ty::String)) => (Method::PushStr, one(self, Some(&Ty::Str), true)?),
            ("subspan" | "first", Some(Ty::Slice { mutable, .. })) => {
                let mutable = *mutable;
                let mut a = one(self, Some(&usize_t), false)?;
                let x = bx(a.remove(0));
                let kind = if name == "subspan" {
                    ExprKind::SliceFrom {
                        e: bx(recv),
                        start: x,
                        mutable,
                    }
                } else {
                    ExprKind::SliceTo {
                        e: bx(recv),
                        end: x,
                        mutable,
                    }
                };
                return Some(at(kind, v));
            }
            _ => {
                return self.fail_at(
                    v,
                    "R-CXX-UNSUPPORTED",
                    format!(
                        "method `{name}` of `{}` is not modelled",
                        rt.map(|t| crate::cxx_print::ty(&t))
                            .unwrap_or_else(|| "?".into())
                    ),
                )
            }
        };
        Some(at(
            ExprKind::Method {
                recv: bx(recv),
                m,
                args: a,
            },
            v,
        ))
    }

    /// `T{...}`, `T(...)` and `{...}`: literals of structs, arrays,
    /// vectors, strings and (S1) results, sums and constructor calls.
    fn construct(&mut self, v: &Value, expected: Option<&Ty>) -> R<Expr> {
        let q = qual(v).trim_start_matches("const ").to_string();
        if q.starts_with("std::unexpected") {
            let a = self.ctor_args(v);
            let [x] = a.as_slice() else {
                return self.fail_at(v, "R-CXX-UNSUPPORTED", "std::unexpected takes one argument");
            };
            let et = match expected {
                Some(Ty::Result(_, e)) => Some((**e).clone()),
                _ => None,
            };
            let e = self.value(x, et.as_ref())?;
            return Some(at(ExprKind::Err_(bx(e)), v));
        }
        let t = if kind(v) == "InitListExpr" {
            match expected {
                Some(t) => t.clone(),
                None => {
                    return self.fail_at(
                        v,
                        "R-CXX-UNSUPPORTED",
                        "a braced list whose type is not known: write `T{...}`",
                    )
                }
            }
        } else {
            let names_ok = !q.is_empty();
            if !names_ok {
                return self.fail_at(v, "R-CXX-UNSUPPORTED", "construction of an unnamed type");
            }
            self.ty_spelled(&q, v)?.0
        };
        let fc = kind(v) == "CXXFunctionalCastExpr";
        let child = if fc {
            inner(v).first().map(Self::skip_binds)
        } else {
            None
        };
        let braced = kind(v) == "InitListExpr"
            || child.is_some_and(|c| kind(c) == "InitListExpr" || flag(c, "list"))
            || flag(v, "list");
        let args = self.ctor_args(v);
        match &t {
            Ty::Int(_) | Ty::Bool => self.fail_at(v, "R-CXX-CAST", format!("`{q}(e)` / `{q}{{e}}` is a cast: write static_cast<{q}>(e)")),
            Ty::Named(n) => {
                let n = n.clone();
                if self.methods.contains_key(&(n.clone(), "new".into())) {
                    let sig = self.methods[&(n.clone(), "new".into())].clone();
                    let a = self.args_for(&args, &sig.params, v, &n)?;
                    return Some(at(ExprKind::AssocCall { ty: n, func: "new".into(), args: a }, v));
                }
                match self.prog.type_def(&n).cloned() {
                    Some(TypeDef::Struct { fields, .. }) => {
                        if !braced || args.len() != fields.len()
                            || args.iter().any(|a| matches!(kind(a), "ImplicitValueInitExpr" | "CXXDefaultInitExpr"))
                        {
                            return self.fail_at(v, "R-CXX-UNSUPPORTED", format!("a literal of `{n}` initialises every field, in order: `{n}{{.f = e, ..}}`"));
                        }
                        let mut fs = Vec::new();
                        let mut ok = true;
                        for (a, f) in args.iter().zip(&fields) {
                            match self.value(a, Some(&f.ty)) {
                                Some(e) => fs.push((f.name.clone(), e)),
                                None => ok = false,
                            }
                        }
                        ok.then(|| at(ExprKind::StructLit { name: n, fields: fs }, v))
                    }
                    Some(TypeDef::Sum { variants, .. }) => {
                        let [a] = args.as_slice() else {
                            return self.fail_at(v, "R-CXX-UNSUPPORTED", "a sum value is built from one payload");
                        };
                        let e = self.value(a, None)?;
                        let var = self.ty_of(&e).and_then(|t| Self::struct_of(&t).map(str::to_string));
                        match var.filter(|x| variants.contains(x)) {
                            Some(var) => Some(at(ExprKind::SumLit { sum: n, variant: var, e: bx(e) }, v)),
                            None => self.fail_at(v, "R-CXX-UNSUPPORTED", "the payload is not an alternative of the sum"),
                        }
                    }
                    _ => self.fail_at(v, "R-CXX-UNSUPPORTED", format!("construction of `{n}`")),
                }
            }
            Ty::Array(elem, len) => {
                let elems: Vec<&Value> = match args.as_slice() {
                    [il] if kind(il) == "InitListExpr" => inner(il).iter().collect(),
                    a => a.to_vec(),
                };
                if elems.is_empty() || matches!(len, Len::Lit(n) if *n != elems.len() as u64)
                    || elems.iter().any(|a| kind(a) == "ImplicitValueInitExpr")
                    || v.get("array_filler").is_some()
                {
                    return self.fail_at(v, "R-CXX-UNSUPPORTED", "an array literal lists every element (write cb::array_repeat for repeats)");
                }
                let elem = (**elem).clone();
                let mut es = Vec::new();
                let mut ok = true;
                for a in elems {
                    match self.value(a, Some(&elem)) {
                        Some(e) => es.push(e),
                        None => ok = false,
                    }
                }
                ok.then(|| at(ExprKind::ArrayLit { elem, elems: es }, v))
            }
            Ty::Vec(elem) => {
                let elem = (**elem).clone();
                if let Some(il) = args.iter().find(|a| kind(a) == "CXXStdInitializerListExpr") {
                    let list = inner(Self::skip_cleanups(inner(il).first()?)).to_vec();
                    let mut es = Vec::new();
                    let mut ok = true;
                    for a in &list {
                        match self.value(a, Some(&elem)) {
                            Some(e) => es.push(e),
                            None => ok = false,
                        }
                    }
                    return ok.then(|| at(ExprKind::VecLit { elem, elems: es }, v));
                }
                match args.as_slice() {
                    [] if braced => Some(at(ExprKind::VecLit { elem, elems: vec![] }, v)),
                    [n, x] if !braced => {
                        let count = self.operand(n, Some(&Ty::Int(Int::Usize)));
                        let value = self.value(x, Some(&elem));
                        Some(at(ExprKind::VecRepeat { elem, value: bx(value?), count: bx(count?) }, v))
                    }
                    _ => self.fail_at(v, "R-CXX-UNSUPPORTED", "a vector is built as `std::vector<T>{a, b}` or `std::vector<T>(n, x)`"),
                }
            }
            Ty::String => match args.as_slice() {
                [a] if braced => {
                    let e = self.value(a, Some(&Ty::Str))?;
                    Some(at(ExprKind::StringFrom(bx(e)), v))
                }
                _ => self.fail_at(v, "R-CXX-UNSUPPORTED", "a string is built as `std::string{s}` from a string_view"),
            },
            Ty::Str => match args.as_slice() {
                [a] => {
                    let recv = self.raw(a, None)?;
                    if self.ty_of(&recv).map(Self::unref) != Some(Ty::String) {
                        return self.fail_at(v, "R-CXX-UNSUPPORTED", "std::string_view(s) views a std::string");
                    }
                    Some(at(ExprKind::Method { recv: bx(recv), m: Method::AsStr, args: vec![] }, v))
                }
                _ => self.fail_at(v, "R-CXX-UNSUPPORTED", "std::string_view(s) takes one string"),
            },
            Ty::Result(ok_t, _) => match args.as_slice() {
                [tag, x] if kind(Self::skip_cleanups(tag)) == "DeclRefExpr" && referenced(Self::skip_cleanups(tag)).1 == "in_place" => {
                    let ok_t = (**ok_t).clone();
                    let e = self.value(x, Some(&ok_t))?;
                    Some(at(ExprKind::Ok_ { ty: t.clone(), e: bx(e) }, v))
                }
                _ => self.fail_at(v, "R-CXX-UNSUPPORTED", "a result is built as `std::expected<T, E>{std::in_place, e}` or `std::unexpected(e)`"),
            },
            _ => self.fail_at(v, "R-CXX-UNSUPPORTED", format!("construction of `{q}` (write std::make_optional / std::nullopt for optionals)")),
        }
    }

    fn skip_binds(v: &Value) -> &Value {
        let mut v = v;
        while matches!(
            kind(v),
            "CXXBindTemporaryExpr" | "ExprWithCleanups" | "MaterializeTemporaryExpr"
        ) {
            match inner(v).first() {
                Some(c) => v = c,
                None => break,
            }
        }
        v
    }

    /// The arguments of a construction node: the elements of its braced
    /// list or the arguments of its constructor.
    fn ctor_args<'v>(&self, v: &'v Value) -> Vec<&'v Value> {
        match kind(v) {
            "InitListExpr" => inner(v).iter().collect(),
            "CXXFunctionalCastExpr" => match inner(v).first().map(Self::skip_binds) {
                Some(c) if kind(c) == "InitListExpr" => inner(c).iter().collect(),
                Some(c) if matches!(kind(c), "CXXConstructExpr" | "CXXTemporaryObjectExpr") => {
                    args_of(inner(c))
                }
                Some(c) => vec![c],
                None => Vec::new(),
            },
            _ => args_of(inner(v)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_arguments_split_at_top_level_commas() {
        assert_eq!(
            template_args(
                "cb::array_repeat<std::array<std::int32_t, 2>, N>(x)",
                "cb::array_repeat"
            ),
            Some(vec!["std::array<std::int32_t, 2>".into(), "N".into()])
        );
        assert_eq!(template_args("cb::narrow(x)", "cb::narrow"), None);
    }

    #[test]
    fn string_literals_unescape_the_subsets_escapes() {
        assert_eq!(
            unescape("\"a\\n\\t\\\\\\\"\"").as_deref(),
            Some("a\n\t\\\"")
        );
        assert_eq!(unescape("\"\\x41\""), None);
        assert_eq!(unescape("u8\"a\""), None);
    }
}
