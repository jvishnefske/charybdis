//! C++ to the core tree: clang's JSON AST (with the runtime header
//! precompiled, so the dump holds only the program), and the subset
//! checker's findings.
//!
//! The importer reads types from the spelling the program wrote (clang's
//! `qualType` sugar), never from the canonical type: `std::size_t` and
//! `std::uint64_t` are both `unsigned long` to clang and different types
//! to the subset. It inserts the nodes C++ leaves implicit (see
//! [`crate::core`]) from the types of the program:
//!
//! - `Borrow{m}` around an owned value bound to a `const T&` / `T&`
//!   parameter (`m` = the parameter's mutability), a `std::span<const T>`
//!   / `std::span<T>`, or a `std::string_view` (shared), and around every
//!   argument of `cb::print` / `cb::println` (a `const T&`); not when the
//!   value already is a reference or a view (a reference parameter, a
//!   span, a string literal).
//! - `Deref` around a reference variable (a reference parameter, a `for`
//!   variable bound by reference, a sum-arm binding, or `(*this)`) used as
//!   a whole value or assigned as a whole.
//! - `Clone` around an owned place of a non-`Copy` type used by value
//!   (initialiser, assigned value, by-value argument, element or field of
//!   a literal, `push_back`, `value_or`, `std::make_optional`), except
//!   `return x;` of a by-value local or parameter, which C++ moves.
//! - `Move` exactly where the program writes `std::move(x)`.

#[path = "cxx/clang.rs"]
mod clang;
#[path = "cxx/expr.rs"]
mod expr;
#[path = "cxx/items.rs"]
mod items;
#[path = "cxx/json.rs"]
mod json;
#[path = "cxx/s1.rs"]
mod s1;
#[path = "cxx/stmt.rs"]
mod stmt;
#[path = "cxx/types.rs"]
mod types;
#[path = "cxx/walk.rs"]
mod walk;

use crate::core::{Pos, Program};
use crate::Finding;
use std::path::Path;

pub use clang::{clangxx, compile_flags, pch, Pch};

/// Every rule this module can report, with a one-line description.
pub const RULES: &[(&str, &str)] = &[
    ("R-CXX-TYPE", "a type outside the subset (int, long, char, unsigned, floats, unscoped enums, other library types)"),
    ("R-CXX-POINTER", "raw pointers, nullptr, new, delete, address-of, `this` as a pointer"),
    ("R-CXX-C-ARRAY", "C arrays; the subset has std::array"),
    ("R-CXX-REF-LOCAL", "a reference local variable"),
    ("R-CXX-REF-RETURN", "a function returning a reference or a view"),
    ("R-CXX-REF-FIELD", "a struct field that is a reference or a view"),
    ("R-CXX-CLASS", "classes, private or protected members, inheritance, virtual functions"),
    ("R-CXX-EXCEPTION", "throw and try"),
    ("R-CXX-CONTROL", "goto, labels, do/while, C for, comma, switch fallthrough or inner break, misplaced default"),
    ("R-CXX-SIDE-EFFECT", "++, --, compound assignment, assignment used as a value"),
    ("R-CXX-AUTO", "auto and decltype"),
    ("R-CXX-ALIAS-TYPE", "typedef, using aliases (other than a std::variant sum), using namespace"),
    ("R-CXX-OVERLOAD", "overloaded functions and default arguments"),
    ("R-CXX-GLOBAL", "global or static variables (only constexpr constants)"),
    ("R-CXX-CAST", "C-style, functional, reinterpret, const and dynamic casts; static_cast to a non-integer"),
    ("R-CXX-UNION", "unions and bit-fields"),
    ("R-CXX-LAMBDA", "lambdas other than `const auto f = [&](..) -> T { .. };`, generic lambdas, captured assignment"),
    ("R-CXX-UNINIT", "a variable not initialised at its declaration"),
    ("R-CXX-IMPLICIT-CONV", "an implicit conversion (other than a literal to a type that holds it)"),
    ("R-CXX-MIXED", "a comparison of operands of different types"),
    ("R-CXX-ARITH", "a raw arithmetic or bitwise operator on integers; the subset writes cb:: helpers"),
    ("R-CXX-INCLUDE", "the file must include \"charybdis.hpp\" first and nothing else"),
    ("R-CXX-PREPROCESSOR", "a preprocessor directive other than the runtime include"),
    ("R-CXX-CLANG", "clang reported an error"),
    ("R-CXX-UNSUPPORTED", "a construct the importer does not model (never guessed)"),
];

