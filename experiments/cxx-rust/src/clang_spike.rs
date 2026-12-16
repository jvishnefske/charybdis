//! Q2 Spike A: imports C++17 vertical-slice programs via clang's JSON AST
//! (`clang++ -std=c++17 -fsyntax-only -Xclang -ast-dump=json`), supporting
//! both raw `#include` and precompiled header (`-include-pch`) modes.

use crate::slice_ir::{
    BinOp, BuiltinMethod, Diag, Expr, FuncDef, Param, Program, Stmt, StructDef, Ty, UnOp,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Builds a precompiled header (`.pch`) from `header_path` for fast clang JSON AST dumps.
pub fn build_pch(header_path: &Path, pch_out: &Path) -> Result<(), String> {
    let out = Command::new("clang++")
        .args(["-std=c++17", "-x", "c++-header", "-w"])
        .arg(header_path)
        .arg("-o")
        .arg(pch_out)
        .output()
        .map_err(|e| format!("failed to run clang++: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(())
}

/// Runs `clang++ -std=c++17 -fsyntax-only -Xclang -ast-dump=json` on `cpp_path`.
/// If `pch_path` is `Some`, passes `-include-pch <pch>` so standard headers are not re-dumped.
pub fn dump_clang_json(
    cpp_path: &Path,
    include_dir: &Path,
    pch_path: Option<&Path>,
) -> Result<String, Vec<Diag>> {
    let file = cpp_path.display().to_string();
    let mut cmd = Command::new("clang++");
    cmd.args([
        "-std=c++17",
        "-w",
        "-fsyntax-only",
        "-Xclang",
        "-ast-dump=json",
    ]);
    cmd.arg("-I").arg(include_dir);
    if let Some(pch) = pch_path {
        cmd.arg("-include-pch").arg(pch);
    }
    cmd.arg(cpp_path);
    let out = cmd.output().map_err(|e| {
        vec![Diag::new(
            &file,
            1,
            1,
            "E-CLANG",
            format!("cannot run clang++: {e}"),
        )]
    })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let first = stderr
            .lines()
            .find(|l| l.contains("error:"))
            .unwrap_or(stderr.trim());
        return Err(vec![Diag::new(&file, 1, 1, "E-CLANG", first)]);
    }
    String::from_utf8(out.stdout).map_err(|e| {
        vec![Diag::new(
            &file,
            1,
            1,
            "E-CLANG",
            format!("invalid utf8: {e}"),
        )]
    })
}

/// Parses a C++17 vertical-slice file via clang JSON AST into normalized [`Program`].
pub fn parse_cxx_clang(
    cpp_path: &Path,
    include_dir: &Path,
    pch_path: Option<&Path>,
) -> Result<(Program, usize), Vec<Diag>> {
    let json_text = dump_clang_json(cpp_path, include_dir, pch_path)?;
    let bytes = json_text.len();
    let file = cpp_path.display().to_string();
    let prog = import_clang_json(&json_text, &file)?;
    Ok((prog, bytes))
}

/// Pure JSON-to-IR importer for clang's `-ast-dump=json` output.
pub fn import_clang_json(json_text: &str, target_file: &str) -> Result<Program, Vec<Diag>> {
    let root: Value = serde_json::from_str(json_text)
        .map_err(|e| vec![Diag::new(target_file, 1, 1, "E-CLANG-JSON", e.to_string())])?;

    let target_name = Path::new(target_file)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| target_file.to_string());

    let mut imp = Importer {
        target_file: target_file.to_string(),
        target_name,
        cur_file: String::new(),
        cur_line: 1,
        cur_col: 1,
        diags: Vec::new(),
        structs: BTreeMap::new(),
        fn_sigs: BTreeMap::new(),
        locals: BTreeMap::new(),
    };

    let mut structs = Vec::new();
    let mut fn_nodes: Vec<&Value> = Vec::new();

    if let Some(inner) = root.get("inner").and_then(Value::as_array) {
        for node in inner {
            imp.update_loc(node);
            if !imp.in_target_file() {
                continue;
            }
            let kind = node.get("kind").and_then(Value::as_str).unwrap_or("");
            match kind {
                "CXXRecordDecl" => {
                    if node.get("completeDefinition").and_then(Value::as_bool) != Some(true) {
                        continue;
                    }
                    if node.get("tagUsed").and_then(Value::as_str) == Some("class") {
                        imp.err("E-CLASS", "classes are outside the subset; use struct");
                        continue;
                    }
                    if let Some(s) = imp.import_struct(node) {
                        imp.structs.insert(s.name.clone(), s.clone());
                        structs.push(s);
                    }
                }
                "FunctionDecl" => {
                    if let Some((name, params, ret, has_body)) = imp.import_fn_sig(node) {
                        imp.fn_sigs
                            .insert(name, (params.iter().map(|p| p.ty.clone()).collect(), ret));
                        if has_body {
                            fn_nodes.push(node);
                        }
                    }
                }
                "FunctionTemplateDecl" | "ClassTemplateDecl" => {
                    imp.err("E-TEMPLATE", "templates are outside the vertical slice");
                }
                "NamespaceDecl" | "UsingDirectiveDecl" | "UsingDecl" => {
                    imp.err(
                        "E-NAMESPACE",
                        "namespaces/using are outside the vertical slice",
                    );
                }
                "VarDecl" => {
                    imp.err("E-GLOBAL", "global variables are outside the subset");
                }
                _ => {}
            }
        }
    }

    let mut funcs = Vec::new();
    for node in fn_nodes {
        imp.update_loc(node);
        if let Some(f) = imp.import_fn_body(node) {
            funcs.push(f);
        }
    }

    if !imp.diags.is_empty() {
        return Err(imp.diags);
    }

    let mut prog = Program { structs, funcs };
    prog.normalize();
    Ok(prog)
}

struct Importer {
    target_file: String,
    target_name: String,
    cur_file: String,
    cur_line: u32,
    cur_col: u32,
    diags: Vec<Diag>,
    structs: BTreeMap<String, StructDef>,
    fn_sigs: BTreeMap<String, (Vec<Ty>, Ty)>,
    locals: BTreeMap<String, Ty>,
}

impl Importer {
    fn update_loc(&mut self, node: &Value) {
        if let Some(loc) = node
            .get("loc")
            .or_else(|| node.get("range").and_then(|r| r.get("begin")))
        {
            let src = loc.get("expansionLoc").unwrap_or(loc);
            if let Some(f) = src.get("file").and_then(Value::as_str) {
                self.cur_file = f.to_string();
            }
            if let Some(l) = src.get("line").and_then(Value::as_u64) {
                self.cur_line = l as u32;
            }
            if let Some(c) = src.get("col").and_then(Value::as_u64) {
                self.cur_col = c as u32;
            }
        }
    }

    fn in_target_file(&self) -> bool {
        if self.cur_file.is_empty() {
            return false;
        }
        self.cur_file == self.target_file
            || Path::new(&self.cur_file)
                .file_name()
                .is_some_and(|n| n.to_string_lossy() == self.target_name)
    }

    fn err(&mut self, rule: &str, msg: impl Into<String>) {
        self.diags.push(Diag::new(
            &self.target_file,
            self.cur_line,
            self.cur_col,
            rule,
            msg,
        ));
    }

    fn parse_qual_type(&mut self, qt: &str, allow_plain_int: bool) -> Option<Ty> {
        let s = qt.trim();
        if s.ends_with('*') || s.contains(" *") {
            self.err(
                "E-PTR",
                format!("raw pointer type `{s}` is outside the subset"),
            );
            return None;
        }
        if let Some(rest) = s.strip_suffix('&') {
            let rest = rest.trim();
            let (is_mut, inner_str) = if let Some(c) = rest.strip_prefix("const ") {
                (false, c.trim())
            } else if let Some(c) = rest.strip_suffix(" const") {
                (false, c.trim())
            } else {
                (true, rest)
            };
            let inner = self.parse_qual_type(inner_str, false)?;
            return Some(Ty::Ref {
                inner: Box::new(inner),
                is_mut,
            });
        }
        let s = s.strip_prefix("const ").unwrap_or(s).trim();
        let s = s.strip_suffix(" const").unwrap_or(s).trim();
        let s = s.strip_prefix("struct ").unwrap_or(s).trim();

        match s {
            "std::int32_t" | "int32_t" => Some(Ty::I32),
            "std::int64_t" | "int64_t" => Some(Ty::I64),
            "std::uint32_t" | "uint32_t" => Some(Ty::U32),
            "std::uint64_t" | "uint64_t" => Some(Ty::U64),
            "std::size_t" | "size_t" => Some(Ty::USize),
            "bool" => Some(Ty::Bool),
            "void" => Some(Ty::Void),
            "int" if allow_plain_int => Some(Ty::I32),
            "int" | "long" | "short" | "char" | "unsigned int" | "unsigned long" | "float"
            | "double" => {
                self.err(
                    "E-TYPE",
                    format!("platform-dependent or float type `{s}` is outside the subset"),
                );
                None
            }
            _ => {
                if let Some(rest) = s
                    .strip_prefix("std::vector<")
                    .or_else(|| s.strip_prefix("vector<"))
                {
                    let inner = rest.strip_suffix('>')?.trim();
                    // Strip default allocator if clang expanded it
                    let elem_str = split_top_level_comma(inner).0.trim();
                    let elem = self.parse_qual_type(elem_str, false)?;
                    return Some(Ty::Vec(Box::new(elem)));
                }
                if let Some(rest) = s
                    .strip_prefix("std::array<")
                    .or_else(|| s.strip_prefix("array<"))
                {
                    let inner = rest.strip_suffix('>')?.trim();
                    let (elem_str, len_str) = split_top_level_comma(inner);
                    let elem = self.parse_qual_type(elem_str.trim(), false)?;
                    let len = len_str
                        .trim()
                        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
                        .parse::<usize>()
                        .ok()?;
                    return Some(Ty::Array(Box::new(elem), len));
                }
                if s.starts_with("auto") {
                    self.err("E-AUTO", "`auto` is forbidden; write explicit type");
                    return None;
                }
                if self.structs.contains_key(s) || is_plain_ident(s) {
                    Some(Ty::Struct(s.to_string()))
                } else {
                    self.err("E-TYPE", format!("unsupported type `{s}`"));
                    None
                }
            }
        }
    }

    fn import_struct(&mut self, node: &Value) -> Option<StructDef> {
        let name = node.get("name").and_then(Value::as_str)?.to_string();
        let mut fields = Vec::new();
        for child in children(node) {
            self.update_loc(child);
            match child.get("kind").and_then(Value::as_str).unwrap_or("") {
                "FieldDecl" => {
                    let fname = child.get("name").and_then(Value::as_str)?.to_string();
                    let qt = qual_type(child);
                    let fty = self.parse_qual_type(qt, false)?;
                    if fty.is_ref() {
                        self.err("E-REF-FIELD", "reference fields are forbidden");
                        return None;
                    }
                    fields.push((fname, fty));
                }
                "CXXMethodDecl" | "CXXConstructorDecl" | "CXXDestructorDecl"
                    if child.get("isImplicit").and_then(Value::as_bool) != Some(true) =>
                {
                    self.err("E-METHOD", "methods are outside the vertical slice");
                    return None;
                }
                _ => {}
            }
        }
        Some(StructDef { name, fields })
    }

    fn import_fn_sig(&mut self, node: &Value) -> Option<(String, Vec<Param>, Ty, bool)> {
        let name = node.get("name").and_then(Value::as_str)?.to_string();
        let full_qt = qual_type(node);
        let ret_str = full_qt.split('(').next().unwrap_or("").trim();
        let ret = self.parse_qual_type(ret_str, name == "main")?;
        if ret.is_ref() {
            self.err("E-REF-RETURN", "returning a reference is forbidden");
            return None;
        }
        let mut params = Vec::new();
        let mut has_body = false;
        for child in children(node) {
            self.update_loc(child);
            match child.get("kind").and_then(Value::as_str).unwrap_or("") {
                "ParmVarDecl" => {
                    let pname = child
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("_")
                        .to_string();
                    let pty = self.parse_qual_type(qual_type(child), false)?;
                    params.push(Param {
                        name: pname,
                        ty: pty,
                        is_mut: false,
                    });
                }
                "CompoundStmt" => {
                    has_body = true;
                }
                _ => {}
            }
        }
        Some((name, params, ret, has_body))
    }

    fn import_fn_body(&mut self, node: &Value) -> Option<FuncDef> {
        let (name, params, ret, _) = self.import_fn_sig(node)?;
        self.locals.clear();
        for p in &params {
            self.locals.insert(p.name.clone(), p.ty.clone());
        }
        let compound = children(node)
            .into_iter()
            .find(|c| c.get("kind").and_then(Value::as_str) == Some("CompoundStmt"))?;
        let body = self.import_stmts(compound);
        Some(FuncDef {
            name,
            params,
            ret,
            body,
        })
    }

    fn import_stmts(&mut self, node: &Value) -> Vec<Stmt> {
        let kind = node.get("kind").and_then(Value::as_str).unwrap_or("");
        if kind == "CompoundStmt" {
            let mut out = Vec::new();
            for c in children(node) {
                self.update_loc(c);
                if let Some(s) = self.import_stmt(c) {
                    out.push(s);
                }
            }
            out
        } else {
            self.import_stmt(node).into_iter().collect()
        }
    }

    fn import_stmt(&mut self, node: &Value) -> Option<Stmt> {
        self.update_loc(node);
        let kind = node.get("kind").and_then(Value::as_str).unwrap_or("");
        match kind {
            "DeclStmt" => {
                let decl = children(node).into_iter().next()?;
                self.update_loc(decl);
                if decl.get("kind").and_then(Value::as_str) != Some("VarDecl") {
                    self.err("E-DECL", "unsupported local declaration");
                    return None;
                }
                let name = decl.get("name").and_then(Value::as_str)?.to_string();
                let qt = qual_type(decl);
                if qt.contains("auto") {
                    self.err("E-AUTO", "`auto` is forbidden; write explicit type");
                    return None;
                }
                let is_const = qt.trim_start().starts_with("const ");
                let ty = self.parse_qual_type(qt, false)?;
                if ty.is_ref() {
                    self.err("E-REF-LOCAL", "reference locals are forbidden");
                    return None;
                }
                let Some(init_node) = children(decl).into_iter().next() else {
                    self.err("E-UNINIT", "variable must be initialised");
                    return None;
                };
                let raw_init = self.import_expr(init_node, Some(&ty))?;
                let init = self.coerce_rvalue(raw_init, &ty);
                self.locals.insert(name.clone(), ty.clone());
                Some(Stmt::Let {
                    name,
                    ty,
                    is_mut: !is_const,
                    init,
                })
            }
            "IfStmt" => {
                let kids = children(node);
                let cond = self.import_expr(kids.first()?, Some(&Ty::Bool))?;
                let then_body = self.import_stmts(kids.get(1)?);
                let else_body = kids
                    .get(2)
                    .map(|e| self.import_stmts(e))
                    .unwrap_or_default();
                Some(Stmt::If {
                    cond,
                    then_body,
                    else_body,
                })
            }
            "WhileStmt" => {
                let kids = children(node);
                let cond = self.import_expr(kids.first()?, Some(&Ty::Bool))?;
                let body = self.import_stmts(kids.get(1)?);
                Some(Stmt::While { cond, body })
            }
            "ForStmt" => {
                // clang JSON ForStmt inner has 5 slots (nulls omitted or empty objects):
                // [init, condVar, cond, inc, body]
                let arr = node.get("inner").and_then(Value::as_array)?;
                if arr.len() < 5 {
                    self.err("E-FOR", "unexpected ForStmt structure");
                    return None;
                }
                let init_stmt = self.import_stmt(&arr[0])?;
                let (var, ty, start) = match init_stmt {
                    Stmt::Let { name, ty, init, .. } => (name, ty, init),
                    _ => {
                        self.err("E-FOR", "for loop must declare loop variable");
                        return None;
                    }
                };
                let cond_expr = self.import_expr(&arr[2], Some(&Ty::Bool))?;
                let end = match cond_expr {
                    Expr::Binary {
                        op: BinOp::Lt, rhs, ..
                    } => *rhs,
                    _ => {
                        self.err("E-FOR", "for loop condition must be `var < end`");
                        return None;
                    }
                };
                let body = self.import_stmts(&arr[4]);
                Some(Stmt::ForRange {
                    var,
                    ty,
                    start,
                    end,
                    body,
                })
            }
            "ReturnStmt" => {
                let val = match children(node).into_iter().next() {
                    Some(e) => Some(self.import_expr(e, None)?),
                    None => None,
                };
                Some(Stmt::Return(val))
            }
            "GotoStmt" | "LabelStmt" | "DoStmt" => {
                self.err(
                    "E-CONTROL",
                    format!("unsupported control statement `{kind}`"),
                );
                None
            }
            "CXXTryStmt" | "CXXThrowExpr" => {
                self.err("E-EXC", "exceptions are outside the subset");
                None
            }
            "ExprWithCleanups" => {
                let inner = children(node).into_iter().next()?;
                self.import_stmt(inner)
            }
            "BinaryOperator" if node.get("opcode").and_then(Value::as_str) == Some("=") => {
                let kids = children(node);
                let (lhs_raw, lhs_is_ref, target_ty) = self.import_place(kids.first()?)?;
                let target = if lhs_is_ref {
                    Expr::Deref(Box::new(lhs_raw))
                } else {
                    lhs_raw
                };
                let rhs_raw = self.import_expr(kids.get(1)?, target_ty.as_ref())?;
                let value = match &target_ty {
                    Some(t) => self.coerce_rvalue(rhs_raw, t),
                    None => rhs_raw,
                };
                Some(Stmt::Assign { target, value })
            }
            "CallExpr" => {
                if let Some(arg) = self.try_import_println(node) {
                    return Some(Stmt::Print(arg));
                }
                let e = self.import_expr(node, None)?;
                Some(Stmt::ExprStmt(e))
            }
            "CXXMemberCallExpr" => {
                let e = self.import_expr(node, None)?;
                Some(Stmt::ExprStmt(e))
            }
            "CXXOperatorCallExpr" => {
                let kids = children(node);
                let op = kids.first().and_then(|n| decl_ref_name(n)).unwrap_or("");
                if op == "operator=" {
                    let (lhs_raw, lhs_is_ref, target_ty) = self.import_place(kids.get(1)?)?;
                    let target = if lhs_is_ref {
                        Expr::Deref(Box::new(lhs_raw))
                    } else {
                        lhs_raw
                    };
                    let rhs_raw = self.import_expr(kids.get(2)?, target_ty.as_ref())?;
                    let value = match &target_ty {
                        Some(t) => self.coerce_rvalue(rhs_raw, t),
                        None => rhs_raw,
                    };
                    return Some(Stmt::Assign { target, value });
                }
                let e = self.import_expr(node, None)?;
                Some(Stmt::ExprStmt(e))
            }
            other => {
                self.err("E-STMT", format!("unsupported statement `{other}`"));
                None
            }
        }
    }

    fn try_import_println(&mut self, node: &Value) -> Option<Expr> {
        let kids = children(node);
        let callee = unwrap_casts(kids.first()?);
        let name = callee
            .get("referencedDecl")
            .and_then(|d| d.get("name"))
            .and_then(Value::as_str)?;
        if name == "println" {
            let arg = kids.get(1)?;
            return self.import_expr(arg, None);
        }
        None
    }

    fn import_place(&mut self, node: &Value) -> Option<(Expr, bool, Option<Ty>)> {
        let n = unwrap_cleanups(node);
        let kind = n.get("kind").and_then(Value::as_str).unwrap_or("");
        match kind {
            "DeclRefExpr" => {
                let name = n
                    .get("referencedDecl")
                    .and_then(|d| d.get("name"))
                    .and_then(Value::as_str)?
                    .to_string();
                let ty = self.locals.get(&name).cloned();
                let is_ref = ty.as_ref().is_some_and(Ty::is_ref);
                let val_ty = ty.map(|t| t.deref_ty().clone());
                Some((Expr::Var(name), is_ref, val_ty))
            }
            "MemberExpr" => {
                let field = n.get("name").and_then(Value::as_str)?.to_string();
                let base_node = children(n).into_iter().next()?;
                let (base, _, _) = self.import_place(base_node)?;
                let qt = qual_type(n);
                let ty = self.parse_qual_type(qt, false);
                Some((
                    Expr::Field {
                        base: Box::new(base),
                        field,
                    },
                    false,
                    ty,
                ))
            }
            "CXXOperatorCallExpr" => {
                let kids = children(n);
                let op = kids.first().and_then(|n| decl_ref_name(n)).unwrap_or("");
                if op == "operator[]" {
                    let (base, _, base_ty) = self.import_place(kids.get(1)?)?;
                    let idx = self.import_expr(kids.get(2)?, Some(&Ty::USize))?;
                    let elem_ty = base_ty.and_then(|bt| match bt {
                        Ty::Vec(et) | Ty::Array(et, _) => Some(*et),
                        _ => None,
                    });
                    return Some((
                        Expr::Index {
                            base: Box::new(base),
                            index: Box::new(idx),
                        },
                        false,
                        elem_ty,
                    ));
                }
                self.err(
                    "E-PLACE",
                    format!("unsupported operator `{op}` in assignment target"),
                );
                None
            }
            _ => {
                let e = self.import_expr(n, None)?;
                Some((e, false, None))
            }
        }
    }

    fn coerce_rvalue(&self, expr: Expr, expected: &Ty) -> Expr {
        if !expected.is_copy(&self.structs)
            && matches!(
                expr,
                Expr::Var(_) | Expr::Deref(_) | Expr::Field { .. } | Expr::Index { .. }
            )
        {
            return Expr::Clone(Box::new(expr));
        }
        expr
    }

    fn import_expr(&mut self, node: &Value, expected: Option<&Ty>) -> Option<Expr> {
        self.update_loc(node);
        let kind = node.get("kind").and_then(Value::as_str).unwrap_or("");
        match kind {
            "ParenExpr"
            | "ExprWithCleanups"
            | "MaterializeTemporaryExpr"
            | "CXXBindTemporaryExpr" => {
                let inner = children(node).into_iter().next()?;
                self.import_expr(inner, expected)
            }
            "ImplicitCastExpr" => {
                let ck = node.get("castKind").and_then(Value::as_str).unwrap_or("");
                let inner = children(node).into_iter().next()?;
                match ck {
                    "LValueToRValue"
                    | "NoOp"
                    | "FunctionToPointerDecay"
                    | "ConstructorConversion" => self.import_expr(inner, expected),
                    "IntegralCast" => {
                        // Allow implicit literal widening to expected integer type.
                        if is_int_literal(inner) {
                            let target = expected
                                .filter(|t| t.is_int())
                                .cloned()
                                .or_else(|| int_ty_from_canonical(qual_type(node)));
                            return self.import_expr(inner, target.as_ref());
                        }
                        self.import_expr(inner, expected)
                    }
                    _ => self.import_expr(inner, expected),
                }
            }
            "CXXFunctionalCastExpr" => {
                let target = self.parse_qual_type(qual_type(node), false)?;
                let inner = children(node).into_iter().next()?;
                self.import_expr(inner, Some(&target))
            }
            "CXXStaticCastExpr" => {
                let target = self.parse_qual_type(qual_type(node), false)?;
                let inner = children(node).into_iter().next()?;
                let e = self.import_expr(inner, None)?;
                Some(Expr::Cast {
                    expr: Box::new(e),
                    ty: target,
                })
            }
            "CStyleCastExpr" | "CXXReinterpretCastExpr" | "CXXConstCastExpr" => {
                self.err(
                    "E-CAST",
                    format!("forbidden cast `{kind}`; use static_cast"),
                );
                None
            }
            "IntegerLiteral" => {
                let val_str = node.get("value").and_then(Value::as_str)?;
                let val = val_str.parse::<i64>().ok()?;
                let ty = expected
                    .filter(|t| t.is_int())
                    .cloned()
                    .or_else(|| int_ty_from_canonical(qual_type(node)))
                    .unwrap_or(Ty::I32);
                Some(Expr::IntLit(val, ty))
            }
            "CXXBoolLiteralExpr" => {
                let v = node.get("value").and_then(Value::as_bool).unwrap_or(false);
                Some(Expr::BoolLit(v))
            }
            "DeclRefExpr" => {
                let name = node
                    .get("referencedDecl")
                    .and_then(|d| d.get("name"))
                    .and_then(Value::as_str)?
                    .to_string();
                if self.locals.get(&name).is_some_and(Ty::is_ref) {
                    Some(Expr::Deref(Box::new(Expr::Var(name))))
                } else {
                    Some(Expr::Var(name))
                }
            }
            "UnaryOperator" => {
                let opc = node.get("opcode").and_then(Value::as_str).unwrap_or("");
                let inner = children(node).into_iter().next()?;
                match opc {
                    "-" => {
                        let e = self.import_expr(inner, expected)?;
                        Some(Expr::Unary {
                            op: UnOp::Neg,
                            expr: Box::new(e),
                        })
                    }
                    "!" => {
                        let e = self.import_expr(inner, Some(&Ty::Bool))?;
                        Some(Expr::Unary {
                            op: UnOp::Not,
                            expr: Box::new(e),
                        })
                    }
                    "&" | "*" => {
                        self.err(
                            "E-PTR",
                            format!("pointer operator `{opc}` is outside the subset"),
                        );
                        None
                    }
                    other => {
                        self.err("E-UNOP", format!("unsupported unary operator `{other}`"));
                        None
                    }
                }
            }
            "BinaryOperator" => {
                let opc = node.get("opcode").and_then(Value::as_str).unwrap_or("");
                let op = match opc {
                    "+" => BinOp::Add,
                    "-" => BinOp::Sub,
                    "*" => BinOp::Mul,
                    "/" => BinOp::Div,
                    "%" => BinOp::Rem,
                    "==" => BinOp::Eq,
                    "!=" => BinOp::Ne,
                    "<" => BinOp::Lt,
                    "<=" => BinOp::Le,
                    ">" => BinOp::Gt,
                    ">=" => BinOp::Ge,
                    "&&" => BinOp::And,
                    "||" => BinOp::Or,
                    other => {
                        self.err("E-BINOP", format!("unsupported binary operator `{other}`"));
                        return None;
                    }
                };
                let kids = children(node);
                let op_expected = match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => expected,
                    _ => None,
                };
                let lhs = self.import_expr(kids.first()?, op_expected)?;
                let rhs = self.import_expr(kids.get(1)?, op_expected)?;
                Some(Expr::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                })
            }
            "MemberExpr" => {
                let field = node.get("name").and_then(Value::as_str)?.to_string();
                let base_node = children(node).into_iter().next()?;
                let (base, _, _) = self.import_place(base_node)?;
                Some(Expr::Field {
                    base: Box::new(base),
                    field,
                })
            }
            "CallExpr" => {
                let kids = children(node);
                let callee = unwrap_casts(kids.first()?);
                let func = callee
                    .get("referencedDecl")
                    .and_then(|d| d.get("name"))
                    .and_then(Value::as_str)?
                    .to_string();
                let sig = self.fn_sigs.get(&func).cloned();
                let mut args = Vec::new();
                for (i, arg_node) in kids.iter().skip(1).enumerate() {
                    let param_ty = sig.as_ref().and_then(|(ps, _)| ps.get(i)).cloned();
                    let expr = match &param_ty {
                        Some(Ty::Ref { is_mut, .. }) => {
                            let (place, is_ref, _) = self.import_place(arg_node)?;
                            if is_ref {
                                place
                            } else {
                                Expr::Borrow {
                                    expr: Box::new(place),
                                    is_mut: *is_mut,
                                }
                            }
                        }
                        Some(et) => {
                            let raw = self.import_expr(arg_node, Some(et))?;
                            self.coerce_rvalue(raw, et)
                        }
                        None => self.import_expr(arg_node, None)?,
                    };
                    args.push(expr);
                }
                Some(Expr::Call { func, args })
            }
            "CXXMemberCallExpr" => {
                let kids = children(node);
                let member = kids.first()?;
                let mname = member.get("name").and_then(Value::as_str)?;
                let recv_node = children(member).into_iter().next()?;
                let (recv, _, recv_ty) = self.import_place(recv_node)?;
                match mname {
                    "size" => Some(Expr::MethodCall {
                        receiver: Box::new(recv),
                        method: BuiltinMethod::Len,
                        args: Vec::new(),
                    }),
                    "push_back" => {
                        let elem_ty = recv_ty.and_then(|t| match t {
                            Ty::Vec(et) => Some(*et),
                            _ => None,
                        });
                        let arg_raw = self.import_expr(kids.get(1)?, elem_ty.as_ref())?;
                        let arg = match &elem_ty {
                            Some(et) => self.coerce_rvalue(arg_raw, et),
                            None => arg_raw,
                        };
                        Some(Expr::MethodCall {
                            receiver: Box::new(recv),
                            method: BuiltinMethod::Push,
                            args: vec![arg],
                        })
                    }
                    "pop_back" => Some(Expr::MethodCall {
                        receiver: Box::new(recv),
                        method: BuiltinMethod::Pop,
                        args: Vec::new(),
                    }),
                    other => {
                        self.err("E-METHOD", format!("unsupported method `.{other}()`"));
                        None
                    }
                }
            }
            "CXXOperatorCallExpr" => {
                let kids = children(node);
                let op = kids.first().and_then(|n| decl_ref_name(n)).unwrap_or("");
                if op == "operator[]" {
                    let (base, _, _) = self.import_place(kids.get(1)?)?;
                    let idx = self.import_expr(kids.get(2)?, Some(&Ty::USize))?;
                    return Some(Expr::Index {
                        base: Box::new(base),
                        index: Box::new(idx),
                    });
                }
                self.err("E-OP", format!("unsupported overloaded operator `{op}`"));
                None
            }
            "CXXConstructExpr" | "CXXTemporaryObjectExpr" => {
                let ty = expected
                    .cloned()
                    .or_else(|| self.parse_qual_type(qual_type(node), false))?;
                if let Ty::Vec(elem_ty) = &ty {
                    if let Some(elems) = self.extract_vec_elems(node, elem_ty) {
                        return Some(Expr::VecLit {
                            elem_ty: (**elem_ty).clone(),
                            elems,
                        });
                    }
                }
                let kids = children(node);
                if kids.len() == 1 {
                    return self.import_expr(kids[0], Some(&ty));
                }
                self.err("E-CTOR", format!("unsupported constructor for `{ty:?}`"));
                None
            }
            "InitListExpr" => {
                let ty = expected
                    .cloned()
                    .or_else(|| self.parse_qual_type(qual_type(node), false))?;
                match &ty {
                    Ty::Struct(sname) => {
                        let sdef = self.structs.get(sname).cloned()?;
                        let kids = children(node);
                        let mut fields = Vec::new();
                        for ((fname, fty), child) in sdef.fields.iter().zip(kids.iter()) {
                            let val = self.import_expr(child, Some(fty))?;
                            fields.push((fname.clone(), self.coerce_rvalue(val, fty)));
                        }
                        Some(Expr::StructLit {
                            name: sname.clone(),
                            fields,
                        })
                    }
                    Ty::Array(elem_ty, _) => {
                        // libstdc++ wraps std::array's elements in an inner InitListExpr
                        let elem_nodes = unwrap_array_init(node);
                        let mut elems = Vec::new();
                        for en in elem_nodes {
                            let v = self.import_expr(en, Some(elem_ty))?;
                            elems.push(self.coerce_rvalue(v, elem_ty));
                        }
                        Some(Expr::ArrayLit {
                            elem_ty: (**elem_ty).clone(),
                            elems,
                        })
                    }
                    Ty::I32 | Ty::I64 | Ty::U32 | Ty::U64 | Ty::USize => {
                        let inner = children(node).into_iter().next()?;
                        self.import_expr(inner, Some(&ty))
                    }
                    _ => {
                        self.err(
                            "E-INIT",
                            format!("unsupported initializer list for `{ty:?}`"),
                        );
                        None
                    }
                }
            }
            "CXXNewExpr" | "CXXDeleteExpr" | "CXXNullPtrLiteralExpr" => {
                self.err(
                    "E-PTR",
                    format!("pointer expression `{kind}` is outside the subset"),
                );
                None
            }
            other => {
                self.err("E-EXPR", format!("unsupported expression `{other}`"));
                None
            }
        }
    }

    fn extract_vec_elems(&mut self, node: &Value, elem_ty: &Ty) -> Option<Vec<Expr>> {
        let mut elems = Vec::new();
        for c in children(node) {
            let k = c.get("kind").and_then(Value::as_str).unwrap_or("");
            if k == "CXXStdInitializerListExpr" {
                if let Some(init) = find_first_kind(c, "InitListExpr") {
                    for en in children(init) {
                        let v = self.import_expr(en, Some(elem_ty))?;
                        elems.push(self.coerce_rvalue(v, elem_ty));
                    }
                    return Some(elems);
                }
            }
            if k == "CXXDefaultArgExpr" {
                continue;
            }
            if k == "ImplicitCastExpr" || k == "DeclRefExpr" {
                // Copy of an existing vector; handled by caller if single arg
                return None;
            }
        }
        Some(elems)
    }
}

