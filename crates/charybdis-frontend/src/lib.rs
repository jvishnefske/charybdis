//! Whole-project C front end.
//!
//! Each translation unit is parsed by clang itself
//! (`clang -fsyntax-only -Xclang -ast-dump=json`) and the JSON AST is
//! imported into the charybdis IR; the units are then linked into one
//! [`Program`]. See design.md (FE-1) for why the JSON AST is used instead
//! of the libclang C API.

pub mod import;
pub mod link;
pub mod project;

use charybdis_ir::{Diagnostic, Program};
use project::{Project, Unit};
use std::process::Command;

/// Name of the clang executable: `$CHARYBDIS_CLANG` or `clang`.
pub fn clang() -> String {
    std::env::var("CHARYBDIS_CLANG").unwrap_or_else(|_| "clang".into())
}

/// Runs clang on one unit and returns the JSON AST text.
pub fn dump_ast(unit: &Unit) -> Result<String, String> {
    let out = Command::new(clang())
        .current_dir(&unit.dir)
        .args(["-w", "-fsyntax-only", "-Xclang", "-ast-dump=json"])
        .args(&unit.flags)
        .arg(&unit.file)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", clang()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let first: Vec<&str> = err
            .lines()
            .filter(|l| l.contains("error"))
            .take(5)
            .collect();
        return Err(format!(
            "{}: clang failed:\n{}",
            unit.file.display(),
            first.join("\n")
        ));
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

/// The spelling of each system header that project files include directly,
/// recovered from the `#include <...>` lines of those files.
fn include_names(user_files: &[String], system_headers: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for user in user_files {
        let Ok(text) = std::fs::read_to_string(user) else {
            continue;
        };
        for line in text.lines() {
            let t = line.trim_start();
            let Some(rest) = t.strip_prefix('#') else {
                continue;
            };
            let Some(rest) = rest.trim_start().strip_prefix("include") else {
                continue;
            };
            let rest = rest.trim_start();
            let name = match rest.strip_prefix('<').and_then(|r| r.split('>').next()) {
                Some(n) => n,
                None => continue,
            };
            let suffix = format!("/{name}");
            if system_headers.iter().any(|s| s.ends_with(&suffix)) && !out.iter().any(|o| o == name)
            {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// Parses and links a whole project.
pub fn load(project: &Project) -> Result<(Program, Vec<Diagnostic>), String> {
    if project.units.is_empty() {
        return Err(format!(
            "no C translation units found under {}",
            project.root.display()
        ));
    }
    let root = project.root.to_string_lossy().into_owned();
    let jsons: Vec<Result<String, String>> = std::thread::scope(|s| {
        let handles: Vec<_> = project
            .units
            .iter()
            .map(|u| s.spawn(move || dump_ast(u)))
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("clang thread panicked".into()))
            })
            .collect()
    });
    let mut tus = Vec::new();
    let mut user_files: Vec<String> = Vec::new();
    let mut system_headers: Vec<String> = Vec::new();
    for (i, (u, json)) in project.units.iter().zip(jsons).enumerate() {
        let dir = u.dir.clone();
        let is_user = |f: &str| {
            let p = std::path::Path::new(f);
            let abs = if p.is_absolute() {
                p.to_path_buf()
            } else {
                dir.join(p)
            };
            let abs = abs.canonicalize().unwrap_or(abs);
            abs.starts_with(&root)
        };
        let tu = import::import_tu(&json?, &u.file.to_string_lossy(), i, &is_user)?;
        for user in &tu.user_files {
            let p = std::path::Path::new(user);
            let abs = if p.is_absolute() {
                p.to_path_buf()
            } else {
                dir.join(p)
            };
            let abs = abs.to_string_lossy().into_owned();
            if !user_files.contains(&abs) {
                user_files.push(abs);
            }
        }
        for s in &tu.system_headers {
            if !system_headers.contains(s) {
                system_headers.push(s.clone());
            }
        }
        tus.push(tu);
    }
    let (mut program, diags) = link::link(&project.name, tus);
    program.includes = include_names(&user_files, &system_headers);
    Ok((program, diags))
}
