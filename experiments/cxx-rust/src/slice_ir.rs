//! Pivot IR for the Q2/Q3 vertical-slice bijection experiments.
//!
//! Covers: plain structs, free functions, `const T&` / `T&` reference parameters,
//! `while` and range `for` loops, `std::vector<T>` / `std::array<T, N>` indexing,
//! checked integer arithmetic, casts, conditionals, and printing.
//!
//! Equality (`PartialEq, Eq`) compares canonical normal form directly (no spans,
//! canonical item ordering, derived local mutability, explicit borrows/derefs/clones).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// A located diagnostic finding: `file:line:col: [RULE] message`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diag {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub rule: String,
    pub message: String,
}

impl Diag {
    pub fn new(
        file: impl Into<String>,
        line: u32,
        col: u32,
        rule: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.into(),
            line,
            col,
            rule: rule.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}: [{}] {}",
            self.file, self.line, self.col, self.rule, self.message
        )
    }
}

/// Subset types in the vertical slice.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    I32,
    I64,
    U32,
    U64,
    USize,
    Bool,
    Void,
    Struct(String),
    Array(Box<Ty>, usize),
    Vec(Box<Ty>),
    Ref { inner: Box<Ty>, is_mut: bool },
}

impl Ty {
    /// True if values of this type are `Copy` in Rust (no `.clone()` needed).
    pub fn is_copy(&self, structs: &BTreeMap<String, StructDef>) -> bool {
        match self {
            Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::USize | Ty::Bool | Ty::Void => true,
            Ty::Vec(_) => false,
            Ty::Array(elem, _) => elem.is_copy(structs),
            Ty::Ref { is_mut, .. } => !is_mut,
            Ty::Struct(name) => structs
                .get(name)
                .is_some_and(|s| s.fields.iter().all(|(_, ft)| ft.is_copy(structs))),
        }
    }

    pub fn is_int(&self) -> bool {
        matches!(self, Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::USize)
    }

    pub fn is_ref(&self) -> bool {
        matches!(self, Ty::Ref { .. })
    }

    pub fn deref_ty(&self) -> &Ty {
        match self {
            Ty::Ref { inner, .. } => inner,
            other => other,
        }
    }
}

/// Binary operators in the vertical slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

/// Unary operators in the vertical slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

/// Built-in container methods in the vertical slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinMethod {
    Len,
    Push,
    Pop,
}

/// Expressions in the pivot IR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    IntLit(i64, Ty),
    BoolLit(bool),
    Var(String),
    Deref(Box<Expr>),
    Borrow {
        expr: Box<Expr>,
        is_mut: bool,
    },
    Clone(Box<Expr>),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Cast {
        expr: Box<Expr>,
        ty: Ty,
    },
    Field {
        base: Box<Expr>,
        field: String,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Call {
        func: String,
        args: Vec<Expr>,
    },
    MethodCall {
        receiver: Box<Expr>,
        method: BuiltinMethod,
        args: Vec<Expr>,
    },
    StructLit {
        name: String,
        fields: Vec<(String, Expr)>,
    },
    ArrayLit {
        elem_ty: Ty,
        elems: Vec<Expr>,
    },
    VecLit {
        elem_ty: Ty,
        elems: Vec<Expr>,
    },
}

/// Statements in the pivot IR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stmt {
    Let {
        name: String,
        ty: Ty,
        is_mut: bool,
        init: Expr,
    },
    Assign {
        target: Expr,
        value: Expr,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    ForRange {
        var: String,
        ty: Ty,
        start: Expr,
        end: Expr,
        body: Vec<Stmt>,
    },
    Print(Expr),
    Return(Option<Expr>),
    ExprStmt(Expr),
}

/// A plain aggregate struct definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructDef {
    pub name: String,
    pub fields: Vec<(String, Ty)>,
}

/// A function parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub ty: Ty,
    pub is_mut: bool,
}

/// A free function definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuncDef {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: Ty,
    pub body: Vec<Stmt>,
}

/// A complete vertical-slice program in pivot IR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub structs: Vec<StructDef>,
    pub funcs: Vec<FuncDef>,
}

impl Program {
    /// Converts the program into canonical normal form:
    /// - structs sorted by name;
    /// - non-`main` functions sorted by name, followed by `main`;
    /// - `is_mut` on locals and by-value params derived solely from actual mutation;
    /// - struct literal fields ordered to match the struct definition.
    pub fn normalize(&mut self) {
        self.structs.sort_by(|a, b| a.name.cmp(&b.name));
        let struct_map: BTreeMap<String, StructDef> = self
            .structs
            .iter()
            .map(|s| (s.name.clone(), s.clone()))
            .collect();

        self.funcs.sort_by(|a, b| {
            let a_main = a.name == "main";
            let b_main = b.name == "main";
            a_main.cmp(&b_main).then_with(|| a.name.cmp(&b.name))
        });

        for func in &mut self.funcs {
            let mut mutated = BTreeSet::new();
            collect_mutated_stmts(&func.body, &mut mutated);
            for p in &mut func.params {
                p.is_mut = !p.ty.is_ref() && mutated.contains(&p.name);
            }
            normalize_stmts(&mut func.body, &mutated, &struct_map);
        }
    }

    pub fn struct_map(&self) -> BTreeMap<String, StructDef> {
        self.structs
            .iter()
            .map(|s| (s.name.clone(), s.clone()))
            .collect()
    }
}

fn root_var(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Var(name) => Some(name.as_str()),
        Expr::Deref(inner) | Expr::Field { base: inner, .. } | Expr::Index { base: inner, .. } => {
            root_var(inner)
        }
        _ => None,
    }
}

