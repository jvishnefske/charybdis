//! The core language: one syntax tree for both sides of the bijection.
//!
//! A program of regular C++ (SC++) and its safe Rust image are the same
//! [`Program`]; they differ only in how it is printed. Every component works
//! through this tree:
//!
//! ```text
//!   C++ ──cxx_import──▶ Program ──rust_print──▶ Rust
//!   C++ ◀──cxx_print─── Program ◀──rust_parse── Rust
//! ```
//!
//! so the round-trip law (docs/bijection.md, L1) reduces to two facts about
//! each side: importing what the printer wrote gives back the same tree, and
//! the printer is a function of the tree.
//!
//! The tree is explicit about everything that one language writes and the
//! other leaves implicit, so that neither printer needs type information:
//! a Rust `&x` that C++ writes as a plain `x` is a [`ExprKind::Borrow`], a
//! Rust `*p` that C++ writes as `p` is a [`ExprKind::Deref`], a C++ copy of
//! a value that is not `Copy` is a [`ExprKind::Clone`], a C++ `std::move(x)`
//! that Rust writes as `x` is a [`ExprKind::Move`]. The importers insert
//! them from their own type knowledge (clang's for C++, [`crate::typeck`]
//! for Rust).
//!
//! What the tree does *not* hold, because it is derived: whether a local is
//! mutable (`let mut` in Rust, the absence of `const` in C++), see
//! [`mutated_locals`]; the derives of a type, see [`is_copy`]; positions
//! (see [`Pos`], which compares equal to every other position).

use std::collections::BTreeSet;

/// A source position for findings. It never makes two trees differ:
/// `Pos` compares equal to every other `Pos`, so `==` on trees is equality
/// of programs, not of where they were written.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pos {
    /// 1-based line; 0 when unknown (a tree built in memory).
    pub line: u32,
    /// 1-based column; 0 when unknown.
    pub col: u32,
}

impl PartialEq for Pos {
    fn eq(&self, _: &Pos) -> bool {
        true
    }
}
impl Eq for Pos {}

impl Pos {
    /// A position.
    pub fn new(line: u32, col: u32) -> Self {
        Pos { line, col }
    }
}

/// The fixed-width integer types. `Usize` is `usize` / `std::size_t`; on
/// the only data model supported (LP64) it is 64 bits wide and C++ makes it
/// the same type as `std::uint64_t`, so the two are told apart by the name
/// the program spells, never by clang's canonical type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Int {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    Usize,
}

impl Int {
    /// Every integer type, in a fixed order.
    pub const ALL: [Int; 9] = [
        Int::I8,
        Int::I16,
        Int::I32,
        Int::I64,
        Int::U8,
        Int::U16,
        Int::U32,
        Int::U64,
        Int::Usize,
    ];

    /// Width in bits.
    pub fn bits(self) -> u32 {
        match self {
            Int::I8 | Int::U8 => 8,
            Int::I16 | Int::U16 => 16,
            Int::I32 | Int::U32 => 32,
            Int::I64 | Int::U64 | Int::Usize => 64,
        }
    }

    /// True for the signed types.
    pub fn signed(self) -> bool {
        matches!(self, Int::I8 | Int::I16 | Int::I32 | Int::I64)
    }

    /// Smallest value.
    pub fn min(self) -> i128 {
        if self.signed() {
            -(1i128 << (self.bits() - 1))
        } else {
            0
        }
    }

    /// Largest value.
    pub fn max(self) -> i128 {
        if self.signed() {
            (1i128 << (self.bits() - 1)) - 1
        } else {
            (1i128 << self.bits()) - 1
        }
    }

    /// True when `v` is a value of this type.
    pub fn contains(self, v: i128) -> bool {
        self.min() <= v && v <= self.max()
    }

    /// The Rust spelling: `i32`, `usize`, ...
    pub fn rust(self) -> &'static str {
        match self {
            Int::I8 => "i8",
            Int::I16 => "i16",
            Int::I32 => "i32",
            Int::I64 => "i64",
            Int::U8 => "u8",
            Int::U16 => "u16",
            Int::U32 => "u32",
            Int::U64 => "u64",
            Int::Usize => "usize",
        }
    }

    /// The canonical C++ spelling: `std::int32_t`, `std::size_t`, ...
    pub fn cxx(self) -> &'static str {
        match self {
            Int::I8 => "std::int8_t",
            Int::I16 => "std::int16_t",
            Int::I32 => "std::int32_t",
            Int::I64 => "std::int64_t",
            Int::U8 => "std::uint8_t",
            Int::U16 => "std::uint16_t",
            Int::U32 => "std::uint32_t",
            Int::U64 => "std::uint64_t",
            Int::Usize => "std::size_t",
        }
    }

    /// The type a Rust spelling names.
    pub fn from_rust(s: &str) -> Option<Int> {
        Int::ALL.into_iter().find(|i| i.rust() == s)
    }

    /// The type a C++ spelling names, with or without `std::`. Only the
    /// fixed-width names and `size_t` are accepted: `int`, `long`,
    /// `unsigned` and `char` are not types of the subset.
    pub fn from_cxx(s: &str) -> Option<Int> {
        let bare = s.strip_prefix("std::").unwrap_or(s);
        Int::ALL
            .into_iter()
            .find(|i| i.cxx().strip_prefix("std::") == Some(bare))
    }
}

/// The length of a fixed-size array: a literal or a named `usize` constant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Len {
    /// `[T; 4]` / `std::array<T, 4>`.
    Lit(u64),
    /// `[T; N]` / `std::array<T, N>`, `N` a [`Const`] of type `usize`.
    Const(String),
}

