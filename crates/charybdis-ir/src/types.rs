//! C type model, a parser for clang's printed type names and a declarator
//! printer. Target data model: LP64 (x86_64 Linux), the model Scylla's
//! `DataModel.ml` records at its own build time.

use std::fmt;

/// Conversion rank of the standard integer types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IntRank {
    /// `signed char` / `unsigned char`.
    Char,
    /// `short`.
    Short,
    /// `int`.
    Int,
    /// `long`.
    Long,
    /// `long long`.
    LongLong,
    /// `__int128`.
    Int128,
}

impl IntRank {
    /// Width in bits under LP64.
    pub fn bits(self) -> u32 {
        match self {
            IntRank::Char => 8,
            IntRank::Short => 16,
            IntRank::Int => 32,
            IntRank::Long | IntRank::LongLong => 64,
            IntRank::Int128 => 128,
        }
    }
}

/// An unqualified C type.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    /// `void`.
    Void,
    /// `_Bool`.
    Bool,
    /// Plain `char` (signed on the supported target).
    Char,
    /// A standard integer type other than plain `char` and `_Bool`.
    Int {
        /// Signedness.
        signed: bool,
        /// Rank.
        rank: IntRank,
    },
    /// `float`.
    Float,
    /// `double`.
    Double,
    /// `long double`.
    LongDouble,
    /// A typedef name.
    Named(String),
    /// `struct tag` or `union tag`.
    Record {
        /// True for unions.
        union: bool,
        /// Tag (synthetic for anonymous records).
        tag: String,
    },
    /// `enum tag`.
    Enum(String),
    /// Pointer to the inner type.
    Pointer(Box<QType>),
    /// Array; `None` is an incomplete array `[]`.
    Array(Box<QType>, Option<u64>),
    /// Function type.
    Func {
        /// Return type.
        ret: Box<QType>,
        /// Parameter types.
        params: Vec<QType>,
        /// Trailing `...`.
        variadic: bool,
    },
    /// A type charybdis does not model; carried verbatim and always rejected.
    Unknown(String),
}

/// A possibly qualified type.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QType {
    /// The unqualified type.
    pub ty: Type,
    /// `const`.
    pub konst: bool,
    /// `volatile`.
    pub volatile: bool,
}

impl QType {
    /// Unqualified type.
    pub fn new(ty: Type) -> Self {
        QType {
            ty,
            konst: false,
            volatile: false,
        }
    }
    /// `int`.
    pub fn int() -> Self {
        QType::new(Type::Int {
            signed: true,
            rank: IntRank::Int,
        })
    }
    /// A typedef name.
    pub fn named(name: &str) -> Self {
        QType::new(Type::Named(name.to_string()))
    }
    /// Pointer to `self`.
    pub fn ptr_to(self) -> Self {
        QType::new(Type::Pointer(Box::new(self)))
    }
    /// Same type with `const` set.
    pub fn with_const(mut self, konst: bool) -> Self {
        self.konst = konst;
        self
    }
    /// The same type without top-level qualifiers.
    pub fn unqualified(&self) -> Self {
        QType::new(self.ty.clone())
    }
    /// Declares `name` with this type, e.g. `int (*f)(void)`.
    pub fn declare(&self, name: &str) -> String {
        declarator(self, name.to_string())
    }
}

impl fmt::Display for QType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&declarator(self, String::new()))
    }
}

fn quals(t: &QType) -> String {
    let mut s = String::new();
    if t.konst {
        s.push_str("const ");
    }
    if t.volatile {
        s.push_str("volatile ");
    }
    s
}

fn base_name(t: &Type) -> String {
    match t {
        Type::Void => "void".into(),
        Type::Bool => "_Bool".into(),
        Type::Char => "char".into(),
        Type::Int { signed, rank } => {
            let r = match rank {
                IntRank::Char => "char",
                IntRank::Short => "short",
                IntRank::Int => "int",
                IntRank::Long => "long",
                IntRank::LongLong => "long long",
                IntRank::Int128 => "__int128",
            };
            match (signed, rank) {
                (true, IntRank::Char) => "signed char".into(),
                (true, _) => r.into(),
                (false, _) => format!("unsigned {r}"),
            }
        }
        Type::Float => "float".into(),
        Type::Double => "double".into(),
        Type::LongDouble => "long double".into(),
        Type::Named(n) => n.clone(),
        Type::Record { union, tag } => {
            format!("{} {tag}", if *union { "union" } else { "struct" })
        }
        Type::Enum(tag) => format!("enum {tag}"),
        Type::Unknown(s) => s.clone(),
        Type::Pointer(_) | Type::Array(..) | Type::Func { .. } => unreachable!("not a base type"),
    }
}

