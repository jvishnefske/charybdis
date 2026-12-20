//! RW-9 output lowering (rules R-STRING, R-VARIADIC, R-EXTERN-FN for
//! `printf`, `puts` and `putchar`).
//!
//! Scylla has no strings and no variadic calls, so formatted output is
//! lowered to calls into a five-function runtime that exists once in C
//! (`charybdis_rt.c`) and once in Rust (`charybdis_rt.rs`):
//!
//! ```c
//! printf("n=%d\n", n);     cb_put_bytes(cb_str_1, 2u);
//!                          cb_put_i64((long long)n);
//!                          cb_put_bytes(cb_str_2, 1u);
//! ```
//!
//! Supported: calls whose result is unused, with a literal format made of
//! text, `%%`, `%d %i %u %x %c` with the length modifiers `l`, `ll`, `z`,
//! and `%s` with a literal argument. Anything else (width, precision,
//! floating point, a computed format) is left alone and reported by the
//! checker.

use crate::check::RT_HEADER;
use crate::util::{ordinary_names, rewrite_stmts};
use charybdis_ir::*;

/// C header of the runtime. It is never passed to Scylla, so Scylla treats
/// these functions as external and the Rust refers to
/// `crate::charybdis_rt::*`.
pub const RT_H: &str = "\
/* charybdis runtime: the only I/O the regular subset has. */
#ifndef CHARYBDIS_RT_H
#define CHARYBDIS_RT_H
#ifdef __cplusplus
extern \"C\" {
#endif
void cb_put_bytes(const unsigned char *s, unsigned int n);
void cb_put_i64(long long v);
void cb_put_u64(unsigned long long v);
void cb_put_hex(unsigned long long v);
void cb_put_char(unsigned char c);
#ifdef __cplusplus
}
#endif
#endif
";