/// A type of the subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    /// Return type of a function that returns nothing: no `-> T` / `void`.
    Unit,
    /// `bool` / `bool`.
    Bool,
    /// The fixed-width integers.
    Int(Int),
    /// `&str` / `std::string_view`. A view: never owned, never `mut`.
    Str,
    /// `String` / `std::string`.
    String,
    /// `[T; N]` / `std::array<T, N>`.
    Array(Box<Ty>, Len),
    /// `&[T]` / `std::span<const T>` (`mutable: false`), `&mut [T]` /
    /// `std::span<T>` (`mutable: true`).
    Slice { elem: Box<Ty>, mutable: bool },
    /// `&T` / `const T&`, `&mut T` / `T&`. Only parameter types, the loop
    /// variable of a `for` over references, and the variant binding of a
    /// `match` (S1) have reference type.
    Ref { inner: Box<Ty>, mutable: bool },
    /// `Option<T>` / `std::optional<T>`.
    Option(Box<Ty>),
    /// `Vec<T>` / `std::vector<T>`.
    Vec(Box<Ty>),
    /// A struct, an `enum class`, or (S1) a sum type, by name.
    Named(String),
    /// S1. `Box<T>` / `std::unique_ptr<T>` (never null).
    Boxed(Box<Ty>),
    /// S1. `Result<T, E>` / `std::expected<T, E>`.
    Result(Box<Ty>, Box<Ty>),
    /// S1. A type parameter of a generic function.
    Param(String),
    /// S1. The unnameable type of a closure held in a local: Rust writes
    /// `let f = |..| ..;` without a type, C++ `const auto f = [&](..) ..;`.
    Closure,
}

impl Ty {
    /// Shorthand for an integer type.
    pub fn int(i: Int) -> Ty {
        Ty::Int(i)
    }

    /// True for the view and reference types (`&T`, `&mut T`, slices,
    /// `&str`), which borrow from somewhere else.
    pub fn is_view(&self) -> bool {
        matches!(self, Ty::Str | Ty::Slice { .. } | Ty::Ref { .. })
    }
}

/// A unary operator. Which one applies is decided by the importer from the
/// operand type, so the printers never need it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    /// Signed negation: Rust `-x` (panics on `MIN`), C++ `cb::neg(x)`.
    Neg,
    /// Bitwise complement of an integer: Rust `!x`, C++ `cb::bit_not(x)`.
    BitNot,
    /// Logical not of a `bool`: `!x` in both.
    Not,
}

/// A binary operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    /// Rust `a + b` (panics on overflow), C++ `cb::add(a, b)`.
    Add,
    /// Rust `a - b`, C++ `cb::sub(a, b)`.
    Sub,
    /// Rust `a * b`, C++ `cb::mul(a, b)`.
    Mul,
    /// Rust `a / b` (panics on zero and `MIN / -1`), C++ `cb::div(a, b)`.
    Div,
    /// Rust `a % b`, C++ `cb::rem(a, b)`.
    Rem,
    /// Rust `a & b`, C++ `cb::bit_and(a, b)`.
    BitAnd,
    /// Rust `a | b`, C++ `cb::bit_or(a, b)`.
    BitOr,
    /// Rust `a ^ b`, C++ `cb::bit_xor(a, b)`.
    BitXor,
    /// Rust `a << b` (panics when `b` is not below the width of `a`),
    /// C++ `cb::shl(a, b)`.
    Shl,
    /// Rust `a >> b`, C++ `cb::shr(a, b)`.
    Shr,
    /// `a == b` in both. Operands have the same type.
    Eq,
    /// `a != b`.
    Ne,
    /// `a < b`.
    Lt,
    /// `a <= b`.
    Le,
    /// `a > b`.
    Gt,
    /// `a >= b`.
    Ge,
    /// `a && b`.
    And,
    /// `a || b`.
    Or,
}

impl BinOp {
    /// True for the operators C++ writes through a `cb::` helper.
    pub fn is_helper(self) -> bool {
        !matches!(
            self,
            BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or
        )
    }

    /// The name of the C++ helper (`add`, `bit_and`, ...), for the helper
    /// operators.
    pub fn helper(self) -> Option<&'static str> {
        Some(match self {
            BinOp::Add => "add",
            BinOp::Sub => "sub",
            BinOp::Mul => "mul",
            BinOp::Div => "div",
            BinOp::Rem => "rem",
            BinOp::BitAnd => "bit_and",
            BinOp::BitOr => "bit_or",
            BinOp::BitXor => "bit_xor",
            BinOp::Shl => "shl",
            BinOp::Shr => "shr",
            _ => return None,
        })
    }

    /// The operator token, the same in both languages (`+`, `==`, ...).
    pub fn token(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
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
}

/// A conversion between integer types (and from `bool` or an `enum class`
/// to an integer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastKind {
    /// Rust `e as T`, C++ `static_cast<T>(e)`: truncation and sign change
    /// modulo 2^N, the same in both since C++20.
    As,
    /// Rust `T::try_from(e).unwrap()`, C++ `cb::narrow<T>(e)`: aborts when
    /// the value does not fit.
    Checked,
}

/// The built-in methods and operations on library types. Each has exactly
/// one Rust and one C++ spelling, listed in docs/bijection.md; the
/// importers recognise those spellings and nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// `x.wrapping_add(y)` / `cb::wrapping_add(x, y)`.
    WrappingAdd,
    /// `x.wrapping_sub(y)` / `cb::wrapping_sub(x, y)`.
    WrappingSub,
    /// `x.wrapping_mul(y)` / `cb::wrapping_mul(x, y)`.
    WrappingMul,
    /// `x.wrapping_neg()` / `cb::wrapping_neg(x)`.
    WrappingNeg,
    /// `v.len()` / `v.size()` on arrays, vectors, slices, `&str`, `String`.
    Len,
    /// `v.is_empty()` / `v.empty()`.
    IsEmpty,
    /// `v.push(x)` / `v.push_back(x)` (`Vec`).
    Push,
    /// Statement only: `v.pop().unwrap();` / `v.pop_back();` (`Vec`; both
    /// abort on an empty vector).
    PopBack,
    /// `v.clear()` / `v.clear()` (`Vec`, `String`).
    Clear,
    /// `o.is_some()` / `o.has_value()` (`Option`).
    IsSome,
    /// `o.is_none()` / `!o.has_value()` is *not* this; this is the S1
    /// `Result` query `r.is_ok()` / `r.has_value()`.
    IsOk,
    /// `o.unwrap()` / `o.value()` (`Option`, and `Result` in S1). Rust's
    /// panic and C++'s uncaught `bad_optional_access` both abort.
    Unwrap,
    /// `o.unwrap_or(d)` / `o.value_or(d)` (`Option`).
    UnwrapOr,
    /// S1. `r.unwrap_err()` / `r.error()` (`Result`).
    UnwrapErr,
    /// `s.push_str(t)` / `s.append(t)` (`String`, `t: &str`).
    PushStr,
    /// `s.as_str()` / `std::string_view(s)` (`String` to `&str`).
    AsStr,
}

