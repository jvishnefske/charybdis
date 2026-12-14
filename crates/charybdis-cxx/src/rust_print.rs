//! The core tree to canonical Rust (docs/bijection.md §5.1).
//!
//! The items are written as Rust text with every parenthesis precedence
//! needs (and around nested comparisons), parsed into a `syn::File`, and
//! rendered by `prettyplease` after the fixed prelude. The printer needs no
//! type information: everything Rust writes and C++ leaves implicit is a
//! node of the core ([`ExprKind::Borrow`], [`ExprKind::Deref`],
//! [`ExprKind::Clone`], [`ExprKind::Unbox`]); what is derived (`let mut`,
//! the derives of a type) comes from [`core::mutated_locals`] and
//! [`core::is_copy`].

use crate::core::{
    self, BinOp, Block, Bound, Builtin, CastKind, Expr, ExprKind, ForEachKind, Function, Int, Len,
    Method, Pat, Program, Receiver, Stmt, StmtKind, Ty, TypeDef, UnOp,
};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// The fixed prelude every Rust file of the subset starts with.
pub const PRELUDE: &str = "\
// Generated from regular C++ (docs/bijection.md).
// The subset defines overflow and division by zero as a panic at run
// time; these two lints would reject such programs when the operands are
// constants, so they are allowed here and nowhere else.
#![allow(arithmetic_overflow, unconditional_panic)]

mod cb;
";

/// The fixed `fn main` that runs the program's `main` (`cxx_main`).
pub const MAIN: &str = "fn main() { std::process::exit(cxx_main()); }";

/// Prints a program as canonical Rust (prelude included).
pub fn print(p: &Program) -> String {
    let src = items(p);
    let body = match syn::parse_file(&src) {
        Ok(file) => prettyplease::unparse(&file),
        // Only a malformed tree (one the checker rejects) gets here; its
        // text is still the best account of it.
        Err(_) => src,
    };
    format!("{PRELUDE}\n{body}")
}

/// The Rust text of the items, before formatting.
fn items(p: &Program) -> String {
    let mut out = String::new();
    for c in &p.consts {
        let _ = writeln!(
            out,
            "const {}: {} = {};",
            c.name,
            ty(&c.ty),
            Pr::new(p).expr(&c.value).text
        );
    }
    for t in &p.types {
        typedef(p, t, &mut out);
    }
    for f in &p.fns {
        out.push_str(&function(p, f, None));
        out.push('\n');
    }
    out.push_str(MAIN);
    out.push('\n');
    out
}

fn typedef(p: &Program, t: &TypeDef, out: &mut String) {
    match t {
        TypeDef::Struct {
            name,
            fields,
            methods,
            drop,
            ..
        } => {
            if drop.is_none() {
                out.push_str(derive(core::is_copy(p, &Ty::Named(name.clone()))));
            }
            let _ = write!(out, "struct {name} {{");
            for f in fields {
                let _ = write!(out, "{}: {},", f.name, ty(&f.ty));
            }
            out.push_str("}\n");
            if !methods.is_empty() {
                let _ = write!(out, "impl {name} {{");
                for m in methods {
                    out.push_str(&function(p, m, Some(name)));
                }
                out.push_str("}\n");
            }
            if let Some(b) = drop {
                let f = drop_fn(b);
                let _ = writeln!(
                    out,
                    "impl Drop for {name} {{ fn drop(&mut self) {} }}",
                    Pr::for_fn(p, &f).body(&f.body, false)
                );
            }
        }
        TypeDef::Enum {
            name,
            repr,
            variants,
            ..
        } => {
            let _ = write!(
                out,
                "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n#[repr({})]\nenum {name} {{",
                repr.rust()
            );
            for (v, d) in variants {
                let _ = write!(out, "{v} = {d},");
            }
            out.push_str("}\n");
        }
        TypeDef::Sum { name, variants, .. } => {
            out.push_str(derive(core::is_copy(p, &Ty::Named(name.clone()))));
            let _ = write!(out, "enum {name} {{");
            for v in variants {
                let _ = write!(out, "{v}({v}),");
            }
            out.push_str("}\n");
        }
    }
}