/// C implementation of the runtime.
pub const RT_C: &str = "\
/* charybdis runtime, C side. */
#include <stdio.h>
#include \"charybdis_rt.h\"
void cb_put_bytes(const unsigned char *s, unsigned int n) { fwrite(s, 1, n, stdout); }
void cb_put_i64(long long v) { printf(\"%lld\", v); }
void cb_put_u64(unsigned long long v) { printf(\"%llu\", v); }
void cb_put_hex(unsigned long long v) { printf(\"%llx\", v); }
void cb_put_char(unsigned char c) { putchar(c); }
";

/// Rust implementation of the runtime.
pub const RT_RS: &str = "\
//! charybdis runtime, Rust side: same observable output as charybdis_rt.c.
use std::io::Write;

pub fn cb_put_bytes(s: &[u8], n: u32) {
    std::io::stdout().write_all(&s[..n as usize]).unwrap();
}
pub fn cb_put_i64(v: i64) {
    print!(\"{v}\");
}
pub fn cb_put_u64(v: u64) {
    print!(\"{v}\");
}
pub fn cb_put_hex(v: u64) {
    print!(\"{v:x}\");
}
pub fn cb_put_char(c: u8) {
    std::io::stdout().write_all(&[c]).unwrap();
}
";

fn int(signed: bool, rank: IntRank) -> QType {
    QType::new(Type::Int { signed, rank })
}

fn uchar() -> QType {
    int(false, IntRank::Char)
}

/// One piece of a parsed format string.
#[derive(Debug, PartialEq)]
enum Piece {
    Text(Vec<u8>),
    /// Print the next argument with runtime function `.0` after converting
    /// it to type `.1` (what the conversion specifier reads).
    Arg(&'static str, QType),
    /// `%s`: the next argument must be a string literal.
    Str,
}

fn parse_format(fmt: &[u8]) -> Option<Vec<Piece>> {
    let mut out = Vec::new();
    let mut text = Vec::new();
    let mut i = 0;
    while i < fmt.len() {
        if fmt[i] != b'%' {
            text.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1;
        if fmt.get(i) == Some(&b'%') {
            text.push(b'%');
            i += 1;
            continue;
        }
        let mut rank = IntRank::Int;
        match fmt.get(i)? {
            b'l' if fmt.get(i + 1) == Some(&b'l') => {
                rank = IntRank::LongLong;
                i += 2;
            }
            b'l' | b'z' => {
                rank = IntRank::Long;
                i += 1;
            }
            _ => {}
        }
        let conv = *fmt.get(i)?;
        i += 1;
        let piece = match conv {
            b'd' | b'i' => Piece::Arg("cb_put_i64", int(true, rank)),
            b'u' => Piece::Arg("cb_put_u64", int(false, rank)),
            b'x' => Piece::Arg("cb_put_hex", int(false, rank)),
            b'c' if rank == IntRank::Int => Piece::Arg("cb_put_char", uchar()),
            b's' if rank == IntRank::Int => Piece::Str,
            _ => return None,
        };
        if !text.is_empty() {
            out.push(Piece::Text(std::mem::take(&mut text)));
        }
        out.push(piece);
    }
    if !text.is_empty() {
        out.push(Piece::Text(text));
    }
    Some(out)
}

fn str_lit(e: &Expr) -> Option<&[u8]> {
    match &e.strip_implicit().kind {
        ExprKind::StrLit(b) => Some(b),
        _ => None,
    }
}

fn cast(e: Expr, to: &QType) -> Expr {
    let loc = e.loc.clone();
    Expr::new(
        ExprKind::Cast {
            kind: CastKind::Integral,
            implicit: false,
            expr: Box::new(e),
        },
        to.clone(),
        loc,
    )
}

struct Lower<'a> {
    lookup: &'a Program,
    /// Byte strings that became globals, by index.
    strings: Vec<Vec<u8>>,
    prefix: String,
    used: Vec<&'static str>,
}

impl Lower<'_> {
    fn call(&mut self, f: &'static str, args: Vec<Expr>, loc: &Loc) -> Stmt {
        if !self.used.contains(&f) {
            self.used.push(f);
        }
        let callee = Expr::new(
            ExprKind::Ref {
                name: f.into(),
                kind: RefKind::Func,
            },
            QType::new(Type::Void),
            loc.clone(),
        );
        Stmt::new(
            StmtKind::Expr(Expr::new(
                ExprKind::Call(Box::new(callee), args),
                QType::new(Type::Void),
                loc.clone(),
            )),
            loc.clone(),
        )
    }

    fn text(&mut self, bytes: &[u8], loc: &Loc) -> Stmt {
        let idx = match self.strings.iter().position(|s| s == bytes) {
            Some(i) => i,
            None => {
                self.strings.push(bytes.to_vec());
                self.strings.len() - 1
            }
        };
        let elem = uchar().with_const(true);
        let arr = QType::new(Type::Array(
            Box::new(elem.clone()),
            Some(bytes.len() as u64),
        ));
        let g = Expr::new(
            ExprKind::Ref {
                name: format!("{}{}", self.prefix, idx + 1),
                kind: RefKind::Global,
            },
            arr,
            loc.clone(),
        );
        let decayed = Expr::new(
            ExprKind::Cast {
                kind: CastKind::ArrayDecay,
                implicit: true,
                expr: Box::new(g),
            },
            elem.ptr_to(),
            loc.clone(),
        );
        let n = Expr::int(bytes.len() as u128, int(false, IntRank::Int), loc.clone());
        self.call("cb_put_bytes", vec![decayed, n], loc)
    }

    fn value(&mut self, f: &'static str, reads: &QType, arg: Expr, loc: &Loc) -> Stmt {
        // First to the type the conversion specifier reads, then to the
        // 64-bit carrier (which extends by that type's signedness).
        let carrier = match f {
            "cb_put_i64" => int(true, IntRank::LongLong),
            "cb_put_char" => uchar(),
            _ => int(false, IntRank::LongLong),
        };
        let arg = if self.lookup.int_info(&arg.ty) == self.lookup.int_info(reads) {
            arg
        } else {
            cast(arg, reads)
        };
        let arg = if self.lookup.int_info(&arg.ty) == self.lookup.int_info(&carrier) {
            arg
        } else {
            cast(arg, &carrier)
        };
        self.call(f, vec![arg], loc)
    }

    fn lower(&mut self, name: &str, args: &[Expr], loc: &Loc) -> Option<Vec<Stmt>> {
        match (name, args) {
            ("puts", [s]) => {
                let mut b = str_lit(s)?.to_vec();
                b.push(b'\n');
                Some(vec![self.text(&b, loc)])
            }
            ("putchar", [c]) => {
                self.lookup.int_info(&c.ty)?;
                Some(vec![self.value("cb_put_char", &uchar(), c.clone(), loc)])
            }
            ("printf", [fmt, rest @ ..]) => {
                let pieces = parse_format(str_lit(fmt)?)?;
                let mut rest = rest.iter();
                let mut out = Vec::new();
                for piece in pieces {
                    match piece {
                        Piece::Text(t) => out.push(self.text(&t, loc)),
                        Piece::Str => {
                            let s = str_lit(rest.next()?)?.to_vec();
                            if !s.is_empty() {
                                out.push(self.text(&s, loc));
                            }
                        }
                        Piece::Arg(f, reads) => {
                            let a = rest.next()?;
                            self.lookup.int_info(&a.ty)?;
                            out.push(self.value(f, &reads, a.clone(), loc));
                        }
                    }
                }
                if rest.next().is_some() {
                    return None;
                }
                Some(out)
            }
            _ => None,
        }
    }
}

/// Runs the pass. Returns true when the runtime is now used.
pub fn run(p: &mut Program) -> bool {
    let lookup = Program {
        types: p.types.clone(),
        typedefs: p.typedefs.clone(),
        ..Program::default()
    };
    let taken = ordinary_names(p);
    let mut prefix = String::from("cb_str_");
    while taken.iter().any(|n| n.starts_with(&prefix)) {
        prefix.push('_');
    }
    let mut lw = Lower {
        lookup: &lookup,
        strings: Vec::new(),
        prefix,
        used: Vec::new(),
    };
    for f in &mut p.functions {
        let Some(b) = &mut f.body else { continue };
        rewrite_stmts(b, &mut |s| {
            // A call that turns out not to be lowerable must leave no trace.
            let mark = (lw.strings.len(), lw.used.len());
            let lowered = match &s.kind {
                StmtKind::Expr(e) => match &e.strip_implicit().kind {
                    ExprKind::Call(c, args) => match &c.strip_implicit().kind {
                        ExprKind::Ref {
                            name,
                            kind: RefKind::Func,
                        } => lw.lower(name, args, &s.loc),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            };
            lowered.unwrap_or_else(|| {
                lw.strings.truncate(mark.0);
                lw.used.truncate(mark.1);
                vec![s]
            })
        });
    }
    if lw.used.is_empty() {
        return false;
    }
    let loc = Loc::new(RT_HEADER, 1, 1);
    for (i, bytes) in lw.strings.iter().enumerate() {
        let elem = uchar().with_const(true);
        let ty = QType::new(Type::Array(Box::new(elem), Some(bytes.len() as u64)));
        let init = Expr::new(
            ExprKind::InitList(
                bytes
                    .iter()
                    .map(|b| Expr::int(u128::from(*b), QType::int(), Loc::default()))
                    .collect(),
            ),
            ty.clone(),
            Loc::default(),
        );
        p.globals.push(Global {
            var: VarDecl {
                name: format!("{}{}", lw.prefix, i + 1),
                ty,
                init: Some(init),
                storage: Storage::Static,
                loc: Loc::default(),
            },
            defined: true,
            system: false,
        });
    }
    let sig: [(&str, Vec<QType>); 5] = [
        (
            "cb_put_bytes",
            vec![uchar().with_const(true).ptr_to(), int(false, IntRank::Int)],
        ),
        ("cb_put_i64", vec![int(true, IntRank::LongLong)]),
        ("cb_put_u64", vec![int(false, IntRank::LongLong)]),
        ("cb_put_hex", vec![int(false, IntRank::LongLong)]),
        ("cb_put_char", vec![uchar()]),
    ];
    for (name, params) in sig {
        if lw.used.contains(&name) {
            p.functions.push(Function {
                name: name.into(),
                ret: QType::new(Type::Void),
                params: params
                    .into_iter()
                    .enumerate()
                    .map(|(i, ty)| Param {
                        name: format!("arg{i}"),
                        ty,
                    })
                    .collect(),
                variadic: false,
                body: None,
                storage: Storage::None,
                inline: false,
                loc: loc.clone(),
                // Declared by the header, not printed in the output file.
                system: true,
            });
        }
    }
    if !p.local_includes.iter().any(|i| i == RT_HEADER) {
        p.local_includes.push(RT_HEADER.into());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_strings_are_split_into_text_and_conversions() {
        let p = parse_format(b"a%d%%b%lu%c%s").unwrap();
        assert_eq!(
            p,
            vec![
                Piece::Text(b"a".to_vec()),
                Piece::Arg("cb_put_i64", int(true, IntRank::Int)),
                Piece::Text(b"%b".to_vec()),
                Piece::Arg("cb_put_u64", int(false, IntRank::Long)),
                Piece::Arg("cb_put_char", uchar()),
                Piece::Str,
            ]
        );
        assert_eq!(parse_format(b"%lld").unwrap().len(), 1);
    }

    #[test]
    fn unsupported_conversions_are_refused_not_guessed() {
        for f in [&b"%5d"[..], b"%f", b"%.2s", b"%p", b"%", b"%lc", b"%hd"] {
            assert!(
                parse_format(f).is_none(),
                "{:?}",
                String::from_utf8_lossy(f)
            );
        }
    }

    fn call_stmt(name: &str, args: Vec<Expr>) -> Stmt {
        let l = Loc::default();
        Stmt::new(
            StmtKind::Expr(Expr::new(
                ExprKind::Call(
                    Box::new(Expr::new(
                        ExprKind::Ref {
                            name: name.into(),
                            kind: RefKind::Func,
                        },
                        QType::int(),
                        l.clone(),
                    )),
                    args,
                ),
                QType::int(),
                l.clone(),
            )),
            l,
        )
    }

    fn program(body: Vec<Stmt>) -> Program {
        let l = Loc::default();
        let mut p = Program::default();
        p.functions.push(Function {
            name: "main".into(),
            ret: QType::int(),
            params: vec![],
            variadic: false,
            body: Some(Stmt::new(StmtKind::Compound(body), l.clone())),
            storage: Storage::None,
            inline: false,
            loc: l,
            system: false,
        });
        p
    }

    fn s(b: &[u8]) -> Expr {
        Expr::new(ExprKind::StrLit(b.to_vec()), QType::int(), Loc::default())
    }

    fn v(name: &str, ty: QType) -> Expr {
        Expr::new(
            ExprKind::Ref {
                name: name.into(),
                kind: RefKind::Local,
            },
            ty,
            Loc::default(),
        )
    }

    #[test]
    fn printf_becomes_runtime_calls_with_width_correct_casts() {
        let mut p = program(vec![
            call_stmt(
                "printf",
                vec![
                    s(b"n=%d u=%u\n"),
                    v("n", QType::int()),
                    v("n", QType::int()),
                ],
            ),
            call_stmt("puts", vec![s(b"n=")]),
            call_stmt("putchar", vec![v("n", QType::int())]),
        ]);
        assert!(run(&mut p));
        let c = print::program(&p);
        assert!(c.contains("#include \"charybdis_rt.h\""), "{c}");
        assert!(
            c.contains("static const unsigned char cb_str_1[2] = { 110, 61 };"),
            "{c}"
        );
        assert!(
            c.contains("cb_put_bytes(cb_str_1, 2u);\n  cb_put_i64((long long)n);"),
            "{c}"
        );
        // %u reads an unsigned int: convert first, then widen.
        assert!(
            c.contains("cb_put_u64((unsigned long long)(unsigned int)n);"),
            "{c}"
        );
        assert!(c.contains("cb_put_bytes(cb_str_4, 3u);"), "{c}");
        assert!(c.contains("cb_put_char((unsigned char)n);"), "{c}");
        // The runtime prototypes come from the header, not from the output.
        assert!(!c.contains("void cb_put_i64"), "{c}");
        assert!(p
            .function("cb_put_i64")
            .unwrap()
            .loc
            .file
            .ends_with(RT_HEADER));
    }

    #[test]
    fn calls_the_pass_cannot_lower_are_left_untouched() {
        let mut p = program(vec![
            call_stmt("printf", vec![s(b"%f"), v("d", QType::new(Type::Double))]),
            call_stmt("printf", vec![v("fmt", QType::int())]),
            call_stmt("printf", vec![s(b"%d")]),
            call_stmt("printf", vec![s(b"x"), v("extra", QType::int())]),
        ]);
        let before = p.clone();
        assert!(!run(&mut p));
        assert_eq!(p, before);
    }
}