/// A function of the runtime, called by name on both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    /// `cb::print(&x)` / `cb::print(x)`: writes `x` (an integer, `bool`,
    /// `&str` or `String`) to stdout and flushes.
    Print,
    /// `cb::println(&x)` / `cb::println(x)`: the same and a newline.
    Println,
    /// `cb::abort()` in both: flushes nothing more and aborts (SIGABRT).
    Abort,
}

/// A pattern of a `match` / `switch` arm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pat {
    /// An integer literal of the scrutinee's type.
    Int(i128),
    /// A variant of an `enum class`: `E::A` in both.
    Variant { enum_name: String, variant: String },
}

/// An expression with its position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expr {
    /// What it is.
    pub kind: ExprKind,
    /// Where it was written.
    pub pos: Pos,
}

/// The expressions of the subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind {
    /// An integer literal, its value and type. Rust: `5`, `5u8`, ...,
    /// `i32::MIN`; C++: `5`, `5U`, `5L`, `5UL`, `5UZ`, `std::uint8_t{5}`,
    /// `std::numeric_limits<std::int32_t>::min()`. Negative values are
    /// literals, not negations.
    Int { value: i128, ty: Int },
    /// `true` / `false`.
    Bool(bool),
    /// A string literal of type `&str` / `std::string_view`; printable
    /// ASCII and the escapes `\n \t \\ \"` only.
    Str(String),
    /// A local variable, parameter or constant.
    Var(String),
    /// A unary operator.
    Unary { op: UnOp, e: Box<Expr> },
    /// A binary operator.
    Binary {
        op: BinOp,
        l: Box<Expr>,
        r: Box<Expr>,
    },
    /// A conversion to an integer type.
    Cast {
        kind: CastKind,
        ty: Int,
        e: Box<Expr>,
    },
    /// A call of a function of the program: `f(a, b)` in both. Arguments
    /// passed by reference carry their [`ExprKind::Borrow`].
    Call { func: String, args: Vec<Expr> },
    /// A call of a runtime function.
    Builtin { f: Builtin, args: Vec<Expr> },
    /// A built-in method on a library type or integer.
    Method {
        recv: Box<Expr>,
        m: Method,
        args: Vec<Expr>,
    },
    /// Rust `&e` / `&mut e`; C++ writes `e` and binds a reference or a
    /// span to it. `e` is a place (or, for `&e`, any value).
    Borrow { mutable: bool, e: Box<Expr> },
    /// Rust `*p`; C++ writes `p`. A reference parameter or loop variable
    /// used as a whole value or assigned to as a whole.
    Deref(Box<Expr>),
    /// `e.f` in both (Rust auto-dereferences, C++ references need nothing).
    Field { e: Box<Expr>, name: String },
    /// `e[i]` in both; `i` is a `usize`. Bounds-checked in both: Rust
    /// panics, C++ aborts through the hardened standard library.
    Index { e: Box<Expr>, idx: Box<Expr> },
    /// Rust `&s[a..]` / `&mut s[a..]`, C++ `s.subspan(a)` (a slice).
    SliceFrom {
        e: Box<Expr>,
        start: Box<Expr>,
        mutable: bool,
    },
    /// Rust `&s[..n]` / `&mut s[..n]`, C++ `s.first(n)` (a slice).
    SliceTo {
        e: Box<Expr>,
        end: Box<Expr>,
        mutable: bool,
    },
    /// Rust `e.clone()`; C++ copies `e` implicitly. Only for values whose
    /// type is not `Copy` (see [`is_copy`]).
    Clone(Box<Expr>),
    /// Rust `x` (a move); C++ `std::move(x)`. S1; only for values whose
    /// type is not `Copy`.
    Move(Box<Expr>),
    /// `S { a: x, b: y }` / `S{.a = x, .b = y}`, fields in declaration
    /// order.
    StructLit {
        name: String,
        fields: Vec<(String, Expr)>,
    },
    /// `[a, b, c]` / `std::array<T, 3>{a, b, c}`. Never empty.
    ArrayLit { elem: Ty, elems: Vec<Expr> },
    /// `[x; N]` / `cb::array_repeat<T, N>(x)`, `T` a `Copy` type.
    ArrayRepeat {
        elem: Ty,
        value: Box<Expr>,
        len: Len,
    },
    /// `vec![a, b]` / `std::vector<T>{a, b}`; with no elements Rust writes
    /// `Vec::new()`.
    VecLit { elem: Ty, elems: Vec<Expr> },
    /// `vec![x; n]` / `std::vector<T>(n, x)`.
    VecRepeat {
        elem: Ty,
        value: Box<Expr>,
        count: Box<Expr>,
    },
    /// `String::from("..")` / `std::string{".."}`, from a `&str`.
    StringFrom(Box<Expr>),
    /// `None` / `std::nullopt`. The importer records the option's type,
    /// which the C++ printer does not need but the type checker does.
    None_(Ty),
    /// `Some(e)` / `std::make_optional(e)`.
    Some_(Box<Expr>),
    /// `E::A` in both.
    Variant { enum_name: String, variant: String },
    /// `if c { a } else { b }` / `c ? a : b`.
    Cond {
        c: Box<Expr>,
        t: Box<Expr>,
        f: Box<Expr>,
    },
    /// S1. A method of the program on a struct: `x.m(a)` in both, with
    /// `x` a place (auto-referenced on both sides).
    MethodCall {
        recv: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },
    /// S1. An associated function / static member function:
    /// `S::f(a)` in both.
    AssocCall {
        ty: String,
        func: String,
        args: Vec<Expr>,
    },
    /// S1. `self` / `(*this)`.
    SelfRef,
    /// S1. Rust `*b` / C++ `*b` for a `Box` / `std::unique_ptr`. As the
    /// base of a field or method access Rust writes `b.f` and C++ `b->f`.
    Unbox(Box<Expr>),
    /// S1. `Box::new(e)` / `std::make_unique<T>(e)`.
    BoxNew { ty: Ty, e: Box<Expr> },
    /// S1. `Ok(e)` / `std::expected<T, E>{e}`; the type is recorded for
    /// the C++ printer.
    Ok_ { ty: Ty, e: Box<Expr> },
    /// S1. `Err(e)` / `std::unexpected(e)`.
    Err_(Box<Expr>),
    /// S1. A sum-type constructor: `Shape::Circle(c)` /
    /// `Shape{c}` with `using Shape = std::variant<Circle, ...>`.
    SumLit {
        sum: String,
        variant: String,
        e: Box<Expr>,
    },
    /// S1. A closure / lambda bound to a local: `|x: i32| -> i32 { .. }` /
    /// `[&](std::int32_t x) -> std::int32_t { .. }`. Captures by shared
    /// reference only.
    Closure {
        params: Vec<Param>,
        ret: Ty,
        body: Block,
    },
    /// S1. A call of a closure held in a local: `f(a)` in both.
    CallLocal { func: String, args: Vec<Expr> },
}

