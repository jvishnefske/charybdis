//! Rust (parsed with `syn`) to the core tree, accepting only R: the
//! canonical forms of docs/bijection.md §4 and the lenient forms of §5.3.
//!
//! The parser is type-directed: it keeps a [`check::Env`] of the function
//! being read and asks it for types where Rust leaves the core's explicit
//! nodes implicit: a non-`Copy` place used by value becomes a
//! [`ExprKind::Move`] (except a local returned as a whole, which C++ moves
//! implicitly), `*b` and `b.f` on a `Box` become [`ExprKind::Unbox`], and
//! `None`, `Vec::new()`, `vec![]`, `Ok(e)` and unsuffixed literals take
//! the type their position expects. Anything outside R is a finding
//! `file:line:col: [R-RS-*] message`; a program that parses is then checked
//! with [`check::check`], whose `R-CORE-*` findings are returned as well.
//!
//! Lenient forms accepted besides the canonical one (all map to the same
//! core tree): `return e;` as the last statement, field init shorthand,
//! `while true`, `let mut` on a local that is never mutated, `T::MAX` and
//! `T::MIN` for every integer type, an unsuffixed literal where the type it
//! must have is known, `vec![]`, `else { if .. }`, and a unit call without a
//! semicolon at the end of a block.

#[path = "rust/parse_body.rs"]
mod body;
#[path = "rust/parse_ty.rs"]
mod ty;

use crate::check::{self, Env};
use crate::core::{
    Block, Bound, Const, Field, Function, Int, Param, Pos, Program, Receiver, Ty, TypeDef,
};
use crate::rust_print::MAIN;
use crate::{finding, Finding};
use proc_macro2::{Span, TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::BTreeSet;
use syn::spanned::Spanned;

/// Every rule this module can report, with a one-line description.
pub const RULES: &[(&str, &str)] = &[
    ("R-RS-SYNTAX", "the file is not valid Rust syntax"),
    ("R-RS-PRELUDE", "the fixed prelude (`#![allow(..)]`, `mod cb;`) or the fixed `fn main` is missing or different"),
    ("R-RS-UNSAFE", "`unsafe` anywhere"),
    ("R-RS-MACRO", "a macro other than `vec!`"),
    ("R-RS-ITEM", "an item outside R: `use`, `static`, traits, modules, visibility, impls of traits other than `Drop`"),
    ("R-RS-FN", "a function signature outside R: qualifiers, patterns as parameters, `self` by value"),
    ("R-RS-ATTR", "an attribute other than the canonical `derive` and `repr`"),
    ("R-RS-DERIVE", "a type whose derives (or `repr`) are not the canonical ones for it"),
    ("R-RS-TYPE", "a type outside R: floats, `char`, tuples, pointers, lifetimes, paths, trait objects"),
    ("R-RS-GENERIC", "generics outside R: lifetimes, `where` clauses, bounds other than `cb::Integer` and `Copy`"),
    ("R-RS-LITERAL", "a literal outside R: floats, characters, byte strings, a bad suffix, a method on an unsuffixed literal"),
    ("R-RS-EXPR", "an expression form outside R"),
    ("R-RS-PATTERN", "a pattern or `match` arm outside R: bindings, ranges, guards, `_` not last, arms without a block"),
    ("R-RS-FOR", "a `for` loop other than over `a..b`, `c.iter()`, `c.iter_mut()` or `c.iter().copied()`"),
    ("R-RS-LABEL", "a label, or `break` with a value"),
    ("R-RS-COMPOUND-ASSIGN", "a compound assignment (`+=`, ...): write `x = x + y`"),
    ("R-RS-LET", "a `let` without a type (other than a closure's), without an initialiser, or with a pattern"),
    ("R-RS-MUT", "a local or parameter that is mutated but not declared `mut`"),
    ("R-RS-INFER", "`None`, `Vec::new()`, `vec![]`, `Ok(e)` or `Err(e)` where no type is expected"),
];

/// Parses Rust source; `file` names it in findings.
pub fn parse(src: &str, file: &str) -> Result<Program, Vec<Finding>> {
    let mut cx = Cx {
        file: file.to_string(),
        out: Vec::new(),
    };
    unsafe_tokens(&mut cx, src);
    let parsed = match syn::parse_file(src) {
        Ok(f) => f,
        Err(e) => {
            cx.rep(e.span(), "R-RS-SYNTAX", e.to_string());
            return Err(cx.finish());
        }
    };
    let mut program = items(&mut cx, &parsed);
    crate::core::normalize(&mut program);
    if !cx.out.is_empty() {
        return Err(cx.finish());
    }
    let mut findings = check::check(&program, file);
    if findings.is_empty() {
        Ok(program)
    } else {
        findings.sort_by(|a, b| a.loc.cmp(&b.loc));
        Err(findings)
    }
}

/// The findings collected while parsing.
pub(crate) struct Cx {
    file: String,
    out: Vec<Finding>,
}

/// The core position of a span's start (1-based line and column).
pub(crate) fn pos(span: Span) -> Pos {
    let s = span.start();
    Pos::new(
        u32::try_from(s.line).unwrap_or(u32::MAX),
        u32::try_from(s.column + 1).unwrap_or(u32::MAX),
    )
}

impl Cx {
    pub(crate) fn rep(&mut self, span: Span, rule: &str, msg: impl Into<String>) {
        let f = finding(&self.file, pos(span), rule, msg);
        self.out.push(f);
    }

    fn finish(mut self) -> Vec<Finding> {
        self.out
            .sort_by(|a, b| a.loc.cmp(&b.loc).then_with(|| a.rule.cmp(&b.rule)));
        self.out.dedup();
        self.out
    }
}

/// Reports every `unsafe` token, macro arguments included.
fn unsafe_tokens(cx: &mut Cx, src: &str) {
    fn walk(cx: &mut Cx, ts: TokenStream) {
        for t in ts {
            match t {
                TokenTree::Ident(i) if i == "unsafe" => {
                    cx.rep(i.span(), "R-RS-UNSAFE", "`unsafe` is not in R");
                }
                TokenTree::Group(g) => walk(cx, g.stream()),
                _ => {}
            }
        }
    }
    if let Ok(ts) = src.parse::<TokenStream>() {
        walk(cx, ts);
    }
}

/// The signature of a function before its body is read.
struct Sig<'a> {
    func: Function,
    body: &'a syn::Block,
    /// Parameters declared `mut`.
    muts: BTreeSet<String>,
    /// Where each parameter's name is.
    param_pos: Vec<Pos>,
    owner: Option<String>,
}

