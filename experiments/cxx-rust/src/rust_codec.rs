//! Q3 Rust codec: prints [`crate::slice_ir::Program`] as safe Rust and parses
//! safe Rust back to [`crate::slice_ir::Program`] using `syn`.

use crate::printer::{self, Dialect, PrimNames};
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

/// Prints `ty` as a Rust type.
pub fn print_ty(ty: &Ty) -> String {
    printer::ty::<Rust>(ty)
}

/// Safe-Rust spelling of the slice, for the shared [`printer`].
struct Rust;

impl Dialect for Rust {
    const INDENT: &'static str = "    ";
    const PRIMS: PrimNames = PrimNames {
        i32: "i32",
        i64: "i64",
        u32: "u32",
        u64: "u64",
        usize: "usize",
        bool: "bool",
        void: "()",
    };

    fn array_ty(elem: &str, len: usize) -> String {
        format!("[{elem}; {len}]")
    }

    fn vec_ty(elem: &str) -> String {
        format!("Vec<{elem}>")
    }

    fn ref_ty(inner: &str, is_mut: bool) -> String {
        Self::borrow(inner.to_string(), is_mut)
    }

    fn let_stmt(name: &str, ty: &Ty, is_mut: bool, init: &str) -> String {
        let mut_kw = if is_mut { "mut " } else { "" };
        format!("let {mut_kw}{name}: {} = {init};", print_ty(ty))
    }

    fn cond_head(keyword: &str, cond: &str) -> String {
        format!("{keyword} {cond} {{")
    }

    /// The loop variable's type is carried by the bounds' literal suffixes.
    fn for_head(var: &str, _ty: &Ty, start: &str, end: &str) -> String {
        format!("for {var} in {start}..{end} {{")
    }

    fn print_stmt(arg: &str) -> String {
        format!("println!(\"{{}}\", {arg});")
    }

    /// Integer literals carry their type as a suffix.
    fn int_lit(value: i64, ty: &Ty) -> String {
        if ty.is_int() {
            format!("{value}{}", print_ty(ty))
        } else {
            value.to_string()
        }
    }

    fn deref(inner: String) -> String {
        format!("(*{inner})")
    }

    fn borrow(inner: String, is_mut: bool) -> String {
        if is_mut {
            format!("&mut {inner}")
        } else {
            format!("&{inner}")
        }
    }

    fn clone_of(inner: String) -> String {
        format!("{inner}.clone()")
    }

    fn cast(value: String, ty: String) -> String {
        format!("({value} as {ty})")
    }

    fn method_call(receiver: String, method: BuiltinMethod, args: &[String]) -> String {
        match method {
            BuiltinMethod::Len => format!("{receiver}.len()"),
            BuiltinMethod::Push => format!("{receiver}.push({})", args.join(", ")),
            BuiltinMethod::Pop => format!("{receiver}.pop()"),
        }
    }

    fn struct_lit(name: &str, fields: &[(String, String)]) -> String {
        let rendered: Vec<String> = fields.iter().map(|(f, v)| format!("{f}: {v}")).collect();
        format!("{name} {{ {} }}", rendered.join(", "))
    }

    /// The element type is inferred from the elements' literal suffixes.
    fn array_lit(_elem_ty: &Ty, elems: &[String]) -> String {
        format!("[{}]", elems.join(", "))
    }

