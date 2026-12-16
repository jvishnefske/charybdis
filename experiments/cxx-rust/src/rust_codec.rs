//! Q3 Rust codec: prints [`crate::slice_ir::Program`] as safe Rust and parses
//! safe Rust back to [`crate::slice_ir::Program`] using `syn`.

use crate::slice_ir::{
    BinOp, BuiltinMethod, Diag, Expr, FuncDef, Param, Program, Stmt, StructDef, Ty, UnOp,
};
use std::collections::BTreeMap;
use std::fmt::Write;
use syn::spanned::Spanned;

/// Prints `prog` as safe canonical Rust (zero `unsafe`).
pub fn print_rust(prog: &Program) -> String {
    let mut norm = prog.clone();
    norm.normalize();
    let structs = norm.struct_map();
    let mut out = String::new();

    for s in &norm.structs {
        let is_copy = Ty::Struct(s.name.clone()).is_copy(&structs);
        let derives = if is_copy { "Clone, Copy" } else { "Clone" };
        let _ = writeln!(out, "#[derive({derives})]");
        let _ = writeln!(out, "struct {} {{", s.name);
        for (fname, fty) in &s.fields {
            let _ = writeln!(out, "    {fname}: {},", print_ty(fty));
        }
        out.push_str("}\n\n");
    }

    for f in &norm.funcs {
        print_func(&mut out, f);
        out.push('\n');
    }

    out.push_str("fn main() {\n    std::process::exit(slice_main());\n}\n");
    out
}

pub fn print_ty(ty: &Ty) -> String {
    match ty {
        Ty::I32 => "i32".into(),
        Ty::I64 => "i64".into(),
        Ty::U32 => "u32".into(),
        Ty::U64 => "u64".into(),
        Ty::USize => "usize".into(),
        Ty::Bool => "bool".into(),
        Ty::Void => "()".into(),
        Ty::Struct(name) => name.clone(),
        Ty::Array(elem, n) => format!("[{}; {n}]", print_ty(elem)),
        Ty::Vec(elem) => format!("Vec<{}>", print_ty(elem)),
        Ty::Ref { inner, is_mut } => {
            if *is_mut {
                format!("&mut {}", print_ty(inner))
            } else {
                format!("&{}", print_ty(inner))
            }
        }
    }
}

fn print_func(out: &mut String, f: &FuncDef) {
    let name = if f.name == "main" {
        "slice_main"
    } else {
        f.name.as_str()
    };
    let _ = write!(out, "fn {name}(");
    for (i, p) in f.params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        let mut_kw = if p.is_mut { "mut " } else { "" };
        let _ = write!(out, "{mut_kw}{}: {}", p.name, print_ty(&p.ty));
    }
    out.push(')');
    if f.ret != Ty::Void {
        let _ = write!(out, " -> {}", print_ty(&f.ret));
    }
    out.push_str(" {\n");
    for s in &f.body {
        print_stmt(out, s, 1);
    }
    out.push_str("}\n");
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

fn print_stmt(out: &mut String, stmt: &Stmt, level: usize) {
    indent(out, level);
    match stmt {
        Stmt::Let {
            name,
            ty,
            is_mut,
            init,
        } => {
            let mut_kw = if *is_mut { "mut " } else { "" };
            let _ = writeln!(
                out,
                "let {mut_kw}{name}: {} = {};",
                print_ty(ty),
                print_expr(init)
            );
        }
        Stmt::Assign { target, value } => {
            let _ = writeln!(out, "{} = {};", print_expr(target), print_expr(value));
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
        } => {
            let _ = writeln!(out, "if {} {{", print_expr(cond));
            for s in then_body {
                print_stmt(out, s, level + 1);
            }
            indent(out, level);
            if else_body.is_empty() {
                out.push_str("}\n");
            } else {
                out.push_str("} else {\n");
                for s in else_body {
                    print_stmt(out, s, level + 1);
                }
                indent(out, level);
                out.push_str("}\n");
            }
        }
        Stmt::While { cond, body } => {
            let _ = writeln!(out, "while {} {{", print_expr(cond));
            for s in body {
                print_stmt(out, s, level + 1);
            }
            indent(out, level);
            out.push_str("}\n");
        }
        Stmt::ForRange {
            var,
            start,
            end,
            body,
            ..
        } => {
            let _ = writeln!(
                out,
                "for {var} in {}..{} {{",
                print_expr(start),
                print_expr(end)
            );
            for s in body {
                print_stmt(out, s, level + 1);
            }
            indent(out, level);
            out.push_str("}\n");
        }
        Stmt::Print(e) => {
            let _ = writeln!(out, "println!(\"{{}}\", {});", print_expr(e));
        }
        Stmt::Return(Some(e)) => {
            let _ = writeln!(out, "return {};", print_expr(e));
        }
        Stmt::Return(None) => {
            out.push_str("return;\n");
        }
        Stmt::ExprStmt(e) => {
            let _ = writeln!(out, "{};", print_expr(e));
        }
    }
}

