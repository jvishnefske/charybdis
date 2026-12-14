//! The walk over clang's JSON AST: declarations, and the state the
//! statement and expression walks share (`stmt.rs`, `expr.rs`).

use super::json::{flag, inner, kind, pos, qual, s};
use super::types::{self, NameKind};
use crate::core::*;
use crate::Finding;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The signature of a function or method of the program.
#[derive(Clone, Debug)]
pub struct Sig {
    pub params: Vec<Ty>,
    pub ret: Ty,
    pub receiver: Option<Receiver>,
}

/// A variable in scope.
#[derive(Clone, Debug)]
pub struct Local {
    pub ty: Ty,
}

/// What a `break` would leave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ctx {
    Loop,
    Switch,
}

pub struct Walker<'a> {
    /// The name findings carry.
    pub file: &'a str,
    /// The path clang knew the main file by.
    pub main: &'a str,
    /// The source lines.
    pub lines: Vec<&'a str>,
    pub findings: Vec<Finding>,
    /// Types of the program, for `is_copy` and field lookups (methods
    /// are not filled in).
    pub prog: Program,
    pub type_names: BTreeSet<String>,
    pub consts: BTreeMap<String, Ty>,
    pub fns: BTreeMap<String, Sig>,
    /// `(struct, method)` to signature.
    pub methods: BTreeMap<(String, String), Sig>,
    /// Closure locals to their signatures.
    pub closures: BTreeMap<String, Sig>,
    /// Variables whose declaration was reported: their uses are not
    /// reported again.
    pub poisoned: BTreeSet<String>,
    // Per function.
    pub scopes: Vec<Vec<(String, Local)>>,
    pub ret: Ty,
    pub self_ty: Option<(String, Receiver)>,
    pub generics: Vec<String>,
    pub ctx: Vec<Ctx>,
}

pub type R<T> = Option<T>;

impl<'a> Walker<'a> {
    pub fn new(file: &'a str, main: &'a str, src: &'a str) -> Self {
        Walker {
            file,
            main,
            lines: src.lines().collect(),
            findings: Vec::new(),
            prog: Program::default(),
            type_names: BTreeSet::new(),
            consts: BTreeMap::new(),
            fns: BTreeMap::new(),
            methods: BTreeMap::new(),
            closures: BTreeMap::new(),
            poisoned: BTreeSet::new(),
            scopes: Vec::new(),
            ret: Ty::Unit,
            self_ty: None,
            generics: Vec::new(),
            ctx: Vec::new(),
        }
    }

    /// Records a finding at `p` and returns `None`, for `?`.
    pub fn fail<T>(&mut self, p: Pos, rule: &str, msg: impl Into<String>) -> R<T> {
        self.findings.push(crate::finding(self.file, p, rule, msg));
        None
    }

    /// Records a finding at node `v`.
    pub fn fail_at<T>(&mut self, v: &Value, rule: &str, msg: impl Into<String>) -> R<T> {
        self.fail(pos(v), rule, msg)
    }