impl Expr {
    /// An expression at an unknown position.
    pub fn new(kind: ExprKind) -> Self {
        Expr {
            kind,
            pos: Pos::default(),
        }
    }

    /// An expression at a position.
    pub fn at(kind: ExprKind, pos: Pos) -> Self {
        Expr { kind, pos }
    }
}

/// A block of statements.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Block {
    /// The statements in order.
    pub stmts: Vec<Stmt>,
}

/// A statement with its position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stmt {
    /// What it is.
    pub kind: StmtKind,
    /// Where it was written.
    pub pos: Pos,
}

impl Stmt {
    /// A statement at an unknown position.
    pub fn new(kind: StmtKind) -> Self {
        Stmt {
            kind,
            pos: Pos::default(),
        }
    }
}

/// How a `for` loop over a container binds its element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForEachKind {
    /// `for x in c.iter()` / `for (const T& x : c)`; `x: &T`.
    Ref,
    /// `for x in c.iter_mut()` / `for (T& x : c)`; `x: &mut T`.
    Mut,
    /// `for x in c.iter().copied()` / `for (const T x : c)`; `T` is `Copy`.
    Copied,
}

/// One arm of a `match` / `switch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arm {
    /// One or more patterns (`1 | 2` / `case 1: case 2:`).
    pub pats: Vec<Pat>,
    /// The body.
    pub body: Block,
}

/// S1. One arm of a `match` on a sum type:
/// `Shape::Circle(c) => { .. }` /
/// `case 0: { const Circle& c = std::get<0>(s); .. break; }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SumArm {
    /// The variant name (the alternative's type name).
    pub variant: String,
    /// The binding, a shared reference to the payload.
    pub binding: String,
    /// The body.
    pub body: Block,
}

/// The statements of the subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StmtKind {
    /// `let [mut] x: T = e;` / `[const] T x = e;`. Always initialised;
    /// `mut` / no `const` exactly when [`mutated_locals`] says so.
    Let { name: String, ty: Ty, init: Expr },
    /// `p = e;` in both (`*p = e;` in Rust for a reference: `place` is a
    /// [`ExprKind::Deref`]).
    Assign { place: Expr, value: Expr },
    /// A call (or built-in method call) evaluated for its effect.
    Expr(Expr),
    /// `if c { .. } [else { .. }]`. An `else` block that holds nothing but
    /// an `if` statement is printed `else if` in both languages.
    If {
        cond: Expr,
        then: Block,
        els: Option<Block>,
    },
    /// `while c { .. }` / `while (c) { .. }`.
    While { cond: Expr, body: Block },
    /// `loop { .. }` / `while (true) { .. }`.
    Loop { body: Block },
    /// `for i in a..b { .. }` /
    /// `for (const T i : cb::range(a, b)) { .. }`; empty when `a >= b`.
    ForRange {
        var: String,
        ty: Int,
        start: Expr,
        end: Expr,
        body: Block,
    },
    /// A `for` over the elements of an array, vector or slice.
    ForEach {
        var: String,
        elem: Ty,
        kind: ForEachKind,
        iter: Expr,
        body: Block,
    },
    /// `match e { .. }` / `switch (e) { .. }` on an integer or an
    /// `enum class`. `default` is `_ => ..` / `default:`; it is required
    /// unless the arms cover every variant of an enum.
    Match {
        scrutinee: Expr,
        arms: Vec<Arm>,
        default: Option<Block>,
    },
    /// S1. `match &s { .. }` on a sum type /
    /// `switch (s.index()) { .. }`, one arm per variant.
    MatchSum { scrutinee: Expr, arms: Vec<SumArm> },
    /// `break;` (never inside a `match`: C++ would leave the `switch`).
    Break,
    /// `continue;`.
    Continue,
    /// `return [e];` (Rust writes the last `return e;` of a function body
    /// as its tail expression `e`).
    Return(Option<Expr>),
    /// A nested block `{ .. }`.
    Block(Block),
}

/// A function parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    /// Its name.
    pub name: String,
    /// Its type; references and slices are passed by reference, everything
    /// else by value.
    pub ty: Ty,
}

/// S1. A trait bound on a type parameter, from a fixed list. Rust
/// `T: cb::Integer` / C++ `template <cb::Integer T>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// Any integer type: the arithmetic and comparison operators.
    Integer,
    /// `Copy` / `std::copyable`.
    Copy,
}

/// S1. The receiver of a method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
    /// `&self` / a `const` member function.
    Ref,
    /// `&mut self` / a non-`const` member function.
    Mut,
}

/// A function (or, in S1, a method, an associated function, or a
/// destructor).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name. The C++ `main` is `main` here; Rust spells it `cxx_main`
    /// and adds the fixed `fn main` that exits with its result.
    pub name: String,
    /// S1. Type parameters with their bounds.
    pub generics: Vec<(String, Vec<Bound>)>,
    /// S1. `Some` for a method.
    pub receiver: Option<Receiver>,
    /// Parameters in order.
    pub params: Vec<Param>,
    /// Return type; [`Ty::Unit`] for none.
    pub ret: Ty,
    /// The body.
    pub body: Block,
    /// Where it was written.
    pub pos: Pos,
}