/// Imports a C++ file of the subset.
pub fn import(path: &Path) -> Result<Program, Vec<Finding>> {
    let file = path.display().to_string();
    let src = std::fs::read_to_string(path).map_err(|e| {
        vec![crate::finding(
            &file,
            Pos::new(0, 0),
            "R-CXX-CLANG",
            format!("cannot read: {e}"),
        )]
    })?;
    import_named(&src, &file)
}

/// Imports C++ source text (written to a temporary file named `name`).
pub fn import_source(src: &str, name: &str) -> Result<Program, Vec<Finding>> {
    import_named(src, name)
}

fn import_named(src: &str, file: &str) -> Result<Program, Vec<Finding>> {
    let base = Path::new(file)
        .file_name()
        .map(|b| b.to_string_lossy().into_owned())
        .filter(|b| b.ends_with(".cpp") || b.ends_with(".cc") || b.ends_with(".cxx"))
        .unwrap_or_else(|| "input.cpp".into());
    let mut findings = include_findings(src, file);
    if findings.iter().any(|f| f.rule == "R-CXX-INCLUDE") {
        // Another header would be parsed (and dumped) in full, hundreds
        // of megabytes for the standard ones: the include is reason
        // enough to reject, so clang is not run.
        return Err(findings);
    }
    let dump = match clang::dump(src, &base) {
        Ok(d) => d,
        Err(e) => {
            findings.push(crate::finding(file, Pos::new(0, 0), "R-CXX-CLANG", e));
            return Err(findings);
        }
    };
    let Some(ast) = dump.ast else {
        for (l, c, m) in dump.errors {
            findings.push(crate::finding(file, Pos::new(l, c), "R-CXX-CLANG", m));
        }
        return Err(findings);
    };
    let mut w = walk::Walker::new(file, &dump.main_file, src);
    let mut program = w.program(&ast);
    crate::core::normalize(&mut program);
    findings.append(&mut w.findings);
    if findings.is_empty() {
        findings = crate::check::check(&program, file);
    }
    if findings.is_empty() {
        Ok(program)
    } else {
        findings.sort_by_key(|a| (a.loc.1, a.loc.2));
        findings.dedup();
        Err(findings)
    }
}

/// The preprocessor rules, from the source lines: the first line of code
/// is `#include "charybdis.hpp"`, and there is no other directive.
pub(crate) fn include_findings(src: &str, file: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut in_comment = false;
    let mut seen_include = false;
    let mut seen_code = false;
    for (i, raw) in src.lines().enumerate() {
        // Drop comments (block comments may span lines).
        let mut line = String::new();
        let b = raw.as_bytes();
        let mut j = 0;
        while j < b.len() {
            if in_comment {
                if raw[j..].starts_with("*/") {
                    in_comment = false;
                    j += 2;
                } else {
                    j += 1;
                }
            } else if raw[j..].starts_with("/*") {
                in_comment = true;
                j += 2;
            } else if raw[j..].starts_with("//") {
                break;
            } else {
                line.push(b[j] as char);
                j += 1;
            }
        }
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let col = (raw.len() - raw.trim_start().len()) as u32 + 1;
        let p = Pos::new(i as u32 + 1, col);
        if let Some(d) = t.strip_prefix('#') {
            let d = d.trim_start();
            if let Some(target) = d.strip_prefix("include") {
                let target = target.trim();
                if target == "\"charybdis.hpp\"" && !seen_include && !seen_code {
                    seen_include = true;
                } else {
                    out.push(crate::finding(
                        file,
                        p,
                        "R-CXX-INCLUDE",
                        format!("`#include {target}`: a program includes \"charybdis.hpp\" first and nothing else"),
                    ));
                }
            } else {
                out.push(crate::finding(
                    file,
                    p,
                    "R-CXX-PREPROCESSOR",
                    format!("`#{d}`: no preprocessor directives besides the runtime include"),
                ));
            }
            continue;
        }
        if !seen_include && !seen_code {
            out.push(crate::finding(
                file,
                p,
                "R-CXX-INCLUDE",
                "the first line of code must be `#include \"charybdis.hpp\"`",
            ));
        }
        seen_code = true;
    }
    if !seen_include && !seen_code {
        out.push(crate::finding(
            file,
            Pos::new(1, 1),
            "R-CXX-INCLUDE",
            "the program does not include \"charybdis.hpp\"",
        ));
    }
    out
}
