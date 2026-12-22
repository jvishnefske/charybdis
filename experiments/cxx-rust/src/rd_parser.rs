//! Q2 Spike B: hand-written lexer + recursive-descent parser for the C++17
//! vertical slice, producing [`crate::slice_ir::Program`] directly without
//! invoking clang.

use crate::slice_ir::{
    BinOp, BuiltinMethod, Diag, Expr, FuncDef, Param, Program, Stmt, StructDef, Ty, UnOp,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
enum TokKind {
    Ident(String),
    Int(i64, Option<String>),
    Str(String),
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semi,
    Comma,
    Dot,
    ColonColon,
    Plus,
    PlusPlus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    Eq,
    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    Amp,
    AmpAmp,
    PipePipe,
    Eof,
}

#[derive(Clone, Debug)]
struct Tok {
    kind: TokKind,
    line: u32,
    col: u32,
}

fn lex(src: &str, file: &str) -> Result<Vec<Tok>, Vec<Diag>> {
    let mut lx = Lexer {
        src,
        bytes: src.as_bytes(),
        file,
        i: 0,
        line: 1,
        col: 1,
        toks: Vec::new(),
        diags: Vec::new(),
    };
    while lx.i < lx.bytes.len() {
        lx.step();
    }
    lx.toks.push(Tok {
        kind: TokKind::Eof,
        line: lx.line,
        col: lx.col,
    });
    if lx.diags.is_empty() {
        Ok(lx.toks)
    } else {
        Err(lx.diags)
    }
}

/// Byte-level scanner state for [`lex`].
struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    file: &'a str,
    i: usize,
    line: u32,
    col: u32,
    toks: Vec<Tok>,
    diags: Vec<Diag>,
}

impl Lexer<'_> {
    /// Byte at offset `k` from the cursor, if any.
    fn at(&self, k: usize) -> Option<u8> {
        self.bytes.get(self.i + k).copied()
    }

    /// Advances the cursor by one byte on the current line.
    fn advance(&mut self) {
        self.i += 1;
        self.col += 1;
    }

    /// Advances while `pred` holds for the byte under the cursor.
    fn advance_while(&mut self, pred: impl Fn(u8) -> bool) {
        while self.at(0).is_some_and(&pred) {
            self.advance();
        }
    }

    fn push(&mut self, kind: TokKind, col: u32) {
        self.toks.push(Tok {
            kind,
            line: self.line,
            col,
        });
    }

    /// Consumes whitespace, a comment, a directive or one token.
    fn step(&mut self) {
        let b = self.bytes[self.i];
        let next = self.at(1);
        match b {
            b'\n' => {
                self.i += 1;
                self.line += 1;
                self.col = 1;
            }
            _ if b.is_ascii_whitespace() => self.advance(),
            b'/' if next == Some(b'/') => self.skip_line(),
            b'/' if next == Some(b'*') => self.skip_block_comment(),
            b'#' => self.directive(),
            b'"' => self.string(),
            _ if b.is_ascii_digit() => self.number(),
            _ if b.is_ascii_alphabetic() || b == b'_' => self.ident(),
            _ => self.punct(b, next),
        }
    }

    /// Skips to the end of the line (a `//` comment); the newline itself is
    /// left for [`Lexer::step`].
    fn skip_line(&mut self) {
        while self.i < self.bytes.len() && self.bytes[self.i] != b'\n' {
            self.i += 1;
        }
    }

    fn skip_block_comment(&mut self) {
        self.i += 2;
        self.col += 2;
        while self.i + 1 < self.bytes.len()
            && !(self.bytes[self.i] == b'*' && self.bytes[self.i + 1] == b'/')
        {
            if self.bytes[self.i] == b'\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
            self.i += 1;
        }
        self.i = (self.i + 2).min(self.bytes.len());
        self.col += 2;
    }

    /// A preprocessor line; only `#include` is accepted.
    fn directive(&mut self) {
        let (start, start_col) = (self.i, self.col);
        self.skip_line();
        let directive = self.src[start..self.i].trim();
        if !directive.starts_with("#include") {
            self.diags.push(Diag::new(
                self.file,
                self.line,
                start_col,
                "E-CPP-PREPROC",
                format!("unsupported preprocessor directive: `{directive}`"),
            ));
        }
    }

    fn string(&mut self) {
        let start_col = self.col;
        self.advance();
        let mut s = String::new();
        while let Some(c) = self.at(0).filter(|&c| c != b'"') {
            s.push(c as char);
            self.advance();
        }
        if self.i < self.bytes.len() {
            self.advance();
        }
        self.push(TokKind::Str(s), start_col);
    }

    /// Decimal integer with an optional alphabetic suffix (`LL`, `U`, ...).
    fn number(&mut self) {
        let (start, start_col) = (self.i, self.col);
        self.advance_while(|c| c.is_ascii_digit());
        let num: i64 = self.src[start..self.i].parse().unwrap_or(0);
        let suf_start = self.i;
        self.advance_while(|c| c.is_ascii_alphabetic());
        let suf = (suf_start < self.i).then(|| self.src[suf_start..self.i].to_string());
        self.push(TokKind::Int(num, suf), start_col);
    }

    fn ident(&mut self) {
        let (start, start_col) = (self.i, self.col);
        self.advance_while(|c| c.is_ascii_alphanumeric() || c == b'_');
        let text = self.src[start..self.i].to_string();
        self.push(TokKind::Ident(text), start_col);
    }

    fn punct(&mut self, b: u8, next: Option<u8>) {
        let start_col = self.col;
        let Some((kind, len)) = punct_kind(b, next) else {
            self.diags.push(Diag::new(
                self.file,
                self.line,
                start_col,
                "E-SYNTAX",
                format!("unexpected character `{}`", b as char),
            ));
            self.advance();
            return;
        };
        self.push(kind, start_col);
        self.i += len;
        self.col += len as u32;
    }
}

