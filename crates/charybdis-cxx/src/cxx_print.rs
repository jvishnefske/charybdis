//! The core tree to canonical C++ (docs/bijection.md §5.2).
//!
//! The output is `#include "charybdis.hpp"`, the constants, the type
//! definitions (S1 methods declared inside their struct), the prototypes of
//! every function but `main`, then the method and function definitions, a
//! blank line between top-level items. Two-space indentation, the opening
//! brace on the line of its statement, minimal parentheses. The printer
//! needs no type information: everything C++ leaves implicit is explicit
//! in the tree ([`ExprKind::Borrow`], [`ExprKind::Deref`] and
//! [`ExprKind::Clone`] print as their operand).

use crate::core::*;
use std::collections::BTreeSet;
use std::fmt::Write;

/// Prints a program as canonical C++.
pub fn print(p: &Program) -> String {
    let mut items: Vec<String> = Vec::new();
    for c in &p.consts {
        items.push(format!(
            "constexpr {} {} = {};\n",
            ty(&c.ty),
            c.name,
            Printer::new(p).expr(&c.value, 0)
        ));
    }
    for t in &p.types {
        items.push(type_def(p, t));
    }
    for f in &p.fns {
        if f.name != "main" {
            items.push(format!("{};\n", signature(f, None)));
        }
    }
    for t in &p.types {
        if let TypeDef::Struct {
            name,
            methods,
            drop,
            ..
        } = t
        {
            for m in methods {
                items.push(method_def(p, name, m));
            }
            if let Some(body) = drop {
                let f = Function {
                    name: format!("~{name}"),
                    generics: vec![],
                    receiver: Some(Receiver::Mut),
                    params: vec![],
                    ret: Ty::Unit,
                    body: body.clone(),
                    pos: Pos::default(),
                };
                let mut out = format!("{name}::~{name}() ");
                Printer::for_fn(p, &f).block_into(&f.body, 0, &mut out);
                out.push('\n');
                items.push(out);
            }
        }
    }
    for f in &p.fns {
        let mut out = signature(f, None);
        out.push(' ');
        Printer::for_fn(p, f).block_into(&f.body, 0, &mut out);
        out.push('\n');
        items.push(out);
    }
    let mut out = String::from("#include \"charybdis.hpp\"\n");
    for i in items {
        out.push('\n');
        out.push_str(&i);
    }
    out
}

/// The C++ spelling of a type.
pub fn ty(t: &Ty) -> String {
    match t {
        Ty::Unit => "void".into(),
        Ty::Bool => "bool".into(),
        Ty::Int(i) => i.cxx().into(),
        Ty::Str => "std::string_view".into(),
        Ty::String => "std::string".into(),
        Ty::Array(e, n) => format!("std::array<{}, {}>", ty(e), len(n)),
        Ty::Slice { elem, mutable } => {
            if *mutable {
                format!("std::span<{}>", ty(elem))
            } else {
                format!("std::span<const {}>", ty(elem))
            }
        }
        Ty::Ref { inner, mutable } => {
            if *mutable {
                format!("{}&", ty(inner))
            } else {
                format!("const {}&", ty(inner))
            }
        }
        Ty::Option(e) => format!("std::optional<{}>", ty(e)),
        Ty::Vec(e) => format!("std::vector<{}>", ty(e)),
        Ty::Named(n) | Ty::Param(n) => n.clone(),
        Ty::Boxed(e) => format!("std::unique_ptr<{}>", ty(e)),
        Ty::Result(t, e) => format!("std::expected<{}, {}>", ty(t), ty(e)),
        Ty::Closure => "auto".into(),
    }
}

fn len(n: &Len) -> String {
    match n {
        Len::Lit(v) => v.to_string(),
        Len::Const(c) => c.clone(),
    }
}

/// The C++ spelling of an integer literal of type `t`.
pub fn int_lit(value: i128, t: Int) -> String {
    if t.signed() && value == t.min() {
        return format!("std::numeric_limits<{}>::min()", t.cxx());
    }
    match t {
        Int::I32 => value.to_string(),
        Int::I64 => format!("{value}L"),
        Int::U32 => format!("{value}U"),
        Int::U64 => format!("{value}UL"),
        Int::Usize => format!("{value}UZ"),
        Int::I8 | Int::I16 | Int::U8 | Int::U16 => format!("{}{{{value}}}", t.cxx()),
    }
}

