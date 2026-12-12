//! Whole-program C abstract syntax: declarations, statements, expressions.
//!
//! The tree mirrors clang's semantic AST after preprocessing: macros are
//! expanded, initializer lists are in semantic (fully elaborated) form and
//! implicit conversions that change a value or a type are explicit
//! [`ExprKind::Cast`] nodes flagged `implicit` (lvalue-to-rvalue and
//! function-to-pointer conversions are dropped by the importer). Each node
//! keeps its source location for diagnostics.

use crate::types::{QType, Type};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// A source position (after macro expansion).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Loc {
    /// File path as clang reported it; empty when unknown.
    pub file: Arc<str>,
    /// 1-based line, 0 when unknown.
    pub line: u32,
    /// 1-based column, 0 when unknown.
    pub col: u32,
}

impl Loc {
    /// A location in `file`.
    pub fn new(file: &str, line: u32, col: u32) -> Self {
        Loc {
            file: Arc::from(file),
            line,
            col,
        }
    }
}

impl fmt::Display for Loc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.file.is_empty() {
            write!(f, "<unknown>")
        } else {
            write!(f, "{}:{}:{}", self.file, self.line, self.col)
        }
    }
}

/// What a name in an expression refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefKind {
    /// Block-scope variable.
    Local,
    /// Function parameter.
    Param,
    /// File-scope variable.
    Global,
    /// Function.
    Func,
    /// Enumeration constant.
    EnumConst,
}

/// Unary operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnOp {
    /// `-e`
    Neg,
    /// `+e`
    Plus,
    /// `~e`
    BitNot,
    /// `!e`
    Not,
    /// `*e`
    Deref,
    /// `&e`
    AddrOf,
    /// `++e`
    PreInc,
    /// `--e`
    PreDec,
    /// `e++`
    PostInc,
    /// `e--`
    PostDec,
}

impl UnOp {
    /// True for the four increment/decrement operators.
    pub fn is_incdec(self) -> bool {
        matches!(
            self,
            UnOp::PreInc | UnOp::PreDec | UnOp::PostInc | UnOp::PostDec
        )
    }
}

/// Binary operators (assignment is a separate node).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
// The variants are the C operators they are named after.
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    Lt,
    Gt,
    Le,
    Ge,
    Eq,
    Ne,
    BitAnd,
    BitXor,
    BitOr,
    LAnd,
    LOr,
    Comma,
}

impl BinOp {
    /// C spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            BinOp::Lt => "<",
            BinOp::Gt => ">",
            BinOp::Le => "<=",
            BinOp::Ge => ">=",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::BitAnd => "&",
            BinOp::BitXor => "^",
            BinOp::BitOr => "|",
            BinOp::LAnd => "&&",
            BinOp::LOr => "||",
            BinOp::Comma => ",",
        }
    }
    /// Parses a C operator spelling (without `=`).
    pub fn parse(s: &str) -> Option<BinOp> {
        Some(match s {
            "+" => BinOp::Add,
            "-" => BinOp::Sub,
            "*" => BinOp::Mul,
            "/" => BinOp::Div,
            "%" => BinOp::Rem,
            "<<" => BinOp::Shl,
            ">>" => BinOp::Shr,
            "<" => BinOp::Lt,
            ">" => BinOp::Gt,
            "<=" => BinOp::Le,
            ">=" => BinOp::Ge,
            "==" => BinOp::Eq,
            "!=" => BinOp::Ne,
            "&" => BinOp::BitAnd,
            "^" => BinOp::BitXor,
            "|" => BinOp::BitOr,
            "&&" => BinOp::LAnd,
            "||" => BinOp::LOr,
            "," => BinOp::Comma,
            _ => return None,
        })
    }
    /// True for `< > <= >= == !=`.
    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge | BinOp::Eq | BinOp::Ne
        )
    }
}

/// Conversion kinds, following clang's cast kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CastKind {
    /// Integer to integer.
    Integral,
    /// Integer to `_Bool`.
    IntToBool,
    /// Integer to floating.
    IntToFloat,
    /// Floating to integer.
    FloatToInt,
    /// Floating to floating.
    Float,
    /// Array to pointer decay.
    ArrayDecay,
    /// Null pointer constant to pointer.
    NullToPtr,
    /// Pointer to pointer reinterpretation.
    PtrBitCast,
    /// Pointer to integer.
    PtrToInt,
    /// Integer to pointer.
    IntToPtr,
    /// Pointer to `_Bool`.
    PtrToBool,
    /// Discarded value `(void)e`.
    ToVoid,
    /// Same type up to qualifiers.
    NoOp,
    /// Anything else (named in diagnostics, always rejected).
    Other,
}

