//! Canonical C++17 printer for [`crate::slice_ir::Program`].

use crate::slice_ir::{BinOp, BuiltinMethod, Expr, FuncDef, Program, Stmt, StructDef, Ty, UnOp};
use std::fmt::Write;

/// Prints `prog` in canonical C++17 vertical-slice form.
pub fn print_cxx(prog: &Program) -> String {
    let mut norm = prog.clone();
    norm.normalize();
    let mut out = String::new();
    out.push_str("#include \"slice_rt.hpp\"\n");

    for s in &norm.structs {
        out.push('\n');
        print_struct(&mut out, s);
    }

    // Forward declarations for non-main functions so call order never matters.
    let non_main: Vec<&FuncDef> = norm.funcs.iter().filter(|f| f.name != "main").collect();
    if !non_main.is_empty() {
        out.push('\n');
        for f in &non_main {
            print_sig(&mut out, f);
            out.push_str(";\n");
        }
    }

    for f in &norm.funcs {
        out.push('\n');
        print_func(&mut out, f);
    }
    out
}

pub fn print_ty(ty: &Ty) -> String {
    match ty {
        Ty::I32 => "std::int32_t".into(),
        Ty::I64 => "std::int64_t".into(),
        Ty::U32 => "std::uint32_t".into(),
        Ty::U64 => "std::uint64_t".into(),
        Ty::USize => "std::size_t".into(),
        Ty::Bool => "bool".into(),
        Ty::Void => "void".into(),
        Ty::Struct(name) => name.clone(),
        Ty::Array(elem, n) => format!("std::array<{}, {n}>", print_ty(elem)),
        Ty::Vec(elem) => format!("std::vector<{}>", print_ty(elem)),
        Ty::Ref { inner, is_mut } => {
            if *is_mut {
                format!("{}&", print_ty(inner))
            } else {
                format!("const {}&", print_ty(inner))
            }
        }
    }
}

fn print_struct(out: &mut String, s: &StructDef) {
    let _ = writeln!(out, "struct {} {{", s.name);
    for (fname, fty) in &s.fields {
        let _ = writeln!(out, "  {} {fname};", print_ty(fty));
    }
    out.push_str("};\n");
}

fn print_sig(out: &mut String, f: &FuncDef) {
    if f.name == "main" {
        out.push_str("int main()");
        return;
    }
    let _ = write!(out, "{} {}(", print_ty(&f.ret), f.name);
    for (i, p) in f.params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{} {}", print_ty(&p.ty), p.name);
    }
    out.push(')');
}

fn print_func(out: &mut String, f: &FuncDef) {
    print_sig(out, f);
    out.push_str(" {\n");
    for s in &f.body {
        print_stmt(out, s, 1);
    }
    out.push_str("}\n");
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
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
            let qual = if *is_mut { "" } else { "const " };
            let _ = writeln!(out, "{qual}{} {name} = {};", print_ty(ty), print_expr(init));
        }
        Stmt::Assign { target, value } => {
            let _ = writeln!(out, "{} = {};", print_expr(target), print_expr(value));
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
        } => {
            let _ = writeln!(out, "if ({}) {{", print_expr(cond));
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
            let _ = writeln!(out, "while ({}) {{", print_expr(cond));
            for s in body {
                print_stmt(out, s, level + 1);
            }
            indent(out, level);
            out.push_str("}\n");
        }
        Stmt::ForRange {
            var,
            ty,
            start,
            end,
            body,
        } => {
            let _ = writeln!(
                out,
                "for ({} {var} = {}; {var} < {}; ++{var}) {{",
                print_ty(ty),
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
            let _ = writeln!(out, "slice_rt::println({});", print_expr(e));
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
        Expr::IntLit(v, ty) => match ty {
            Ty::I32 => format!("std::int32_t{{{v}}}"),
            Ty::I64 => format!("std::int64_t{{{v}LL}}"),
            Ty::U32 => format!("std::uint32_t{{{v}U}}"),
            Ty::U64 => format!("std::uint64_t{{{v}ULL}}"),
            Ty::USize => format!("std::size_t{{{v}ULL}}"),
            _ => format!("{v}"),
        },
        Expr::BoolLit(b) => if *b { "true" } else { "false" }.into(),
        Expr::Var(name) => name.clone(),
        // C++ references auto-dereference and auto-borrow; copies are implicit.
        Expr::Deref(inner) | Expr::Borrow { expr: inner, .. } | Expr::Clone(inner) => {
            print_expr(inner)
        }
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
        Expr::Cast { expr, ty } => format!("static_cast<{}>({})", print_ty(ty), print_expr(expr)),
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
        } => {
            let m = match method {
                BuiltinMethod::Len => "size",
                BuiltinMethod::Push => "push_back",
                BuiltinMethod::Pop => "pop_back",
            };
            let rendered: Vec<String> = args.iter().map(print_expr).collect();
            format!("{}.{m}({})", print_expr(receiver), rendered.join(", "))
        }
        Expr::StructLit { name, fields } => {
            let rendered: Vec<String> = fields
                .iter()
                .map(|(f, e)| format!(".{f} = {}", print_expr(e)))
                .collect();
            format!("{name}{{{}}}", rendered.join(", "))
        }
        Expr::ArrayLit { elem_ty, elems } => {
            let rendered: Vec<String> = elems.iter().map(print_expr).collect();
            format!(
                "std::array<{}, {}>{{{}}}",
                print_ty(elem_ty),
                elems.len(),
                rendered.join(", ")
            )
        }
        Expr::VecLit { elem_ty, elems } => {
            let rendered: Vec<String> = elems.iter().map(print_expr).collect();
            format!(
                "std::vector<{}>{{{}}}",
                print_ty(elem_ty),
                rendered.join(", ")
            )
        }
    }
}
