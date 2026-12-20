//! Prints the IR back as readable C.
//!
//! Implicit conversions are not printed (the C compiler re-derives them);
//! unsupported nodes print as a call to an undeclared function so that an
//! output containing them can never compile silently.

use crate::ast::*;
use crate::types::{IntRank, Type};
use std::fmt::Write;

fn prec(e: &Expr) -> u8 {
    match &e.kind {
        ExprKind::Binary(op, ..) => match op {
            BinOp::Comma => 1,
            BinOp::LOr => 4,
            BinOp::LAnd => 5,
            BinOp::BitOr => 6,
            BinOp::BitXor => 7,
            BinOp::BitAnd => 8,
            BinOp::Eq | BinOp::Ne => 9,
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => 10,
            BinOp::Shl | BinOp::Shr => 11,
            BinOp::Add | BinOp::Sub => 12,
            BinOp::Mul | BinOp::Div | BinOp::Rem => 13,
        },
        ExprKind::Assign { .. } => 2,
        ExprKind::Cond(..) => 3,
        ExprKind::Unary(op, _) => match op {
            UnOp::PostInc | UnOp::PostDec => 15,
            _ => 14,
        },
        ExprKind::Cast {
            implicit: true,
            expr,
            ..
        } => prec(expr),
        ExprKind::Cast { .. } | ExprKind::SizeofExpr(_) | ExprKind::SizeofType(_) => 14,
        ExprKind::Call(..)
        | ExprKind::Index(..)
        | ExprKind::Member { .. }
        | ExprKind::CompoundLit(_) => 15,
        _ => 16,
    }
}

fn int_suffix(t: &Type) -> &'static str {
    match t {
        Type::Int { signed, rank } => match (signed, rank) {
            (false, IntRank::Long) => "ul",
            (true, IntRank::Long) => "l",
            (false, IntRank::LongLong) => "ull",
            (true, IntRank::LongLong) => "ll",
            (false, _) => "u",
            (true, _) => "",
        },
        _ => "",
    }
}

fn escape_bytes(bytes: &[u8], quote: char) -> String {
    let mut s = String::new();
    for &b in bytes {
        match b {
            b'\n' => s.push_str("\\n"),
            b'\t' => s.push_str("\\t"),
            b'\r' => s.push_str("\\r"),
            b'\\' => s.push_str("\\\\"),
            b'"' if quote == '"' => s.push_str("\\\""),
            b'\'' if quote == '\'' => s.push_str("\\'"),
            0x20..=0x7e => s.push(b as char),
            // Three octal digits: never absorbs a following digit.
            _ => write!(s, "\\{b:03o}").unwrap(),
        }
    }
    s
}

/// Prints an expression.
pub fn expr(e: &Expr) -> String {
    pexpr(e, 0)
}

