//! `charybdis cxx ...`: the command line of the C++ track.
//!
//! ```text
//! charybdis cxx check <file.cpp | file.rs>     findings, exit 1 if outside S / R
//! charybdis cxx to-rust <file.cpp> [-o out.rs] φ: regular C++ to safe Rust
//! charybdis cxx to-cxx <file.rs> [-o out.cpp]  ψ: Rust of the image back to C++
//! charybdis cxx roundtrip <file.cpp | file.rs> L1: both round trips, byte for byte
//! charybdis cxx regularize <project> -o <dir>  rewrite arbitrary C++ into S
//! charybdis cxx runtime -o <dir>               write charybdis.hpp and cb.rs
//! ```

use crate::{cxx_import, cxx_print, rewrite, rust_parse, rust_print, Finding};
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// Usage text of the `cxx` commands.
pub const USAGE: &str = "\
Usage: charybdis cxx <command> ...

  check <file.cpp|file.rs>       report every construct outside regular C++
                                 (or outside its Rust image); exit 1 if any
  to-rust <file.cpp> [-o f.rs]   translate regular C++ to safe Rust
  to-cxx <file.rs> [-o f.cpp]    translate Rust of the image to regular C++
  roundtrip <file.cpp|file.rs>   check both round trips byte for byte (L1)
  regularize <project> -o <dir>  rewrite C++ (a file, a directory or a
                                 compile_commands.json) into regular C++
  runtime -o <dir>               write the runtime: charybdis.hpp and cb.rs

See docs/bijection.md.
";

/// The language of a file, by extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lang {
    Cxx,
    Rust,
}

fn lang(path: &Path) -> Result<Lang, String> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("rs") => Ok(Lang::Rust),
        Some("cpp" | "cc" | "cxx" | "C") => Ok(Lang::Cxx),
        _ => Err(format!(
            "{}: expected a .cpp (regular C++) or .rs (Rust) file",
            path.display()
        )),
    }
}

/// Parses a file of either language into the core.
fn load(path: &Path) -> Result<crate::core::Program, Vec<Finding>> {
    match lang(path) {
        Ok(Lang::Cxx) => cxx_import::import(path),
        Ok(Lang::Rust) => {
            let src = std::fs::read_to_string(path).map_err(|e| {
                vec![crate::finding(
                    &path.display().to_string(),
                    crate::core::Pos::default(),
                    "R-IO",
                    e.to_string(),
                )]
            })?;
            rust_parse::parse(&src, &path.display().to_string())
        }
        Err(e) => Err(vec![crate::finding(
            &path.display().to_string(),
            crate::core::Pos::default(),
            "R-IO",
            e,
        )]),
    }
}

/// The result of the two round trips starting from one program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundTrip {
    /// The canonical C++ of the program: `cxx_print(core)`.
    pub cxx: String,
    /// Its Rust: `rust_print(core)`.
    pub rust: String,
    /// ψ(φ(s)) = canon_cxx(s): C++ printed from the core of the Rust.
    pub l1a: Result<(), String>,
    /// φ(ψ(r)) = canon_rust(r): Rust printed from the core of the C++.
    pub l1b: Result<(), String>,
}

impl RoundTrip {
    /// True when both laws hold.
    pub fn ok(&self) -> bool {
        self.l1a.is_ok() && self.l1b.is_ok()
    }
}

/// First line where two texts differ, for messages.
pub fn first_difference(a: &str, b: &str) -> String {
    for (i, (x, y)) in a.lines().zip(b.lines()).enumerate() {
        if x != y {
            return format!("line {}: `{x}` vs `{y}`", i + 1);
        }
    }
    format!(
        "lengths differ: {} vs {} lines",
        a.lines().count(),
        b.lines().count()
    )
}

/// Both round trips for a program already in the core (L1a, L1b).
/// `work` is a directory for the C++ file the C++ importer reads.
pub fn roundtrip_core(core: &crate::core::Program, work: &Path) -> RoundTrip {
    let cxx = cxx_print::print(core);
    let rust = rust_print::print(core);
    let l1a = match rust_parse::parse(&rust, "phi.rs") {
        Ok(back) => {
            let again = cxx_print::print(&back);
            if again == cxx {
                Ok(())
            } else {
                Err(format!(
                    "C++ from the Rust differs: {}",
                    first_difference(&cxx, &again)
                ))
            }
        }
        Err(f) => Err(format!("the Rust is rejected: {}", render(&f))),
    };
    let l1b = (|| {
        std::fs::create_dir_all(work).map_err(|e| e.to_string())?;
        let file = work.join("canon.cpp");
        std::fs::write(&file, &cxx).map_err(|e| e.to_string())?;
        let back = cxx_import::import(&file)
            .map_err(|f| format!("the canonical C++ is rejected: {}", render(&f)))?;
        let again = rust_print::print(&back);
        if again == rust {
            Ok(())
        } else {
            Err(format!(
                "Rust from the canonical C++ differs: {}",
                first_difference(&rust, &again)
            ))
        }
    })();
    RoundTrip {
        cxx,
        rust,
        l1a,
        l1b,
    }
}

