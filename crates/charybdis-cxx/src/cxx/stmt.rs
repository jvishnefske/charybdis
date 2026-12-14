//! Statements.

use super::json::{flag, inner, kind, pos, qual, s};
use super::walk::{Ctx, Walker, R};
use crate::core::*;
use serde_json::Value;

/// A label of a `switch` arm.
pub enum Label<'v> {
    Case(&'v Value),
    Default,
}

impl Walker<'_> {
    /// The statements of a compound statement, in a new scope. Every
    /// statement is walked even when an earlier one failed, so one run
    /// reports every finding.
    pub fn block_of(&mut self, v: &Value) -> R<Block> {
        self.push_scope();
        let r = self.stmts(inner(v));
        self.pop_scope();
        r
    }

    fn stmts(&mut self, vs: &[Value]) -> R<Block> {
        let mut out = Vec::new();
        let mut ok = true;
        for c in vs {
            match self.stmt(c) {
                Some(mut s) => out.append(&mut s),
                None => ok = false,
            }
        }
        ok.then_some(Block { stmts: out })
    }

    /// A statement used as a block (`if (c) x = 1;` is `if (c) { x = 1; }`).
    fn body(&mut self, v: &Value) -> R<Block> {
        if kind(v) == "CompoundStmt" {
            self.block_of(v)
        } else {
            self.push_scope();
            let r = self.stmt(v).map(|stmts| Block { stmts });
            self.pop_scope();
            r
        }
    }

    fn in_loop<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.ctx.push(Ctx::Loop);
        let r = f(self);
        self.ctx.pop();
        r
    }

    fn one(kind: StmtKind, v: &Value) -> R<Vec<Stmt>> {
        Some(vec![Stmt { kind, pos: pos(v) }])
    }

    pub fn stmt(&mut self, v: &Value) -> R<Vec<Stmt>> {
        match kind(v) {
            "CompoundStmt" => Self::one(StmtKind::Block(self.block_of(v)?), v),
            "DeclStmt" => {
                let mut out = Vec::new();
                let mut ok = true;
                for d in inner(v) {
                    match self.local(d) {
                        Some(s) => out.push(s),
                        None => ok = false,
                    }
                }
                ok.then_some(out)
            }
            "ReturnStmt" => {
                let e = match inner(v).first() {
                    Some(e) => Some(self.return_value(e)?),
                    None => None,
                };
                Self::one(StmtKind::Return(e), v)
            }
            "IfStmt" => {
                if flag(v, "hasInit") || flag(v, "hasVar") || flag(v, "isConstexpr") {
                    return self.fail_at(
                        v,
                        "R-CXX-CONTROL",
                        "`if` with an initialiser, a declaration or `constexpr` is not in the subset",
                    );
                }
                let kids = inner(v);
                let cond = self.cond(kids.first()?);
                let then = kids.get(1).and_then(|t| self.body(t));
                let els = match kids.get(2) {
                    Some(e) => Some(self.body(e)?),
                    None => None,
                };
                Self::one(
                    StmtKind::If {
                        cond: cond?,
                        then: then?,
                        els,
                    },
                    v,
                )
            }
            "WhileStmt" => {
                if flag(v, "hasVar") {
                    return self.fail_at(
                        v,
                        "R-CXX-CONTROL",
                        "a declaration in a `while` condition is not in the subset",
                    );
                }
                let kids = inner(v);
                let c = kids.first()?;
                let forever = kind(c) == "CXXBoolLiteralExpr" && flag(c, "value");
                let cond = if forever { None } else { Some(self.cond(c)) };
                let body = self.in_loop(|w| kids.get(1).and_then(|b| w.body(b)));
                match cond {
                    None => Self::one(StmtKind::Loop { body: body? }, v),
                    Some(c) => Self::one(
                        StmtKind::While {
                            cond: c?,
                            body: body?,
                        },
                        v,
                    ),
                }
            }
            "CXXForRangeStmt" => self.for_range(v),
            "SwitchStmt" => self.switch(v),
            "BreakStmt" => {
                if self.ctx.last() == Some(&Ctx::Switch) {
                    return self.fail_at(
                        v,
                        "R-CXX-CONTROL",
                        "`break` inside a switch arm (only its last statement may be `break`)",
                    );
                }
                Self::one(StmtKind::Break, v)
            }
            "ContinueStmt" => Self::one(StmtKind::Continue, v),
            "ForStmt" => self.fail_at(
                v,
                "R-CXX-CONTROL",
                "C-style `for` is not in the subset: use `for (const T i : cb::range(a, b))` or `while`",
            ),
            "DoStmt" => self.fail_at(v, "R-CXX-CONTROL", "`do`/`while` is not in the subset"),
            "GotoStmt" | "LabelStmt" | "IndirectGotoStmt" => {
                self.fail_at(v, "R-CXX-CONTROL", "`goto` and labels are not in the subset")
            }
            "CXXTryStmt" => self.fail_at(v, "R-CXX-EXCEPTION", "exceptions are not in the subset"),
            "CaseStmt" | "DefaultStmt" => self.fail_at(
                v,
                "R-CXX-CONTROL",
                "a `case` label outside the arms of a switch",
            ),
            "NullStmt" => self.fail_at(v, "R-CXX-UNSUPPORTED", "empty statement"),
            _ => self.expr_stmt(v),
        }
    }

    /// An expression statement: an assignment or a call.
    fn expr_stmt(&mut self, v: &Value) -> R<Vec<Stmt>> {
        let e = Self::skip_cleanups(v);
        if kind(e) == "BinaryOperator" && s(e, "opcode") == Some("=") {
            let kids = inner(e);
            return self.assign(kids.first()?, kids.get(1)?, v);
        }
        if kind(e) == "CXXOperatorCallExpr" && Self::operator_name(e) == Some("operator=") {
            let kids = inner(e);
            return self.assign(kids.get(1)?, kids.get(2)?, v);
        }
        let x = self.raw(e, None)?;
        match &x.kind {
            ExprKind::Call { .. }
            | ExprKind::Builtin { .. }
            | ExprKind::Method { .. }
            | ExprKind::MethodCall { .. }
            | ExprKind::AssocCall { .. }
            | ExprKind::CallLocal { .. } => Self::one(StmtKind::Expr(x), v),
            _ => self.fail_at(
                v,
                "R-CXX-UNSUPPORTED",
                "an expression statement must be a call or an assignment",
            ),
        }
    }

    fn assign(&mut self, l: &Value, r: &Value, at: &Value) -> R<Vec<Stmt>> {
        let place = self.place(l);
        let pt = place.as_ref().and_then(|p| self.ty_of(p));
        let value = self.value(r, pt.as_ref());
        Self::one(
            StmtKind::Assign {
                place: place?,
                value: value?,
            },
            at,
        )
    }

    /// The value of `return e;`: a by-value local or parameter named alone
    /// is moved implicitly by C++ (and by Rust), so it gets no `Clone`.
    fn return_value(&mut self, v: &Value) -> R<Expr> {
        let ret = self.ret.clone();
        let raw = self.raw(v, Some(&ret))?;
        if let ExprKind::Var(n) = &raw.kind {
            if self.is_local(n) && self.var_ty(n).is_some_and(|t| !t.is_view()) {
                return self.check_ty(raw, &ret, v);
            }
        }
        self.coerce(raw, Some(&ret), v, true)
    }

    /// A local variable declaration; a reported one poisons its name.
    fn local(&mut self, d: &Value) -> R<Stmt> {
        let r = self.local_decl(d);
        if r.is_none() {
            if let Some(n) = s(d, "name") {
                self.poisoned.insert(n.to_string());
            }
        }
        r
    }

    fn local_decl(&mut self, d: &Value) -> R<Stmt> {
        if kind(d) != "VarDecl" {
            return self.fail_at(
                d,
                "R-CXX-UNSUPPORTED",
                format!("`{}` in a block is not modelled", kind(d)),
            );
        }
        let name = s(d, "name").unwrap_or("").to_string();
        // clang marks a `thread_local` variable with `"tls": "static"` or
        // `"dynamic"` (a string, not a boolean), with no storage class.
        if matches!(s(d, "storageClass"), Some("static") | Some("extern")) || d.get("tls").is_some()
        {
            return self.fail_at(
                d,
                "R-CXX-GLOBAL",
                format!("`{name}` has static storage: Rust needs `unsafe` for a mutable static"),
            );
        }
        let init = inner(d).first();
        if self.spells_auto(d) {
            if let Some(l) = init.filter(|i| kind(Self::skip_cleanups(i)) == "LambdaExpr") {
                let c = self.closure(Self::skip_cleanups(l))?;
                self.bind(&name, Ty::Closure);
                self.bind_closure(&name, &c);
                return Some(Stmt {
                    kind: StmtKind::Let {
                        name,
                        ty: Ty::Closure,
                        init: c,
                    },
                    pos: pos(d),
                });
            }
        }
        let (t, _) = self.decl_ty(d)?;
        if matches!(t, Ty::Ref { .. }) {
            return self.fail_at(
                d,
                "R-CXX-REF-LOCAL",
                format!("local reference `{name}`: references exist only as parameters and loop variables"),
            );
        }
        let Some(init) = init else {
            return self.fail_at(
                d,
                "R-CXX-UNINIT",
                format!("`{name}` is not initialised at its declaration"),
            );
        };
        if s(d, "init") != Some("c") {
            if kind(Self::skip_cleanups(init)) == "CXXConstructExpr" && inner(init).is_empty() {
                return self.fail_at(
                    d,
                    "R-CXX-UNINIT",
                    format!("`{name}` is default-initialised: write its initial value"),
                );
            }
            return self.fail_at(
                d,
                "R-CXX-UNSUPPORTED",
                format!("initialise `{name}` with `T x = e;`"),
            );
        }
        let e = self.value(init, Some(&t))?;
        self.bind(&name, t.clone());
        Some(Stmt {
            kind: StmtKind::Let {
                name,
                ty: t,
                init: e,
            },
            pos: pos(d),
        })
    }

    fn for_range(&mut self, v: &Value) -> R<Vec<Stmt>> {
        // clang prints all eight children of a range `for` (init, range,
        // begin, end, cond, inc, loop variable, body), `{}` for a missing one.
        let kids = inner(v);
        if !kind(kids.first()?).is_empty() {
            return self.fail_at(
                v,
                "R-CXX-CONTROL",
                "a range `for` with an initialiser is not in the subset",
            );
        }
        let range = inner(kids.get(1)?).first().and_then(|d| inner(d).first())?;
        let var = inner(kids.get(kids.len().checked_sub(2)?)?).first()?;
        let body = kids.last()?;
        let name = s(var, "name").unwrap_or("").to_string();
        let (vt, _) = self.decl_ty(var)?;
        let r = Self::skip_cleanups(range);
        if qual(r).starts_with("cb::range") {
            let Ty::Int(it) = vt else {
                return self.fail_at(
                    var,
                    "R-CXX-UNSUPPORTED",
                    "the variable of a `cb::range` loop has an integer type",
                );
            };
            let args: Vec<&Value> = inner(r)
                .iter()
                .filter(|a| kind(a) != "CXXDefaultArgExpr")
                .collect();
            if args.len() != 2 {
                return self.fail_at(r, "R-CXX-UNSUPPORTED", "cb::range takes two bounds");
            }
            let t = Ty::Int(it);
            let start = self.operand(args[0], Some(&t));
            let end = self.operand(args[1], Some(&t));
            self.push_scope();
            self.bind(&name, t);
            let b = self.in_loop(|w| w.body(body));
            self.pop_scope();
            let b = b?;
            if Self::assigns(&b, &name) {
                return self.fail_at(
                    var,
                    "R-CXX-UNSUPPORTED",
                    format!("loop variable `{name}` is assigned"),
                );
            }
            return Self::one(
                StmtKind::ForRange {
                    var: name,
                    ty: it,
                    start: start?,
                    end: end?,
                    body: b,
                },
                v,
            );
        }
        let iter = self.raw(r, None)?;
        let ct = self.ty_of(&iter).map(Self::unref);
        let Some(Ty::Array(ce, _) | Ty::Vec(ce) | Ty::Slice { elem: ce, .. }) = ct.clone() else {
            return self.fail_at(
                r,
                "R-CXX-UNSUPPORTED",
                "a range `for` goes over an array, a vector or a span",
            );
        };
        let (k, elem) = match vt.clone() {
            Ty::Ref { inner, mutable } => (
                if mutable {
                    ForEachKind::Mut
                } else {
                    ForEachKind::Ref
                },
                *inner,
            ),
            t => (ForEachKind::Copied, t),
        };
        if !Self::same_ty(&elem, &ce) {
            return self.fail_at(
                var,
                "R-CXX-IMPLICIT-CONV",
                "the loop variable's type differs from the element type",
            );
        }
        if k == ForEachKind::Copied && !self.is_copy(&elem) {
            return self.fail_at(
                var,
                "R-CXX-UNSUPPORTED",
                "a loop variable that copies a non-Copy element: bind `const T&`",
            );
        }
        self.push_scope();
        self.bind(&name, vt);
        let b = self.in_loop(|w| w.body(body));
        self.pop_scope();
        let b = b?;
        if k == ForEachKind::Copied && Self::assigns(&b, &name) {
            return self.fail_at(
                var,
                "R-CXX-UNSUPPORTED",
                format!("loop variable `{name}` is assigned"),
            );
        }
        Self::one(
            StmtKind::ForEach {
                var: name,
                elem,
                kind: k,
                iter,
                body: b,
            },
            v,
        )
    }

    /// True when `b` assigns the variable `name` as a whole.
    fn assigns(b: &Block, name: &str) -> bool {
        b.stmts.iter().any(|s| match &s.kind {
            StmtKind::Assign { place, .. } => {
                matches!(&place.kind, ExprKind::Var(n) if n == name)
            }
            StmtKind::If { then, els, .. } => {
                Self::assigns(then, name) || els.as_ref().is_some_and(|e| Self::assigns(e, name))
            }
            StmtKind::While { body, .. }
            | StmtKind::Loop { body }
            | StmtKind::Block(body)
            | StmtKind::ForRange { body, .. }
            | StmtKind::ForEach { body, .. } => Self::assigns(body, name),
            StmtKind::Match { arms, default, .. } => {
                arms.iter().any(|a| Self::assigns(&a.body, name))
                    || default.as_ref().is_some_and(|d| Self::assigns(d, name))
            }
            StmtKind::MatchSum { arms, .. } => arms.iter().any(|a| Self::assigns(&a.body, name)),
            _ => false,
        })
    }

    fn switch(&mut self, v: &Value) -> R<Vec<Stmt>> {
        if flag(v, "hasInit") || flag(v, "hasVar") {
            return self.fail_at(
                v,
                "R-CXX-CONTROL",
                "`switch` with an initialiser or a declaration is not in the subset",
            );
        }
        let kids = inner(v);
        let cond = kids.first()?;
        let body = kids.get(1)?;
        if kind(body) != "CompoundStmt" {
            return self.fail_at(
                v,
                "R-CXX-CONTROL",
                "the body of a switch is a block of arms",
            );
        }
        // Group the children into arms: labels, then statements.
        let mut arms: Vec<(Vec<Label>, Vec<&Value>, &Value)> = Vec::new();
        for c in inner(body) {
            if matches!(kind(c), "CaseStmt" | "DefaultStmt") {
                let mut labels = Vec::new();
                let mut cur = c;
                loop {
                    match kind(cur) {
                        "CaseStmt" => {
                            let k = inner(cur);
                            if k.len() > 2 {
                                return self.fail_at(
                                    cur,
                                    "R-CXX-UNSUPPORTED",
                                    "case ranges are not modelled",
                                );
                            }
                            labels.push(Label::Case(k.first()?));
                            cur = k.get(1)?;
                        }
                        "DefaultStmt" => {
                            labels.push(Label::Default);
                            cur = inner(cur).first()?;
                        }
                        _ => break,
                    }
                }
                arms.push((labels, vec![cur], c));
            } else {
                match arms.last_mut() {
                    Some(a) => a.1.push(c),
                    None => {
                        return self.fail_at(
                            c,
                            "R-CXX-CONTROL",
                            "a statement before the first case of a switch",
                        )
                    }
                }
            }
        }
        if let Some(sum) = self.sum_switch(v, cond, &arms) {
            return sum;
        }
        let scrutinee = self.switch_operand(cond)?;
        let st = self.ty_of(&scrutinee);
        let n = arms.len();
        let mut out_arms = Vec::new();
        let mut default = None;
        let mut ok = true;
        for (i, (labels, stmts, at)) in arms.into_iter().enumerate() {
            let is_default = labels.iter().any(|l| matches!(l, Label::Default));
            if is_default && (labels.len() > 1 || i + 1 != n) {
                let _: R<()> = self.fail_at(
                    at,
                    "R-CXX-CONTROL",
                    "`default` is the last arm of a switch, alone",
                );
                ok = false;
                continue;
            }
            let Some(b) = self.arm_body(&stmts, at, i + 1 == n) else {
                ok = false;
                continue;
            };
            if is_default {
                default = Some(b);
                continue;
            }
            let mut pats = Vec::new();
            for l in labels {
                if let Label::Case(e) = l {
                    match self.pattern(e, st.as_ref()) {
                        Some(p) => pats.push(p),
                        None => ok = false,
                    }
                }
            }
            out_arms.push(Arm { pats, body: b });
        }
        if !ok {
            return None;
        }
        Self::one(
            StmtKind::Match {
                scrutinee,
                arms: out_arms,
                default,
            },
            v,
        )
    }

    /// The statements of one arm, its closing `break;` removed. An arm
    /// is `{ .. break; }`, `{ .. } break;` or a plain statement list; it
    /// ends in `break`, `return` or `continue` (the last arm may end
    /// without one).
    pub fn arm_stmts<'v>(
        &mut self,
        stmts: &[&'v Value],
        at: &Value,
        last: bool,
    ) -> R<Vec<&'v Value>> {
        let mut flat: Vec<&Value> = Vec::new();
        if stmts.len() <= 2 && kind(stmts[0]) == "CompoundStmt" {
            flat.extend(inner(stmts[0]).iter());
            if let Some(b) = stmts.get(1) {
                flat.push(b);
            }
        } else {
            flat.extend(stmts.iter().copied());
        }
        match flat.last().map(|s| kind(s)) {
            Some("BreakStmt") => {
                flat.pop();
            }
            Some("ReturnStmt") | Some("ContinueStmt") => {}
            _ if last && !flat.is_empty() => {}
            _ => {
                return self.fail_at(
                    at,
                    "R-CXX-CONTROL",
                    "a switch arm falls through: end it with `break`, `return` or `continue`",
                )
            }
        }
        Some(flat)
    }

    fn arm_body(&mut self, stmts: &[&Value], at: &Value, last: bool) -> R<Block> {
        let flat = self.arm_stmts(stmts, at, last)?;
        self.ctx.push(Ctx::Switch);
        self.push_scope();
        let mut out = Vec::new();
        let mut ok = true;
        for s in flat {
            match self.stmt(s) {
                Some(mut x) => out.append(&mut x),
                None => ok = false,
            }
        }
        self.pop_scope();
        self.ctx.pop();
        ok.then_some(Block { stmts: out })
    }

    fn pattern(&mut self, e: &Value, st: Option<&Ty>) -> R<Pat> {
        let inside = inner(e).first().map(Self::skip_parens);
        if let Some(Ty::Named(en)) = st {
            if let Some(d) = inside.filter(|d| kind(d) == "DeclRefExpr") {
                let (k, n) = super::json::referenced(d);
                if k == "EnumConstantDecl" {
                    return Some(Pat::Variant {
                        enum_name: en.clone(),
                        variant: n.to_string(),
                    });
                }
            }
            return self.fail_at(
                e,
                "R-CXX-UNSUPPORTED",
                "a case of an enum switch names an enumerator",
            );
        }
        match s(e, "value").and_then(|v| v.parse::<i128>().ok()) {
            Some(v) => {
                if let Some(Ty::Int(t)) = st {
                    if !t.contains(v) {
                        return self.fail_at(
                            e,
                            "R-CXX-IMPLICIT-CONV",
                            format!("case value {v} is not a value of {}", t.cxx()),
                        );
                    }
                }
                Some(Pat::Int(v))
            }
            None => self.fail_at(e, "R-CXX-UNSUPPORTED", "case value is not a constant"),
        }
    }
}