    /// The source text from the start of node `v` to the end of its line.
    pub fn text_at(&self, v: &Value) -> &'a str {
        let p = pos(v);
        self.text_from(p.line, p.col)
    }

    pub fn text_from(&self, line: u32, col: u32) -> &'a str {
        let Some(l) = self.lines.get((line as usize).wrapping_sub(1)) else {
            return "";
        };
        l.get((col as usize).saturating_sub(1)..).unwrap_or("")
    }

    fn name_kind(&self, n: &str) -> Option<NameKind> {
        if self.generics.iter().any(|g| g == n) {
            Some(NameKind::Param)
        } else if self.type_names.contains(n) {
            Some(NameKind::Type)
        } else {
            None
        }
    }

    /// Parses a spelled type; a finding at `v` when it is outside S.
    pub fn ty_spelled(&mut self, spelled: &str, v: &Value) -> R<(Ty, bool)> {
        let names = |n: &str| self.name_kind(n);
        match types::parse(spelled, &names) {
            Ok(t) => Some(t),
            Err((rule, msg)) => self.fail_at(v, rule, msg),
        }
    }

    /// The declared type of a declaration node, `auto` detected from the
    /// source text (clang prints the deduced type).
    pub fn decl_ty(&mut self, v: &Value) -> R<(Ty, bool)> {
        if self.spells_auto(v) {
            return self.fail_at(
                v,
                "R-CXX-AUTO",
                "spell the type: `auto` is not in the subset",
            );
        }
        let q = qual(v).to_string();
        self.ty_spelled(&q, v)
    }

    /// True when the declaration's text, before its name, says `auto`.
    pub fn spells_auto(&self, v: &Value) -> bool {
        let name = s(v, "name").unwrap_or("");
        let words: Vec<&str> = self
            .text_at(v)
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|w| !w.is_empty())
            .collect();
        words
            .iter()
            .take_while(|w| **w != name)
            .any(|w| *w == "auto" || *w == "decltype")
    }

    // ---- scopes ----------------------------------------------------------

    pub fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    pub fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub fn bind(&mut self, name: &str, ty: Ty) {
        if let Some(s) = self.scopes.last_mut() {
            s.push((name.to_string(), Local { ty }));
        }
    }

    pub fn lookup(&self, name: &str) -> Option<&Local> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.iter().rev().find(|(n, _)| n == name).map(|(_, l)| l))
    }

    /// The type of a variable: a local, a parameter or a constant.
    pub fn var_ty(&self, name: &str) -> Option<Ty> {
        self.lookup(name)
            .map(|l| l.ty.clone())
            .or_else(|| self.consts.get(name).cloned())
    }

    pub fn is_local(&self, name: &str) -> bool {
        self.lookup(name).is_some()
    }

    // ---- types of expressions ------------------------------------------

    pub fn fields(&self, s: &str) -> Option<&[Field]> {
        match self.prog.type_def(s) {
            Some(TypeDef::Struct { fields, .. }) => Some(fields),
            _ => None,
        }
    }

    pub fn is_copy(&self, t: &Ty) -> bool {
        is_copy(&self.prog, t)
    }

    /// The struct name behind a type, through references and boxes.
    pub fn struct_of(t: &Ty) -> Option<&str> {
        match t {
            Ty::Ref { inner, .. } | Ty::Boxed(inner) => Self::struct_of(inner),
            Ty::Named(n) => Some(n),
            _ => None,
        }
    }

    /// `t` without an outer reference.
    pub fn unref(t: Ty) -> Ty {
        match t {
            Ty::Ref { inner, .. } => *inner,
            t => t,
        }
    }

    /// The type of a core expression, where it can be told.
    pub fn ty_of(&self, e: &Expr) -> Option<Ty> {
        Some(match &e.kind {
            ExprKind::Int { ty, .. } => Ty::Int(*ty),
            ExprKind::Bool(_) => Ty::Bool,
            ExprKind::Str(_) => Ty::Str,
            ExprKind::Var(n) => self.var_ty(n)?,
            ExprKind::Unary { op: UnOp::Not, .. } => Ty::Bool,
            ExprKind::Unary { e, .. } => self.ty_of(e)?,
            ExprKind::Binary { op, l, .. } => {
                if op.is_helper() {
                    self.ty_of(l)?
                } else {
                    Ty::Bool
                }
            }
            ExprKind::Cast { ty, .. } => Ty::Int(*ty),
            ExprKind::Call { func, .. } => self.fns.get(func)?.ret.clone(),
            ExprKind::Builtin { .. } => Ty::Unit,
            ExprKind::Method { recv, m, .. } => {
                let r = Self::unref(self.ty_of(recv)?);
                match m {
                    Method::WrappingAdd
                    | Method::WrappingSub
                    | Method::WrappingMul
                    | Method::WrappingNeg => r,
                    Method::Len => Ty::Int(Int::Usize),
                    Method::IsEmpty | Method::IsSome | Method::IsOk => Ty::Bool,
                    Method::Push | Method::PopBack | Method::Clear | Method::PushStr => Ty::Unit,
                    Method::Unwrap | Method::UnwrapOr => match r {
                        Ty::Option(t) | Ty::Result(t, _) => *t,
                        _ => return None,
                    },
                    Method::UnwrapErr => match r {
                        Ty::Result(_, e) => *e,
                        _ => return None,
                    },
                    Method::AsStr => Ty::Str,
                }
            }
            ExprKind::Borrow { mutable, e } => Ty::Ref {
                inner: Box::new(self.ty_of(e)?),
                mutable: *mutable,
            },
            ExprKind::Deref(e) => match self.ty_of(e)? {
                Ty::Ref { inner, .. } => *inner,
                _ => return None,
            },
            ExprKind::Field { e, name } => {
                let s = Self::struct_of(&self.ty_of(e)?)?.to_string();
                self.fields(&s)?
                    .iter()
                    .find(|f| f.name == *name)?
                    .ty
                    .clone()
            }
            ExprKind::Index { e, .. } => match Self::unref(self.ty_of(e)?) {
                Ty::Array(t, _) | Ty::Vec(t) | Ty::Slice { elem: t, .. } => *t,
                _ => return None,
            },
            ExprKind::SliceFrom { e, mutable, .. } | ExprKind::SliceTo { e, mutable, .. } => {
                match Self::unref(self.ty_of(e)?) {
                    Ty::Array(t, _) | Ty::Vec(t) | Ty::Slice { elem: t, .. } => Ty::Slice {
                        elem: t,
                        mutable: *mutable,
                    },
                    _ => return None,
                }
            }
            ExprKind::Clone(e) | ExprKind::Move(e) => self.ty_of(e)?,
            ExprKind::StructLit { name, .. } => Ty::Named(name.clone()),
            ExprKind::ArrayLit { elem, elems } => {
                Ty::Array(Box::new(elem.clone()), Len::Lit(elems.len() as u64))
            }
            ExprKind::ArrayRepeat { elem, len, .. } => {
                Ty::Array(Box::new(elem.clone()), len.clone())
            }
            ExprKind::VecLit { elem, .. } | ExprKind::VecRepeat { elem, .. } => {
                Ty::Vec(Box::new(elem.clone()))
            }
            ExprKind::StringFrom(_) => Ty::String,
            ExprKind::None_(t) => t.clone(),
            ExprKind::Some_(e) => Ty::Option(Box::new(self.ty_of(e)?)),
            ExprKind::Variant { enum_name, .. } => Ty::Named(enum_name.clone()),
            ExprKind::Cond { t, .. } => self.ty_of(t)?,
            ExprKind::MethodCall { recv, method, .. } => {
                let s = Self::struct_of(&self.ty_of(recv)?)?.to_string();
                self.methods.get(&(s, method.clone()))?.ret.clone()
            }
            ExprKind::AssocCall { ty, func, .. } => {
                self.methods.get(&(ty.clone(), func.clone()))?.ret.clone()
            }
            ExprKind::SelfRef => {
                let (s, r) = self.self_ty.clone()?;
                Ty::Ref {
                    inner: Box::new(Ty::Named(s)),
                    mutable: r == Receiver::Mut,
                }
            }
            ExprKind::Unbox(b) => match Self::unref(self.ty_of(b)?) {
                Ty::Boxed(t) => *t,
                _ => return None,
            },
            ExprKind::BoxNew { ty, .. } => Ty::Boxed(Box::new(ty.clone())),
            ExprKind::Ok_ { ty, .. } => ty.clone(),
            ExprKind::Err_(_) => return None,
            ExprKind::SumLit { sum, .. } => Ty::Named(sum.clone()),
            ExprKind::Closure { .. } => Ty::Closure,
            ExprKind::CallLocal { .. } => return None,
        })
    }

    /// True when two types are the same for the subset, an array length
    /// written as a constant matching any length.
    pub fn same_ty(a: &Ty, b: &Ty) -> bool {
        match (a, b) {
            (Ty::Array(x, l1), Ty::Array(y, l2)) => {
                Self::same_ty(x, y)
                    && (matches!(l1, Len::Const(_)) || matches!(l2, Len::Const(_)) || l1 == l2)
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
            ) => m == n && Self::same_ty(x, y),
            (
                Ty::Ref {
                    inner: x,
                    mutable: m,
                },
                Ty::Ref {
                    inner: y,
                    mutable: n,
                },
            ) => m == n && Self::same_ty(x, y),
            (Ty::Option(x), Ty::Option(y))
            | (Ty::Vec(x), Ty::Vec(y))
            | (Ty::Boxed(x), Ty::Boxed(y)) => Self::same_ty(x, y),
            (Ty::Result(x, e), Ty::Result(y, f)) => Self::same_ty(x, y) && Self::same_ty(e, f),
            _ => a == b,
        }
    }

    // ---- declarations ----------------------------------------------------

    /// True for a declaration the program wrote (not implicit, in the main
    /// file).
    pub fn is_own(&self, d: &Value) -> bool {
        !flag(d, "isImplicit") && super::json::file(d) == self.main
    }

    /// The return type part of a function type spelling
    /// `R (A, B) const noexcept`.
    pub fn split_fn_type(t: &str) -> (&str, &str) {
        // `auto (A) const -> R`: a trailing return type.
        if let Some(rest) = t.strip_prefix("auto (") {
            if let Some(i) = rest.rfind(" -> ") {
                return (rest[i + 4..].trim(), &t[..t.len() - rest.len() + i]);
            }
        }
        let mut depth = 0i32;
        for (i, c) in t.char_indices() {
            match c {
                '<' => depth += 1,
                '>' => depth -= 1,
                '(' if depth == 0 => return (t[..i].trim(), &t[i..]),
                _ => {}
            }
        }
        (t, "")
    }

    /// First pass: names of types, then constants, struct fields and
    /// function signatures, so items may come in any order.
    pub fn prepass(&mut self, decls: &[&Value]) {
        for d in decls {
            match kind(d) {
                "CXXRecordDecl" | "EnumDecl" | "TypeAliasDecl" => {
                    if let Some(n) = s(d, "name") {
                        self.type_names.insert(n.to_string());
                    }
                }
                _ => {}
            }
        }
        for d in decls {
            match kind(d) {
                "VarDecl" if flag(d, "constexpr") => {
                    let q = qual(d).to_string();
                    let names = |n: &str| self.name_kind(n);
                    if let (Some(n), Ok((t, _))) = (s(d, "name"), types::parse(&q, &names)) {
                        self.consts.insert(n.to_string(), t);
                    }
                }
                "EnumDecl" => {
                    if let (Some(n), Some(r)) = (
                        s(d, "name"),
                        d.get("fixedUnderlyingType")
                            .and_then(|t| s(t, "qualType"))
                            .and_then(Int::from_cxx),
                    ) {
                        self.prog.types.push(TypeDef::Enum {
                            name: n.to_string(),
                            repr: r,
                            variants: Vec::new(),
                            pos: Pos::default(),
                        });
                    }
                }
                "TypeAliasDecl" => {
                    if let (Some(n), Some(vs)) =
                        (s(d, "name"), types::variant_alternatives(qual(d)))
                    {
                        self.prog.types.push(TypeDef::Sum {
                            name: n.to_string(),
                            variants: vs,
                            pos: Pos::default(),
                        });
                    }
                }
                _ => {}
            }
        }
        for d in decls {
            if kind(d) == "CXXRecordDecl" && flag(d, "completeDefinition") {
                let Some(name) = s(d, "name") else { continue };
                let mut fields = Vec::new();
                let mut drop = None;
                for m in inner(d) {
                    match kind(m) {
                        "FieldDecl" => {
                            let q = qual(m).to_string();
                            let names = |n: &str| self.name_kind(n);
                            if let Ok((t, _)) = types::parse(&q, &names) {
                                fields.push(Field {
                                    name: s(m, "name").unwrap_or("").to_string(),
                                    ty: t,
                                });
                            }
                        }
                        "CXXDestructorDecl" if !flag(m, "isImplicit") => {
                            drop = Some(Block::default());
                        }
                        "CXXMethodDecl" | "CXXConstructorDecl" if !flag(m, "isImplicit") => {
                            self.method_sig(name, m);
                        }
                        _ => {}
                    }
                }
                self.prog.types.push(TypeDef::Struct {
                    name: name.to_string(),
                    fields,
                    methods: Vec::new(),
                    drop,
                    pos: Pos::default(),
                });
            }
        }
        for d in decls {
            match kind(d) {
                "FunctionDecl" => self.fn_sig(d, &[]),
                "FunctionTemplateDecl" => {
                    let gs: Vec<String> = inner(d)
                        .iter()
                        .filter(|p| kind(p) == "TemplateTypeParmDecl")
                        .filter_map(|p| s(p, "name").map(str::to_string))
                        .collect();
                    if let Some(f) = inner(d).iter().find(|f| kind(f) == "FunctionDecl") {
                        self.fn_sig(f, &gs);
                    }
                }
                _ => {}
            }
        }
    }

    fn params_of(&mut self, f: &Value) -> Vec<Ty> {
        let names = |n: &str| self.name_kind(n);
        inner(f)
            .iter()
            .filter(|p| kind(p) == "ParmVarDecl")
            .map(|p| {
                types::parse(qual(p), &names)
                    .map(|(t, _)| t)
                    .unwrap_or(Ty::Unit)
            })
            .collect()
    }

    fn ret_of(&self, f: &Value) -> Ty {
        let (r, _) = Self::split_fn_type(qual(f));
        if r == "int" && s(f, "name") == Some("main") {
            return Ty::Int(Int::I32);
        }
        let names = |n: &str| self.name_kind(n);
        types::parse(r, &names).map(|(t, _)| t).unwrap_or(Ty::Unit)
    }

    fn fn_sig(&mut self, f: &Value, generics: &[String]) {
        let Some(name) = s(f, "name") else { return };
        let saved = std::mem::replace(&mut self.generics, generics.to_vec());
        let sig = Sig {
            params: self.params_of(f),
            ret: self.ret_of(f),
            receiver: None,
        };
        self.generics = saved;
        if !self.fns.contains_key(name) {
            self.fns.insert(name.to_string(), sig);
        }
    }

    fn method_sig(&mut self, owner: &str, m: &Value) {
        let Some(name) = s(m, "name") else { return };
        let ctor = kind(m) == "CXXConstructorDecl";
        let (_, rest) = Self::split_fn_type(qual(m));
        let receiver = if ctor || s(m, "storageClass") == Some("static") {
            None
        } else if rest.contains(") const") {
            Some(Receiver::Ref)
        } else {
            Some(Receiver::Mut)
        };
        let sig = Sig {
            params: self.params_of(m),
            ret: if ctor {
                Ty::Named(owner.to_string())
            } else {
                self.ret_of(m)
            },
            receiver,
        };
        let key = if ctor { "new" } else { name };
        self.methods
            .insert((owner.to_string(), key.to_string()), sig);
    }
}