/// A field of a struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// Its name.
    pub name: String,
    /// Its type: never a reference or a view.
    pub ty: Ty,
}

/// A type definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeDef {
    /// `struct S { .. }`, an aggregate: public fields, no base, (S0) no
    /// member functions. In S1 a method called `new` with no receiver whose
    /// body is `return S { f: e, .. }` (fields in order, `e` built from the
    /// parameters) is the C++ constructor `S(params) : f(e), .. {}`, called
    /// `S::new(a)` / `S(a)`; such a struct is no aggregate, so no other
    /// struct literal of it may appear.
    Struct {
        name: String,
        fields: Vec<Field>,
        /// S1. Methods and associated functions (`impl S` / members).
        methods: Vec<Function>,
        /// S1. `impl Drop for S` / `~S()`; the body of `drop(&mut self)`.
        drop: Option<Block>,
        pos: Pos,
    },
    /// `enum E { A = 0, .. }` / `enum class E : T { A = 0, .. }`, with
    /// the underlying integer type and every discriminant explicit.
    Enum {
        name: String,
        repr: Int,
        variants: Vec<(String, i128)>,
        pos: Pos,
    },
    /// S1. `enum S { A(A), B(B) }` /
    /// `using S = std::variant<A, B>;`, each variant named after its
    /// payload type, a struct of the program.
    Sum {
        name: String,
        variants: Vec<String>,
        pos: Pos,
    },
}

impl TypeDef {
    /// The name it defines.
    pub fn name(&self) -> &str {
        match self {
            TypeDef::Struct { name, .. }
            | TypeDef::Enum { name, .. }
            | TypeDef::Sum { name, .. } => name,
        }
    }
}

/// A named constant: `const N: usize = 4;` / `constexpr std::size_t N = 4UZ;`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Const {
    /// Its name.
    pub name: String,
    /// An integer type or `bool`.
    pub ty: Ty,
    /// Its value: a literal (or an expression of literals and earlier
    /// constants).
    pub value: Expr,
    /// Where it was written.
    pub pos: Pos,
}

/// A whole program: one file on each side. The canonical order is the
/// constants, then the types, then the functions, each group in the order
/// the source gave; `main` is among the functions.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Program {
    /// Named constants.
    pub consts: Vec<Const>,
    /// Type definitions.
    pub types: Vec<TypeDef>,
    /// Functions.
    pub fns: Vec<Function>,
}

impl Program {
    /// The type definition called `name`.
    pub fn type_def(&self, name: &str) -> Option<&TypeDef> {
        self.types.iter().find(|t| t.name() == name)
    }

    /// The function called `name`.
    pub fn function(&self, name: &str) -> Option<&Function> {
        self.fns.iter().find(|f| f.name == name)
    }
}

/// True when values of `ty` are `Copy` in Rust, which is when a C++ copy
/// of them is a plain copy and not a [`ExprKind::Clone`]. Structs are
/// `Copy` when every field is and they have no destructor; they derive
/// exactly `Clone, Copy, Debug` then and `Clone, Debug` otherwise (no
/// derive at all with a destructor).
pub fn is_copy(p: &Program, ty: &Ty) -> bool {
    is_copy_depth(p, ty, 0)
}

fn is_copy_depth(p: &Program, ty: &Ty, depth: u32) -> bool {
    if depth > 64 {
        return false;
    }
    match ty {
        Ty::Unit | Ty::Bool | Ty::Int(_) | Ty::Str => true,
        Ty::Closure => false,
        Ty::Slice { mutable, .. } | Ty::Ref { mutable, .. } => !mutable,
        Ty::String | Ty::Vec(_) | Ty::Boxed(_) => false,
        Ty::Array(t, _) | Ty::Option(t) => is_copy_depth(p, t, depth + 1),
        Ty::Result(t, e) => is_copy_depth(p, t, depth + 1) && is_copy_depth(p, e, depth + 1),
        // A type parameter is Copy only under a Copy (or Integer) bound;
        // the type checker answers that, this function says no.
        Ty::Param(_) => false,
        Ty::Named(n) => match p.type_def(n) {
            Some(TypeDef::Enum { .. }) => true,
            Some(TypeDef::Struct { fields, drop, .. }) => {
                drop.is_none() && fields.iter().all(|f| is_copy_depth(p, &f.ty, depth + 1))
            }
            Some(TypeDef::Sum { variants, .. }) => variants
                .iter()
                .all(|v| is_copy_depth(p, &Ty::Named(v.clone()), depth + 1)),
            None => false,
        },
    }
}

/// The locals and by-value parameters of `f` that are mutated in its
/// body: assigned (as a whole or through a field or index path that does
/// not pass through a reference), borrowed `&mut`, the receiver of a
/// mutating built-in method (`push`, `pop`, `clear`, `push_str`), the
/// receiver of an S1 `&mut self` method, or the container of a `for` over
/// `iter_mut()`.
///
/// Exactly these are printed `let mut` / `mut x: T` in Rust and without
/// `const` in C++ (locals; C++ never writes `const` on a by-value
/// parameter). A reference parameter `p: &mut T` is not itself mutated
/// when `*p` or `p.f` is assigned.
pub fn mutated_locals(p: &Program, f: &Function) -> BTreeSet<String> {
    let mut m = Mutated {
        p,
        scopes: vec![f
            .params
            .iter()
            .map(|q| (q.name.clone(), q.ty.clone()))
            .collect()],
        out: BTreeSet::new(),
    };
    m.block(&f.body);
    m.out
}

struct Mutated<'a> {
    p: &'a Program,
    scopes: Vec<Vec<(String, Ty)>>,
    out: BTreeSet<String>,
}

