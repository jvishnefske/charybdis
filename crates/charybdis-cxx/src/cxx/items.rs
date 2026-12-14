//! Top-level declarations: constants, types, functions and (S1) methods.

use super::json::{flag, inner, kind, pos, qual, s};
use super::walk::{Walker, R};
use crate::core::*;
use serde_json::Value;
use std::collections::BTreeMap;

/// Type parameters with their bounds.
type Generics = Vec<(String, Vec<Bound>)>;

impl Walker<'_> {
    /// The program of a translation unit's main-file declarations.
    pub fn program(&mut self, root: &Value) -> Program {
        let decls: Vec<&Value> = inner(root).iter().filter(|d| self.is_own(d)).collect();
        self.prepass(&decls);
        let mut p = Program::default();
        // Record ids to names, for out-of-line member definitions.
        let mut records: BTreeMap<String, String> = BTreeMap::new();
        for d in &decls {
            if kind(d) == "CXXRecordDecl" {
                if let (Some(id), Some(n)) = (s(d, "id"), s(d, "name")) {
                    records.insert(id.to_string(), n.to_string());
                }
            }
        }
        // Out-of-line member definitions: (struct, name) to the node.
        let mut members: BTreeMap<(String, String), &Value> = BTreeMap::new();
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        let mut defined: BTreeMap<String, bool> = BTreeMap::new();
        let mut structs: Vec<(usize, &Value)> = Vec::new();
        for d in &decls {
            match kind(d) {
                "VarDecl" => {
                    if let Some(c) = self.constant(d) {
                        p.consts.push(c);
                    }
                }
                "CXXRecordDecl" => {
                    if let Some(t) = self.record(d) {
                        structs.push((p.types.len(), *d));
                        p.types.push(t);
                    }
                }
                "EnumDecl" => {
                    if let Some(t) = self.enumeration(d) {
                        p.types.push(t);
                    }
                }
                "TypeAliasDecl" => match super::types::variant_alternatives(qual(d)) {
                    Some(vs) => p.types.push(TypeDef::Sum {
                        name: s(d, "name").unwrap_or("").to_string(),
                        variants: vs,
                        pos: pos(d),
                    }),
                    None => {
                        let _: R<()> = self.fail_at(
                            d,
                            "R-CXX-ALIAS-TYPE",
                            "type aliases are not in the subset (only `using S = std::variant<A, B>;`)",
                        );
                    }
                },
                "TypedefDecl" => {
                    let _: R<()> = self.fail_at(
                        d,
                        "R-CXX-ALIAS-TYPE",
                        "typedefs are not in the subset: spell the type",
                    );
                }
                "UsingDirectiveDecl" | "UsingDecl" | "NamespaceAliasDecl" => {
                    let _: R<()> = self.fail_at(
                        d,
                        "R-CXX-ALIAS-TYPE",
                        "`using` declarations are not in the subset: spell the qualified name",
                    );
                }
                "FunctionDecl" | "FunctionTemplateDecl" => {
                    let (f, gens) = if kind(d) == "FunctionTemplateDecl" {
                        match self.template_parts(d) {
                            Some(x) => x,
                            None => continue,
                        }
                    } else {
                        (*d, Vec::new())
                    };
                    let name = s(f, "name").unwrap_or("").to_string();
                    if name.starts_with("operator") {
                        let _: R<()> = self.fail_at(
                            f,
                            "R-CXX-UNSUPPORTED",
                            format!("`{name}`: user-defined operators are not modelled"),
                        );
                        continue;
                    }
                    let spelled = qual(f).to_string();
                    if let Some(prev) = seen.get(&name) {
                        if *prev != spelled {
                            let _: R<()> = self.fail_at(
                                f,
                                "R-CXX-OVERLOAD",
                                format!("`{name}` is overloaded; Rust has no overloading"),
                            );
                            continue;
                        }
                    } else {
                        seen.insert(name.clone(), spelled);
                    }
                    let has_body = inner(f).iter().any(|c| kind(c) == "CompoundStmt");
                    defined.entry(name.clone()).or_insert(false);
                    if has_body {
                        defined.insert(name.clone(), true);
                        if let Some(func) = self.function(f, None, gens) {
                            p.fns.push(func);
                        }
                    } else {
                        self.check_params(f);
                    }
                }
                "CXXMethodDecl" | "CXXConstructorDecl" | "CXXDestructorDecl" => {
                    let owner = s(d, "parentDeclContextId")
                        .and_then(|id| records.get(id))
                        .cloned()
                        .unwrap_or_default();
                    let name = if kind(d) == "CXXConstructorDecl" {
                        "new".to_string()
                    } else {
                        s(d, "name").unwrap_or("").to_string()
                    };
                    members.insert((owner, name), d);
                }
                "EmptyDecl" => {}
                "StaticAssertDecl" => {
                    let _: R<()> =
                        self.fail_at(d, "R-CXX-UNSUPPORTED", "static_assert is not modelled");
                }
                "NamespaceDecl" => {
                    let _: R<()> = self.fail_at(
                        d,
                        "R-CXX-UNSUPPORTED",
                        "namespaces are not modelled: one file, one scope",
                    );
                }
                k => {
                    let _: R<()> =
                        self.fail_at(d, "R-CXX-UNSUPPORTED", format!("`{k}` is not modelled"));
                }
            }
        }
        for d in &decls {
            if matches!(kind(d), "FunctionDecl" | "FunctionTemplateDecl") {
                let f = if kind(d) == "FunctionTemplateDecl" {
                    inner(d).iter().find(|f| kind(f) == "FunctionDecl")
                } else {
                    Some(*d)
                };
                if let Some(f) = f {
                    let name = s(f, "name").unwrap_or("");
                    if defined.get(name) == Some(&false) {
                        let _: R<()> = self.fail_at(
                            f,
                            "R-CXX-UNSUPPORTED",
                            format!("`{name}` is declared but never defined"),
                        );
                        defined.insert(name.to_string(), true);
                    }
                }
            }
        }
        // Attach out-of-line member definitions to their structs.
        for (i, d) in structs {
            let name = p.types[i].name().to_string();
            let (ms, dr) = self.members(&name, d, &members);
            if let TypeDef::Struct { methods, drop, .. } = &mut p.types[i] {
                *methods = ms;
                *drop = dr;
            }
        }
        p
    }

    /// Default arguments are overloads in disguise.
    fn check_params(&mut self, f: &Value) {
        for q in inner(f) {
            if kind(q) == "ParmVarDecl" && q.get("init").is_some() {
                let _: R<()> = self.fail_at(
                    q,
                    "R-CXX-OVERLOAD",
                    "default arguments are not in the subset (Rust has none)",
                );
            }
        }
    }

    fn constant(&mut self, d: &Value) -> Option<Const> {
        let name = s(d, "name").unwrap_or("").to_string();
        if !flag(d, "constexpr") {
            return self.fail_at(
                d,
                "R-CXX-GLOBAL",
                format!("global variable `{name}`: only `constexpr` constants are in the subset"),
            );
        }
        let (t, _) = self.decl_ty(d)?;
        if !matches!(t, Ty::Int(_) | Ty::Bool) {
            return self.fail_at(
                d,
                "R-CXX-GLOBAL",
                format!("constant `{name}` must have an integer or bool type"),
            );
        }
        let init = inner(d).first()?;
        self.scopes.clear();
        self.push_scope();
        let value = self.value(init, Some(&t));
        self.pop_scope();
        Some(Const {
            name,
            ty: t,
            value: value?,
            pos: pos(d),
        })
    }

    fn enumeration(&mut self, d: &Value) -> Option<TypeDef> {
        let name = s(d, "name").unwrap_or("").to_string();
        if s(d, "scopedEnumTag").is_none() {
            return self.fail_at(
                d,
                "R-CXX-TYPE",
                format!("unscoped enum `{name}`: use `enum class`"),
            );
        }
        // An `enum class` always has a fixed underlying type: `int` when
        // none is written.
        let fixed = d
            .get("fixedUnderlyingType")
            .and_then(|t| s(t, "qualType"))
            .unwrap_or("int");
        let Some(repr) = Int::from_cxx(fixed) else {
            return self.fail_at(
                d,
                "R-CXX-TYPE",
                format!(
                    "enum class `{name}` needs a fixed-width underlying type: `{fixed}` is not a type of the subset"
                ),
            );
        };
        let mut variants = Vec::new();
        let mut next: i128 = 0;
        for c in inner(d) {
            if kind(c) != "EnumConstantDecl" {
                continue;
            }
            // The initialiser, if any; attributes (`A [[deprecated]]`) come
            // after it.
            let v = match inner(c).iter().find(|e| !kind(e).ends_with("Attr")) {
                Some(e) => match s(e, "value").and_then(|v| v.parse::<i128>().ok()) {
                    Some(v) => v,
                    None => {
                        return self.fail_at(
                            c,
                            "R-CXX-UNSUPPORTED",
                            "enumerator value is not a constant",
                        )
                    }
                },
                None => next,
            };
            next = v + 1;
            variants.push((s(c, "name").unwrap_or("").to_string(), v));
        }
        Some(TypeDef::Enum {
            name,
            repr,
            variants,
            pos: pos(d),
        })
    }

    fn record(&mut self, d: &Value) -> Option<TypeDef> {
        let name = s(d, "name").unwrap_or("").to_string();
        match s(d, "tagUsed") {
            Some("union") => {
                return self.fail_at(d, "R-CXX-UNION", format!("union `{name}`"));
            }
            Some("class") => {
                return self.fail_at(
                    d,
                    "R-CXX-CLASS",
                    format!("class `{name}`: the subset has aggregate structs"),
                );
            }
            _ => {}
        }
        if !flag(d, "completeDefinition") {
            // A forward declaration: the definition says everything.
            return None;
        }
        if d.get("bases").is_some() {
            return self.fail_at(
                d,
                "R-CXX-CLASS",
                format!("struct `{name}` has a base: no inheritance in the subset"),
            );
        }
        let mut fields = Vec::new();
        let mut ok = true;
        for m in inner(d) {
            match kind(m) {
                "FieldDecl" => {
                    if flag(m, "isBitfield") {
                        let _: R<()> = self.fail_at(m, "R-CXX-UNION", "bit-fields have no image");
                        ok = false;
                        continue;
                    }
                    if flag(m, "hasInClassInitializer") || flag(m, "mutable") {
                        let _: R<()> = self.fail_at(
                            m,
                            "R-CXX-UNSUPPORTED",
                            "default member initialisers and `mutable` are not modelled",
                        );
                        ok = false;
                        continue;
                    }
                    let Some((t, konst)) = self.decl_ty(m) else {
                        ok = false;
                        continue;
                    };
                    if t.is_view() {
                        let _: R<()> = self.fail_at(
                            m,
                            "R-CXX-REF-FIELD",
                            "a field may not be a reference or a view",
                        );
                        ok = false;
                        continue;
                    }
                    if konst {
                        let _: R<()> =
                            self.fail_at(m, "R-CXX-UNSUPPORTED", "`const` fields are not modelled");
                        ok = false;
                        continue;
                    }
                    fields.push(Field {
                        name: s(m, "name").unwrap_or("").to_string(),
                        ty: t,
                    });
                }
                "AccessSpecDecl" => {
                    if s(m, "access") != Some("public") {
                        let _: R<()> = self.fail_at(
                            m,
                            "R-CXX-CLASS",
                            "private or protected members are not in the subset",
                        );
                        ok = false;
                    }
                }
                "CXXRecordDecl" if flag(m, "isImplicit") => {}
                "CXXMethodDecl" | "CXXConstructorDecl" | "CXXDestructorDecl"
                    if flag(m, "isImplicit") => {}
                "CXXMethodDecl" | "CXXConstructorDecl" | "CXXDestructorDecl" => {
                    if flag(m, "virtual") || flag(m, "pure") {
                        let _: R<()> =
                            self.fail_at(m, "R-CXX-CLASS", "virtual functions have no image");
                        ok = false;
                    }
                }
                k => {
                    let _: R<()> = self.fail_at(
                        m,
                        "R-CXX-UNSUPPORTED",
                        format!("`{k}` in a struct is not modelled"),
                    );
                    ok = false;
                }
            }
        }
        if !ok {
            return None;
        }
        Some(TypeDef::Struct {
            name,
            fields,
            methods: Vec::new(),
            drop: None,
            pos: pos(d),
        })
    }

    /// The templated function of a function template and its type
    /// parameters with their bounds.
    fn template_parts<'v>(&mut self, d: &'v Value) -> Option<(&'v Value, Generics)> {
        let mut gens = Vec::new();
        for p in inner(d) {
            if kind(p) != "TemplateTypeParmDecl" {
                continue;
            }
            let name = s(p, "name").unwrap_or("").to_string();
            // The text before the parameter's name: `cb::Integer T`.
            let lcol = p.get("_lcol").and_then(Value::as_u64).unwrap_or(1) as u32;
            let line = self.text_from(super::json::pos(p).line, 1);
            let head = line.get(..(lcol as usize).saturating_sub(1)).unwrap_or("");
            let head = head.trim_end();
            let text = ["cb::Integer", "std::copyable", "typename", "class"]
                .into_iter()
                .find(|w| head.ends_with(w))
                .unwrap_or("");
            let bound = if text.starts_with("cb::Integer") {
                vec![Bound::Integer]
            } else if text.starts_with("std::copyable") {
                vec![Bound::Copy]
            } else if text.starts_with("typename") || text.starts_with("class") {
                Vec::new()
            } else {
                return self.fail_at(
                    p,
                    "R-CXX-UNSUPPORTED",
                    "a type parameter is bounded by `cb::Integer` or `std::copyable`",
                );
            };
            gens.push((name, bound));
        }
        if inner(d).iter().any(|p| {
            matches!(
                kind(p),
                "NonTypeTemplateParmDecl" | "TemplateTemplateParmDecl"
            )
        }) {
            return self.fail_at(d, "R-CXX-UNSUPPORTED", "only type parameters are modelled");
        }
        let f = inner(d).iter().find(|f| kind(f) == "FunctionDecl")?;
        Some((f, gens))
    }

    /// A function (or method) definition.
    pub fn function(
        &mut self,
        f: &Value,
        owner: Option<(&str, Option<Receiver>)>,
        generics: Vec<(String, Vec<Bound>)>,
    ) -> Option<Function> {
        let name = s(f, "name").unwrap_or("").to_string();
        if flag(f, "variadic") {
            return self.fail_at(
                f,
                "R-CXX-UNSUPPORTED",
                "variadic functions are not modelled",
            );
        }
        if flag(f, "constexpr") || flag(f, "inline") && owner.is_none() {
            return self.fail_at(
                f,
                "R-CXX-UNSUPPORTED",
                format!("`{name}`: constexpr and inline functions are not modelled"),
            );
        }
        if s(f, "storageClass") == Some("extern") {
            return self.fail_at(f, "R-CXX-UNSUPPORTED", "extern functions are not modelled");
        }
        self.generics = generics.iter().map(|(n, _)| n.clone()).collect();
        self.self_ty = owner.and_then(|(o, r)| r.map(|r| (o.to_string(), r)));
        self.scopes.clear();
        self.ctx.clear();
        self.poisoned.clear();
        self.closures.clear();
        self.push_scope();
        let mut params = Vec::new();
        let mut ok = true;
        for q in inner(f) {
            if kind(q) != "ParmVarDecl" {
                continue;
            }
            if q.get("init").is_some() {
                let _: R<()> = self.fail_at(
                    q,
                    "R-CXX-OVERLOAD",
                    "default arguments are not in the subset (Rust has none)",
                );
                ok = false;
                continue;
            }
            let pname = s(q, "name").unwrap_or("").to_string();
            if pname.is_empty() {
                let _: R<()> = self.fail_at(q, "R-CXX-UNSUPPORTED", "unnamed parameter");
                ok = false;
                continue;
            }
            match self.decl_ty(q) {
                Some((t, _)) => {
                    self.bind(&pname, t.clone());
                    params.push(Param { name: pname, ty: t });
                }
                None => {
                    self.poisoned.insert(pname);
                    ok = false;
                }
            }
        }
        let is_ctor = kind(f) == "CXXConstructorDecl";
        let is_dtor = kind(f) == "CXXDestructorDecl";
        let ret = if is_ctor {
            Ty::Named(owner.map(|o| o.0).unwrap_or("").to_string())
        } else if is_dtor {
            Ty::Unit
        } else if self.spells_auto(f) {
            // Clang's type has the deduced return type: read the spelling.
            let _: R<()> = self.fail_at(
                f,
                "R-CXX-AUTO",
                "spell the return type: `auto` is not in the subset",
            );
            ok = false;
            Ty::Unit
        } else {
            let (r, _) = Self::split_fn_type(qual(f));
            if r == "int" && name == "main" && owner.is_none() {
                if !params.is_empty() {
                    let _: R<()> = self.fail_at(
                        f,
                        "R-CXX-UNSUPPORTED",
                        "`main` takes no parameters in the subset",
                    );
                    ok = false;
                }
                Ty::Int(Int::I32)
            } else {
                let r = r.to_string();
                match self.ty_spelled(&r, f) {
                    Some((t, _)) if t.is_view() => {
                        let _: R<()> = self.fail_at(
                            f,
                            "R-CXX-REF-RETURN",
                            format!("`{name}` returns a reference or a view"),
                        );
                        ok = false;
                        t
                    }
                    Some((t, _)) => t,
                    None => {
                        ok = false;
                        Ty::Unit
                    }
                }
            }
        };
        self.ret = ret.clone();
        // Every caller passes a definition, so the body is there.
        let body = inner(f)
            .iter()
            .find(|c| kind(c) == "CompoundStmt")
            .and_then(|b| {
                if is_ctor {
                    self.ctor_body(owner.map(|o| o.0).unwrap_or(""), f, b)
                } else {
                    self.block_of(b)
                }
            });
        self.pop_scope();
        self.generics.clear();
        self.self_ty = None;
        if !ok {
            return None;
        }
        Some(Function {
            name: if is_ctor { "new".into() } else { name },
            generics,
            receiver: owner.and_then(|o| o.1),
            params,
            ret,
            body: body?,
            pos: pos(f),
        })
    }
}
