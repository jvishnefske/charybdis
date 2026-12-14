//! Typing of the core: the environment of a function body and the type of
//! every expression (docs/bijection.md §3, §4). The checker reports what
//! this module rejects; the Rust importer asks it for types to decide where
//! the core is explicit and Rust is not (moves, `Box` dereferences, the
//! element type of an empty vector).

use crate::core::{
    is_copy, BinOp, Bound, Builtin, CastKind, Expr, ExprKind, Field, Function, Int, Len, Method,
    Pos, Program, Receiver, Ty, TypeDef, UnOp,
};

/// What introduced a name into scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalKind {
    /// A function parameter.
    Param,
    /// A `let` / local declaration.
    Let,
    /// The variable of a `for` loop (never assignable).
    LoopVar,
    /// The binding of an S1 `match` arm on a sum type (a shared reference).
    Binding,
}

/// A name in scope, with its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    /// The name.
    pub name: String,
    /// Its type.
    pub ty: Ty,
    /// What declared it.
    pub kind: LocalKind,
    /// For a local holding a closure (S1): its parameter and return types.
    pub closure: Option<(Vec<Ty>, Ty)>,
}

/// A typing error: where, which rule, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeError {
    /// The offending expression.
    pub pos: Pos,
    /// The rule id (`R-CORE-...`).
    pub rule: &'static str,
    /// The explanation.
    pub msg: String,
}

/// Shorthand for a typing result.
pub type TyResult = Result<Ty, TypeError>;

fn err(pos: Pos, rule: &'static str, msg: impl Into<String>) -> TypeError {
    TypeError {
        pos,
        rule,
        msg: msg.into(),
    }
}

/// The typing environment of one function body: the program, the names in
/// scope, the return type, the type parameters, and (in a method) the type
/// of `self`.
#[derive(Clone, Debug)]
pub struct Env<'p> {
    /// The program being typed.
    pub p: &'p Program,
    scopes: Vec<Vec<Local>>,
    /// The return type of the innermost function or closure.
    pub ret: Ty,
    /// The type parameters in scope with their bounds.
    pub generics: Vec<(String, Vec<Bound>)>,
    /// In a method or destructor: the struct and how `self` is borrowed.
    pub self_ty: Option<(String, Receiver)>,
}

impl<'p> Env<'p> {
    /// An environment with nothing in scope (constants are always visible).
    pub fn new(p: &'p Program) -> Self {
        Env {
            p,
            scopes: vec![Vec::new()],
            ret: Ty::Unit,
            generics: Vec::new(),
            self_ty: None,
        }
    }

    /// The environment at the start of `f`'s body; `owner` names the struct
    /// when `f` is a method, an associated function or a destructor.
    pub fn for_function(p: &'p Program, f: &Function, owner: Option<&str>) -> Self {
        let mut env = Env::new(p);
        env.ret = f.ret.clone();
        env.generics = f.generics.clone();
        if let (Some(o), Some(r)) = (owner, f.receiver) {
            env.self_ty = Some((o.to_string(), r));
        }
        for q in &f.params {
            env.bind(&q.name, q.ty.clone(), LocalKind::Param);
        }
        env
    }

    /// Opens a block scope.
    pub fn push(&mut self) {
        self.scopes.push(Vec::new());
    }

