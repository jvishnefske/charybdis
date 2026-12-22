//! Shared statement and expression printer for the two source images of
//! [`crate::slice_ir::Program`] (canonical C++17 and safe Rust). The tree walk
//! and everything both languages spell alike live here; each language supplies
//! the rest through [`Dialect`].

use crate::slice_ir::{BinOp, BuiltinMethod, Expr, Stmt, Ty, UnOp};
use std::fmt::Write;

/// Spellings of the primitive types in one language.
pub(crate) struct PrimNames {
    pub i32: &'static str,
    pub i64: &'static str,
    pub u32: &'static str,
    pub u64: &'static str,
    pub usize: &'static str,
    pub bool: &'static str,
    pub void: &'static str,
}

/// The language-specific parts of printing a [`crate::slice_ir::Program`].
pub(crate) trait Dialect {
    /// One level of indentation.
    const INDENT: &'static str;
    /// Primitive type names.
    const PRIMS: PrimNames;

    /// Fixed-size array type with element type `elem` (already printed).
    fn array_ty(elem: &str, len: usize) -> String;
    /// Growable vector type with element type `elem` (already printed).
    fn vec_ty(elem: &str) -> String;
    /// Reference type to `inner` (already printed).
    fn ref_ty(inner: &str, is_mut: bool) -> String;

    /// Local variable declaration, without indentation or newline.
    fn let_stmt(name: &str, ty: &Ty, is_mut: bool, init: &str) -> String;
    /// Opening line of an `if`/`while` with condition `cond`, up to `{`.
    fn cond_head(keyword: &str, cond: &str) -> String;
    /// Opening line of a counted `for` loop, up to `{`.
    fn for_head(var: &str, ty: &Ty, start: &str, end: &str) -> String;
    /// Statement that prints `arg` followed by a newline.
    fn print_stmt(arg: &str) -> String;

    /// Integer literal `value` of type `ty`.
    fn int_lit(value: i64, ty: &Ty) -> String;
    /// Explicit dereference of `inner`.
    fn deref(inner: String) -> String;
    /// Explicit borrow of `inner`.
    fn borrow(inner: String, is_mut: bool) -> String;
    /// Explicit copy of the non-`Copy` value `inner`.
    fn clone_of(inner: String) -> String;
    /// Numeric conversion of `value` to the (printed) type `ty`.
    fn cast(value: String, ty: String) -> String;
    /// Built-in container method call.
    fn method_call(receiver: String, method: BuiltinMethod, args: &[String]) -> String;
    /// Struct literal with `(field, value)` pairs.
    fn struct_lit(name: &str, fields: &[(String, String)]) -> String;
    /// Fixed-size array literal.
    fn array_lit(elem_ty: &Ty, elems: &[String]) -> String;
    /// Vector literal.
    fn vec_lit(elem_ty: &Ty, elems: &[String]) -> String;
}

/// Prints `ty` in dialect `D`.
pub(crate) fn ty<D: Dialect>(ty: &Ty) -> String {
    let names = &D::PRIMS;
    match ty {
        Ty::I32 => names.i32.into(),
        Ty::I64 => names.i64.into(),
        Ty::U32 => names.u32.into(),
        Ty::U64 => names.u64.into(),
        Ty::USize => names.usize.into(),
        Ty::Bool => names.bool.into(),
        Ty::Void => names.void.into(),
        Ty::Struct(name) => name.clone(),
        Ty::Array(elem, n) => D::array_ty(&self::ty::<D>(elem), *n),
        Ty::Vec(elem) => D::vec_ty(&self::ty::<D>(elem)),
        Ty::Ref { inner, is_mut } => D::ref_ty(&self::ty::<D>(inner), *is_mut),
    }
}

/// Prints the statements of a function body at indentation level 1.
pub(crate) fn body<D: Dialect>(out: &mut String, stmts: &[Stmt]) {
    for s in stmts {
        stmt::<D>(out, s, 1);
    }
}

fn indent<D: Dialect>(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str(D::INDENT);
    }
}

fn line(out: &mut String, text: &str) {
    out.push_str(text);
    out.push('\n');
}