/// An expression with its C type.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    /// Node.
    pub kind: ExprKind,
    /// Type of the expression as clang computed it.
    pub ty: QType,
    /// Source location.
    pub loc: Loc,
}

/// Expression nodes.
#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    /// Integer literal (value as written, type on the node).
    IntLit(u128),
    /// Floating literal, in clang's spelling.
    FloatLit(String),
    /// Character literal.
    CharLit(u32),
    /// String literal bytes, without the terminating NUL.
    StrLit(Vec<u8>),
    /// A reference to a declared name.
    Ref {
        /// Name.
        name: String,
        /// What it refers to.
        kind: RefKind,
    },
    /// Unary operation.
    Unary(UnOp, Box<Expr>),
    /// Binary operation.
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// `lhs = rhs` (`op` is `None`) or `lhs op= rhs`.
    Assign {
        /// Compound operator, if any.
        op: Option<BinOp>,
        /// Assigned lvalue.
        lhs: Box<Expr>,
        /// Value.
        rhs: Box<Expr>,
    },
    /// `c ? t : e`.
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    /// Function call.
    Call(Box<Expr>, Vec<Expr>),
    /// Conversion to the node's type.
    Cast {
        /// Conversion kind.
        kind: CastKind,
        /// True when the source did not spell the conversion.
        implicit: bool,
        /// Operand.
        expr: Box<Expr>,
    },
    /// `base[index]`.
    Index(Box<Expr>, Box<Expr>),
    /// `base.field` or `base->field`.
    Member {
        /// Object or pointer.
        base: Box<Expr>,
        /// Field name.
        field: String,
        /// True for `->`.
        arrow: bool,
    },
    /// `sizeof(type)`.
    SizeofType(QType),
    /// `sizeof expr`.
    SizeofExpr(Box<Expr>),
    /// Braced initializer in semantic form: one entry per field or element.
    InitList(Vec<Expr>),
    /// Initializer of a union: `{ .field = value }`.
    UnionInit(String, Box<Expr>),
    /// `(type){ ... }`.
    CompoundLit(Box<Expr>),
    /// Zero value of the node's type (implicit in a partial initializer).
    ZeroInit,
    /// A construct charybdis does not model; the string names clang's node.
    Unsupported(String),
}