fn print_binop(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Rem => "%",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And => "&&",
        BinOp::Or => "||",
    }
}

fn print_expr(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v, ty) => {
            let suf = match ty {
                Ty::I32 => "i32",
                Ty::I64 => "i64",
                Ty::U32 => "u32",
                Ty::U64 => "u64",
                Ty::USize => "usize",
                _ => "",
            };
            format!("{v}{suf}")
        }
        Expr::BoolLit(b) => if *b { "true" } else { "false" }.into(),
        Expr::Var(name) => name.clone(),
        Expr::Deref(inner) => format!("(*{})", print_expr(inner)),
        Expr::Borrow { expr, is_mut } => {
            if *is_mut {
                format!("&mut {}", print_expr(expr))
            } else {
                format!("&{}", print_expr(expr))
            }
        }
        Expr::Clone(inner) => format!("{}.clone()", print_expr(inner)),
        Expr::Binary { op, lhs, rhs } => {
            format!(
                "({} {} {})",
                print_expr(lhs),
                print_binop(*op),
                print_expr(rhs)
            )
        }
        Expr::Unary { op, expr } => {
            let sym = match op {
                UnOp::Neg => "-",
                UnOp::Not => "!",
            };
            format!("({sym}{})", print_expr(expr))
        }
        Expr::Cast { expr, ty } => format!("({} as {})", print_expr(expr), print_ty(ty)),
        Expr::Field { base, field } => format!("{}.{field}", print_expr(base)),
        Expr::Index { base, index } => format!("{}[{}]", print_expr(base), print_expr(index)),
        Expr::Call { func, args } => {
            let rendered: Vec<String> = args.iter().map(print_expr).collect();
            format!("{func}({})", rendered.join(", "))
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
        } => match method {
            BuiltinMethod::Len => format!("{}.len()", print_expr(receiver)),
            BuiltinMethod::Push => {
                let rendered: Vec<String> = args.iter().map(print_expr).collect();
                format!("{}.push({})", print_expr(receiver), rendered.join(", "))
            }
            BuiltinMethod::Pop => format!("{}.pop()", print_expr(receiver)),
        },
        Expr::StructLit { name, fields } => {
            let rendered: Vec<String> = fields
                .iter()
                .map(|(f, e)| format!("{f}: {}", print_expr(e)))
                .collect();
            format!("{name} {{ {} }}", rendered.join(", "))
        }
        Expr::ArrayLit { elems, .. } => {
            let rendered: Vec<String> = elems.iter().map(print_expr).collect();
            format!("[{}]", rendered.join(", "))
        }
        Expr::VecLit { elem_ty, elems } => {
            if elems.is_empty() {
                format!("Vec::<{}>::new()", print_ty(elem_ty))
            } else {
                let rendered: Vec<String> = elems.iter().map(print_expr).collect();
                format!("vec![{}]", rendered.join(", "))
            }
        }
    }
}

