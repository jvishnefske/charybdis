//! Converts one clang JSON AST (`clang -Xclang -ast-dump=json`) into IR.

use charybdis_ir::*;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Everything charybdis keeps from one translation unit.
#[derive(Debug, Default)]
pub struct Tu {
    /// Main file path.
    pub path: String,
    /// Every typedef (system headers included): name, type.
    pub typedefs: Vec<(String, QType)>,
    /// Project type declarations in source order.
    pub types: Vec<TypeDecl>,
    /// Project function definitions and every function declaration.
    pub functions: Vec<Function>,
    /// File-scope variables (project and system).
    pub globals: Vec<Global>,
    /// Outermost external header of every include chain that declares
    /// something, in first-seen order.
    pub system_headers: Vec<String>,
    /// Project files that contribute declarations (the main file included).
    pub user_files: Vec<String>,
}

#[derive(Default)]
struct LocState {
    file: String,
    line: u64,
}

fn bare_loc(v: &mut Value, st: &mut LocState) -> Option<(String, u64, u64)> {
    let o = v.as_object()?;
    if o.contains_key("spellingLoc") || o.contains_key("expansionLoc") {
        if let Some(s) = v.get_mut("spellingLoc") {
            bare_loc(s, st);
        }
        return v.get_mut("expansionLoc").and_then(|e| bare_loc(e, st));
    }
    if let Some(f) = o.get("file").and_then(Value::as_str) {
        st.file = f.to_string();
    }
    if let Some(l) = o.get("line").and_then(Value::as_u64) {
        st.line = l;
    }
    let col = o.get("col").and_then(Value::as_u64)?;
    Some((st.file.clone(), st.line, col))
}

/// clang omits `file` and `line` when they equal the previously printed
/// ones, so positions only make sense in document order. This pass resolves
/// them once and stores the result on each node as `_file/_line/_col`.
fn annotate(v: &mut Value, st: &mut LocState) {
    let Some(o) = v.as_object_mut() else { return };
    let mut pos = o.get_mut("loc").and_then(|l| bare_loc(l, st));
    if let Some(r) = o.get_mut("range") {
        let b = r.get_mut("begin").and_then(|b| bare_loc(b, st));
        if let Some(e) = r.get_mut("end") {
            bare_loc(e, st);
        }
        pos = pos.or(b);
    }
    if let Some((f, l, c)) = pos {
        o.insert("_file".into(), Value::from(f));
        o.insert("_line".into(), Value::from(l));
        o.insert("_col".into(), Value::from(c));
    }
    for key in ["inner", "array_filler"] {
        if let Some(Value::Array(inner)) = o.get_mut(key) {
            for c in inner {
                annotate(c, st);
            }
        }
    }
}

fn kind(v: &Value) -> &str {
    v.get("kind").and_then(Value::as_str).unwrap_or("")
}