impl Expr {
    /// Builds an expression.
    pub fn new(kind: ExprKind, ty: QType, loc: Loc) -> Self {
        Expr { kind, ty, loc }
    }
    /// Integer literal of type `ty`.
    pub fn int(value: u128, ty: QType, loc: Loc) -> Self {
        Expr::new(ExprKind::IntLit(value), ty, loc)
    }
    /// Skips implicit casts and returns the underlying expression.
    pub fn strip_implicit(&self) -> &Expr {
        match &self.kind {
            ExprKind::Cast {
                implicit: true,
                expr,
                ..
            } => expr.strip_implicit(),
            _ => self,
        }
    }
    /// Calls `f` on every direct child expression.
    pub fn for_each_child<'a>(&'a self, mut f: impl FnMut(&'a Expr)) {
        match &self.kind {
            ExprKind::Unary(_, e)
            | ExprKind::Cast { expr: e, .. }
            | ExprKind::Member { base: e, .. }
            | ExprKind::SizeofExpr(e)
            | ExprKind::CompoundLit(e) => f(e),
            ExprKind::Binary(_, a, b)
            | ExprKind::Assign { lhs: a, rhs: b, .. }
            | ExprKind::Index(a, b) => {
                f(a);
                f(b);
            }
            ExprKind::Cond(a, b, c) => {
                f(a);
                f(b);
                f(c);
            }
            ExprKind::Call(c, args) => {
                f(c);
                args.iter().for_each(f);
            }
            ExprKind::InitList(es) => es.iter().for_each(f),
            ExprKind::UnionInit(_, x) => f(x),
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::StrLit(_)
            | ExprKind::Ref { .. }
            | ExprKind::SizeofType(_)
            | ExprKind::ZeroInit
            | ExprKind::Unsupported(_) => {}
        }
    }
    /// Calls `f` on every direct child expression, mutably.
    pub fn for_each_child_mut(&mut self, mut f: impl FnMut(&mut Expr)) {
        match &mut self.kind {
            ExprKind::Unary(_, e)
            | ExprKind::Cast { expr: e, .. }
            | ExprKind::Member { base: e, .. }
            | ExprKind::SizeofExpr(e)
            | ExprKind::CompoundLit(e) => f(e),
            ExprKind::Binary(_, a, b)
            | ExprKind::Assign { lhs: a, rhs: b, .. }
            | ExprKind::Index(a, b) => {
                f(a);
                f(b);
            }
            ExprKind::Cond(a, b, c) => {
                f(a);
                f(b);
                f(c);
            }
            ExprKind::Call(c, args) => {
                f(c);
                args.iter_mut().for_each(f);
            }
            ExprKind::InitList(es) => es.iter_mut().for_each(f),
            ExprKind::UnionInit(_, x) => f(x),
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::StrLit(_)
            | ExprKind::Ref { .. }
            | ExprKind::SizeofType(_)
            | ExprKind::ZeroInit
            | ExprKind::Unsupported(_) => {}
        }
    }
    /// Pre-order walk over this expression and all sub-expressions.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Expr)) {
        f(self);
        self.for_each_child(|c| c.walk(f));
    }
    /// Post-order mutable walk.
    pub fn walk_mut(&mut self, f: &mut impl FnMut(&mut Expr)) {
        self.for_each_child_mut(|c| c.walk_mut(f));
        f(self);
    }
    /// True when evaluating the expression can change program state:
    /// assignments, increments and calls.
    pub fn has_side_effects(&self) -> bool {
        let mut found = false;
        self.walk(&mut |e| match &e.kind {
            ExprKind::Assign { .. } | ExprKind::Call(..) => found = true,
            ExprKind::Unary(op, _) if op.is_incdec() => found = true,
            _ => {}
        });
        found
    }
}

/// Storage class of a file-scope or block-scope declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Storage {
    /// No specifier.
    None,
    /// `static`.
    Static,
    /// `extern`.
    Extern,
}

/// A variable declaration (local or global).
#[derive(Clone, Debug, PartialEq)]
pub struct VarDecl {
    /// Name.
    pub name: String,
    /// Declared type.
    pub ty: QType,
    /// Initializer.
    pub init: Option<Expr>,
    /// Storage class.
    pub storage: Storage,
    /// Location.
    pub loc: Loc,
}

/// A statement.
#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    /// Node.
    pub kind: StmtKind,
    /// Location.
    pub loc: Loc,
}

/// Statement nodes.
#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    /// `{ ... }`.
    Compound(Vec<Stmt>),
    /// One declaration statement, possibly declaring several variables.
    Decl(Vec<VarDecl>),
    /// Expression statement.
    Expr(Expr),
    /// `if`.
    If {
        /// Condition.
        cond: Expr,
        /// Then branch.
        then: Box<Stmt>,
        /// Else branch.
        els: Option<Box<Stmt>>,
    },
    /// `while`.
    While {
        /// Condition.
        cond: Expr,
        /// Body.
        body: Box<Stmt>,
    },
    /// `do ... while`.
    DoWhile {
        /// Body.
        body: Box<Stmt>,
        /// Condition.
        cond: Expr,
    },
    /// `for`.
    For {
        /// Init statement (declaration or expression).
        init: Option<Box<Stmt>>,
        /// Condition.
        cond: Option<Expr>,
        /// Increment.
        inc: Option<Expr>,
        /// Body.
        body: Box<Stmt>,
    },
    /// `switch`.
    Switch {
        /// Scrutinee.
        cond: Expr,
        /// Body (normally a compound statement of cases).
        body: Box<Stmt>,
    },
    /// `case value: body`.
    Case {
        /// Constant.
        value: Expr,
        /// Labelled statement.
        body: Box<Stmt>,
    },
    /// `default: body`.
    Default(Box<Stmt>),
    /// `break;`
    Break,
    /// `continue;`
    Continue,
    /// `return e;`
    Return(Option<Expr>),
    /// `goto label;`
    Goto(String),
    /// `label: stmt`.
    Label(String, Box<Stmt>),
    /// `;`
    Null,
    /// A construct charybdis does not model; the string names clang's node.
    Unsupported(String),
}