/// Parses safe Rust in the vertical-slice image back to [`Program`] using `syn`.
pub fn parse_rust(src: &str, file: &str) -> Result<Program, Vec<Diag>> {
    let parsed = syn::parse_file(src).map_err(|e| {
        let s = e.span().start();
        vec![Diag::new(
            file,
            s.line as u32,
            s.column as u32 + 1,
            "E-RS-SYNTAX",
            e.to_string(),
        )]
    })?;

    let mut parser = RustParser {
        file,
        diags: Vec::new(),
        structs: BTreeMap::new(),
    };
    let mut structs = Vec::new();
    let mut funcs = Vec::new();

    for item in &parsed.items {
        if let syn::Item::Struct(st) = item {
            if let Some(def) = parser.parse_struct(st) {
                parser.structs.insert(def.name.clone(), def.clone());
                structs.push(def);
            }
        }
    }

    for item in &parsed.items {
        match item {
            syn::Item::Struct(_) => {}
            syn::Item::Fn(func) => {
                if func.sig.ident == "main" {
                    continue;
                }
                if let Some(def) = parser.parse_fn(func) {
                    funcs.push(def);
                }
            }
            other => parser.err(other.span(), "E-RS-ITEM", "unsupported top-level Rust item"),
        }
    }

    if !parser.diags.is_empty() {
        return Err(parser.diags);
    }

    let mut prog = Program { structs, funcs };
    prog.normalize();
    Ok(prog)
}

struct RustParser<'a> {
    file: &'a str,
    diags: Vec<Diag>,
    structs: BTreeMap<String, StructDef>,
}

impl<'a> RustParser<'a> {
    fn err(&mut self, span: proc_macro2::Span, rule: &str, msg: impl Into<String>) {
        let s = span.start();
        self.diags.push(Diag::new(
            self.file,
            s.line as u32,
            s.column as u32 + 1,
            rule,
            msg,
        ));
    }