fn pexpr(e: &Expr, min: u8) -> String {
    let s = match &e.kind {
        ExprKind::IntLit(v) => format!("{v}{}", int_suffix(&e.ty.ty)),
        ExprKind::FloatLit(v) => {
            let mut s = v.clone();
            if !s.contains(['.', 'e', 'E', 'n', 'i']) {
                s.push_str(".0");
            }
            if e.ty.ty == Type::Float {
                s.push('f');
            }
            s
        }
        ExprKind::CharLit(c) => match u8::try_from(*c) {
            Ok(b) if b < 0x80 => format!("'{}'", escape_bytes(&[b], '\'')),
            _ => c.to_string(),
        },
        ExprKind::StrLit(b) => format!("\"{}\"", escape_bytes(b, '"')),
        ExprKind::Ref { name, .. } => name.clone(),
        ExprKind::Unary(op, x) => match op {
            UnOp::PostInc => format!("{}++", pexpr(x, 15)),
            UnOp::PostDec => format!("{}--", pexpr(x, 15)),
            _ => {
                let o = match op {
                    UnOp::Neg => "-",
                    UnOp::Plus => "+",
                    UnOp::BitNot => "~",
                    UnOp::Not => "!",
                    UnOp::Deref => "*",
                    UnOp::AddrOf => "&",
                    UnOp::PreInc => "++",
                    _ => "--",
                };
                let inner = pexpr(x, 14);
                // `- -x`, `+ +x`, `& &x`: never glue two operator characters.
                if inner.starts_with(&o[o.len() - 1..]) {
                    format!("{o} {inner}")
                } else {
                    format!("{o}{inner}")
                }
            }
        },
        ExprKind::Binary(op, a, b) => {
            let p = prec(e);
            let sep = if *op == BinOp::Comma { "" } else { " " };
            format!("{}{sep}{} {}", pexpr(a, p), op.as_str(), pexpr(b, p + 1))
        }
        ExprKind::Assign { op, lhs, rhs } => format!(
            "{} {}= {}",
            pexpr(lhs, 14),
            op.map(BinOp::as_str).unwrap_or(""),
            pexpr(rhs, 2)
        ),
        ExprKind::Cond(c, t, f) => {
            format!("{} ? {} : {}", pexpr(c, 4), pexpr(t, 2), pexpr(f, 3))
        }
        ExprKind::Call(c, args) => {
            let args: Vec<String> = args.iter().map(|a| pexpr(a, 2)).collect();
            format!("{}({})", pexpr(c, 15), args.join(", "))
        }
        ExprKind::Cast {
            implicit: true,
            expr,
            ..
        } => return pexpr(expr, min),
        ExprKind::Cast { expr, .. } => format!("({}){}", e.ty, pexpr(expr, 14)),
        ExprKind::Index(b, i) => format!("{}[{}]", pexpr(b, 15), pexpr(i, 0)),
        ExprKind::Member { base, field, arrow } => format!(
            "{}{}{field}",
            pexpr(base, 15),
            if *arrow { "->" } else { "." }
        ),
        ExprKind::SizeofType(t) => format!("sizeof({t})"),
        ExprKind::SizeofExpr(x) => format!("sizeof({})", pexpr(x, 0)),
        ExprKind::InitList(es) => {
            if es.is_empty() {
                "{ 0 }".to_string()
            } else {
                let es: Vec<String> = es.iter().map(|x| pexpr(x, 2)).collect();
                format!("{{ {} }}", es.join(", "))
            }
        }
        ExprKind::UnionInit(field, x) => format!("{{ .{field} = {} }}", pexpr(x, 2)),
        ExprKind::CompoundLit(init) => format!("({}){}", e.ty, pexpr(init, 2)),
        ExprKind::ZeroInit => match e.ty.ty {
            Type::Int { .. }
            | Type::Char
            | Type::Bool
            | Type::Float
            | Type::Double
            | Type::LongDouble
            | Type::Pointer(_) => "0".to_string(),
            _ => "{ 0 }".to_string(),
        },
        ExprKind::Unsupported(k) => {
            format!(
                "__charybdis_unsupported(\"{}\")",
                escape_bytes(k.as_bytes(), '"')
            )
        }
    };
    if prec(e) < min {
        format!("({s})")
    } else {
        s
    }
}

fn storage(s: Storage) -> &'static str {
    match s {
        Storage::None => "",
        Storage::Static => "static ",
        Storage::Extern => "extern ",
    }
}

/// Prints a variable declaration without the trailing semicolon.
pub fn var_decl(d: &VarDecl) -> String {
    let mut s = format!("{}{}", storage(d.storage), d.ty.declare(&d.name));
    if let Some(i) = &d.init {
        write!(s, " = {}", pexpr(i, 2)).unwrap();
    }
    s
}

struct Printer {
    out: String,
}

