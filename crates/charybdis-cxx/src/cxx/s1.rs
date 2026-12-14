//! S1 (docs/bijection.md §4.4): methods, constructors, destructors, sum
//! types matched with `switch (s.index())`, and closures.

use super::json::{flag, inner, kind, pos, qual, s};
use super::walk::{Ctx, Sig, Walker, R};
use crate::core::*;
use serde_json::Value;
use std::collections::BTreeMap;

fn at(kind: ExprKind, v: &Value) -> Expr {
    Expr::at(kind, pos(v))
}

impl Walker<'_> {
    /// The methods and destructor of struct `name`, in the order the
    /// struct declares them, each with its definition (inline, or out of
    /// line in `defs`).
    pub fn members(
        &mut self,
        name: &str,
        d: &Value,
        defs: &BTreeMap<(String, String), &Value>,
    ) -> (Vec<Function>, Option<Block>) {
        let mut methods = Vec::new();
        let mut drop = None;
        for m in inner(d) {
            let k = kind(m);
            if !matches!(
                k,
                "CXXMethodDecl" | "CXXConstructorDecl" | "CXXDestructorDecl"
            ) || flag(m, "isImplicit")
            {
                continue;
            }
            let key = if k == "CXXConstructorDecl" {
                "new".to_string()
            } else {
                s(m, "name").unwrap_or("").to_string()
            };
            let has_body = |x: &Value| inner(x).iter().any(|c| kind(c) == "CompoundStmt");
            let def = if has_body(m) {
                Some(m)
            } else {
                defs.get(&(name.to_string(), key.clone()))
                    .copied()
                    .filter(|x| has_body(x))
            };
            let Some(def) = def else {
                let _: R<()> = self.fail_at(
                    m,
                    "R-CXX-UNSUPPORTED",
                    format!("`{name}::{key}` is declared but never defined"),
                );
                continue;
            };
            if key.starts_with("operator") {
                let _: R<()> = self.fail_at(
                    m,
                    "R-CXX-UNSUPPORTED",
                    format!("`{key}`: user-defined operators are not modelled"),
                );
                continue;
            }
            if k == "CXXDestructorDecl" {
                if let Some(f) = self.function(def, Some((name, Some(Receiver::Mut))), Vec::new()) {
                    drop = Some(f.body);
                }
                continue;
            }
            let receiver = self
                .methods
                .get(&(name.to_string(), key.clone()))
                .and_then(|s| s.receiver);
            if let Some(f) = self.function(def, Some((name, receiver)), Vec::new()) {
                methods.push(f);
            }
        }
        (methods, drop)
    }

    /// A constructor `S(params) : f(e), .. {}` of struct `owner` as the
    /// body of the method `new`: `return S{.f = e, ..};`.
    pub fn ctor_body(&mut self, owner: &str, f: &Value, body: &Value) -> R<Block> {
        if !inner(body).is_empty() {
            return self.fail_at(
                body,
                "R-CXX-UNSUPPORTED",
                "a constructor initialises its fields in the member initialiser list and has an empty body",
            );
        }
        // Clang lists the initialisers in declaration order whatever order
        // they are written in, adds an implicit one (placed at the
        // constructor's name) for a field of class type the list leaves
        // out, and gives `f()` a value with no place at all. Each field is
        // initialised by a written expression, after the name, in order.
        let place = |v: &Value, l: &str, c: &str| {
            let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
            (n(l), n(c))
        };
        let name_at = place(f, "_lline", "_lcol");
        let inits: Vec<(&str, Option<&Value>)> = inner(f)
            .iter()
            .filter(|c| kind(c) == "CXXCtorInitializer")
            .map(|i| {
                let field = i.get("anyInit").and_then(|a| s(a, "name")).unwrap_or("");
                let e = inner(i)
                    .first()
                    .filter(|e| place(e, "_line", "_col") > name_at);
                (field, e)
            })
            .collect();
        let fields = self
            .fields(owner)
            .map(<[Field]>::to_vec)
            .unwrap_or_default();
        let written: Vec<(u64, u64)> = inits
            .iter()
            .filter_map(|(_, e)| e.map(|e| place(e, "_line", "_col")))
            .collect();
        if inits.len() != fields.len()
            || written.len() != fields.len()
            || inits.iter().zip(&fields).any(|((n, _), fl)| *n != fl.name)
            || written.windows(2).any(|w| w[0] >= w[1])
        {
            return self.fail_at(
                f,
                "R-CXX-UNSUPPORTED",
                "a constructor initialises every field with a written value, in declaration order",
            );
        }
        let mut fs = Vec::new();
        let mut ok = true;
        for ((_, e), fl) in inits.iter().zip(&fields) {
            match e.and_then(|e| self.value(e, Some(&fl.ty))) {
                Some(x) => fs.push((fl.name.clone(), x)),
                None => ok = false,
            }
        }
        if !ok {
            return None;
        }
        Some(Block {
            stmts: vec![Stmt::new(StmtKind::Return(Some(at(
                ExprKind::StructLit {
                    name: owner.to_string(),
                    fields: fs,
                },
                f,
            ))))],
        })
    }

    pub fn method_call(
        &mut self,
        st: String,
        recv: Expr,
        name: &str,
        args: &[&Value],
        v: &Value,
    ) -> R<Expr> {
        let Some(sig) = self.methods.get(&(st.clone(), name.to_string())).cloned() else {
            return self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                format!("`{name}` is not a method of `{st}`"),
            );
        };
        let a = self.args_for(args, &sig.params, v, name)?;
        Some(at(
            ExprKind::MethodCall {
                recv: Box::new(recv),
                method: name.to_string(),
                args: a,
            },
            v,
        ))
    }

    /// `S::f(a)`, a static member function.
    pub fn assoc_call(&mut self, text: &str, name: &str, args: &[&Value], v: &Value) -> R<Expr> {
        let ty = text.split("::").next().unwrap_or("").trim().to_string();
        let sig = self
            .methods
            .get(&(ty.clone(), name.to_string()))
            .filter(|s| s.receiver.is_none())
            .cloned();
        let Some(sig) = sig else {
            return self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                format!("call of `{name}`: not a static member function of the program"),
            );
        };
        let a = self.args_for(args, &sig.params, v, name)?;
        Some(at(
            ExprKind::AssocCall {
                ty,
                func: name.to_string(),
                args: a,
            },
            v,
        ))
    }

    /// `[&](T x) -> R { .. }`.
    pub fn closure(&mut self, v: &Value) -> R<Expr> {
        let text = self.text_at(v);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if !compact.starts_with("[&](") {
            return self.fail_at(
                v,
                "R-CXX-LAMBDA",
                "a lambda captures by reference with `[&]` and nothing else",
            );
        }
        let kids = inner(v);
        let call = kids
            .iter()
            .find(|c| kind(c) == "CXXRecordDecl")
            .and_then(|r| {
                inner(r)
                    .iter()
                    .find(|m| kind(m) == "CXXMethodDecl" && s(m, "name") == Some("operator()"))
            });
        let Some(call) = call else {
            return self.fail_at(
                v,
                "R-CXX-LAMBDA",
                "a generic lambda has no image: Rust closures are not generic",
            );
        };
        // Clang's type of `operator()` has the deduced return type, so the
        // spelling is read from the source: `-> T` before the body, where
        // `T` mentions neither `auto` nor `decltype`.
        let head = text.split('{').next().unwrap_or("");
        let deduced = head.split_once("->").is_none_or(|(_, t)| {
            t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .any(|w| w == "auto" || w == "decltype")
        });
        if deduced {
            return self.fail_at(
                v,
                "R-CXX-AUTO",
                "a lambda spells its return type: `[&](..) -> T { .. }`",
            );
        }
        let (r, _) = Self::split_fn_type(qual(call));
        let r = r.to_string();
        let (ret, _) = self.ty_spelled(&r, v)?;
        let saved_ret = std::mem::replace(&mut self.ret, ret.clone());
        let saved_ctx = std::mem::take(&mut self.ctx);
        self.push_scope();
        let mut params = Vec::new();
        let mut ok = true;
        for q in inner(call).iter().filter(|q| kind(q) == "ParmVarDecl") {
            let name = s(q, "name").unwrap_or("").to_string();
            match self.decl_ty(q) {
                Some((t, _)) => {
                    self.bind(&name, t.clone());
                    params.push(Param { name, ty: t });
                }
                None => ok = false,
            }
        }
        let body = kids
            .iter()
            .rev()
            .find(|c| kind(c) == "CompoundStmt")
            .and_then(|b| self.block_of(b));
        self.pop_scope();
        self.ret = saved_ret;
        self.ctx = saved_ctx;
        let body = body?;
        if !ok {
            return None;
        }
        let mut own: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        if let Some(n) = Self::assigns_captured(&body, &mut own) {
            return self.fail_at(
                v,
                "R-CXX-LAMBDA",
                format!("the lambda assigns `{n}`, which it captures: closures capture by shared reference"),
            );
        }
        Some(at(ExprKind::Closure { params, ret, body }, v))
    }

    /// A variable assigned in `b` that is not declared in it (nor in
    /// `own`).
    fn assigns_captured(b: &Block, own: &mut Vec<String>) -> Option<String> {
        fn root(e: &Expr) -> Option<&str> {
            match &e.kind {
                ExprKind::Var(n) => Some(n),
                ExprKind::Field { e, .. }
                | ExprKind::Index { e, .. }
                | ExprKind::Deref(e)
                | ExprKind::Unbox(e) => root(e),
                _ => None,
            }
        }
        for s in &b.stmts {
            let found = match &s.kind {
                StmtKind::Let { name, .. } => {
                    own.push(name.clone());
                    None
                }
                StmtKind::Assign { place, .. } => root(place)
                    .filter(|n| !own.iter().any(|o| o == n))
                    .map(str::to_string),
                StmtKind::Expr(Expr {
                    kind:
                        ExprKind::Method {
                            recv,
                            m: Method::Push | Method::PopBack | Method::Clear | Method::PushStr,
                            ..
                        },
                    ..
                }) => root(recv)
                    .filter(|n| !own.iter().any(|o| o == n))
                    .map(str::to_string),
                StmtKind::If { then, els, .. } => Self::assigns_captured(then, own)
                    .or_else(|| els.as_ref().and_then(|e| Self::assigns_captured(e, own))),
                StmtKind::While { body, .. }
                | StmtKind::Loop { body }
                | StmtKind::Block(body)
                | StmtKind::ForRange { body, .. }
                | StmtKind::ForEach { body, .. } => Self::assigns_captured(body, own),
                StmtKind::Match { arms, default, .. } => arms
                    .iter()
                    .find_map(|a| Self::assigns_captured(&a.body, own))
                    .or_else(|| {
                        default
                            .as_ref()
                            .and_then(|d| Self::assigns_captured(d, own))
                    }),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    /// `f(a)` with `f` a closure local.
    pub fn call_local(&mut self, v: &Value, ops: &[&Value]) -> R<Expr> {
        let f = ops.first().map(|o| Self::skip_cleanups(o));
        let name = match f {
            Some(d) if kind(d) == "DeclRefExpr" => super::json::referenced(d).1.to_string(),
            _ => {
                return self.fail_at(
                    v,
                    "R-CXX-UNSUPPORTED",
                    "call of something that is not a closure local",
                )
            }
        };
        let Some(sig) = self.closures.get(&name).cloned() else {
            return self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                format!("`{name}` is not a closure local"),
            );
        };
        let a = self.args_for(&ops[1..], &sig.params, v, &name)?;
        Some(at(
            ExprKind::CallLocal {
                func: name,
                args: a,
            },
            v,
        ))
    }

    /// Records the signature of closure local `name`.
    pub fn bind_closure(&mut self, name: &str, c: &Expr) {
        if let ExprKind::Closure { params, ret, .. } = &c.kind {
            self.closures.insert(
                name.to_string(),
                Sig {
                    params: params.iter().map(|p| p.ty.clone()).collect(),
                    ret: ret.clone(),
                    receiver: None,
                },
            );
        }
    }

    /// `switch (s.index())` on a sum type, or `None` when the switch is
    /// not one.
    pub fn sum_switch(
        &mut self,
        v: &Value,
        cond: &Value,
        arms: &[(Vec<super::stmt::Label>, Vec<&Value>, &Value)],
    ) -> Option<R<Vec<Stmt>>> {
        let c = Self::skip_cleanups(cond);
        if kind(c) != "CXXMemberCallExpr" {
            return None;
        }
        let callee = inner(c).first()?;
        if s(callee, "name") != Some("index") || flag(callee, "isArrow") {
            return None;
        }
        let base = inner(callee).first()?;
        let scr = self.raw(base, None)?;
        let variants = match self.ty_of(&scr).map(Self::unref) {
            Some(Ty::Named(n)) => match self.prog.type_def(&n) {
                Some(TypeDef::Sum { variants, .. }) => variants.clone(),
                _ => return None,
            },
            _ => return None,
        };
        Some(self.sum_arms(v, scr, &variants, arms))
    }

    fn sum_arms(
        &mut self,
        v: &Value,
        scr: Expr,
        variants: &[String],
        arms: &[(Vec<super::stmt::Label>, Vec<&Value>, &Value)],
    ) -> R<Vec<Stmt>> {
        let mut out = Vec::new();
        let mut ok = true;
        let n = arms.len();
        for (i, (labels, stmts, at_)) in arms.iter().enumerate() {
            let idx = match labels.as_slice() {
                [super::stmt::Label::Case(e)] => {
                    s(e, "value").and_then(|x| x.parse::<usize>().ok())
                }
                _ => None,
            };
            let Some(variant) = idx.and_then(|i| variants.get(i)).cloned() else {
                let _: R<()> = self.fail_at(
                    at_,
                    "R-CXX-CONTROL",
                    "each arm of a switch on a sum is one `case i:` of an alternative (no default)",
                );
                ok = false;
                continue;
            };
            let Some(flat) = self.arm_stmts(stmts, at_, i + 1 == n) else {
                ok = false;
                continue;
            };
            let binding = flat
                .first()
                .and_then(|d| self.sum_binding(d, &scr, idx.unwrap_or(0), &variant));
            let Some(binding) = binding else {
                let _: R<()> = self.fail_at(
                    at_,
                    "R-CXX-UNSUPPORTED",
                    format!(
                        "an arm on a sum starts with `const {variant}& x = std::get<{}>(s);`",
                        idx.unwrap_or(0)
                    ),
                );
                ok = false;
                continue;
            };
            self.ctx.push(Ctx::Switch);
            self.push_scope();
            self.bind(
                &binding,
                Ty::Ref {
                    inner: Box::new(Ty::Named(variant.clone())),
                    mutable: false,
                },
            );
            let mut body = Vec::new();
            for st in &flat[1..] {
                match self.stmt(st) {
                    Some(mut x) => body.append(&mut x),
                    None => ok = false,
                }
            }
            self.pop_scope();
            self.ctx.pop();
            out.push(SumArm {
                variant,
                binding,
                body: Block { stmts: body },
            });
        }
        if !ok {
            return None;
        }
        Some(vec![Stmt {
            kind: StmtKind::MatchSum {
                scrutinee: scr,
                arms: out,
            },
            pos: pos(v),
        }])
    }

    /// The name bound by `const A& a = std::get<i>(s);`.
    fn sum_binding(&mut self, d: &Value, scr: &Expr, idx: usize, variant: &str) -> Option<String> {
        if kind(d) != "DeclStmt" {
            return None;
        }
        let [var] = inner(d) else { return None };
        let name = s(var, "name")?.to_string();
        let names = |n: &str| (n == variant).then_some(super::types::NameKind::Type);
        let (t, _) = super::types::parse(qual(var), &names).ok()?;
        if t != (Ty::Ref {
            inner: Box::new(Ty::Named(variant.to_string())),
            mutable: false,
        }) {
            return None;
        }
        let call = Self::skip_cleanups(inner(var).first()?);
        if kind(call) != "CallExpr" {
            return None;
        }
        let callee = Self::skip_cleanups(inner(call).first()?);
        let args = super::expr::template_args(self.text_at(callee), "std::get")?;
        if args.len() != 1 || args[0].parse::<usize>().ok()? != idx {
            return None;
        }
        let arg = self.raw(inner(call).get(1)?, None)?;
        (arg == *scr).then_some(name)
    }
}