    /// Closes the innermost block scope; the outermost one (parameters)
    /// stays, so there is always a scope to bind into.
    pub fn pop(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    /// Brings a name into the innermost scope.
    pub fn bind(&mut self, name: &str, ty: Ty, kind: LocalKind) {
        self.bind_local(Local {
            name: name.to_string(),
            ty,
            kind,
            closure: None,
        });
    }

    /// Brings a fully described local into the innermost scope.
    pub fn bind_local(&mut self, l: Local) {
        if let Some(s) = self.scopes.last_mut() {
            s.push(l);
        }
    }

    /// The innermost local called `name`.
    pub fn lookup(&self, name: &str) -> Option<&Local> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.iter().rev().find(|l| l.name == name))
    }

    /// True when `name` is a local, a parameter, or an item of the program
    /// (constant, type or function): a new local may not reuse it.
    pub fn name_taken(&self, name: &str) -> bool {
        self.lookup(name).is_some()
            || self.p.consts.iter().any(|c| c.name == name)
            || self.p.type_def(name).is_some()
            || self.p.function(name).is_some()
    }

    /// The type a constant was declared with.
    pub fn const_ty(&self, name: &str) -> Option<&Ty> {
        self.p.consts.iter().find(|c| c.name == name).map(|c| &c.ty)
    }

    /// The bounds of a type parameter in scope.
    pub fn bounds(&self, name: &str) -> Option<&[Bound]> {
        self.generics
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, b)| b.as_slice())
    }

    fn has_bound(&self, ty: &Ty, b: Bound) -> bool {
        match ty {
            Ty::Param(n) => self.bounds(n).is_some_and(|bs| bs.contains(&b)),
            _ => false,
        }
    }

    /// True for an integer type or a type parameter bounded by
    /// `cb::Integer`.
    pub fn is_integer(&self, ty: &Ty) -> bool {
        matches!(ty, Ty::Int(_)) || self.has_bound(ty, Bound::Integer)
    }

    /// [`is_copy`], with type parameters answered from their bounds.
    pub fn is_copy(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Param(_) => self.has_bound(ty, Bound::Copy) || self.has_bound(ty, Bound::Integer),
            Ty::Array(t, _) | Ty::Option(t) => self.is_copy(t),
            Ty::Result(t, e) => self.is_copy(t) && self.is_copy(e),
            _ => is_copy(self.p, ty),
        }
    }

    /// True when values of `ty` can be cloned on both sides: Rust has
    /// `Clone` and C++ has a copy constructor. `Box` (`std::unique_ptr`),
    /// closures and structs with a destructor (which derive nothing) are not.
    pub fn is_clone(&self, ty: &Ty) -> bool {
        self.is_clone_depth(ty, 0)
    }

    fn is_clone_depth(&self, ty: &Ty, depth: u32) -> bool {
        if depth > 64 {
            return false;
        }
        match ty {
            Ty::Unit | Ty::Closure | Ty::Boxed(_) => false,
            Ty::Slice { mutable, .. } | Ty::Ref { mutable, .. } => !mutable,
            Ty::Param(_) => self.is_copy(ty),
            Ty::Bool | Ty::Int(_) | Ty::Str | Ty::String => true,
            Ty::Array(t, _) | Ty::Option(t) | Ty::Vec(t) => self.is_clone_depth(t, depth + 1),
            Ty::Result(t, e) => {
                self.is_clone_depth(t, depth + 1) && self.is_clone_depth(e, depth + 1)
            }
            Ty::Named(n) => match self.p.type_def(n) {
                Some(TypeDef::Enum { .. }) => true,
                Some(TypeDef::Struct { fields, drop, .. }) => {
                    drop.is_none() && fields.iter().all(|f| self.is_clone_depth(&f.ty, depth + 1))
                }
                Some(TypeDef::Sum { variants, .. }) => variants
                    .iter()
                    .all(|v| self.is_clone_depth(&Ty::Named(v.clone()), depth + 1)),
                None => false,
            },
        }
    }

    /// True when `ty` is, or holds by value, a struct with a destructor.
    pub fn has_drop(&self, ty: &Ty) -> bool {
        self.has_drop_depth(ty, 0)
    }

    fn has_drop_depth(&self, ty: &Ty, depth: u32) -> bool {
        if depth > 64 {
            return false;
        }
        match ty {
            Ty::Array(t, _) | Ty::Option(t) | Ty::Vec(t) | Ty::Boxed(t) => {
                self.has_drop_depth(t, depth + 1)
            }
            Ty::Result(t, e) => {
                self.has_drop_depth(t, depth + 1) || self.has_drop_depth(e, depth + 1)
            }
            Ty::Named(n) => match self.p.type_def(n) {
                Some(TypeDef::Struct { fields, drop, .. }) => {
                    drop.is_some() || fields.iter().any(|f| self.has_drop_depth(&f.ty, depth + 1))
                }
                Some(TypeDef::Sum { variants, .. }) => variants
                    .iter()
                    .any(|v| self.has_drop_depth(&Ty::Named(v.clone()), depth + 1)),
                _ => false,
            },
            _ => false,
        }
    }

    /// The value of a `usize` constant used as an array length.
    pub fn len_value(&self, l: &Len) -> Option<u64> {
        match l {
            Len::Lit(n) => Some(*n),
            Len::Const(c) => {
                let k = self.p.consts.iter().find(|k| &k.name == c)?;
                match k.value.kind {
                    ExprKind::Int {
                        value,
                        ty: Int::Usize,
                    } => u64::try_from(value).ok(),
                    _ => None,
                }
            }
        }
    }

    /// Type equality, with array lengths compared by value (`[T; N]` is
    /// `[T; 4]` when `N` is 4).
    pub fn same(&self, a: &Ty, b: &Ty) -> bool {
        match (a, b) {
            (Ty::Array(x, l), Ty::Array(y, m)) => {
                self.same(x, y)
                    && match (self.len_value(l), self.len_value(m)) {
                        (Some(i), Some(j)) => i == j,
                        _ => l == m,
                    }
            }
            (
                Ty::Slice {
                    elem: x,
                    mutable: m,
                },
                Ty::Slice {
                    elem: y,
                    mutable: n,
                },
            )
            | (
                Ty::Ref {
                    inner: x,
                    mutable: m,
                },
                Ty::Ref {
                    inner: y,
                    mutable: n,
                },
            ) => m == n && self.same(x, y),
            (Ty::Option(x), Ty::Option(y))
            | (Ty::Vec(x), Ty::Vec(y))
            | (Ty::Boxed(x), Ty::Boxed(y)) => self.same(x, y),
            (Ty::Result(x, e), Ty::Result(y, f)) => self.same(x, y) && self.same(e, f),
            _ => a == b,
        }
    }

    /// True when a value of type `from` may be passed where `to` is
    /// expected: the same type, a mutable reference or slice where a shared
    /// one is expected, a reference to an array or vector where a slice is
    /// expected, a reference to a `String` where a `&str` is expected.
    pub fn coerces(&self, from: &Ty, to: &Ty) -> bool {
        if self.same(from, to) {
            return true;
        }
        match (from, to) {
            (
                Ty::Ref {
                    inner: a,
                    mutable: true,
                },
                Ty::Ref {
                    inner: b,
                    mutable: false,
                },
            )
            | (
                Ty::Slice {
                    elem: a,
                    mutable: true,
                },
                Ty::Slice {
                    elem: b,
                    mutable: false,
                },
            ) => self.same(a, b),
            (Ty::Ref { inner, mutable: m }, Ty::Slice { elem, mutable: n }) => {
                (*m || !*n)
                    && match &**inner {
                        Ty::Array(t, _) | Ty::Vec(t) => self.same(t, elem),
                        _ => false,
                    }
            }
            (Ty::Ref { inner, .. }, Ty::Str) => **inner == Ty::String,
            _ => false,
        }
    }

    /// The fields of a struct.
    pub fn struct_fields(&self, name: &str) -> Option<&'p [Field]> {
        match self.p.type_def(name)? {
            TypeDef::Struct { fields, .. } => Some(fields),
            _ => None,
        }
    }

    /// A method or associated function of a struct.
    pub fn method(&self, ty: &str, name: &str) -> Option<&'p Function> {
        match self.p.type_def(ty)? {
            TypeDef::Struct { methods, .. } => methods.iter().find(|m| m.name == name),
            _ => None,
        }
    }

    /// The struct a receiver of type `ty` designates: `S`, `&S`, `&mut S`.
    pub fn struct_of(&self, ty: &Ty) -> Option<String> {
        match ty {
            Ty::Named(n) => {
                matches!(self.p.type_def(n), Some(TypeDef::Struct { .. })).then(|| n.clone())
            }
            Ty::Ref { inner, .. } => self.struct_of(inner),
            _ => None,
        }
    }

    /// The element type of something a `for` loop or `[]` can go through:
    /// an array, a vector, a slice, or a reference to an array or vector.
    pub fn elem_of(&self, ty: &Ty) -> Option<Ty> {
        match ty {
            Ty::Array(t, _) | Ty::Vec(t) | Ty::Slice { elem: t, .. } => Some((**t).clone()),
            Ty::Ref { inner, .. } => match &**inner {
                Ty::Array(t, _) | Ty::Vec(t) => Some((**t).clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The type of `e`.
    pub fn type_of(&self, e: &Expr) -> TyResult {
        self.infer(e, None)
    }

    /// The type of `e` where a value of type `want` is expected. Only
    /// `Err(e)` needs the expectation (its `Ok` type is not written); the
    /// result is not checked against `want` here.
    pub fn infer(&self, e: &Expr, want: Option<&Ty>) -> TyResult {
        let pos = e.pos;
        match &e.kind {
            ExprKind::Int { value, ty } => {
                if ty.contains(*value) {
                    Ok(Ty::Int(*ty))
                } else {
                    Err(err(
                        pos,
                        "R-CORE-LITERAL",
                        format!("{value} is not a value of {}", ty.rust()),
                    ))
                }
            }
            ExprKind::Bool(_) => Ok(Ty::Bool),
            ExprKind::Str(s) => {
                if s.chars()
                    .all(|c| (' '..='~').contains(&c) || c == '\n' || c == '\t')
                {
                    Ok(Ty::Str)
                } else {
                    Err(err(
                        pos,
                        "R-CORE-STRING",
                        "string literals hold printable ASCII, newline and tab only",
                    ))
                }
            }
            ExprKind::Var(n) => {
                if let Some(l) = self.lookup(n) {
                    Ok(l.ty.clone())
                } else if let Some(t) = self.const_ty(n) {
                    Ok(t.clone())
                } else {
                    Err(err(pos, "R-CORE-NAME", format!("unknown name `{n}`")))
                }
            }
            ExprKind::Unary { op, e: x } => {
                let t = self.type_of(x)?;
                match op {
                    UnOp::Neg => {
                        // `-5` is the literal -5; `-(-5)` negates a literal.
                        if matches!(x.kind, ExprKind::Int { value, .. } if value >= 0) {
                            return Err(err(
                                pos,
                                "R-CORE-LITERAL",
                                "a negative number is a literal, not a negation",
                            ));
                        }
                        match t {
                            Ty::Int(i) if i.signed() => Ok(t),
                            _ => Err(mismatch(pos, "a signed integer", &t)),
                        }
                    }
                    UnOp::BitNot => match t {
                        Ty::Int(_) => Ok(t),
                        _ => Err(mismatch(pos, "an integer", &t)),
                    },
                    UnOp::Not => match t {
                        Ty::Bool => Ok(t),
                        _ => Err(mismatch(pos, "bool", &t)),
                    },
                }
            }
            ExprKind::Binary { op, l, r } => self.binary(pos, *op, l, r),
            ExprKind::Cast { kind, ty, e: x } => {
                let t = self.type_of(x)?;
                let ok = match (kind, &t) {
                    (_, Ty::Int(_)) => true,
                    (CastKind::As, Ty::Bool) => true,
                    (CastKind::As, Ty::Named(n)) => {
                        matches!(self.p.type_def(n), Some(TypeDef::Enum { .. }))
                    }
                    _ => false,
                };
                if ok {
                    Ok(Ty::Int(*ty))
                } else {
                    Err(mismatch(pos, "an integer (or bool or enum for `as`)", &t))
                }
            }
            ExprKind::Call { func, args } => {
                let Some(f) = self.p.function(func) else {
                    return Err(err(
                        pos,
                        "R-CORE-NAME",
                        format!("unknown function `{func}`"),
                    ));
                };
                if f.receiver.is_some() {
                    return Err(err(pos, "R-CORE-CALL", format!("`{func}` is a method")));
                }
                self.call(pos, func, &f.generics, &f.params_ty(), &f.ret, args)
            }
            ExprKind::Builtin { f, args } => match f {
                Builtin::Abort => {
                    if args.is_empty() {
                        Ok(Ty::Unit)
                    } else {
                        Err(err(pos, "R-CORE-CALL", "cb::abort takes no arguments"))
                    }
                }
                Builtin::Print | Builtin::Println => {
                    let [a] = args.as_slice() else {
                        return Err(err(pos, "R-CORE-CALL", "print takes one argument"));
                    };
                    let t = self.type_of(a)?;
                    let printable = |t: &Ty| {
                        matches!(t, Ty::Int(_) | Ty::Bool | Ty::String) || self.is_integer(t)
                    };
                    let ok = match &t {
                        Ty::Str => true,
                        Ty::Ref { inner, .. } => printable(inner),
                        _ => false,
                    };
                    if !ok {
                        return Err(mismatch(
                            a.pos,
                            "a reference to an integer, bool or String, or a &str",
                            &t,
                        ));
                    }
                    if let ExprKind::Borrow { mutable: true, .. } = a.kind {
                        return Err(err(a.pos, "R-CORE-TYPE", "print takes a shared reference"));
                    }
                    Ok(Ty::Unit)
                }
            },
            ExprKind::Method { recv, m, args } => self.method_ty(pos, recv, *m, args),
            ExprKind::Borrow { mutable, e: x } => Ok(Ty::Ref {
                inner: Box::new(self.type_of(x)?),
                mutable: *mutable,
            }),
            ExprKind::Deref(x) => match self.type_of(x)? {
                Ty::Ref { inner, .. } => Ok(*inner),
                t => Err(mismatch(pos, "a reference", &t)),
            },
            ExprKind::Field { e: x, name } => {
                let t = self.type_of(x)?;
                let Some(s) = self.struct_of(&t) else {
                    return Err(mismatch(pos, "a struct", &t));
                };
                let fields = self.struct_fields(&s).unwrap_or(&[]);
                fields
                    .iter()
                    .find(|f| &f.name == name)
                    .map(|f| f.ty.clone())
                    .ok_or_else(|| err(pos, "R-CORE-NAME", format!("`{s}` has no field `{name}`")))
            }
            ExprKind::Index { e: x, idx } => {
                let t = self.type_of(x)?;
                let Some(el) = self.elem_of(&t) else {
                    return Err(mismatch(pos, "an array, vector or slice", &t));
                };
                self.expect(idx, &Ty::Int(Int::Usize))?;
                Ok(el)
            }
            ExprKind::SliceFrom {
                e: x,
                start: n,
                mutable,
            }
            | ExprKind::SliceTo {
                e: x,
                end: n,
                mutable,
            } => {
                let t = self.type_of(x)?;
                let Ty::Slice { elem, mutable: m } = t else {
                    return Err(mismatch(pos, "a slice", &t));
                };
                if *mutable && !m {
                    return Err(err(
                        pos,
                        "R-CORE-MUT",
                        "a mutable subslice of a shared slice",
                    ));
                }
                self.expect(n, &Ty::Int(Int::Usize))?;
                Ok(Ty::Slice {
                    elem,
                    mutable: *mutable,
                })
            }
            ExprKind::Clone(x) => {
                // Through a reference the core writes `Clone(Deref(r))`.
                let t = self.type_of(x)?;
                if self.is_copy(&t) {
                    Err(err(
                        pos,
                        "R-CORE-CLONE",
                        format!("`.clone()` of a `Copy` type ({})", show(&t)),
                    ))
                } else if !self.is_clone(&t) {
                    Err(err(
                        pos,
                        "R-CORE-CLONE",
                        format!("{} cannot be cloned on both sides", show(&t)),
                    ))
                } else {
                    Ok(t)
                }
            }
            ExprKind::Move(x) => {
                let t = self.type_of(x)?;
                if self.is_copy(&t) || t.is_view() {
                    Err(err(
                        pos,
                        "R-CORE-MOVE",
                        format!("a move of a `Copy` value ({})", show(&t)),
                    ))
                } else {
                    Ok(t)
                }
            }
            ExprKind::StructLit { name, fields } => {
                let Some(decl) = self.struct_fields(name) else {
                    return Err(err(pos, "R-CORE-NAME", format!("unknown struct `{name}`")));
                };
                let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
                let want: Vec<&str> = decl.iter().map(|f| f.name.as_str()).collect();
                if names != want {
                    return Err(err(
                        pos,
                        "R-CORE-TYPE",
                        format!(
                            "`{name}` literal must list the fields {} in declaration order",
                            want.join(", ")
                        ),
                    ));
                }
                for ((_, v), f) in fields.iter().zip(decl) {
                    self.expect(v, &f.ty)?;
                }
                Ok(Ty::Named(name.clone()))
            }
            ExprKind::ArrayLit { elem, elems } => {
                if elems.is_empty() {
                    return Err(err(pos, "R-CORE-TYPE", "an array literal is never empty"));
                }
                for x in elems {
                    self.expect(x, elem)?;
                }
                Ok(Ty::Array(
                    Box::new(elem.clone()),
                    Len::Lit(elems.len() as u64),
                ))
            }
            ExprKind::ArrayRepeat { elem, value, len } => {
                self.expect(value, elem)?;
                if !self.is_copy(elem) {
                    return Err(err(pos, "R-CORE-TYPE", "`[x; N]` needs a `Copy` element"));
                }
                if self.len_value(len).is_none() {
                    return Err(err(pos, "R-CORE-NAME", "unknown array length constant"));
                }
                Ok(Ty::Array(Box::new(elem.clone()), len.clone()))
            }
            ExprKind::VecLit { elem, elems } => {
                for x in elems {
                    self.expect(x, elem)?;
                }
                Ok(Ty::Vec(Box::new(elem.clone())))
            }
            ExprKind::VecRepeat { elem, value, count } => {
                self.expect(value, elem)?;
                self.expect(count, &Ty::Int(Int::Usize))?;
                if !self.is_clone(elem) {
                    return Err(err(
                        pos,
                        "R-CORE-TYPE",
                        "`vec![x; n]` needs a clonable element",
                    ));
                }
                Ok(Ty::Vec(Box::new(elem.clone())))
            }
            ExprKind::StringFrom(x) => {
                self.expect(x, &Ty::Str)?;
                Ok(Ty::String)
            }
            ExprKind::None_(t) => match t {
                Ty::Option(_) => Ok(t.clone()),
                _ => Err(err(pos, "R-CORE-TYPE", "`None` records an Option type")),
            },
            ExprKind::Some_(x) => {
                let w = match want {
                    Some(Ty::Option(t)) => Some(&**t),
                    _ => None,
                };
                Ok(Ty::Option(Box::new(self.infer(x, w)?)))
            }
            ExprKind::Variant { enum_name, variant } => match self.p.type_def(enum_name) {
                Some(TypeDef::Enum { variants, .. }) => {
                    if variants.iter().any(|(v, _)| v == variant) {
                        Ok(Ty::Named(enum_name.clone()))
                    } else {
                        Err(err(
                            pos,
                            "R-CORE-NAME",
                            format!("`{enum_name}` has no variant `{variant}`"),
                        ))
                    }
                }
                _ => Err(err(
                    pos,
                    "R-CORE-NAME",
                    format!("unknown enum `{enum_name}`"),
                )),
            },
            ExprKind::Cond { c, t, f } => {
                self.expect(c, &Ty::Bool)?;
                let a = self.infer(t, want)?;
                let b = self.infer(f, Some(want.unwrap_or(&a)))?;
                if self.same(&a, &b) {
                    Ok(a)
                } else {
                    Err(err(
                        f.pos,
                        "R-CORE-TYPE",
                        format!("branches have types {} and {}", show(&a), show(&b)),
                    ))
                }
            }
            ExprKind::MethodCall { recv, method, args } => {
                let t = self.type_of(recv)?;
                let Some(s) = self.struct_of(&t) else {
                    return Err(mismatch(recv.pos, "a struct", &t));
                };
                let Some(f) = self.method(&s, method) else {
                    return Err(err(
                        pos,
                        "R-CORE-NAME",
                        format!("`{s}` has no method `{method}`"),
                    ));
                };
                if f.receiver.is_none() {
                    return Err(err(
                        pos,
                        "R-CORE-CALL",
                        format!("`{s}::{method}` is an associated function"),
                    ));
                }
                self.call(pos, method, &f.generics, &f.params_ty(), &f.ret, args)
            }
            ExprKind::AssocCall { ty, func, args } => {
                let Some(f) = self.method(ty, func) else {
                    return Err(err(
                        pos,
                        "R-CORE-NAME",
                        format!("`{ty}` has no function `{func}`"),
                    ));
                };
                if f.receiver.is_some() {
                    return Err(err(
                        pos,
                        "R-CORE-CALL",
                        format!("`{ty}::{func}` is a method"),
                    ));
                }
                self.call(pos, func, &f.generics, &f.params_ty(), &f.ret, args)
            }
            ExprKind::SelfRef => match &self.self_ty {
                Some((s, r)) => Ok(Ty::Ref {
                    inner: Box::new(Ty::Named(s.clone())),
                    mutable: *r == Receiver::Mut,
                }),
                None => Err(err(pos, "R-CORE-SELF", "`self` outside a method")),
            },
            ExprKind::Unbox(x) => {
                // A Box, or (from C++ `r->f` on a `const std::unique_ptr&`)
                // a reference to one.
                let t = self.type_of(x)?;
                let boxed = match &t {
                    Ty::Ref { inner, .. } => &**inner,
                    t => t,
                };
                match boxed {
                    Ty::Boxed(b) => Ok((**b).clone()),
                    _ => Err(mismatch(pos, "a Box", &t)),
                }
            }
            ExprKind::BoxNew { ty, e: x } => {
                self.expect(x, ty)?;
                Ok(Ty::Boxed(Box::new(ty.clone())))
            }
            ExprKind::Ok_ { ty, e: x } => match ty {
                Ty::Result(t, _) => {
                    self.expect(x, t)?;
                    Ok(ty.clone())
                }
                _ => Err(err(pos, "R-CORE-TYPE", "`Ok` records a Result type")),
            },
            ExprKind::Err_(x) => match want {
                Some(w @ Ty::Result(_, er)) => {
                    self.expect(x, er)?;
                    Ok(w.clone())
                }
                _ => Err(err(
                    pos,
                    "R-CORE-TYPE",
                    "`Err(e)` only where a Result type is expected",
                )),
            },
            ExprKind::SumLit { sum, variant, e: x } => match self.p.type_def(sum) {
                Some(TypeDef::Sum { variants, .. }) if variants.contains(variant) => {
                    self.expect(x, &Ty::Named(variant.clone()))?;
                    Ok(Ty::Named(sum.clone()))
                }
                Some(TypeDef::Sum { .. }) => Err(err(
                    pos,
                    "R-CORE-NAME",
                    format!("`{sum}` has no variant `{variant}`"),
                )),
                _ => Err(err(pos, "R-CORE-NAME", format!("unknown sum type `{sum}`"))),
            },
            ExprKind::Closure { .. } => Ok(Ty::Closure),
            ExprKind::CallLocal { func, args } => {
                let Some(Local {
                    closure: Some((params, ret)),
                    ..
                }) = self.lookup(func)
                else {
                    return Err(err(
                        pos,
                        "R-CORE-NAME",
                        format!("`{func}` is not a closure"),
                    ));
                };
                self.call(pos, func, &[], params, ret, args)
            }
        }
    }

    /// Checks that `e` has type `t` exactly.
    pub fn expect(&self, e: &Expr, t: &Ty) -> Result<(), TypeError> {
        let got = self.infer(e, Some(t))?;
        if self.same(&got, t) {
            Ok(())
        } else {
            Err(err(
                e.pos,
                "R-CORE-TYPE",
                format!("expected {}, found {}", show(t), show(&got)),
            ))
        }
    }

    fn binary(&self, pos: Pos, op: BinOp, l: &Expr, r: &Expr) -> TyResult {
        let a = self.type_of(l)?;
        let b = self.infer(r, Some(&a))?;
        let same = || -> Result<(), TypeError> {
            if self.same(&a, &b) {
                Ok(())
            } else {
                Err(err(
                    pos,
                    "R-CORE-TYPE",
                    format!(
                        "operands of `{}` have types {} and {}",
                        op.token(),
                        show(&a),
                        show(&b)
                    ),
                ))
            }
        };
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                same()?;
                if self.is_integer(&a) {
                    Ok(a)
                } else {
                    Err(mismatch(l.pos, "an integer", &a))
                }
            }
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
                same()?;
                match a {
                    Ty::Int(_) => Ok(a),
                    _ => Err(mismatch(l.pos, "an integer", &a)),
                }
            }
            BinOp::Shl | BinOp::Shr => match (&a, &b) {
                (Ty::Int(_), Ty::Int(_)) => Ok(a),
                (Ty::Int(_), _) => Err(mismatch(r.pos, "an integer", &b)),
                _ => Err(mismatch(l.pos, "an integer", &a)),
            },
            BinOp::Eq | BinOp::Ne => {
                same()?;
                let ok = match &a {
                    Ty::Int(_) | Ty::Bool | Ty::Str | Ty::String => true,
                    Ty::Named(n) => matches!(self.p.type_def(n), Some(TypeDef::Enum { .. })),
                    t => self.is_integer(t),
                };
                if ok {
                    Ok(Ty::Bool)
                } else {
                    Err(mismatch(
                        l.pos,
                        "an integer, bool, enum, &str or String",
                        &a,
                    ))
                }
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                same()?;
                if self.is_integer(&a) {
                    Ok(Ty::Bool)
                } else {
                    Err(mismatch(l.pos, "an integer", &a))
                }
            }
            BinOp::And | BinOp::Or => {
                same()?;
                if a == Ty::Bool {
                    Ok(Ty::Bool)
                } else {
                    Err(mismatch(l.pos, "bool", &a))
                }
            }
        }
    }

    /// Checks the arguments of a call against parameter types (with type
    /// parameters inferred from the arguments) and gives the return type.
    fn call(
        &self,
        pos: Pos,
        name: &str,
        generics: &[(String, Vec<Bound>)],
        params: &[Ty],
        ret: &Ty,
        args: &[Expr],
    ) -> TyResult {
        if params.len() != args.len() {
            return Err(err(
                pos,
                "R-CORE-CALL",
                format!(
                    "`{name}` takes {} argument(s), {} given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut subst: Vec<(String, Ty)> = Vec::new();
        for (a, p) in args.iter().zip(params) {
            let pt = subst_ty(p, &subst);
            let t = self.infer(a, Some(&pt))?;
            if has_param(&pt, generics) {
                if !self.unify(&pt, &t, generics, &mut subst) {
                    return Err(err(
                        a.pos,
                        "R-CORE-TYPE",
                        format!("expected {}, found {}", show(&pt), show(&t)),
                    ));
                }
                continue;
            }
            if !self.coerces(&t, &pt) {
                return Err(err(
                    a.pos,
                    "R-CORE-TYPE",
                    format!("expected {}, found {}", show(&pt), show(&t)),
                ));
            }
            if let ExprKind::Borrow { mutable, .. } = a.kind {
                let target = match &pt {
                    Ty::Ref { mutable, .. } | Ty::Slice { mutable, .. } => *mutable,
                    _ => false,
                };
                if mutable != target {
                    return Err(err(
                        a.pos,
                        "R-CORE-TYPE",
                        format!(
                            "expected {}, found a borrow `&{}`",
                            show(&pt),
                            if mutable { "mut" } else { "" }
                        ),
                    ));
                }
            }
        }
        for (g, bounds) in generics {
            let Some((_, t)) = subst.iter().find(|(n, _)| n == g) else {
                return Err(err(
                    pos,
                    "R-CORE-GENERIC",
                    format!("type parameter `{g}` of `{name}` is not inferred from the arguments"),
                ));
            };
            for b in bounds {
                let ok = match b {
                    Bound::Integer => self.is_integer(t),
                    Bound::Copy => self.is_copy(t),
                };
                if !ok {
                    return Err(err(
                        pos,
                        "R-CORE-GENERIC",
                        format!("{} does not satisfy the bound {b:?} of `{g}`", show(t)),
                    ));
                }
            }
        }
        Ok(subst_ty(ret, &subst))
    }

    fn unify(
        &self,
        p: &Ty,
        a: &Ty,
        generics: &[(String, Vec<Bound>)],
        subst: &mut Vec<(String, Ty)>,
    ) -> bool {
        match (p, a) {
            (Ty::Param(n), _) if generics.iter().any(|(g, _)| g == n) => {
                if let Some((_, t)) = subst.iter().find(|(g, _)| g == n) {
                    return self.same(t, a);
                }
                if a.is_view() || matches!(a, Ty::Unit | Ty::Closure) {
                    return false;
                }
                subst.push((n.clone(), a.clone()));
                true
            }
            (
                Ty::Ref {
                    inner: x,
                    mutable: m,
                },
                Ty::Ref {
                    inner: y,
                    mutable: n,
                },
            )
            | (
                Ty::Slice {
                    elem: x,
                    mutable: m,
                },
                Ty::Slice {
                    elem: y,
                    mutable: n,
                },
            ) => m == n && self.unify(x, y, generics, subst),
            (Ty::Option(x), Ty::Option(y))
            | (Ty::Vec(x), Ty::Vec(y))
            | (Ty::Boxed(x), Ty::Boxed(y)) => self.unify(x, y, generics, subst),
            (Ty::Array(x, l), Ty::Array(y, m)) => {
                self.len_value(l) == self.len_value(m) && self.unify(x, y, generics, subst)
            }
            (Ty::Result(x, e), Ty::Result(y, f)) => {
                self.unify(x, y, generics, subst) && self.unify(e, f, generics, subst)
            }
            _ => self.same(p, a),
        }
    }

    fn method_ty(&self, pos: Pos, recv: &Expr, m: Method, args: &[Expr]) -> TyResult {
        let rt = self.type_of(recv)?;
        // Most built-in methods auto-reference their receiver, so `r.len()`
        // on `r: &Vec<T>` is the length of the vector.
        let base = match &rt {
            Ty::Ref { inner, .. } => (**inner).clone(),
            t => t.clone(),
        };
        let nargs = |n: usize| -> Result<(), TypeError> {
            if args.len() == n {
                Ok(())
            } else {
                Err(err(
                    pos,
                    "R-CORE-CALL",
                    format!("{m:?} takes {n} argument(s), {} given", args.len()),
                ))
            }
        };
        match m {
            Method::WrappingAdd | Method::WrappingSub | Method::WrappingMul => {
                nargs(1)?;
                let Ty::Int(_) = rt else {
                    return Err(mismatch(recv.pos, "an integer", &rt));
                };
                self.expect(&args[0], &rt)?;
                Ok(rt)
            }
            Method::WrappingNeg => {
                nargs(0)?;
                match rt {
                    Ty::Int(_) => Ok(rt),
                    _ => Err(mismatch(recv.pos, "an integer", &rt)),
                }
            }
            Method::Len | Method::IsEmpty => {
                nargs(0)?;
                let ok = matches!(
                    rt,
                    Ty::Array(..) | Ty::Vec(_) | Ty::Slice { .. } | Ty::Str | Ty::String
                ) || matches!(&rt, Ty::Ref { inner, .. } if matches!(**inner, Ty::Array(..) | Ty::Vec(_) | Ty::String));
                if !ok {
                    return Err(mismatch(recv.pos, "an array, vector, slice or string", &rt));
                }
                Ok(if m == Method::Len {
                    Ty::Int(Int::Usize)
                } else {
                    Ty::Bool
                })
            }
            Method::Push => {
                nargs(1)?;
                let Ty::Vec(el) = base else {
                    return Err(mismatch(recv.pos, "a Vec", &rt));
                };
                self.expect(&args[0], &el)?;
                Ok(Ty::Unit)
            }
            Method::PopBack => {
                nargs(0)?;
                match base {
                    Ty::Vec(_) => Ok(Ty::Unit),
                    _ => Err(mismatch(recv.pos, "a Vec", &rt)),
                }
            }
            Method::Clear => {
                nargs(0)?;
                match base {
                    Ty::Vec(_) | Ty::String => Ok(Ty::Unit),
                    _ => Err(mismatch(recv.pos, "a Vec or String", &rt)),
                }
            }
            Method::IsSome => {
                nargs(0)?;
                match base {
                    Ty::Option(_) => Ok(Ty::Bool),
                    _ => Err(mismatch(recv.pos, "an Option", &rt)),
                }
            }
            Method::IsOk => {
                nargs(0)?;
                match base {
                    Ty::Result(..) => Ok(Ty::Bool),
                    _ => Err(mismatch(recv.pos, "a Result", &rt)),
                }
            }
            Method::Unwrap | Method::UnwrapOr => {
                nargs(usize::from(m == Method::UnwrapOr))?;
                let payload = match &base {
                    Ty::Option(t) => (**t).clone(),
                    Ty::Result(t, e) if m == Method::Unwrap => {
                        if !self.is_copy(e) {
                            return Err(err(
                                pos,
                                "R-CORE-UNWRAP",
                                "`unwrap` of a Result whose error type is not `Copy`",
                            ));
                        }
                        (**t).clone()
                    }
                    _ => return Err(mismatch(recv.pos, "an Option", &rt)),
                };
                if !self.is_copy(&payload) {
                    return Err(err(
                        pos,
                        "R-CORE-UNWRAP",
                        format!("`{m:?}` of a non-`Copy` payload ({})", show(&payload)),
                    ));
                }
                if m == Method::UnwrapOr {
                    self.expect(&args[0], &payload)?;
                }
                Ok(payload)
            }
            Method::UnwrapErr => {
                nargs(0)?;
                let Ty::Result(t, e) = base else {
                    return Err(mismatch(recv.pos, "a Result", &rt));
                };
                if !self.is_copy(&e) || !self.is_copy(&t) {
                    return Err(err(
                        pos,
                        "R-CORE-UNWRAP",
                        "`unwrap_err` of a Result whose types are not `Copy`",
                    ));
                }
                Ok(*e)
            }
            Method::PushStr => {
                nargs(1)?;
                if base != Ty::String {
                    return Err(mismatch(recv.pos, "a String", &rt));
                }
                let t = self.type_of(&args[0])?;
                if !self.coerces(&t, &Ty::Str) {
                    return Err(mismatch(args[0].pos, "&str", &t));
                }
                if let ExprKind::Borrow { mutable: true, .. } = args[0].kind {
                    return Err(err(
                        args[0].pos,
                        "R-CORE-TYPE",
                        "push_str takes a shared borrow",
                    ));
                }
                Ok(Ty::Unit)
            }
            Method::AsStr => {
                nargs(0)?;
                if base != Ty::String {
                    return Err(mismatch(recv.pos, "a String", &rt));
                }
                Ok(Ty::Str)
            }
        }
    }
}

fn mismatch(pos: Pos, want: &str, got: &Ty) -> TypeError {
    err(
        pos,
        "R-CORE-TYPE",
        format!("expected {want}, found {}", show(got)),
    )
}

/// True when `t` mentions one of the type parameters.
fn has_param(t: &Ty, generics: &[(String, Vec<Bound>)]) -> bool {
    match t {
        Ty::Param(n) => generics.iter().any(|(g, _)| g == n),
        Ty::Array(x, _)
        | Ty::Option(x)
        | Ty::Vec(x)
        | Ty::Boxed(x)
        | Ty::Slice { elem: x, .. }
        | Ty::Ref { inner: x, .. } => has_param(x, generics),
        Ty::Result(x, e) => has_param(x, generics) || has_param(e, generics),
        _ => false,
    }
}

/// `t` with the type parameters in `subst` replaced.
pub fn subst_ty(t: &Ty, subst: &[(String, Ty)]) -> Ty {
    let b = |x: &Ty| Box::new(subst_ty(x, subst));
    match t {
        Ty::Param(n) => subst
            .iter()
            .find(|(g, _)| g == n)
            .map_or_else(|| t.clone(), |(_, s)| s.clone()),
        Ty::Array(x, l) => Ty::Array(b(x), l.clone()),
        Ty::Option(x) => Ty::Option(b(x)),
        Ty::Vec(x) => Ty::Vec(b(x)),
        Ty::Boxed(x) => Ty::Boxed(b(x)),
        Ty::Slice { elem, mutable } => Ty::Slice {
            elem: b(elem),
            mutable: *mutable,
        },
        Ty::Ref { inner, mutable } => Ty::Ref {
            inner: b(inner),
            mutable: *mutable,
        },
        Ty::Result(x, e) => Ty::Result(b(x), b(e)),
        _ => t.clone(),
    }
}

/// A type in Rust spelling, for messages.
pub fn show(t: &Ty) -> String {
    match t {
        Ty::Unit => "()".into(),
        Ty::Bool => "bool".into(),
        Ty::Int(i) => i.rust().into(),
        Ty::Str => "&str".into(),
        Ty::String => "String".into(),
        Ty::Array(x, Len::Lit(n)) => format!("[{}; {n}]", show(x)),
        Ty::Array(x, Len::Const(c)) => format!("[{}; {c}]", show(x)),
        Ty::Slice { elem, mutable } => {
            format!("&{}[{}]", if *mutable { "mut " } else { "" }, show(elem))
        }
        Ty::Ref { inner, mutable } => {
            format!("&{}{}", if *mutable { "mut " } else { "" }, show(inner))
        }
        Ty::Option(x) => format!("Option<{}>", show(x)),
        Ty::Vec(x) => format!("Vec<{}>", show(x)),
        Ty::Named(n) | Ty::Param(n) => n.clone(),
        Ty::Boxed(x) => format!("Box<{}>", show(x)),
        Ty::Result(x, e) => format!("Result<{}, {}>", show(x), show(e)),
        Ty::Closure => "a closure".into(),
    }
}

/// Parameter types of a function.
trait ParamsTy {
    fn params_ty(&self) -> Vec<Ty>;
}

impl ParamsTy for Function {
    fn params_ty(&self) -> Vec<Ty> {
        self.params.iter().map(|p| p.ty.clone()).collect()
    }
}