fn declarator(t: &QType, inner: String) -> String {
    match &t.ty {
        Type::Pointer(p) => {
            let q = quals(t);
            let s = format!("*{}{}", q, inner);
            match p.ty {
                Type::Array(..) | Type::Func { .. } => declarator(p, format!("({s})")),
                _ => declarator(p, s),
            }
        }
        Type::Array(e, n) => {
            let dim = n.map(|n| n.to_string()).unwrap_or_default();
            declarator(e, format!("{inner}[{dim}]"))
        }
        Type::Func {
            ret,
            params,
            variadic,
        } => {
            let mut ps: Vec<String> = params.iter().map(|p| p.to_string()).collect();
            if *variadic {
                ps.push("...".into());
            }
            if ps.is_empty() {
                ps.push("void".into());
            }
            declarator(ret, format!("{inner}({})", ps.join(", ")))
        }
        base => {
            let b = format!("{}{}", quals(t), base_name(base));
            if inner.is_empty() {
                b
            } else {
                format!("{b} {inner}")
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Num(u64),
    Star,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Ellipsis,
    /// `(unnamed struct at file:line:col)` and friends, kept verbatim.
    Anon(String),
}

fn lex(s: &str) -> Option<Vec<Tok>> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i] as char;
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let st = i;
            while i < b.len() && ((b[i] as char).is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Tok::Ident(s[st..i].to_string()));
        } else if c.is_ascii_digit() {
            let st = i;
            while i < b.len() && (b[i] as char).is_ascii_digit() {
                i += 1;
            }
            out.push(Tok::Num(s[st..i].parse().ok()?));
        } else if c == '(' {
            let rest = &s[i..];
            if rest.starts_with("(unnamed") || rest.starts_with("(anonymous") {
                let end = rest.find(')')?;
                out.push(Tok::Anon(rest[..=end].to_string()));
                i += end + 1;
            } else {
                out.push(Tok::LParen);
                i += 1;
            }
        } else {
            let t = match c {
                '*' => Tok::Star,
                ')' => Tok::RParen,
                '[' => Tok::LBracket,
                ']' => Tok::RBracket,
                ',' => Tok::Comma,
                '.' if s[i..].starts_with("...") => {
                    i += 2;
                    Tok::Ellipsis
                }
                _ => return None,
            };
            out.push(t);
            i += 1;
        }
    }
    Some(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn ident(&self) -> Option<&str> {
        match self.peek() {
            Some(Tok::Ident(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    fn qualifier(&mut self, q: &mut QType) -> bool {
        match self.ident() {
            Some("const") => q.konst = true,
            Some("volatile") => q.volatile = true,
            Some("restrict" | "__restrict" | "_Nonnull" | "_Nullable" | "_Null_unspecified") => {}
            _ => return false,
        }
        self.pos += 1;
        true
    }

    fn specifiers(&mut self) -> Option<QType> {
        let mut q = QType::new(Type::Void);
        let (mut signed, mut unsigned, mut longs, mut short) = (false, false, 0u8, false);
        let mut base: Option<Type> = None;
        let mut saw_int_word = false;
        loop {
            if self.qualifier(&mut q) {
                continue;
            }
            let Some(id) = self.ident().map(str::to_string) else {
                break;
            };
            let arith = signed || unsigned || longs > 0 || short || saw_int_word;
            match id.as_str() {
                "signed" => signed = true,
                "unsigned" => unsigned = true,
                "long" => longs += 1,
                "short" => short = true,
                "int" => saw_int_word = true,
                "char" if base.is_none() => base = Some(Type::Char),
                "void" if base.is_none() => base = Some(Type::Void),
                "float" if base.is_none() => base = Some(Type::Float),
                "double" if base.is_none() => base = Some(Type::Double),
                "_Bool" | "bool" if base.is_none() && !arith => base = Some(Type::Bool),
                "__int128" if base.is_none() => {
                    base = Some(Type::Int {
                        signed: true,
                        rank: IntRank::Int128,
                    })
                }
                "struct" | "union" | "enum" if base.is_none() && !arith => {
                    self.pos += 1;
                    let tag = match self.peek()?.clone() {
                        Tok::Ident(t) => t,
                        Tok::Anon(a) => a,
                        _ => return None,
                    };
                    base = Some(match id.as_str() {
                        "enum" => Type::Enum(tag),
                        k => Type::Record {
                            union: k == "union",
                            tag,
                        },
                    });
                }
                _ if base.is_none() && !arith => base = Some(Type::Named(id.clone())),
                _ => break,
            }
            self.pos += 1;
        }
        let ty = match base {
            Some(Type::Char) if unsigned || signed => Type::Int {
                signed: !unsigned,
                rank: IntRank::Char,
            },
            Some(Type::Double) if longs > 0 => Type::LongDouble,
            Some(Type::Int {
                rank: IntRank::Int128,
                ..
            }) => Type::Int {
                signed: !unsigned,
                rank: IntRank::Int128,
            },
            Some(t) => t,
            None if signed || unsigned || longs > 0 || short || saw_int_word => Type::Int {
                signed: !unsigned,
                rank: if short {
                    IntRank::Short
                } else {
                    match longs {
                        0 => IntRank::Int,
                        1 => IntRank::Long,
                        _ => IntRank::LongLong,
                    }
                },
            },
            None => return None,
        };
        q.ty = ty;
        Some(q)
    }

    /// Parses an abstract declarator applied to `base`.
    fn declarator(&mut self, mut base: QType) -> Option<QType> {
        while self.eat(&Tok::Star) {
            base = base.ptr_to();
            while self.qualifier(&mut base) {}
        }
        // A grouping parenthesis starts with `*` or another `(`/`[`.
        let grouping = self.peek() == Some(&Tok::LParen)
            && matches!(
                self.toks.get(self.pos + 1),
                Some(Tok::Star | Tok::LParen | Tok::LBracket)
            );
        if grouping {
            self.pos += 1;
            let start = self.pos;
            let mut depth = 1;
            while depth > 0 {
                match self.peek()? {
                    Tok::LParen => depth += 1,
                    Tok::RParen => depth -= 1,
                    _ => {}
                }
                self.pos += 1;
            }
            let inner: Vec<Tok> = self.toks[start..self.pos - 1].to_vec();
            let outer = self.suffixes(base)?;
            let mut p = Parser {
                toks: inner,
                pos: 0,
            };
            let r = p.declarator(outer)?;
            if p.pos != p.toks.len() {
                return None;
            }
            Some(r)
        } else {
            self.suffixes(base)
        }
    }

    fn suffixes(&mut self, base: QType) -> Option<QType> {
        if self.eat(&Tok::LParen) {
            let mut params = Vec::new();
            let mut variadic = false;
            if !self.eat(&Tok::RParen) {
                loop {
                    if self.eat(&Tok::Ellipsis) {
                        variadic = true;
                    } else {
                        let s = self.specifiers()?;
                        params.push(self.declarator(s)?);
                    }
                    if self.eat(&Tok::RParen) {
                        break;
                    }
                    if !self.eat(&Tok::Comma) {
                        return None;
                    }
                }
            }
            if params.len() == 1 && params[0].ty == Type::Void {
                params.clear();
            }
            return Some(QType::new(Type::Func {
                ret: Box::new(base),
                params,
                variadic,
            }));
        }
        let mut dims = Vec::new();
        while self.eat(&Tok::LBracket) {
            let n = match self.peek() {
                Some(Tok::Num(n)) => {
                    let n = *n;
                    self.pos += 1;
                    Some(n)
                }
                _ => None,
            };
            if !self.eat(&Tok::RBracket) {
                return None;
            }
            dims.push(n);
        }
        let mut t = base;
        for n in dims.into_iter().rev() {
            // Qualifiers of an array belong to its element type.
            t = QType::new(Type::Array(Box::new(t), n));
        }
        Some(t)
    }
}

/// Parses a type name as clang prints it (`qualType` in the JSON AST).
/// Anything outside the modelled grammar becomes [`Type::Unknown`].
pub fn parse_type(s: &str) -> QType {
    let unknown = || QType::new(Type::Unknown(s.to_string()));
    // clang prints `void (int) __attribute__((noreturn))` for a function that
    // does not return. The attribute changes no behaviour, so it is dropped;
    // every other attribute keeps the type unmodelled.
    let plain = s.replace(" __attribute__((noreturn))", "");
    let Some(toks) = lex(&plain) else {
        return unknown();
    };
    let mut p = Parser { toks, pos: 0 };
    let Some(spec) = p.specifiers() else {
        return unknown();
    };
    match p.declarator(spec) {
        Some(t) if p.pos == p.toks.len() => t,
        _ => unknown(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn parses_scalars_and_qualifiers() {
        assert_eq!(parse_type("int"), QType::int());
        assert_eq!(
            parse_type("unsigned long long").ty,
            Type::Int {
                signed: false,
                rank: IntRank::LongLong
            }
        );
        assert_eq!(
            parse_type("signed char").ty,
            Type::Int {
                signed: true,
                rank: IntRank::Char
            }
        );
        assert_eq!(parse_type("char").ty, Type::Char);
        assert_eq!(parse_type("long double").ty, Type::LongDouble);
        assert_eq!(parse_type("_Bool").ty, Type::Bool);
        let pointee_const = |t: &QType| matches!(&t.ty, Type::Pointer(p) if p.konst);
        let t = parse_type("const uint8_t *");
        assert!(!t.konst);
        assert!(pointee_const(&t));
        let t = parse_type("char *const");
        assert!(t.konst);
        assert!(!pointee_const(&t));
    }

    #[test]
    fn parses_arrays_functions_and_records() {
        assert_eq!(parse_type("uint32_t[4]").to_string(), "uint32_t [4]");
        assert_eq!(parse_type("int[2][3]").declare("m"), "int m[2][3]");
        assert_eq!(
            parse_type("int (*)(const uint8_t *, int)").declare("fp"),
            "int (*fp)(const uint8_t *, int)"
        );
        assert_eq!(parse_type("int (void)").declare("main"), "int main(void)");
        assert_eq!(
            parse_type("int (const char *, ...)").declare("printf"),
            "int printf(const char *, ...)"
        );
        assert_eq!(parse_type("struct point *").declare("p"), "struct point *p");
        assert_eq!(parse_type("int (*)[3]").declare("p"), "int (*p)[3]");
        assert_eq!(parse_type("enum color").ty, Type::Enum("color".into()));
        assert_eq!(parse_type("int *restrict").declare("p"), "int *p");
    }

    #[test]
    fn anonymous_records_keep_their_clang_spelling() {
        let t = parse_type("struct (unnamed struct at /a/b.c:3:9)");
        assert_eq!(
            t.ty,
            Type::Record {
                union: false,
                tag: "(unnamed struct at /a/b.c:3:9)".into()
            }
        );
    }

    #[test]
    fn noreturn_is_dropped_and_other_attributes_stay_unmodelled() {
        assert_eq!(
            parse_type("void (int) __attribute__((noreturn))").declare("die"),
            "void die(int)"
        );
        assert_eq!(
            parse_type("void (*)(void) __attribute__((noreturn))").declare("h"),
            "void (*h)(void)"
        );
        assert!(matches!(
            parse_type("int __attribute__((vector_size(16)))").ty,
            Type::Unknown(_)
        ));
    }

    #[test]
    fn unmodelled_types_are_unknown_not_guessed() {
        assert!(matches!(parse_type("_Complex double").ty, Type::Unknown(_)));
        assert!(matches!(parse_type("int ^(void)").ty, Type::Unknown(_)));
        assert!(matches!(parse_type("").ty, Type::Unknown(_)));
    }

    fn arb_type() -> impl Strategy<Value = QType> {
        let leaf = prop_oneof![
            Just(QType::int()),
            Just(QType::new(Type::Char)),
            Just(QType::new(Type::Double)),
            Just(QType::named("uint8_t")),
            Just(QType::new(Type::Record {
                union: false,
                tag: "s".into()
            })),
            Just(QType::new(Type::Int {
                signed: false,
                rank: IntRank::Long
            })),
        ];
        leaf.prop_recursive(4, 16, 3, |inner| {
            prop_oneof![
                (inner.clone(), any::<bool>()).prop_map(|(t, c)| t.ptr_to().with_const(c)),
                (inner.clone(), 1u64..9)
                    .prop_filter("no arrays of functions", |(t, _)| !matches!(
                        t.ty,
                        Type::Func { .. }
                    ))
                    .prop_map(|(t, n)| QType::new(Type::Array(Box::new(t), Some(n)))),
                (inner.clone(), proptest::collection::vec(inner, 0..3))
                    .prop_filter("functions return neither arrays nor functions", |(r, _)| {
                        !matches!(r.ty, Type::Func { .. } | Type::Array(..))
                    })
                    .prop_map(|(r, ps)| QType::new(Type::Func {
                        ret: Box::new(r),
                        params: ps,
                        variadic: false
                    })),
            ]
        })
    }

    proptest! {
        /// IR-1: printing a type and parsing it back is the identity.
        #[test]
        fn print_parse_roundtrip(t in arb_type()) {
            let printed = t.to_string();
            prop_assert_eq!(parse_type(&printed), t, "printed: {}", printed);
        }
    }
}
