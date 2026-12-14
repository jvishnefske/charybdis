//! C++ type spellings to core types.
//!
//! Types are read from the spelling the program wrote, which clang keeps
//! as the `qualType` sugar of every declaration (`std::size_t`, not its
//! canonical `unsigned long`; `std::string`, not `std::basic_string<char>`).
//! The same parser reads the template arguments the importer takes from
//! the source text (`cb::narrow<std::size_t>`, `std::numeric_limits<T>`).

use crate::core::{Int, Len, Ty};

/// Why a spelling is not a type of the subset: a rule id and a message.
pub type TyError = (&'static str, String);

/// What a bare name denotes in the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameKind {
    /// A struct, an `enum class` or (S1) a sum type of the program.
    Type,
    /// (S1) A type parameter of the enclosing function template.
    Param,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Ident(String),
    Num(String),
    Punct(&'static str),
}

fn lex(s: &str) -> Result<Vec<Tok>, TyError> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i] as char;
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let st = i;
            while i < b.len() && ((b[i] as char).is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Tok::Ident(s[st..i].to_string()));
        } else if c.is_ascii_digit() {
            let st = i;
            while i < b.len() && (b[i] as char).is_ascii_alphanumeric() {
                i += 1;
            }
            out.push(Tok::Num(s[st..i].to_string()));
        } else {
            let two = s.get(i..i + 2).unwrap_or("");
            let p: &'static str = match two {
                "::" => "::",
                "&&" => "&&",
                _ => match c {
                    '<' => "<",
                    '>' => ">",
                    ',' => ",",
                    '&' => "&",
                    '*' => "*",
                    '[' => "[",
                    ']' => "]",
                    '(' => "(",
                    ')' => ")",
                    _ => {
                        return Err(("R-CXX-UNSUPPORTED", format!("type `{s}` is not modelled")));
                    }
                },
            };
            i += p.len();
            out.push(Tok::Punct(p));
        }
    }
    Ok(out)
}

/// A parsed spelling, before it is checked against the subset.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Spelled {
    /// `const`-qualified name with template arguments, then declarators.
    Name {
        konst: bool,
        name: String,
        args: Vec<Arg>,
        decl: Vec<&'static str>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Arg {
    Ty(Spelled),
    Num(String),
}

struct Parser<'a> {
    toks: &'a [Tok],
    i: usize,
    src: &'a str,
}

const BUILTIN_WORDS: &[&str] = &[
    "unsigned", "signed", "int", "long", "short", "char", "float", "double", "wchar_t", "char8_t",
    "char16_t", "char32_t",
];

impl Parser<'_> {
    fn err(&self) -> TyError {
        (
            "R-CXX-UNSUPPORTED",
            format!("type `{}` is not modelled", self.src),
        )
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i)
    }

    fn eat_punct(&mut self, p: &'static str) -> bool {
        if self.peek() == Some(&Tok::Punct(p)) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn eat_ident(&mut self, w: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Ident(x)) if x == w) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn ty(&mut self) -> Result<Spelled, TyError> {
        let mut konst = self.eat_ident("const");
        if self.eat_ident("volatile") {
            return Err(self.err());
        }
        // `struct P` / `enum E` elaborated spellings name the same type.
        let _ = self.eat_ident("struct") || self.eat_ident("enum") || self.eat_ident("class");
        let mut name = String::new();
        // A run of builtin words (`unsigned long`) is one name.
        while let Some(Tok::Ident(w)) = self.peek() {
            if BUILTIN_WORDS.contains(&w.as_str()) {
                if !name.is_empty() {
                    name.push(' ');
                }
                name.push_str(w);
                self.i += 1;
            } else {
                break;
            }
        }
        if name.is_empty() {
            if self.eat_punct("::") {
                name.push_str("::");
            }
            loop {
                match self.peek() {
                    Some(Tok::Ident(w)) => {
                        name.push_str(w);
                        self.i += 1;
                    }
                    _ => return Err(self.err()),
                }
                if self.eat_punct("::") {
                    name.push_str("::");
                } else {
                    break;
                }
            }
        }
        let mut args = Vec::new();
        if self.eat_punct("<") {
            loop {
                if let Some(Tok::Num(n)) = self.peek() {
                    args.push(Arg::Num(n.clone()));
                    self.i += 1;
                } else {
                    args.push(Arg::Ty(self.ty()?));
                }
                if self.eat_punct(",") {
                    continue;
                }
                if self.eat_punct(">") {
                    break;
                }
                return Err(self.err());
            }
        }
        if self.eat_ident("const") {
            konst = true;
        }
        let mut decl = Vec::new();
        loop {
            if self.eat_punct("&&") {
                decl.push("&&");
            } else if self.eat_punct("&") {
                decl.push("&");
            } else if self.eat_punct("*") {
                decl.push("*");
            } else if self.eat_punct("[") {
                // The extent is skipped: any C array is rejected.
                while self.peek().is_some() && !self.eat_punct("]") {
                    self.i += 1;
                }
                decl.push("[]");
            } else if self.eat_ident("const") {
                decl.push("const");
            } else {
                break;
            }
        }
        Ok(Spelled::Name {
            konst,
            name,
            args,
            decl,
        })
    }
}