fn children(node: &Value) -> Vec<&Value> {
    node.get("inner")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

fn qual_type(node: &Value) -> &str {
    node.get("type")
        .and_then(|t| t.get("qualType"))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn unwrap_casts(mut node: &Value) -> &Value {
    while matches!(
        node.get("kind").and_then(Value::as_str),
        Some("ImplicitCastExpr" | "ParenExpr")
    ) {
        if let Some(first) = children(node).into_iter().next() {
            node = first;
        } else {
            break;
        }
    }
    node
}

fn unwrap_cleanups(mut node: &Value) -> &Value {
    while matches!(
        node.get("kind").and_then(Value::as_str),
        Some("ImplicitCastExpr" | "ParenExpr" | "ExprWithCleanups" | "MaterializeTemporaryExpr")
    ) {
        if let Some(first) = children(node).into_iter().next() {
            node = first;
        } else {
            break;
        }
    }
    node
}

fn decl_ref_name(node: &Value) -> Option<&str> {
    let n = unwrap_casts(node);
    n.get("referencedDecl")
        .and_then(|d| d.get("name"))
        .and_then(Value::as_str)
}

fn is_int_literal(node: &Value) -> bool {
    match node.get("kind").and_then(Value::as_str) {
        Some("IntegerLiteral") => true,
        Some("UnaryOperator") => children(node)
            .into_iter()
            .next()
            .is_some_and(is_int_literal),
        _ => false,
    }
}

fn unwrap_array_init(node: &Value) -> Vec<&Value> {
    let kids = children(node);
    if kids.len() == 1 && kids[0].get("kind").and_then(Value::as_str) == Some("InitListExpr") {
        children(kids[0])
    } else {
        kids
    }
}

fn find_first_kind<'a>(node: &'a Value, target: &str) -> Option<&'a Value> {
    if node.get("kind").and_then(Value::as_str) == Some(target) {
        return Some(node);
    }
    for c in children(node) {
        if let Some(found) = find_first_kind(c, target) {
            return Some(found);
        }
    }
    None
}

fn split_top_level_comma(s: &str) -> (&str, &str) {
    let mut depth = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return (&s[..i], &s[i + 1..]),
            _ => {}
        }
    }
    (s, "")
}

fn int_ty_from_canonical(qt: &str) -> Option<Ty> {
    match qt.trim() {
        "int" | "std::int32_t" | "int32_t" => Some(Ty::I32),
        "long" | "long long" | "std::int64_t" | "int64_t" => Some(Ty::I64),
        "unsigned int" | "std::uint32_t" | "uint32_t" => Some(Ty::U32),
        "unsigned long" | "unsigned long long" | "std::uint64_t" | "uint64_t" => Some(Ty::U64),
        "std::size_t" | "size_t" => Some(Ty::USize),
        _ => None,
    }
}

fn is_plain_ident(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
