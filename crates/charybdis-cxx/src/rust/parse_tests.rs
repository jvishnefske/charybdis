//! Unit tests of the parser's helpers.

use super::*;

#[test]
fn positions_are_one_based() {
    let f = syn::parse_file("fn f() {}\n  fn g() {}").expect("parses");
    let syn::Item::Fn(g) = &f.items[1] else {
        panic!("not a fn");
    };
    let p = pos(g.sig.ident.span());
    assert_eq!((p.line, p.col), (2, 6));
}

#[test]
fn integer_literal_expressions() {
    let e: syn::Expr = syn::parse_str("-5i8").expect("parses");
    assert_eq!(body::int_literal(&e), Some((-5, Some(Int::I8))));
    let e: syn::Expr = syn::parse_str("(7)").expect("parses");
    assert_eq!(body::int_literal(&e), Some((7, None)));
    let e: syn::Expr = syn::parse_str("7f32").expect("parses");
    assert_eq!(body::int_literal(&e), None);
}

#[test]
fn rule_ids_are_unique_and_prefixed() {
    let mut seen = BTreeSet::new();
    for (id, what) in RULES {
        assert!(id.starts_with("R-RS-"), "{id}");
        assert!(!what.is_empty());
        assert!(seen.insert(*id), "{id} twice");
    }
}

#[test]
fn every_reported_rule_is_listed() {
    let src = [
        include_str!("../rust_parse.rs"),
        include_str!("parse_body.rs"),
        include_str!("parse_ty.rs"),
    ]
    .concat();
    let listed: Vec<&str> = RULES.iter().map(|(id, _)| *id).collect();
    for (i, _) in src.match_indices("\"R-RS-") {
        let rest = &src[i + 1..];
        let id = &rest[..rest.find('"').unwrap_or(rest.len())];
        assert!(listed.contains(&id), "{id} is reported but not in RULES");
    }
}