fn derive(copy: bool) -> &'static str {
    if copy {
        "#[derive(Clone, Copy, Debug)]\n"
    } else {
        "#[derive(Clone, Debug)]\n"
    }
}

/// The destructor body as a function, for [`core::mutated_locals`].
pub(crate) fn drop_fn(b: &Block) -> Function {
    Function {
        name: "drop".into(),
        generics: vec![],
        receiver: Some(Receiver::Mut),
        params: vec![],
        ret: Ty::Unit,
        body: b.clone(),
        pos: core::Pos::default(),
    }
}

fn function(p: &Program, f: &Function, owner: Option<&str>) -> String {
    let pr = Pr::for_fn(p, f);
    let name = if owner.is_none() && f.name == "main" {
        "cxx_main"
    } else {
        f.name.as_str()
    };
    let mut s = format!("fn {name}");
    if !f.generics.is_empty() {
        let gs: Vec<String> = f
            .generics
            .iter()
            .map(|(g, bounds)| {
                if bounds.is_empty() {
                    g.clone()
                } else {
                    let bs: Vec<&str> = bounds.iter().map(|b| bound(*b)).collect();
                    format!("{g}: {}", bs.join(" + "))
                }
            })
            .collect();
        let _ = write!(s, "<{}>", gs.join(", "));
    }
    let mut ps: Vec<String> = Vec::new();
    match f.receiver {
        Some(Receiver::Ref) => ps.push("&self".into()),
        Some(Receiver::Mut) => ps.push("&mut self".into()),
        None => {}
    }
    for q in &f.params {
        ps.push(pr.param(&q.name, &q.ty));
    }
    let _ = write!(s, "({})", ps.join(", "));
    if f.ret != Ty::Unit {
        let _ = write!(s, " -> {}", ty(&f.ret));
    }
    s.push(' ');
    s.push_str(&pr.body(&f.body, f.ret != Ty::Unit));
    s
}

/// The Rust spelling of a bound.
pub fn bound(b: Bound) -> &'static str {
    match b {
        Bound::Integer => "cb::Integer",
        Bound::Copy => "Copy",
    }
}

/// The Rust spelling of a type.
pub fn ty(t: &Ty) -> String {
    match t {
        Ty::Unit => "()".into(),
        Ty::Bool => "bool".into(),
        Ty::Int(i) => i.rust().into(),
        Ty::Str => "&str".into(),
        Ty::String => "String".into(),
        Ty::Array(x, l) => format!("[{}; {}]", ty(x), len(l)),
        Ty::Slice { elem, mutable } => format!("&{}[{}]", mut_kw(*mutable), ty(elem)),
        Ty::Ref { inner, mutable } => format!("&{}{}", mut_kw(*mutable), ty(inner)),
        Ty::Option(x) => format!("Option<{}>", ty(x)),
        Ty::Vec(x) => format!("Vec<{}>", ty(x)),
        Ty::Named(n) | Ty::Param(n) => n.clone(),
        Ty::Boxed(x) => format!("Box<{}>", ty(x)),
        Ty::Result(x, e) => format!("Result<{}, {}>", ty(x), ty(e)),
        Ty::Closure => "_".into(),
    }
}

fn len(l: &Len) -> String {
    match l {
        Len::Lit(n) => n.to_string(),
        Len::Const(c) => c.clone(),
    }
}

fn mut_kw(m: bool) -> &'static str {
    if m {
        "mut "
    } else {
        ""
    }
}

/// An integer literal in Rust: suffixed unless `i32` (or `force`), the
/// minimum of a signed type as `i32::MIN`.
pub fn int_lit(value: i128, t: Int, force: bool) -> String {
    if t.signed() && value == t.min() {
        return format!("{}::MIN", t.rust());
    }
    if t == Int::I32 && !force {
        value.to_string()
    } else {
        format!("{value}{}", t.rust())
    }
}

