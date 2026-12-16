//! Q1 probe: tests whether a C++17 file parses through clang's JSON AST into
//! the existing C-track IR (`charybdis-frontend` + `charybdis-ir`) without
//! `Unknown` types or `Unsupported` nodes.

use charybdis_frontend::import::{import_tu, Tu};
use charybdis_ir::{Expr, ExprKind, Stmt, StmtKind, Type, TypeDecl};
use std::path::Path;
use std::process::Command;

/// Result of probing one C++17 file with the existing C-track frontend + IR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CFrontendProbe {
    pub clang_json_ok: bool,
    pub c_ir_import_ok: bool,
    pub c_ir_clean: bool,
    pub unsupported_count: usize,
    pub unknown_type_count: usize,
}

/// Probes `cpp_path` using `clang++ -std=c++17 -fsyntax-only -Xclang -ast-dump=json`
/// and feeds the JSON into `charybdis_frontend::import::import_tu`.
pub fn probe_c_frontend(cpp_path: &Path) -> CFrontendProbe {
    let out = match Command::new("clang++")
        .args([
            "-std=c++17",
            "-w",
            "-fsyntax-only",
            "-Xclang",
            "-ast-dump=json",
        ])
        .arg(cpp_path)
        .output()
    {
        Ok(o) => o,
        Err(_) => {
            return CFrontendProbe {
                clang_json_ok: false,
                c_ir_import_ok: false,
                c_ir_clean: false,
                unsupported_count: 0,
                unknown_type_count: 0,
            }
        }
    };
    if !out.status.success() {
        return CFrontendProbe {
            clang_json_ok: false,
            c_ir_import_ok: false,
            c_ir_clean: false,
            unsupported_count: 0,
            unknown_type_count: 0,
        };
    }
    let json_text = String::from_utf8_lossy(&out.stdout);
    let path_str = cpp_path.to_string_lossy().into_owned();
    let fname = cpp_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path_str.clone());
    let tu = match import_tu(&json_text, &path_str, &|f| {
        f == path_str
            || Path::new(f)
                .file_name()
                .is_some_and(|n| n.to_string_lossy() == fname)
    }) {
        Ok(t) => t,
        Err(_) => {
            return CFrontendProbe {
                clang_json_ok: true,
                c_ir_import_ok: false,
                c_ir_clean: false,
                unsupported_count: 0,
                unknown_type_count: 0,
            }
        }
    };
    let (unsup, unk, user_defs) = count_tu_gaps(&tu);
    CFrontendProbe {
        clang_json_ok: true,
        c_ir_import_ok: true,
        // Clean only if user code produced definitions and zero unsupported/unknown nodes.
        c_ir_clean: user_defs > 0 && unsup == 0 && unk == 0,
        unsupported_count: unsup,
        unknown_type_count: unk,
    }
}

/// Counts `Unsupported` nodes, `Type::Unknown` occurrences, and user-defined functions in a [`Tu`].
pub fn count_tu_gaps(tu: &Tu) -> (usize, usize, usize) {
    let mut unsup = 0;
    let mut unk = 0;
    let mut user_defs = 0;

    for td in &tu.types {
        match td {
            TypeDecl::Record(r) => {
                if let Some(fields) = &r.fields {
                    for f in fields {
                        count_ty(&f.ty.ty, &mut unk);
                    }
                }
            }
            TypeDecl::Typedef(t) => count_ty(&t.ty.ty, &mut unk),
            TypeDecl::Enum(_) => {}
        }
    }

    for f in &tu.functions {
        let Some(body) = &f.body else { continue };
        user_defs += 1;
        count_ty(&f.ret.ty, &mut unk);
        for p in &f.params {
            count_ty(&p.ty.ty, &mut unk);
        }
        count_stmt(body, &mut unsup, &mut unk);
    }

    for g in &tu.globals {
        if g.var.init.is_some() {
            count_ty(&g.var.ty.ty, &mut unk);
            if let Some(init) = &g.var.init {
                count_expr(init, &mut unsup, &mut unk);
            }
        }
    }

    (unsup, unk, user_defs)
}

fn count_ty(ty: &Type, unk: &mut usize) {
    match ty {
        Type::Unknown(_) => *unk += 1,
        Type::Pointer(q) | Type::Array(q, _) => count_ty(&q.ty, unk),
        Type::Func { ret, params, .. } => {
            count_ty(&ret.ty, unk);
            for p in params {
                count_ty(&p.ty, unk);
            }
        }
        _ => {}
    }
}

fn count_stmt(stmt: &Stmt, unsup: &mut usize, unk: &mut usize) {
    match &stmt.kind {
        StmtKind::Unsupported(_) => *unsup += 1,
        StmtKind::Compound(stmts) => {
            for s in stmts {
                count_stmt(s, unsup, unk);
            }
        }
        StmtKind::Decl(vars) => {
            for v in vars {
                count_ty(&v.ty.ty, unk);
                if let Some(init) = &v.init {
                    count_expr(init, unsup, unk);
                }
            }
        }
        StmtKind::Expr(e) | StmtKind::Return(Some(e)) => count_expr(e, unsup, unk),
        StmtKind::If { cond, then, els } => {
            count_expr(cond, unsup, unk);
            count_stmt(then, unsup, unk);
            if let Some(e) = els {
                count_stmt(e, unsup, unk);
            }
        }
        StmtKind::While { cond, body } | StmtKind::DoWhile { cond, body } => {
            count_expr(cond, unsup, unk);
            count_stmt(body, unsup, unk);
        }
        StmtKind::For {
            init,
            cond,
            inc,
            body,
        } => {
            if let Some(i) = init {
                count_stmt(i, unsup, unk);
            }
            if let Some(c) = cond {
                count_expr(c, unsup, unk);
            }
            if let Some(inc) = inc {
                count_expr(inc, unsup, unk);
            }
            count_stmt(body, unsup, unk);
        }
        StmtKind::Switch { cond, body } => {
            count_expr(cond, unsup, unk);
            count_stmt(body, unsup, unk);
        }
        StmtKind::Case { value, body } => {
            count_expr(value, unsup, unk);
            count_stmt(body, unsup, unk);
        }
        StmtKind::Default(b) | StmtKind::Label(_, b) => count_stmt(b, unsup, unk),
        StmtKind::Return(None)
        | StmtKind::Break
        | StmtKind::Continue
        | StmtKind::Goto(_)
        | StmtKind::Null => {}
    }
}

fn count_expr(expr: &Expr, unsup: &mut usize, unk: &mut usize) {
    expr.walk(&mut |e| {
        count_ty(&e.ty.ty, unk);
        if matches!(e.kind, ExprKind::Unsupported(_)) {
            *unsup += 1;
        }
        if let ExprKind::SizeofType(q) = &e.kind {
            count_ty(&q.ty, unk);
        }
    });
}