impl Mutated<'_> {
    fn lookup(&self, name: &str) -> Option<&Ty> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.iter().rev().find(|(n, _)| n == name).map(|(_, t)| t))
    }

    /// Marks the owned local at the root of a place, if the path to it does
    /// not pass through a reference.
    fn mark_place(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Var(n) => {
                // Owned values (a `Box` included: mutating through it needs
                // the binding mutable) are marked; references are not.
                if self.lookup(n).is_some_and(|t| !t.is_view()) {
                    self.out.insert(n.clone());
                }
            }
            ExprKind::Field { e, .. } | ExprKind::Index { e, .. } | ExprKind::Unbox(e) => {
                self.mark_place(e)
            }
            // `*p = ..` through a reference does not mutate `p`.
            _ => {}
        }
    }

    fn block(&mut self, b: &Block) {
        self.scopes.push(Vec::new());
        for s in &b.stmts {
            self.stmt(s);
        }
        self.scopes.pop();
    }

    fn bind(&mut self, name: &str, ty: Ty) {
        if let Some(s) = self.scopes.last_mut() {
            s.push((name.to_string(), ty));
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                self.expr(init);
                self.bind(name, ty.clone());
            }
            StmtKind::Assign { place, value } => {
                self.expr(value);
                self.place_operands(place);
                self.mark_place(place);
            }
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::If { cond, then, els } => {
                self.expr(cond);
                self.block(then);
                if let Some(b) = els {
                    self.block(b);
                }
            }
            StmtKind::While { cond, body } => {
                self.expr(cond);
                self.block(body);
            }
            StmtKind::Loop { body } => self.block(body),
            StmtKind::ForRange {
                var,
                ty,
                start,
                end,
                body,
            } => {
                self.expr(start);
                self.expr(end);
                self.scopes.push(vec![(var.clone(), Ty::Int(*ty))]);
                self.block(body);
                self.scopes.pop();
            }
            StmtKind::ForEach {
                var,
                elem,
                kind,
                iter,
                body,
            } => {
                self.expr(iter);
                if *kind == ForEachKind::Mut {
                    self.mark_place(iter);
                }
                let ty = match kind {
                    ForEachKind::Copied => elem.clone(),
                    k => Ty::Ref {
                        inner: Box::new(elem.clone()),
                        mutable: *k == ForEachKind::Mut,
                    },
                };
                self.scopes.push(vec![(var.clone(), ty)]);
                self.block(body);
                self.scopes.pop();
            }
            StmtKind::Match {
                scrutinee,
                arms,
                default,
            } => {
                self.expr(scrutinee);
                for a in arms {
                    self.block(&a.body);
                }
                if let Some(b) = default {
                    self.block(b);
                }
            }
            StmtKind::MatchSum { scrutinee, arms } => {
                self.expr(scrutinee);
                for a in arms {
                    self.scopes.push(vec![(
                        a.binding.clone(),
                        Ty::Ref {
                            inner: Box::new(Ty::Named(a.variant.clone())),
                            mutable: false,
                        },
                    )]);
                    self.block(&a.body);
                    self.scopes.pop();
                }
            }
            StmtKind::Return(Some(e)) => self.expr(e),
            StmtKind::Break | StmtKind::Continue | StmtKind::Return(None) => {}
            StmtKind::Block(b) => self.block(b),
        }
    }

    /// The operands inside a place (index expressions) are ordinary
    /// expressions.
    fn place_operands(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Field { e, .. } => self.place_operands(e),
            ExprKind::Index { e, idx } => {
                self.place_operands(e);
                self.expr(idx);
            }
            ExprKind::Deref(e) => self.place_operands(e),
            _ => {}
        }
    }

    fn method_mutates(&self, m: Method) -> bool {
        matches!(
            m,
            Method::Push | Method::PopBack | Method::Clear | Method::PushStr
        )
    }

    fn receiver_is_mut(&self, recv: &Expr, method: &str) -> bool {
        // An S1 method of the program: mutable when declared `&mut self`.
        let Some(ty) = self.static_type_name(recv) else {
            return false;
        };
        match self.p.type_def(&ty) {
            Some(TypeDef::Struct { methods, .. }) => methods
                .iter()
                .any(|f| f.name == method && f.receiver == Some(Receiver::Mut)),
            _ => false,
        }
    }

    /// The struct name of a place, when it can be read off declarations
    /// (a variable, or a field path from one).
    fn static_type_name(&self, e: &Expr) -> Option<String> {
        let ty = self.place_type(e)?;
        let mut t = &ty;
        loop {
            match t {
                Ty::Ref { inner, .. } | Ty::Boxed(inner) => t = inner,
                Ty::Named(n) => return Some(n.clone()),
                _ => return None,
            }
        }
    }

    fn place_type(&self, e: &Expr) -> Option<Ty> {
        match &e.kind {
            ExprKind::Var(n) => self.lookup(n).cloned(),
            ExprKind::Field { e, name } => {
                let base = self.static_type_name(e)?;
                match self.p.type_def(&base) {
                    Some(TypeDef::Struct { fields, .. }) => fields
                        .iter()
                        .find(|f| &f.name == name)
                        .map(|f| f.ty.clone()),
                    _ => None,
                }
            }
            ExprKind::Index { e, .. } => match self.place_type(e)? {
                Ty::Array(t, _) | Ty::Vec(t) | Ty::Slice { elem: t, .. } => Some(*t),
                _ => None,
            },
            ExprKind::Deref(e) => match self.place_type(e)? {
                Ty::Ref { inner, .. } | Ty::Boxed(inner) => Some(*inner),
                _ => None,
            },
            _ => None,
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Int { .. }
            | ExprKind::Bool(_)
            | ExprKind::Str(_)
            | ExprKind::Var(_)
            | ExprKind::None_(_)
            | ExprKind::Variant { .. }
            | ExprKind::SelfRef => {}
            ExprKind::Unary { e, .. }
            | ExprKind::Cast { e, .. }
            | ExprKind::Deref(e)
            | ExprKind::Field { e, .. }
            | ExprKind::Clone(e)
            | ExprKind::Move(e)
            | ExprKind::StringFrom(e)
            | ExprKind::Some_(e)
            | ExprKind::BoxNew { e, .. }
            | ExprKind::Ok_ { e, .. }
            | ExprKind::Err_(e)
            | ExprKind::Unbox(e)
            | ExprKind::SumLit { e, .. } => self.expr(e),
            ExprKind::Binary { l, r, .. } => {
                self.expr(l);
                self.expr(r);
            }
            ExprKind::Call { args, .. }
            | ExprKind::Builtin { args, .. }
            | ExprKind::CallLocal { args, .. } => {
                for a in args {
                    self.expr(a);
                }
            }
            ExprKind::AssocCall { args, .. } => {
                for a in args {
                    self.expr(a);
                }
            }
            ExprKind::Method { recv, m, args } => {
                self.expr(recv);
                for a in args {
                    self.expr(a);
                }
                if self.method_mutates(*m) {
                    self.mark_place(recv);
                }
            }
            ExprKind::MethodCall { recv, method, args } => {
                self.expr(recv);
                for a in args {
                    self.expr(a);
                }
                if self.receiver_is_mut(recv, method) {
                    self.mark_place(recv);
                }
            }
            ExprKind::Borrow { mutable, e } => {
                self.expr(e);
                if *mutable {
                    self.mark_place(e);
                }
            }
            ExprKind::Index { e, idx } => {
                self.expr(e);
                self.expr(idx);
            }
            ExprKind::SliceFrom {
                e,
                start: x,
                mutable,
                ..
            }
            | ExprKind::SliceTo {
                e, end: x, mutable, ..
            } => {
                self.expr(e);
                self.expr(x);
                if *mutable {
                    self.mark_place(e);
                }
            }
            ExprKind::StructLit { fields, .. } => {
                for (_, v) in fields {
                    self.expr(v);
                }
            }
            ExprKind::ArrayLit { elems, .. } | ExprKind::VecLit { elems, .. } => {
                for v in elems {
                    self.expr(v);
                }
            }
            ExprKind::ArrayRepeat { value, .. } => self.expr(value),
            ExprKind::VecRepeat { value, count, .. } => {
                self.expr(value);
                self.expr(count);
            }
            ExprKind::Cond { c, t, f } => {
                self.expr(c);
                self.expr(t);
                self.expr(f);
            }
            ExprKind::Closure { params, body, .. } => {
                self.scopes.push(
                    params
                        .iter()
                        .map(|q| (q.name.clone(), q.ty.clone()))
                        .collect(),
                );
                self.block(body);
                self.scopes.pop();
            }
        }
    }
}