// Precedence levels, higher binds tighter.
const P_CLOSED: u8 = 0; // `if` expressions and closures: parenthesised as operands.
const P_RANGE_BOUND: u8 = 4;
const P_CMP: u8 = 6;
const P_AS: u8 = 13;
const P_UNARY: u8 = 14;
const P_POSTFIX: u8 = 16;

fn bin_prec(op: BinOp) -> u8 {
    match op {
        BinOp::Or => 4,
        BinOp::And => 5,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => P_CMP,
        BinOp::BitOr => 7,
        BinOp::BitXor => 8,
        BinOp::BitAnd => 9,
        BinOp::Shl | BinOp::Shr => 10,
        BinOp::Add | BinOp::Sub => 11,
        BinOp::Mul | BinOp::Div | BinOp::Rem => 12,
    }
}

/// Printed expression text with what its context needs to know.
struct Text {
    text: String,
    prec: u8,
    /// The text ends with `as T`, which a following `<` or `<<` would
    /// continue as generic arguments.
    ends_cast: bool,
    /// A struct literal that is not inside brackets, which a condition
    /// would read as the start of its block.
    bare_struct: bool,
}

impl Text {
    fn new(text: String, prec: u8) -> Self {
        Text {
            text,
            prec,
            ends_cast: false,
            bare_struct: false,
        }
    }

    fn paren(self) -> Text {
        Text::new(format!("({})", self.text), P_POSTFIX)
    }

    /// Parenthesised unless its precedence is at least `min`.
    fn at_least(self, min: u8) -> Text {
        if self.prec < min {
            self.paren()
        } else {
            self
        }
    }
}

/// The printer of one function: the program and the locals to print `mut`.
struct Pr<'p> {
    p: &'p Program,
    muts: BTreeSet<String>,
}

impl<'p> Pr<'p> {
    fn new(p: &'p Program) -> Self {
        Pr {
            p,
            muts: BTreeSet::new(),
        }
    }

    fn for_fn(p: &'p Program, f: &Function) -> Self {
        Pr {
            p,
            muts: core::mutated_locals(p, f),
        }
    }

    fn param(&self, name: &str, t: &Ty) -> String {
        format!("{}{name}: {}", mut_kw(self.muts.contains(name)), ty(t))
    }

    /// A function or closure body; with `tail`, a final `return e;` is
    /// written as the tail expression `e`.
    fn body(&self, b: &Block, tail: bool) -> String {
        let mut s = String::from("{\n");
        let n = b.stmts.len();
        for (i, st) in b.stmts.iter().enumerate() {
            if tail && i + 1 == n {
                if let StmtKind::Return(Some(e)) = &st.kind {
                    s.push_str(&self.expr(e).text);
                    s.push('\n');
                    continue;
                }
            }
            self.stmt(st, &mut s);
        }
        s.push('}');
        s
    }

    fn block(&self, b: &Block) -> String {
        self.body(b, false)
    }

    /// An expression in a condition position (`if`, `while`, `match`,
    /// `for`): parenthesised when a struct literal would be exposed.
    fn cond(&self, e: &Expr) -> String {
        let t = self.expr(e);
        if t.bare_struct {
            t.paren().text
        } else {
            t.at_least(1).text
        }
    }