fn items(cx: &mut Cx, f: &syn::File) -> Program {
    prelude_attrs(cx, f);
    let mut p = Program::default();
    let mut sigs: Vec<Sig> = Vec::new();
    let mut impls: Vec<(String, Vec<Sig>)> = Vec::new();
    let mut drops: Vec<(String, &syn::Block, Pos)> = Vec::new();
    let mut attrs: Vec<(String, &[syn::Attribute], Span)> = Vec::new();
    let mut saw_mod = false;
    let mut saw_main = false;
    let main_tokens = syn::parse_str::<syn::ItemFn>(MAIN)
        .map(|i| i.to_token_stream().to_string())
        .unwrap_or_default();
    for item in &f.items {
        if let Some(vis) = visibility(item) {
            if !matches!(vis, syn::Visibility::Inherited) {
                cx.rep(vis.span(), "R-RS-ITEM", "items of R have no visibility");
            }
        }
        match item {
            syn::Item::Mod(m) => {
                if m.ident == "cb" && m.content.is_none() && m.attrs.is_empty() && !saw_mod {
                    saw_mod = true;
                } else {
                    cx.rep(
                        m.span(),
                        "R-RS-ITEM",
                        "the only module is the prelude's `mod cb;`",
                    );
                }
            }
            syn::Item::Fn(func) if func.sig.ident == "main" => {
                if func.to_token_stream().to_string() == main_tokens && !saw_main {
                    saw_main = true;
                } else {
                    cx.rep(
                        func.sig.ident.span(),
                        "R-RS-PRELUDE",
                        format!(
                            "`fn main` is the fixed `{MAIN}`; the program's main is `cxx_main`"
                        ),
                    );
                }
            }
            syn::Item::Fn(func) => {
                no_attrs(cx, &func.attrs);
                if let Some(s) = signature(cx, &func.sig, &func.block, None) {
                    sigs.push(s);
                }
            }
            syn::Item::Const(c) => {
                no_attrs(cx, &c.attrs);
                if !c.generics.params.is_empty() {
                    cx.rep(c.generics.span(), "R-RS-GENERIC", "a generic constant");
                }
                let Some(t) = ty::ty(cx, &c.ty, &[]) else {
                    continue;
                };
                let env_p = Program {
                    consts: p.consts.clone(),
                    ..Program::default()
                };
                let env = Env::new(&env_p);
                let mut b = body::Body::new(cx, env);
                if let Some(v) = b.value(&c.expr, Some(&t)) {
                    p.consts.push(Const {
                        name: c.ident.to_string(),
                        ty: t,
                        value: v,
                        pos: pos(c.ident.span()),
                    });
                }
            }
            syn::Item::Struct(s) => {
                generics_none(cx, &s.generics);
                let syn::Fields::Named(named) = &s.fields else {
                    cx.rep(
                        s.fields.span(),
                        "R-RS-ITEM",
                        "a struct of R has named fields",
                    );
                    continue;
                };
                let mut fields = Vec::new();
                for fl in &named.named {
                    no_attrs(cx, &fl.attrs);
                    if !matches!(fl.vis, syn::Visibility::Inherited) {
                        cx.rep(fl.vis.span(), "R-RS-ITEM", "fields of R have no visibility");
                    }
                    if let (Some(id), Some(t)) = (&fl.ident, ty::ty(cx, &fl.ty, &[])) {
                        fields.push(Field {
                            name: id.to_string(),
                            ty: t,
                        });
                    }
                }
                attrs.push((s.ident.to_string(), &s.attrs, s.ident.span()));
                p.types.push(TypeDef::Struct {
                    name: s.ident.to_string(),
                    fields,
                    methods: vec![],
                    drop: None,
                    pos: pos(s.ident.span()),
                });
            }
            syn::Item::Enum(e) => {
                generics_none(cx, &e.generics);
                if let Some(t) = enumeration(cx, e) {
                    attrs.push((e.ident.to_string(), &e.attrs, e.ident.span()));
                    p.types.push(t);
                }
            }
            syn::Item::Impl(im) => {
                no_attrs(cx, &im.attrs);
                generics_none(cx, &im.generics);
                let syn::Type::Path(tp) = &*im.self_ty else {
                    cx.rep(
                        im.self_ty.span(),
                        "R-RS-ITEM",
                        "an impl of a struct of the program",
                    );
                    continue;
                };
                let Some(owner) = tp.path.get_ident().map(|i| i.to_string()) else {
                    cx.rep(
                        im.self_ty.span(),
                        "R-RS-ITEM",
                        "an impl of a struct of the program",
                    );
                    continue;
                };
                match &im.trait_ {
                    None => {
                        let mut ms = Vec::new();
                        for it in &im.items {
                            match it {
                                syn::ImplItem::Fn(f) => {
                                    no_attrs(cx, &f.attrs);
                                    if !matches!(f.vis, syn::Visibility::Inherited) {
                                        cx.rep(
                                            f.vis.span(),
                                            "R-RS-ITEM",
                                            "methods of R have no visibility",
                                        );
                                    }
                                    if let Some(s) = signature(cx, &f.sig, &f.block, Some(&owner)) {
                                        ms.push(s);
                                    }
                                }
                                other => cx.rep(
                                    other.span(),
                                    "R-RS-ITEM",
                                    "an impl holds functions only",
                                ),
                            }
                        }
                        if impls.iter().any(|(o, _)| *o == owner) {
                            cx.rep(im.span(), "R-RS-ITEM", format!("a second `impl {owner}`"));
                        }
                        impls.push((owner, ms));
                    }
                    Some((None, path, _)) if path.is_ident("Drop") => match im.items.as_slice() {
                        [syn::ImplItem::Fn(f)]
                            if f.sig.ident == "drop"
                                && f.sig.inputs.len() == 1
                                && f.sig.output == syn::ReturnType::Default
                                && matches!(f.sig.inputs.first(), Some(syn::FnArg::Receiver(r)) if r.reference.is_some() && r.mutability.is_some() && r.colon_token.is_none()) =>
                        {
                            no_attrs(cx, &f.attrs);
                            drops.push((owner, &f.block, pos(im.span())));
                        }
                        _ => cx.rep(
                            im.span(),
                            "R-RS-ITEM",
                            "`impl Drop` holds exactly `fn drop(&mut self) { .. }`",
                        ),
                    },
                    Some((_, path, _)) => cx.rep(
                        path.span(),
                        "R-RS-ITEM",
                        "impls of traits other than `Drop` are not in R",
                    ),
                }
            }
            syn::Item::Macro(m) => cx.rep(m.span(), "R-RS-MACRO", "macros are not in R"),
            syn::Item::Static(s) => {
                cx.rep(s.span(), "R-RS-ITEM", "globals (`static`) are not in R")
            }
            other => cx.rep(other.span(), "R-RS-ITEM", "this kind of item is not in R"),
        }
    }
    if !saw_mod {
        cx.rep(
            Span::call_site(),
            "R-RS-PRELUDE",
            "the prelude's `mod cb;` is missing",
        );
    }
    if !saw_main {
        cx.rep(
            Span::call_site(),
            "R-RS-PRELUDE",
            format!("the fixed `{MAIN}` is missing"),
        );
    }
    // Attach signatures so bodies can see every function and method.
    for (owner, ms) in &impls {
        let Some(TypeDef::Struct { methods, .. }) = p.types.iter_mut().find(|t| t.name() == owner)
        else {
            cx.rep(
                Span::call_site(),
                "R-RS-ITEM",
                format!("`impl {owner}` of a type that is not a struct of the program"),
            );
            continue;
        };
        *methods = ms.iter().map(|s| s.func.clone()).collect();
    }
    for (owner, _, at) in &drops {
        match p.types.iter_mut().find(|t| t.name() == owner) {
            Some(TypeDef::Struct { drop, .. }) => *drop = Some(Block::default()),
            _ => {
                let f = finding(
                    &cx.file,
                    *at,
                    "R-RS-ITEM",
                    format!("`impl Drop for {owner}` of a type that is not a struct"),
                );
                cx.out.push(f);
            }
        }
    }
    p.fns = sigs.iter().map(|s| s.func.clone()).collect();
    if !cx.out.is_empty() {
        return p;
    }
    // Bodies, against the complete signatures.
    let skeleton = p.clone();
    let mut fn_bodies = Vec::new();
    for s in &sigs {
        fn_bodies.push(read_body(cx, &skeleton, s));
    }
    let mut method_bodies = Vec::new();
    for (owner, ms) in &impls {
        let bs: Vec<Block> = ms.iter().map(|s| read_body(cx, &skeleton, s)).collect();
        method_bodies.push((owner.clone(), bs));
    }
    let mut drop_bodies = Vec::new();
    for (owner, b, at) in &drops {
        let s = Sig {
            func: Function {
                name: "drop".into(),
                generics: vec![],
                receiver: Some(Receiver::Mut),
                params: vec![],
                ret: Ty::Unit,
                body: Block::default(),
                pos: *at,
            },
            body: b,
            muts: BTreeSet::new(),
            param_pos: vec![],
            owner: Some(owner.clone()),
        };
        drop_bodies.push((owner.clone(), read_body(cx, &skeleton, &s)));
    }
    for (f, b) in p.fns.iter_mut().zip(fn_bodies) {
        f.body = b;
    }
    for (owner, bs) in method_bodies {
        if let Some(TypeDef::Struct { methods, .. }) =
            p.types.iter_mut().find(|t| t.name() == owner)
        {
            for (m, b) in methods.iter_mut().zip(bs) {
                m.body = b;
            }
        }
    }
    for (owner, b) in drop_bodies {
        if let Some(TypeDef::Struct { drop, .. }) = p.types.iter_mut().find(|t| t.name() == owner) {
            *drop = Some(b);
        }
    }
    for (name, at, span) in attrs {
        derives(cx, &p, &name, at, span);
    }
    p
}