/// Brings a tree to canonical shape where two trees would print the same:
/// an arm body (of a `match`, a `default`, a sum `match`) whose only
/// statement is a nested block is that block. Rust's printer
/// (prettyplease) writes `X => { { .. } }` as `X => { .. }`, so the nested
/// block cannot survive a round trip; the two mean the same, since the arm
/// declares nothing outside it. Both importers and the generator apply it.
pub fn normalize(p: &mut Program) {
    for f in &mut p.fns {
        norm_block(&mut f.body);
    }
    for t in &mut p.types {
        if let TypeDef::Struct { methods, drop, .. } = t {
            for m in methods {
                norm_block(&mut m.body);
            }
            if let Some(b) = drop {
                norm_block(b);
            }
        }
    }
}

fn unwrap_sole_block(b: &mut Block) {
    while b.stmts.len() == 1 {
        let StmtKind::Block(inner) = &mut b.stmts[0].kind else {
            break;
        };
        let inner = std::mem::take(inner);
        *b = inner;
    }
}

fn norm_block(b: &mut Block) {
    for s in &mut b.stmts {
        norm_stmt(s);
    }
}

fn norm_stmt(s: &mut Stmt) {
    match &mut s.kind {
        StmtKind::If { then, els, .. } => {
            norm_block(then);
            if let Some(e) = els {
                norm_block(e);
            }
        }
        StmtKind::While { body, .. }
        | StmtKind::Loop { body }
        | StmtKind::ForRange { body, .. }
        | StmtKind::ForEach { body, .. } => norm_block(body),
        StmtKind::Block(b) => norm_block(b),
        StmtKind::Match { arms, default, .. } => {
            for a in arms {
                unwrap_sole_block(&mut a.body);
                norm_block(&mut a.body);
            }
            if let Some(d) = default {
                unwrap_sole_block(d);
                norm_block(d);
            }
        }
        StmtKind::MatchSum { arms, .. } => {
            for a in arms {
                unwrap_sole_block(&mut a.body);
                norm_block(&mut a.body);
            }
        }
        StmtKind::Let { init, .. } => norm_expr(init),
        _ => {}
    }
}

/// Closure bodies are blocks inside expressions; only `let` initialisers
/// can hold one.
fn norm_expr(e: &mut Expr) {
    if let ExprKind::Closure { body, .. } = &mut e.kind {
        norm_block(body);
    }
}

/// Names that cannot be identifiers of the subset: keywords of either
/// language (including C++'s alternative operator tokens and Rust's
/// reserved words), the names of the runtime and the standard library
/// namespaces, and the name the Rust side gives `main`.
pub const RESERVED: &[&str] = &[
    // Rust keywords and reserved words.
    "as",
    "async",
    "await",
    "break",
    "const",
    "continue",
    "crate",
    "dyn",
    "else",
    "enum",
    "extern",
    "false",
    "fn",
    "for",
    "if",
    "impl",
    "in",
    "let",
    "loop",
    "match",
    "mod",
    "move",
    "mut",
    "pub",
    "ref",
    "return",
    "self",
    "Self",
    "static",
    "struct",
    "super",
    "trait",
    "true",
    "type",
    "unsafe",
    "use",
    "where",
    "while",
    "abstract",
    "become",
    "box",
    "do",
    "final",
    "macro",
    "override",
    "priv",
    "typeof",
    "unsized",
    "virtual",
    "yield",
    "try",
    "gen",
    "union",
    // C++ keywords not listed above, and the alternative tokens.
    "alignas",
    "alignof",
    "and",
    "and_eq",
    "asm",
    "auto",
    "bitand",
    "bitor",
    "bool",
    "case",
    "catch",
    "char",
    "char8_t",
    "char16_t",
    "char32_t",
    "class",
    "compl",
    "concept",
    "consteval",
    "constexpr",
    "constinit",
    "const_cast",
    "co_await",
    "co_return",
    "co_yield",
    "decltype",
    "default",
    "delete",
    "double",
    "dynamic_cast",
    "explicit",
    "export",
    "float",
    "friend",
    "goto",
    "inline",
    "int",
    "long",
    "mutable",
    "namespace",
    "new",
    "noexcept",
    "not",
    "not_eq",
    "nullptr",
    "operator",
    "or",
    "or_eq",
    "private",
    "protected",
    "public",
    "register",
    "reinterpret_cast",
    "requires",
    "short",
    "signed",
    "sizeof",
    "static_assert",
    "static_cast",
    "switch",
    "template",
    "this",
    "thread_local",
    "throw",
    "typedef",
    "typeid",
    "typename",
    "unsigned",
    "using",
    "void",
    "volatile",
    "wchar_t",
    "xor",
    "xor_eq",
    // The runtime, the standard namespaces and the Rust name of `main`.
    "cb",
    "std",
    "core",
    "alloc",
    "cxx_main",
];