fn inner(v: &Value) -> &[Value] {
    v.get("inner")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn loc(v: &Value) -> Loc {
    Loc::new(
        v.get("_file").and_then(Value::as_str).unwrap_or(""),
        v.get("_line").and_then(Value::as_u64).unwrap_or(0) as u32,
        v.get("_col").and_then(Value::as_u64).unwrap_or(0) as u32,
    )
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn stem(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    sanitize(base.split('.').next().unwrap_or(base))
}

/// Synthetic tag for an anonymous record or enum declared at `l`.
fn anon_tag(file: &str, line: u32, col: u32) -> String {
    format!("anon_{}_{line}_{col}", stem(file))
}

/// Maps clang's `(unnamed struct at f.c:3:9)` spelling to [`anon_tag`].
fn fix_anon(tag: &str) -> Option<String> {
    let body = tag.strip_prefix('(')?.strip_suffix(')')?;
    let at = body.rsplit_once(" at ")?.1;
    let (rest, col) = at.rsplit_once(':')?;
    let (file, line) = rest.rsplit_once(':')?;
    Some(anon_tag(file, line.parse().ok()?, col.parse().ok()?))
}

fn fix_type(t: &mut QType) {
    // A `va_list` parameter: clang prints the type the array decays to,
    // whose struct no header declares. The builtin name means the same.
    if let Type::Pointer(p) = &t.ty {
        if matches!(&p.ty, Type::Record { tag, .. } if tag == "__va_list_tag") {
            t.ty = QType::named("__builtin_va_list").ty;
            return;
        }
    }
    match &mut t.ty {
        Type::Record { tag, .. } | Type::Enum(tag) => {
            if let Some(n) = fix_anon(tag) {
                *tag = n;
            }
        }
        Type::Pointer(p) | Type::Array(p, _) => fix_type(p),
        Type::Func { ret, params, .. } => {
            fix_type(ret);
            params.iter_mut().for_each(fix_type);
        }
        _ => {}
    }
}

fn ty_of(v: &Value) -> QType {
    let s = v
        .get("type")
        .and_then(|t| t.get("qualType"))
        .and_then(Value::as_str)
        .unwrap_or("");
    parse(s)
}

fn parse(s: &str) -> QType {
    let mut t = parse_type(s);
    fix_type(&mut t);
    t
}

/// Decodes the source spelling of a narrow string literal.
fn unescape(lit: &str) -> Option<Vec<u8>> {
    let body = lit.strip_prefix('"')?.strip_suffix('"')?;
    let b = body.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'\\' {
            out.push(b[i]);
            i += 1;
            continue;
        }
        i += 1;
        let c = *b.get(i)?;
        i += 1;
        match c {
            b'n' => out.push(b'\n'),
            b't' => out.push(b'\t'),
            b'r' => out.push(b'\r'),
            b'a' => out.push(7),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'v' => out.push(11),
            b'\\' | b'"' | b'\'' | b'?' => out.push(c),
            b'0'..=b'7' => {
                let mut v = u32::from(c - b'0');
                let mut n = 1;
                while n < 3 && i < b.len() && (b'0'..=b'7').contains(&b[i]) {
                    v = v * 8 + u32::from(b[i] - b'0');
                    i += 1;
                    n += 1;
                }
                out.push(u8::try_from(v).ok()?);
            }
            b'x' => {
                let mut v = 0u32;
                let st = i;
                while i < b.len() && b[i].is_ascii_hexdigit() {
                    v = v * 16 + (b[i] as char).to_digit(16)?;
                    i += 1;
                }
                if st == i {
                    return None;
                }
                out.push(u8::try_from(v).ok()?);
            }
            _ => return None,
        }
    }
    Some(out)
}

struct Importer<'a> {
    is_user: &'a dyn Fn(&str) -> bool,
    /// Declaration ids of block-scope variables.
    locals: BTreeSet<String>,
    /// Label declaration id to name, for the function being imported.
    labels: BTreeMap<String, String>,
    /// Position of the innermost expression that has one.
    cur: Loc,
}