/// A value in a position without a type (a `case` label or an enum
/// discriminant): a plain decimal, with a suffix only where a decimal
/// literal would not have a signed type.
fn bare_int(v: i128) -> String {
    if v == i64::MIN as i128 {
        "std::numeric_limits<std::int64_t>::min()".into()
    } else if v > i64::MAX as i128 {
        format!("{v}UL")
    } else {
        v.to_string()
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn params(ps: &[Param]) -> String {
    ps.iter()
        .map(|q| format!("{} {}", ty(&q.ty), q.name))
        .collect::<Vec<_>>()
        .join(", ")
}

fn template_head(f: &Function) -> String {
    if f.generics.is_empty() {
        return String::new();
    }
    let ps: Vec<String> = f
        .generics
        .iter()
        .map(|(n, bounds)| {
            let concept = match bounds.first() {
                Some(Bound::Integer) => "cb::Integer",
                Some(Bound::Copy) => "std::copyable",
                None => "typename",
            };
            format!("{concept} {n}")
        })
        .collect();
    format!("template <{}> ", ps.join(", "))
}

/// The head of a function: `T f(params)`, `int main()`, or with `owner`
/// the out-of-line head of a method, `T S::m(params) const`.
fn signature(f: &Function, owner: Option<&str>) -> String {
    if f.name == "main" && owner.is_none() {
        return "int main()".into();
    }
    let name = match owner {
        Some(o) => format!("{o}::{}", f.name),
        None => f.name.clone(),
    };
    let q = if f.receiver == Some(Receiver::Ref) {
        " const"
    } else {
        ""
    };
    format!(
        "{}{} {name}({}){q}",
        template_head(f),
        ty(&f.ret),
        params(&f.params)
    )
}

/// True when `m`, a method of struct `s`, is the C++ constructor: called
/// `new`, no receiver, its body `return S{...}` with every field in order.
pub fn is_constructor(p: &Program, s: &str, m: &Function) -> bool {
    if m.name != "new" || m.receiver.is_some() || m.body.stmts.len() != 1 {
        return false;
    }
    let Some(TypeDef::Struct { fields, .. }) = p.type_def(s) else {
        return false;
    };
    match &m.body.stmts[0].kind {
        StmtKind::Return(Some(Expr {
            kind: ExprKind::StructLit { name, fields: fs },
            ..
        })) => {
            name == s
                && fs.len() == fields.len()
                && fs.iter().zip(fields).all(|((n, _), f)| *n == f.name)
        }
        _ => false,
    }
}

fn type_def(p: &Program, t: &TypeDef) -> String {
    match t {
        TypeDef::Struct {
            name,
            fields,
            methods,
            drop,
            ..
        } => {
            let mut out = format!("struct {name} {{\n");
            for f in fields {
                let _ = writeln!(out, "  {} {};", ty(&f.ty), f.name);
            }
            for m in methods {
                if is_constructor(p, name, m) {
                    let _ = writeln!(out, "  {name}({});", params(&m.params));
                } else if m.receiver.is_none() {
                    let _ = writeln!(out, "  static {};", signature(m, None));
                } else {
                    let _ = writeln!(out, "  {};", signature(m, None));
                }
            }
            if drop.is_some() {
                let _ = writeln!(out, "  ~{name}();");
            }
            out.push_str("};\n");
            out
        }
        TypeDef::Enum {
            name,
            repr,
            variants,
            ..
        } => {
            if variants.is_empty() {
                return format!("enum class {name} : {} {{}};\n", repr.cxx());
            }
            let vs: Vec<String> = variants
                .iter()
                .map(|(n, v)| format!("{n} = {}", bare_int(*v)))
                .collect();
            format!(
                "enum class {name} : {} {{ {} }};\n",
                repr.cxx(),
                vs.join(", ")
            )
        }
        TypeDef::Sum { name, variants, .. } => {
            format!("using {name} = std::variant<{}>;\n", variants.join(", "))
        }
    }
}

fn method_def(p: &Program, owner: &str, m: &Function) -> String {
    let pr = Printer::for_fn(p, m);
    if is_constructor(p, owner, m) {
        let inits = match &m.body.stmts[0].kind {
            StmtKind::Return(Some(Expr {
                kind: ExprKind::StructLit { fields, .. },
                ..
            })) => fields
                .iter()
                .map(|(n, e)| format!("{n}({})", pr.expr(e, 0)))
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        let init = if inits.is_empty() {
            String::new()
        } else {
            format!(" : {}", inits.join(", "))
        };
        return format!("{owner}::{owner}({}){init} {{}}\n", params(&m.params));
    }
    let mut out = signature(m, Some(owner));
    out.push(' ');
    pr.block_into(&m.body, 0, &mut out);
    out.push('\n');
    out
}

// Precedence levels of the C++ operators the subset prints, loosest first.
const P_COND: u8 = 1;
const P_OR: u8 = 2;
const P_AND: u8 = 3;
const P_EQ: u8 = 4;
const P_REL: u8 = 5;
const P_UNARY: u8 = 6;
const P_POSTFIX: u8 = 7;

struct Printer<'a> {
    p: &'a Program,
    mutated: BTreeSet<String>,
}

impl<'a> Printer<'a> {
    fn new(p: &'a Program) -> Self {
        Printer {
            p,
            mutated: BTreeSet::new(),
        }
    }

    fn for_fn(p: &'a Program, f: &Function) -> Self {
        Printer {
            p,
            mutated: {
                // `const` is dropped for mutated locals and for moved ones:
                // `std::move` of a `const` local silently copies.
                let mut m = mutated_locals(p, f);
                moved_block(&f.body, &mut m);
                m
            },
        }
    }

    fn prec(&self, e: &Expr) -> u8 {
        match &e.kind {
            ExprKind::Cond { .. } => P_COND,
            ExprKind::Binary { op, .. } => match op {
                BinOp::Or => P_OR,
                BinOp::And => P_AND,
                BinOp::Eq | BinOp::Ne => P_EQ,
                BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => P_REL,
                _ => P_POSTFIX,
            },
            ExprKind::Unary { op: UnOp::Not, .. } | ExprKind::Unbox(_) => P_UNARY,
            ExprKind::Int { value, ty } if *value < 0 && *value != Int::min(*ty) => match ty {
                Int::I32 | Int::I64 => P_UNARY,
                _ => P_POSTFIX,
            },
            ExprKind::Borrow { e, .. } | ExprKind::Deref(e) | ExprKind::Clone(e) => self.prec(e),
            _ => P_POSTFIX,
        }
    }

    fn is_comparison(&self, e: &Expr) -> bool {
        matches!(self.prec(e), P_EQ | P_REL)
    }

    /// `e` printed where an operand of precedence at least `min` is needed.
    fn expr(&self, e: &Expr, min: u8) -> String {
        let s = self.expr_bare(e);
        if self.prec(e) < min {
            format!("({s})")
        } else {
            s
        }
    }

    fn args(&self, args: &[Expr]) -> String {
        args.iter()
            .map(|a| self.expr(a, 0))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The base of a member access: `b->` for a box, `this->` for self,
    /// `e.` otherwise.
    fn member_base(&self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::SelfRef => "this->".into(),
            ExprKind::Unbox(b) => format!("{}->", self.expr(b, P_POSTFIX)),
            ExprKind::Borrow { e, .. } | ExprKind::Deref(e) | ExprKind::Clone(e) => {
                self.member_base(e)
            }
            _ => format!("{}.", self.expr(e, P_POSTFIX)),
        }
    }

    fn expr_bare(&self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Int { value, ty } => int_lit(*value, *ty),
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Str(s) => escape(s),
            ExprKind::Var(n) => n.clone(),
            ExprKind::Unary { op, e } => match op {
                UnOp::Neg => format!("cb::neg({})", self.expr(e, 0)),
                UnOp::BitNot => format!("cb::bit_not({})", self.expr(e, 0)),
                UnOp::Not => format!("!{}", self.expr(e, P_UNARY)),
            },
            ExprKind::Binary { op, l, r } => {
                if let Some(h) = op.helper() {
                    return format!("cb::{h}({}, {})", self.expr(l, 0), self.expr(r, 0));
                }
                let own = self.prec(e);
                let side = |x: &Expr, min: u8| {
                    let and_in_or = *op == BinOp::Or
                        && matches!(x.kind, ExprKind::Binary { op: BinOp::And, .. });
                    if ((own == P_EQ || own == P_REL) && self.is_comparison(x)) || and_in_or {
                        format!("({})", self.expr_bare(x))
                    } else {
                        self.expr(x, min)
                    }
                };
                format!("{} {} {}", side(l, own), op.token(), side(r, own + 1))
            }
            ExprKind::Cast { kind, ty, e } => match kind {
                CastKind::As => format!("static_cast<{}>({})", ty.cxx(), self.expr(e, 0)),
                CastKind::Checked => format!("cb::narrow<{}>({})", ty.cxx(), self.expr(e, 0)),
            },
            ExprKind::Call { func, args } | ExprKind::CallLocal { func, args } => {
                format!("{func}({})", self.args(args))
            }
            ExprKind::Builtin { f, args } => {
                let name = match f {
                    Builtin::Print => "print",
                    Builtin::Println => "println",
                    Builtin::Abort => "abort",
                };
                format!("cb::{name}({})", self.args(args))
            }
            ExprKind::Method { recv, m, args } => self.method(recv, *m, args),
            ExprKind::Borrow { e, .. } | ExprKind::Deref(e) | ExprKind::Clone(e) => {
                self.expr_bare(e)
            }
            ExprKind::Field { e, name } => format!("{}{name}", self.member_base(e)),
            ExprKind::Index { e, idx } => {
                format!("{}[{}]", self.expr(e, P_POSTFIX), self.expr(idx, 0))
            }
            ExprKind::SliceFrom { e, start, .. } => {
                format!("{}subspan({})", self.member_base(e), self.expr(start, 0))
            }
            ExprKind::SliceTo { e, end, .. } => {
                format!("{}first({})", self.member_base(e), self.expr(end, 0))
            }
            ExprKind::Move(e) => format!("std::move({})", self.expr(e, 0)),
            ExprKind::StructLit { name, fields } => {
                let fs: Vec<String> = fields
                    .iter()
                    .map(|(n, v)| format!(".{n} = {}", self.expr(v, 0)))
                    .collect();
                format!("{name}{{{}}}", fs.join(", "))
            }
            ExprKind::ArrayLit { elem, elems } => format!(
                "std::array<{}, {}>{{{}}}",
                ty(elem),
                elems.len(),
                self.args(elems)
            ),
            ExprKind::ArrayRepeat {
                elem,
                value,
                len: n,
            } => format!(
                "cb::array_repeat<{}, {}>({})",
                ty(elem),
                len(n),
                self.expr(value, 0)
            ),
            ExprKind::VecLit { elem, elems } => {
                format!("std::vector<{}>{{{}}}", ty(elem), self.args(elems))
            }
            ExprKind::VecRepeat { elem, value, count } => format!(
                "std::vector<{}>({}, {})",
                ty(elem),
                self.expr(count, 0),
                self.expr(value, 0)
            ),
            ExprKind::StringFrom(e) => format!("std::string{{{}}}", self.expr(e, 0)),
            ExprKind::None_(_) => "std::nullopt".into(),
            ExprKind::Some_(e) => format!("std::make_optional({})", self.expr(e, 0)),
            ExprKind::Variant { enum_name, variant } => format!("{enum_name}::{variant}"),
            ExprKind::Cond { c, t, f } => format!(
                "{} ? {} : {}",
                self.expr(c, P_OR),
                self.expr(t, 0),
                self.expr(f, P_COND)
            ),
            ExprKind::MethodCall { recv, method, args } => {
                format!("{}{method}({})", self.member_base(recv), self.args(args))
            }
            ExprKind::AssocCall { ty: t, func, args } => {
                let ctor = match self.p.type_def(t) {
                    Some(TypeDef::Struct { methods, .. }) => methods
                        .iter()
                        .any(|m| m.name == *func && is_constructor(self.p, t, m)),
                    _ => false,
                };
                if ctor {
                    format!("{t}({})", self.args(args))
                } else {
                    format!("{t}::{func}({})", self.args(args))
                }
            }
            ExprKind::SelfRef => "(*this)".into(),
            ExprKind::Unbox(b) => format!("*{}", self.expr(b, P_UNARY)),
            ExprKind::BoxNew { ty: t, e } => {
                format!("std::make_unique<{}>({})", ty(t), self.expr(e, 0))
            }
            ExprKind::Ok_ { ty: t, e } => {
                format!("{}{{std::in_place, {}}}", ty(t), self.expr(e, 0))
            }
            ExprKind::Err_(e) => format!("std::unexpected({})", self.expr(e, 0)),
            ExprKind::SumLit { sum, e, .. } => format!("{sum}{{{}}}", self.expr(e, 0)),
            ExprKind::Closure { .. } => {
                // A closure is printed only as the initialiser of its local
                // (see `stmt`); anywhere else it is printed on one line.
                let mut out = String::new();
                self.closure_into(e, 0, &mut out);
                out
            }
        }
    }

    fn method(&self, recv: &Expr, m: Method, args: &[Expr]) -> String {
        let call = |name: &str| format!("{}{name}({})", self.member_base(recv), self.args(args));
        let helper = |name: &str| {
            let mut all = vec![self.expr(recv, 0)];
            all.extend(args.iter().map(|a| self.expr(a, 0)));
            format!("cb::{name}({})", all.join(", "))
        };
        match m {
            Method::WrappingAdd => helper("wrapping_add"),
            Method::WrappingSub => helper("wrapping_sub"),
            Method::WrappingMul => helper("wrapping_mul"),
            Method::WrappingNeg => helper("wrapping_neg"),
            Method::Len => call("size"),
            Method::IsEmpty => call("empty"),
            Method::Push => call("push_back"),
            Method::PopBack => call("pop_back"),
            Method::Clear => call("clear"),
            Method::IsSome | Method::IsOk => call("has_value"),
            Method::Unwrap => call("value"),
            Method::UnwrapOr => call("value_or"),
            Method::UnwrapErr => call("error"),
            Method::PushStr => call("append"),
            Method::AsStr => format!("std::string_view({})", self.expr(recv, 0)),
        }
    }

    fn closure_into(&self, e: &Expr, depth: usize, out: &mut String) {
        if let ExprKind::Closure {
            params: ps,
            ret,
            body,
        } = &e.kind
        {
            let _ = write!(out, "[&]({}) -> {} ", params(ps), ty(ret));
            self.block_into(body, depth, out);
        }
    }

    /// Writes `{`, the statements one level deeper, and `}` at `depth`.
    fn block_into(&self, b: &Block, depth: usize, out: &mut String) {
        out.push_str("{\n");
        for s in &b.stmts {
            self.stmt(s, depth + 1, out);
        }
        indent(out, depth);
        out.push('}');
    }

    fn stmt(&self, s: &Stmt, depth: usize, out: &mut String) {
        indent(out, depth);
        match &s.kind {
            StmtKind::Let { name, ty: t, init } => {
                if *t == Ty::Closure {
                    let _ = write!(out, "const auto {name} = ");
                    self.closure_into(init, depth, out);
                    out.push_str(";\n");
                    return;
                }
                let c = if self.mutated.contains(name) || matches!(t, Ty::Ref { .. }) {
                    ""
                } else {
                    "const "
                };
                let _ = writeln!(out, "{c}{} {name} = {};", ty(t), self.expr(init, 0));
            }
            StmtKind::Assign { place, value } => {
                let _ = writeln!(out, "{} = {};", self.expr(place, 0), self.expr(value, 0));
            }
            StmtKind::Expr(e) => {
                let _ = writeln!(out, "{};", self.expr(e, 0));
            }
            StmtKind::If { cond, then, els } => {
                let _ = write!(out, "if ({}) ", self.expr(cond, 0));
                self.block_into(then, depth, out);
                let mut els = els.as_ref();
                while let Some(b) = els {
                    if let [Stmt {
                        kind:
                            StmtKind::If {
                                cond,
                                then,
                                els: next,
                            },
                        ..
                    }] = b.stmts.as_slice()
                    {
                        let _ = write!(out, " else if ({}) ", self.expr(cond, 0));
                        self.block_into(then, depth, out);
                        els = next.as_ref();
                    } else {
                        out.push_str(" else ");
                        self.block_into(b, depth, out);
                        els = None;
                    }
                }
                out.push('\n');
            }
            StmtKind::While { cond, body } => {
                let _ = write!(out, "while ({}) ", self.expr(cond, 0));
                self.block_into(body, depth, out);
                out.push('\n');
            }
            StmtKind::Loop { body } => {
                out.push_str("while (true) ");
                self.block_into(body, depth, out);
                out.push('\n');
            }
            StmtKind::ForRange {
                var,
                ty: t,
                start,
                end,
                body,
            } => {
                let _ = write!(
                    out,
                    "for (const {} {var} : cb::range({}, {})) ",
                    t.cxx(),
                    self.expr(start, 0),
                    self.expr(end, 0)
                );
                self.block_into(body, depth, out);
                out.push('\n');
            }
            StmtKind::ForEach {
                var,
                elem,
                kind,
                iter,
                body,
            } => {
                let decl = match kind {
                    ForEachKind::Ref => format!("const {}&", ty(elem)),
                    ForEachKind::Mut => format!("{}&", ty(elem)),
                    ForEachKind::Copied => format!("const {}", ty(elem)),
                };
                let _ = write!(out, "for ({decl} {var} : {}) ", self.expr(iter, 0));
                self.block_into(body, depth, out);
                out.push('\n');
            }
            StmtKind::Match {
                scrutinee,
                arms,
                default,
            } => {
                let _ = writeln!(out, "switch ({}) {{", self.expr(scrutinee, 0));
                for a in arms {
                    for (i, pat) in a.pats.iter().enumerate() {
                        if i > 0 {
                            out.push('\n');
                        }
                        indent(out, depth + 1);
                        let _ = write!(out, "case {}:", pattern(pat));
                    }
                    out.push(' ');
                    self.arm_into(&a.body, &[], depth + 1, out);
                }
                if let Some(b) = default {
                    indent(out, depth + 1);
                    out.push_str("default: ");
                    self.arm_into(b, &[], depth + 1, out);
                }
                indent(out, depth);
                out.push_str("}\n");
            }
            StmtKind::MatchSum { scrutinee, arms } => {
                let scr = self.expr(scrutinee, P_POSTFIX);
                let _ = writeln!(out, "switch ({scr}.index()) {{");
                let variants = self.sum_variants(arms);
                for a in arms {
                    let i = variants
                        .iter()
                        .position(|v| *v == a.variant)
                        .unwrap_or(usize::MAX);
                    indent(out, depth + 1);
                    let _ = write!(out, "case {i}: ");
                    let bind = format!(
                        "const {}& {} = std::get<{i}>({});",
                        a.variant,
                        a.binding,
                        self.expr(scrutinee, 0)
                    );
                    self.arm_into(&a.body, &[bind], depth + 1, out);
                }
                indent(out, depth);
                out.push_str("}\n");
            }
            StmtKind::Break => out.push_str("break;\n"),
            StmtKind::Continue => out.push_str("continue;\n"),
            StmtKind::Return(None) => out.push_str("return;\n"),
            StmtKind::Return(Some(e)) => {
                let _ = writeln!(out, "return {};", self.expr(e, 0));
            }
            StmtKind::Block(b) => {
                self.block_into(b, depth, out);
                out.push('\n');
            }
        }
    }

    /// The variants of the sum type a `switch (s.index())` matches on: the
    /// first sum type of the program that has every arm's variant.
    fn sum_variants(&self, arms: &[SumArm]) -> Vec<String> {
        for t in &self.p.types {
            if let TypeDef::Sum { variants, .. } = t {
                if arms.iter().all(|a| variants.contains(&a.variant)) {
                    return variants.clone();
                }
            }
        }
        Vec::new()
    }

    /// The braces of one `switch` arm: `first` lines, the body, and a
    /// closing `break;` unless the body ends in `return` or `continue`.
    fn arm_into(&self, b: &Block, first: &[String], depth: usize, out: &mut String) {
        out.push_str("{\n");
        for l in first {
            indent(out, depth + 1);
            out.push_str(l);
            out.push('\n');
        }
        for s in &b.stmts {
            self.stmt(s, depth + 1, out);
        }
        let ends = matches!(
            b.stmts.last().map(|s| &s.kind),
            Some(StmtKind::Return(_) | StmtKind::Continue)
        );
        if !ends {
            indent(out, depth + 1);
            out.push_str("break;\n");
        }
        indent(out, depth);
        out.push_str("}\n");
    }
}

fn pattern(p: &Pat) -> String {
    match p {
        Pat::Int(v) => bare_int(*v),
        Pat::Variant { enum_name, variant } => format!("{enum_name}::{variant}"),
    }
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

/// Adds every local that is the operand of a [`ExprKind::Move`] in `b`.
fn moved_block(b: &Block, out: &mut BTreeSet<String>) {
    for s in &b.stmts {
        moved_stmt(s, out);
    }
}

fn moved_stmt(s: &Stmt, out: &mut BTreeSet<String>) {
    match &s.kind {
        StmtKind::Let { init, .. } => moved_expr(init, out),
        StmtKind::Assign { place, value } => {
            moved_expr(place, out);
            moved_expr(value, out);
        }
        StmtKind::Expr(e) | StmtKind::Return(Some(e)) => moved_expr(e, out),
        StmtKind::If { cond, then, els } => {
            moved_expr(cond, out);
            moved_block(then, out);
            if let Some(b) = els {
                moved_block(b, out);
            }
        }
        StmtKind::While { cond, body } => {
            moved_expr(cond, out);
            moved_block(body, out);
        }
        StmtKind::Loop { body } | StmtKind::Block(body) => moved_block(body, out),
        StmtKind::ForRange {
            start, end, body, ..
        } => {
            moved_expr(start, out);
            moved_expr(end, out);
            moved_block(body, out);
        }
        StmtKind::ForEach { iter, body, .. } => {
            moved_expr(iter, out);
            moved_block(body, out);
        }
        StmtKind::Match {
            scrutinee,
            arms,
            default,
        } => {
            moved_expr(scrutinee, out);
            for a in arms {
                moved_block(&a.body, out);
            }
            if let Some(b) = default {
                moved_block(b, out);
            }
        }
        StmtKind::MatchSum { scrutinee, arms } => {
            moved_expr(scrutinee, out);
            for a in arms {
                moved_block(&a.body, out);
            }
        }
        StmtKind::Break | StmtKind::Continue | StmtKind::Return(None) => {}
    }
}

fn moved_expr(e: &Expr, out: &mut BTreeSet<String>) {
    let mut each = |es: &[&Expr]| {
        for x in es {
            moved_expr(x, out);
        }
    };
    match &e.kind {
        ExprKind::Move(x) => {
            if let ExprKind::Var(n) = &x.kind {
                out.insert(n.clone());
            }
            moved_expr(x, out);
        }
        ExprKind::Int { .. }
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::Var(_)
        | ExprKind::None_(_)
        | ExprKind::Variant { .. }
        | ExprKind::SelfRef => {}
        ExprKind::Unary { e, .. }
        | ExprKind::Cast { e, .. }
        | ExprKind::Borrow { e, .. }
        | ExprKind::Deref(e)
        | ExprKind::Field { e, .. }
        | ExprKind::Clone(e)
        | ExprKind::StringFrom(e)
        | ExprKind::Some_(e)
        | ExprKind::Unbox(e)
        | ExprKind::BoxNew { e, .. }
        | ExprKind::Ok_ { e, .. }
        | ExprKind::Err_(e)
        | ExprKind::SumLit { e, .. } => each(&[e]),
        ExprKind::ArrayRepeat { value, .. } => each(&[value]),
        ExprKind::Binary { l, r, .. } => each(&[l, r]),
        ExprKind::Index { e, idx } => each(&[e, idx]),
        ExprKind::SliceFrom { e, start: x, .. } | ExprKind::SliceTo { e, end: x, .. } => {
            each(&[e, x])
        }
        ExprKind::VecRepeat { value, count, .. } => each(&[value, count]),
        ExprKind::Cond { c, t, f } => each(&[c, t, f]),
        ExprKind::Call { args, .. }
        | ExprKind::Builtin { args, .. }
        | ExprKind::CallLocal { args, .. }
        | ExprKind::AssocCall { args, .. }
        | ExprKind::ArrayLit { elems: args, .. }
        | ExprKind::VecLit { elems: args, .. } => {
            for a in args {
                moved_expr(a, out);
            }
        }
        ExprKind::Method { recv, args, .. } | ExprKind::MethodCall { recv, args, .. } => {
            moved_expr(recv, out);
            for a in args {
                moved_expr(a, out);
            }
        }
        ExprKind::StructLit { fields, .. } => {
            for (_, v) in fields {
                moved_expr(v, out);
            }
        }
        ExprKind::Closure { body, .. } => moved_block(body, out),
    }
}