/// Punctuator starting with `b` (and `next`, for two-byte ones) and its length.
fn punct_kind(b: u8, next: Option<u8>) -> Option<(TokKind, usize)> {
    Some(match (b, next) {
        (b':', Some(b':')) => (TokKind::ColonColon, 2),
        (b'+', Some(b'+')) => (TokKind::PlusPlus, 2),
        (b'=', Some(b'=')) => (TokKind::EqEq, 2),
        (b'!', Some(b'=')) => (TokKind::BangEq, 2),
        (b'<', Some(b'=')) => (TokKind::Le, 2),
        (b'>', Some(b'=')) => (TokKind::Ge, 2),
        (b'&', Some(b'&')) => (TokKind::AmpAmp, 2),
        (b'|', Some(b'|')) => (TokKind::PipePipe, 2),
        (b'(', _) => (TokKind::LParen, 1),
        (b')', _) => (TokKind::RParen, 1),
        (b'{', _) => (TokKind::LBrace, 1),
        (b'}', _) => (TokKind::RBrace, 1),
        (b'[', _) => (TokKind::LBracket, 1),
        (b']', _) => (TokKind::RBracket, 1),
        (b';', _) => (TokKind::Semi, 1),
        (b',', _) => (TokKind::Comma, 1),
        (b'.', _) => (TokKind::Dot, 1),
        (b'+', _) => (TokKind::Plus, 1),
        (b'-', _) => (TokKind::Minus, 1),
        (b'*', _) => (TokKind::Star, 1),
        (b'/', _) => (TokKind::Slash, 1),
        (b'%', _) => (TokKind::Percent, 1),
        (b'!', _) => (TokKind::Bang, 1),
        (b'=', _) => (TokKind::Eq, 1),
        (b'<', _) => (TokKind::Lt, 1),
        (b'>', _) => (TokKind::Gt, 1),
        (b'&', _) => (TokKind::Amp, 1),
        _ => return None,
    })
}

/// Parses C++17 vertical-slice source directly into normalized [`Program`].
pub fn parse_cxx_rd(src: &str, file: &str) -> Result<Program, Vec<Diag>> {
    let toks = lex(src, file)?;
    let mut p = Parser {
        file,
        toks,
        pos: 0,
        diags: Vec::new(),
        structs: BTreeMap::new(),
        fn_sigs: BTreeMap::new(),
        locals: BTreeMap::new(),
        cur_ret: Ty::Void,
    };
    let mut structs = Vec::new();
    let mut raw_funcs: Vec<(FuncDef, bool)> = Vec::new();

    // First pass: parse all top-level items into declarations/definitions.
    // Struct definitions are parsed immediately; function bodies are parsed in a
    // second pass once all struct and function signatures are known, or we record
    // prototypes and support forward declarations.
    let mut fn_body_spans: Vec<(FuncDef, usize)> = Vec::new();
    while !p.at(&TokKind::Eof) {
        if p.at_ident("struct") {
            if let Some(s) = p.parse_struct() {
                p.structs.insert(s.name.clone(), s.clone());
                structs.push(s);
            } else {
                break;
            }
        } else if p.at_ident("class") {
            let t = p.peek();
            p.err(
                t.line,
                t.col,
                "E-CLASS",
                "classes are outside the subset; use struct",
            );
            break;
        } else if p.at_ident("template") {
            let t = p.peek();
            p.err(
                t.line,
                t.col,
                "E-TEMPLATE",
                "templates are outside the vertical slice",
            );
            break;
        } else if p.at_ident("namespace") || p.at_ident("using") {
            let t = p.peek();
            p.err(
                t.line,
                t.col,
                "E-NAMESPACE",
                "namespaces/using are outside the vertical slice",
            );
            break;
        } else if let Some((sig, body_pos)) = p.parse_func_header_and_skip_body() {
            p.fn_sigs.insert(
                sig.name.clone(),
                (
                    sig.params.iter().map(|pm| pm.ty.clone()).collect(),
                    sig.ret.clone(),
                ),
            );
            if let Some(bp) = body_pos {
                fn_body_spans.push((sig, bp));
            }
        } else {
            break;
        }
    }

    // Second pass: parse each function body with full signature table available.
    for (mut func, body_pos) in fn_body_spans {
        p.pos = body_pos;
        p.cur_ret = func.ret.clone();
        p.locals.clear();
        for pm in &func.params {
            p.locals.insert(pm.name.clone(), pm.ty.clone());
        }
        func.body = p.parse_block();
        raw_funcs.push((func, true));
    }

    if !p.diags.is_empty() {
        return Err(p.diags);
    }

    let mut prog = Program {
        structs,
        funcs: raw_funcs.into_iter().map(|(f, _)| f).collect(),
    };
    prog.normalize();
    Ok(prog)
}