impl Importer<'_> {
    fn unsupported(v: &Value, what: &str) -> Expr {
        Expr::new(ExprKind::Unsupported(what.to_string()), ty_of(v), loc(v))
    }

    fn expr(&mut self, v: &Value) -> Expr {
        let k = kind(v);
        let ch = inner(v);
        let ty = ty_of(v);
        // Implicit nodes (e.g. the zero filling a partial initializer) have
        // no position of their own: they inherit the enclosing one.
        let l = {
            let l = loc(v);
            if l.file.is_empty() {
                self.cur.clone()
            } else {
                self.cur = l.clone();
                l
            }
        };
        let bx = |s: &mut Self, i: usize| Box::new(s.expr(&ch[i]));
        let node = match k {
            "IntegerLiteral" => {
                match v
                    .get("value")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse().ok())
                {
                    Some(n) => ExprKind::IntLit(n),
                    None => return Self::unsupported(v, "IntegerLiteral value"),
                }
            }
            "CharacterLiteral" => match v.get("value").and_then(Value::as_u64) {
                Some(n) => ExprKind::CharLit(n as u32),
                None => return Self::unsupported(v, "CharacterLiteral value"),
            },
            "FloatingLiteral" => ExprKind::FloatLit(
                v.get("value")
                    .and_then(Value::as_str)
                    .unwrap_or("0")
                    .to_string(),
            ),
            "StringLiteral" => match v.get("value").and_then(Value::as_str).and_then(unescape) {
                Some(b) => ExprKind::StrLit(b),
                None => return Self::unsupported(v, "wide or raw string literal"),
            },
            "DeclRefExpr" => {
                let Some(r) = v.get("referencedDecl") else {
                    return Self::unsupported(v, "DeclRefExpr without declaration");
                };
                let name = r
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let id = r.get("id").and_then(Value::as_str).unwrap_or("");
                let rk = match kind(r) {
                    "FunctionDecl" => RefKind::Func,
                    "EnumConstantDecl" => RefKind::EnumConst,
                    "ParmVarDecl" => RefKind::Param,
                    "VarDecl" if self.locals.contains(id) => RefKind::Local,
                    "VarDecl" => RefKind::Global,
                    other => return Self::unsupported(v, &format!("reference to {other}")),
                };
                ExprKind::Ref { name, kind: rk }
            }
            "ParenExpr" | "ConstantExpr" if ch.len() == 1 => return self.expr(&ch[0]),
            "ImplicitCastExpr" | "CStyleCastExpr" if ch.len() == 1 => {
                let implicit = k == "ImplicitCastExpr";
                let ck = match v.get("castKind").and_then(Value::as_str).unwrap_or("") {
                    "LValueToRValue" | "FunctionToPointerDecay" | "BuiltinFnToFnPtr" => {
                        return self.expr(&ch[0])
                    }
                    "NoOp" if implicit => return self.expr(&ch[0]),
                    "NoOp" => CastKind::NoOp,
                    "IntegralCast" => CastKind::Integral,
                    "IntegralToBoolean" => CastKind::IntToBool,
                    "IntegralToFloating" => CastKind::IntToFloat,
                    "FloatingToIntegral" => CastKind::FloatToInt,
                    "FloatingCast" => CastKind::Float,
                    "ArrayToPointerDecay" => CastKind::ArrayDecay,
                    "NullToPointer" => CastKind::NullToPtr,
                    "BitCast" => CastKind::PtrBitCast,
                    "PointerToIntegral" => CastKind::PtrToInt,
                    "IntegralToPointer" => CastKind::IntToPtr,
                    "PointerToBoolean" => CastKind::PtrToBool,
                    "ToVoid" => CastKind::ToVoid,
                    _ => CastKind::Other,
                };
                ExprKind::Cast {
                    kind: ck,
                    implicit,
                    expr: bx(self, 0),
                }
            }
            "UnaryOperator" if ch.len() == 1 => {
                let post = v.get("isPostfix").and_then(Value::as_bool).unwrap_or(false);
                let op = match (v.get("opcode").and_then(Value::as_str).unwrap_or(""), post) {
                    ("-", _) => UnOp::Neg,
                    ("+", _) => UnOp::Plus,
                    ("~", _) => UnOp::BitNot,
                    ("!", _) => UnOp::Not,
                    ("*", _) => UnOp::Deref,
                    ("&", _) => UnOp::AddrOf,
                    ("++", false) => UnOp::PreInc,
                    ("++", true) => UnOp::PostInc,
                    ("--", false) => UnOp::PreDec,
                    ("--", true) => UnOp::PostDec,
                    ("__extension__", _) => return self.expr(&ch[0]),
                    (o, _) => return Self::unsupported(v, &format!("unary operator {o}")),
                };
                ExprKind::Unary(op, bx(self, 0))
            }
            "BinaryOperator" | "CompoundAssignOperator" if ch.len() == 2 => {
                let opc = v.get("opcode").and_then(Value::as_str).unwrap_or("");
                if opc == "=" {
                    ExprKind::Assign {
                        op: None,
                        lhs: bx(self, 0),
                        rhs: bx(self, 1),
                    }
                } else if k == "CompoundAssignOperator" {
                    match BinOp::parse(opc.trim_end_matches('=')) {
                        Some(op) => ExprKind::Assign {
                            op: Some(op),
                            lhs: bx(self, 0),
                            rhs: bx(self, 1),
                        },
                        None => return Self::unsupported(v, &format!("operator {opc}")),
                    }
                } else {
                    match BinOp::parse(opc) {
                        Some(op) => ExprKind::Binary(op, bx(self, 0), bx(self, 1)),
                        None => return Self::unsupported(v, &format!("operator {opc}")),
                    }
                }
            }
            "ConditionalOperator" if ch.len() == 3 => {
                ExprKind::Cond(bx(self, 0), bx(self, 1), bx(self, 2))
            }
            "CallExpr" if !ch.is_empty() => {
                let callee = bx(self, 0);
                ExprKind::Call(callee, ch[1..].iter().map(|a| self.expr(a)).collect())
            }
            "ArraySubscriptExpr" if ch.len() == 2 => ExprKind::Index(bx(self, 0), bx(self, 1)),
            "MemberExpr" if ch.len() == 1 => ExprKind::Member {
                base: bx(self, 0),
                field: v
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                arrow: v.get("isArrow").and_then(Value::as_bool).unwrap_or(false),
            },
            "UnaryExprOrTypeTraitExpr"
                if v.get("name").and_then(Value::as_str) == Some("sizeof") =>
            {
                match v
                    .get("argType")
                    .and_then(|t| t.get("qualType"))
                    .and_then(Value::as_str)
                {
                    Some(t) => ExprKind::SizeofType(parse(t)),
                    None if ch.len() == 1 => ExprKind::SizeofExpr(bx(self, 0)),
                    None => return Self::unsupported(v, "sizeof"),
                }
            }
            "InitListExpr" => {
                if let Some(af) = v.get("array_filler").and_then(Value::as_array) {
                    let n = match &ty.ty {
                        Type::Array(_, Some(n)) if *n <= 65536 => *n as usize,
                        _ => return Self::unsupported(v, "initializer of a huge or unsized array"),
                    };
                    let Some((filler, given)) = af.split_first() else {
                        return Self::unsupported(v, "empty array filler");
                    };
                    let mut es: Vec<Expr> = given.iter().map(|e| self.expr(e)).collect();
                    let fill = self.expr(filler);
                    while es.len() < n {
                        es.push(fill.clone());
                    }
                    ExprKind::InitList(es)
                } else if let Some(field) = v.get("field") {
                    // A union: clang names the one member that is initialized.
                    match (field.get("name").and_then(Value::as_str), ch) {
                        (Some(name), [_]) if !name.is_empty() => {
                            ExprKind::UnionInit(name.to_string(), bx(self, 0))
                        }
                        _ => return Self::unsupported(v, "union initializer"),
                    }
                } else {
                    ExprKind::InitList(ch.iter().map(|e| self.expr(e)).collect())
                }
            }
            "ImplicitValueInitExpr" => ExprKind::ZeroInit,
            "CompoundLiteralExpr" if ch.len() == 1 => ExprKind::CompoundLit(bx(self, 0)),
            other => return Self::unsupported(v, other),
        };
        Expr::new(node, ty, l)
    }

    fn var(&mut self, v: &Value) -> VarDecl {
        let init = match v.get("init").and_then(Value::as_str) {
            Some(_) => inner(v)
                .iter()
                .rev()
                .find(|c| !kind(c).ends_with("Attr"))
                .map(|c| self.expr(c)),
            None => None,
        };
        VarDecl {
            name: v
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            ty: ty_of(v),
            init,
            storage: match v.get("storageClass").and_then(Value::as_str) {
                Some("static") => Storage::Static,
                Some("extern") => Storage::Extern,
                _ => Storage::None,
            },
            loc: loc(v),
        }
    }

    fn opt_expr(&mut self, v: &Value) -> Option<Expr> {
        if kind(v).is_empty() {
            None
        } else {
            Some(self.expr(v))
        }
    }

    fn stmt(&mut self, v: &Value) -> Stmt {
        let ch = inner(v);
        let l = loc(v);
        let bs = |s: &mut Self, i: usize| Box::new(s.stmt(&ch[i]));
        let k = kind(v);
        let node = match k {
            "CompoundStmt" => StmtKind::Compound(ch.iter().map(|c| self.stmt(c)).collect()),
            "DeclStmt" => {
                let mut ds = Vec::new();
                for d in ch {
                    if kind(d) != "VarDecl" {
                        return Stmt::new(
                            StmtKind::Unsupported(format!("block-scope {}", kind(d))),
                            l,
                        );
                    }
                    if let Some(id) = d.get("id").and_then(Value::as_str) {
                        self.locals.insert(id.to_string());
                    }
                    ds.push(self.var(d));
                }
                StmtKind::Decl(ds)
            }
            "IfStmt" if ch.len() == 2 || ch.len() == 3 => StmtKind::If {
                cond: self.expr(&ch[0]),
                then: bs(self, 1),
                els: if ch.len() == 3 {
                    Some(bs(self, 2))
                } else {
                    None
                },
            },
            "WhileStmt" if ch.len() == 2 => StmtKind::While {
                cond: self.expr(&ch[0]),
                body: bs(self, 1),
            },
            "DoStmt" if ch.len() == 2 => StmtKind::DoWhile {
                body: bs(self, 0),
                cond: self.expr(&ch[1]),
            },
            "ForStmt" if ch.len() == 5 && kind(&ch[1]).is_empty() => StmtKind::For {
                init: if kind(&ch[0]).is_empty() {
                    None
                } else {
                    Some(bs(self, 0))
                },
                cond: self.opt_expr(&ch[2]),
                inc: self.opt_expr(&ch[3]),
                body: bs(self, 4),
            },
            "SwitchStmt" if ch.len() == 2 => StmtKind::Switch {
                cond: self.expr(&ch[0]),
                body: bs(self, 1),
            },
            "CaseStmt" if ch.len() == 2 => StmtKind::Case {
                value: self.expr(&ch[0]),
                body: bs(self, 1),
            },
            "DefaultStmt" if ch.len() == 1 => StmtKind::Default(bs(self, 0)),
            "BreakStmt" => StmtKind::Break,
            "ContinueStmt" => StmtKind::Continue,
            "ReturnStmt" => StmtKind::Return(ch.first().map(|e| self.expr(e))),
            "NullStmt" => StmtKind::Null,
            "GotoStmt" => {
                let id = v
                    .get("targetLabelDeclId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                match self.labels.get(id) {
                    Some(n) => StmtKind::Goto(n.clone()),
                    None => StmtKind::Unsupported("goto to unknown label".into()),
                }
            }
            "LabelStmt" if ch.len() == 1 => StmtKind::Label(
                v.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                bs(self, 0),
            ),
            _ if v.get("valueCategory").is_some() => StmtKind::Expr(self.expr(v)),
            other => StmtKind::Unsupported(other.to_string()),
        };
        Stmt::new(node, l)
    }

    fn collect_labels(&mut self, v: &Value) {
        if kind(v) == "LabelStmt" {
            if let (Some(id), Some(n)) = (
                v.get("declId").and_then(Value::as_str),
                v.get("name").and_then(Value::as_str),
            ) {
                self.labels.insert(id.to_string(), n.to_string());
            }
        }
        for c in inner(v) {
            self.collect_labels(c);
        }
    }

    fn function(&mut self, v: &Value, user: bool) -> Function {
        let fty = ty_of(v);
        let (ret, ptys, variadic) = match fty.ty {
            Type::Func {
                ret,
                params,
                variadic,
            } => (*ret, params, variadic),
            other => (QType::new(other), Vec::new(), false),
        };
        let mut params = Vec::new();
        let mut body = None;
        for c in inner(v) {
            match kind(c) {
                "ParmVarDecl" => {
                    let i = params.len();
                    let name = c.get("name").and_then(Value::as_str).unwrap_or("");
                    params.push(Param {
                        name: if name.is_empty() {
                            format!("arg{i}")
                        } else {
                            name.to_string()
                        },
                        ty: ty_of(c),
                    });
                }
                "CompoundStmt" if user => {
                    self.labels.clear();
                    self.collect_labels(c);
                    body = Some(self.stmt(c));
                }
                _ => {}
            }
        }
        if params.len() != ptys.len() {
            // Prototype without named parameters (e.g. a K&R declaration).
            params = ptys
                .into_iter()
                .enumerate()
                .map(|(i, ty)| Param {
                    name: format!("arg{i}"),
                    ty,
                })
                .collect();
        }
        Function {
            name: v
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            ret,
            params,
            variadic,
            body,
            storage: match v.get("storageClass").and_then(Value::as_str) {
                Some("static") => Storage::Static,
                Some("extern") => Storage::Extern,
                _ => Storage::None,
            },
            inline: v.get("inline").and_then(Value::as_bool).unwrap_or(false),
            loc: loc(v),
            system: !user,
        }
    }
}