    fn stmt(&self, st: &Stmt, s: &mut String) {
        match &st.kind {
            StmtKind::Let { name, ty: t, init } => {
                if *t == Ty::Closure {
                    let _ = writeln!(s, "let {name} = {};", self.expr(init).text);
                } else {
                    let _ = writeln!(
                        s,
                        "let {}{name}: {} = {};",
                        mut_kw(self.muts.contains(name)),
                        ty(t),
                        self.expr(init).text
                    );
                }
            }
            StmtKind::Assign { place, value } => {
                let _ = writeln!(s, "{} = {};", self.expr(place).text, self.expr(value).text);
            }
            StmtKind::Expr(e) => {
                let _ = writeln!(s, "{};", self.expr(e).text);
            }
            StmtKind::If { .. } => {
                s.push_str(&self.if_chain(st));
                s.push('\n');
            }
            StmtKind::While { cond, body } => {
                let _ = writeln!(s, "while {} {}", self.cond(cond), self.block(body));
            }
            StmtKind::Loop { body } => {
                let _ = writeln!(s, "loop {}", self.block(body));
            }
            StmtKind::ForRange {
                var,
                start,
                end,
                body,
                ..
            } => {
                let a = self.range_bound(start);
                let b = self.range_bound(end);
                let _ = writeln!(s, "for {var} in {a}..{b} {}", self.block(body));
            }
            StmtKind::ForEach {
                var,
                kind,
                iter,
                body,
                ..
            } => {
                let it = self.receiver(iter);
                let it = if self.expr(iter).bare_struct {
                    format!("({it})")
                } else {
                    it
                };
                let m = match kind {
                    ForEachKind::Ref => "iter()",
                    ForEachKind::Mut => "iter_mut()",
                    ForEachKind::Copied => "iter().copied()",
                };
                let _ = writeln!(s, "for {var} in {it}.{m} {}", self.block(body));
            }
            StmtKind::Match {
                scrutinee,
                arms,
                default,
            } => {
                let _ = writeln!(s, "match {} {{", self.cond(scrutinee));
                for a in arms {
                    let pats: Vec<String> = a.pats.iter().map(pat).collect();
                    let _ = writeln!(s, "{} => {}", pats.join(" | "), self.block(&a.body));
                }
                if let Some(d) = default {
                    let _ = writeln!(s, "_ => {}", self.block(d));
                }
                s.push_str("}\n");
            }
            StmtKind::MatchSum { scrutinee, arms } => {
                let sum = self.sum_of(arms.iter().map(|a| a.variant.as_str()));
                let _ = writeln!(
                    s,
                    "match &{} {{",
                    self.expr(scrutinee).at_least(P_UNARY).text
                );
                for a in arms {
                    let _ = writeln!(
                        s,
                        "{sum}::{}({}) => {}",
                        a.variant,
                        a.binding,
                        self.block(&a.body)
                    );
                }
                s.push_str("}\n");
            }
            StmtKind::Break => s.push_str("break;\n"),
            StmtKind::Continue => s.push_str("continue;\n"),
            StmtKind::Return(None) => s.push_str("return;\n"),
            StmtKind::Return(Some(e)) => {
                let _ = writeln!(s, "return {};", self.expr(e).text);
            }
            StmtKind::Block(b) => {
                s.push_str(&self.block(b));
                s.push('\n');
            }
        }
    }