fn read_body(cx: &mut Cx, skeleton: &Program, s: &Sig) -> Block {
    let env = Env::for_function(skeleton, &s.func, s.owner.as_deref());
    let mut b = body::Body::new(cx, env);
    let tail = if s.func.ret == Ty::Unit {
        body::Tail::Unit
    } else {
        body::Tail::Return
    };
    let block = b.fn_body(s.body, tail);
    let decls = b.take_mut_decls();
    let mut f = s.func.clone();
    f.body = block.clone();
    // A local or parameter that is mutated must be declared `mut`.
    let mutated = crate::core::mutated_locals(skeleton, &f);
    for (name, declared, at) in
        decls
            .into_iter()
            .chain(f.params.iter().enumerate().map(|(i, q)| {
                let at = s.param_pos.get(i).copied().unwrap_or(f.pos);
                (q.name.clone(), s.muts.contains(&q.name), at)
            }))
    {
        if mutated.contains(&name) && !declared {
            cx.out.push(finding(
                &cx.file,
                at,
                "R-RS-MUT",
                format!("`{name}` is mutated but not declared `mut`"),
            ));
        }
    }
    block
}

fn visibility(item: &syn::Item) -> Option<&syn::Visibility> {
    match item {
        syn::Item::Const(i) => Some(&i.vis),
        syn::Item::Enum(i) => Some(&i.vis),
        syn::Item::Fn(i) => Some(&i.vis),
        syn::Item::Mod(i) => Some(&i.vis),
        syn::Item::Static(i) => Some(&i.vis),
        syn::Item::Struct(i) => Some(&i.vis),
        _ => None,
    }
}