    fn vec_lit(elem_ty: &Ty, elems: &[String]) -> String {
        if elems.is_empty() {
            format!("Vec::<{}>::new()", print_ty(elem_ty))
        } else {
            format!("vec![{}]", elems.join(", "))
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
    printer::body::<Rust>(out, &f.body);
    out.push_str("}\n");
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
            syn::Expr::Lit(el) => self.parse_lit(el, expected),
            syn::Expr::Path(ep) => self.parse_path(ep),
            syn::Expr::Reference(er) => {
                let inner = self.parse_expr(&er.expr, None)?;
                Some(Expr::Borrow {
                    expr: Box::new(inner),
                    is_mut: er.mutability.is_some(),
                })
            }
            syn::Expr::Unary(eu) => self.parse_unary(eu, expected),
            syn::Expr::Binary(eb) => self.parse_binary(eb),
            syn::Expr::Cast(ec) => {
                let ty = self.parse_ty(&ec.ty)?;
                let inner = self.parse_expr(&ec.expr, None)?;
                Some(Expr::Cast {
                    expr: Box::new(inner),
                    ty,
                })
            }
            syn::Expr::Field(ef) => self.parse_field(ef),
            syn::Expr::Index(ei) => {
                let base = self.parse_expr(&ei.expr, None)?;
                let index = self.parse_expr(&ei.index, Some(&Ty::USize))?;
                Some(Expr::Index {
                    base: Box::new(base),
                    index: Box::new(index),
                })
            }
            syn::Expr::Call(ec) => self.parse_call(ec, expected),
            syn::Expr::MethodCall(mc) => self.parse_method_call(mc),
            syn::Expr::Struct(es) => self.parse_struct_lit(es),
            syn::Expr::Array(ea) => {
                let elem_ty = match expected {
                    Some(Ty::Array(et, _)) => (**et).clone(),
                    _ => Ty::I32,
                };
                let (elem_ty, elems) = self.parse_seq_lit(&ea.elems, elem_ty)?;
                Some(Expr::ArrayLit { elem_ty, elems })
            }
            syn::Expr::Macro(em) if em.mac.path.is_ident("vec") => {
                self.parse_vec_macro(em, expected)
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

    /// Integer and boolean literals; an unsuffixed integer takes the expected type.
    fn parse_lit(&mut self, el: &syn::ExprLit, expected: Option<&Ty>) -> Option<Expr> {
        match &el.lit {
            syn::Lit::Int(li) => {
                let ty = match li.suffix() {
                    "" => expected.cloned().unwrap_or(Ty::I32),
                    suffix => match int_suffix_ty(suffix) {
                        Some(ty) => ty,
                        None => {
                            self.err(
                                li.span(),
                                "E-RS-LIT",
                                format!("unsupported integer suffix `{suffix}`"),
                            );
                            return None;
                        }
                    },
                };
                let val = li.base10_parse::<i64>().ok()?;
                Some(Expr::IntLit(val, ty))
            }
            syn::Lit::Bool(lb) => Some(Expr::BoolLit(lb.value)),
            _ => {
                self.err(el.span(), "E-RS-LIT", "unsupported literal");
                None
            }
        }
    }

    fn parse_path(&mut self, ep: &syn::ExprPath) -> Option<Expr> {
        if ep.path.segments.len() == 1 {
            Some(Expr::Var(ep.path.segments[0].ident.to_string()))
        } else {
            self.err(ep.span(), "E-RS-PATH", "unsupported qualified path");
            None
        }
    }

    fn parse_unary(&mut self, eu: &syn::ExprUnary, expected: Option<&Ty>) -> Option<Expr> {
        let op = match eu.op {
            syn::UnOp::Deref(_) => {
                let inner = self.parse_expr(&eu.expr, None)?;
                return Some(Expr::Deref(Box::new(inner)));
            }
            syn::UnOp::Neg(_) => UnOp::Neg,
            syn::UnOp::Not(_) => UnOp::Not,
            _ => {
                self.err(eu.span(), "E-RS-UNOP", "unsupported unary operator");
                return None;
            }
        };
        let inner = self.parse_expr(&eu.expr, expected)?;
        Some(Expr::Unary {
            op,
            expr: Box::new(inner),
        })
    }

    fn parse_binary(&mut self, eb: &syn::ExprBinary) -> Option<Expr> {
        let Some(op) = binop_from_syn(&eb.op) else {
            self.err(eb.span(), "E-RS-BINOP", "unsupported binary operator");
            return None;
        };
        let lhs = self.parse_expr(&eb.left, None)?;
        let rhs = self.parse_expr(&eb.right, None)?;
        Some(Expr::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        })
    }

    fn parse_field(&mut self, ef: &syn::ExprField) -> Option<Expr> {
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

    /// Parses each of `args` with no expected type.
    fn parse_args<'e>(
        &mut self,
        args: impl IntoIterator<Item = &'e syn::Expr>,
    ) -> Option<Vec<Expr>> {
        args.into_iter().map(|a| self.parse_expr(a, None)).collect()
    }

    /// Free-function calls and `Vec::<T>::new()`.
    fn parse_call(&mut self, ec: &syn::ExprCall, expected: Option<&Ty>) -> Option<Expr> {
        if let syn::Expr::Path(ep) = &*ec.func {
            let segs = &ep.path.segments;
            if segs.len() == 2 && segs[0].ident == "Vec" && segs[1].ident == "new" {
                return self.parse_vec_new(ec, &segs[0].arguments, expected);
            }
            if segs.len() == 1 {
                let func = segs[0].ident.to_string();
                let args = self.parse_args(&ec.args)?;
                return Some(Expr::Call { func, args });
            }
        }
        self.err(ec.span(), "E-RS-CALL", "unsupported call target");
        None
    }

    /// `Vec::<T>::new()`, or `Vec::new()` where the expected type names `T`.
    fn parse_vec_new(
        &mut self,
        ec: &syn::ExprCall,
        vec_args: &syn::PathArguments,
        expected: Option<&Ty>,
    ) -> Option<Expr> {
        let elem_ty = match vec_args {
            syn::PathArguments::AngleBracketed(ab) => match ab.args.first() {
                Some(syn::GenericArgument::Type(t)) => self.parse_ty(t)?,
                _ => return None,
            },
            _ => match expected {
                Some(Ty::Vec(t)) => (**t).clone(),
                _ => {
                    self.err(ec.span(), "E-RS-VEC", "Vec::new needs element type");
                    return None;
                }
            },
        };
        Some(Expr::VecLit {
            elem_ty,
            elems: Vec::new(),
        })
    }

    fn parse_method_call(&mut self, mc: &syn::ExprMethodCall) -> Option<Expr> {
        let recv = self.parse_expr(&mc.receiver, None)?;
        let mname = mc.method.to_string();
        let (method, args) = match mname.as_str() {
            "clone" => return Some(Expr::Clone(Box::new(recv))),
            "len" => (BuiltinMethod::Len, Vec::new()),
            "push" => (BuiltinMethod::Push, self.parse_args(&mc.args)?),
            "pop" => (BuiltinMethod::Pop, Vec::new()),
            _ => {
                self.err(
                    mc.span(),
                    "E-RS-METHOD",
                    format!("unsupported method `{mname}`"),
                );
                return None;
            }
        };
        Some(Expr::MethodCall {
            receiver: Box::new(recv),
            method,
            args,
        })
    }

    /// Struct literal; each field value takes the declared field type.
    fn parse_struct_lit(&mut self, es: &syn::ExprStruct) -> Option<Expr> {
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

    /// `vec![...]`; elements take the expected element type.
    fn parse_vec_macro(&mut self, em: &syn::ExprMacro, expected: Option<&Ty>) -> Option<Expr> {
        let elem_ty = match expected {
            Some(Ty::Vec(et)) => (**et).clone(),
            _ => Ty::I32,
        };
        let parsed: syn::punctuated::Punctuated<syn::Expr, syn::Token![,]> = em
            .mac
            .parse_body_with(syn::punctuated::Punctuated::parse_terminated)
            .ok()?;
        let (elem_ty, elems) = self.parse_seq_lit(&parsed, elem_ty)?;
        Some(Expr::VecLit { elem_ty, elems })
    }

    /// Elements of an array or vector literal, each expecting `elem_ty`; the
    /// literal's element type is then taken from the first element when it
    /// states one.
    fn parse_seq_lit<'e>(
        &mut self,
        items: impl IntoIterator<Item = &'e syn::Expr>,
        elem_ty: Ty,
    ) -> Option<(Ty, Vec<Expr>)> {
        let mut elems = Vec::new();
        for e in items {
            elems.push(self.parse_expr(e, Some(&elem_ty))?);
        }
        let final_ty = elems.first().and_then(infer_lit_ty).unwrap_or(elem_ty);
        Some((final_ty, elems))
    }
}

/// Type named by a Rust integer-literal suffix.
fn int_suffix_ty(suffix: &str) -> Option<Ty> {
    match suffix {
        "i32" => Some(Ty::I32),
        "i64" => Some(Ty::I64),
        "u32" => Some(Ty::U32),
        "u64" => Some(Ty::U64),
        "usize" => Some(Ty::USize),
        _ => None,
    }
}

fn binop_from_syn(op: &syn::BinOp) -> Option<BinOp> {
    Some(match op {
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
        _ => return None,
    })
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