    /// The sum type whose variants include all of `vs` (the checker makes
    /// every struct a variant of at most one sum type).
    fn sum_of<'a>(&self, vs: impl Iterator<Item = &'a str> + Clone) -> String {
        self.p
            .types
            .iter()
            .find_map(|t| match t {
                TypeDef::Sum { name, variants, .. }
                    if vs.clone().all(|v| variants.iter().any(|w| w == v)) =>
                {
                    Some(name.clone())
                }
                _ => None,
            })
            .unwrap_or_else(|| "Unknown".into())
    }

    fn if_chain(&self, st: &Stmt) -> String {
        let StmtKind::If { cond, then, els } = &st.kind else {
            return String::new();
        };
        let mut s = format!("if {} {}", self.cond(cond), self.block(then));
        if let Some(e) = els {
            match e.stmts.as_slice() {
                [only @ Stmt {
                    kind: StmtKind::If { .. },
                    ..
                }] => {
                    s.push_str(" else ");
                    s.push_str(&self.if_chain(only));
                }
                _ => {
                    s.push_str(" else ");
                    s.push_str(&self.block(e));
                }
            }
        }
        s
    }

    fn range_bound(&self, e: &Expr) -> String {
        let t = self.expr(e);
        if t.bare_struct {
            t.paren().text
        } else {
            t.at_least(P_RANGE_BOUND + 1).text
        }
    }

    /// An expression as the receiver of a method call or the base of a
    /// field or index: postfix precedence, a `Box` dereference left to
    /// auto-dereferencing, an `i32` literal with its suffix (Rust cannot
    /// pick the method of an unsuffixed literal).
    fn receiver(&self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Unbox(b) => self.receiver(b),
            ExprKind::Int { value, ty: t } => {
                let s = int_lit(*value, *t, true);
                let prec = if s.starts_with('-') {
                    P_UNARY
                } else {
                    P_POSTFIX
                };
                Text::new(s, prec).at_least(P_POSTFIX).text
            }
            _ => self.expr(e).at_least(P_POSTFIX).text,
        }
    }

    fn list(&self, es: &[Expr]) -> String {
        es.iter()
            .map(|e| self.expr(e).text)
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn expr(&self, e: &Expr) -> Text {
        match &e.kind {
            ExprKind::Int { value, ty: t } => {
                let s = int_lit(*value, *t, false);
                let prec = if s.starts_with('-') {
                    P_UNARY
                } else {
                    P_POSTFIX
                };
                Text::new(s, prec)
            }
            ExprKind::Bool(b) => Text::new(b.to_string(), P_POSTFIX),
            ExprKind::Str(s) => Text::new(str_lit(s), P_POSTFIX),
            ExprKind::Var(n) => Text::new(n.clone(), P_POSTFIX),
            ExprKind::Unary { op, e: x } => {
                let o = self.expr(x).at_least(P_UNARY);
                let tok = match op {
                    UnOp::Neg => "-",
                    UnOp::BitNot | UnOp::Not => "!",
                };
                let sep = if o.text.starts_with(tok) { " " } else { "" };
                let bare = o.bare_struct;
                let mut t = Text::new(format!("{tok}{sep}{}", o.text), P_UNARY);
                t.bare_struct = bare;
                t
            }
            ExprKind::Binary { op, l, r } => {
                let p = bin_prec(*op);
                let cmp = p == P_CMP;
                let lt = self.expr(l);
                // `x as T < y` and `x as T << y` would read `T<` as the
                // start of generic arguments.
                let generic_like = lt.ends_cast && matches!(op, BinOp::Lt | BinOp::Shl);
                let lt = if lt.prec < p || (cmp && lt.prec == p) || generic_like {
                    lt.paren()
                } else {
                    lt
                };
                let rt = self.expr(r);
                let rt = if rt.prec <= p { rt.paren() } else { rt };
                let mut t = Text::new(format!("{} {} {}", lt.text, op.token(), rt.text), p);
                t.ends_cast = rt.ends_cast;
                t.bare_struct = lt.bare_struct || rt.bare_struct;
                t
            }
            ExprKind::Cast { kind, ty: t, e: x } => match kind {
                CastKind::As => {
                    // rustc types an unsuffixed literal from the cast's
                    // target (`-5 as u32` is a negated `u32`), so a literal
                    // operand always carries its suffix.
                    let o = match &x.kind {
                        ExprKind::Int { value, ty: it } => {
                            let s = int_lit(*value, *it, true);
                            let prec = if s.starts_with('-') {
                                P_UNARY
                            } else {
                                P_POSTFIX
                            };
                            Text::new(s, prec)
                        }
                        _ => self.expr(x),
                    }
                    .at_least(P_AS);
                    let bare = o.bare_struct;
                    let mut r = Text::new(format!("{} as {}", o.text, t.rust()), P_AS);
                    r.ends_cast = true;
                    r.bare_struct = bare;
                    r
                }
                CastKind::Checked => Text::new(
                    format!("{}::try_from({}).unwrap()", t.rust(), self.expr(x).text),
                    P_POSTFIX,
                ),
            },
            ExprKind::Call { func, args } => {
                let name = if func == "main" { "cxx_main" } else { func };
                Text::new(format!("{name}({})", self.list(args)), P_POSTFIX)
            }
            ExprKind::CallLocal { func, args } => {
                Text::new(format!("{func}({})", self.list(args)), P_POSTFIX)
            }
            ExprKind::Builtin { f, args } => {
                let name = match f {
                    Builtin::Print => "print",
                    Builtin::Println => "println",
                    Builtin::Abort => "abort",
                };
                Text::new(format!("cb::{name}({})", self.list(args)), P_POSTFIX)
            }
            ExprKind::Method { recv, m, args } => {
                let r = self.receiver(recv);
                let name = method_name(*m);
                let suffix = if *m == Method::PopBack {
                    ".unwrap()"
                } else {
                    ""
                };
                self.postfix(recv, format!("{r}.{name}({}){suffix}", self.list(args)))
            }
            ExprKind::MethodCall { recv, method, args } => {
                let r = self.receiver(recv);
                self.postfix(recv, format!("{r}.{method}({})", self.list(args)))
            }
            ExprKind::AssocCall { ty: t, func, args } => {
                Text::new(format!("{t}::{func}({})", self.list(args)), P_POSTFIX)
            }
            ExprKind::Borrow { mutable, e: x } => {
                let o = self.expr(x).at_least(P_UNARY);
                let bare = o.bare_struct;
                let mut t = Text::new(format!("&{}{}", mut_kw(*mutable), o.text), P_UNARY);
                t.bare_struct = bare;
                t
            }
            ExprKind::Deref(x) | ExprKind::Unbox(x) => {
                let o = self.expr(x).at_least(P_UNARY);
                let bare = o.bare_struct;
                let mut t = Text::new(format!("*{}", o.text), P_UNARY);
                t.bare_struct = bare;
                t
            }
            ExprKind::Field { e: x, name } => {
                let r = self.receiver(x);
                self.postfix(x, format!("{r}.{name}"))
            }
            ExprKind::Index { e: x, idx } => {
                let r = self.receiver(x);
                self.postfix(x, format!("{r}[{}]", self.expr(idx).text))
            }
            ExprKind::SliceFrom {
                e: x,
                start,
                mutable,
            } => {
                let r = self.receiver(x);
                let mut t = Text::new(
                    format!("&{}{r}[{}..]", mut_kw(*mutable), self.range_bound(start)),
                    P_UNARY,
                );
                t.bare_struct = self.expr(x).bare_struct;
                t
            }
            ExprKind::SliceTo { e: x, end, mutable } => {
                let r = self.receiver(x);
                let mut t = Text::new(
                    format!("&{}{r}[..{}]", mut_kw(*mutable), self.range_bound(end)),
                    P_UNARY,
                );
                t.bare_struct = self.expr(x).bare_struct;
                t
            }
            ExprKind::Clone(x) => {
                // `b.clone()` on a `Box` would clone the box: the payload
                // is `(*b).clone()`.
                // Through a reference, `Clone(Deref(r))` is `r.clone()`.
                let r = match &x.kind {
                    ExprKind::Unbox(_) => self.expr(x).at_least(P_POSTFIX).text,
                    ExprKind::Deref(r) => self.receiver(r),
                    _ => self.receiver(x),
                };
                self.postfix(x, format!("{r}.clone()"))
            }
            ExprKind::Move(x) => self.expr(x),
            ExprKind::StructLit { name, fields } => {
                let fs: Vec<String> = fields
                    .iter()
                    .map(|(n, v)| format!("{n}: {}", self.expr(v).text))
                    .collect();
                let mut t = Text::new(format!("{name} {{ {} }}", fs.join(", ")), P_POSTFIX);
                t.bare_struct = true;
                t
            }
            ExprKind::ArrayLit { elems, .. } => {
                Text::new(format!("[{}]", self.list(elems)), P_POSTFIX)
            }
            ExprKind::ArrayRepeat { value, len: l, .. } => Text::new(
                format!("[{}; {}]", self.expr(value).text, len(l)),
                P_POSTFIX,
            ),
            ExprKind::VecLit { elems, .. } => {
                if elems.is_empty() {
                    Text::new("Vec::new()".into(), P_POSTFIX)
                } else {
                    Text::new(format!("vec![{}]", self.list(elems)), P_POSTFIX)
                }
            }
            ExprKind::VecRepeat { value, count, .. } => Text::new(
                format!("vec![{}; {}]", self.expr(value).text, self.expr(count).text),
                P_POSTFIX,
            ),
            ExprKind::StringFrom(x) => {
                Text::new(format!("String::from({})", self.expr(x).text), P_POSTFIX)
            }
            ExprKind::None_(_) => Text::new("None".into(), P_POSTFIX),
            ExprKind::Some_(x) => Text::new(format!("Some({})", self.expr(x).text), P_POSTFIX),
            ExprKind::Variant { enum_name, variant } => {
                Text::new(format!("{enum_name}::{variant}"), P_POSTFIX)
            }
            ExprKind::Cond { .. } => Text::new(self.cond_expr(e), P_CLOSED),
            ExprKind::SelfRef => Text::new("self".into(), P_POSTFIX),
            ExprKind::BoxNew { e: x, .. } => {
                Text::new(format!("Box::new({})", self.expr(x).text), P_POSTFIX)
            }
            ExprKind::Ok_ { e: x, .. } => {
                Text::new(format!("Ok({})", self.expr(x).text), P_POSTFIX)
            }
            ExprKind::Err_(x) => Text::new(format!("Err({})", self.expr(x).text), P_POSTFIX),
            ExprKind::SumLit { sum, variant, e: x } => Text::new(
                format!("{sum}::{variant}({})", self.expr(x).text),
                P_POSTFIX,
            ),
            ExprKind::Closure { params, ret, body } => {
                let ps: Vec<String> = params.iter().map(|q| self.param(&q.name, &q.ty)).collect();
                let r = if *ret == Ty::Unit {
                    String::new()
                } else {
                    format!(" -> {}", ty(ret))
                };
                Text::new(
                    format!(
                        "|{}|{r} {}",
                        ps.join(", "),
                        self.body(body, *ret != Ty::Unit)
                    ),
                    P_CLOSED,
                )
            }
        }
    }

    /// A postfix expression on `base`, which keeps exposing a struct
    /// literal at its start.
    fn postfix(&self, base: &Expr, text: String) -> Text {
        let mut t = Text::new(text, P_POSTFIX);
        t.bare_struct = self.expr(base).bare_struct;
        t
    }

    fn cond_expr(&self, e: &Expr) -> String {
        let ExprKind::Cond { c, t, f } = &e.kind else {
            return self.expr(e).text;
        };
        let els = match &f.kind {
            ExprKind::Cond { .. } => self.cond_expr(f),
            _ => format!("{{ {} }}", self.expr(f).text),
        };
        format!("if {} {{ {} }} else {els}", self.cond(c), self.expr(t).text)
    }
}

fn method_name(m: Method) -> &'static str {
    match m {
        Method::WrappingAdd => "wrapping_add",
        Method::WrappingSub => "wrapping_sub",
        Method::WrappingMul => "wrapping_mul",
        Method::WrappingNeg => "wrapping_neg",
        Method::Len => "len",
        Method::IsEmpty => "is_empty",
        Method::Push => "push",
        Method::PopBack => "pop",
        Method::Clear => "clear",
        Method::IsSome => "is_some",
        Method::IsOk => "is_ok",
        Method::Unwrap => "unwrap",
        Method::UnwrapOr => "unwrap_or",
        Method::UnwrapErr => "unwrap_err",
        Method::PushStr => "push_str",
        Method::AsStr => "as_str",
    }
}

fn pat(p: &Pat) -> String {
    match p {
        Pat::Int(v) => v.to_string(),
        Pat::Variant { enum_name, variant } => format!("{enum_name}::{variant}"),
    }
}

/// A string literal with the subset's escapes.
fn str_lit(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