fn prelude_attrs(cx: &mut Cx, f: &syn::File) {
    let ok = match f.attrs.as_slice() {
        [a] => {
            matches!(a.style, syn::AttrStyle::Inner(_))
                && a.path().is_ident("allow")
                && a.meta
                    .require_list()
                    .map(|l| l.tokens.to_string().replace(' ', ""))
                    .ok()
                    .as_deref()
                    == Some("arithmetic_overflow,unconditional_panic")
        }
        _ => false,
    };
    if !ok {
        let span = f.attrs.first().map_or_else(Span::call_site, |a| a.span());
        cx.rep(
            span,
            "R-RS-PRELUDE",
            "the file starts with the fixed prelude: `#![allow(arithmetic_overflow, unconditional_panic)]` and `mod cb;`",
        );
    }
}

fn no_attrs(cx: &mut Cx, attrs: &[syn::Attribute]) {
    for a in attrs {
        cx.rep(
            a.span(),
            "R-RS-ATTR",
            "attributes other than the canonical derives are not in R",
        );
    }
}

fn generics_none(cx: &mut Cx, g: &syn::Generics) {
    if !g.params.is_empty() || g.where_clause.is_some() {
        cx.rep(g.span(), "R-RS-GENERIC", "only functions are generic in R");
    }
}