impl Stmt {
    /// Builds a statement.
    pub fn new(kind: StmtKind, loc: Loc) -> Self {
        Stmt { kind, loc }
    }
    /// Calls `f` on every direct child statement.
    pub fn for_each_child<'a>(&'a self, mut f: impl FnMut(&'a Stmt)) {
        match &self.kind {
            StmtKind::Compound(ss) => ss.iter().for_each(f),
            StmtKind::If { then, els, .. } => {
                f(then);
                if let Some(e) = els {
                    f(e);
                }
            }
            StmtKind::For { init, body, .. } => {
                if let Some(i) = init {
                    f(i);
                }
                f(body);
            }
            StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::Switch { body, .. }
            | StmtKind::Case { body, .. }
            | StmtKind::Default(body)
            | StmtKind::Label(_, body) => f(body),
            _ => {}
        }
    }
    /// Calls `f` on every direct child statement, mutably.
    pub fn for_each_child_mut(&mut self, mut f: impl FnMut(&mut Stmt)) {
        match &mut self.kind {
            StmtKind::Compound(ss) => ss.iter_mut().for_each(f),
            StmtKind::If { then, els, .. } => {
                f(then);
                if let Some(e) = els {
                    f(e);
                }
            }
            StmtKind::For { init, body, .. } => {
                if let Some(i) = init {
                    f(i);
                }
                f(body);
            }
            StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::Switch { body, .. }
            | StmtKind::Case { body, .. }
            | StmtKind::Default(body)
            | StmtKind::Label(_, body) => f(body),
            _ => {}
        }
    }
    /// Calls `f` on the expressions held directly by this statement
    /// (not those of child statements).
    pub fn for_each_expr<'a>(&'a self, mut f: impl FnMut(&'a Expr)) {
        match &self.kind {
            StmtKind::Decl(ds) => ds.iter().filter_map(|d| d.init.as_ref()).for_each(f),
            StmtKind::Expr(e)
            | StmtKind::If { cond: e, .. }
            | StmtKind::While { cond: e, .. }
            | StmtKind::DoWhile { cond: e, .. }
            | StmtKind::Switch { cond: e, .. }
            | StmtKind::Case { value: e, .. }
            | StmtKind::Return(Some(e)) => f(e),
            StmtKind::For { cond, inc, .. } => {
                if let Some(c) = cond {
                    f(c);
                }
                if let Some(i) = inc {
                    f(i);
                }
            }
            _ => {}
        }
    }
    /// Mutable variant of [`Stmt::for_each_expr`].
    pub fn for_each_expr_mut(&mut self, mut f: impl FnMut(&mut Expr)) {
        match &mut self.kind {
            StmtKind::Decl(ds) => ds.iter_mut().filter_map(|d| d.init.as_mut()).for_each(f),
            StmtKind::Expr(e)
            | StmtKind::If { cond: e, .. }
            | StmtKind::While { cond: e, .. }
            | StmtKind::DoWhile { cond: e, .. }
            | StmtKind::Switch { cond: e, .. }
            | StmtKind::Case { value: e, .. }
            | StmtKind::Return(Some(e)) => f(e),
            StmtKind::For { cond, inc, .. } => {
                if let Some(c) = cond {
                    f(c);
                }
                if let Some(i) = inc {
                    f(i);
                }
            }
            _ => {}
        }
    }
    /// Pre-order walk over this statement and all nested statements.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Stmt)) {
        f(self);
        self.for_each_child(|c| c.walk(f));
    }
    /// Post-order mutable walk over all nested statements.
    pub fn walk_mut(&mut self, f: &mut impl FnMut(&mut Stmt)) {
        self.for_each_child_mut(|c| c.walk_mut(f));
        f(self);
    }
    /// Visits every expression (with sub-expressions) in this statement tree.
    pub fn walk_exprs<'a>(&'a self, f: &mut impl FnMut(&'a Expr)) {
        self.walk(&mut |s| s.for_each_expr(|e| e.walk(f)));
    }
    /// Mutable, post-order variant of [`Stmt::walk_exprs`].
    pub fn walk_exprs_mut(&mut self, f: &mut impl FnMut(&mut Expr)) {
        self.walk_mut(&mut |s| s.for_each_expr_mut(|e| e.walk_mut(f)));
    }
}

