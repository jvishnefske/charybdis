//! Whole-project C front end.
//!
//! Each translation unit is parsed by clang itself
//! (`clang -fsyntax-only -Xclang -ast-dump=json`) and the JSON AST is
//! imported into the charybdis IR; the units are then linked into one
//! [`Program`]. See design.md (D-1) for why the JSON AST is used instead
//! of the libclang C API.

pub mod import;
pub mod link;
pub mod project;

use charybdis_ir::{Diagnostic, Function, Loc, Program, QType, Type};
use project::{Project, Unit};
use std::path::Path;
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

/// True for a macro that selects what the system headers declare
/// (`_GNU_SOURCE`, `_FILE_OFFSET_BITS`, ...). `_FORTIFY_SOURCE` is a
/// hardening option of the build, not of the program, and is left out.
fn is_feature_macro(name: &str) -> bool {
    name != "_FORTIFY_SOURCE"
        && (name.starts_with('_') && name.ends_with("_SOURCE")
            || name.starts_with("__STDC_WANT_")
            || matches!(
                name,
                "_FILE_OFFSET_BITS" | "_TIME_BITS" | "_REENTRANT" | "_XOPEN_SOURCE_EXTENDED"
            ))
}

/// The feature-test macros of one translation unit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeatureMacros {
    /// Name and value of each macro that is defined, on the command line or
    /// in a project file, when the unit includes its first system header.
    /// That is the moment the C library decides what to declare.
    pub at_first_include: Vec<(String, String)>,
    /// True when the unit includes a system header at all.
    pub includes_system: bool,
    /// True when a project file defines or undefines one after that
    /// moment. Most of the C library ignores it; a few headers do not.
    pub changed_later: bool,
}

/// Reads the feature-test macros of a unit out of `clang -E -dD` output,
/// which keeps every directive and marks each change of file with a
/// `# <line> "<file>"` line. `is_project` says whether a file belongs to
/// the project.
pub fn feature_macros(preprocessed: &str, is_project: &dyn Fn(&str) -> bool) -> FeatureMacros {
    let mut out = FeatureMacros::default();
    // Directives count on the command line and in project files, not in
    // system headers or in the compiler's own `<built-in>` section.
    let mut counts = false;
    for line in preprocessed.lines() {
        if let Some(rest) = line.strip_prefix("# ") {
            if let Some(file) = rest.split('"').nth(1) {
                let pseudo = file.starts_with('<');
                counts = file == "<command line>" || (!pseudo && is_project(file));
                out.includes_system |= !pseudo && !counts;
            }
            continue;
        }
        let (rest, define) = match (line.strip_prefix("#define "), line.strip_prefix("#undef ")) {
            (Some(r), _) => (r, true),
            (_, Some(r)) => (r, false),
            _ => continue,
        };
        let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
        if !counts || !is_feature_macro(name) {
            continue;
        }
        if out.includes_system {
            out.changed_later = true;
            continue;
        }
        out.at_first_include.retain(|(n, _)| n != name);
        if define {
            out.at_first_include
                .push((name.to_string(), value.trim().to_string()));
        }
    }
    out
}

/// True when `file`, as clang names it for a unit compiled in `dir`, lies
/// under the project root.
fn in_project(root: &Path, dir: &Path, file: &str) -> bool {
    let p = Path::new(file);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        dir.join(p)
    };
    let abs = abs.canonicalize().unwrap_or(abs);
    abs.starts_with(root)
}

/// Runs the preprocessor on one unit and returns its feature-test macros.
pub fn dump_feature_macros(unit: &Unit, root: &Path) -> Result<FeatureMacros, String> {
    let out = Command::new(clang())
        .current_dir(&unit.dir)
        .args(["-w", "-E", "-dD"])
        .args(&unit.flags)
        .arg(&unit.file)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", clang()))?;
    if !out.status.success() {
        return Err(format!("{}: clang -E failed", unit.file.display()));
    }
    Ok(feature_macros(
        &String::from_utf8_lossy(&out.stdout),
        &|f| in_project(root, &unit.dir, f),
    ))
}

/// Expands every typedef name in `t`, at any depth.
fn canonical(p: &Program, t: &QType) -> QType {
    let mut r = p.resolve(t);
    r.ty = match r.ty {
        Type::Pointer(x) => Type::Pointer(Box::new(canonical(p, &x))),
        Type::Array(x, n) => Type::Array(Box::new(canonical(p, &x)), n),
        Type::Func {
            ret,
            params,
            variadic,
        } => Type::Func {
            ret: Box::new(canonical(p, &ret)),
            params: params.iter().map(|x| canonical(p, x)).collect(),
            variadic,
        },
        other => other,
    };
    r
}