/// A type spelling, checked against the subset. Returns the type and
/// whether it is `const` at the top (`const std::int32_t`); a `const T&`
/// is a shared reference and not top-level `const`.
pub fn parse(s: &str, names: &dyn Fn(&str) -> Option<NameKind>) -> Result<(Ty, bool), TyError> {
    let toks = lex(s)?;
    let mut p = Parser {
        toks: &toks,
        i: 0,
        src: s,
    };
    let sp = p.ty()?;
    if p.i != toks.len() {
        return Err(p.err());
    }
    convert(&sp, s, names)
}

fn convert(
    sp: &Spelled,
    src: &str,
    names: &dyn Fn(&str) -> Option<NameKind>,
) -> Result<(Ty, bool), TyError> {
    let Spelled::Name {
        konst,
        name,
        args,
        decl,
    } = sp;
    if decl.contains(&"*") {
        return Err(("R-CXX-POINTER", format!("pointer type `{src}`")));
    }
    if decl.contains(&"[]") {
        return Err((
            "R-CXX-C-ARRAY",
            format!("C array type `{src}`; use std::array"),
        ));
    }
    if decl.contains(&"&&") {
        return Err((
            "R-CXX-UNSUPPORTED",
            format!("rvalue reference type `{src}`"),
        ));
    }
    let base = Spelled::Name {
        konst: *konst,
        name: name.clone(),
        args: args.clone(),
        decl: Vec::new(),
    };
    // After the checks above `decl` holds only `&` and `const`, and clang
    // never spells a `const` after a `&` (it would be ignored anyway).
    if decl.first() == Some(&"&") {
        let inner = value_ty(&base, src, names)?;
        if inner.is_view() {
            return Err(("R-CXX-UNSUPPORTED", format!("reference to a view `{src}`")));
        }
        return Ok((
            Ty::Ref {
                inner: Box::new(inner),
                mutable: !konst,
            },
            false,
        ));
    }
    Ok((
        value_ty(&base, src, names)?,
        *konst || decl.contains(&"const"),
    ))
}

/// Exactly `N` type arguments (`std::span<T, 3>` and
/// `std::vector<T, Alloc>` are not in the subset).
fn ty_args<'a, const N: usize>(args: &'a [Arg], src: &str) -> Result<[&'a Spelled; N], TyError> {
    args.iter()
        .map(|a| match a {
            Arg::Ty(t) => Some(t),
            Arg::Num(_) => None,
        })
        .collect::<Option<Vec<_>>>()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| ("R-CXX-UNSUPPORTED", format!("type `{src}`")))
}