/// Prints the statements of a nested block one level deeper than `level`,
/// then indents for the closing brace at `level`.
fn nested<D: Dialect>(out: &mut String, stmts: &[Stmt], level: usize) {
    for s in stmts {
        stmt::<D>(out, s, level + 1);
    }
    indent::<D>(out, level);
}

fn stmt<D: Dialect>(out: &mut String, stmt: &Stmt, level: usize) {
    indent::<D>(out, level);
    match stmt {
        Stmt::Let {
            name,
            ty,
            is_mut,
            init,
        } => line(out, &D::let_stmt(name, ty, *is_mut, &expr::<D>(init))),
        Stmt::Assign { target, value } => {
            let _ = writeln!(out, "{} = {};", expr::<D>(target), expr::<D>(value));
        }
        Stmt::If {
            cond,
            then_body,
            else_body,
        } => {
            line(out, &D::cond_head("if", &expr::<D>(cond)));
            nested::<D>(out, then_body, level);
            if !else_body.is_empty() {
                out.push_str("} else {\n");
                nested::<D>(out, else_body, level);
            }
            out.push_str("}\n");
        }
        Stmt::While { cond, body } => {
            line(out, &D::cond_head("while", &expr::<D>(cond)));
            nested::<D>(out, body, level);
            out.push_str("}\n");
        }
        Stmt::ForRange {
            var,
            ty,
            start,
            end,
            body,
        } => {
            line(
                out,
                &D::for_head(var, ty, &expr::<D>(start), &expr::<D>(end)),
            );
            nested::<D>(out, body, level);
            out.push_str("}\n");
        }
        Stmt::Print(e) => line(out, &D::print_stmt(&expr::<D>(e))),
        Stmt::Return(Some(e)) => {
            let _ = writeln!(out, "return {};", expr::<D>(e));
        }
        Stmt::Return(None) => out.push_str("return;\n"),
        Stmt::ExprStmt(e) => {
            let _ = writeln!(out, "{};", expr::<D>(e));
        }
    }
}

/// Operator symbol of `op`; C++ and Rust spell all of them alike.
fn binop(op: BinOp) -> &'static str {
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

fn unop(op: UnOp) -> &'static str {
    match op {
        UnOp::Neg => "-",
        UnOp::Not => "!",
    }
}

fn exprs<D: Dialect>(items: &[Expr]) -> Vec<String> {
    items.iter().map(expr::<D>).collect()
}

fn expr<D: Dialect>(e: &Expr) -> String {
    match e {
        Expr::IntLit(v, ty) => D::int_lit(*v, ty),
        Expr::BoolLit(b) => b.to_string(),
        Expr::Var(name) => name.clone(),
        Expr::Deref(inner) => D::deref(expr::<D>(inner)),
        Expr::Borrow {
            expr: inner,
            is_mut,
        } => D::borrow(expr::<D>(inner), *is_mut),
        Expr::Clone(inner) => D::clone_of(expr::<D>(inner)),
        Expr::Binary { op, lhs, rhs } => {
            format!("({} {} {})", expr::<D>(lhs), binop(*op), expr::<D>(rhs))
        }
        Expr::Unary { op, expr: inner } => format!("({}{})", unop(*op), expr::<D>(inner)),
        Expr::Cast { expr: inner, ty } => D::cast(expr::<D>(inner), self::ty::<D>(ty)),
        Expr::Field { base, field } => format!("{}.{field}", expr::<D>(base)),
        Expr::Index { base, index } => format!("{}[{}]", expr::<D>(base), expr::<D>(index)),
        Expr::Call { func, args } => format!("{func}({})", exprs::<D>(args).join(", ")),
        Expr::MethodCall {
            receiver,
            method,
            args,
        } => D::method_call(expr::<D>(receiver), *method, &exprs::<D>(args)),
        Expr::StructLit { name, fields } => {
            let rendered: Vec<(String, String)> = fields
                .iter()
                .map(|(f, v)| (f.clone(), expr::<D>(v)))
                .collect();
            D::struct_lit(name, &rendered)
        }
        Expr::ArrayLit { elem_ty, elems } => D::array_lit(elem_ty, &exprs::<D>(elems)),
        Expr::VecLit { elem_ty, elems } => D::vec_lit(elem_ty, &exprs::<D>(elems)),
    }
}