/// A function parameter.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    /// Name (synthesized when the source omitted it).
    pub name: String,
    /// Type.
    pub ty: QType,
}

/// A function declaration or definition.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    /// Name, unique across the linked program.
    pub name: String,
    /// Return type.
    pub ret: QType,
    /// Parameters.
    pub params: Vec<Param>,
    /// Trailing `...`.
    pub variadic: bool,
    /// Body; `None` for a declaration without definition.
    pub body: Option<Stmt>,
    /// `static` or external linkage.
    pub storage: Storage,
    /// `inline` was specified.
    pub inline: bool,
    /// Location of the definition (or first declaration).
    pub loc: Loc,
    /// Declared in a header outside the project (libc and friends).
    pub system: bool,
}

/// A file-scope variable.
#[derive(Clone, Debug, PartialEq)]
pub struct Global {
    /// The variable; `init` is `None` for tentative or extern declarations.
    pub var: VarDecl,
    /// True when some translation unit defines it (not just `extern`).
    pub defined: bool,
    /// Declared in a header outside the project.
    pub system: bool,
}

/// A struct or union field.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Name (empty for anonymous members).
    pub name: String,
    /// Type.
    pub ty: QType,
    /// Bit-field width.
    pub bits: Option<u32>,
    /// Location.
    pub loc: Loc,
}

/// A struct or union.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// Tag (synthetic for anonymous records).
    pub tag: String,
    /// True for unions.
    pub union: bool,
    /// Fields; `None` while only forward-declared.
    pub fields: Option<Vec<Field>>,
    /// Location.
    pub loc: Loc,
}

/// An enumeration.
#[derive(Clone, Debug, PartialEq)]
pub struct EnumDef {
    /// Tag (synthetic for anonymous enums).
    pub tag: String,
    /// Constants with their values.
    pub constants: Vec<(String, i128)>,
    /// Location.
    pub loc: Loc,
}

/// A typedef.
#[derive(Clone, Debug, PartialEq)]
pub struct Typedef {
    /// New name.
    pub name: String,
    /// Aliased type.
    pub ty: QType,
    /// Location.
    pub loc: Loc,
}

/// Type-level declarations in a valid emission order.
#[derive(Clone, Debug, PartialEq)]
pub enum TypeDecl {
    /// Struct or union.
    Record(Record),
    /// Enumeration.
    Enum(EnumDef),
    /// Typedef.
    Typedef(Typedef),
}

/// A whole program: every translation unit of a project, linked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    /// Project name (used for the emitted file stem).
    pub name: String,
    /// Project type declarations, each once, in first-seen order.
    pub types: Vec<TypeDecl>,
    /// Every typedef visible to the project, system ones included
    /// (needed to resolve names like `uint8_t`).
    pub typedefs: BTreeMap<String, QType>,
    /// Project globals, in first-seen order.
    pub globals: Vec<Global>,
    /// Project functions and the external functions they reference.
    pub functions: Vec<Function>,
    /// Feature-test macros (`_GNU_SOURCE`, `_FILE_OFFSET_BITS`, ...) the
    /// project defines, with their values: the system headers below declare
    /// different things without them.
    pub feature_macros: Vec<(String, String)>,
    /// System headers the project includes directly, e.g. `stdint.h`.
    pub includes: Vec<String>,
    /// Project-local headers the output includes, e.g. `charybdis_rt.h`.
    pub local_includes: Vec<String>,
}

impl Program {
    /// Finds a function by name.
    pub fn function(&self, name: &str) -> Option<&Function> {
        self.functions.iter().find(|f| f.name == name)
    }
    /// Finds a global by name.
    pub fn global(&self, name: &str) -> Option<&Global> {
        self.globals.iter().find(|g| g.var.name == name)
    }
    /// Finds a record by tag.
    pub fn record(&self, tag: &str) -> Option<&Record> {
        self.types.iter().find_map(|t| match t {
            TypeDecl::Record(r) if r.tag == tag => Some(r),
            _ => None,
        })
    }
    /// Finds an enum by tag.
    pub fn enum_def(&self, tag: &str) -> Option<&EnumDef> {
        self.types.iter().find_map(|t| match t {
            TypeDecl::Enum(e) if e.tag == tag => Some(e),
            _ => None,
        })
    }
    /// Functions that have a body.
    pub fn defined_functions(&self) -> impl Iterator<Item = &Function> {
        self.functions.iter().filter(|f| f.body.is_some())
    }
}