/// An owned element type: no `const`, no reference, no view.
fn elem(sp: &Spelled, src: &str, names: &dyn Fn(&str) -> Option<NameKind>) -> Result<Ty, TyError> {
    let (t, konst) = convert(sp, src, names)?;
    if konst || matches!(t, Ty::Ref { .. }) {
        return Err((
            "R-CXX-UNSUPPORTED",
            format!("`const` or reference element type in `{src}`"),
        ));
    }
    Ok(t)
}

/// The literal value of an array length such as `3`, `3UL`, `3UZ`.
pub fn len_value(n: &str) -> Option<u64> {
    let digits: String = n.chars().take_while(|c| c.is_ascii_digit()).collect();
    let suffix = &n[digits.len()..];
    if !matches!(
        suffix.to_ascii_uppercase().as_str(),
        "" | "U" | "UL" | "UZ" | "L" | "LU" | "ZU"
    ) {
        return None;
    }
    digits.parse().ok()
}

fn value_ty(
    sp: &Spelled,
    src: &str,
    names: &dyn Fn(&str) -> Option<NameKind>,
) -> Result<Ty, TyError> {
    let Spelled::Name { name, args, .. } = sp;
    let n = name.strip_prefix("::").unwrap_or(name);
    if args.is_empty() {
        if let Some(i) = Int::from_cxx(n) {
            return Ok(Ty::Int(i));
        }
        match n {
            "bool" => return Ok(Ty::Bool),
            "void" => return Ok(Ty::Unit),
            "std::string" => return Ok(Ty::String),
            "std::string_view" => return Ok(Ty::Str),
            "auto" | "decltype" => {
                return Err((
                    "R-CXX-AUTO",
                    format!("`{src}`: spell the type (auto is not in the subset)"),
                ))
            }
            _ => {}
        }
        if n.split(' ').all(|w| BUILTIN_WORDS.contains(&w)) {
            return Err((
                "R-CXX-TYPE",
                format!("`{n}` is not a type of the subset; use a fixed-width integer type"),
            ));
        }
        if let Some(k) = names(n) {
            return Ok(match k {
                NameKind::Type => Ty::Named(n.to_string()),
                NameKind::Param => Ty::Param(n.to_string()),
            });
        }
        if n == "std::nullptr_t" {
            return Err(("R-CXX-POINTER", format!("`{src}`")));
        }
        return Err(("R-CXX-TYPE", format!("`{n}` is not a type of the subset")));
    }
    match n {
        "std::array" => {
            // `std::array` has exactly a type and a length.
            let (t, len) = match args.as_slice() {
                [Arg::Ty(t), Arg::Num(v)] => (
                    t,
                    Len::Lit(
                        len_value(v).ok_or(("R-CXX-UNSUPPORTED", format!("array length `{v}`")))?,
                    ),
                ),
                [Arg::Ty(t), Arg::Ty(Spelled::Name {
                    name,
                    args,
                    decl,
                    konst: false,
                })] if args.is_empty() && decl.is_empty() && !name.contains("::") => {
                    (t, Len::Const(name.clone()))
                }
                _ => return Err(("R-CXX-UNSUPPORTED", format!("array length in `{src}`"))),
            };
            Ok(Ty::Array(Box::new(elem(t, src, names)?), len))
        }
        "std::span" => {
            let [t] = ty_args(args, src)?;
            let (inner, konst) = convert(t, src, names)?;
            if matches!(inner, Ty::Ref { .. }) || inner.is_view() {
                return Err(("R-CXX-UNSUPPORTED", format!("type `{src}`")));
            }
            Ok(Ty::Slice {
                elem: Box::new(inner),
                mutable: !konst,
            })
        }
        "std::optional" | "std::vector" | "std::unique_ptr" => {
            let [t] = ty_args(args, src)?;
            let t = Box::new(elem(t, src, names)?);
            Ok(match n {
                "std::optional" => Ty::Option(t),
                "std::vector" => Ty::Vec(t),
                _ => Ty::Boxed(t),
            })
        }
        "std::expected" => {
            let [t, e] = ty_args(args, src)?;
            Ok(Ty::Result(
                Box::new(elem(t, src, names)?),
                Box::new(elem(e, src, names)?),
            ))
        }
        _ => Err(("R-CXX-TYPE", format!("`{src}` is not a type of the subset"))),
    }
}