    fn parse_ty(&mut self, ty: &syn::Type) -> Option<Ty> {
        match ty {
            syn::Type::Path(tp) => {
                let seg = tp.path.segments.last()?;
                let name = seg.ident.to_string();
                match name.as_str() {
                    "i32" => Some(Ty::I32),
                    "i64" => Some(Ty::I64),
                    "u32" => Some(Ty::U32),
                    "u64" => Some(Ty::U64),
                    "usize" => Some(Ty::USize),
                    "bool" => Some(Ty::Bool),
                    "Vec" => {
                        if let syn::PathArguments::AngleBracketed(ab) = &seg.arguments {
                            if let Some(syn::GenericArgument::Type(inner)) = ab.args.first() {
                                return Some(Ty::Vec(Box::new(self.parse_ty(inner)?)));
                            }
                        }
                        self.err(ty.span(), "E-RS-TYPE", "Vec requires one type argument");
                        None
                    }
                    other => Some(Ty::Struct(other.to_string())),
                }
            }
            syn::Type::Array(arr) => {
                let elem = self.parse_ty(&arr.elem)?;
                let len = match &arr.len {
                    syn::Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Int(li),
                        ..
                    }) => li.base10_parse::<usize>().ok()?,
                    _ => {
                        self.err(
                            arr.span(),
                            "E-RS-TYPE",
                            "array length must be integer literal",
                        );
                        return None;
                    }
                };
                Some(Ty::Array(Box::new(elem), len))
            }
            syn::Type::Reference(rf) => {
                let inner = self.parse_ty(&rf.elem)?;
                Some(Ty::Ref {
                    inner: Box::new(inner),
                    is_mut: rf.mutability.is_some(),
                })
            }
            syn::Type::Tuple(t) if t.elems.is_empty() => Some(Ty::Void),
            _ => {
                self.err(ty.span(), "E-RS-TYPE", "unsupported Rust type");
                None
            }
        }
    }

    fn parse_struct(&mut self, st: &syn::ItemStruct) -> Option<StructDef> {
        let name = st.ident.to_string();
        let mut fields = Vec::new();
        match &st.fields {
            syn::Fields::Named(named) => {
                for f in &named.named {
                    let fname = f.ident.as_ref()?.to_string();
                    let fty = self.parse_ty(&f.ty)?;
                    fields.push((fname, fty));
                }
            }
            _ => {
                self.err(
                    st.span(),
                    "E-RS-STRUCT",
                    "only named-field structs are supported",
                );
                return None;
            }
        }
        Some(StructDef { name, fields })
    }

    fn parse_fn(&mut self, func: &syn::ItemFn) -> Option<FuncDef> {
        if func.sig.unsafety.is_some() {
            self.err(func.sig.span(), "E-RS-UNSAFE", "unsafe fn is forbidden");
            return None;
        }
        let raw_name = func.sig.ident.to_string();
        let name = if raw_name == "slice_main" {
            "main".to_string()
        } else {
            raw_name
        };
        let mut params = Vec::new();
        for inp in &func.sig.inputs {
            match inp {
                syn::FnArg::Typed(pt) => {
                    let (pname, is_mut) = match &*pt.pat {
                        syn::Pat::Ident(pi) => (pi.ident.to_string(), pi.mutability.is_some()),
                        _ => {
                            self.err(pt.span(), "E-RS-PARAM", "parameter pattern must be ident");
                            return None;
                        }
                    };
                    let pty = self.parse_ty(&pt.ty)?;
                    params.push(Param {
                        name: pname,
                        ty: pty,
                        is_mut,
                    });
                }
                syn::FnArg::Receiver(r) => {
                    self.err(
                        r.span(),
                        "E-RS-METHOD",
                        "methods are outside vertical slice",
                    );
                    return None;
                }
            }
        }
        let ret = match &func.sig.output {
            syn::ReturnType::Default => Ty::Void,
            syn::ReturnType::Type(_, t) => self.parse_ty(t)?,
        };
        let body = self.parse_stmts(&func.block.stmts, ret != Ty::Void);
        Some(FuncDef {
            name,
            params,
            ret,
            body,
        })
    }

    fn parse_stmts(&mut self, stmts: &[syn::Stmt], tail_is_return: bool) -> Vec<Stmt> {
        let mut out = Vec::new();
        let last_idx = stmts.len().saturating_sub(1);
        for (idx, stmt) in stmts.iter().enumerate() {
            match stmt {
                syn::Stmt::Local(local) => {
                    if let Some(s) = self.parse_local(local) {
                        out.push(s);
                    }
                }
                syn::Stmt::Expr(expr, semi) => {
                    if semi.is_none() && tail_is_return && idx == last_idx {
                        if let Some(e) = self.parse_expr(expr, None) {
                            out.push(Stmt::Return(Some(e)));
                        }
                    } else if let Some(s) = self.parse_expr_stmt(expr) {
                        out.push(s);
                    }
                }
                syn::Stmt::Macro(m) => {
                    if let Some(s) = self.parse_macro_stmt(&m.mac) {
                        out.push(s);
                    }
                }
                other => self.err(other.span(), "E-RS-STMT", "unsupported Rust statement"),
            }
        }
        out
    }

    fn parse_local(&mut self, local: &syn::Local) -> Option<Stmt> {
        let (name, is_mut, ty) = match &local.pat {
            syn::Pat::Type(pt) => {
                let ty = self.parse_ty(&pt.ty)?;
                match &*pt.pat {
                    syn::Pat::Ident(pi) => (pi.ident.to_string(), pi.mutability.is_some(), ty),
                    _ => {
                        self.err(
                            pt.span(),
                            "E-RS-LET",
                            "let binding must be a simple identifier",
                        );
                        return None;
                    }
                }
            }
            _ => {
                self.err(
                    local.span(),
                    "E-RS-LET-TYPE",
                    "let binding must have an explicit type annotation",
                );
                return None;
            }
        };
        let Some(init) = &local.init else {
            self.err(local.span(), "E-RS-UNINIT", "uninitialised let binding");
            return None;
        };
        let init_expr = self.parse_expr(&init.expr, Some(&ty))?;
        Some(Stmt::Let {
            name,
            ty,
            is_mut,
            init: init_expr,
        })
    }

    fn parse_macro_stmt(&mut self, mac: &syn::Macro) -> Option<Stmt> {
        if mac.path.is_ident("println") {
            let tokens = mac.tokens.to_string();
            let (_, arg_str) = tokens.split_once(',')?;
            let expr: syn::Expr = syn::parse_str(arg_str.trim()).ok()?;
            let e = self.parse_expr(&expr, None)?;
            return Some(Stmt::Print(e));
        }
        self.err(mac.span(), "E-RS-MACRO", "unsupported Rust macro");
        None
    }

    fn parse_expr_stmt(&mut self, expr: &syn::Expr) -> Option<Stmt> {
        match expr {
            syn::Expr::Unsafe(u) => {
                self.err(u.span(), "E-RS-UNSAFE", "unsafe block is forbidden");
                None
            }
            syn::Expr::Assign(a) => {
                let target = self.parse_expr(&a.left, None)?;
                let value = self.parse_expr(&a.right, None)?;
                Some(Stmt::Assign { target, value })
            }
            syn::Expr::If(ei) => {
                let cond = self.parse_expr(&ei.cond, None)?;
                let then_body = self.parse_stmts(&ei.then_branch.stmts, false);
                let else_body = match &ei.else_branch {
                    None => Vec::new(),
                    Some((_, eb)) => match &**eb {
                        syn::Expr::Block(b) => self.parse_stmts(&b.block.stmts, false),
                        syn::Expr::If(_) => self.parse_expr_stmt(eb).into_iter().collect(),
                        other => {
                            self.err(other.span(), "E-RS-ELSE", "unsupported else branch");
                            Vec::new()
                        }
                    },
                };
                Some(Stmt::If {
                    cond,
                    then_body,
                    else_body,
                })
            }
            syn::Expr::While(ew) => {
                let cond = self.parse_expr(&ew.cond, None)?;
                let body = self.parse_stmts(&ew.body.stmts, false);
                Some(Stmt::While { cond, body })
            }
            syn::Expr::ForLoop(ef) => {
                let var = match &*ef.pat {
                    syn::Pat::Ident(pi) => pi.ident.to_string(),
                    _ => {
                        self.err(ef.pat.span(), "E-RS-FOR", "for loop pattern must be ident");
                        return None;
                    }
                };
                let (start, end) = match &*ef.expr {
                    syn::Expr::Range(r) => {
                        let s = self.parse_expr(r.start.as_deref()?, None)?;
                        let e = self.parse_expr(r.end.as_deref()?, None)?;
                        (s, e)
                    }
                    _ => {
                        self.err(ef.expr.span(), "E-RS-FOR", "expected start..end range");
                        return None;
                    }
                };
                let ty = infer_lit_ty(&start)
                    .or_else(|| infer_lit_ty(&end))
                    .unwrap_or(Ty::USize);
                let body = self.parse_stmts(&ef.body.stmts, false);
                Some(Stmt::ForRange {
                    var,
                    ty,
                    start,
                    end,
                    body,
                })
            }
            syn::Expr::Return(er) => {
                let val = match &er.expr {
                    Some(e) => Some(self.parse_expr(e, None)?),
                    None => None,
                };
                Some(Stmt::Return(val))
            }
            syn::Expr::Macro(em) => self.parse_macro_stmt(&em.mac),
            other => {
                let e = self.parse_expr(other, None)?;
                Some(Stmt::ExprStmt(e))
            }
        }
    }

    fn parse_expr(&mut self, expr: &syn::Expr, expected: Option<&Ty>) -> Option<Expr> {
        match expr {
            syn::Expr::Paren(p) => self.parse_expr(&p.expr, expected),
            syn::Expr::Lit(el) => match &el.lit {
                syn::Lit::Int(li) => {
                    let ty = match li.suffix() {
                        "i32" => Ty::I32,
                        "i64" => Ty::I64,
                        "u32" => Ty::U32,
                        "u64" => Ty::U64,
                        "usize" => Ty::USize,
                        "" => expected.cloned().unwrap_or(Ty::I32),
                        other => {
                            self.err(
                                li.span(),
                                "E-RS-LIT",
                                format!("unsupported integer suffix `{other}`"),
                            );
                            return None;
                        }
                    };
                    let val = li.base10_parse::<i64>().ok()?;
                    Some(Expr::IntLit(val, ty))
                }
                syn::Lit::Bool(lb) => Some(Expr::BoolLit(lb.value)),
                _ => {
                    self.err(el.span(), "E-RS-LIT", "unsupported literal");
                    None
                }
            },
            syn::Expr::Path(ep) => {
                if ep.path.segments.len() == 1 {
                    Some(Expr::Var(ep.path.segments[0].ident.to_string()))
                } else {
                    self.err(ep.span(), "E-RS-PATH", "unsupported qualified path");
                    None
                }
            }
            syn::Expr::Reference(er) => {
                let inner = self.parse_expr(&er.expr, None)?;
                Some(Expr::Borrow {
                    expr: Box::new(inner),
                    is_mut: er.mutability.is_some(),
                })
            }
            syn::Expr::Unary(eu) => match eu.op {
                syn::UnOp::Deref(_) => {
                    let inner = self.parse_expr(&eu.expr, None)?;
                    Some(Expr::Deref(Box::new(inner)))
                }
                syn::UnOp::Neg(_) => {
                    let inner = self.parse_expr(&eu.expr, expected)?;
                    Some(Expr::Unary {
                        op: UnOp::Neg,
                        expr: Box::new(inner),
                    })
                }
                syn::UnOp::Not(_) => {
                    let inner = self.parse_expr(&eu.expr, expected)?;
                    Some(Expr::Unary {
                        op: UnOp::Not,
                        expr: Box::new(inner),
                    })
                }
                _ => {
                    self.err(eu.span(), "E-RS-UNOP", "unsupported unary operator");
                    None
                }
            },
            syn::Expr::Binary(eb) => {
                let op = match eb.op {
                    syn::BinOp::Add(_) => BinOp::Add,
                    syn::BinOp::Sub(_) => BinOp::Sub,
                    syn::BinOp::Mul(_) => BinOp::Mul,
                    syn::BinOp::Div(_) => BinOp::Div,
                    syn::BinOp::Rem(_) => BinOp::Rem,
                    syn::BinOp::Eq(_) => BinOp::Eq,
                    syn::BinOp::Ne(_) => BinOp::Ne,
                    syn::BinOp::Lt(_) => BinOp::Lt,
                    syn::BinOp::Le(_) => BinOp::Le,
                    syn::BinOp::Gt(_) => BinOp::Gt,
                    syn::BinOp::Ge(_) => BinOp::Ge,
                    syn::BinOp::And(_) => BinOp::And,
                    syn::BinOp::Or(_) => BinOp::Or,
                    _ => {
                        self.err(eb.span(), "E-RS-BINOP", "unsupported binary operator");
                        return None;
                    }
                };
                let lhs = self.parse_expr(&eb.left, None)?;
                let rhs = self.parse_expr(&eb.right, None)?;
                Some(Expr::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                })
            }
            syn::Expr::Cast(ec) => {
                let ty = self.parse_ty(&ec.ty)?;
                let inner = self.parse_expr(&ec.expr, None)?;
                Some(Expr::Cast {
                    expr: Box::new(inner),
                    ty,
                })
            }
            syn::Expr::Field(ef) => {
                let base = self.parse_expr(&ef.base, None)?;
                let field = match &ef.member {
                    syn::Member::Named(id) => id.to_string(),
                    syn::Member::Unnamed(_) => {
                        self.err(ef.span(), "E-RS-FIELD", "tuple fields not supported");
                        return None;
                    }
                };
                Some(Expr::Field {
                    base: Box::new(base),
                    field,
                })
            }
            syn::Expr::Index(ei) => {
                let base = self.parse_expr(&ei.expr, None)?;
                let index = self.parse_expr(&ei.index, Some(&Ty::USize))?;
                Some(Expr::Index {
                    base: Box::new(base),
                    index: Box::new(index),
                })
            }
            syn::Expr::Call(ec) => {
                if let syn::Expr::Path(ep) = &*ec.func {
                    // Handle `Vec::<T>::new()`
                    if ep.path.segments.len() == 2
                        && ep.path.segments[0].ident == "Vec"
                        && ep.path.segments[1].ident == "new"
                    {
                        let elem_ty = match &ep.path.segments[0].arguments {
                            syn::PathArguments::AngleBracketed(ab) => {
                                if let Some(syn::GenericArgument::Type(t)) = ab.args.first() {
                                    self.parse_ty(t)?
                                } else {
                                    return None;
                                }
                            }
                            _ => match expected {
                                Some(Ty::Vec(t)) => (**t).clone(),
                                _ => {
                                    self.err(ec.span(), "E-RS-VEC", "Vec::new needs element type");
                                    return None;
                                }
                            },
                        };
                        return Some(Expr::VecLit {
                            elem_ty,
                            elems: Vec::new(),
                        });
                    }
                    if ep.path.segments.len() == 1 {
                        let func = ep.path.segments[0].ident.to_string();
                        let mut args = Vec::new();
                        for a in &ec.args {
                            args.push(self.parse_expr(a, None)?);
                        }
                        return Some(Expr::Call { func, args });
                    }
                }
                self.err(ec.span(), "E-RS-CALL", "unsupported call target");
                None
            }
            syn::Expr::MethodCall(mc) => {
                let recv = self.parse_expr(&mc.receiver, None)?;
                let mname = mc.method.to_string();
                match mname.as_str() {
                    "clone" => Some(Expr::Clone(Box::new(recv))),
                    "len" => Some(Expr::MethodCall {
                        receiver: Box::new(recv),
                        method: BuiltinMethod::Len,
                        args: Vec::new(),
                    }),
                    "push" => {
                        let mut args = Vec::new();
                        for a in &mc.args {
                            args.push(self.parse_expr(a, None)?);
                        }
                        Some(Expr::MethodCall {
                            receiver: Box::new(recv),
                            method: BuiltinMethod::Push,
                            args,
                        })
                    }
                    "pop" => Some(Expr::MethodCall {
                        receiver: Box::new(recv),
                        method: BuiltinMethod::Pop,
                        args: Vec::new(),
                    }),
                    _ => {
                        self.err(
                            mc.span(),
                            "E-RS-METHOD",
                            format!("unsupported method `{mname}`"),
                        );
                        None
                    }
                }
            }
            syn::Expr::Struct(es) => {
                let name = es.path.segments.last()?.ident.to_string();
                let mut fields = Vec::new();
                for f in &es.fields {
                    let fname = match &f.member {
                        syn::Member::Named(id) => id.to_string(),
                        _ => return None,
                    };
                    let fty = self
                        .structs
                        .get(&name)
                        .and_then(|s| s.fields.iter().find(|(n, _)| n == &fname))
                        .map(|(_, t)| t.clone());
                    let val = self.parse_expr(&f.expr, fty.as_ref())?;
                    fields.push((fname, val));
                }
                Some(Expr::StructLit { name, fields })
            }
            syn::Expr::Array(ea) => {
                let elem_ty = match expected {
                    Some(Ty::Array(et, _)) => (**et).clone(),
                    _ => Ty::I32,
                };
                let mut elems = Vec::new();
                for e in &ea.elems {
                    elems.push(self.parse_expr(e, Some(&elem_ty))?);
                }
                let final_ty = elems.first().and_then(infer_lit_ty).unwrap_or(elem_ty);
                Some(Expr::ArrayLit {
                    elem_ty: final_ty,
                    elems,
                })
            }
            syn::Expr::Macro(em) if em.mac.path.is_ident("vec") => {
                let elem_ty = match expected {
                    Some(Ty::Vec(et)) => (**et).clone(),
                    _ => Ty::I32,
                };
                let parsed: syn::punctuated::Punctuated<syn::Expr, syn::Token![,]> = em
                    .mac
                    .parse_body_with(syn::punctuated::Punctuated::parse_terminated)
                    .ok()?;
                let mut elems = Vec::new();
                for e in &parsed {
                    elems.push(self.parse_expr(e, Some(&elem_ty))?);
                }
                let final_ty = elems.first().and_then(infer_lit_ty).unwrap_or(elem_ty);
                Some(Expr::VecLit {
                    elem_ty: final_ty,
                    elems,
                })
            }
            syn::Expr::Unsafe(u) => {
                self.err(u.span(), "E-RS-UNSAFE", "unsafe expression is forbidden");
                None
            }
            other => {
                self.err(other.span(), "E-RS-EXPR", "unsupported Rust expression");
                None
            }
        }
    }
}

fn infer_lit_ty(expr: &Expr) -> Option<Ty> {
    match expr {
        Expr::IntLit(_, t) => Some(t.clone()),
        Expr::Cast { ty, .. } => Some(ty.clone()),
        Expr::MethodCall {
            method: BuiltinMethod::Len,
            ..
        } => Some(Ty::USize),
        _ => None,
    }
}