fn enumeration(cx: &mut Cx, e: &syn::ItemEnum) -> Option<TypeDef> {
    let name = e.ident.to_string();
    let at = pos(e.ident.span());
    let fieldless = e
        .variants
        .iter()
        .all(|v| matches!(v.fields, syn::Fields::Unit));
    if fieldless {
        let mut repr = None;
        for a in &e.attrs {
            if a.path().is_ident("repr") {
                repr = a
                    .parse_args::<syn::Ident>()
                    .ok()
                    .and_then(|i| Int::from_rust(&i.to_string()));
                if repr.is_none() {
                    cx.rep(
                        a.span(),
                        "R-RS-DERIVE",
                        "`#[repr(T)]` names an integer type",
                    );
                }
            }
        }
        let Some(repr) = repr else {
            cx.rep(
                e.ident.span(),
                "R-RS-DERIVE",
                "an enum of R has `#[repr(T)]`",
            );
            return None;
        };
        let mut variants = Vec::new();
        for v in &e.variants {
            no_attrs(cx, &v.attrs);
            let Some((_, d)) = &v.discriminant else {
                cx.rep(v.span(), "R-RS-ITEM", "every discriminant is written");
                continue;
            };
            match body::int_literal(d) {
                Some((value, _)) => variants.push((v.ident.to_string(), value)),
                None => cx.rep(
                    d.span(),
                    "R-RS-ITEM",
                    "a discriminant is an integer literal",
                ),
            }
        }
        return Some(TypeDef::Enum {
            name,
            repr,
            variants,
            pos: at,
        });
    }
    let mut variants = Vec::new();
    for v in &e.variants {
        no_attrs(cx, &v.attrs);
        let payload = match &v.fields {
            syn::Fields::Unnamed(u) if u.unnamed.len() == 1 => match &u.unnamed[0].ty {
                syn::Type::Path(tp) => tp.path.get_ident().map(|i| i.to_string()),
                _ => None,
            },
            _ => None,
        };
        if payload.as_deref() == Some(&v.ident.to_string()) && v.discriminant.is_none() {
            variants.push(v.ident.to_string());
        } else {
            cx.rep(
                v.span(),
                "R-RS-ITEM",
                "a sum type's variants are `A(A)`, each named after its payload struct",
            );
        }
    }
    Some(TypeDef::Sum {
        name,
        variants,
        pos: at,
    })
}