impl Program {
    /// Applies `f` to every type mentioned anywhere in the program:
    /// declarations, fields, typedefs and every expression node.
    pub fn for_each_type_mut(&mut self, f: &mut impl FnMut(&mut QType)) {
        for t in &mut self.types {
            match t {
                TypeDecl::Record(r) => {
                    for fld in r.fields.iter_mut().flatten() {
                        f(&mut fld.ty);
                    }
                }
                TypeDecl::Typedef(td) => f(&mut td.ty),
                TypeDecl::Enum(_) => {}
            }
        }
        for g in &mut self.globals {
            f(&mut g.var.ty);
            if let Some(init) = &mut g.var.init {
                init.walk_mut(&mut |e| expr_types(e, f));
            }
        }
        for func in &mut self.functions {
            f(&mut func.ret);
            for p in &mut func.params {
                f(&mut p.ty);
            }
            if let Some(body) = &mut func.body {
                body.walk_mut(&mut |s| {
                    if let StmtKind::Decl(ds) = &mut s.kind {
                        for d in ds {
                            f(&mut d.ty);
                        }
                    }
                });
                body.walk_exprs_mut(&mut |e| expr_types(e, f));
            }
        }
    }
}

fn expr_types(e: &mut Expr, f: &mut impl FnMut(&mut QType)) {
    f(&mut e.ty);
    if let ExprKind::SizeofType(t) = &mut e.kind {
        f(t);
    }
}

/// A located finding: a rule violation or an unsupported construct.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diagnostic {
    /// Where.
    pub loc: Loc2,
    /// Rule identifier, e.g. `R-GOTO` (see docs/scylla-subset.md).
    pub rule: String,
    /// Human-readable explanation.
    pub message: String,
}

/// Orderable location key used by [`Diagnostic`].
pub type Loc2 = (String, u32, u32);

impl Diagnostic {
    /// Builds a diagnostic.
    pub fn new(rule: &str, loc: &Loc, message: impl Into<String>) -> Self {
        Diagnostic {
            loc: (loc.file.to_string(), loc.line, loc.col),
            rule: rule.to_string(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (file, line, col) = &self.loc;
        let file = if file.is_empty() { "<unknown>" } else { file };
        write!(f, "{file}:{line}:{col}: [{}] {}", self.rule, self.message)
    }
}

impl Program {
    /// Expands typedef names at the top level until a non-typedef type is
    /// reached. Qualifiers accumulate. Unknown names are returned as they are.
    pub fn resolve(&self, t: &QType) -> QType {
        let mut cur = t.clone();
        for _ in 0..64 {
            let Type::Named(n) = &cur.ty else { break };
            let Some(next) = self.typedefs.get(n) else {
                break;
            };
            let mut next = next.clone();
            next.konst |= cur.konst;
            next.volatile |= cur.volatile;
            cur = next;
        }
        cur
    }

    /// Width in bits and signedness of an integer-like type (integers,
    /// `char`, `_Bool`, enums), after typedef resolution.
    pub fn int_info(&self, t: &QType) -> Option<(u32, bool)> {
        match self.resolve(t).ty {
            Type::Bool => Some((8, false)),
            Type::Char => Some((8, true)),
            Type::Int { signed, rank } => Some((rank.bits(), signed)),
            Type::Enum(tag) => {
                let neg = self
                    .enum_def(&tag)
                    .is_some_and(|e| e.constants.iter().any(|(_, v)| *v < 0));
                Some((32, neg))
            }
            _ => None,
        }
    }

    /// The enum tag behind `t`, if it is an enumeration type.
    pub fn enum_tag(&self, t: &QType) -> Option<String> {
        match self.resolve(t).ty {
            Type::Enum(tag) => Some(tag),
            _ => None,
        }
    }

    /// The enum that declares constant `name`.
    pub fn enum_of_constant(&self, name: &str) -> Option<&EnumDef> {
        self.types.iter().find_map(|t| match t {
            TypeDecl::Enum(e) if e.constants.iter().any(|(n, _)| n == name) => Some(e),
            _ => None,
        })
    }
}