struct Parser<'a> {
    file: &'a str,
    toks: Vec<Tok>,
    pos: usize,
    diags: Vec<Diag>,
    structs: BTreeMap<String, StructDef>,
    fn_sigs: BTreeMap<String, (Vec<Ty>, Ty)>,
    locals: BTreeMap<String, Ty>,
    cur_ret: Ty,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos.min(self.toks.len() - 1)]
    }

    fn peek_at(&self, offset: usize) -> &Tok {
        &self.toks[(self.pos + offset).min(self.toks.len() - 1)]
    }

    fn at(&self, k: &TokKind) -> bool {
        &self.peek().kind == k
    }

    fn at_ident(&self, s: &str) -> bool {
        matches!(&self.peek().kind, TokKind::Ident(id) if id == s)
    }

    fn bump(&mut self) -> Tok {
        let t = self.peek().clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn err(&mut self, line: u32, col: u32, rule: &str, msg: impl Into<String>) {
        self.diags.push(Diag::new(self.file, line, col, rule, msg));
    }

    fn expect(&mut self, k: &TokKind) -> bool {
        if self.at(k) {
            self.bump();
            true
        } else {
            let t = self.peek().clone();
            self.err(
                t.line,
                t.col,
                "E-SYNTAX",
                format!("expected {k:?}, found {:?}", t.kind),
            );
            false
        }
    }

    fn expect_ident(&mut self) -> Option<String> {
        let t = self.bump();
        match t.kind {
            TokKind::Ident(s) => Some(s),
            other => {
                self.err(
                    t.line,
                    t.col,
                    "E-SYNTAX",
                    format!("expected identifier, found {other:?}"),
                );
                None
            }
        }
    }

    fn parse_ty(&mut self, allow_plain_int_for_main: bool) -> Option<Ty> {
        let is_const = if self.at_ident("const") {
            self.bump();
            true
        } else {
            false
        };

        let start = self.peek().clone();
        let base = if self.at_ident("std") && self.peek_at(1).kind == TokKind::ColonColon {
            self.bump();
            self.bump();
            let name = self.expect_ident()?;
            match name.as_str() {
                "int32_t" => Ty::I32,
                "int64_t" => Ty::I64,
                "uint32_t" => Ty::U32,
                "uint64_t" => Ty::U64,
                "size_t" => Ty::USize,
                "vector" => {
                    self.expect(&TokKind::Lt);
                    let elem = self.parse_ty(false)?;
                    self.expect(&TokKind::Gt);
                    Ty::Vec(Box::new(elem))
                }
                "array" => {
                    self.expect(&TokKind::Lt);
                    let elem = self.parse_ty(false)?;
                    self.expect(&TokKind::Comma);
                    let len = match self.bump().kind {
                        TokKind::Int(v, _) if v >= 0 => v as usize,
                        other => {
                            self.err(
                                start.line,
                                start.col,
                                "E-TYPE",
                                format!("expected array length, found {other:?}"),
                            );
                            return None;
                        }
                    };
                    self.expect(&TokKind::Gt);
                    Ty::Array(Box::new(elem), len)
                }
                other => {
                    self.err(
                        start.line,
                        start.col,
                        "E-TYPE",
                        format!("unsupported std type `std::{other}`"),
                    );
                    return None;
                }
            }
        } else {
            let name = self.expect_ident()?;
            match name.as_str() {
                "bool" => Ty::Bool,
                "void" => Ty::Void,
                "int" if allow_plain_int_for_main => Ty::I32,
                "auto" => {
                    self.err(
                        start.line,
                        start.col,
                        "E-AUTO",
                        "`auto` is forbidden; write explicit type",
                    );
                    return None;
                }
                "int" | "long" | "short" | "char" | "unsigned" | "float" | "double" => {
                    self.err(
                        start.line,
                        start.col,
                        "E-TYPE",
                        format!("platform-dependent or float type `{name}` is outside the subset"),
                    );
                    return None;
                }
                other => Ty::Struct(other.to_string()),
            }
        };

        if self.at(&TokKind::Star) {
            let t = self.bump();
            self.err(
                t.line,
                t.col,
                "E-PTR",
                "raw pointers are outside the subset",
            );
            return None;
        }
        if self.at(&TokKind::Amp) {
            self.bump();
            return Some(Ty::Ref {
                inner: Box::new(base),
                is_mut: !is_const,
            });
        }
        Some(base)
    }

    fn parse_struct(&mut self) -> Option<StructDef> {
        self.bump(); // `struct`
        let name = self.expect_ident()?;
        if !self.expect(&TokKind::LBrace) {
            return None;
        }
        let mut fields = Vec::new();
        while !self.at(&TokKind::RBrace) && !self.at(&TokKind::Eof) {
            let fty = self.parse_ty(false)?;
            if fty.is_ref() {
                let t = self.peek().clone();
                self.err(
                    t.line,
                    t.col,
                    "E-REF-FIELD",
                    "reference fields are forbidden",
                );
                return None;
            }
            let fname = self.expect_ident()?;
            self.expect(&TokKind::Semi);
            fields.push((fname, fty));
        }
        self.expect(&TokKind::RBrace);
        self.expect(&TokKind::Semi);
        Some(StructDef { name, fields })
    }

    fn parse_func_header_and_skip_body(&mut self) -> Option<(FuncDef, Option<usize>)> {
        let save = self.pos;
        let is_plain_int = self.at_ident("int");
        let ret = self.parse_ty(true)?;
        let name = self.expect_ident()?;
        if is_plain_int && name != "main" {
            let t = self.toks[save].clone();
            self.err(
                t.line,
                t.col,
                "E-TYPE",
                "`int` is only permitted as the return type of `main`",
            );
            return None;
        }
        if ret.is_ref() {
            let t = self.toks[save].clone();
            self.err(
                t.line,
                t.col,
                "E-REF-RETURN",
                "returning a reference is forbidden",
            );
            return None;
        }
        self.expect(&TokKind::LParen);
        let mut params = Vec::new();
        while !self.at(&TokKind::RParen) && !self.at(&TokKind::Eof) {
            let pty = self.parse_ty(false)?;
            let pname = self.expect_ident()?;
            params.push(Param {
                name: pname,
                ty: pty,
                is_mut: false,
            });
            if !self.at(&TokKind::RParen) {
                self.expect(&TokKind::Comma);
            }
        }
        self.expect(&TokKind::RParen);

        if self.at(&TokKind::Semi) {
            self.bump();
            return Some((
                FuncDef {
                    name,
                    params,
                    ret,
                    body: Vec::new(),
                },
                None,
            ));
        }
        let body_pos = self.pos;
        if !self.expect(&TokKind::LBrace) {
            return None;
        }
        let mut depth = 1usize;
        while depth > 0 && !self.at(&TokKind::Eof) {
            match self.bump().kind {
                TokKind::LBrace => depth += 1,
                TokKind::RBrace => depth -= 1,
                _ => {}
            }
        }
        Some((
            FuncDef {
                name,
                params,
                ret,
                body: Vec::new(),
            },
            Some(body_pos),
        ))
    }

    fn parse_block(&mut self) -> Vec<Stmt> {
        let mut stmts = Vec::new();
        if !self.expect(&TokKind::LBrace) {
            return stmts;
        }
        while !self.at(&TokKind::RBrace) && !self.at(&TokKind::Eof) {
            if let Some(s) = self.parse_stmt() {
                stmts.push(s);
            } else {
                break;
            }
        }
        self.expect(&TokKind::RBrace);
        stmts
    }

    fn is_type_start(&self) -> bool {
        match &self.peek().kind {
            TokKind::Ident(s) => {
                matches!(
                    s.as_str(),
                    "const"
                        | "std"
                        | "bool"
                        | "auto"
                        | "int"
                        | "long"
                        | "short"
                        | "char"
                        | "unsigned"
                        | "float"
                        | "double"
                ) || (self.structs.contains_key(s)
                    && matches!(
                        self.peek_at(1).kind,
                        TokKind::Ident(_) | TokKind::Amp | TokKind::Star
                    ))
            }
            _ => false,
        }
    }

    fn parse_stmt(&mut self) -> Option<Stmt> {
        let t = self.peek().clone();
        if self.at_ident("goto") {
            self.err(t.line, t.col, "E-CONTROL", "`goto` is outside the subset");
            return None;
        }
        if self.at_ident("try") || self.at_ident("throw") {
            self.err(t.line, t.col, "E-EXC", "exceptions are outside the subset");
            return None;
        }
        if self.at_ident("if") {
            return self.parse_if();
        }
        if self.at_ident("while") {
            return self.parse_while();
        }
        if self.at_ident("for") {
            return self.parse_for(&t);
        }
        if self.at_ident("return") {
            return self.parse_return();
        }
        if self.at_ident("slice_rt") && self.peek_at(1).kind == TokKind::ColonColon {
            return self.parse_print(&t);
        }
        if self.is_type_start() {
            return self.parse_local(&t);
        }
        self.parse_assign_or_expr()
    }

    /// `( expr )` after a control keyword.
    fn parse_paren_cond(&mut self) -> Option<Expr> {
        self.expect(&TokKind::LParen);
        let (cond, _) = self.parse_expr(None)?;
        self.expect(&TokKind::RParen);
        Some(cond)
    }

    fn parse_if(&mut self) -> Option<Stmt> {
        self.bump();
        let cond = self.parse_paren_cond()?;
        let then_body = self.parse_block();
        let else_body = if self.at_ident("else") {
            self.bump();
            if self.at_ident("if") {
                vec![self.parse_stmt()?]
            } else {
                self.parse_block()
            }
        } else {
            Vec::new()
        };
        Some(Stmt::If {
            cond,
            then_body,
            else_body,
        })
    }

    fn parse_while(&mut self) -> Option<Stmt> {
        self.bump();
        let cond = self.parse_paren_cond()?;
        let body = self.parse_block();
        Some(Stmt::While { cond, body })
    }

    /// Reads an identifier that must name the loop variable `var`, reporting
    /// `msg` at the `for` keyword `t` otherwise.
    fn expect_loop_var(&mut self, var: &str, t: &Tok, msg: &str) -> Option<()> {
        let got = self.expect_ident()?;
        if got != var {
            self.err(t.line, t.col, "E-FOR", msg);
            return None;
        }
        Some(())
    }

    /// `for (T v = start; v < end; ++v) { ... }`, the only loop form in the slice.
    fn parse_for(&mut self, t: &Tok) -> Option<Stmt> {
        self.bump();
        self.expect(&TokKind::LParen);
        let ty = self.parse_ty(false)?;
        let var = self.expect_ident()?;
        self.expect(&TokKind::Eq);
        let (start, _) = self.parse_expr(Some(&ty))?;
        self.expect(&TokKind::Semi);
        self.expect_loop_var(&var, t, "range for condition must compare loop var")?;
        self.expect(&TokKind::Lt);
        let (end, _) = self.parse_expr(Some(&ty))?;
        self.expect(&TokKind::Semi);
        self.expect(&TokKind::PlusPlus);
        self.expect_loop_var(&var, t, "range for increment must be ++var")?;
        self.expect(&TokKind::RParen);
        let prev = self.locals.insert(var.clone(), ty.clone());
        let body = self.parse_block();
        if let Some(old) = prev {
            self.locals.insert(var.clone(), old);
        } else {
            self.locals.remove(&var);
        }
        Some(Stmt::ForRange {
            var,
            ty,
            start,
            end,
            body,
        })
    }

    fn parse_return(&mut self) -> Option<Stmt> {
        self.bump();
        if self.at(&TokKind::Semi) {
            self.bump();
            return Some(Stmt::Return(None));
        }
        let expected_ret = self.cur_ret.clone();
        let (val, _) = self.parse_expr(Some(&expected_ret))?;
        self.expect(&TokKind::Semi);
        Some(Stmt::Return(Some(val)))
    }

    /// `slice_rt::println(expr);`
    fn parse_print(&mut self, t: &Tok) -> Option<Stmt> {
        self.bump();
        self.bump();
        let func = self.expect_ident()?;
        if func != "println" {
            self.err(t.line, t.col, "E-CALL", format!("unknown slice_rt::{func}"));
            return None;
        }
        self.expect(&TokKind::LParen);
        let (arg, _) = self.parse_expr(None)?;
        self.expect(&TokKind::RParen);
        self.expect(&TokKind::Semi);
        Some(Stmt::Print(arg))
    }

    /// `[const] T name = init;`
    fn parse_local(&mut self, t: &Tok) -> Option<Stmt> {
        let is_const = self.at_ident("const");
        let ty = self.parse_ty(false)?;
        if ty.is_ref() {
            self.err(
                t.line,
                t.col,
                "E-REF-LOCAL",
                "reference locals are forbidden",
            );
            return None;
        }
        let name = self.expect_ident()?;
        if self.at(&TokKind::Semi) {
            self.err(t.line, t.col, "E-UNINIT", "variable must be initialised");
            return None;
        }
        self.expect(&TokKind::Eq);
        let (raw_init, _) = self.parse_expr(Some(&ty))?;
        let init = self.coerce_rvalue(raw_init, &ty);
        self.expect(&TokKind::Semi);
        self.locals.insert(name.clone(), ty.clone());
        Some(Stmt::Let {
            name,
            ty,
            is_mut: !is_const,
            init,
        })
    }

    /// Assignment `place = value;` or expression statement `expr;`.
    fn parse_assign_or_expr(&mut self) -> Option<Stmt> {
        let (lhs, lhs_ty) = self.parse_expr_place()?;
        if self.at(&TokKind::Eq) {
            self.bump();
            let target_ty = lhs_ty.deref_ty().clone();
            let target = if lhs_ty.is_ref() {
                Expr::Deref(Box::new(lhs))
            } else {
                lhs
            };
            let (raw_val, _) = self.parse_expr(Some(&target_ty))?;
            let value = self.coerce_rvalue(raw_val, &target_ty);
            self.expect(&TokKind::Semi);
            return Some(Stmt::Assign { target, value });
        }
        self.expect(&TokKind::Semi);
        Some(Stmt::ExprStmt(lhs))
    }

    fn coerce_rvalue(&self, expr: Expr, expected: &Ty) -> Expr {
        if !expected.is_copy(&self.structs) && is_place(&expr) {
            return Expr::Clone(Box::new(expr));
        }
        expr
    }

    fn parse_expr(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        self.parse_or(expected)
    }

    fn parse_expr_place(&mut self) -> Option<(Expr, Ty)> {
        self.parse_postfix_raw(None)
    }

    fn parse_or(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        let (mut lhs, mut lty) = self.parse_and(expected)?;
        while self.at(&TokKind::PipePipe) {
            self.bump();
            let (rhs, _) = self.parse_and(Some(&Ty::Bool))?;
            lhs = Expr::Binary {
                op: BinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
            lty = Ty::Bool;
        }
        Some((lhs, lty))
    }

    fn parse_and(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        let (mut lhs, mut lty) = self.parse_eq(expected)?;
        while self.at(&TokKind::AmpAmp) {
            self.bump();
            let (rhs, _) = self.parse_eq(Some(&Ty::Bool))?;
            lhs = Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
            lty = Ty::Bool;
        }
        Some((lhs, lty))
    }

    fn parse_eq(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        let (mut lhs, mut lty) = self.parse_rel(expected)?;
        while matches!(self.peek().kind, TokKind::EqEq | TokKind::BangEq) {
            let op = if self.bump().kind == TokKind::EqEq {
                BinOp::Eq
            } else {
                BinOp::Ne
            };
            let (rhs, _) = self.parse_rel(Some(&lty))?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
            lty = Ty::Bool;
        }
        Some((lhs, lty))
    }

    fn parse_rel(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        let (mut lhs, mut lty) = self.parse_add(expected)?;
        while matches!(
            self.peek().kind,
            TokKind::Lt | TokKind::Le | TokKind::Gt | TokKind::Ge
        ) {
            let op = match self.bump().kind {
                TokKind::Lt => BinOp::Lt,
                TokKind::Le => BinOp::Le,
                TokKind::Gt => BinOp::Gt,
                _ => BinOp::Ge,
            };
            let (rhs, _) = self.parse_add(Some(&lty))?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
            lty = Ty::Bool;
        }
        Some((lhs, lty))
    }

    fn parse_add(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        let (mut lhs, lty) = self.parse_mul(expected)?;
        while matches!(self.peek().kind, TokKind::Plus | TokKind::Minus) {
            let op = if self.bump().kind == TokKind::Plus {
                BinOp::Add
            } else {
                BinOp::Sub
            };
            let (rhs, _) = self.parse_mul(Some(&lty))?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Some((lhs, lty))
    }

    fn parse_mul(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        let (mut lhs, lty) = self.parse_unary(expected)?;
        while matches!(
            self.peek().kind,
            TokKind::Star | TokKind::Slash | TokKind::Percent
        ) {
            let op = match self.bump().kind {
                TokKind::Star => BinOp::Mul,
                TokKind::Slash => BinOp::Div,
                _ => BinOp::Rem,
            };
            let (rhs, _) = self.parse_unary(Some(&lty))?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Some((lhs, lty))
    }

    fn parse_unary(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        if self.at(&TokKind::Minus) {
            self.bump();
            let (e, ty) = self.parse_unary(expected)?;
            return Some((
                Expr::Unary {
                    op: UnOp::Neg,
                    expr: Box::new(e),
                },
                ty,
            ));
        }
        if self.at(&TokKind::Bang) {
            self.bump();
            let (e, _) = self.parse_unary(Some(&Ty::Bool))?;
            return Some((
                Expr::Unary {
                    op: UnOp::Not,
                    expr: Box::new(e),
                },
                Ty::Bool,
            ));
        }
        if self.at(&TokKind::Amp) || self.at(&TokKind::Star) {
            let t = self.bump();
            self.err(
                t.line,
                t.col,
                "E-PTR",
                "pointer operators `&`/`*` are outside the subset",
            );
            return None;
        }
        let (e, ty) = self.parse_postfix_raw(expected)?;
        if let Ty::Ref { inner, .. } = ty {
            Some((Expr::Deref(Box::new(e)), *inner))
        } else {
            Some((e, ty))
        }
    }

    fn parse_postfix_raw(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        let (mut expr, mut ty) = self.parse_primary(expected)?;
        loop {
            if self.at(&TokKind::Dot) {
                self.bump();
                let member = self.expect_ident()?;
                if self.at(&TokKind::LParen) {
                    self.bump();
                    let (method, ret_ty, mut args) = match member.as_str() {
                        "size" => (BuiltinMethod::Len, Ty::USize, Vec::new()),
                        "push_back" => {
                            let elem_ty = match ty.deref_ty() {
                                Ty::Vec(et) => Some((**et).clone()),
                                _ => None,
                            };
                            let (a, _) = self.parse_expr(elem_ty.as_ref())?;
                            let coerced = match &elem_ty {
                                Some(et) => self.coerce_rvalue(a, et),
                                None => a,
                            };
                            (BuiltinMethod::Push, Ty::Void, vec![coerced])
                        }
                        "pop_back" => (BuiltinMethod::Pop, Ty::Void, Vec::new()),
                        other => {
                            let t = self.peek().clone();
                            self.err(
                                t.line,
                                t.col,
                                "E-METHOD",
                                format!("unsupported method `.{other}()`"),
                            );
                            return None;
                        }
                    };
                    self.expect(&TokKind::RParen);
                    expr = Expr::MethodCall {
                        receiver: Box::new(expr),
                        method,
                        args: std::mem::take(&mut args),
                    };
                    ty = ret_ty;
                } else {
                    let sname = match ty.deref_ty() {
                        Ty::Struct(s) => s.clone(),
                        _ => String::new(),
                    };
                    let fty = self
                        .structs
                        .get(&sname)
                        .and_then(|s| s.fields.iter().find(|(n, _)| n == &member))
                        .map(|(_, t)| t.clone())
                        .unwrap_or(Ty::I32);
                    expr = Expr::Field {
                        base: Box::new(expr),
                        field: member,
                    };
                    ty = fty;
                }
            } else if self.at(&TokKind::LBracket) {
                self.bump();
                let (idx, _) = self.parse_expr(Some(&Ty::USize))?;
                self.expect(&TokKind::RBracket);
                let elem_ty = match ty.deref_ty() {
                    Ty::Vec(et) | Ty::Array(et, _) => (**et).clone(),
                    _ => Ty::I32,
                };
                expr = Expr::Index {
                    base: Box::new(expr),
                    index: Box::new(idx),
                };
                ty = elem_ty;
            } else {
                break;
            }
        }
        Some((expr, ty))
    }

    fn parse_primary(&mut self, expected: Option<&Ty>) -> Option<(Expr, Ty)> {
        let t = self.peek().clone();
        match &t.kind {
            TokKind::LParen => {
                self.bump();
                let res = self.parse_expr(expected)?;
                self.expect(&TokKind::RParen);
                Some(res)
            }
            TokKind::Int(v, suf) => {
                let (v, suf) = (*v, suf.clone());
                self.bump();
                let ty = int_literal_ty(suf.as_deref(), expected);
                Some((Expr::IntLit(v, ty.clone()), ty))
            }
            TokKind::Ident(s) if s == "true" || s == "false" => {
                let b = s == "true";
                self.bump();
                Some((Expr::BoolLit(b), Ty::Bool))
            }
            TokKind::Ident(s) if s == "static_cast" => self.parse_static_cast(),
            TokKind::Ident(s) if s == "new" || s == "delete" || s == "nullptr" => {
                self.err(
                    t.line,
                    t.col,
                    "E-PTR",
                    format!("`{s}` is outside the subset"),
                );
                None
            }
            TokKind::Ident(s) if s == "std" && self.peek_at(1).kind == TokKind::ColonColon => {
                self.parse_std_brace_init(&t)
            }
            TokKind::Ident(name) => {
                let name = name.clone();
                self.bump();
                self.parse_named(name)
            }
            other => {
                self.err(
                    t.line,
                    t.col,
                    "E-SYNTAX",
                    format!("unexpected token in expression: {other:?}"),
                );
                None
            }
        }
    }

    /// `static_cast<T>(e)`, with the `static_cast` token next.
    fn parse_static_cast(&mut self) -> Option<(Expr, Ty)> {
        self.bump();
        self.expect(&TokKind::Lt);
        let ty = self.parse_ty(false)?;
        self.expect(&TokKind::Gt);
        self.expect(&TokKind::LParen);
        let (inner, _) = self.parse_expr(None)?;
        self.expect(&TokKind::RParen);
        Some((
            Expr::Cast {
                expr: Box::new(inner),
                ty: ty.clone(),
            },
            ty,
        ))
    }

    /// `std::T{...}`: an integer of type `T`, or a `std::array` / `std::vector`
    /// literal. `at` is the `std` token, for error positions.
    fn parse_std_brace_init(&mut self, at: &Tok) -> Option<(Expr, Ty)> {
        let ty = self.parse_ty(false)?;
        self.expect(&TokKind::LBrace);
        match &ty {
            Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::USize => {
                let e = self.parse_brace_int(at, &ty)?;
                Some((e, ty))
            }
            Ty::Array(et, _) => {
                let elems = self.parse_brace_elems(et)?;
                let elem_ty = (**et).clone();
                Some((Expr::ArrayLit { elem_ty, elems }, ty))
            }
            Ty::Vec(et) => {
                let elems = self.parse_brace_elems(et)?;
                let elem_ty = (**et).clone();
                Some((Expr::VecLit { elem_ty, elems }, ty))
            }
            _ => {
                self.err(at.line, at.col, "E-TYPE", "unsupported brace-init type");
                None
            }
        }
    }

    /// The `[-]N}` of `T{-N}`, after the `{`.
    fn parse_brace_int(&mut self, at: &Tok, ty: &Ty) -> Option<Expr> {
        let neg = self.at(&TokKind::Minus);
        if neg {
            self.bump();
        }
        let val = match self.bump().kind {
            TokKind::Int(v, _) => v,
            other => {
                self.err(
                    at.line,
                    at.col,
                    "E-SYNTAX",
                    format!("expected integer literal, found {other:?}"),
                );
                return None;
            }
        };
        self.expect(&TokKind::RBrace);
        // `T{-8}` is `-(T{8})`, as clang and the printers
        // spell it, so the IR does not depend on the form.
        let lit = Expr::IntLit(val, ty.clone());
        Some(if neg {
            Expr::Unary {
                op: UnOp::Neg,
                expr: Box::new(lit),
            }
        } else {
            lit
        })
    }

    /// The comma-separated elements and closing `}` of a container literal,
    /// each coerced to `et`.
    fn parse_brace_elems(&mut self, et: &Ty) -> Option<Vec<Expr>> {
        let mut elems = Vec::new();
        while !self.at(&TokKind::RBrace) && !self.at(&TokKind::Eof) {
            let (e, _) = self.parse_expr(Some(et))?;
            elems.push(self.coerce_rvalue(e, et));
            if !self.at(&TokKind::RBrace) {
                self.expect(&TokKind::Comma);
            }
        }
        self.expect(&TokKind::RBrace);
        Some(elems)
    }

    /// What follows an identifier `name` (already consumed): a struct
    /// literal, a call, or a variable.
    fn parse_named(&mut self, name: String) -> Option<(Expr, Ty)> {
        if self.at(&TokKind::LBrace) && self.structs.contains_key(&name) {
            self.bump();
            return self.parse_struct_lit(name);
        }
        if self.at(&TokKind::LParen) {
            self.bump();
            return self.parse_call(name);
        }
        let ty = self.locals.get(&name).cloned().unwrap_or(Ty::I32);
        Some((Expr::Var(name), ty))
    }

    /// `S{a, .f = b}` after the `{`.
    fn parse_struct_lit(&mut self, name: String) -> Option<(Expr, Ty)> {
        let sdef = self.structs.get(&name).cloned()?;
        let mut fields = Vec::new();
        let mut idx = 0;
        while !self.at(&TokKind::RBrace) && !self.at(&TokKind::Eof) {
            let (fname, fty) = if self.at(&TokKind::Dot) {
                self.bump();
                let fnm = self.expect_ident()?;
                self.expect(&TokKind::Eq);
                let ft = sdef
                    .fields
                    .iter()
                    .find(|(n, _)| n == &fnm)
                    .map(|(_, t)| t.clone())
                    .unwrap_or(Ty::I32);
                (fnm, ft)
            } else {
                sdef.fields.get(idx).cloned()?
            };
            let (val, _) = self.parse_expr(Some(&fty))?;
            fields.push((fname, self.coerce_rvalue(val, &fty)));
            idx += 1;
            if !self.at(&TokKind::RBrace) {
                self.expect(&TokKind::Comma);
            }
        }
        self.expect(&TokKind::RBrace);
        Some((
            Expr::StructLit {
                name: name.clone(),
                fields,
            },
            Ty::Struct(name),
        ))
    }

    /// `f(args)` after the `(`; arguments follow the callee's parameter types
    /// where its signature is known.
    fn parse_call(&mut self, name: String) -> Option<(Expr, Ty)> {
        let sig = self.fn_sigs.get(&name).cloned();
        let mut args = Vec::new();
        let mut arg_idx = 0usize;
        while !self.at(&TokKind::RParen) && !self.at(&TokKind::Eof) {
            let param_ty = sig.as_ref().and_then(|(ps, _)| ps.get(arg_idx)).cloned();
            args.push(self.parse_call_arg(param_ty.as_ref())?);
            arg_idx += 1;
            if !self.at(&TokKind::RParen) {
                self.expect(&TokKind::Comma);
            }
        }
        self.expect(&TokKind::RParen);
        let ret = sig.map(|(_, r)| r).unwrap_or(Ty::I32);
        Some((Expr::Call { func: name, args }, ret))
    }

    /// One call argument: a reference parameter borrows its place (unless the
    /// place is already a reference), any other parameter is coerced.
    fn parse_call_arg(&mut self, param_ty: Option<&Ty>) -> Option<Expr> {
        match param_ty {
            Some(Ty::Ref { is_mut, .. }) => {
                let (raw, raw_ty) = self.parse_expr_place()?;
                Some(if raw_ty.is_ref() {
                    raw
                } else {
                    Expr::Borrow {
                        expr: Box::new(raw),
                        is_mut: *is_mut,
                    }
                })
            }
            Some(expected_t) => {
                let (raw, _) = self.parse_expr(Some(expected_t))?;
                Some(self.coerce_rvalue(raw, expected_t))
            }
            None => Some(self.parse_expr(None)?.0),
        }
    }
}

/// The type of an integer literal from its suffix, or the expected integer
/// type for an unsuffixed literal (`int` otherwise).
fn int_literal_ty(suffix: Option<&str>, expected: Option<&Ty>) -> Ty {
    match suffix {
        Some("LL") | Some("L") => Ty::I64,
        Some("U") => Ty::U32,
        Some("ULL") | Some("UL") => match expected {
            Some(Ty::USize) => Ty::USize,
            _ => Ty::U64,
        },
        Some("UZ") => Ty::USize,
        _ => expected.filter(|e| e.is_int()).cloned().unwrap_or(Ty::I32),
    }
}

fn is_place(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Var(_) | Expr::Deref(_) | Expr::Field { .. } | Expr::Index { .. }
    )
}
