//! Small accessors on clang's JSON AST nodes.

use crate::core::Pos;
use serde_json::Value;

/// The node's `kind`, `""` when absent (clang prints `{}` for a missing
/// child).
pub fn kind(v: &Value) -> &str {
    v.get("kind").and_then(Value::as_str).unwrap_or("")
}

/// The node's children.
pub fn inner(v: &Value) -> &[Value] {
    v.get("inner")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// A string field.
pub fn s<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// A boolean field, false when absent.
pub fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// The spelled type of a node (`type.qualType`), `""` when absent.
pub fn qual(v: &Value) -> &str {
    v.get("type")
        .and_then(|t| t.get("qualType"))
        .and_then(Value::as_str)
        .unwrap_or("")
}

/// The start of the node's range (see `clang::annotate`).
pub fn pos(v: &Value) -> Pos {
    Pos::new(
        v.get("_line").and_then(Value::as_u64).unwrap_or(0) as u32,
        v.get("_col").and_then(Value::as_u64).unwrap_or(0) as u32,
    )
}

/// The file of the node's range start.
pub fn file(v: &Value) -> &str {
    s(v, "_file").or_else(|| s(v, "_lfile")).unwrap_or("")
}

/// The referenced declaration of a `DeclRefExpr`: its kind and name.
pub fn referenced(v: &Value) -> (&str, &str) {
    let d = v.get("referencedDecl");
    (
        d.and_then(|d| s(d, "kind")).unwrap_or(""),
        d.and_then(|d| s(d, "name")).unwrap_or(""),
    )
}

/// The spelled type of the declaration a `DeclRefExpr` refers to.
pub fn referenced_qual(v: &Value) -> &str {
    v.get("referencedDecl")
        .and_then(|d| d.get("type"))
        .and_then(|t| t.get("qualType"))
        .and_then(Value::as_str)
        .unwrap_or("")
}