/// The type of an external function with every typedef expanded.
fn external_type(p: &Program, f: &Function) -> QType {
    canonical(
        p,
        &QType::new(Type::Func {
            ret: Box::new(f.ret.clone()),
            params: f.params.iter().map(|x| x.ty.clone()).collect(),
            variadic: f.variadic,
        }),
    )
}

/// Checks that the merged file sees the system headers as the units did.
///
/// The units of a project need not agree on their feature-test macros, and
/// the merged file can include the system headers only one way. The C
/// library declares some functions differently depending on them
/// (`strerror_r` returns `int` or `char *`), so the merged program is
/// printed, parsed again, and every external function and variable it uses
/// must have the type the units saw.
fn check_system_view(program: &Program) -> Result<Vec<Diagnostic>, String> {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("charybdis-view-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join("merged.c");
    let result = (|| -> Result<Program, String> {
        std::fs::write(&file, charybdis_ir::print::program(program))
            .map_err(|e| format!("{}: {e}", file.display()))?;
        // clang still prints the tree when the file has errors of its own
        // (a construct that is not modelled prints as an undeclared call).
        let out = Command::new(clang())
            .current_dir(&dir)
            .args(["-w", "-fsyntax-only", "-Xclang", "-ast-dump=json"])
            .arg(&file)
            .output()
            .map_err(|e| format!("cannot run {}: {e}", clang()))?;
        let json = String::from_utf8_lossy(&out.stdout);
        let path = file.to_string_lossy();
        let tu = import::import_tu(&json, &path, &|f| f == path)?;
        Ok(link::link("view", vec![tu]).0)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    let seen = result?;
    let mut diags = Vec::new();
    let differs = |loc: &Loc, name: &str, was: &QType, now: Option<QType>| {
        let now = match now {
            Some(t) => format!("`{t}`"),
            None => "not declared".to_string(),
        };
        Diagnostic::new(
            "R-DECL-MISMATCH",
            loc,
            format!(
                "`{name}` is `{was}` for the translation units and {now} for the merged file: \
                 the units set different feature-test macros"
            ),
        )
    };
    for f in program.functions.iter().filter(|f| f.body.is_none()) {
        let was = external_type(program, f);
        let now = seen.function(&f.name).map(|g| external_type(&seen, g));
        if now.as_ref() != Some(&was) {
            diags.push(differs(&f.loc, &f.name, &was, now));
        }
    }
    for g in program.globals.iter().filter(|g| g.system) {
        let was = canonical(program, &g.var.ty);
        let now = seen
            .global(&g.var.name)
            .map(|h| canonical(&seen, &h.var.ty));
        if now.as_ref() != Some(&was) {
            diags.push(differs(&g.var.loc, &g.var.name, &was, now));
        }
    }
    Ok(diags)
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
    let root = project.root.as_path();
    type Dump = Result<(String, FeatureMacros), String>;
    let jsons: Vec<Dump> = std::thread::scope(|s| {
        let handles: Vec<_> = project
            .units
            .iter()
            .map(|u| s.spawn(move || Ok((dump_ast(u)?, dump_feature_macros(u, root)?))))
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
    let mut feature_macros: Vec<(String, String)> = Vec::new();
    // What the units that include system headers had defined at that point,
    // and whether the merged file can be trusted to see the same.
    let mut views: Vec<Vec<(String, String)>> = Vec::new();
    let mut check_view = false;
    for (u, dump) in project.units.iter().zip(jsons) {
        let (json, macros) = dump?;
        let dir = u.dir.clone();
        let is_user = |f: &str| in_project(root, &dir, f);
        check_view |= macros.changed_later;
        if macros.includes_system {
            let mut view = macros.at_first_include.clone();
            view.sort();
            views.push(view);
        }
        // The merged file defines every macro some unit defines; the first
        // value seen wins. Where units differ, `check_system_view` decides
        // whether that changed a declaration the program uses.
        for m in macros.at_first_include {
            if !feature_macros.iter().any(|(n, _)| *n == m.0) {
                feature_macros.push(m);
            }
        }
        let tu = import::import_tu(&json, &u.file.to_string_lossy(), &is_user)?;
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
    let (mut program, mut diags) = link::link(&project.name, tus);
    program.includes = include_names(&user_files, &system_headers);
    program.feature_macros = feature_macros;
    check_view |= views.windows(2).any(|w| w[0] != w[1]);
    if check_view {
        diags.extend(check_system_view(&program)?);
    }
    Ok((program, diags))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(n, x)| (n.to_string(), x.to_string()))
            .collect()
    }

    #[test]
    fn feature_macros_are_those_in_effect_at_the_first_system_include() {
        // The shape of `clang -E -dD` output.
        let text = "# 1 \"/p/a.c\"\n\
                    # 1 \"<built-in>\" 1\n\
                    #define __GNUC__ 4\n\
                    #define _REENTRANT 1\n\
                    # 1 \"<command line>\" 1\n\
                    #define _FILE_OFFSET_BITS 32\n\
                    #define _TIME_BITS 64\n\
                    #define _FORTIFY_SOURCE 2\n\
                    #define NDEBUG 1\n\
                    # 1 \"/p/a.c\" 2\n\
                    #define _GNU_SOURCE\n\
                    #define _LIMIT(x) (x)\n\
                    #undef _TIME_BITS\n\
                    #define _FILE_OFFSET_BITS 64\n\
                    # 1 \"/usr/include/features.h\" 1 3 4\n\
                    #define _DEFAULT_SOURCE 1\n\
                    # 9 \"/p/a.c\" 2\n\
                    int x;\n";
        let m = feature_macros(text, &|f| f.starts_with("/p/"));
        // In order of definition; a later value replaces an earlier one, an
        // `#undef` removes, and neither the compiler's own section nor a
        // system header contributes.
        assert_eq!(
            m.at_first_include,
            pairs(&[("_GNU_SOURCE", ""), ("_FILE_OFFSET_BITS", "64")])
        );
        assert!(m.includes_system && !m.changed_later);
    }

    #[test]
    fn a_feature_macro_set_after_the_first_include_is_not_carried() {
        // `#include <stdio.h>` and then `#define _GNU_SOURCE`: too late for
        // the C library, so the merged file must not define it up front.
        let text = "# 1 \"/p/a.c\"\n\
                    # 1 \"/usr/include/stdio.h\" 1 3 4\n\
                    # 2 \"/p/a.c\" 2\n\
                    #define _GNU_SOURCE\n\
                    # 1 \"/usr/include/string.h\" 1 3 4\n";
        let m = feature_macros(text, &|f| f.starts_with("/p/"));
        assert!(m.at_first_include.is_empty());
        assert!(m.includes_system && m.changed_later);

        let none = feature_macros("# 1 \"/p/b.c\"\nint x;\n", &|f| f.starts_with("/p/"));
        assert_eq!(none, FeatureMacros::default());
    }

    #[test]
    fn typedefs_are_expanded_at_every_depth_for_comparison() {
        let mut p = Program::default();
        p.typedefs.insert("len_t".into(), QType::named("word_t"));
        p.typedefs.insert(
            "word_t".into(),
            QType::new(Type::Int {
                signed: false,
                rank: charybdis_ir::IntRank::Long,
            }),
        );
        let f = Function {
            name: "f".into(),
            ret: QType::named("len_t").ptr_to(),
            params: vec![charybdis_ir::Param {
                name: "n".into(),
                ty: QType::named("len_t"),
            }],
            variadic: true,
            body: None,
            storage: charybdis_ir::Storage::None,
            inline: false,
            loc: Loc::default(),
            system: true,
        };
        assert_eq!(
            external_type(&p, &f).to_string(),
            "unsigned long *(unsigned long, ...)"
        );
    }

    #[test]
    fn only_api_selecting_macros_are_feature_macros() {
        for name in [
            "_GNU_SOURCE",
            "_POSIX_C_SOURCE",
            "_LARGEFILE64_SOURCE",
            "_FILE_OFFSET_BITS",
            "_TIME_BITS",
            "_REENTRANT",
            "_XOPEN_SOURCE_EXTENDED",
            "__STDC_WANT_LIB_EXT1__",
        ] {
            assert!(is_feature_macro(name), "{name}");
        }
        for name in ["_FORTIFY_SOURCE", "MY_SOURCE", "_ZLIB_H", "NDEBUG", "main"] {
            assert!(!is_feature_macro(name), "{name}");
        }
    }
}
