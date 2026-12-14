//! Rust types to core types (docs/bijection.md §3).

use super::Cx;
use crate::core::{Int, Len, Ty};
use syn::spanned::Spanned;

/// The core type of a Rust type; `generics` are the type parameters in
/// scope. `None` after reporting a finding.
pub(super) fn ty(cx: &mut Cx, t: &syn::Type, generics: &[String]) -> Option<Ty> {
    match t {
        syn::Type::Paren(p) => ty(cx, &p.elem, generics),
        syn::Type::Path(tp) => {
            // `syn` reads `F(A)` in a type position only inside a bound, so
            // parenthesised arguments are guarded here rather than given an
            // arm of their own.
            if tp.qself.is_some()
                || tp.path.leading_colon.is_some()
                || tp.path.segments.len() != 1
                || matches!(
                    tp.path.segments[0].arguments,
                    syn::PathArguments::Parenthesized(_)
                )
            {
                cx.rep(
                    t.span(),
                    "R-RS-TYPE",
                    "a type of R is a single name with `<>` arguments (`Vec<T>`, not `std::vec::Vec<T>`)",
                );
                return None;
            }
            let seg = &tp.path.segments[0];
            let name = seg.ident.to_string();
            let args: Vec<&syn::Type> = match &seg.arguments {
                syn::PathArguments::None | syn::PathArguments::Parenthesized(_) => vec![],
                syn::PathArguments::AngleBracketed(a) => {
                    let mut v = Vec::new();
                    for g in &a.args {
                        match g {
                            syn::GenericArgument::Type(t) => v.push(t),
                            other => {
                                cx.rep(other.span(), "R-RS-TYPE", "type arguments are types");
                                return None;
                            }
                        }
                    }
                    v
                }
            };
            let one = |cx: &mut Cx| -> Option<Box<Ty>> {
                match args.as_slice() {
                    [a] => ty(cx, a, generics).map(Box::new),
                    _ => {
                        cx.rep(
                            t.span(),
                            "R-RS-TYPE",
                            format!("`{name}` takes one type argument"),
                        );
                        None
                    }
                }
            };
            let simple = |cx: &mut Cx, r: Ty| -> Option<Ty> {
                if args.is_empty() {
                    Some(r)
                } else {
                    cx.rep(
                        t.span(),
                        "R-RS-TYPE",
                        format!("`{name}` takes no type arguments"),
                    );
                    None
                }
            };
            match name.as_str() {
                "bool" => simple(cx, Ty::Bool),
                "String" => simple(cx, Ty::String),
                "Vec" => Some(Ty::Vec(one(cx)?)),
                "Option" => Some(Ty::Option(one(cx)?)),
                "Box" => Some(Ty::Boxed(one(cx)?)),
                "Result" => match args.as_slice() {
                    [a, b] => Some(Ty::Result(
                        Box::new(ty(cx, a, generics)?),
                        Box::new(ty(cx, b, generics)?),
                    )),
                    _ => {
                        cx.rep(t.span(), "R-RS-TYPE", "`Result` takes two type arguments");
                        None
                    }
                },
                "f32" | "f64" | "char" | "i128" | "u128" | "isize" | "str" | "Self" => {
                    cx.rep(
                        t.span(),
                        "R-RS-TYPE",
                        format!("`{name}` is not a type of R"),
                    );
                    None
                }
                _ => {
                    if let Some(i) = Int::from_rust(&name) {
                        simple(cx, Ty::Int(i))
                    } else if generics.contains(&name) {
                        simple(cx, Ty::Param(name.clone()))
                    } else {
                        simple(cx, Ty::Named(name.clone()))
                    }
                }
            }
        }
        syn::Type::Reference(r) => {
            if r.lifetime.is_some() {
                cx.rep(t.span(), "R-RS-TYPE", "lifetimes are not in R");
                return None;
            }
            let mutable = r.mutability.is_some();
            match &*r.elem {
                syn::Type::Path(p) if p.path.is_ident("str") => {
                    if mutable {
                        cx.rep(t.span(), "R-RS-TYPE", "`&mut str` is not in R");
                        return None;
                    }
                    Some(Ty::Str)
                }
                syn::Type::Slice(s) => Some(Ty::Slice {
                    elem: Box::new(ty(cx, &s.elem, generics)?),
                    mutable,
                }),
                inner => Some(Ty::Ref {
                    inner: Box::new(ty(cx, inner, generics)?),
                    mutable,
                }),
            }
        }
        syn::Type::Array(a) => {
            let elem = ty(cx, &a.elem, generics)?;
            let len = match &a.len {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Int(i),
                    ..
                }) if matches!(i.suffix(), "" | "usize") => match i.base10_parse::<u64>() {
                    Ok(n) => Len::Lit(n),
                    Err(_) => {
                        cx.rep(
                            a.len.span(),
                            "R-RS-TYPE",
                            "an array length is a literal or a constant",
                        );
                        return None;
                    }
                },
                syn::Expr::Path(p) if p.qself.is_none() && p.path.get_ident().is_some() => {
                    Len::Const(
                        p.path
                            .get_ident()
                            .map(|i| i.to_string())
                            .unwrap_or_default(),
                    )
                }
                other => {
                    cx.rep(
                        other.span(),
                        "R-RS-TYPE",
                        "an array length is a literal or a constant",
                    );
                    return None;
                }
            };
            Some(Ty::Array(Box::new(elem), len))
        }
        syn::Type::Ptr(_) => {
            cx.rep(t.span(), "R-RS-TYPE", "raw pointers are not in R");
            None
        }
        syn::Type::Tuple(tu) if tu.elems.is_empty() => {
            cx.rep(t.span(), "R-RS-TYPE", "`()` is written as no return type");
            None
        }
        _ => {
            cx.rep(t.span(), "R-RS-TYPE", "this type is not in R");
            None
        }
    }
}