/// True when `name` is an identifier of the subset: ASCII letters, digits
/// and `_`, starting with a letter (C++ reserves `_X`), no `__`
/// anywhere (C++ reserves it), and not [`RESERVED`].
pub fn valid_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.contains("__")
        && !RESERVED.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(n: &str) -> Expr {
        Expr::new(ExprKind::Var(n.into()))
    }

    fn int(v: i128) -> Expr {
        Expr::new(ExprKind::Int {
            value: v,
            ty: Int::I32,
        })
    }

    #[test]
    fn positions_never_make_trees_differ() {
        let a = Expr::at(ExprKind::Var("x".into()), Pos::new(1, 2));
        let b = Expr::at(ExprKind::Var("x".into()), Pos::new(9, 9));
        assert_eq!(a, b);
        assert_ne!(a, var("y"));
    }

    #[test]
    fn integer_ranges_and_spellings() {
        assert_eq!(Int::I8.min(), -128);
        assert_eq!(Int::U64.max(), u64::MAX as i128);
        assert!(Int::U8.contains(255) && !Int::U8.contains(256));
        for i in Int::ALL {
            assert_eq!(Int::from_rust(i.rust()), Some(i));
            assert_eq!(Int::from_cxx(i.cxx()), Some(i));
        }
        assert_eq!(Int::from_cxx("int32_t"), Some(Int::I32));
        assert_eq!(Int::from_cxx("int"), None);
        assert_eq!(Int::from_cxx("unsigned long"), None);
    }

    #[test]
    fn copy_follows_fields_and_destructors() {
        let mut p = Program::default();
        p.types.push(TypeDef::Struct {
            name: "P".into(),
            fields: vec![Field {
                name: "x".into(),
                ty: Ty::Int(Int::I32),
            }],
            methods: vec![],
            drop: None,
            pos: Pos::default(),
        });
        p.types.push(TypeDef::Struct {
            name: "Q".into(),
            fields: vec![Field {
                name: "v".into(),
                ty: Ty::Vec(Box::new(Ty::Int(Int::I32))),
            }],
            methods: vec![],
            drop: None,
            pos: Pos::default(),
        });
        assert!(is_copy(&p, &Ty::Named("P".into())));
        assert!(!is_copy(&p, &Ty::Named("Q".into())));
        assert!(is_copy(
            &p,
            &Ty::Array(Box::new(Ty::Named("P".into())), Len::Lit(3))
        ));
        assert!(!is_copy(&p, &Ty::Option(Box::new(Ty::Named("Q".into())))));
        assert!(is_copy(
            &p,
            &Ty::Slice {
                elem: Box::new(Ty::Int(Int::U8)),
                mutable: false
            }
        ));
        assert!(!is_copy(
            &p,
            &Ty::Slice {
                elem: Box::new(Ty::Int(Int::U8)),
                mutable: true
            }
        ));
    }

    #[test]
    fn mutation_is_derived_from_the_body() {
        // fn f(a: i32, r: &mut P) { let x = 1; let y = 2; y = a; r.x = 3;
        //   let v = vec![]; v.push(x); }
        let p = Program::default();
        let s = |k| Stmt::new(k);
        let f = Function {
            name: "f".into(),
            generics: vec![],
            receiver: None,
            params: vec![
                Param {
                    name: "a".into(),
                    ty: Ty::Int(Int::I32),
                },
                Param {
                    name: "r".into(),
                    ty: Ty::Ref {
                        inner: Box::new(Ty::Named("P".into())),
                        mutable: true,
                    },
                },
            ],
            ret: Ty::Unit,
            body: Block {
                stmts: vec![
                    s(StmtKind::Let {
                        name: "x".into(),
                        ty: Ty::Int(Int::I32),
                        init: int(1),
                    }),
                    s(StmtKind::Let {
                        name: "y".into(),
                        ty: Ty::Int(Int::I32),
                        init: int(2),
                    }),
                    s(StmtKind::Assign {
                        place: var("y"),
                        value: var("a"),
                    }),
                    s(StmtKind::Assign {
                        place: Expr::new(ExprKind::Field {
                            e: Box::new(var("r")),
                            name: "x".into(),
                        }),
                        value: int(3),
                    }),
                    s(StmtKind::Let {
                        name: "v".into(),
                        ty: Ty::Vec(Box::new(Ty::Int(Int::I32))),
                        init: Expr::new(ExprKind::VecLit {
                            elem: Ty::Int(Int::I32),
                            elems: vec![],
                        }),
                    }),
                    s(StmtKind::Expr(Expr::new(ExprKind::Method {
                        recv: Box::new(var("v")),
                        m: Method::Push,
                        args: vec![var("x")],
                    }))),
                ],
            },
            pos: Pos::default(),
        };
        let m = mutated_locals(&p, &f);
        assert_eq!(
            m.into_iter().collect::<Vec<_>>(),
            vec!["v".to_string(), "y".to_string()]
        );
    }

    #[test]
    fn identifiers_exclude_both_languages_keywords() {
        assert!(valid_ident("count"));
        assert!(valid_ident("Point3"));
        for bad in [
            "", "1x", "_x", "a__b", "match", "auto", "not", "cb", "cxx_main", "x-y",
        ] {
            assert!(!valid_ident(bad), "{bad}");
        }
    }
}