/// Findings as lines.
pub fn render(f: &[Finding]) -> String {
    let mut s = String::new();
    for d in f {
        writeln!(s, "{d}").unwrap();
    }
    s
}

fn write_or_print(text: &str, out_path: Option<&str>, out: &mut String) -> Result<(), String> {
    match out_path {
        Some(p) => std::fs::write(p, text).map_err(|e| format!("{p}: {e}")),
        None => {
            out.push_str(text);
            Ok(())
        }
    }
}

/// Runs a `cxx` command; `args` are the words after `cxx`. Returns
/// `(exit code, stdout, stderr)` like [`charybdis::run`]: 0 success, 1 the
/// input is outside the subset (or a law failed), 2 usage error.
pub fn run(args: &[String]) -> (u8, String, String) {
    let mut out = String::new();
    match command(args, &mut out) {
        Ok(code) => (code, out, String::new()),
        Err(e) => (2, out, if e.ends_with('\n') { e } else { e + "\n" }),
    }
}

fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn positional(args: &[String]) -> Vec<&str> {
    let mut v = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if a == "-o" {
            skip = true;
        } else if !a.starts_with('-') {
            v.push(a.as_str());
        }
    }
    v
}

fn command(args: &[String], out: &mut String) -> Result<u8, String> {
    let pos = positional(args);
    let o = opt(args, "-o");
    match (pos.first().copied(), pos.get(1).copied()) {
        (Some("check"), Some(file)) => match load(Path::new(file)) {
            Ok(_) => {
                writeln!(out, "{file}: in the subset").unwrap();
                Ok(0)
            }
            Err(f) => {
                out.push_str(&render(&f));
                writeln!(out, "not in the subset: {} finding(s)", f.len()).unwrap();
                Ok(1)
            }
        },
        (Some("to-rust"), Some(file)) => {
            if lang(Path::new(file))? != Lang::Cxx {
                return Err("to-rust reads a .cpp file".into());
            }
            match cxx_import::import(Path::new(file)) {
                Ok(p) => {
                    write_or_print(&rust_print::print(&p), o, out)?;
                    Ok(0)
                }
                Err(f) => {
                    out.push_str(&render(&f));
                    Ok(1)
                }
            }
        }
        (Some("to-cxx"), Some(file)) => {
            if lang(Path::new(file))? != Lang::Rust {
                return Err("to-cxx reads a .rs file".into());
            }
            match load(Path::new(file)) {
                Ok(p) => {
                    write_or_print(&cxx_print::print(&p), o, out)?;
                    Ok(0)
                }
                Err(f) => {
                    out.push_str(&render(&f));
                    Ok(1)
                }
            }
        }
        (Some("roundtrip"), Some(file)) => match load(Path::new(file)) {
            Ok(p) => {
                let work = std::env::temp_dir()
                    .join(format!("charybdis-cxx-roundtrip-{}", std::process::id()));
                let rt = roundtrip_core(&p, &work);
                let _ = std::fs::remove_dir_all(&work);
                for (law, r) in [("L1a psi(phi(s))", &rt.l1a), ("L1b phi(psi(r))", &rt.l1b)] {
                    match r {
                        Ok(()) => writeln!(out, "{law}: ok").unwrap(),
                        Err(e) => writeln!(out, "{law}: FAIL: {e}").unwrap(),
                    }
                }
                Ok(u8::from(!rt.ok()))
            }
            Err(f) => {
                out.push_str(&render(&f));
                Ok(1)
            }
        },
        (Some("regularize"), Some(project)) => {
            let dir = o.ok_or("regularize needs `-o <output directory>`")?;
            let rep = rewrite::regularize(
                Path::new(project),
                &PathBuf::from(dir),
                &rewrite::Options::default(),
            )?;
            out.push_str(&render(&rep.findings));
            for f in &rep.files {
                writeln!(out, "wrote {}", f.display()).unwrap();
            }
            let edits: Vec<String> = rep
                .changes
                .iter()
                .filter(|(_, n)| **n > 0)
                .map(|(p, n)| format!("{p} {n}"))
                .collect();
            writeln!(
                out,
                "{} round(s){}; edits per pass: {}",
                rep.rounds,
                if rep.converged { "" } else { " (no fixpoint)" },
                if edits.is_empty() {
                    "none".into()
                } else {
                    edits.join(", ")
                }
            )
            .unwrap();
            if !rep.findings.is_empty() {
                writeln!(out, "not rewritten: {} finding(s)", rep.findings.len()).unwrap();
            }
            Ok(u8::from(!rep.findings.is_empty()))
        }
        (Some("runtime"), _) => {
            let dir = PathBuf::from(o.ok_or("runtime needs `-o <directory>`")?);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("charybdis.hpp"), crate::CXX_RUNTIME)
                .map_err(|e| e.to_string())?;
            std::fs::write(dir.join("cb.rs"), crate::RUST_RUNTIME).map_err(|e| e.to_string())?;
            writeln!(out, "wrote {0}/charybdis.hpp and {0}/cb.rs", dir.display()).unwrap();
            Ok(0)
        }
        _ => Err(USAGE.to_string()),
    }
}