fn collect_mutated_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Borrow { expr, is_mut } => {
            if *is_mut {
                if let Some(v) = root_var(expr) {
                    out.insert(v.to_string());
                }
            }
            collect_mutated_expr(expr, out);
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
        } => {
            if matches!(method, BuiltinMethod::Push | BuiltinMethod::Pop) {
                if let Some(v) = root_var(receiver) {
                    out.insert(v.to_string());
                }
            }
            collect_mutated_expr(receiver, out);
            for a in args {
                collect_mutated_expr(a, out);
            }
        }
        Expr::Deref(e)
        | Expr::Clone(e)
        | Expr::Unary { expr: e, .. }
        | Expr::Cast { expr: e, .. }
        | Expr::Field { base: e, .. } => collect_mutated_expr(e, out),
        Expr::Binary { lhs, rhs, .. } => {
            collect_mutated_expr(lhs, out);
            collect_mutated_expr(rhs, out);
        }
        Expr::Index { base, index } => {
            collect_mutated_expr(base, out);
            collect_mutated_expr(index, out);
        }
        Expr::Call { args, .. }
        | Expr::ArrayLit { elems: args, .. }
        | Expr::VecLit { elems: args, .. } => {
            for a in args {
                collect_mutated_expr(a, out);
            }
        }
        Expr::StructLit { fields, .. } => {
            for (_, e) in fields {
                collect_mutated_expr(e, out);
            }
        }
        Expr::IntLit(_, _) | Expr::BoolLit(_) | Expr::Var(_) => {}
    }
}

fn collect_mutated_stmts(stmts: &[Stmt], out: &mut BTreeSet<String>) {
    for stmt in stmts {
        match stmt {
            Stmt::Let { init, .. } | Stmt::Print(init) | Stmt::ExprStmt(init) => {
                collect_mutated_expr(init, out);
            }
            Stmt::Assign { target, value } => {
                if let Some(v) = root_var(target) {
                    out.insert(v.to_string());
                }
                collect_mutated_expr(target, out);
                collect_mutated_expr(value, out);
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                collect_mutated_expr(cond, out);
                collect_mutated_stmts(then_body, out);
                collect_mutated_stmts(else_body, out);
            }
            Stmt::While { cond, body } => {
                collect_mutated_expr(cond, out);
                collect_mutated_stmts(body, out);
            }
            Stmt::ForRange {
                start, end, body, ..
            } => {
                collect_mutated_expr(start, out);
                collect_mutated_expr(end, out);
                collect_mutated_stmts(body, out);
            }
            Stmt::Return(Some(e)) => collect_mutated_expr(e, out),
            Stmt::Return(None) => {}
        }
    }
}

fn normalize_expr(expr: &mut Expr, structs: &BTreeMap<String, StructDef>) {
    match expr {
        Expr::Deref(e)
        | Expr::Borrow { expr: e, .. }
        | Expr::Clone(e)
        | Expr::Unary { expr: e, .. }
        | Expr::Cast { expr: e, .. }
        | Expr::Field { base: e, .. } => normalize_expr(e, structs),
        Expr::Binary { lhs, rhs, .. } => {
            normalize_expr(lhs, structs);
            normalize_expr(rhs, structs);
        }
        Expr::Index { base, index } => {
            normalize_expr(base, structs);
            normalize_expr(index, structs);
        }
        Expr::Call { args, .. }
        | Expr::ArrayLit { elems: args, .. }
        | Expr::VecLit { elems: args, .. } => {
            for a in args {
                normalize_expr(a, structs);
            }
        }
        Expr::MethodCall { receiver, args, .. } => {
            normalize_expr(receiver, structs);
            for a in args {
                normalize_expr(a, structs);
            }
        }
        Expr::StructLit { name, fields } => {
            for (_, e) in fields.iter_mut() {
                normalize_expr(e, structs);
            }
            if let Some(def) = structs.get(name) {
                let order: BTreeMap<&str, usize> = def
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(i, (f, _))| (f.as_str(), i))
                    .collect();
                fields.sort_by_key(|(f, _)| order.get(f.as_str()).copied().unwrap_or(usize::MAX));
            }
        }
        Expr::IntLit(_, _) | Expr::BoolLit(_) | Expr::Var(_) => {}
    }
}

fn normalize_stmts(
    stmts: &mut [Stmt],
    mutated: &BTreeSet<String>,
    structs: &BTreeMap<String, StructDef>,
) {
    for stmt in stmts {
        match stmt {
            Stmt::Let {
                name, is_mut, init, ..
            } => {
                *is_mut = mutated.contains(name);
                normalize_expr(init, structs);
            }
            Stmt::Assign { target, value } => {
                normalize_expr(target, structs);
                normalize_expr(value, structs);
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                normalize_expr(cond, structs);
                normalize_stmts(then_body, mutated, structs);
                normalize_stmts(else_body, mutated, structs);
            }
            Stmt::While { cond, body } => {
                normalize_expr(cond, structs);
                normalize_stmts(body, mutated, structs);
            }
            Stmt::ForRange {
                start, end, body, ..
            } => {
                normalize_expr(start, structs);
                normalize_expr(end, structs);
                normalize_stmts(body, mutated, structs);
            }
            Stmt::Print(e) | Stmt::ExprStmt(e) => normalize_expr(e, structs),
            Stmt::Return(Some(e)) => normalize_expr(e, structs),
            Stmt::Return(None) => {}
        }
    }
}