fn derives(cx: &mut Cx, p: &Program, name: &str, attrs: &[syn::Attribute], span: Span) {
    let Some(t) = p.type_def(name) else { return };
    let want: &[&str] = match t {
        TypeDef::Struct { drop: Some(_), .. } => &[],
        TypeDef::Struct { .. } | TypeDef::Sum { .. } => {
            if crate::core::is_copy(p, &Ty::Named(name.to_string())) {
                &["Clone", "Copy", "Debug"]
            } else {
                &["Clone", "Debug"]
            }
        }
        TypeDef::Enum { .. } => &["Clone", "Copy", "Debug", "PartialEq", "Eq"],
    };
    let mut got: Vec<String> = Vec::new();
    for a in attrs {
        if a.path().is_ident("derive") {
            match a.parse_args_with(
                syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
            ) {
                Ok(ps) => got.extend(ps.iter().map(|p| p.to_token_stream().to_string())),
                Err(_) => cx.rep(a.span(), "R-RS-DERIVE", "a malformed derive"),
            }
        } else if a.path().is_ident("repr") && matches!(t, TypeDef::Enum { .. }) {
        } else {
            cx.rep(
                a.span(),
                "R-RS-ATTR",
                "attributes other than the canonical derives are not in R",
            );
        }
    }
    let mut g: Vec<&str> = got.iter().map(String::as_str).collect();
    g.sort_unstable();
    let mut w = want.to_vec();
    w.sort_unstable();
    if g != w {
        cx.rep(
            span,
            "R-RS-DERIVE",
            format!("`{name}` derives exactly [{}] in R", want.join(", ")),
        );
    }
}

