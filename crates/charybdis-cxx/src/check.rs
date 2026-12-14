//! The rules of the subset stated on the core tree (docs/bijection.md §6):
//! typing, aliasing at calls, evaluation order, views, control flow, moves.
//! Both importers run them, so S and R obey the same rules by construction.
//!
//! The typing itself is in [`Env`], which the Rust importer also uses to
//! decide where the core is explicit and Rust is not. [`check`] walks a
//! whole program and reports every violation as `R-CORE-*` findings.

mod moves;
mod rules;
mod types;

pub use types::{show, subst_ty, Env, Local, LocalKind, TyResult, TypeError};

use crate::core::Program;
use crate::Finding;

/// Every rule this module can report, with a one-line description.
pub const RULES: &[(&str, &str)] = &[
    ("R-CORE-TYPE", "an expression or statement is ill-typed (operands, arguments, fields, assignments)"),
    ("R-CORE-NAME", "an unknown variable, constant, function, type, field, variant or method"),
    ("R-CORE-CALL", "a call with the wrong number of arguments, or of a method as a function"),
    ("R-CORE-LITERAL", "an integer literal or pattern outside its type, or a negated literal"),
    ("R-CORE-STRING", "a string literal with characters other than printable ASCII, newline and tab"),
    ("R-CORE-IDENT", "a name that is not an identifier of the subset (core::valid_ident)"),
    ("R-CORE-DUPLICATE", "two items, fields, variants, parameters or discriminants with one name or value"),
    ("R-CORE-SHADOW", "a local that reuses the name of a local, parameter or item in scope"),
    ("R-CORE-MAIN", "`main` is missing, does not have the signature `fn() -> i32`, or is called"),
    ("R-CORE-RETURN", "a function that returns a value can reach the end of its body, or a return without a value"),
    ("R-CORE-BREAK", "`break` whose nearest enclosing breakable is a `match`, or `break`/`continue` outside a loop"),
    ("R-CORE-MATCH", "a pattern of the wrong type, a repeated pattern, or a non-exhaustive `match`"),
    ("R-CORE-ALIAS", "an argument borrowed mutably whose root variable another argument mentions (§6.3)"),
    ("R-CORE-ORDER", "operands whose meaning depends on evaluation order (§6.4)"),
    ("R-CORE-VIEW-FIELD", "a struct field of reference or view type"),
    ("R-CORE-VIEW-RETURN", "a function that returns a reference or view"),
    ("R-CORE-VIEW-LOCAL", "a local of reference type, or a view local not initialised from a literal or a view"),
    ("R-CORE-FOR-MUT", "a `for` body that mutates (or, for `iter_mut`, mentions) the container it iterates"),
    ("R-CORE-CLONE", "`.clone()` of a `Copy` value, of a temporary, or of a type that cannot be cloned on both sides"),
    ("R-CORE-MOVE", "a move of a `Copy` value or of a place that cannot be moved from"),
    ("R-CORE-COPY", "a non-`Copy` place used by value without `.clone()` or a move"),
    ("R-CORE-UNWRAP", "`unwrap`/`unwrap_or` of an Option or Result whose payload is not `Copy`"),
    ("R-CORE-USE-AFTER-MOVE", "a moved variable mentioned again"),
    ("R-CORE-MUT", "an assignment, `&mut` borrow or mutating call on a place that is not mutable"),
    ("R-CORE-ASSIGN-VIEW", "an assignment to a reference or view as a whole"),
    ("R-CORE-BORROW", "a borrow anywhere but as an argument, or `&mut` of a temporary"),
    ("R-CORE-DEREF", "an explicit dereference where Rust and C++ auto-dereference"),
    ("R-CORE-EXPR-STMT", "an expression statement that is not a call, or `pop` used as a value"),
    ("R-CORE-TYPE-WF", "a malformed type: unknown name, view inside a container, `()` outside a return type"),
    ("R-CORE-TYPE-ORDER", "a struct that holds by value a type defined after it, or itself"),
    ("R-CORE-WHILE-TRUE", "`while true` (the core writes it as `Loop`)"),
    ("R-CORE-CONST", "a constant whose value is not built from literals and earlier constants"),
    ("R-CORE-SELF", "`self` outside a method"),
    ("R-CORE-CTOR", "a `new` constructor of the wrong shape, or a struct literal of a struct that has one"),
    ("R-CORE-GENERIC", "a type parameter not inferred from the arguments, or a bound not satisfied"),
    ("R-CORE-CLOSURE", "a closure anywhere but a `let`, or one that mutates or moves what it captures"),
    ("R-CORE-DROP", "a value with a destructor that is moved, copied, held in a container, or a temporary"),
];

/// Checks a program; `file` names it in the findings.
pub fn check(p: &Program, file: &str) -> Vec<Finding> {
    let mut out = rules::check_program(p, file);
    out.sort_by(|a, b| a.loc.cmp(&b.loc).then_with(|| a.rule.cmp(&b.rule)));
    out.dedup();
    out
}

#[cfg(test)]
mod tests;