/// Id of the record or enum a typedef names directly, if any.
fn typedef_target(v: &Value) -> Option<&str> {
    let mut t = inner(v).first()?;
    loop {
        match kind(t) {
            "ElaboratedType" => t = inner(t).first()?,
            "RecordType" | "EnumType" => {
                return t.get("decl")?.get("id")?.as_str();
            }
            _ => return None,
        }
    }
}

fn is_tag_decl(v: &Value) -> bool {
    matches!(kind(v), "RecordDecl" | "EnumDecl")
}

/// Imports a record or enum declaration into `out`.
///
/// A record or enum defined inside a record is imported first, as a
/// declaration of its own: C gives it file scope anyway, so
/// `struct a { union { int x; } u; }` and the union declared before
/// `struct a` mean the same. `anon_names` maps the id of an anonymous
/// declaration to the typedef that names it.
fn tag_decl(d: &Value, anon_names: &BTreeMap<&str, &str>, out: &mut Vec<TypeDecl>) {
    let l = loc(d);
    let id = d.get("id").and_then(Value::as_str).unwrap_or("");
    let tag = match d.get("name").and_then(Value::as_str) {
        Some(n) if !n.is_empty() => n.to_string(),
        _ => match anon_names.get(id) {
            Some(n) => n.to_string(),
            None => anon_tag(&l.file, l.line, l.col),
        },
    };
    if kind(d) == "EnumDecl" {
        let mut next: i128 = 0;
        let mut constants = Vec::new();
        for c in inner(d).iter().filter(|c| kind(c) == "EnumConstantDecl") {
            if let Some(v) = inner(c)
                .first()
                .and_then(|e| e.get("value"))
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<i128>().ok())
            {
                next = v;
            } else if !inner(c).is_empty() {
                // Initializer clang did not fold: keep the name, flag the value.
                next = i128::MIN;
            }
            constants.push((
                c.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                next,
            ));
            next = next.saturating_add(1);
        }
        out.push(TypeDecl::Enum(EnumDef {
            tag,
            constants,
            loc: l,
        }));
        return;
    }
    for nested in inner(d).iter().filter(|c| is_tag_decl(c)) {
        tag_decl(nested, anon_names, out);
    }
    let complete = d.get("completeDefinition").and_then(Value::as_bool) == Some(true);
    let fields = complete.then(|| {
        inner(d)
            .iter()
            .filter(|f| !kind(f).ends_with("Attr") && !is_tag_decl(f))
            .map(|f| {
                let name = match kind(f) {
                    "FieldDecl" => f.get("name").and_then(Value::as_str).unwrap_or(""),
                    _ => "",
                };
                let bit_field = f.get("isBitfield").and_then(Value::as_bool) == Some(true);
                // Modelled: a named field, and an unnamed bit-field (padding).
                // An anonymous struct or union member, and the fields reached
                // through it (`IndirectFieldDecl`), are not: an unnamed member
                // of a hoisted type would declare nothing and silently change
                // the layout, so its type is left unknown, which cannot
                // compile.
                let modelled = kind(f) == "FieldDecl" && (!name.is_empty() || bit_field);
                Field {
                    name: name.to_string(),
                    ty: if modelled {
                        ty_of(f)
                    } else {
                        QType::new(Type::Unknown(format!("anonymous member ({})", kind(f))))
                    },
                    bits: bit_field.then(|| {
                        inner(f)
                            .first()
                            .and_then(|c| c.get("value"))
                            .and_then(Value::as_str)
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0)
                    }),
                    loc: loc(f),
                }
            })
            .collect()
    });
    out.push(TypeDecl::Record(Record {
        tag,
        union: d.get("tagUsed").and_then(Value::as_str) == Some("union"),
        fields,
        loc: l,
    }));
}