fn signature<'a>(
    cx: &mut Cx,
    sig: &syn::Signature,
    block: &'a syn::Block,
    owner: Option<&str>,
) -> Option<Sig<'a>> {
    let name = sig.ident.to_string();
    let at = pos(sig.ident.span());
    if sig.constness.is_some()
        || sig.asyncness.is_some()
        || sig.abi.is_some()
        || sig.variadic.is_some()
    {
        cx.rep(
            sig.span(),
            "R-RS-FN",
            "`const`, `async`, `extern` and variadic functions are not in R",
        );
    }
    if sig.unsafety.is_some() {
        cx.rep(sig.span(), "R-RS-UNSAFE", "`unsafe` is not in R");
    }
    if sig.generics.where_clause.is_some() {
        cx.rep(
            sig.generics.span(),
            "R-RS-GENERIC",
            "`where` clauses are not in R",
        );
    }
    let mut generics: Vec<(String, Vec<Bound>)> = Vec::new();
    for g in &sig.generics.params {
        match g {
            syn::GenericParam::Type(tp) if tp.default.is_none() && tp.attrs.is_empty() => {
                let mut bounds = Vec::new();
                for b in &tp.bounds {
                    let bound = match b {
                        syn::TypeParamBound::Trait(t)
                            if t.lifetimes.is_none()
                                && matches!(t.modifier, syn::TraitBoundModifier::None) =>
                        {
                            let s = t.path.to_token_stream().to_string().replace(' ', "");
                            match s.as_str() {
                                "cb::Integer" => Some(Bound::Integer),
                                "Copy" => Some(Bound::Copy),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    match bound {
                        Some(b) => bounds.push(b),
                        None => cx.rep(
                            b.span(),
                            "R-RS-GENERIC",
                            "bounds are `cb::Integer` and `Copy`",
                        ),
                    }
                }
                generics.push((tp.ident.to_string(), bounds));
            }
            other => cx.rep(
                other.span(),
                "R-RS-GENERIC",
                "only type parameters are generic in R",
            ),
        }
    }
    let gnames: Vec<String> = generics.iter().map(|(g, _)| g.clone()).collect();
    let mut receiver = None;
    let mut params = Vec::new();
    let mut param_pos = Vec::new();
    let mut muts = BTreeSet::new();
    for (i, a) in sig.inputs.iter().enumerate() {
        match a {
            syn::FnArg::Receiver(r) => {
                let ok = owner.is_some()
                    && i == 0
                    && r.reference.as_ref().is_some_and(|(_, l)| l.is_none())
                    && r.colon_token.is_none();
                if !ok {
                    cx.rep(r.span(), "R-RS-FN", "a method takes `&self` or `&mut self`");
                    continue;
                }
                receiver = Some(if r.mutability.is_some() {
                    Receiver::Mut
                } else {
                    Receiver::Ref
                });
            }
            syn::FnArg::Typed(pt) => {
                let syn::Pat::Ident(pi) = &*pt.pat else {
                    cx.rep(pt.pat.span(), "R-RS-FN", "a parameter is a name");
                    continue;
                };
                if pi.by_ref.is_some() || pi.subpat.is_some() {
                    cx.rep(pi.span(), "R-RS-FN", "a parameter is a name");
                    continue;
                }
                no_attrs(cx, &pt.attrs);
                let Some(t) = ty::ty(cx, &pt.ty, &gnames) else {
                    continue;
                };
                if pi.mutability.is_some() {
                    muts.insert(pi.ident.to_string());
                }
                {
                    param_pos.push(pos(pi.ident.span()));
                }
                params.push(Param {
                    name: pi.ident.to_string(),
                    ty: t,
                });
            }
        }
    }
    let ret = match &sig.output {
        syn::ReturnType::Default => Ty::Unit,
        syn::ReturnType::Type(_, t) => ty::ty(cx, t, &gnames)?,
    };
    let name = if owner.is_none() && name == "cxx_main" {
        "main".to_string()
    } else if owner.is_none() && name == "main" {
        cx.rep(
            sig.ident.span(),
            "R-RS-PRELUDE",
            "the program's main is `cxx_main`",
        );
        return None;
    } else {
        name
    };
    Some(Sig {
        func: Function {
            name,
            generics,
            receiver,
            params,
            ret,
            body: Block::default(),
            pos: at,
        },
        body: block,
        muts,
        param_pos,
        owner: owner.map(str::to_string),
    })
}

#[cfg(test)]
#[path = "rust/parse_tests.rs"]
mod tests;