/// The alternatives of `std::variant<A, B>`, for a sum type alias.
pub fn variant_alternatives(s: &str) -> Option<Vec<String>> {
    let toks = lex(s).ok()?;
    let mut p = Parser {
        toks: &toks,
        i: 0,
        src: s,
    };
    let Spelled::Name {
        konst,
        name,
        args,
        decl,
    } = p.ty().ok()?;
    if konst || !decl.is_empty() || name != "std::variant" || p.i != toks.len() {
        return None;
    }
    args.into_iter()
        .map(|a| match a {
            Arg::Ty(Spelled::Name {
                konst: false,
                name,
                args,
                decl,
            }) if args.is_empty() && decl.is_empty() && !name.contains("::") => Some(name),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &str) -> Option<NameKind> {
        match n {
            "P" | "C" => Some(NameKind::Type),
            "T" => Some(NameKind::Param),
            _ => None,
        }
    }

    fn ok(s: &str) -> (Ty, bool) {
        parse(s, &names).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }

    fn rule(s: &str) -> &'static str {
        parse(s, &names).unwrap_err().0
    }

    #[test]
    fn spelled_types_map_to_core_types() {
        assert_eq!(ok("std::int32_t"), (Ty::Int(Int::I32), false));
        assert_eq!(ok("const std::size_t"), (Ty::Int(Int::Usize), true));
        assert_eq!(ok("uint8_t"), (Ty::Int(Int::U8), false));
        assert_eq!(
            ok("const P &"),
            (
                Ty::Ref {
                    inner: Box::new(Ty::Named("P".into())),
                    mutable: false
                },
                false
            )
        );
        assert_eq!(
            ok("std::span<const std::uint8_t>").0,
            Ty::Slice {
                elem: Box::new(Ty::Int(Int::U8)),
                mutable: false
            }
        );
        assert_eq!(
            ok("std::array<std::int32_t, N>").0,
            Ty::Array(Box::new(Ty::Int(Int::I32)), Len::Const("N".into()))
        );
        assert_eq!(
            ok("std::array<std::int32_t, 3UL>").0,
            Ty::Array(Box::new(Ty::Int(Int::I32)), Len::Lit(3))
        );
        assert_eq!(
            ok("std::vector<std::vector<std::string>>").0,
            Ty::Vec(Box::new(Ty::Vec(Box::new(Ty::String))))
        );
        assert_eq!(
            ok("std::expected<T, C>").0,
            Ty::Result(
                Box::new(Ty::Param("T".into())),
                Box::new(Ty::Named("C".into()))
            )
        );
        assert_eq!(ok("void").0, Ty::Unit);
    }

    #[test]
    fn types_outside_the_subset_name_their_rule() {
        assert_eq!(rule("int"), "R-CXX-TYPE");
        assert_eq!(rule("unsigned long"), "R-CXX-TYPE");
        assert_eq!(rule("std::int32_t *"), "R-CXX-POINTER");
        assert_eq!(rule("std::int32_t[3]"), "R-CXX-C-ARRAY");
        assert_eq!(rule("auto"), "R-CXX-AUTO");
        assert_eq!(rule("std::map<P, P>"), "R-CXX-TYPE");
        assert_eq!(rule("Unknown"), "R-CXX-TYPE");
        assert_eq!(rule("std::int32_t &&"), "R-CXX-UNSUPPORTED");
    }

    #[test]
    fn variant_alternatives_are_plain_names() {
        assert_eq!(
            variant_alternatives("std::variant<A, B>"),
            Some(vec!["A".into(), "B".into()])
        );
        assert_eq!(variant_alternatives("std::variant<A, std::int32_t>"), None);
    }
}