/// Imports one translation unit from clang's JSON AST text.
///
/// `is_user` decides whether a file belongs to the project; bodies of
/// functions from other files (libc inline helpers) are not imported.
pub fn import_tu(json: &str, path: &str, is_user: &dyn Fn(&str) -> bool) -> Result<Tu, String> {
    let mut root: Value = serde_json::from_str(json).map_err(|e| format!("{path}: {e}"))?;
    annotate(&mut root, &mut LocState::default());
    let mut imp = Importer {
        is_user,
        locals: BTreeSet::new(),
        labels: BTreeMap::new(),
        cur: Loc::default(),
    };
    let mut out = Tu {
        path: path.to_string(),
        ..Tu::default()
    };
    // Anonymous records and enums named by a typedef take the typedef's name
    // as their tag, which is also how clang spells their type.
    let top = inner(&root);
    let mut anon_names: BTreeMap<&str, &str> = BTreeMap::new();
    for d in top {
        if kind(d) == "TypedefDecl" {
            if let (Some(id), Some(n)) = (typedef_target(d), d.get("name").and_then(Value::as_str))
            {
                anon_names.entry(id).or_insert(n);
            }
        }
    }
    // file -> the file that includes it, as far as declarations reveal it.
    let mut includer: BTreeMap<String, String> = BTreeMap::new();
    let mut sys_files: Vec<String> = Vec::new();
    let mut user_files: BTreeSet<String> = BTreeSet::new();
    user_files.insert(path.to_string());
    for d in top {
        if d.get("isImplicit").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let l = loc(d);
        let user = (imp.is_user)(&l.file);
        if let Some(from) = d
            .get("loc")
            .and_then(|l| l.get("includedFrom"))
            .and_then(|i| i.get("file"))
            .and_then(Value::as_str)
        {
            includer
                .entry(l.file.to_string())
                .or_insert_with(|| from.to_string());
        }
        if user {
            user_files.insert(l.file.to_string());
        } else if !l.file.is_empty() && !sys_files.iter().any(|f| **f == *l.file) {
            sys_files.push(l.file.to_string());
        }
        match kind(d) {
            "TypedefDecl" => {
                let name = d
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let ty = ty_of(d);
                out.typedefs.push((name.clone(), ty.clone()));
                if user {
                    out.types
                        .push(TypeDecl::Typedef(Typedef { name, ty, loc: l }));
                }
            }
            "RecordDecl" | "EnumDecl" if user => tag_decl(d, &anon_names, &mut out.types),
            "FunctionDecl" => {
                imp.locals.clear();
                out.functions.push(imp.function(d, user));
            }
            "VarDecl" => {
                imp.locals.clear();
                let var = imp.var(d);
                let defined = var.storage != Storage::Extern || var.init.is_some();
                out.globals.push(Global {
                    var,
                    defined,
                    system: !user,
                });
            }
            _ => {}
        }
    }
    // The outermost external header of each include chain is what a project
    // file names in its `#include <...>` line.
    for f in sys_files {
        let mut top_file = f;
        for _ in 0..64 {
            match includer.get(&top_file) {
                Some(up) if !(imp.is_user)(up) => top_file = up.clone(),
                _ => break,
            }
        }
        if !out.system_headers.contains(&top_file) {
            out.system_headers.push(top_file);
        }
    }
    out.user_files = user_files.into_iter().collect();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unescape_decodes_c_escapes() {
        assert_eq!(
            unescape(r#""a\n\t\\\"\x41\101\0""#).unwrap(),
            b"a\n\t\\\"AA\0"
        );
        assert_eq!(unescape(r#"L"wide""#), None);
        assert_eq!(unescape(r#""\q""#), None);
    }

    #[test]
    fn anonymous_tags_are_derived_from_the_location() {
        assert_eq!(
            fix_anon("(unnamed struct at /x/my-file.c:6:46)").unwrap(),
            "anon_my_file_6_46"
        );
        assert_eq!(fix_anon("point"), None);
    }

    #[test]
    fn locations_carry_over_omitted_file_and_line() {
        let json = r#"{"kind":"TranslationUnitDecl","inner":[
          {"id":"1","kind":"VarDecl","loc":{"file":"/p/a.c","line":3,"col":5},"name":"x","type":{"qualType":"int"}},
          {"id":"2","kind":"VarDecl","loc":{"col":9},"name":"y","type":{"qualType":"int"}},
          {"id":"3","kind":"VarDecl","loc":{"line":7,"col":1},"name":"z","type":{"qualType":"int"},"storageClass":"extern"}]}"#;
        let tu = import_tu(json, "/p/a.c", &|f| f.starts_with("/p/")).unwrap();
        let locs: Vec<String> = tu.globals.iter().map(|g| g.var.loc.to_string()).collect();
        assert_eq!(locs, ["/p/a.c:3:5", "/p/a.c:3:9", "/p/a.c:7:1"]);
        assert!(tu.globals[0].defined && !tu.globals[2].defined);
    }

    #[test]
    fn records_defined_inside_a_record_are_declared_before_it() {
        // typedef struct ct { union { short freq; short code; } fc; enum { A, B } k; } ct;
        let json = r#"{"kind":"TranslationUnitDecl","inner":[
          {"id":"1","kind":"RecordDecl","loc":{"file":"/p/d.h","line":2,"col":9},"name":"ct","tagUsed":"struct","completeDefinition":true,"inner":[
            {"id":"2","kind":"RecordDecl","loc":{"line":3,"col":5},"tagUsed":"union","completeDefinition":true,"inner":[
              {"id":"3","kind":"FieldDecl","loc":{"line":4,"col":15},"name":"freq","type":{"qualType":"short"}},
              {"id":"4","kind":"FieldDecl","loc":{"line":5,"col":15},"name":"code","type":{"qualType":"short"}}]},
            {"id":"5","kind":"FieldDecl","loc":{"line":6,"col":7},"name":"fc","type":{"qualType":"union (unnamed union at /p/d.h:3:5)"}},
            {"id":"6","kind":"EnumDecl","loc":{"line":7,"col":5},"inner":[
              {"id":"7","kind":"EnumConstantDecl","name":"A","type":{"qualType":"int"}},
              {"id":"8","kind":"EnumConstantDecl","name":"B","type":{"qualType":"int"}}]},
            {"id":"9","kind":"FieldDecl","loc":{"line":7,"col":19},"name":"k","type":{"qualType":"enum (unnamed enum at /p/d.h:7:5)"}}]}]}"#;
        let tu = import_tu(json, "/p/a.c", &|f| f.starts_with("/p/")).unwrap();
        let tags: Vec<String> = tu
            .types
            .iter()
            .map(|t| match t {
                TypeDecl::Record(r) => {
                    format!("{} {}", if r.union { "union" } else { "struct" }, r.tag)
                }
                TypeDecl::Enum(e) => format!("enum {}", e.tag),
                TypeDecl::Typedef(t) => format!("typedef {}", t.name),
            })
            .collect();
        assert_eq!(tags, ["union anon_d_3_5", "enum anon_d_7_5", "struct ct"]);
        let TypeDecl::Record(outer) = &tu.types[2] else {
            panic!("not a record")
        };
        let fields: Vec<String> = outer
            .fields
            .as_ref()
            .unwrap()
            .iter()
            .map(|f| f.ty.declare(&f.name))
            .collect();
        assert_eq!(fields, ["union anon_d_3_5 fc", "enum anon_d_7_5 k"]);
    }

    #[test]
    fn an_anonymous_member_is_never_a_field_that_declares_nothing() {
        // struct { int a; struct { int : 32; }; int : 8; } v;
        // The anonymous struct has no named member, so clang lists only its
        // implicit unnamed field; printed with the hoisted tag it would
        // declare nothing and the struct would shrink from 8 bytes to 4.
        let json = r#"{"kind":"TranslationUnitDecl","inner":[
          {"id":"1","kind":"RecordDecl","loc":{"file":"/p/a.c","line":1,"col":1},"name":"s","tagUsed":"struct","completeDefinition":true,"inner":[
            {"id":"2","kind":"FieldDecl","loc":{"line":1,"col":16},"name":"a","type":{"qualType":"int"}},
            {"id":"3","kind":"RecordDecl","loc":{"line":1,"col":19},"tagUsed":"struct","completeDefinition":true,"inner":[
              {"id":"4","kind":"FieldDecl","loc":{"line":1,"col":28},"type":{"qualType":"int"},"isBitfield":true,"inner":[
                {"id":"5","kind":"ConstantExpr","type":{"qualType":"int"},"value":"32"}]}]},
            {"id":"6","kind":"FieldDecl","loc":{"line":1,"col":19},"isImplicit":true,"type":{"qualType":"struct (anonymous at /p/a.c:1:19)"}},
            {"id":"7","kind":"FieldDecl","loc":{"line":1,"col":42},"type":{"qualType":"int"},"isBitfield":true,"inner":[
              {"id":"8","kind":"ConstantExpr","type":{"qualType":"int"},"value":"8"}]}]}]}"#;
        let tu = import_tu(json, "/p/a.c", &|f| f.starts_with("/p/")).unwrap();
        let TypeDecl::Record(outer) = tu.types.last().unwrap() else {
            panic!("not a record")
        };
        let fields = outer.fields.as_ref().unwrap();
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0].ty, QType::int());
        assert!(matches!(&fields[1].ty.ty, Type::Unknown(why) if why.contains("anonymous member")));
        // Unnamed bit-fields are padding and stay.
        assert_eq!(
            (fields[2].ty.clone(), fields[2].bits),
            (QType::int(), Some(8))
        );
    }

    #[test]
    fn union_initializers_name_their_member_and_va_list_keeps_a_declarable_type() {
        // union u g = { .f = 1.5f };   void log(va_list ap);
        let json = r#"{"kind":"TranslationUnitDecl","inner":[
          {"id":"1","kind":"VarDecl","loc":{"file":"/p/a.c","line":1,"col":9},"name":"g","type":{"qualType":"union u"},"init":"c","inner":[
            {"id":"2","kind":"InitListExpr","type":{"qualType":"union u"},"field":{"id":"9","kind":"FieldDecl","name":"f","type":{"qualType":"float"}},"inner":[
              {"id":"3","kind":"FloatingLiteral","type":{"qualType":"float"},"value":"1.5"}]}]},
          {"id":"4","kind":"FunctionDecl","loc":{"line":2,"col":6},"name":"log","type":{"qualType":"void (struct __va_list_tag *)"},"inner":[
            {"id":"5","kind":"ParmVarDecl","loc":{"line":2,"col":18},"name":"ap","type":{"qualType":"struct __va_list_tag *"}}]}]}"#;
        let tu = import_tu(json, "/p/a.c", &|f| f.starts_with("/p/")).unwrap();
        let init = tu.globals[0].var.init.as_ref().unwrap();
        assert!(matches!(&init.kind, ExprKind::UnionInit(f, _) if f == "f"));
        assert_eq!(
            tu.functions[0].params[0].ty.declare("ap"),
            "__builtin_va_list ap"
        );
    }

    #[test]
    fn malformed_json_is_an_error() {
        assert!(import_tu("{", "a.c", &|_| true).is_err());
    }
}