impl Printer {
    fn line(&mut self, ind: usize, s: &str) {
        for _ in 0..ind {
            self.out.push_str("  ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    /// Prints `s` as the body of a control statement: always braced.
    fn body(&mut self, ind: usize, s: &Stmt) {
        match &s.kind {
            StmtKind::Compound(ss) => {
                for c in ss {
                    self.stmt(ind + 1, c, false);
                }
            }
            _ => self.stmt(ind + 1, s, false),
        }
    }

    fn stmt(&mut self, ind: usize, s: &Stmt, in_switch: bool) {
        match &s.kind {
            StmtKind::Compound(ss) => {
                self.line(ind, "{");
                for c in ss {
                    self.stmt(ind + 1, c, false);
                }
                self.line(ind, "}");
            }
            StmtKind::Decl(ds) => {
                for d in ds {
                    self.line(ind, &format!("{};", var_decl(d)));
                }
            }
            StmtKind::Expr(e) => self.line(ind, &format!("{};", expr(e))),
            StmtKind::If { cond, then, els } => {
                self.if_chain(ind, "if", cond, then, els.as_deref());
            }
            StmtKind::While { cond, body } => {
                self.line(ind, &format!("while ({}) {{", expr(cond)));
                self.body(ind, body);
                self.line(ind, "}");
            }
            StmtKind::DoWhile { body, cond } => {
                self.line(ind, "do {");
                self.body(ind, body);
                self.line(ind, &format!("}} while ({});", expr(cond)));
            }
            StmtKind::For {
                init,
                cond,
                inc,
                body,
            } => {
                let multi = matches!(init.as_deref(), Some(Stmt { kind: StmtKind::Decl(ds), .. }) if ds.len() != 1);
                let (ind0, init_s) = if multi {
                    // Several declarators may not share a base type: scope them
                    // in a block instead of guessing a joint declaration.
                    self.line(ind, "{");
                    self.stmt(ind + 1, init.as_deref().unwrap(), false);
                    (ind + 1, String::new())
                } else {
                    let s = match init.as_deref().map(|s| &s.kind) {
                        Some(StmtKind::Decl(ds)) => var_decl(&ds[0]),
                        Some(StmtKind::Expr(e)) => expr(e),
                        None | Some(StmtKind::Null) => String::new(),
                        Some(_) => "__charybdis_unsupported(\"for-init\")".to_string(),
                    };
                    (ind, s)
                };
                let c = cond.as_ref().map(expr).unwrap_or_default();
                let i = inc.as_ref().map(expr).unwrap_or_default();
                self.line(ind0, &format!("for ({init_s}; {c}; {i}) {{"));
                self.body(ind0, body);
                self.line(ind0, "}");
                if multi {
                    self.line(ind, "}");
                }
            }
            StmtKind::Switch { cond, body } => {
                self.line(ind, &format!("switch ({}) {{", expr(cond)));
                match &body.kind {
                    StmtKind::Compound(ss) => {
                        for c in ss {
                            self.stmt(ind + 1, c, true);
                        }
                    }
                    _ => self.stmt(ind + 1, body, true),
                }
                self.line(ind, "}");
            }
            StmtKind::Case { value, body } => {
                self.line(ind, &format!("case {}:", expr(value)));
                self.case_body(ind, body);
            }
            StmtKind::Default(body) => {
                self.line(ind, "default:");
                self.case_body(ind, body);
            }
            StmtKind::Break => self.line(ind + usize::from(in_switch), "break;"),
            StmtKind::Continue => self.line(ind + usize::from(in_switch), "continue;"),
            StmtKind::Return(e) => {
                let ind = ind + usize::from(in_switch);
                match e {
                    Some(e) => self.line(ind, &format!("return {};", expr(e))),
                    None => self.line(ind, "return;"),
                }
            }
            StmtKind::Goto(l) => self.line(ind + usize::from(in_switch), &format!("goto {l};")),
            StmtKind::Label(l, body) => {
                self.line(ind.saturating_sub(1), &format!("{l}:"));
                self.stmt(ind, body, in_switch);
            }
            StmtKind::Null => self.line(ind + usize::from(in_switch), ";"),
            StmtKind::Unsupported(k) => self.line(
                ind,
                &format!(
                    "__charybdis_unsupported(\"{}\");",
                    escape_bytes(k.as_bytes(), '"')
                ),
            ),
        }
    }

    fn case_body(&mut self, ind: usize, body: &Stmt) {
        match &body.kind {
            // Stacked labels stay at the label's own indentation.
            StmtKind::Case { .. } | StmtKind::Default(_) => self.stmt(ind, body, true),
            _ => self.stmt(ind + 1, body, false),
        }
    }

    fn if_chain(&mut self, ind: usize, kw: &str, cond: &Expr, then: &Stmt, els: Option<&Stmt>) {
        self.line(ind, &format!("{kw} ({}) {{", expr(cond)));
        self.body(ind, then);
        match els {
            None => self.line(ind, "}"),
            Some(Stmt {
                kind: StmtKind::If { cond, then, els },
                ..
            }) => self.if_chain(ind, "} else if", cond, then, els.as_deref()),
            Some(e) => {
                self.line(ind, "} else {");
                self.body(ind, e);
                self.line(ind, "}");
            }
        }
    }
}

/// Prints a statement at the given indentation level.
pub fn stmt(s: &Stmt, indent: usize) -> String {
    let mut p = Printer { out: String::new() };
    p.stmt(indent, s, false);
    p.out
}

/// Prints the signature of a function, without body or semicolon.
pub fn signature(f: &Function) -> String {
    let mut ps: Vec<String> = f.params.iter().map(|p| p.ty.declare(&p.name)).collect();
    if f.variadic {
        ps.push("...".into());
    }
    if ps.is_empty() {
        ps.push("void".into());
    }
    let decl = format!("{}({})", f.name, ps.join(", "));
    // `inline` on a function with external linkage makes a C99 inline
    // definition: no symbol is emitted, and a call the compiler does not
    // inline fails to link. The linked program has exactly one definition
    // of each function, so the keyword is kept only on `static` ones.
    let inline = f.inline && f.storage == Storage::Static;
    format!(
        "{}{}{}",
        storage(f.storage),
        if inline { "inline " } else { "" },
        f.ret.declare(&decl)
    )
}

fn type_decl(out: &mut String, t: &TypeDecl) {
    match t {
        TypeDecl::Record(r) => {
            let kw = if r.union { "union" } else { "struct" };
            match &r.fields {
                None => writeln!(out, "{kw} {};", r.tag).unwrap(),
                Some(fields) => {
                    writeln!(out, "{kw} {} {{", r.tag).unwrap();
                    for f in fields {
                        let bits = f.bits.map(|b| format!(" : {b}")).unwrap_or_default();
                        writeln!(out, "  {}{bits};", f.ty.declare(&f.name)).unwrap();
                    }
                    out.push_str("};\n");
                }
            }
        }
        TypeDecl::Enum(e) => {
            let cs: Vec<String> = e
                .constants
                .iter()
                .map(|(n, v)| format!("{n} = {v}"))
                .collect();
            writeln!(out, "enum {} {{ {} }};", e.tag, cs.join(", ")).unwrap();
        }
        TypeDecl::Typedef(td) => writeln!(out, "typedef {};", td.ty.declare(&td.name)).unwrap(),
    }
}

/// Prints the whole program as one C translation unit.
pub fn program(p: &Program) -> String {
    let mut out = String::new();
    writeln!(
        out,
        "/* Generated by charybdis from project `{}`. Do not edit. */",
        p.name
    )
    .unwrap();
    for (name, value) in &p.feature_macros {
        writeln!(out, "#define {}", format!("{name} {value}").trim_end()).unwrap();
    }
    for i in &p.includes {
        writeln!(out, "#include <{i}>").unwrap();
    }
    for i in &p.local_includes {
        writeln!(out, "#include \"{i}\"").unwrap();
    }
    if !p.types.is_empty() {
        out.push('\n');
    }
    for t in &p.types {
        type_decl(&mut out, t);
    }
    let user_fns: Vec<&Function> = p.functions.iter().filter(|f| !f.system).collect();
    if !user_fns.is_empty() {
        out.push('\n');
    }
    let extern_fns: Vec<&Function> = user_fns
        .iter()
        .copied()
        .filter(|f| f.body.is_none() && f.storage != Storage::Static)
        .collect();
    for f in &user_fns {
        if f.body.is_some() || f.storage == Storage::Static {
            writeln!(out, "{};", signature(f)).unwrap();
        }
    }
    if !extern_fns.is_empty() {
        out.push_str("#ifdef __cplusplus\nextern \"C\" {\n#endif\n");
        for f in &extern_fns {
            writeln!(out, "{};", signature(f)).unwrap();
        }
        out.push_str("#ifdef __cplusplus\n}\n#endif\n");
    }
    let globals: Vec<&Global> = p.globals.iter().filter(|g| !g.system).collect();
    if !globals.is_empty() {
        out.push('\n');
    }
    for g in globals {
        writeln!(out, "{};", var_decl(&g.var)).unwrap();
    }
    for f in user_fns {
        if let Some(body) = &f.body {
            writeln!(out, "\n{}", signature(f)).unwrap();
            out.push_str(&stmt(body, 0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::QType;

    fn l() -> Loc {
        Loc::default()
    }
    fn var(n: &str) -> Expr {
        Expr::new(
            ExprKind::Ref {
                name: n.into(),
                kind: RefKind::Local,
            },
            QType::int(),
            l(),
        )
    }
    fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
        Expr::new(
            ExprKind::Binary(op, Box::new(a), Box::new(b)),
            QType::int(),
            l(),
        )
    }
    fn un(op: UnOp, a: Expr) -> Expr {
        Expr::new(ExprKind::Unary(op, Box::new(a)), QType::int(), l())
    }

    #[test]
    fn parenthesizes_by_precedence_and_associativity() {
        let e = bin(BinOp::Mul, bin(BinOp::Add, var("a"), var("b")), var("c"));
        assert_eq!(expr(&e), "(a + b) * c");
        let e = bin(BinOp::Sub, var("a"), bin(BinOp::Sub, var("b"), var("c")));
        assert_eq!(expr(&e), "a - (b - c)");
        let e = bin(BinOp::Sub, bin(BinOp::Sub, var("a"), var("b")), var("c"));
        assert_eq!(expr(&e), "a - b - c");
    }

    #[test]
    fn never_glues_unary_operators() {
        assert_eq!(expr(&un(UnOp::Neg, un(UnOp::Neg, var("x")))), "- -x");
        assert_eq!(expr(&un(UnOp::Neg, un(UnOp::PreDec, var("x")))), "- --x");
        assert_eq!(expr(&un(UnOp::Deref, un(UnOp::AddrOf, var("x")))), "*&x");
    }

    #[test]
    fn implicit_casts_vanish_and_explicit_casts_print() {
        let mk = |implicit| {
            Expr::new(
                ExprKind::Cast {
                    kind: CastKind::Integral,
                    implicit,
                    expr: Box::new(bin(BinOp::Add, var("a"), var("b"))),
                },
                QType::named("uint8_t"),
                l(),
            )
        };
        assert_eq!(expr(&mk(true)), "a + b");
        assert_eq!(expr(&mk(false)), "(uint8_t)(a + b)");
    }

    #[test]
    fn feature_macros_come_first_and_union_initializers_name_the_member() {
        let mut p = Program {
            name: "demo".into(),
            ..Program::default()
        };
        p.feature_macros.push(("_GNU_SOURCE".into(), String::new()));
        p.feature_macros
            .push(("_FILE_OFFSET_BITS".into(), "64".into()));
        p.includes.push("stdio.h".into());
        assert!(program(&p)
            .contains("#define _GNU_SOURCE\n#define _FILE_OFFSET_BITS 64\n#include <stdio.h>\n"));
        let u = Expr::new(
            ExprKind::UnionInit("f".into(), Box::new(var("x"))),
            QType::int(),
            l(),
        );
        assert_eq!(expr(&u), "{ .f = x }");
    }

    #[test]
    fn literals_carry_their_type_suffix_and_escapes() {
        let ul = QType::new(Type::Int {
            signed: false,
            rank: IntRank::Long,
        });
        assert_eq!(expr(&Expr::int(7, ul, l())), "7ul");
        let s = Expr::new(ExprKind::StrLit(b"a\"\n\x01".to_vec()), QType::int(), l());
        assert_eq!(expr(&s), "\"a\\\"\\n\\001\"");
        let f = Expr::new(ExprKind::FloatLit("1".into()), QType::new(Type::Float), l());
        assert_eq!(expr(&f), "1.0f");
        let c = Expr::new(ExprKind::CharLit(39), QType::int(), l());
        assert_eq!(expr(&c), "'\\''");
    }

    #[test]
    fn unsupported_nodes_cannot_compile_silently() {
        let e = Expr::new(ExprKind::Unsupported("StmtExpr".into()), QType::int(), l());
        assert!(expr(&e).starts_with("__charybdis_unsupported("));
        let s = Stmt::new(StmtKind::Unsupported("GCCAsmStmt".into()), l());
        assert!(stmt(&s, 0).contains("__charybdis_unsupported("));
    }

    #[test]
    fn statements_are_braced_and_else_if_chains_stay_flat() {
        let ret = |n| Stmt::new(StmtKind::Return(Some(Expr::int(n, QType::int(), l()))), l());
        let inner = Stmt::new(
            StmtKind::If {
                cond: var("b"),
                then: Box::new(ret(2)),
                els: Some(Box::new(ret(3))),
            },
            l(),
        );
        let s = Stmt::new(
            StmtKind::If {
                cond: var("a"),
                then: Box::new(ret(1)),
                els: Some(Box::new(inner)),
            },
            l(),
        );
        assert_eq!(
            stmt(&s, 0),
            "if (a) {\n  return 1;\n} else if (b) {\n  return 2;\n} else {\n  return 3;\n}\n"
        );
    }

    #[test]
    fn program_prints_types_prototypes_and_bodies() {
        let mut p = Program {
            name: "demo".into(),
            ..Program::default()
        };
        p.includes.push("stdint.h".into());
        p.types.push(TypeDecl::Typedef(Typedef {
            name: "pt".into(),
            ty: QType::new(Type::Record {
                union: false,
                tag: "pt".into(),
            }),
            loc: l(),
        }));
        p.types.push(TypeDecl::Record(Record {
            tag: "pt".into(),
            union: false,
            fields: Some(vec![Field {
                name: "x".into(),
                ty: QType::int(),
                bits: None,
                loc: l(),
            }]),
            loc: l(),
        }));
        p.functions.push(Function {
            name: "f".into(),
            ret: QType::int(),
            params: vec![],
            variadic: false,
            body: Some(Stmt::new(
                StmtKind::Compound(vec![Stmt::new(StmtKind::Return(Some(var("RED"))), l())]),
                l(),
            )),
            storage: Storage::Static,
            inline: false,
            loc: l(),
            system: false,
        });
        let c = program(&p);
        assert!(c.contains("#include <stdint.h>\n"));
        assert!(c.contains("typedef struct pt pt;\nstruct pt {\n  int x;\n};\n"));
        assert!(c.contains("static int f(void);\n"));
        assert!(c.contains("static int f(void)\n{\n  return RED;\n}\n"));
    }

    #[test]
    fn inline_is_kept_only_where_it_cannot_remove_the_symbol() {
        let mut f = Function {
            name: "f".into(),
            ret: QType::int(),
            params: vec![],
            variadic: false,
            body: None,
            storage: Storage::Static,
            inline: true,
            loc: l(),
            system: false,
        };
        assert_eq!(signature(&f), "static inline int f(void)");
        // bzip2's `__inline__ Int32 BZ2_indexIntoF(...)`: printed with the
        // keyword it would be a C99 inline definition and not link at -O0.
        f.storage = Storage::None;
        assert_eq!(signature(&f), "int f(void)");
    }

    #[test]
    fn external_declarations_get_extern_c_guard() {
        let mut p = Program::default();
        p.functions.push(Function {
            name: "helper".into(),
            ret: QType::int(),
            params: vec![],
            variadic: false,
            body: None,
            storage: Storage::Static,
            inline: false,
            loc: l(),
            system: false,
        });
        p.functions.push(Function {
            name: "malloc".into(),
            ret: QType::new(Type::Void).ptr_to(),
            params: vec![],
            variadic: false,
            body: None,
            storage: Storage::None,
            inline: false,
            loc: l(),
            system: false,
        });
        let c = program(&p);
        assert!(c.contains("static int helper(void);\n#ifdef __cplusplus\nextern \"C\" {\n#endif\nvoid *malloc(void);\n#ifdef __cplusplus\n}\n#endif\n"));
    }
}
